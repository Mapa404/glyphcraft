//! Bezier geometry: segments, flattening, bounds and an anti-aliased
//! non-zero-winding rasterizer used for previews and colour bitmaps.

use crate::model::{v2, Contour, Pt, V2};

/// A cubic segment p0..p3 (lines have c1 = p0, c2 = p3).
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub p0: V2,
    pub c1: V2,
    pub c2: V2,
    pub p3: V2,
    pub line: bool,
}

impl Seg {
    pub fn at(&self, t: f64) -> V2 {
        let u = 1.0 - t;
        let a = self.p0.mul(u * u * u);
        let b = self.c1.mul(3.0 * u * u * t);
        let c = self.c2.mul(3.0 * u * t * t);
        let d = self.p3.mul(t * t * t);
        a.add(b).add(c).add(d)
    }
    /// De Casteljau split at t.
    pub fn split(&self, t: f64) -> (Seg, Seg) {
        let ab = self.p0.lerp(self.c1, t);
        let bc = self.c1.lerp(self.c2, t);
        let cd = self.c2.lerp(self.p3, t);
        let abc = ab.lerp(bc, t);
        let bcd = bc.lerp(cd, t);
        let m = abc.lerp(bcd, t);
        (
            Seg { p0: self.p0, c1: ab, c2: abc, p3: m, line: self.line },
            Seg { p0: m, c1: bcd, c2: cd, p3: self.p3, line: self.line },
        )
    }
}

pub fn segments(c: &Contour) -> Vec<Seg> {
    let n = c.pts.len();
    let mut out = vec![];
    if n < 2 {
        return out;
    }
    let count = if c.closed { n } else { n - 1 };
    for i in 0..count {
        let a = &c.pts[i];
        let b = &c.pts[(i + 1) % n];
        out.push(seg_between(a, b));
    }
    out
}

pub fn seg_between(a: &Pt, b: &Pt) -> Seg {
    let line = a.hout.is_none() && b.hin.is_none();
    Seg { p0: a.p, c1: a.hout.unwrap_or(a.p), c2: b.hin.unwrap_or(b.p), p3: b.p, line }
}

pub fn flatten(c: &Contour, steps: usize) -> Vec<V2> {
    let mut out = vec![];
    if c.pts.is_empty() {
        return out;
    }
    out.push(c.pts[0].p);
    for s in segments(c) {
        if s.line {
            out.push(s.p3);
        } else {
            for i in 1..=steps {
                out.push(s.at(i as f64 / steps as f64));
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct BBox {
    pub min: V2,
    pub max: V2,
}

pub fn bbox(contours: &[Contour]) -> Option<BBox> {
    let mut b: Option<BBox> = None;
    for c in contours {
        for p in flatten(c, 12) {
            b = Some(match b {
                None => BBox { min: p, max: p },
                Some(bb) => BBox { min: v2(bb.min.x.min(p.x), bb.min.y.min(p.y)), max: v2(bb.max.x.max(p.x), bb.max.y.max(p.y)) },
            });
        }
    }
    b
}

/// Signed area (positive = counter-clockwise in y-up space).
pub fn area(c: &Contour) -> f64 {
    let p = flatten(c, 8);
    let mut a = 0.0;
    for i in 0..p.len() {
        let j = (i + 1) % p.len();
        a += p[i].x * p[j].y - p[j].x * p[i].y;
    }
    a / 2.0
}

pub fn reverse(c: &mut Contour) {
    c.pts.reverse();
    for p in &mut c.pts {
        std::mem::swap(&mut p.hin, &mut p.hout);
    }
}

/// Rasterize contours (font units) into an alpha mask.
/// `scale` px per unit, `origin` = font coordinate shown at pixel (0,0) top-left.
pub fn rasterize(contours: &[Contour], w: usize, h: usize, scale: f64, origin: V2) -> Vec<f32> {
    let mut edges: Vec<(f64, f64, f64, f64)> = vec![];
    for c in contours {
        if c.pts.len() < 2 {
            continue;
        }
        let mut c2 = c.clone();
        c2.closed = true;
        let pts = flatten(&c2, 10);
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            let ax = (a.x - origin.x) * scale;
            let ay = (origin.y - a.y) * scale;
            let bx = (b.x - origin.x) * scale;
            let by = (origin.y - b.y) * scale;
            if (ay - by).abs() > 1e-12 {
                edges.push((ax, ay, bx, by));
            }
        }
    }
    let mut acc = vec![0f32; w * h];
    const SUB: usize = 4;
    let mut xs: Vec<(f64, i32)> = Vec::new();
    for row in 0..h {
        for s in 0..SUB {
            let y = row as f64 + (s as f64 + 0.5) / SUB as f64;
            xs.clear();
            for &(ax, ay, bx, by) in &edges {
                let (y0, y1, dir) = if ay < by { (ay, by, 1) } else { (by, ay, -1) };
                if y >= y0 && y < y1 {
                    let t = (y - ay) / (by - ay);
                    xs.push((ax + (bx - ax) * t, dir));
                }
            }
            if xs.is_empty() {
                continue;
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let mut wind = 0;
            for i in 0..xs.len() {
                let prev = wind;
                wind += xs[i].1;
                if prev == 0 && wind != 0 {
                    // span start
                    let x0 = xs[i].0;
                    // find end
                    let mut wnd = wind;
                    let mut x1 = x0;
                    for &(xe, d) in xs.iter().skip(i + 1) {
                        wnd += d;
                        if wnd == 0 {
                            x1 = xe;
                            break;
                        }
                    }
                    fill_span(&mut acc[row * w..(row + 1) * w], x0, x1, 1.0 / SUB as f32);
                }
            }
        }
    }
    for a in &mut acc {
        *a = a.min(1.0);
    }
    acc
}

fn fill_span(row: &mut [f32], x0: f64, x1: f64, weight: f32) {
    let w = row.len() as f64;
    let x0 = x0.max(0.0).min(w);
    let x1 = x1.max(0.0).min(w);
    if x1 <= x0 {
        return;
    }
    let i0 = x0.floor() as usize;
    let i1 = x1.floor() as usize;
    if i0 == i1 {
        if i0 < row.len() {
            row[i0] += ((x1 - x0) as f32) * weight;
        }
        return;
    }
    row[i0] += ((i0 as f64 + 1.0 - x0) as f32) * weight;
    let n = row.len();
    for px in row.iter_mut().take(i1.min(n)).skip(i0 + 1) {
        *px += weight;
    }
    if i1 < row.len() {
        row[i1] += ((x1 - i1 as f64) as f32) * weight;
    }
}

pub fn dist_to_seg(p: V2, a: V2, b: V2) -> f64 {
    let ab = b.sub(a);
    let l2 = ab.x * ab.x + ab.y * ab.y;
    if l2 < 1e-12 {
        return p.sub(a).len();
    }
    let t = ((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / l2;
    let t = t.clamp(0.0, 1.0);
    p.sub(a.add(ab.mul(t))).len()
}

/// Ellipse as 4 cubic points (clockwise in y-up when `cw`).
pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64, cw: bool) -> Contour {
    let k = 0.5523;
    let mut pts = vec![
        Pt::curve(v2(cx, cy + ry), v2(cx - rx * k, cy + ry), v2(cx + rx * k, cy + ry)),
        Pt::curve(v2(cx + rx, cy), v2(cx + rx, cy + ry * k), v2(cx + rx, cy - ry * k)),
        Pt::curve(v2(cx, cy - ry), v2(cx + rx * k, cy - ry), v2(cx - rx * k, cy - ry)),
        Pt::curve(v2(cx - rx, cy), v2(cx - rx, cy - ry * k), v2(cx - rx, cy + ry * k)),
    ];
    let mut c = Contour { pts: std::mem::take(&mut pts), closed: true, color: None };
    if !cw {
        reverse(&mut c);
    }
    c
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    // clockwise in y-up coordinates
    Contour {
        pts: vec![Pt::corner(x0, y0), Pt::corner(x0, y1), Pt::corner(x1, y1), Pt::corner(x1, y0)],
        closed: true,
        color: None,
    }
}

/// A straight stroke of width `w` from a to b, as a quadrilateral.
pub fn stroke(a: V2, b: V2, w: f64) -> Contour {
    let d = b.sub(a);
    let l = d.len().max(1e-9);
    let n = v2(-d.y / l * w / 2.0, d.x / l * w / 2.0);
    let mut c = Contour {
        pts: vec![
            Pt::corner(a.x + n.x, a.y + n.y),
            Pt::corner(b.x + n.x, b.y + n.y),
            Pt::corner(b.x - n.x, b.y - n.y),
            Pt::corner(a.x - n.x, a.y - n.y),
        ],
        closed: true,
        color: None,
    };
    if area(&c) > 0.0 {
        reverse(&mut c);
    }
    c
}
