//! The starting font: Latin character set, two masters (Light, Bold) and a
//! handful of sample letters so every tool has something to show.

use crate::geom::{ellipse, rect, stroke};
use crate::i18n::{t, T};
use crate::model::*;
use std::collections::BTreeMap;

pub fn glyph_name(c: char) -> String {
    match c {
        ' ' => "space".into(),
        '!' => "exclam".into(),
        '"' => "quotedbl".into(),
        '#' => "numbersign".into(),
        '$' => "dollar".into(),
        '%' => "percent".into(),
        '&' => "ampersand".into(),
        '\'' => "quotesingle".into(),
        '(' => "parenleft".into(),
        ')' => "parenright".into(),
        '*' => "asterisk".into(),
        '+' => "plus".into(),
        ',' => "comma".into(),
        '-' => "hyphen".into(),
        '.' => "period".into(),
        '/' => "slash".into(),
        '0' => "zero".into(),
        '1' => "one".into(),
        '2' => "two".into(),
        '3' => "three".into(),
        '4' => "four".into(),
        '5' => "five".into(),
        '6' => "six".into(),
        '7' => "seven".into(),
        '8' => "eight".into(),
        '9' => "nine".into(),
        ':' => "colon".into(),
        ';' => "semicolon".into(),
        '?' => "question".into(),
        '@' => "at".into(),
        '¡' => "exclamdown".into(),
        '¿' => "questiondown".into(),
        'á' => "aacute".into(),
        'é' => "eacute".into(),
        'í' => "iacute".into(),
        'ó' => "oacute".into(),
        'ú' => "uacute".into(),
        'ñ' => "ntilde".into(),
        'ü' => "udieresis".into(),
        'Á' => "Aacute".into(),
        'É' => "Eacute".into(),
        'Í' => "Iacute".into(),
        'Ó' => "Oacute".into(),
        'Ú' => "Uacute".into(),
        'Ñ' => "Ntilde".into(),
        'Ü' => "Udieresis".into(),
        '´' => "acute".into(),
        '¨' => "dieresis".into(),
        '˜' => "tilde".into(),
        'ı' => "dotlessi".into(),
        '€' => "Euro".into(),
        '–' => "endash".into(),
        '—' => "emdash".into(),
        '…' => "ellipsis".into(),
        '“' => "quotedblleft".into(),
        '”' => "quotedblright".into(),
        '‘' => "quoteleft".into(),
        '’' => "quoteright".into(),
        '«' => "guillemotleft".into(),
        '»' => "guillemotright".into(),
        '=' => "equal".into(),
        '<' => "less".into(),
        '>' => "greater".into(),
        '[' => "bracketleft".into(),
        ']' => "bracketright".into(),
        '{' => "braceleft".into(),
        '}' => "braceright".into(),
        '_' => "underscore".into(),
        'º' => "ordmasculine".into(),
        'ª' => "ordfeminine".into(),
        '·' => "periodcentered".into(),
        'ç' => "ccedilla".into(),
        'Ç' => "Ccedilla".into(),
        c if c.is_ascii_alphanumeric() => c.to_string(),
        c => format!("uni{:04X}", c as u32),
    }
}

/// Unicode decomposition for the accented letters (base, accent).
pub fn decomposition(c: char) -> Option<(char, char)> {
    Some(match c {
        'á' => ('a', '´'),
        'é' => ('e', '´'),
        'í' => ('ı', '´'),
        'ó' => ('o', '´'),
        'ú' => ('u', '´'),
        'ñ' => ('n', '˜'),
        'ü' => ('u', '¨'),
        'Á' => ('A', '´'),
        'É' => ('E', '´'),
        'Í' => ('I', '´'),
        'Ó' => ('O', '´'),
        'Ú' => ('U', '´'),
        'Ñ' => ('N', '˜'),
        'Ü' => ('U', '¨'),
        _ => return None,
    })
}

pub fn charset() -> Vec<char> {
    let mut v: Vec<char> = vec![];
    v.extend('A'..='Z');
    v.extend('a'..='z');
    v.extend('0'..='9');
    v.extend(" !\"#$%&'()*+,-./:;?@¡¿".chars());
    v.extend("ÁÉÍÓÚÑÜáéíóúñüı´¨˜".chars());
    v.extend("€–—…“”‘’«»=<>[]{}_ºª·çÇ".chars());
    v
}

struct P {
    w: f64,  // vertical stem
    h: f64,  // horizontal stroke
    sb: f64, // side bearing
}

fn layer(contours: Vec<Contour>, comps: Vec<Component>, left: f64, right: f64) -> Layer {
    Layer { contours, components: comps, left, right }
}

fn ring(cx: f64, cy: f64, rx: f64, ry: f64, p: &P) -> Vec<Contour> {
    vec![ellipse(cx, cy, rx, ry, true), ellipse(cx, cy, rx - p.w, ry - p.h, false)]
}

/// Half ring (arch) as one contour; `up` = opening downwards like n.
fn arch(cx: f64, cy: f64, rx: f64, ry: f64, p: &P, up: bool) -> Contour {
    let k = 0.5523;
    let (irx, iry) = (rx - p.w, ry - p.h);
    let pts = vec![
        Pt { p: v2(cx - rx, cy), hin: None, hout: Some(v2(cx - rx, cy + k * ry)), smooth: false },
        Pt::curve(v2(cx, cy + ry), v2(cx - k * rx, cy + ry), v2(cx + k * rx, cy + ry)),
        Pt { p: v2(cx + rx, cy), hin: Some(v2(cx + rx, cy + k * ry)), hout: None, smooth: false },
        Pt { p: v2(cx + irx, cy), hin: None, hout: Some(v2(cx + irx, cy + k * iry)), smooth: false },
        Pt::curve(v2(cx, cy + iry), v2(cx + k * irx, cy + iry), v2(cx - k * irx, cy + iry)),
        Pt { p: v2(cx - irx, cy), hin: Some(v2(cx - irx, cy + k * iry)), hout: None, smooth: false },
    ];
    let mut c = Contour { pts, closed: true, color: None };
    if !up {
        for pt in &mut c.pts {
            let f = |v: V2| v2(v.x, 2.0 * cy - v.y);
            pt.p = f(pt.p);
            pt.hin = pt.hin.map(f);
            pt.hout = pt.hout.map(f);
        }
        crate::geom::reverse(&mut c);
    }
    c
}

fn comp(g: &str, dx: f64, dy: f64) -> Component {
    Component { glyph: g.into(), dx, dy }
}

/// One drawing per sample letter, parametric in stroke weight so that both
/// masters have the same points (needed for interpolation).
fn draw(c: char, p: &P) -> Option<Layer> {
    let m = Metrics::default();
    let (x, cap) = (m.xheight, m.cap);
    let w = p.w;
    let h = p.h;
    let sb = p.sb;
    Some(match c {
        'H' => {
            let wd = 40.0 + w;
            layer(vec![rect(0.0, 0.0, w, cap), rect(wd - w, 0.0, wd, cap), rect(w, cap / 2.0 - h / 2.0, wd - w, cap / 2.0 + h / 2.0)], vec![], -sb, wd + sb)
        }
        'I' => layer(vec![rect(0.0, 0.0, w, cap)], vec![], -sb, w + sb),
        'L' => {
            let wd = 30.0 + w;
            layer(vec![rect(0.0, 0.0, w, cap), rect(w, 0.0, wd, h)], vec![], -sb, wd + sb * 0.5)
        }
        'T' => {
            let wd = 44.0 + w;
            layer(vec![rect(0.0, cap - h, wd, cap), rect(wd / 2.0 - w / 2.0, 0.0, wd / 2.0 + w / 2.0, cap - h)], vec![], -sb * 0.4, wd + sb * 0.4)
        }
        'E' => {
            let wd = 34.0 + w;
            layer(
                vec![rect(0.0, 0.0, w, cap), rect(w, cap - h, wd, cap), rect(w, cap / 2.0 - h / 2.0, wd - 4.0, cap / 2.0 + h / 2.0), rect(w, 0.0, wd, h)],
                vec![],
                -sb,
                wd + sb * 0.6,
            )
        }
        'F' => {
            let wd = 32.0 + w;
            layer(vec![rect(0.0, 0.0, w, cap), rect(w, cap - h, wd, cap), rect(w, cap / 2.0 - h / 2.0, wd - 4.0, cap / 2.0 + h / 2.0)], vec![], -sb, wd + sb * 0.4)
        }
        'O' => {
            let rx = 26.0 + w / 2.0;
            layer(ring(rx, cap / 2.0, rx, cap / 2.0 + 1.0, p), vec![], -sb * 0.8, rx * 2.0 + sb * 0.8)
        }
        'U' => {
            let wd = 40.0 + w;
            let r = wd / 2.0;
            let mut cs = vec![rect(0.0, r, w, cap), rect(wd - w, r, wd, cap)];
            cs.push(arch(r, r, r, r, p, false));
            layer(cs, vec![], -sb, wd + sb)
        }
        'V' => {
            let wd = 50.0 + w;
            layer(vec![stroke(v2(w * 0.5, cap), v2(wd / 2.0, w * 0.4), w * 1.1), stroke(v2(wd / 2.0, w * 0.4), v2(wd - w * 0.5, cap), w * 0.9), rect(wd / 2.0 - w * 0.6, 0.0, wd / 2.0 + w * 0.6, w * 0.8)], vec![], -sb * 0.2, wd + sb * 0.2)
        }
        'A' => {
            let wd = 50.0 + w;
            layer(
                vec![
                    stroke(v2(w * 0.5, 0.0), v2(wd / 2.0, cap - w * 0.4), w * 0.9),
                    stroke(v2(wd / 2.0, cap - w * 0.4), v2(wd - w * 0.5, 0.0), w * 1.1),
                    rect(wd / 2.0 - w * 0.6, cap - w * 0.8, wd / 2.0 + w * 0.6, cap),
                    rect(wd * 0.22, 20.0 - h / 2.0, wd * 0.78, 20.0 + h / 2.0),
                ],
                vec![],
                -sb * 0.2,
                wd + sb * 0.2,
            )
        }
        'N' => {
            let wd = 40.0 + w;
            layer(vec![rect(0.0, 0.0, w, cap), rect(wd - w, 0.0, wd, cap), stroke(v2(w * 0.5, cap - w * 0.3), v2(wd - w * 0.5, w * 0.3), w * 1.1)], vec![], -sb, wd + sb)
        }
        'o' => {
            let rx = 22.0 + w / 2.0;
            layer(ring(rx, x / 2.0, rx, x / 2.0 + 1.0, p), vec![], -sb * 0.8, rx * 2.0 + sb * 0.8)
        }
        'e' => {
            let rx = 21.0 + w / 2.0;
            let cy = x / 2.0;
            let ry = x / 2.0 + 1.0;
            let k = 0.5523;
            let mut cs = vec![arch(rx, cy, rx, ry, p, true)];
            // lower-left quarter of the bowl, then a flat tail to the right
            cs.push(Contour {
                pts: vec![
                    Pt { p: v2(0.0, cy), hin: None, hout: Some(v2(0.0, cy - k * ry)), smooth: false },
                    Pt { p: v2(rx, cy - ry), hin: Some(v2(rx - k * rx, cy - ry)), hout: None, smooth: false },
                    Pt::corner(rx * 1.75, cy - ry),
                    Pt::corner(rx * 1.75, cy - ry + h),
                    Pt { p: v2(rx, cy - ry + h), hin: None, hout: Some(v2(rx - k * (rx - w), cy - ry + h)), smooth: false },
                    Pt { p: v2(w, cy), hin: Some(v2(w, cy - k * (ry - h))), hout: None, smooth: false },
                ],
                closed: true,
                color: None,
            });
            let mut c = cs.pop().unwrap();
            crate::geom::reverse(&mut c);
            cs.push(c);
            cs.push(rect(w * 0.5, cy - h / 2.0, rx * 2.0 - w * 0.5, cy + h / 2.0));
            layer(cs, vec![], -sb * 0.8, rx * 2.0 + sb * 0.8)
        }
        'n' => {
            let wd = 34.0 + w;
            let r = wd / 2.0;
            let mut cs = vec![rect(0.0, 0.0, w, x), rect(wd - w, 0.0, wd, x - r)];
            cs.push(arch(r, x - r, r, r, p, true));
            layer(cs, vec![], -sb, wd + sb * 0.8)
        }
        'h' => layer(vec![rect(0.0, x, w, m.cap + 4.0)], vec![comp("n", 0.0, 0.0)], -sb, 34.0 + w + sb * 0.8),
        'u' => {
            let wd = 34.0 + w;
            layer(vec![], vec![], -sb * 0.8, wd + sb).tap(|l| {
                // u is drawn as n rotated 180°
                if let Some(n) = draw('n', p) {
                    for c in n.contours {
                        let mut c = c;
                        for pt in &mut c.pts {
                            let f = |v: V2| v2(wd - v.x, x - v.y);
                            pt.p = f(pt.p);
                            pt.hin = pt.hin.map(f);
                            pt.hout = pt.hout.map(f);
                        }
                        l.contours.push(c);
                    }
                }
            })
        }
        'l' => layer(vec![rect(0.0, 0.0, w, m.cap + 4.0)], vec![], -sb, w + sb),
        'ı' => layer(vec![rect(0.0, 0.0, w, x)], vec![], -sb, w + sb),
        'i' => layer(vec![ellipse(w / 2.0, x + 9.0 + w * 0.2, w * 0.62, w * 0.62, true)], vec![comp("dotlessi", 0.0, 0.0)], -sb, w + sb),
        'a' => {
            let rx = 20.0 + w / 2.0;
            let mut cs = ring(rx, x / 2.0, rx, x / 2.0 + 1.0, p);
            cs.push(rect(rx * 2.0 - w, 0.0, rx * 2.0, x));
            layer(cs, vec![], -sb * 0.8, rx * 2.0 + sb)
        }
        'd' => {
            let rx = 20.0 + w / 2.0;
            let mut cs = ring(rx, x / 2.0, rx, x / 2.0 + 1.0, p);
            cs.push(rect(rx * 2.0 - w, 0.0, rx * 2.0, m.cap + 4.0));
            layer(cs, vec![], -sb * 0.8, rx * 2.0 + sb)
        }
        'f' => {
            let wd = 22.0 + w;
            layer(vec![rect(4.0, 0.0, 4.0 + w, m.cap + 4.0 - h), rect(4.0, m.cap + 4.0 - h, wd, m.cap + 4.0), rect(0.0, x - h, wd - 4.0, x)], vec![], -sb * 0.3, wd + sb * 0.1)
        }
        '´' => {
            let wd = 14.0 + w;
            layer(vec![stroke(v2(w * 0.4, x + 8.0), v2(wd - w * 0.4, x + 20.0), w * 0.8)], vec![], -2.0, wd + 2.0)
        }
        '0' => {
            let rx = 20.0 + w / 2.0;
            layer(ring(rx, cap / 2.0, rx, cap / 2.0 + 1.0, p), vec![], -sb, rx * 2.0 + sb)
        }
        '1' => layer(vec![rect(10.0, 0.0, 10.0 + w, cap), stroke(v2(1.0, cap - 14.0), v2(10.0 + w * 0.5, cap - w * 0.3), w * 0.8)], vec![], -sb, 18.0 + w + sb),
        '.' => layer(vec![ellipse(w * 0.62, w * 0.62, w * 0.62, w * 0.62, true)], vec![], -sb, w * 1.24 + sb),
        '-' => layer(vec![rect(0.0, 24.0 - h / 2.0, 22.0, 24.0 + h / 2.0)], vec![], -sb * 0.6, 22.0 + sb * 0.6),
        ' ' => layer(vec![], vec![], 0.0, 22.0),
        _ => return None,
    })
}

trait Tap: Sized {
    fn tap(mut self, f: impl FnOnce(&mut Self)) -> Self {
        f(&mut self);
        self
    }
}
impl Tap for Layer {}

pub fn sample_font() -> Font {
    let masters = vec![
        Master { name: "Light".into(), location: 300.0, vars: BTreeMap::from([("kernTo".to_string(), -3.0)]) },
        Master { name: "Bold".into(), location: 700.0, vars: BTreeMap::from([("kernTo".to_string(), -6.0)]) },
    ];
    let params = [P { w: 6.0, h: 5.0, sb: 5.0 }, P { w: 15.0, h: 11.0, sb: 4.0 }];
    let mut font = Font {
        // Font.construct (0x18d858): "Typeface", "Regular", "Version 1.0"
        family: "Typeface".into(),
        subfamily: "Regular".into(),
        full_name: "Typeface".into(),
        version: "Version 1.0".into(),
        designer: String::new(),
        copyright: String::new(),
        units_per_em: 1024, // Font.instance_init 0x19f370 (0x400)
        weight_class: 400,  // Font.instance_init 0x19f370 (0x190)
        metrics: Metrics::default(),
        axis_tag: "wght".into(),
        // names the app makes up for a new project, in the language of the moment
        axis_name: t(T::AxisName).into(),
        masters,
        instances: vec![
            Instance { name: "Light".into(), location: 300.0, export: true },
            Instance { name: "Regular".into(), location: 400.0, export: true },
            Instance { name: "Medium".into(), location: 500.0, export: false },
            Instance { name: "Bold".into(), location: 700.0, export: true },
        ],
        glyphs: vec![],
        kerning: vec![],
        kern_groups: vec![],
        features: t(T::SampleFeatures).into(),
        // GlyphCraft's pinks first, then black: the person can change them
        palette: vec![[255, 158, 181, 255], [168, 36, 74, 255], [20, 16, 18, 255], [255, 224, 231, 255]],
        hinting: HintMode::TrueTypeAuto,
    };
    for c in charset() {
        let mut g = font.new_glyph(&glyph_name(c), Some(c as u32));
        for (mi, p) in params.iter().enumerate() {
            if let Some(l) = draw(c, p) {
                g.layers[mi] = l;
            }
        }
        font.glyphs.push(g);
    }
    // accented letters built from components (base + accent)
    for c in ['á', 'é', 'í', 'ó'] {
        let (base, acc) = decomposition(c).unwrap();
        build_from_components(&mut font, c, base, acc);
    }
    // ligature and stylistic alternate
    let mut fi = font.new_glyph("f_i", None);
    let mut aalt = font.new_glyph("a.alt", None);
    for (mi, p) in params.iter().enumerate() {
        let fw = 22.0 + p.w;
        fi.layers[mi] = Layer { contours: vec![], components: vec![comp("f", 0.0, 0.0), comp("dotlessi", fw - p.w - 2.0, 0.0)], left: -p.sb * 0.3, right: fw + p.sb };
        let rx = 22.0 + p.w / 2.0;
        aalt.layers[mi] = Layer {
            contours: vec![rect(rx * 2.0 - p.w, 0.0, rx * 2.0, 56.0)],
            components: vec![comp("o", 0.0, 0.0)],
            left: -p.sb * 0.8,
            right: rx * 2.0 + p.sb,
        };
    }
    font.glyphs.push(fi);
    font.glyphs.push(aalt);
    // colour sample: the period gets the first palette colour
    if let Some(gi) = font.find("period") {
        for l in &mut font.glyphs[gi].layers {
            for c in &mut l.contours {
                c.color = Some(0);
            }
        }
    }
    for (l, r, a, b) in [("A", "V", -5.0, -7.0), ("V", "A", -5.0, -7.0), ("L", "T", -6.0, -8.0), ("T", "a", -4.0, -6.0), ("T", "e", -4.0, -6.0), ("F", "a", -2.0, -3.0)] {
        font.kerning.push(KernPair { left: l.into(), right: r.into(), values: vec![a, b] });
    }
    font.group_accented();
    font
}

/// "New font": the same character set and settings with nothing drawn.
pub fn blank_font() -> Font {
    let mut f = sample_font();
    f.glyphs.retain(|g| g.unicode.is_some());
    for g in &mut f.glyphs {
        for l in &mut g.layers {
            *l = Layer::empty(DEFAULT_GLYPH_WIDTH);
        }
    }
    f.kerning.clear();
    f.features = t(T::BlankFeatures).into();
    f
}

pub fn build_from_components(font: &mut Font, c: char, base: char, acc: char) -> bool {
    let (Some(gi), Some(bi), Some(ai)) = (font.find_char(c), font.find_char(base), font.find_char(acc)) else {
        return false;
    };
    let base_name = font.glyphs[bi].name.clone();
    let acc_name = font.glyphs[ai].name.clone();
    let upper = c.is_uppercase();
    for mi in 0..font.masters.len() {
        let bl = font.glyphs[bi].layers[mi].clone();
        let al = font.glyphs[ai].layers[mi].clone();
        let (bc, _, _) = outline_master(font, bi, mi);
        let (ac, _, _) = outline_master(font, ai, mi);
        let bb = crate::geom::bbox(&bc);
        let ab = crate::geom::bbox(&ac);
        let (bcx, btop) = bb.map(|b| ((b.min.x + b.max.x) / 2.0, b.max.y)).unwrap_or(((bl.left + bl.right) / 2.0, font.metrics.xheight));
        let (acx, abot) = ab.map(|b| ((b.min.x + b.max.x) / 2.0, b.min.y)).unwrap_or(((al.left + al.right) / 2.0, font.metrics.xheight + 8.0));
        // lowercase accents are drawn above the x-height already; capitals lift them
        let dy = if upper { btop + 5.0 - abot } else { (btop + 4.0 - abot).max(0.0) };
        font.glyphs[gi].layers[mi] = Layer {
            contours: vec![],
            components: vec![comp(&base_name, 0.0, 0.0), comp(&acc_name, bcx - acx, dy)],
            left: bl.left,
            right: bl.right,
        };
    }
    true
}
