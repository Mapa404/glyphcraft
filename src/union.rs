//! Merging overlapping shapes for export (the drawing itself is never touched)
//! and telling whether shapes overlap, for the variable font's flag.

use crate::geom::Seg;
use crate::i18n::{Msg, T};
use crate::model::{v2, V2};
use linesweeper::{binary_op, BinaryOp, FillRule};
use kurbo::{BezPath, PathEl, Point};

fn to_point(p: V2) -> Point {
    Point::new(p.x, p.y)
}

fn line(a: V2, b: V2) -> Seg {
    Seg { p0: a, c1: a, c2: b, p3: b, line: true }
}

/// Signed area of the flattened contour (negative = clockwise with y up).
pub fn area(c: &[Seg]) -> f64 {
    let p = flatten(c);
    (0..p.len()).map(|i| {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        a.x * b.y - b.x * a.y
    })
    .sum::<f64>()
        / 2.0
}

pub fn flatten(c: &[Seg]) -> Vec<V2> {
    let mut out = vec![];
    for s in c {
        out.push(s.p0);
        if !s.line {
            out.extend((1..12).map(|i| s.at(i as f64 / 12.0)));
        }
    }
    out
}

fn reverse(c: &mut [Seg]) {
    c.reverse();
    for s in c.iter_mut() {
        *s = Seg { p0: s.p3, c1: s.c2, c2: s.c1, p3: s.p0, line: s.line };
    }
}

/// Round to whole font units, drop pieces of no length and join straight
/// pieces that continue in the same direction.
fn tidy(c: Vec<Seg>) -> Vec<Seg> {
    let r = |p: V2| v2(p.x.round(), p.y.round());
    let mut out: Vec<Seg> = vec![];
    for s in c {
        let s = Seg { p0: r(s.p0), c1: r(s.c1), c2: r(s.c2), p3: r(s.p3), line: s.line };
        let flat = s.p0 == s.p3 && (s.line || (s.c1 == s.p0 && s.c2 == s.p0));
        if flat {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.line && s.line && straight_on(last, &s) => *last = line(last.p0, s.p3),
            _ => out.push(s),
        }
    }
    while out.len() > 2 {
        let (first, last) = (out[0], out[out.len() - 1]);
        if first.line && last.line && straight_on(&last, &first) {
            out[0] = line(last.p0, first.p3);
            out.pop();
        } else {
            break;
        }
    }
    out
}

fn straight_on(a: &Seg, b: &Seg) -> bool {
    let (u, w) = (a.p3.sub(a.p0), b.p3.sub(b.p0));
    let cross = u.x * w.y - u.y * w.x;
    // within a unit of the straight line, and not doubling back
    cross.abs() <= u.add(w).len() && u.x * w.x + u.y * w.y > 0.0
}

/// The outline of everything the contours fill (non-zero rule), as contours
/// that do not overlap: outer ones clockwise, holes counter-clockwise.
pub fn union(contours: &[Vec<Seg>]) -> Result<Vec<Vec<Seg>>, Msg> {
    let mut path = BezPath::new();
    for c in contours {
        let Some(first) = c.first() else { continue };
        path.move_to(to_point(first.p0));
        for s in c {
            if s.line {
                path.line_to(to_point(s.p3));
            } else {
                path.curve_to(to_point(s.c1), to_point(s.c2), to_point(s.p3));
            }
        }
        path.close_path();
    }
    if path.elements().is_empty() {
        return Ok(vec![]);
    }
    // a failure in the geometry library must not take the app down with it
    let result = std::panic::catch_unwind(|| binary_op(&path, &BezPath::new(), FillRule::NonZero, BinaryOp::Union))
        .map_err(|_| Msg::from(T::UnionFailed))?
        .map_err(Msg::raw)?;

    let mut out = vec![];
    for contour in result.contours() {
        let v = |p: Point| v2(p.x, p.y);
        let mut segs: Vec<Seg> = vec![];
        let (mut start, mut cur) = (v2(0.0, 0.0), v2(0.0, 0.0));
        for el in contour.path.elements() {
            match *el {
                PathEl::MoveTo(p) => {
                    start = v(p);
                    cur = start;
                }
                PathEl::LineTo(p) => {
                    segs.push(line(cur, v(p)));
                    cur = v(p);
                }
                PathEl::QuadTo(q, p) => {
                    let (q, p) = (v(q), v(p));
                    segs.push(Seg { p0: cur, c1: cur.lerp(q, 2.0 / 3.0), c2: p.lerp(q, 2.0 / 3.0), p3: p, line: false });
                    cur = p;
                }
                PathEl::CurveTo(a, b, p) => {
                    segs.push(Seg { p0: cur, c1: v(a), c2: v(b), p3: v(p), line: false });
                    cur = v(p);
                }
                PathEl::ClosePath => {
                    if cur.sub(start).len() > 1e-9 {
                        segs.push(line(cur, start));
                        cur = start;
                    }
                }
            }
        }
        if cur.sub(start).len() > 1e-9 {
            segs.push(line(cur, start));
        }
        let mut segs = tidy(segs);
        let a = area(&segs);
        if segs.is_empty() || a.abs() < 4.0 {
            continue;
        }
        if (a < 0.0) != contour.outer {
            reverse(&mut segs);
        }
        out.push(segs);
    }
    Ok(out)
}

fn segments_touch(a: V2, b: V2, c: V2, d: V2) -> bool {
    let cross = |o: V2, p: V2, q: V2| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let (d1, d2, d3, d4) = (cross(c, d, a), cross(c, d, b), cross(a, b, c), cross(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)) {
        return true;
    }
    let near = |p: V2, q: V2, r: V2| crate::geom::dist_to_seg(p, q, r) < 0.5;
    near(a, c, d) || near(b, c, d) || near(c, a, b) || near(d, a, b)
}

/// Do any two contours cross or touch?
pub fn overlaps(contours: &[Vec<Seg>]) -> bool {
    let polys: Vec<Vec<V2>> = contours.iter().map(|c| flatten(c)).collect();
    let boxes: Vec<(f64, f64, f64, f64)> = polys
        .iter()
        .map(|p| p.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, q| (b.0.min(q.x), b.1.min(q.y), b.2.max(q.x), b.3.max(q.y))))
        .collect();
    for i in 0..polys.len() {
        for j in i + 1..polys.len() {
            let (a, b) = (boxes[i], boxes[j]);
            if a.0 > b.2 || b.0 > a.2 || a.1 > b.3 || b.1 > a.3 {
                continue;
            }
            let (p, q) = (&polys[i], &polys[j]);
            for k in 0..p.len() {
                for l in 0..q.len() {
                    if segments_touch(p[k], p[(k + 1) % p.len()], q[l], q[(l + 1) % q.len()]) {
                        return true;
                    }
                }
            }
        }
    }
    false
}
