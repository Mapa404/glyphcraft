//! Font file writers: TrueType (glyf), OpenType CFF, WOFF and a variable
//! TrueType (fvar/gvar/STAT), with cmap, kern, GPOS, GSUB, COLR/CPAL, sbix and gasp.

use crate::features::{self, Parsed};
use crate::geom::{self, Seg};
use crate::i18n::{t, Msg, T};
use crate::model::*;
use crate::union;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ writer
#[derive(Default)]
struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v)
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes())
    }
    fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_be_bytes())
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes())
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes())
    }
    fn tag(&mut self, t: &str) {
        let b = t.as_bytes();
        for i in 0..4 {
            self.0.push(*b.get(i).unwrap_or(&b' '));
        }
    }
    fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b)
    }
    fn pad4(&mut self) {
        while self.0.len() % 4 != 0 {
            self.0.push(0)
        }
    }
    fn len(&self) -> usize {
        self.0.len()
    }
}

fn clamp16(v: f64) -> i16 {
    v.round().clamp(-32768.0, 32767.0) as i16
}

// ------------------------------------------------------------------ glyphs
#[derive(Clone, Debug)]
pub struct EG {
    pub name: String,
    pub unicode: Option<u32>,
    pub adv: i32,
    /// cubic segments per contour, scaled to font units, x shifted so left limit = 0
    pub segs: Vec<Vec<Seg>>,
    pub colors: Vec<Option<usize>>,
    pub bitmap_png: Option<Vec<u8>>,
    /// Shapes left overlapping (variable fonts): flagged in the glyf table.
    pub overlap: bool,
}

impl EG {
    fn tt_points(&self) -> Vec<Vec<(i32, i32, bool)>> {
        let mut out = vec![];
        for c in &self.segs {
            let mut pts = vec![];
            for s in c {
                pts.push((s.p0.x.round() as i32, s.p0.y.round() as i32, true));
                if !s.line {
                    // each cubic becomes two quadratics: [on, off, mid-on, off]
                    let (a, b) = s.split(0.5);
                    let quad = |h: &Seg| h.c1.mul(3.0).add(h.c2.mul(3.0)).sub(h.p0).sub(h.p3).mul(0.25);
                    let qa = quad(&a);
                    let qb = quad(&b);
                    pts.push((qa.x.round() as i32, qa.y.round() as i32, false));
                    pts.push((a.p3.x.round() as i32, a.p3.y.round() as i32, true));
                    pts.push((qb.x.round() as i32, qb.y.round() as i32, false));
                }
            }
            if !pts.is_empty() {
                out.push(pts);
            }
        }
        out
    }
    fn bbox(&self) -> Option<(i32, i32, i32, i32)> {
        let mut b: Option<(i32, i32, i32, i32)> = None;
        for c in self.tt_points() {
            for (x, y, _) in c {
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((a, bb, cc, d)) => (a.min(x), bb.min(y), cc.max(x), d.max(y)),
                });
            }
        }
        b
    }
}

fn to_eg(name: &str, unicode: Option<u32>, contours: &[Contour], left: f64, right: f64, s: f64) -> EG {
    let mut segs = vec![];
    let mut colors = vec![];
    for c in contours {
        if c.pts.len() < 2 {
            continue;
        }
        let mut c = c.clone();
        c.closed = true;
        let ss: Vec<Seg> = geom::segments(&c)
            .into_iter()
            .map(|sg| {
                let f = |p: V2| v2((p.x - left) * s, p.y * s);
                Seg { p0: f(sg.p0), c1: f(sg.c1), c2: f(sg.c2), p3: f(sg.p3), line: sg.line }
            })
            .collect();
        segs.push(ss);
        colors.push(c.color);
    }
    EG { name: name.into(), unicode, adv: ((right - left) * s).round() as i32, segs, colors, bitmap_png: None, overlap: false }
}

/// Merge the overlapping shapes of every glyph (on this copy only). A glyph the
/// geometry cannot handle keeps its shapes, flagged as overlapping.
fn merge_overlaps(glyphs: &mut [EG], warnings: &mut BTreeSet<Msg>) {
    for g in glyphs {
        match union::union(&g.segs) {
            Ok(merged) => g.segs = merged,
            Err(e) => {
                g.overlap = true;
                warnings.insert(Msg::Text(T::NotMerged, vec![("name", Msg::raw(&g.name)), ("error", e)]));
            }
        }
    }
}

/// Glyph list for one design location; .notdef first, colour layer glyphs last.
pub fn build_glyphs(font: &Font, loc: f64) -> Vec<EG> {
    let s = font.export_scale();
    let m = &font.metrics;
    let mut out = vec![];
    // .notdef: a hollow box
    let w = 40.0;
    let nd = vec![geom::rect(4.0, 0.0, w - 4.0, m.cap), { let mut c = geom::rect(8.0, 4.0, w - 8.0, m.cap - 4.0); geom::reverse(&mut c); c }];
    out.push(to_eg(".notdef", None, &nd, 0.0, w, s));
    for gi in 0..font.glyphs.len() {
        let g = &font.glyphs[gi];
        let (cs, l, r) = outline_at(font, gi, loc);
        let mut eg = to_eg(&g.name, g.unicode, &cs, l, r, s);
        eg.bitmap_png = g.bitmap_png.clone();
        out.push(eg);
    }
    out
}

/// Colour layers: (base gid, Vec<(layer glyph, palette index)>)
fn color_layers(glyphs: &mut Vec<EG>) -> Vec<(u16, Vec<(u16, u16)>)> {
    let n = glyphs.len();
    let mut recs = vec![];
    for gi in 0..n {
        if glyphs[gi].colors.iter().all(|c| c.is_none()) {
            continue;
        }
        let mut groups: BTreeMap<u16, Vec<Vec<Seg>>> = BTreeMap::new();
        let mut order: Vec<u16> = vec![];
        for (c, segs) in glyphs[gi].colors.iter().zip(&glyphs[gi].segs) {
            let pi = c.map(|v| v as u16).unwrap_or(0xFFFF);
            if !groups.contains_key(&pi) {
                order.push(pi);
            }
            groups.entry(pi).or_default().push(segs.clone());
        }
        let mut layers = vec![];
        for (k, pi) in order.iter().enumerate() {
            let lg = EG {
                name: format!("{}.color{}", glyphs[gi].name, k),
                unicode: None,
                adv: glyphs[gi].adv,
                segs: groups[pi].clone(),
                colors: vec![],
                bitmap_png: None,
                overlap: false,
            };
            glyphs.push(lg);
            layers.push(((glyphs.len() - 1) as u16, *pi));
        }
        recs.push((gi as u16, layers));
    }
    recs
}

// ------------------------------------------------------------------ tables
fn table_head(font: &Font, glyphs: &[EG], bold: bool) -> Vec<u8> {
    let mut w = W::default();
    let (mut x0, mut y0, mut x1, mut y1) = (0, 0, 0, 0);
    for g in glyphs {
        if let Some((a, b, c, d)) = g.bbox() {
            x0 = x0.min(a);
            y0 = y0.min(b);
            x1 = x1.max(c);
            y1 = y1.max(d);
        }
    }
    let rev: f64 = font.version.split_whitespace().last().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    w.u16(1);
    w.u16(0);
    w.i32((rev * 65536.0) as i32);
    w.u32(0); // checksum adjustment
    w.u32(0x5F0F3CF5);
    w.u16(0x000B);
    w.u16(font.units_per_em as u16);
    w.bytes(&[0; 16]); // created + modified
    w.i16(x0 as i16);
    w.i16(y0 as i16);
    w.i16(x1 as i16);
    w.i16(y1 as i16);
    w.u16(if bold { 1 } else { 0 });
    w.u16(8);
    w.i16(2);
    w.i16(1); // long loca
    w.i16(0);
    w.0
}

fn table_hhea(font: &Font, glyphs: &[EG]) -> Vec<u8> {
    let s = font.export_scale();
    let mut w = W::default();
    w.u32(0x00010000);
    w.i16(clamp16(font.metrics.top_limit * s));
    w.i16(clamp16(font.metrics.bottom_limit * s));
    w.i16(0);
    w.u16(glyphs.iter().map(|g| g.adv.max(0)).max().unwrap_or(0) as u16);
    let min_lsb = glyphs.iter().filter_map(|g| g.bbox().map(|b| b.0)).min().unwrap_or(0);
    let min_rsb = glyphs.iter().filter_map(|g| g.bbox().map(|b| g.adv - b.2)).min().unwrap_or(0);
    let max_ext = glyphs.iter().filter_map(|g| g.bbox().map(|b| b.2)).max().unwrap_or(0);
    w.i16(min_lsb as i16);
    w.i16(min_rsb as i16);
    w.i16(max_ext as i16);
    w.i16(1);
    w.i16(0);
    w.i16(0);
    w.bytes(&[0; 8]);
    w.i16(0);
    w.u16(glyphs.len() as u16);
    w.0
}

fn table_maxp(glyphs: &[EG], cff: bool) -> Vec<u8> {
    let mut w = W::default();
    if cff {
        w.u32(0x00005000);
        w.u16(glyphs.len() as u16);
        return w.0;
    }
    let tt: Vec<_> = glyphs.iter().map(|g| g.tt_points()).collect();
    w.u32(0x00010000);
    w.u16(glyphs.len() as u16);
    w.u16(tt.iter().map(|c| c.iter().map(|x| x.len()).sum::<usize>()).max().unwrap_or(0) as u16);
    w.u16(tt.iter().map(|c| c.len()).max().unwrap_or(0) as u16);
    w.u16(0);
    w.u16(0);
    w.u16(2);
    for _ in 0..8 {
        w.u16(0);
    }
    w.0
}

fn table_os2(font: &Font, glyphs: &[EG], weight: u16) -> Vec<u8> {
    let s = font.export_scale();
    let m = &font.metrics;
    let mut w = W::default();
    let advs: Vec<i32> = glyphs.iter().filter(|g| g.adv > 0).map(|g| g.adv).collect();
    let avg = if advs.is_empty() { 0 } else { advs.iter().sum::<i32>() / advs.len() as i32 };
    w.u16(4);
    w.i16(avg as i16);
    w.u16(weight.clamp(1, 1000));
    w.u16(5);
    w.u16(0);
    for v in [650, 600, 0, 75, 650, 600, 0, 350, 50, 250] {
        w.i16((v as f64 * font.units_per_em as f64 / 1000.0) as i16);
    }
    w.i16(0);
    w.bytes(&[0; 10]);
    w.u32(1); // basic latin
    w.u32(0);
    w.u32(0);
    w.u32(0);
    w.tag("NONE");
    let bold = weight >= 600;
    w.u16(if bold { 0x20 } else { 0x40 });
    let codes: Vec<u32> = glyphs.iter().filter_map(|g| g.unicode).collect();
    w.u16(codes.iter().min().copied().unwrap_or(0x20).min(0xFFFF) as u16);
    w.u16(codes.iter().max().copied().unwrap_or(0x20).min(0xFFFF) as u16);
    w.i16(clamp16(m.top_limit * s));
    w.i16(clamp16(m.bottom_limit * s));
    w.i16(0);
    let ymax = glyphs.iter().filter_map(|g| g.bbox().map(|b| b.3)).max().unwrap_or(0).max((m.top_limit * s) as i32);
    let ymin = glyphs.iter().filter_map(|g| g.bbox().map(|b| b.1)).min().unwrap_or(0).min((m.bottom_limit * s) as i32);
    w.u16(ymax as u16);
    w.u16((-ymin).max(0) as u16);
    w.u32(1);
    w.u32(0);
    w.i16(clamp16(m.xheight * s));
    w.i16(clamp16(m.cap * s));
    w.u16(0);
    w.u16(32);
    w.u16(3);
    w.0
}

fn table_hmtx(glyphs: &[EG]) -> Vec<u8> {
    let mut w = W::default();
    for g in glyphs {
        w.u16(g.adv.max(0) as u16);
        w.i16(g.bbox().map(|b| b.0).unwrap_or(0) as i16);
    }
    w.0
}

fn table_glyf_loca(glyphs: &[EG]) -> (Vec<u8>, Vec<u8>) {
    let mut glyf = W::default();
    let mut loca = W::default();
    for g in glyphs {
        loca.u32(glyf.len() as u32);
        let cs = g.tt_points();
        if cs.is_empty() {
            continue;
        }
        let (x0, y0, x1, y1) = g.bbox().unwrap();
        glyf.i16(cs.len() as i16);
        glyf.i16(x0 as i16);
        glyf.i16(y0 as i16);
        glyf.i16(x1 as i16);
        glyf.i16(y1 as i16);
        let mut end = 0usize;
        for c in &cs {
            end += c.len();
            glyf.u16((end - 1) as u16);
        }
        glyf.u16(0);
        // OVERLAP_SIMPLE goes on the first flag of the glyph
        let mut mark = if g.overlap { 0x40 } else { 0 };
        for c in &cs {
            for p in c {
                glyf.u8(if p.2 { 1 } else { 0 } | std::mem::take(&mut mark));
            }
        }
        let (mut px, mut py) = (0, 0);
        for c in &cs {
            for p in c {
                glyf.i16((p.0 - px) as i16);
                px = p.0;
            }
        }
        for c in &cs {
            for p in c {
                glyf.i16((p.1 - py) as i16);
                py = p.1;
            }
        }
        glyf.pad4();
    }
    loca.u32(glyf.len() as u32);
    (glyf.0, loca.0)
}

fn table_cmap(glyphs: &[EG]) -> Vec<u8> {
    let mut map: Vec<(u32, u16)> = glyphs.iter().enumerate().filter_map(|(i, g)| g.unicode.map(|u| (u, i as u16))).collect();
    map.sort();
    map.dedup_by_key(|x| x.0);
    // format 4
    let bmp: Vec<(u32, u16)> = map.iter().copied().filter(|x| x.0 < 0xFFFF).collect();
    let mut segs: Vec<(u16, u16, i16)> = vec![];
    for (c, g) in bmp {
        if let Some(last) = segs.last_mut() {
            if c as u16 == last.1 + 1 && (g as i32 - c as i32) as i16 == last.2 {
                last.1 = c as u16;
                continue;
            }
        }
        segs.push((c as u16, c as u16, (g as i32 - c as i32) as i16));
    }
    segs.push((0xFFFF, 0xFFFF, 1));
    let n = segs.len() as u16;
    let mut f4 = W::default();
    f4.u16(4);
    f4.u16(16 + 8 * n);
    f4.u16(0);
    f4.u16(n * 2);
    let mut p = 1u16;
    let mut e = 0u16;
    while p * 2 <= n {
        p *= 2;
        e += 1;
    }
    f4.u16(p * 2);
    f4.u16(e);
    f4.u16(n * 2 - p * 2);
    for s in &segs {
        f4.u16(s.1);
    }
    f4.u16(0);
    for s in &segs {
        f4.u16(s.0);
    }
    for s in &segs {
        f4.i16(s.2);
    }
    for _ in &segs {
        f4.u16(0);
    }
    // format 12
    let mut groups: Vec<(u32, u32, u32)> = vec![];
    for (c, g) in &map {
        if let Some(last) = groups.last_mut() {
            if *c == last.1 + 1 && *g as u32 == last.2 + (c - last.0) {
                last.1 = *c;
                continue;
            }
        }
        groups.push((*c, *c, *g as u32));
    }
    let mut f12 = W::default();
    f12.u16(12);
    f12.u16(0);
    f12.u32(16 + 12 * groups.len() as u32);
    f12.u32(0);
    f12.u32(groups.len() as u32);
    for g in &groups {
        f12.u32(g.0);
        f12.u32(g.1);
        f12.u32(g.2);
    }
    let mut w = W::default();
    w.u16(0);
    w.u16(2);
    w.u16(3);
    w.u16(1);
    w.u32(4 + 16);
    w.u16(3);
    w.u16(10);
    w.u32(4 + 16 + f4.len() as u32);
    w.bytes(&f4.0);
    w.bytes(&f12.0);
    w.0
}

fn table_post(font: &Font) -> Vec<u8> {
    let s = font.export_scale();
    let mut w = W::default();
    w.u32(0x00030000);
    w.u32(0);
    // Font.instance_init 0x19f370: -10.0 and 3.5 (read as underline position / thickness, estimated meaning)
    w.i16(clamp16(-10.0 * s));
    w.i16(clamp16(3.5 * s));
    w.u32(0);
    w.bytes(&[0; 16]);
    w.0
}

pub struct Names {
    pub family: String,
    pub style: String,
    pub extra: Vec<(u16, String)>,
}

fn ps_name(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}

fn table_name(font: &Font, n: &Names) -> Vec<u8> {
    let std_style = matches!(n.style.as_str(), "Regular" | "Bold" | "Italic" | "Bold Italic");
    let fam1 = if std_style { n.family.clone() } else { format!("{} {}", n.family, n.style) };
    let sub2 = if std_style { n.style.clone() } else { "Regular".into() };
    let full = format!("{} {}", n.family, n.style);
    let mut recs: Vec<(u16, String)> = vec![
        (0, font.copyright.clone()),
        (1, fam1),
        (2, sub2),
        (3, format!("{};{}", ps_name(&full), font.version)),
        (4, full.clone()),
        (5, font.version.clone()),
        (6, format!("{}-{}", ps_name(&n.family), ps_name(&n.style))),
        (9, font.designer.clone()),
        (16, n.family.clone()),
        (17, n.style.clone()),
    ];
    recs.extend(n.extra.iter().cloned());
    recs.retain(|r| !r.1.is_empty());
    recs.sort_by_key(|r| r.0);
    let mut strings = W::default();
    let mut w = W::default();
    w.u16(0);
    w.u16(recs.len() as u16);
    w.u16(6 + 12 * recs.len() as u16);
    for (id, text) in &recs {
        let enc: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        w.u16(3);
        w.u16(1);
        w.u16(0x409);
        w.u16(*id);
        w.u16(enc.len() as u16);
        w.u16(strings.len() as u16);
        strings.bytes(&enc);
    }
    w.bytes(&strings.0);
    w.0
}

/// The old `kern` table, for programs that don't read GPOS. Its length field
/// limits it to 10920 pairs.
fn table_kern(pairs: &[(u16, u16, i16)]) -> Vec<u8> {
    let pairs = &pairs[..pairs.len().min(10920)];
    let n = pairs.len() as u16;
    let mut w = W::default();
    w.u16(0);
    w.u16(1);
    w.u16(0);
    w.u16(14 + 6 * n);
    w.u16(0x0001);
    w.u16(n);
    let mut p = 1u16;
    let mut e = 0u16;
    while p * 2 <= n.max(1) {
        p *= 2;
        e += 1;
    }
    w.u16(6 * p);
    w.u16(e);
    w.u16((6 * n).saturating_sub(6 * p));
    for (l, r, v) in pairs {
        w.u16(*l);
        w.u16(*r);
        w.i16(*v);
    }
    w.0
}

/// Kerning, ready for the font file.
struct Kerns {
    /// Every pair that moves, glyph by glyph: the old `kern` table.
    all: Vec<(u16, u16, i16)>,
    /// GPOS pairs given glyph by glyph. They come first, so they win.
    exact: Vec<(u16, u16, i16)>,
    /// GPOS group kerning.
    classes: Option<Classes>,
}

struct Classes {
    first: Vec<Vec<u16>>,
    second: Vec<Vec<u16>>,
    /// values[first][second]
    values: Vec<Vec<i16>>,
}

fn kern_pairs(font: &Font, parsed: &Parsed, glyphs: &[EG], loc: f64) -> Kerns {
    let idx: BTreeMap<&str, u16> = glyphs.iter().enumerate().map(|(i, g)| (g.name.as_str(), i as u16)).collect();
    let s = font.export_scale();
    // the letters in this file that one side of a pair stands for
    let members = |key: &str, side: KernSide| -> Vec<String> {
        if idx.contains_key(key) {
            return vec![key.to_string()];
        }
        let group = key.strip_prefix('@').and_then(|n| font.group(n, side));
        group.map(|g| g.members.iter().filter(|m| idx.contains_key(m.as_str())).cloned().collect()).unwrap_or_default()
    };
    // a pair that a class table can hold: groups, or letters that have none
    let for_classes = |k: &KernPair| {
        let fits = |key: &str, side| key.starts_with('@') || font.group_of(key, side).is_none();
        (k.left.starts_with('@') || k.right.starts_with('@')) && fits(&k.left, KernSide::First) && fits(&k.right, KernSide::Second)
    };

    // (value, does the class table already say it)
    let mut map: BTreeMap<(u16, u16), (i16, bool)> = BTreeMap::new();
    for k in &font.kerning {
        for l in members(&k.left, KernSide::First) {
            for r in members(&k.right, KernSide::Second) {
                let by_class = font.kern_entry(&l, &r).is_some_and(for_classes);
                map.insert((idx[l.as_str()], idx[r.as_str()]), (clamp16(font.kern_at(&l, &r, loc) * s), by_class));
            }
        }
    }
    // pos rules of the feature code fill the pairs the kerning list leaves out
    for (l, r, v) in features::pos_pairs(parsed, font, loc) {
        if let (Some(&li), Some(&ri)) = (idx.get(l.as_str()), idx.get(r.as_str())) {
            if font.kern_entry(&l, &r).is_none() {
                map.insert((li, ri), (clamp16(v * s), false));
            }
        }
    }

    let entries: Vec<&KernPair> = font.kerning.iter().filter(|k| for_classes(k) && !members(&k.left, KernSide::First).is_empty() && !members(&k.right, KernSide::Second).is_empty()).collect();
    let classes = (!entries.is_empty()).then(|| {
        let first: BTreeSet<&str> = entries.iter().map(|k| k.left.as_str()).collect();
        let second: BTreeSet<&str> = entries.iter().map(|k| k.right.as_str()).collect();
        let ids = |key: &str, side| {
            let mut v: Vec<u16> = members(key, side).iter().map(|m| idx[m.as_str()]).collect();
            v.sort();
            v
        };
        let cell = |l: &str, r: &str| entries.iter().find(|k| k.left == l && k.right == r).map_or(0, |k| clamp16(font.pair_value(k, loc) * s));
        Classes {
            values: first.iter().map(|l| second.iter().map(|r| cell(l, r)).collect()).collect(),
            first: first.iter().map(|k| ids(k, KernSide::First)).collect(),
            second: second.iter().map(|k| ids(k, KernSide::Second)).collect(),
        }
    });

    Kerns {
        all: map.iter().filter(|(_, v)| v.0 != 0).map(|(&(l, r), v)| (l, r, v.0)).collect(),
        exact: map.iter().filter(|(_, v)| !v.1).map(|(&(l, r), v)| (l, r, v.0)).collect(),
        classes,
    }
}

// ------------------------------------------------------------------ GPOS
/// Pair adjustment, format 1 (glyph by glyph), split so offsets stay in range.
fn pair_pos_pairs(pairs: &[(u16, u16, i16)]) -> Vec<Vec<u8>> {
    let mut sets: BTreeMap<u16, Vec<(u16, i16)>> = BTreeMap::new();
    for &(l, r, v) in pairs {
        sets.entry(l).or_default().push((r, v));
    }
    let sets: Vec<(u16, Vec<(u16, i16)>)> = sets.into_iter().collect();
    let mut out = vec![];
    let mut start = 0;
    while start < sets.len() {
        let (mut end, mut size) = (start, 0);
        while end < sets.len() && (end == start || size + 4 + 4 * sets[end].1.len() < 32000) {
            size += 4 + 4 * sets[end].1.len();
            end += 1;
        }
        let part = &sets[start..end];
        let head = 10 + 2 * part.len();
        let mut body = W::default();
        let mut offsets = vec![];
        for (_, list) in part {
            offsets.push((head + body.len()) as u16);
            body.u16(list.len() as u16);
            for &(r, v) in list {
                body.u16(r);
                body.i16(v);
            }
        }
        let mut w = W::default();
        w.u16(1);
        w.u16((head + body.len()) as u16); // coverage
        w.u16(0x0004); // the value is an x-advance change of the first glyph
        w.u16(0);
        w.u16(part.len() as u16);
        for o in offsets {
            w.u16(o);
        }
        w.bytes(&body.0);
        w.bytes(&coverage(&part.iter().map(|p| p.0).collect::<Vec<_>>()));
        out.push(w.0);
        start = end;
    }
    out
}

/// A lookup with several subtables; very big ones go through extension
/// subtables (type 9 in GPOS), whose offsets are 32 bits.
fn lookup_many(kind: u16, extension: u16, subs: &[Vec<u8>]) -> Vec<u8> {
    let head = 6 + 2 * subs.len();
    let total: usize = subs.iter().map(|s| s.len()).sum();
    let mut w = W::default();
    let far = head + total > 60000;
    w.u16(if far { extension } else { kind });
    w.u16(0);
    w.u16(subs.len() as u16);
    if far {
        for i in 0..subs.len() {
            w.u16((head + 8 * i) as u16);
        }
        let mut at = head + 8 * subs.len();
        for (i, s) in subs.iter().enumerate() {
            w.u16(1);
            w.u16(kind);
            w.u32((at - (head + 8 * i)) as u32);
            at += s.len();
        }
    } else {
        let mut at = head;
        for s in subs {
            w.u16(at as u16);
            at += s.len();
        }
    }
    for s in subs {
        w.bytes(s);
    }
    w.0
}

/// Class 1, 2, 3… for each list of glyphs.
fn class_def(classes: &[Vec<u16>]) -> Vec<u8> {
    let mut of: BTreeMap<u16, u16> = BTreeMap::new();
    for (i, list) in classes.iter().enumerate() {
        of.extend(list.iter().map(|&g| (g, i as u16 + 1)));
    }
    let mut ranges: Vec<(u16, u16, u16)> = vec![];
    for (g, c) in of {
        match ranges.last_mut() {
            Some(r) if r.1 + 1 == g && r.2 == c => r.1 = g,
            _ => ranges.push((g, g, c)),
        }
    }
    let mut w = W::default();
    w.u16(2);
    w.u16(ranges.len() as u16);
    for (a, b, c) in ranges {
        w.u16(a);
        w.u16(b);
        w.u16(c);
    }
    w.0
}

/// Pair adjustment, format 2 (class against class), split so offsets stay in range.
fn pair_pos_classes(c: &Classes) -> Vec<Vec<u8>> {
    let columns = c.second.len() + 1; // class 0: any other second glyph
    let rows_each = (30000 / (2 * columns)).saturating_sub(1).max(1);
    c.first
        .chunks(rows_each)
        .zip(c.values.chunks(rows_each))
        .map(|(first, values)| {
            let records = (first.len() + 1) * columns * 2;
            let (cd1, cd2) = (class_def(first), class_def(&c.second));
            let mut covered: Vec<u16> = first.concat();
            covered.sort();
            let mut w = W::default();
            w.u16(2);
            w.u16((16 + records + cd1.len() + cd2.len()) as u16); // coverage
            w.u16(0x0004);
            w.u16(0);
            w.u16((16 + records) as u16);
            w.u16((16 + records + cd1.len()) as u16);
            w.u16(first.len() as u16 + 1);
            w.u16(columns as u16);
            for _ in 0..columns {
                w.i16(0);
            }
            for row in values {
                w.i16(0);
                for &v in row {
                    w.i16(v);
                }
            }
            w.bytes(&cd1);
            w.bytes(&cd2);
            w.bytes(&coverage(&covered));
            w.0
        })
        .collect()
}

fn table_gpos(pairs: &[(u16, u16, i16)], classes: Option<&Classes>) -> Option<Vec<u8>> {
    // the first subtable that knows a pair wins: glyph pairs go before groups
    let mut subs = pair_pos_pairs(pairs);
    subs.extend(classes.map(pair_pos_classes).unwrap_or_default());
    if subs.is_empty() {
        return None;
    }
    Some(layout_table(&[("kern".to_string(), vec![0])], &[lookup_many(2, 9, &subs)]))
}

fn table_gasp(mode: HintMode) -> Vec<u8> {
    let mut w = W::default();
    w.u16(1);
    match mode {
        HintMode::None => {
            w.u16(1);
            w.u16(0xFFFF);
            w.u16(0x000A);
        }
        _ => {
            w.u16(2);
            w.u16(8);
            w.u16(0x000A);
            w.u16(0xFFFF);
            w.u16(0x000F);
        }
    }
    w.0
}

// ------------------------------------------------------------------ GSUB
fn coverage(gids: &[u16]) -> Vec<u8> {
    let mut g = gids.to_vec();
    g.sort();
    g.dedup();
    let mut w = W::default();
    w.u16(1);
    w.u16(g.len() as u16);
    for x in g {
        w.u16(x);
    }
    w.0
}

fn lookup(kind: u16, sub: Vec<u8>) -> Vec<u8> {
    let mut w = W::default();
    w.u16(kind);
    w.u16(0);
    w.u16(1);
    w.u16(8);
    w.bytes(&sub);
    w.0
}

fn single_sub(pairs: &mut Vec<(u16, u16)>) -> Vec<u8> {
    pairs.sort();
    pairs.dedup_by_key(|p| p.0);
    let cov = coverage(&pairs.iter().map(|p| p.0).collect::<Vec<_>>());
    let mut w = W::default();
    w.u16(2);
    w.u16(6 + 2 * pairs.len() as u16);
    w.u16(pairs.len() as u16);
    for p in pairs.iter() {
        w.u16(p.1);
    }
    w.bytes(&cov);
    w.0
}

fn liga_sub(ligs: &[(Vec<u16>, u16)]) -> Vec<u8> {
    let mut by_first: BTreeMap<u16, Vec<(Vec<u16>, u16)>> = BTreeMap::new();
    for (comps, g) in ligs {
        if comps.len() >= 2 {
            by_first.entry(comps[0]).or_default().push((comps[1..].to_vec(), *g));
        }
    }
    let firsts: Vec<u16> = by_first.keys().copied().collect();
    let mut sets: Vec<Vec<u8>> = vec![];
    for (_, list) in &by_first {
        let mut s = W::default();
        s.u16(list.len() as u16);
        let mut off = 2 + 2 * list.len();
        let mut body = W::default();
        for (rest, g) in list {
            s.u16(off as u16);
            body.u16(*g);
            body.u16(rest.len() as u16 + 1);
            for r in rest {
                body.u16(*r);
            }
            off = 2 + 2 * list.len() + body.len();
        }
        s.bytes(&body.0);
        sets.push(s.0);
    }
    let mut w = W::default();
    let head = 6 + 2 * sets.len();
    let total_sets: usize = sets.iter().map(|s| s.len()).sum();
    w.u16(1);
    w.u16((head + total_sets) as u16);
    w.u16(sets.len() as u16);
    let mut off = head;
    for s in &sets {
        w.u16(off as u16);
        off += s.len();
    }
    for s in &sets {
        w.bytes(s);
    }
    w.bytes(&coverage(&firsts));
    w.0
}

fn chain_sub(back: &[Vec<u16>], input: &[Vec<u16>], ahead: &[Vec<u16>], lookup_index: u16) -> Vec<u8> {
    let covs: Vec<Vec<u8>> = back.iter().rev().chain(input.iter()).chain(ahead.iter()).map(|g| coverage(g)).collect();
    let head = 2 + 2 + 2 * back.len() + 2 + 2 * input.len() + 2 + 2 * ahead.len() + 2 + 4;
    let mut offs = vec![];
    let mut o = head;
    for c in &covs {
        offs.push(o as u16);
        o += c.len();
    }
    let mut w = W::default();
    w.u16(3);
    w.u16(back.len() as u16);
    let mut k = 0;
    for _ in back {
        w.u16(offs[k]);
        k += 1;
    }
    w.u16(input.len() as u16);
    for _ in input {
        w.u16(offs[k]);
        k += 1;
    }
    w.u16(ahead.len() as u16);
    for _ in ahead {
        w.u16(offs[k]);
        k += 1;
    }
    w.u16(1);
    w.u16(0);
    w.u16(lookup_index);
    for c in &covs {
        w.bytes(c);
    }
    w.0
}

fn table_gsub(parsed: &Parsed, glyphs: &[EG]) -> Option<Vec<u8>> {
    let idx: BTreeMap<&str, u16> = glyphs.iter().enumerate().map(|(i, g)| (g.name.as_str(), i as u16)).collect();
    let ids = |set: &Vec<String>| -> Vec<u16> { set.iter().filter_map(|n| idx.get(n.as_str()).copied()).collect() };
    let mut lookups: Vec<Vec<u8>> = vec![];
    let mut feats: Vec<(String, Vec<u16>)> = vec![];
    for f in &parsed.features {
        if f.subs.is_empty() {
            continue;
        }
        let mut li = vec![];
        for r in &f.subs {
            if r.contextual {
                let inp: Vec<u16> = ids(&r.input[0]);
                let outg: Vec<u16> = r.output.iter().filter_map(|n| idx.get(n.as_str()).copied()).collect();
                if inp.is_empty() || outg.is_empty() {
                    continue;
                }
                let mut pairs: Vec<(u16, u16)> = inp.iter().enumerate().map(|(k, &g)| (g, *outg.get(k).unwrap_or(&outg[0]))).collect();
                lookups.push(lookup(1, single_sub(&mut pairs)));
                let single_index = (lookups.len() - 1) as u16;
                let back: Vec<Vec<u16>> = r.backtrack.iter().map(ids).collect();
                let inputs: Vec<Vec<u16>> = r.input.iter().map(ids).collect();
                let ahead: Vec<Vec<u16>> = r.lookahead.iter().map(ids).collect();
                if back.iter().chain(&inputs).chain(&ahead).any(|v| v.is_empty()) {
                    continue;
                }
                lookups.push(lookup(6, chain_sub(&back, &inputs, &ahead, single_index)));
                li.push((lookups.len() - 1) as u16);
            } else if r.input.len() == 1 {
                let inp = ids(&r.input[0]);
                let outg: Vec<u16> = r.output.iter().filter_map(|n| idx.get(n.as_str()).copied()).collect();
                if inp.is_empty() || outg.is_empty() {
                    continue;
                }
                let mut pairs: Vec<(u16, u16)> = inp.iter().enumerate().map(|(k, &g)| (g, *outg.get(k).unwrap_or(&outg[0]))).collect();
                lookups.push(lookup(1, single_sub(&mut pairs)));
                li.push((lookups.len() - 1) as u16);
            } else {
                let comps: Vec<u16> = r.input.iter().filter_map(|s| s.first().and_then(|n| idx.get(n.as_str()).copied())).collect();
                let Some(&lg) = r.output.first().and_then(|n| idx.get(n.as_str())) else { continue };
                if comps.len() != r.input.len() {
                    continue;
                }
                lookups.push(lookup(4, liga_sub(&[(comps, lg)])));
                li.push((lookups.len() - 1) as u16);
            }
        }
        if !li.is_empty() {
            feats.push((f.tag.clone(), li));
        }
    }
    if feats.is_empty() {
        return None;
    }
    feats.sort_by(|a, b| a.0.cmp(&b.0));
    Some(layout_table(&feats, &lookups))
}

/// The header GSUB and GPOS share: scripts (DFLT, latn), features and lookups.
fn layout_table(feats: &[(String, Vec<u16>)], lookups: &[Vec<u8>]) -> Vec<u8> {
    // ScriptList
    let nf = feats.len() as u16;
    let mut langsys = W::default();
    langsys.u16(0);
    langsys.u16(0xFFFF);
    langsys.u16(nf);
    for i in 0..nf {
        langsys.u16(i);
    }
    let mut script = W::default();
    script.u16(4);
    script.u16(0);
    script.bytes(&langsys.0);
    let mut sl = W::default();
    sl.u16(2);
    let base = 2 + 6 * 2;
    sl.tag("DFLT");
    sl.u16(base as u16);
    sl.tag("latn");
    sl.u16((base + script.len()) as u16);
    sl.bytes(&script.0);
    sl.bytes(&script.0);
    // FeatureList
    let mut fl = W::default();
    fl.u16(nf);
    let mut off = 2 + 6 * feats.len();
    let mut bodies = W::default();
    for (tag, li) in feats {
        fl.tag(tag);
        fl.u16(off as u16);
        let mut b = W::default();
        b.u16(0);
        b.u16(li.len() as u16);
        for l in li {
            b.u16(*l);
        }
        off += b.len();
        bodies.bytes(&b.0);
    }
    fl.bytes(&bodies.0);
    // LookupList
    let mut ll = W::default();
    ll.u16(lookups.len() as u16);
    let mut off = 2 + 2 * lookups.len();
    for l in lookups {
        ll.u16(off as u16);
        off += l.len();
    }
    for l in lookups {
        ll.bytes(l);
    }
    let mut w = W::default();
    w.u16(1);
    w.u16(0);
    w.u16(10);
    w.u16((10 + sl.len()) as u16);
    w.u16((10 + sl.len() + fl.len()) as u16);
    w.bytes(&sl.0);
    w.bytes(&fl.0);
    w.bytes(&ll.0);
    w.0
}

// ------------------------------------------------------------------ colour
fn table_colr(recs: &[(u16, Vec<(u16, u16)>)]) -> Vec<u8> {
    let nl: usize = recs.iter().map(|r| r.1.len()).sum();
    let mut w = W::default();
    w.u16(0);
    w.u16(recs.len() as u16);
    w.u32(14);
    w.u32(14 + 6 * recs.len() as u32);
    w.u16(nl as u16);
    let mut first = 0u16;
    for (g, layers) in recs {
        w.u16(*g);
        w.u16(first);
        w.u16(layers.len() as u16);
        first += layers.len() as u16;
    }
    for (_, layers) in recs {
        for (g, p) in layers {
            w.u16(*g);
            w.u16(*p);
        }
    }
    w.0
}

fn table_cpal(palette: &[[u8; 4]]) -> Vec<u8> {
    let mut w = W::default();
    w.u16(0);
    w.u16(palette.len() as u16);
    w.u16(1);
    w.u16(palette.len() as u16);
    w.u32(14);
    w.u16(0);
    for c in palette {
        w.u8(c[2]);
        w.u8(c[1]);
        w.u8(c[0]);
        w.u8(c[3]);
    }
    w.0
}

pub const SBIX_PPEM: u16 = 128;

/// Bitmap for a colour glyph: its imported PNG, or its coloured outline rendered.
pub fn glyph_png(font: &Font, g: &EG) -> Option<Vec<u8>> {
    if let Some(p) = &g.bitmap_png {
        return Some(p.clone());
    }
    if g.colors.iter().all(|c| c.is_none()) || g.segs.is_empty() {
        return None;
    }
    let upm = font.units_per_em as f64;
    let sc = SBIX_PPEM as f64 / upm;
    let wpx = ((g.adv as f64 * sc).ceil() as usize).max(1);
    let top = font.metrics.top_limit * font.export_scale();
    let bot = font.metrics.bottom_limit * font.export_scale();
    let hpx = (((top - bot) * sc).ceil() as usize).max(1);
    let mut rgba = vec![0u8; wpx * hpx * 4];
    for (segs, col) in g.segs.iter().zip(&g.colors) {
        let c = segs_to_contour(segs);
        let mask = geom::rasterize(&[c], wpx, hpx, sc, v2(0.0, top));
        let rgb = col.and_then(|i| font.palette.get(i)).copied().unwrap_or([0, 0, 0, 255]);
        for (i, a) in mask.iter().enumerate() {
            let a = a * rgb[3] as f32 / 255.0;
            if a <= 0.0 {
                continue;
            }
            for k in 0..3 {
                let d = rgba[i * 4 + k] as f32;
                rgba[i * 4 + k] = (rgb[k] as f32 * a + d * (1.0 - a)) as u8;
            }
            let da = rgba[i * 4 + 3] as f32 / 255.0;
            rgba[i * 4 + 3] = ((a + da * (1.0 - a)) * 255.0) as u8;
        }
    }
    encode_png(&rgba, wpx as u32, hpx as u32).ok()
}

fn segs_to_contour(segs: &[Seg]) -> Contour {
    let mut pts: Vec<Pt> = vec![];
    for s in segs {
        let mut p = Pt::corner(s.p0.x, s.p0.y);
        if !s.line {
            p.hout = Some(s.c1);
        }
        pts.push(p);
    }
    let n = pts.len();
    for (i, s) in segs.iter().enumerate() {
        if !s.line {
            pts[(i + 1) % n].hin = Some(s.c2);
        }
    }
    Contour { pts, closed: true, color: None }
}

pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(|e| e.to_string())?;
        wr.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn table_sbix(font: &Font, glyphs: &[EG]) -> Option<Vec<u8>> {
    let pngs: Vec<Option<Vec<u8>>> = glyphs.iter().map(|g| glyph_png(font, g)).collect();
    if pngs.iter().all(|p| p.is_none()) {
        return None;
    }
    let mut strike = W::default();
    strike.u16(SBIX_PPEM);
    strike.u16(72);
    let mut data = W::default();
    let head = 4 + 4 * (glyphs.len() + 1);
    for p in &pngs {
        strike.u32((head + data.len()) as u32);
        if let Some(png) = p {
            data.i16(0);
            data.i16(clamp16(font.metrics.bottom_limit * SBIX_PPEM as f64 / 100.0));
            data.tag("png ");
            data.bytes(png);
        }
    }
    strike.u32((head + data.len()) as u32);
    strike.bytes(&data.0);
    let mut w = W::default();
    w.u16(1);
    w.u16(1);
    w.u32(1);
    w.u32(12);
    w.bytes(&strike.0);
    Some(w.0)
}

// ------------------------------------------------------------------ CFF
fn cff_int(w: &mut W, v: i32) {
    if (-107..=107).contains(&v) {
        w.u8((v + 139) as u8);
    } else if (108..=1131).contains(&v) {
        let v = v - 108;
        w.u8(((v >> 8) + 247) as u8);
        w.u8((v & 0xff) as u8);
    } else if (-1131..=-108).contains(&v) {
        let v = -v - 108;
        w.u8(((v >> 8) + 251) as u8);
        w.u8((v & 0xff) as u8);
    } else {
        w.u8(28);
        w.i16(v.clamp(-32768, 32767) as i16);
    }
}

fn dict_int(w: &mut W, v: i32) {
    if (-107..=107).contains(&v) {
        w.u8((v + 139) as u8);
    } else if (108..=1131).contains(&v) {
        let v = v - 108;
        w.u8(((v >> 8) + 247) as u8);
        w.u8((v & 0xff) as u8);
    } else if (-1131..=-108).contains(&v) {
        let v = -v - 108;
        w.u8(((v >> 8) + 251) as u8);
        w.u8((v & 0xff) as u8);
    } else {
        w.u8(29);
        w.i32(v);
    }
}

fn dict_int5(w: &mut W, v: i32) {
    w.u8(29);
    w.i32(v);
}

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut w = W::default();
    w.u16(items.len() as u16);
    if items.is_empty() {
        return w.0;
    }
    w.u8(4);
    let mut off = 1u32;
    w.u32(off);
    for it in items {
        off += it.len() as u32;
        w.u32(off);
    }
    for it in items {
        w.bytes(it);
    }
    w.0
}

fn charstring(g: &EG) -> Vec<u8> {
    let mut w = W::default();
    let (mut cx, mut cy) = (0i32, 0i32);
    let mut first = true;
    let r = |v: f64| v.round() as i32;
    for c in &g.segs {
        if c.is_empty() {
            continue;
        }
        let (x, y) = (r(c[0].p0.x), r(c[0].p0.y));
        if first {
            cff_int(&mut w, g.adv);
            first = false;
        }
        cff_int(&mut w, x - cx);
        cff_int(&mut w, y - cy);
        w.u8(21);
        cx = x;
        cy = y;
        for s in c {
            if s.line {
                let (x, y) = (r(s.p3.x), r(s.p3.y));
                if x == cx && y == cy {
                    continue;
                }
                cff_int(&mut w, x - cx);
                cff_int(&mut w, y - cy);
                w.u8(5);
                cx = x;
                cy = y;
            } else {
                for p in [s.c1, s.c2, s.p3] {
                    let (x, y) = (r(p.x), r(p.y));
                    cff_int(&mut w, x - cx);
                    cff_int(&mut w, y - cy);
                    cx = x;
                    cy = y;
                }
                w.u8(8);
            }
        }
    }
    if first {
        cff_int(&mut w, g.adv);
    }
    w.u8(14);
    w.0
}

fn table_cff(font: &Font, glyphs: &[EG], ps: &str) -> Vec<u8> {
    let s = font.export_scale();
    let m = &font.metrics;
    let names: Vec<Vec<u8>> = glyphs.iter().skip(1).map(|g| g.name.as_bytes().to_vec()).collect();
    let name_index = index(&[ps.as_bytes().to_vec()]);
    let string_index = index(&names);
    let gsubr = index(&[]);
    let mut charset = W::default();
    charset.u8(0);
    for i in 0..names.len() {
        charset.u16((391 + i) as u16);
    }
    let cs: Vec<Vec<u8>> = glyphs.iter().map(charstring).collect();
    let cs_index = index(&cs);
    // private dict: blue zones are the PostScript alignment hints
    let mut private = W::default();
    if font.hinting == HintMode::PostScriptAuto {
        let os = (1.5 * s).round() as i32;
        let zones = [((m.base * s) as i32 - os, (m.base * s) as i32), ((m.xheight * s) as i32, (m.xheight * s) as i32 + os), ((m.cap * s) as i32, (m.cap * s) as i32 + os)];
        let mut prev = 0;
        for (a, b) in zones {
            dict_int(&mut private, a - prev);
            dict_int(&mut private, b - a);
            prev = b;
        }
        private.u8(6);
    }
    dict_int(&mut private, 0);
    private.u8(20);
    dict_int(&mut private, 0);
    private.u8(21);
    let top_len = 44usize;
    let top_index_len = 2 + 1 + 8 + top_len;
    let header = 4;
    let charset_off = header + name_index.len() + top_index_len + string_index.len() + gsubr.len();
    let cs_off = charset_off + charset.len();
    let priv_off = cs_off + cs_index.len();
    let (mut x0, mut y0, mut x1, mut y1) = (0, 0, 0, 0);
    for g in glyphs {
        if let Some(b) = g.bbox() {
            x0 = x0.min(b.0);
            y0 = y0.min(b.1);
            x1 = x1.max(b.2);
            y1 = y1.max(b.3);
        }
    }
    let mut top = W::default();
    for v in [x0, y0, x1, y1] {
        dict_int5(&mut top, v);
    }
    top.u8(5);
    dict_int5(&mut top, charset_off as i32);
    top.u8(15);
    dict_int5(&mut top, cs_off as i32);
    top.u8(17);
    dict_int5(&mut top, private.len() as i32);
    dict_int5(&mut top, priv_off as i32);
    top.u8(18);
    debug_assert_eq!(top.len(), top_len);
    let top_index = index(&[top.0]);
    let mut w = W::default();
    w.bytes(&[1, 0, 4, 4]);
    w.bytes(&name_index);
    w.bytes(&top_index);
    w.bytes(&string_index);
    w.bytes(&gsubr);
    w.bytes(&charset.0);
    w.bytes(&cs_index);
    w.bytes(&private.0);
    w.0
}

// ------------------------------------------------------------------ variable
fn f2dot14(v: f64) -> i16 {
    (v * 16384.0).round() as i16
}

fn table_fvar(font: &Font, inst: &[(f64, u16)], axis_name_id: u16) -> Vec<u8> {
    let (lo, hi) = font.master_range();
    let mut w = W::default();
    w.u16(1);
    w.u16(0);
    w.u16(16);
    w.u16(2);
    w.u16(1);
    w.u16(20);
    w.u16(inst.len() as u16);
    w.u16(8);
    w.tag(&font.axis_tag);
    w.i32((lo * 65536.0) as i32);
    w.i32((lo * 65536.0) as i32);
    w.i32((hi * 65536.0) as i32);
    w.u16(0);
    w.u16(axis_name_id);
    for (loc, nid) in inst {
        w.u16(*nid);
        w.u16(0);
        w.i32((loc.clamp(lo, hi) * 65536.0) as i32);
    }
    w.0
}

fn table_stat(font: &Font, axis_name_id: u16) -> Vec<u8> {
    let mut w = W::default();
    w.u16(1);
    w.u16(1);
    w.u16(8);
    w.u16(1);
    w.u32(20);
    w.u16(0);
    w.u32(0);
    w.u16(2);
    w.tag(&font.axis_tag);
    w.u16(axis_name_id);
    w.u16(0);
    w.0
}

fn packed_deltas(w: &mut W, d: &[i32]) {
    for chunk in d.chunks(64) {
        w.u8(0x40 | (chunk.len() as u8 - 1));
        for v in chunk {
            w.i16((*v).clamp(-32768, 32767) as i16);
        }
    }
}

/// gvar with one tent region per non-default master (delta = master - default).
fn table_gvar(font: &Font, per_master: &[Vec<EG>], order: &[usize]) -> Vec<u8> {
    let (lo, hi) = font.master_range();
    let norm = |loc: f64| if hi > lo { (loc - lo) / (hi - lo) } else { 0.0 };
    let def = &per_master[order[0]];
    let n = def.len();
    let mut datas: Vec<Vec<u8>> = vec![];
    for gi in 0..n {
        let base = def[gi].tt_points();
        let base_flat: Vec<(i32, i32, bool)> = base.iter().flatten().copied().collect();
        let mut tuples: Vec<(Vec<u8>, Vec<u8>)> = vec![]; // header, data
        for (k, &mi) in order.iter().enumerate().skip(1) {
            let g = &per_master[mi][gi];
            let pts = g.tt_points();
            let same = pts.len() == base.len() && pts.iter().zip(&base).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.2 == q.2));
            if !same {
                continue;
            }
            let flat: Vec<(i32, i32, bool)> = pts.iter().flatten().copied().collect();
            let mut dx: Vec<i32> = flat.iter().zip(&base_flat).map(|(a, b)| a.0 - b.0).collect();
            let mut dy: Vec<i32> = flat.iter().zip(&base_flat).map(|(a, b)| a.1 - b.1).collect();
            dx.extend([0, g.adv - def[gi].adv, 0, 0]);
            dy.extend([0, 0, 0, 0]);
            if dx.iter().chain(&dy).all(|v| *v == 0) {
                continue;
            }
            let peak = norm(font.masters[mi].location);
            let start = norm(font.masters[order[k - 1]].location);
            let end = if k + 1 < order.len() { norm(font.masters[order[k + 1]].location) } else { peak };
            let inter = !(start <= 0.0 && end == peak);
            let mut data = W::default();
            data.u8(0); // all points
            packed_deltas(&mut data, &dx);
            packed_deltas(&mut data, &dy);
            let mut h = W::default();
            h.u16(data.len() as u16);
            h.u16(0x8000 | 0x2000 | if inter { 0x4000 } else { 0 });
            h.i16(f2dot14(peak));
            if inter {
                h.i16(f2dot14(start));
                h.i16(f2dot14(end));
            }
            tuples.push((h.0, data.0));
        }
        if tuples.is_empty() {
            datas.push(vec![]);
            continue;
        }
        let mut gv = W::default();
        let hdr_len: usize = 4 + tuples.iter().map(|t| t.0.len()).sum::<usize>();
        gv.u16(tuples.len() as u16);
        gv.u16(hdr_len as u16);
        for t in &tuples {
            gv.bytes(&t.0);
        }
        for t in &tuples {
            gv.bytes(&t.1);
        }
        if gv.len() % 2 == 1 {
            gv.u8(0);
        }
        datas.push(gv.0);
    }
    let mut w = W::default();
    let offsets_len = 4 * (n + 1);
    let data_start = 20 + offsets_len;
    w.u16(1);
    w.u16(0);
    w.u16(1);
    w.u16(0);
    w.u32(data_start as u32);
    w.u16(n as u16);
    w.u16(1);
    w.u32(data_start as u32);
    let mut off = 0u32;
    for d in &datas {
        w.u32(off);
        off += d.len() as u32;
    }
    w.u32(off);
    for d in &datas {
        w.bytes(d);
    }
    w.0
}

// ------------------------------------------------------------------ sfnt
fn checksum(b: &[u8]) -> u32 {
    let mut sum = 0u32;
    for ch in b.chunks(4) {
        let mut a = [0u8; 4];
        a[..ch.len()].copy_from_slice(ch);
        sum = sum.wrapping_add(u32::from_be_bytes(a));
    }
    sum
}

pub fn sfnt(mut tables: Vec<(String, Vec<u8>)>, cff: bool) -> Vec<u8> {
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let n = tables.len() as u16;
    let mut w = W::default();
    if cff {
        w.tag("OTTO");
    } else {
        w.u32(0x00010000);
    }
    let mut p = 1u16;
    let mut e = 0u16;
    while p * 2 <= n {
        p *= 2;
        e += 1;
    }
    w.u16(n);
    w.u16(p * 16);
    w.u16(e);
    w.u16(n * 16 - p * 16);
    let mut off = 12 + 16 * n as usize;
    let mut head_off = 0;
    for (tag, data) in &tables {
        w.tag(tag);
        w.u32(checksum(data));
        w.u32(off as u32);
        w.u32(data.len() as u32);
        if tag == "head" {
            head_off = off;
        }
        off += (data.len() + 3) & !3;
    }
    for (_, data) in &tables {
        w.bytes(data);
        w.pad4();
    }
    let adj = 0xB1B0AFBAu32.wrapping_sub(checksum(&w.0));
    if head_off > 0 {
        w.0[head_off + 8..head_off + 12].copy_from_slice(&adj.to_be_bytes());
    }
    w.0
}

pub fn woff(sfnt_bytes: &[u8]) -> Vec<u8> {
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;
    let rd16 = |o: usize| u16::from_be_bytes([sfnt_bytes[o], sfnt_bytes[o + 1]]);
    let rd32 = |o: usize| u32::from_be_bytes([sfnt_bytes[o], sfnt_bytes[o + 1], sfnt_bytes[o + 2], sfnt_bytes[o + 3]]);
    let flavor = rd32(0);
    let n = rd16(4) as usize;
    let mut entries = vec![];
    for i in 0..n {
        let r = 12 + 16 * i;
        let tag = rd32(r);
        let cs = rd32(r + 4);
        let off = rd32(r + 8) as usize;
        let len = rd32(r + 12) as usize;
        let data = &sfnt_bytes[off..off + len];
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(data).ok();
        let comp = enc.finish().unwrap_or_default();
        let stored = if comp.len() < data.len() { comp } else { data.to_vec() };
        entries.push((tag, cs, len, stored));
    }
    let total_sfnt: usize = 12 + 16 * n + entries.iter().map(|e| (e.2 + 3) & !3).sum::<usize>();
    let mut body = W::default();
    let mut dir = W::default();
    let data_start = 44 + 20 * n;
    for (tag, cs, len, stored) in &entries {
        dir.u32(*tag);
        dir.u32((data_start + body.len()) as u32);
        dir.u32(stored.len() as u32);
        dir.u32(*len as u32);
        dir.u32(*cs);
        body.bytes(stored);
        body.pad4();
    }
    let mut w = W::default();
    w.tag("wOFF");
    w.u32(flavor);
    w.u32((data_start + body.len()) as u32);
    w.u16(n as u16);
    w.u16(0);
    w.u32(total_sfnt as u32);
    w.u16(1);
    w.u16(0);
    w.u32(0);
    w.u32(0);
    w.u32(0);
    w.u32(0);
    w.u32(0);
    w.bytes(&dir.0);
    w.bytes(&body.0);
    w.0
}

// ------------------------------------------------------------------ public
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ExportOptions {
    pub otf: bool,
    pub ttf: bool,
    pub woff: bool,
    pub variable: bool,
    pub sbix: bool,
    pub folder: PathBuf,
}

impl Default for ExportOptions {
    fn default() -> Self {
        let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
        ExportOptions { otf: true, ttf: true, woff: true, variable: true, sbix: false, folder: home.join("Desktop").join(t(T::ExportFolderName)) }
    }
}

fn common_tables(font: &Font, parsed: &Parsed, glyphs: &mut Vec<EG>, loc: f64, names: &Names, sbix: bool, cff: bool, weight: u16, merge: Option<&mut BTreeSet<Msg>>) -> Vec<(String, Vec<u8>)> {
    let recs = color_layers(glyphs);
    // the colour bitmaps are painted from the separate shapes, so before merging
    let bitmaps = if sbix { table_sbix(font, glyphs) } else { None };
    if let Some(warnings) = merge {
        merge_overlaps(glyphs, warnings);
    }
    let mut t: Vec<(String, Vec<u8>)> = vec![];
    t.push(("head".into(), table_head(font, glyphs, weight >= 600)));
    t.push(("hhea".into(), table_hhea(font, glyphs)));
    t.push(("maxp".into(), table_maxp(glyphs, cff)));
    t.push(("OS/2".into(), table_os2(font, glyphs, weight)));
    t.push(("hmtx".into(), table_hmtx(glyphs)));
    t.push(("cmap".into(), table_cmap(glyphs)));
    t.push(("post".into(), table_post(font)));
    t.push(("name".into(), table_name(font, names)));
    let kp = kern_pairs(font, parsed, glyphs, loc);
    if !kp.all.is_empty() {
        t.push(("kern".into(), table_kern(&kp.all)));
    }
    if let Some(g) = table_gpos(&kp.exact, kp.classes.as_ref()) {
        t.push(("GPOS".into(), g));
    }
    if let Some(g) = table_gsub(parsed, glyphs) {
        t.push(("GSUB".into(), g));
    }
    if !recs.is_empty() && !font.palette.is_empty() {
        t.push(("COLR".into(), table_colr(&recs)));
        t.push(("CPAL".into(), table_cpal(&font.palette)));
    }
    if let Some(s) = bitmaps {
        t.push(("sbix".into(), s));
    }
    if cff {
        let ps = format!("{}-{}", ps_name(&names.family), ps_name(&names.style));
        t.push(("CFF ".into(), table_cff(font, glyphs, &ps)));
    } else {
        let (glyf, loca) = table_glyf_loca(glyphs);
        t.push(("glyf".into(), glyf));
        t.push(("loca".into(), loca));
        t.push(("gasp".into(), table_gasp(font.hinting)));
    }
    t
}

/// One static font, with overlapping shapes merged. Anything that could not be
/// merged is reported in `warnings`.
pub fn instance_font(font: &Font, loc: f64, style: &str, cff: bool, sbix: bool, warnings: &mut BTreeSet<Msg>) -> Vec<u8> {
    let parsed = features::parse(&font.features, font);
    let mut glyphs = build_glyphs(font, loc);
    let names = Names { family: font.family.clone(), style: style.to_string(), extra: vec![] };
    let weight = if font.axis_tag == "wght" { loc.round() as u16 } else { font.weight_class as u16 };
    let t = common_tables(font, &parsed, &mut glyphs, loc, &names, sbix, cff, weight, Some(warnings));
    sfnt(t, cff)
}

pub fn variable_font(font: &Font) -> Result<Vec<u8>, Msg> {
    if font.masters.len() < 2 {
        return Err(T::NeedTwoMasters.into());
    }
    let parsed = features::parse(&font.features, font);
    let mut order: Vec<usize> = (0..font.masters.len()).collect();
    order.sort_by(|a, b| font.masters[*a].location.partial_cmp(&font.masters[*b].location).unwrap());
    let per_master: Vec<Vec<EG>> = font.masters.iter().map(|m| build_glyphs(font, m.location)).collect();
    let def_loc = font.masters[order[0]].location;
    let mut glyphs = per_master[order[0]].clone();
    // merging would give each master different points and break interpolation,
    // so the shapes stay as drawn and overlapping glyphs are flagged
    for (k, g) in glyphs.iter_mut().enumerate() {
        g.overlap = per_master.iter().any(|m| union::overlaps(&m[k].segs));
    }
    let mut extra = vec![(256u16, font.axis_name.clone())];
    let mut inst = vec![];
    for (k, i) in font.instances.iter().enumerate() {
        let id = 257 + k as u16;
        extra.push((id, i.name.clone()));
        inst.push((i.location, id));
    }
    let names = Names { family: font.family.clone(), style: font.masters[order[0]].name.clone(), extra };
    let weight = if font.axis_tag == "wght" { def_loc.round() as u16 } else { font.weight_class as u16 };
    let mut t = common_tables(font, &parsed, &mut glyphs, def_loc, &names, false, false, weight, None);
    // colour layer glyphs were appended to the default; keep master lists the same length
    let mut pm = per_master.clone();
    for list in &mut pm {
        while list.len() < glyphs.len() {
            let mut g = glyphs[list.len()].clone();
            g.segs.clear();
            list.push(g);
        }
    }
    for list in &mut pm {
        for (k, g) in list.iter_mut().enumerate() {
            if k >= per_master[order[0]].len() {
                *g = glyphs[k].clone();
            }
        }
    }
    t.push(("fvar".into(), table_fvar(font, &inst, 256)));
    t.push(("gvar".into(), table_gvar(font, &pm, &order)));
    t.push(("STAT".into(), table_stat(font, 256)));
    Ok(sfnt(t, false))
}

fn file_base(font: &Font) -> String {
    let b = ps_name(&font.family.replace(' ', ""));
    if b.is_empty() {
        t(T::DefaultFileName).into()
    } else {
        b
    }
}

/// One click: every chosen format for every instance marked for export.
/// Returns the names of the files written, followed by any warnings.
pub fn export_all(font: &Font, opts: &ExportOptions) -> Result<Vec<Msg>, Msg> {
    std::fs::create_dir_all(&opts.folder).map_err(|e| Msg::Text(T::FolderFailed, vec![("error", Msg::raw(e))]))?;
    let base = file_base(font);
    let mut written = vec![];
    let mut write = |p: PathBuf, data: &[u8]| -> Result<(), Msg> {
        std::fs::write(&p, data).map_err(|e| Msg::raw(format_args!("{}: {e}", p.display())))?;
        written.push(Msg::raw(p.file_name().unwrap().to_string_lossy()));
        Ok(())
    };
    let mut css = String::new();
    let mut warnings = BTreeSet::new();
    for inst in font.instances.iter().filter(|i| i.export) {
        let style = ps_name(&inst.name);
        let stem = format!("{base}-{style}");
        let ttf = instance_font(font, inst.location, &inst.name, false, opts.sbix, &mut warnings);
        if opts.ttf {
            write(opts.folder.join(format!("{stem}.ttf")), &ttf)?;
        }
        if opts.otf {
            let otf = instance_font(font, inst.location, &inst.name, true, opts.sbix, &mut warnings);
            write(opts.folder.join(format!("{stem}.otf")), &otf)?;
        }
        if opts.woff {
            write(opts.folder.join(format!("{stem}.woff")), &woff(&ttf))?;
            css.push_str(&format!(
                "@font-face {{ font-family: '{}'; src: url('{stem}.woff') format('woff'); font-weight: {}; }}\n",
                font.family,
                inst.location.round()
            ));
        }
    }
    if opts.variable && font.masters.len() >= 2 {
        let vf = variable_font(font)?;
        write(opts.folder.join(format!("{base}-VF.ttf")), &vf)?;
        if opts.woff {
            write(opts.folder.join(format!("{base}-VF.woff")), &woff(&vf))?;
        }
    }
    if opts.woff && !css.is_empty() {
        let html = format!(
            "<!doctype html><meta charset=utf-8><title>{f}</title><style>{css}body{{font-family:'{f}';font-size:48px;padding:2em}}</style><p>Hamburgefonstiv 0123</p><p style=\"font-weight:700\">Hamburgefonstiv 0123</p>",
            f = font.family
        );
        write(opts.folder.join(format!("{base}-web.html")), html.as_bytes())?;
    }
    written.extend(warnings);
    Ok(written)
}

pub fn export_path_note(p: &Path) -> String {
    p.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Count(usize);
    impl ttf_parser::OutlineBuilder for Count {
        fn move_to(&mut self, _: f32, _: f32) { self.0 += 1 }
        fn line_to(&mut self, _: f32, _: f32) { self.0 += 1 }
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) { self.0 += 1 }
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) { self.0 += 1 }
        fn close(&mut self) {}
    }

    fn check(data: &[u8], label: &str) {
        let face = ttf_parser::Face::parse(data, 0).unwrap_or_else(|e| panic!("{label}: {e}"));
        for ch in ['A', 'H', 'o', 'n', 'a', 'é'] {
            let gid = face.glyph_index(ch).unwrap_or_else(|| panic!("{label}: no cmap for {ch}"));
            let mut c = Count(0);
            face.outline_glyph(gid, &mut c).unwrap_or_else(|| panic!("{label}: no outline for {ch}"));
            assert!(c.0 > 3, "{label}: outline too small for {ch}");
            assert!(face.glyph_hor_advance(gid).unwrap() > 0);
        }
        let a = face.glyph_index('A').unwrap();
        let v = face.glyph_index('V').unwrap();
        let kern = face.tables().kern.unwrap();
        let k = kern.subtables.into_iter().next().unwrap().glyphs_kerning(a, v).unwrap();
        assert!(k < 0, "{label}: kerning AV");
        assert!(face.tables().gsub.is_some(), "{label}: GSUB");
        let gsub = face.tables().gsub.unwrap();
        let tags: Vec<String> = gsub.features.into_iter().map(|f| f.tag.to_string()).collect();
        assert!(tags.contains(&"liga".to_string()) && tags.contains(&"calt".to_string()), "{label}: {tags:?}");
        assert!(face.tables().colr.is_some(), "{label}: COLR");
        assert!(face.names().into_iter().any(|n| n.name_id == 1));
    }

    fn build(font: &Font, loc: f64, cff: bool, sbix: bool) -> Vec<u8> {
        let mut warnings = BTreeSet::new();
        let data = instance_font(font, loc, "Regular", cff, sbix, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        data
    }

    /// Undo the WOFF wrapping (checking every table inflates to its length).
    fn unwoff(w: &[u8]) -> Vec<u8> {
        use std::io::Read;
        let rd16 = |o: usize| u16::from_be_bytes([w[o], w[o + 1]]);
        let rd32 = |o: usize| u32::from_be_bytes([w[o], w[o + 1], w[o + 2], w[o + 3]]);
        assert_eq!(&w[0..4], b"wOFF");
        assert_eq!(rd32(8) as usize, w.len(), "declared length");
        let n = rd16(12) as usize;
        let mut tables = vec![];
        for i in 0..n {
            let r = 44 + 20 * i;
            let (off, clen, len) = (rd32(r + 4) as usize, rd32(r + 8) as usize, rd32(r + 12) as usize);
            let raw = &w[off..off + clen];
            let data = if clen < len {
                let mut d = vec![];
                flate2::read::ZlibDecoder::new(raw).read_to_end(&mut d).unwrap();
                d
            } else {
                raw.to_vec()
            };
            assert_eq!(data.len(), len);
            tables.push((String::from_utf8(w[r..r + 4].to_vec()).unwrap(), data));
        }
        sfnt(tables, &w[4..8] == b"OTTO")
    }

    #[test]
    fn every_exported_file_can_be_read_and_the_project_stays_the_same() {
        let font = crate::sample::sample_font();
        let before = serde_json::to_string(&font).unwrap();
        let folder = crate::tests::tmp("export");
        let opts = ExportOptions { otf: true, ttf: true, woff: true, variable: true, sbix: true, folder: folder.clone() };
        let files = export_all(&font, &opts).unwrap();
        assert_eq!(serde_json::to_string(&font).unwrap(), before, "exporting never edits the drawing");
        assert!(files.iter().all(|f| matches!(f, Msg::Raw(_))), "{files:?}");
        // three instances in three formats, the variable font twice and the test page
        assert_eq!(files.len(), 12, "{files:?}");
        for name in &files {
            let name = &name.render();
            let data = std::fs::read(folder.join(name)).unwrap();
            if name.ends_with(".html") {
                assert!(String::from_utf8(data).unwrap().contains("@font-face"));
                continue;
            }
            let sfnt = if name.ends_with(".woff") { unwoff(&data) } else { data };
            check(&sfnt, name);
            let face = ttf_parser::Face::parse(&sfnt, 0).unwrap();
            for gid in 0..face.number_of_glyphs() {
                let mut c = Count(0);
                face.outline_glyph(ttf_parser::GlyphId(gid), &mut c);
                face.glyph_hor_advance(ttf_parser::GlyphId(gid)).unwrap();
            }
            for ch in crate::sample::charset() {
                assert!(face.glyph_index(ch).is_some(), "{name}: {ch} is missing");
            }
            assert!(rustybuzz::Face::from_slice(&sfnt, 0).is_some(), "{name}");
        }
    }

    /// How much a real shaping engine moves the two letters closer. (With the
    /// old table it splits the value between both, so the whole run is added.)
    fn shaped_kern(data: &[u8], text: &str) -> i32 {
        let face = rustybuzz::Face::from_slice(data, 0).unwrap();
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(text);
        // without the sample's contextual swap, so the letters stay the ones typed
        let plain = rustybuzz::Feature::new(ttf_parser::Tag::from_bytes(b"calt"), 0, ..);
        let out = rustybuzz::shape(&face, &[plain], buf);
        out.glyph_infos().iter().zip(out.glyph_positions()).map(|(g, p)| p.x_advance - face.glyph_hor_advance(ttf_parser::GlyphId(g.glyph_id as u16)).unwrap() as i32).sum()
    }

    /// The same data without one of its tables.
    fn without(data: &[u8], tag: &str) -> Vec<u8> {
        let face = ttf_parser::RawFace::parse(data, 0).unwrap();
        let tables = face.table_records.into_iter().filter(|r| r.tag.to_string() != tag).map(|r| (r.tag.to_string(), face.table(r.tag).unwrap().to_vec())).collect();
        sfnt(tables, &data[0..4] == b"OTTO")
    }

    #[test]
    fn kerning_is_in_gpos_and_in_the_kern_table() {
        let font = crate::sample::sample_font();
        let s = font.export_scale();
        for cff in [false, true] {
            let data = build(&font, 700.0, cff, false);
            let face = ttf_parser::Face::parse(&data, 0).unwrap();
            let tags: Vec<String> = face.tables().gpos.unwrap().features.into_iter().map(|f| f.tag.to_string()).collect();
            assert_eq!(tags, ["kern"]);
            assert!(face.tables().kern.is_some());
            // with the old table gone, GPOS alone must kern: a listed pair and a feature rule
            let gpos_only = without(&data, "kern");
            assert_eq!(shaped_kern(&gpos_only, "AV"), (-7.0 * s).round() as i32);
            assert_eq!(shaped_kern(&gpos_only, "To"), (-6.0 * s).round() as i32);
            assert_eq!(shaped_kern(&gpos_only, "HH"), 0);
        }
    }

    #[test]
    fn group_kerning_reaches_gpos_with_the_same_result_as_on_screen() {
        let mut font = crate::sample::sample_font();
        // group against group, plus two pairs that have their own value
        font.set_kern("@A", "@o", 1, -9.0);
        font.set_kern("Aacute", "o", 1, 0.0);
        font.set_kern("A", "oacute", 1, -3.0);
        let s = font.export_scale();
        let data = build(&font, 700.0, false, false);
        let face = ttf_parser::Face::parse(&data, 0).unwrap();
        let lookup = face.tables().gpos.unwrap().lookups.get(0).unwrap();
        let by_class = lookup.subtables.into_iter::<ttf_parser::gpos::PositioningSubtable>().any(|t| matches!(t, ttf_parser::gpos::PositioningSubtable::Pair(ttf_parser::gpos::PairAdjustment::Format2 { .. })));
        assert!(by_class, "the groups are written as classes");

        let parsed = features::parse(&font.features, &font);
        let rules = features::pos_pairs(&parsed, &font, 700.0);
        let chars = ['A', '\u{c1}', 'V', 'T', 'L', 'F', 'a', '\u{e1}', 'e', 'o', '\u{f3}', 'H'];
        let name = |c| font.glyphs[font.find_char(c).unwrap()].name.clone();
        let (gpos_only, kern_only) = (without(&data, "kern"), without(&data, "GPOS"));
        for l in chars {
            for r in chars {
                let (ln, rn) = (name(l), name(r));
                let mut want = font.kern_at(&ln, &rn, 700.0);
                if font.kern_entry(&ln, &rn).is_none() {
                    want = rules.iter().rev().find(|p| p.0 == ln && p.1 == rn).map_or(0.0, |p| p.2);
                }
                let want = (want * s).round() as i32;
                let text: String = [l, r].iter().collect();
                assert_eq!(shaped_kern(&gpos_only, &text), want, "GPOS {text}");
                assert_eq!(shaped_kern(&kern_only, &text), want, "kern {text}");
            }
        }
        assert_eq!(shaped_kern(&gpos_only, "\u{c1}V"), (-7.0 * s).round() as i32);
        assert_eq!(shaped_kern(&gpos_only, "A\u{f3}"), (-3.0 * s).round() as i32);
        assert_eq!(shaped_kern(&gpos_only, "\u{c1}o"), 0);
        assert_eq!(shaped_kern(&gpos_only, "\u{c1}\u{f3}"), (-9.0 * s).round() as i32);
    }

    #[test]
    fn very_long_kerning_lists_still_fit() {
        // enough pairs to overflow 16-bit offsets: they go through extension lookups
        let pairs: Vec<(u16, u16, i16)> = (1..200u16).flat_map(|l| (1..150u16).map(move |r| (l, r, -((l + r) as i16 % 50) - 1))).collect();
        let data = build(&crate::sample::sample_font(), 400.0, false, false);
        let raw = ttf_parser::RawFace::parse(&data, 0).unwrap();
        let mut tables: Vec<(String, Vec<u8>)> = raw.table_records.into_iter().map(|r| (r.tag.to_string(), raw.table(r.tag).unwrap().to_vec())).filter(|(t, _)| t != "GPOS").collect();
        tables.push(("GPOS".into(), table_gpos(&pairs, None).unwrap()));
        let patched = sfnt(tables, false);
        let face = ttf_parser::Face::parse(&patched, 0).unwrap();
        let lookup = face.tables().gpos.expect("GPOS can be read").lookups.get(0).unwrap();
        for &(l, r, v) in &[pairs[0], pairs[pairs.len() / 2], pairs[pairs.len() - 1]] {
            let found = lookup.subtables.into_iter::<ttf_parser::gpos::PositioningSubtable>().find_map(|s| match s {
                ttf_parser::gpos::PositioningSubtable::Pair(ttf_parser::gpos::PairAdjustment::Format1 { coverage, sets }) => {
                    let i = coverage.get(ttf_parser::GlyphId(l))?;
                    Some(sets.get(i)?.get(ttf_parser::GlyphId(r))?.0.x_advance)
                }
                _ => None,
            });
            assert_eq!(found, Some(v), "pair {l} {r}");
        }
    }

    /// Winding number of the contours around a point.
    fn winding(contours: &[Vec<Seg>], p: V2) -> i32 {
        let mut w = 0;
        for c in contours {
            let pts = union::flatten(c);
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.y <= p.y) != (b.y <= p.y) && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x {
                    w += if b.y > a.y { 1 } else { -1 };
                }
            }
        }
        w
    }

    #[test]
    fn merged_shapes_fill_the_same_area_without_overlapping() {
        let font = crate::sample::sample_font();
        let mut merged_something = 0;
        for loc in [300.0, 430.0, 700.0] {
            for g in build_glyphs(&font, loc) {
                if g.segs.is_empty() {
                    continue;
                }
                let out = union::union(&g.segs).unwrap_or_else(|e| panic!("{}: {e}", g.name));
                merged_something += (out.len() < g.segs.len()) as usize;
                let (x0, y0, x1, y1) = g.bbox().unwrap();
                let (mut wrong, mut inside) = (0, 0);
                for i in 0..90 {
                    for j in 0..90 {
                        let p = v2(x0 as f64 + (x1 - x0) as f64 * (i as f64 + 0.37) / 90.0, y0 as f64 + (y1 - y0) as f64 * (j as f64 + 0.61) / 90.0);
                        // coordinates are rounded to whole units, so skip the very edges
                        let on_edge = g.segs.iter().any(|c| {
                            let pts = union::flatten(c);
                            (0..pts.len()).any(|k| crate::geom::dist_to_seg(p, pts[k], pts[(k + 1) % pts.len()]) < 1.0)
                        });
                        if on_edge {
                            continue;
                        }
                        let (before, after) = (winding(&g.segs, p) != 0, winding(&out, p));
                        assert!(after == 0 || after == -1, "{} at {loc}: overlap left (winding {after})", g.name);
                        inside += before as usize;
                        wrong += (before != (after != 0)) as usize;
                    }
                }
                assert!(inside > 0, "{}", g.name);
                assert_eq!(wrong, 0, "{} at {loc}: {wrong} of {inside} samples differ", g.name);
            }
        }
        assert!(merged_something > 20, "{merged_something}");
        // the bars of H and E become a single outline, the two rings of o stay two
        let glyphs = build_glyphs(&font, 300.0);
        let count = |n: &str| union::union(&glyphs.iter().find(|g| g.name == n).unwrap().segs).unwrap().len();
        assert_eq!((count("H"), count("E"), count("o")), (1, 1, 2));
    }

    /// First point flag of a glyph in a TrueType font.
    fn first_flag(data: &[u8], ch: char) -> u8 {
        let raw = ttf_parser::RawFace::parse(data, 0).unwrap();
        let table = |t: &[u8; 4]| raw.table(ttf_parser::Tag::from_bytes(t)).unwrap();
        let gid = ttf_parser::Face::parse(data, 0).unwrap().glyph_index(ch).unwrap().0 as usize;
        let (loca, glyf) = (table(b"loca"), table(b"glyf"));
        let off = u32::from_be_bytes(loca[4 * gid..4 * gid + 4].try_into().unwrap()) as usize;
        let n = i16::from_be_bytes([glyf[off], glyf[off + 1]]) as usize;
        glyf[off + 10 + 2 * n + 2]
    }

    #[test]
    fn the_variable_font_keeps_the_shapes_and_flags_the_overlaps() {
        let font = crate::sample::sample_font();
        let vf = variable_font(&font).unwrap();
        assert_eq!(first_flag(&vf, 'H') & 0x40, 0x40, "H is three touching bars");
        assert_eq!(first_flag(&vf, 'o') & 0x40, 0, "the rings of o never meet");
        // static fonts are merged, so nothing is flagged
        assert_eq!(first_flag(&build(&font, 400.0, false, false), 'H') & 0x40, 0);
        let face = ttf_parser::Face::parse(&vf, 0).unwrap();
        let mut c = Count(0);
        face.outline_glyph(face.glyph_index('H').unwrap(), &mut c).unwrap();
        assert!(c.0 > 12, "H keeps its three shapes");
    }

    #[test]
    fn exported_fonts_parse() {
        let font = crate::sample::sample_font();
        check(&build(&font, 400.0, false, true), "ttf");
        check(&build(&font, 700.0, true, false), "otf");
        let vf = variable_font(&font).unwrap();
        check(&vf, "vf");
        let mut face = ttf_parser::Face::parse(&vf, 0).unwrap();
        assert!(face.is_variable());
        let axes: Vec<_> = face.variation_axes().into_iter().collect();
        assert_eq!(axes.len(), 1);
        assert_eq!(axes[0].min_value, 300.0);
        assert_eq!(axes[0].max_value, 700.0);
        let gid = face.glyph_index('H').unwrap();
        let bb_light = face.glyph_bounding_box(gid).unwrap();
        face.set_variation(ttf_parser::Tag::from_bytes(b"wght"), 700.0);
        let bb_bold = face.glyph_bounding_box(gid).unwrap();
        assert!(bb_bold.x_max > bb_light.x_max, "variation moves points {bb_light:?} {bb_bold:?}");
        let w = woff(&vf);
        assert_eq!(&w[0..4], b"wOFF");
    }

    #[test]
    fn features_shape() {
        let font = crate::sample::sample_font();
        let p = crate::features::parse(&font.features, &font);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let run: Vec<String> = ["f", "i", "T", "a"].iter().map(|s| s.to_string()).collect();
        let out = crate::features::shape(&p, &|t| t != "ss01", run);
        assert_eq!(out, vec!["f_i", "T", "a.alt"]);
        assert_eq!(font.var_at("kernTo", 500.0), Some(-4.5));
    }
}
