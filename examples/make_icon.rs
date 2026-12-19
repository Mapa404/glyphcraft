//! Draws the app icon (an engraved swan whose neck is a letter S) and saves it
//! to assets/icon.png. Run with: cargo run --example make_icon
//!
//! Everything is drawn here from curves: no outside artwork is used.

use tiny_skia::*;

#[derive(Clone, Copy)]
struct V(f32, f32);
impl V {
    fn add(self, o: V) -> V {
        V(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: V) -> V {
        V(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, k: f32) -> V {
        V(self.0 * k, self.1 * k)
    }
    fn len(self) -> f32 {
        self.0.hypot(self.1)
    }
    fn unit(self) -> V {
        let l = self.len().max(1e-6);
        V(self.0 / l, self.1 / l)
    }
    /// Left-hand normal in screen coordinates.
    fn normal(self) -> V {
        V(self.1, -self.0)
    }
}

const INK: [u8; 3] = [14, 12, 14];
const PINK: [u8; 3] = [0xFF, 0x9E, 0xB5];
const WHITE: [u8; 3] = [255, 255, 255];

fn paint(c: [u8; 3]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], 255);
    p.anti_alias = true;
    p
}

fn cubic(p: [V; 4], t: f32) -> V {
    let u = 1.0 - t;
    p[0].mul(u * u * u).add(p[1].mul(3.0 * u * u * t)).add(p[2].mul(3.0 * u * t * t)).add(p[3].mul(t * t * t))
}

/// The S: from the head (top right) down to the chest (bottom left).
const SPINE: [[V; 4]; 4] = [
    // top arc, right to left
    [V(652.0, 282.0), V(602.0, 196.0), V(366.0, 192.0), V(359.0, 355.0)],
    // the thick diagonal
    [V(359.0, 355.0), V(352.0, 505.0), V(656.0, 492.0), V(668.0, 655.0)],
    // bottom arc, turning back to the left
    [V(668.0, 655.0), V(678.0, 782.0), V(560.0, 826.0), V(468.0, 842.0)],
    // into the chest
    [V(468.0, 842.0), V(410.0, 853.0), V(384.0, 900.0), V(378.0, 990.0)],
];

/// Half widths along the spine, as (position 0..4, half width).
const WIDTHS: [(f32, f32); 10] = [
    (0.00, 47.0),
    (0.45, 31.0),
    (0.90, 45.0),
    (1.25, 72.0),
    (1.55, 82.0),
    (1.90, 67.0),
    (2.35, 46.0),
    (2.85, 60.0),
    (3.30, 100.0),
    (4.00, 140.0),
];

fn half_width(s: f32) -> f32 {
    for w in WIDTHS.windows(2) {
        let (a, b) = (w[0], w[1]);
        if s <= b.0 {
            let t = ((s - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            return a.1 + (b.1 - a.1) * t;
        }
    }
    WIDTHS[WIDTHS.len() - 1].1
}

fn spine(s: f32) -> (V, V) {
    let k = (s.floor() as usize).min(SPINE.len() - 1);
    let t = (s - k as f32).clamp(0.0, 1.0);
    let p = cubic(SPINE[k], t);
    let a = cubic(SPINE[k], (t - 0.004).max(0.0));
    let b = cubic(SPINE[k], (t + 0.004).min(1.0));
    (p, b.sub(a).unit())
}

/// Point at position `s` along the neck, `f` from -1 (one edge) to 1 (the other).
fn at(s: f32, f: f32) -> V {
    let (p, t) = spine(s);
    p.add(t.normal().mul(half_width(s) * f))
}

fn polygon(pts: &[V]) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(pts[0].0, pts[0].1);
    for p in &pts[1..] {
        b.line_to(p.0, p.1);
    }
    b.close();
    b.finish().unwrap()
}

fn neck_outline() -> Vec<V> {
    let n = 400;
    let mut v: Vec<V> = (0..=n).map(|i| at(i as f32 * 4.0 / n as f32, 1.0)).collect();
    v.extend((0..=n).rev().map(|i| at(i as f32 * 4.0 / n as f32, -1.0)));
    v
}

struct Canvas {
    pm: Pixmap,
    /// Keeps everything inside the rounded square.
    frame: Mask,
}

impl Canvas {
    fn fill(&mut self, p: &Path, c: [u8; 3], clip: Option<&Mask>) {
        let m = clip.unwrap_or(&self.frame);
        self.pm.fill_path(p, &paint(c), FillRule::Winding, Transform::identity(), Some(m));
    }
    fn stroke(&mut self, p: &Path, c: [u8; 3], w: f32, clip: Option<&Mask>) {
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        let m = clip.unwrap_or(&self.frame);
        self.pm.stroke_path(p, &paint(c), &s, Transform::identity(), Some(m));
    }
    /// An engraver's cut: a line that swells in the middle and dies out at the ends.
    fn cut(&mut self, pts: &[V], width: f32, start: f32, c: [u8; 3], clip: Option<&Mask>) {
        let n = pts.len();
        if n < 3 {
            return;
        }
        let mut a = vec![];
        let mut b = vec![];
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32;
            let d = pts[(i + 1).min(n - 1)].sub(pts[i.saturating_sub(1)]).unit().normal();
            let w = width * 0.5 * (start * (1.0 - t) + (1.0 - start) * (std::f32::consts::PI * t).sin()).max(0.04);
            a.push(pts[i].add(d.mul(w)));
            b.push(pts[i].sub(d.mul(w)));
        }
        b.reverse();
        a.extend(b);
        self.fill(&polygon(&a), c, clip);
    }
}

fn mask_of(p: &Path, size: u32) -> Mask {
    let mut m = Mask::new(size, size).unwrap();
    m.fill_path(p, FillRule::Winding, true, Transform::identity());
    m
}

fn rounded_square(x: f32, y: f32, s: f32, r: f32) -> Path {
    let k = r * 0.45;
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + s - r, y);
    b.cubic_to(x + s - k, y, x + s, y + k, x + s, y + r);
    b.line_to(x + s, y + s - r);
    b.cubic_to(x + s, y + s - k, x + s - k, y + s, x + s - r, y + s);
    b.line_to(x + r, y + s);
    b.cubic_to(x + k, y + s, x, y + s - k, x, y + s - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + k, x + k, y, x + r, y);
    b.close();
    b.finish().unwrap()
}

fn path(start: V, curves: &[[V; 3]]) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(start.0, start.1);
    for c in curves {
        b.cubic_to(c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1);
    }
    b.close();
    b.finish().unwrap()
}

fn main() {
    let size = 1024;
    let square = rounded_square(100.0, 100.0, 824.0, 186.0);
    let mut cv = Canvas { pm: Pixmap::new(size, size).unwrap(), frame: mask_of(&square, size) };
    cv.fill(&square, PINK, None);

    // ---- folded wing behind the chest, cut by the bottom of the icon
    let wing = path(
        V(470.0, 930.0),
        &[
            [V(520.0, 846.0), V(620.0, 800.0), V(712.0, 786.0)],
            [V(770.0, 777.0), V(822.0, 748.0), V(864.0, 700.0)],
            [V(858.0, 752.0), V(842.0, 776.0), V(820.0, 796.0)],
            [V(852.0, 794.0), V(868.0, 786.0), V(892.0, 764.0)],
            [V(876.0, 820.0), V(850.0, 842.0), V(820.0, 856.0)],
            [V(846.0, 860.0), V(866.0, 856.0), V(888.0, 846.0)],
            [V(850.0, 900.0), V(800.0, 930.0), V(740.0, 960.0)],
        ],
    );
    cv.fill(&wing, WHITE, None);
    let wing_mask = {
        let mut m = mask_of(&wing, size);
        m.intersect_path(&square, FillRule::Winding, true, Transform::identity());
        m
    };
    // long flight feathers
    for k in 0..11 {
        let k = k as f32;
        let c = [V(500.0 + k * 22.0, 940.0 - k * 2.0), V(600.0 + k * 20.0, 846.0 + k * 3.0), V(720.0 + k * 14.0, 830.0 + k * 3.0), V(872.0 + k * 3.0, 696.0 + k * 19.0)];
        let pts: Vec<V> = (0..=30).map(|i| cubic(c, i as f32 / 30.0)).collect();
        cv.cut(&pts, 9.0, 0.45, INK, Some(&wing_mask));
    }
    cv.stroke(&wing, INK, 15.0, None);

    // ---- neck and chest
    let outline = polygon(&neck_outline());
    cv.stroke(&outline, INK, 30.0, None); // half of it stays outside the white
    cv.fill(&outline, WHITE, None);
    let neck_mask = {
        let mut m = mask_of(&outline, size);
        m.intersect_path(&square, FillRule::Winding, true, Transform::identity());
        m
    };

    // Shading along the side of the neck that faces away from the light: fine
    // cuts that run across the form, then a second set crossing them.
    let mut s = 0.10;
    while s < 2.70 {
        let pts: Vec<V> = (0..=14)
            .map(|i| {
                let t = i as f32 / 14.0;
                at(s + 0.085 * t * t, -1.04 + 0.66 * t)
            })
            .collect();
        cv.cut(&pts, 6.0, 0.9, INK, Some(&neck_mask));
        s += 0.038;
    }
    let mut s = 0.95;
    while s < 2.45 {
        let pts: Vec<V> = (0..=10)
            .map(|i| {
                let t = i as f32 / 10.0;
                at(s + 0.085 * (1.0 - t), -1.02 + 0.38 * t)
            })
            .collect();
        cv.cut(&pts, 3.6, 0.8, INK, Some(&neck_mask));
        s += 0.045;
    }
    // long form lines down the neck
    for (f, from, to, w) in [(-0.22f32, 0.55f32, 2.25f32, 5.0f32), (-0.02, 0.95, 1.95, 3.6), (0.74, 0.35, 0.85, 3.4), (0.72, 2.05, 2.75, 3.6)] {
        let pts: Vec<V> = (0..=60).map(|i| at(from + (to - from) * i as f32 / 60.0, f)).collect();
        cv.cut(&pts, w, 0.0, INK, Some(&neck_mask));
    }

    // breast feathers: rows of small scallops that grow towards the bottom
    let chest = {
        let mut m = neck_mask.clone();
        let low = polygon(&[V(100.0, 800.0), V(330.0, 838.0), V(470.0, 815.0), V(600.0, 770.0), V(760.0, 760.0), V(760.0, 1024.0), V(100.0, 1024.0)]);
        m.intersect_path(&low, FillRule::Winding, true, Transform::identity());
        m
    };
    for row in 0..6 {
        let y = 804.0 + row as f32 * 27.0;
        let rx = 19.0 + row as f32 * 1.6;
        let mut x = 230.0 + (row % 2) as f32 * rx;
        while x < 700.0 {
            let pts: Vec<V> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 16.0;
                    V(x - rx * a.cos(), y + rx * 1.15 * a.sin() - (x - 470.0) * 0.10)
                })
                .collect();
            cv.cut(&pts, 7.5, 0.0, INK, Some(&chest));
            // the quill of each feather
            let q: Vec<V> = (0..=6).map(|i| V(x + i as f32 * 0.6, y - (x - 470.0) * 0.10 + rx * 1.1 - 4.0 - i as f32 * 3.0)).collect();
            cv.cut(&q, 4.0, 0.7, INK, Some(&chest));
            x += rx * 2.0;
        }
    }

    // ---- head, bowed, looking down to the left
    let head = path(
        V(606.0, 238.0),
        &[
            [V(626.0, 208.0), V(674.0, 200.0), V(708.0, 236.0)],
            [V(740.0, 270.0), V(736.0, 322.0), V(704.0, 356.0)],
            [V(678.0, 382.0), V(640.0, 384.0), V(618.0, 360.0)],
            [V(606.0, 322.0), V(604.0, 262.0), V(606.0, 238.0)],
        ],
    );
    cv.stroke(&head, INK, 28.0, None);
    cv.fill(&head, WHITE, None);
    // join the head to the neck without a seam
    let join: Vec<V> = (0..=20).map(|i| at(0.30 * i as f32 / 20.0, 0.0)).collect();
    let mut b = PathBuilder::new();
    b.move_to(join[0].0, join[0].1);
    for p in &join[1..] {
        b.line_to(p.0, p.1);
    }
    cv.stroke(&b.finish().unwrap(), WHITE, 56.0, None);
    // crown and cheek shading
    let head_mask = mask_of(&head, size);
    for k in 0..9 {
        let k = k as f32;
        let c = [V(728.0 - k * 2.0, 262.0 + k * 11.0), V(710.0 - k * 3.0, 262.0 + k * 11.0), V(694.0 - k * 4.0, 268.0 + k * 11.5), V(678.0 - k * 4.0, 284.0 + k * 11.5)];
        let pts: Vec<V> = (0..=12).map(|i| cubic(c, i as f32 / 12.0)).collect();
        cv.cut(&pts, 5.0, 0.85, INK, Some(&head_mask));
    }

    // solid black mask and beak
    let beak = path(
        V(638.0, 268.0),
        &[
            // from the eye down the forehead to the tip
            [V(604.0, 246.0), V(574.0, 300.0), V(546.0, 362.0)],
            [V(530.0, 396.0), V(504.0, 420.0), V(498.0, 440.0)],
            // the hooked tip
            [V(496.0, 458.0), V(520.0, 462.0), V(538.0, 446.0)],
            // chin, back up to the face
            [V(570.0, 420.0), V(602.0, 390.0), V(628.0, 362.0)],
            [V(654.0, 334.0), V(690.0, 276.0), V(638.0, 268.0)],
        ],
    );
    cv.stroke(&beak, INK, 9.0, None);
    cv.fill(&beak, INK, None);
    // the line between the two halves of the beak
    let gape: Vec<V> = (0..=30).map(|i| cubic([V(636.0, 340.0), V(588.0, 370.0), V(552.0, 414.0), V(514.0, 446.0)], i as f32 / 30.0)).collect();
    cv.cut(&gape, 8.0, 0.2, WHITE, None);
    // nostril
    let nostril: Vec<V> = (0..=12).map(|i| cubic([V(590.0, 332.0), V(580.0, 340.0), V(572.0, 350.0), V(566.0, 362.0)], i as f32 / 12.0)).collect();
    cv.cut(&nostril, 7.0, 0.0, WHITE, None);
    // eye
    let eye = PathBuilder::from_circle(650.0, 298.0, 12.0).unwrap();
    cv.fill(&eye, WHITE, None);
    let pupil = PathBuilder::from_circle(648.0, 299.0, 6.0).unwrap();
    cv.fill(&pupil, INK, None);

    std::fs::create_dir_all("assets").unwrap();
    cv.pm.save_png("assets/icon.png").unwrap();
    println!("assets/icon.png");
}
