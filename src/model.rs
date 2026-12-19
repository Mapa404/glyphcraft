//! Font data model: glyphs with one layer per master, components, kerning,
//! masters/instances along one design axis, feature code and colour data.
//! Default values come from MECHANICS.md (read from the original program).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct V2 {
    pub x: f64,
    pub y: f64,
}

pub fn v2(x: f64, y: f64) -> V2 {
    V2 { x, y }
}

impl V2 {
    pub fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }
    pub fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
    pub fn mul(self, k: f64) -> V2 {
        v2(self.x * k, self.y * k)
    }
    pub fn lerp(self, o: V2, t: f64) -> V2 {
        v2(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t)
    }
    pub fn len(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
}

/// An on-curve point with optional cubic handles (absolute coordinates).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pt {
    pub p: V2,
    #[serde(default)]
    pub hin: Option<V2>,
    #[serde(default)]
    pub hout: Option<V2>,
    #[serde(default)]
    pub smooth: bool,
}

impl Pt {
    pub fn corner(x: f64, y: f64) -> Pt {
        Pt { p: v2(x, y), hin: None, hout: None, smooth: false }
    }
    pub fn curve(p: V2, hin: V2, hout: V2) -> Pt {
        Pt { p, hin: Some(hin), hout: Some(hout), smooth: true }
    }
    pub fn translate(&mut self, d: V2) {
        self.p = self.p.add(d);
        if let Some(h) = &mut self.hin {
            *h = h.add(d);
        }
        if let Some(h) = &mut self.hout {
            *h = h.add(d);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Contour {
    pub pts: Vec<Pt>,
    pub closed: bool,
    /// Palette entry for COLR colour fonts (None = default text colour).
    #[serde(default)]
    pub color: Option<usize>,
}

/// A reference to another glyph (e.g. "e" inside "eacute").
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Component {
    pub glyph: String,
    pub dx: f64,
    pub dy: f64,
}

/// The drawing of one glyph in one master.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub contours: Vec<Contour>,
    pub components: Vec<Component>,
    pub left: f64,
    pub right: f64,
}

impl Layer {
    pub fn empty(width: f64) -> Layer {
        Layer { contours: vec![], components: vec![], left: -width / 2.0, right: width / 2.0 }
    }
    pub fn width(&self) -> f64 {
        self.right - self.left
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Glyph {
    pub name: String,
    pub unicode: Option<u32>,
    pub layers: Vec<Layer>,
    /// PNG for the Apple sbix bitmap table (colour emoji).
    #[serde(default)]
    pub bitmap_png: Option<Vec<u8>>,
}

impl Glyph {
    pub fn ch(&self) -> Option<char> {
        self.unicode.and_then(char::from_u32)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Master {
    pub name: String,
    pub location: f64,
    /// Numbers usable as $name in the feature code; interpolated per instance.
    #[serde(default)]
    pub vars: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Instance {
    pub name: String,
    pub location: f64,
    pub export: bool,
}

/// Which letter of a pair a group speaks for.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum KernSide {
    First,
    Second,
}

/// Letters that are spaced alike (A, Á, Ä…). A kerning pair names a group as
/// "@name". A letter belongs to at most one group on each side.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KernGroup {
    pub name: String,
    pub side: KernSide,
    pub members: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KernPair {
    /// A glyph name, or "@group".
    pub left: String,
    pub right: String,
    /// One value per master.
    pub values: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum HintMode {
    None,
    TrueTypeAuto,
    PostScriptAuto,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Metrics {
    pub base: f64,
    pub xheight: f64,
    pub cap: f64,
    pub top_limit: f64,
    pub descender: f64,
    pub bottom_limit: f64,
}

impl Default for Metrics {
    fn default() -> Self {
        // Font.set_default_line_height (0x18e214): base 0, x-height +56,
        // top position +72, top limit +78, bottom position -20, bottom limit -21.
        Metrics { base: 0.0, xheight: 56.0, cap: 72.0, top_limit: 78.0, descender: -20.0, bottom_limit: -21.0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Font {
    pub family: String,
    pub subfamily: String,
    pub full_name: String,
    pub version: String,
    pub designer: String,
    pub copyright: String,
    pub units_per_em: u32,
    pub weight_class: u32,
    pub metrics: Metrics,
    pub axis_tag: String,
    pub axis_name: String,
    pub masters: Vec<Master>,
    pub instances: Vec<Instance>,
    pub glyphs: Vec<Glyph>,
    pub kerning: Vec<KernPair>,
    #[serde(default)]
    pub kern_groups: Vec<KernGroup>,
    pub features: String,
    pub palette: Vec<[u8; 4]>,
    pub hinting: HintMode,
}

pub const DEFAULT_GLYPH_WIDTH: f64 = 56.0; // Glyph.construct 0x1c3c00 (limits = ±width/2)

impl Font {
    pub fn find(&self, name: &str) -> Option<usize> {
        self.glyphs.iter().position(|g| g.name == name)
    }
    pub fn find_char(&self, c: char) -> Option<usize> {
        let u = c as u32;
        self.glyphs.iter().position(|g| g.unicode == Some(u))
    }

    pub fn new_glyph(&self, name: &str, unicode: Option<u32>) -> Glyph {
        Glyph {
            name: name.to_string(),
            unicode,
            layers: self.masters.iter().map(|_| Layer::empty(DEFAULT_GLYPH_WIDTH)).collect(),
            bitmap_png: None,
        }
    }

    pub fn em_units(&self) -> f64 {
        // the internal design space spans top limit .. bottom limit (~100 units)
        self.metrics.top_limit - self.metrics.bottom_limit + 1.0
    }
    /// Factor from internal design units to exported font units.
    pub fn export_scale(&self) -> f64 {
        self.units_per_em as f64 / 100.0
    }

    pub fn is_drawn(&self, gi: usize) -> bool {
        let g = &self.glyphs[gi];
        g.layers.iter().any(|l| !l.contours.is_empty() || !l.components.is_empty())
    }

    pub fn master_range(&self) -> (f64, f64) {
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        for m in &self.masters {
            lo = lo.min(m.location);
            hi = hi.max(m.location);
        }
        if self.masters.is_empty() {
            (0.0, 1.0)
        } else {
            (lo, hi)
        }
    }

    /// Indices of the two masters around `loc` and the blend factor between them.
    pub fn bracket(&self, loc: f64) -> (usize, usize, f64) {
        let mut idx: Vec<usize> = (0..self.masters.len()).collect();
        idx.sort_by(|a, b| self.masters[*a].location.partial_cmp(&self.masters[*b].location).unwrap());
        if idx.len() == 1 {
            return (idx[0], idx[0], 0.0);
        }
        if loc <= self.masters[idx[0]].location {
            return (idx[0], idx[0], 0.0);
        }
        for w in idx.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (la, lb) = (self.masters[a].location, self.masters[b].location);
            if loc <= lb {
                let t = if (lb - la).abs() < 1e-9 { 0.0 } else { (loc - la) / (lb - la) };
                return (a, b, t);
            }
        }
        let last = *idx.last().unwrap();
        (last, last, 0.0)
    }

    pub fn var_at(&self, name: &str, loc: f64) -> Option<f64> {
        let (a, b, t) = self.bracket(loc);
        let va = *self.masters.get(a)?.vars.get(name)?;
        let vb = self.masters[b].vars.get(name).copied().unwrap_or(va);
        Some(va + (vb - va) * t)
    }

    pub fn group_of(&self, glyph: &str, side: KernSide) -> Option<&KernGroup> {
        self.kern_groups.iter().find(|g| g.side == side && g.members.iter().any(|m| m == glyph))
    }

    pub fn group(&self, name: &str, side: KernSide) -> Option<&KernGroup> {
        self.kern_groups.iter().find(|g| g.side == side && g.name == name)
    }

    /// How a letter is named in a pair when it is spaced with its group.
    pub fn class_key(&self, glyph: &str, side: KernSide) -> String {
        match self.group_of(glyph, side) {
            Some(g) => format!("@{}", g.name),
            None => glyph.to_string(),
        }
    }

    /// The pair that rules two letters. A pair for these very letters wins
    /// over one that only one of them shares, and that over group with group.
    pub fn kern_entry(&self, left: &str, right: &str) -> Option<&KernPair> {
        let (l, r) = (self.class_key(left, KernSide::First), self.class_key(right, KernSide::Second));
        [(left, right), (left, r.as_str()), (l.as_str(), right), (l.as_str(), r.as_str())]
            .iter()
            .find_map(|&(a, b)| self.kerning.iter().find(|k| k.left == a && k.right == b))
    }

    pub fn pair_value(&self, k: &KernPair, loc: f64) -> f64 {
        let (a, b, t) = self.bracket(loc);
        let va = k.values.get(a).copied().unwrap_or(0.0);
        let vb = k.values.get(b).copied().unwrap_or(va);
        va + (vb - va) * t
    }

    pub fn kern_at(&self, left: &str, right: &str, loc: f64) -> f64 {
        self.kern_entry(left, right).map_or(0.0, |k| self.pair_value(k, loc))
    }

    /// The pair an adjustment of these two letters should change.
    pub fn kern_target(&self, left: &str, right: &str) -> (String, String) {
        match self.kern_entry(left, right) {
            Some(k) => (k.left.clone(), k.right.clone()),
            None => (self.class_key(left, KernSide::First), self.class_key(right, KernSide::Second)),
        }
    }

    /// Rename one side of the pairs; a pair that already exists is kept.
    fn rename_in_pairs(&mut self, side: KernSide, from: &str, to: &str) {
        let pick = |k: &KernPair| match side {
            KernSide::First => (k.left.clone(), k.right.clone()),
            KernSide::Second => (k.right.clone(), k.left.clone()),
        };
        let taken: Vec<String> = self.kerning.iter().map(pick).filter(|p| p.0 == to).map(|p| p.1).collect();
        self.kerning.retain(|k| {
            let (this, other) = pick(k);
            this != from || !taken.contains(&other)
        });
        for k in &mut self.kerning {
            let field = match side {
                KernSide::First => &mut k.left,
                KernSide::Second => &mut k.right,
            };
            if field == from {
                *field = to.to_string();
            }
        }
    }

    /// Move a letter into a group (or out of any). A new group starts with the
    /// letter's own pairs, and a group that empties hands its pairs back.
    pub fn set_group(&mut self, glyph: &str, side: KernSide, group: Option<&str>) {
        let old = self.group_of(glyph, side).map(|g| g.name.clone());
        if old.as_deref() == group {
            return;
        }
        if let Some(old) = old {
            let mut emptied = false;
            for g in self.kern_groups.iter_mut().filter(|g| g.side == side && g.name == old) {
                g.members.retain(|m| m != glyph);
                emptied = g.members.is_empty();
            }
            if emptied {
                self.kern_groups.retain(|g| !(g.side == side && g.name == old));
                self.rename_in_pairs(side, &format!("@{old}"), glyph);
            }
        }
        let Some(name) = group else { return };
        match self.kern_groups.iter_mut().find(|g| g.side == side && g.name == name) {
            Some(g) => g.members.push(glyph.to_string()),
            None => {
                self.kern_groups.push(KernGroup { name: name.to_string(), side, members: vec![glyph.to_string()] });
                self.rename_in_pairs(side, glyph, &format!("@{name}"));
            }
        }
    }

    /// Group every letter with its accented forms, so kerning "A" also kerns
    /// "Á". Letters already grouped stay where they are. Returns how many
    /// letters joined a group.
    pub fn group_accented(&mut self) -> usize {
        let mut families: BTreeMap<char, Vec<String>> = BTreeMap::new();
        for g in &self.glyphs {
            if let Some(base) = g.ch().and_then(base_letter) {
                families.entry(base).or_default().push(g.name.clone());
            }
        }
        let mut joined = 0;
        for (base, variants) in families {
            let Some(base) = self.find_char(base).map(|i| self.glyphs[i].name.clone()) else { continue };
            for side in [KernSide::First, KernSide::Second] {
                let name = self.group_of(&base, side).map(|g| g.name.clone()).unwrap_or_else(|| base.clone());
                for member in std::iter::once(&base).chain(&variants) {
                    if self.group_of(member, side).is_none() {
                        self.set_group(member, side, Some(&name));
                        joined += 1;
                    }
                }
            }
        }
        joined
    }

    pub fn set_kern(&mut self, left: &str, right: &str, master: usize, value: f64) {
        let n = self.masters.len();
        if let Some(k) = self.kerning.iter_mut().find(|k| k.left == left && k.right == right) {
            k.values.resize(n, 0.0);
            k.values[master] = value;
        } else {
            let mut values = vec![0.0; n];
            values[master] = value;
            self.kerning.push(KernPair { left: left.into(), right: right.into(), values });
        }
    }

    pub fn add_master(&mut self, name: &str, location: f64, copy_from: usize) {
        let vars = self.masters.get(copy_from).map(|m| m.vars.clone()).unwrap_or_default();
        self.masters.push(Master { name: name.into(), location, vars });
        for g in &mut self.glyphs {
            let l = g.layers.get(copy_from).cloned().unwrap_or_else(|| Layer::empty(DEFAULT_GLYPH_WIDTH));
            g.layers.push(l);
        }
        for k in &mut self.kerning {
            let v = k.values.get(copy_from).copied().unwrap_or(0.0);
            k.values.push(v);
        }
    }

    pub fn remove_master(&mut self, mi: usize) {
        if self.masters.len() <= 1 {
            return;
        }
        self.masters.remove(mi);
        for g in &mut self.glyphs {
            if mi < g.layers.len() {
                g.layers.remove(mi);
            }
        }
        for k in &mut self.kerning {
            if mi < k.values.len() {
                k.values.remove(mi);
            }
        }
    }

    /// Glyphs whose drawing uses `name` as a component (directly).
    pub fn users_of(&self, name: &str) -> Vec<usize> {
        (0..self.glyphs.len())
            .filter(|&i| self.glyphs[i].layers.iter().any(|l| l.components.iter().any(|c| c.glyph == name)))
            .collect()
    }
}

/// The plain letter behind an accented one (the dotless i counts as an i).
pub fn base_letter(c: char) -> Option<char> {
    [("ÀÁÂÃÄÅ", 'A'), ("àáâãäå", 'a'), ("Ç", 'C'), ("ç", 'c'), ("ÈÉÊË", 'E'), ("èéêë", 'e'), ("ÌÍÎÏ", 'I'), ("ìíîïı", 'i'), ("Ñ", 'N'), ("ñ", 'n'), ("ÒÓÔÕÖ", 'O'), ("òóôõö", 'o'), ("ÙÚÛÜ", 'U'), ("ùúûü", 'u'), ("ÝŸ", 'Y'), ("ýÿ", 'y')]
        .iter()
        .find(|(set, _)| set.contains(c))
        .map(|(_, base)| *base)
}

// ---------------------------------------------------------------- interpolation

fn lerp_opt(a: &Pt, b: &Pt, t: f64) -> Pt {
    let ah = |h: Option<V2>| h.unwrap_or(a.p);
    let bh = |h: Option<V2>| h.unwrap_or(b.p);
    let has_in = a.hin.is_some() || b.hin.is_some();
    let has_out = a.hout.is_some() || b.hout.is_some();
    Pt {
        p: a.p.lerp(b.p, t),
        hin: if has_in { Some(ah(a.hin).lerp(bh(b.hin), t)) } else { None },
        hout: if has_out { Some(ah(a.hout).lerp(bh(b.hout), t)) } else { None },
        smooth: a.smooth,
    }
}

pub fn compatible(a: &Layer, b: &Layer) -> bool {
    a.contours.len() == b.contours.len()
        && a.components.len() == b.components.len()
        && a.contours.iter().zip(&b.contours).all(|(x, y)| x.pts.len() == y.pts.len())
}

/// Linear blend of two master layers (base + t * (other - base)), the
/// per-master delta model read in Glyph.get_interpolated_diff (0x1d6c08).
pub fn blend_layers(a: &Layer, b: &Layer, t: f64) -> Layer {
    if !compatible(a, b) {
        return if t < 0.5 { a.clone() } else { b.clone() };
    }
    if t <= 0.0 {
        return a.clone();
    }
    if t >= 1.0 {
        return b.clone();
    }
    Layer {
        contours: a
            .contours
            .iter()
            .zip(&b.contours)
            .map(|(ca, cb)| Contour {
                pts: ca.pts.iter().zip(&cb.pts).map(|(pa, pb)| lerp_opt(pa, pb, t)).collect(),
                closed: ca.closed,
                color: ca.color,
            })
            .collect(),
        components: a
            .components
            .iter()
            .zip(&b.components)
            .map(|(x, y)| Component { glyph: x.glyph.clone(), dx: x.dx + (y.dx - x.dx) * t, dy: x.dy + (y.dy - x.dy) * t })
            .collect(),
        left: a.left + (b.left - a.left) * t,
        right: a.right + (b.right - a.right) * t,
    }
}

pub fn layer_at(font: &Font, gi: usize, loc: f64) -> Layer {
    let g = &font.glyphs[gi];
    let (a, b, t) = font.bracket(loc);
    let la = g.layers.get(a).cloned().unwrap_or_else(|| Layer::empty(DEFAULT_GLYPH_WIDTH));
    match g.layers.get(b) {
        Some(lb) if a != b => blend_layers(&la, lb, t),
        _ => la,
    }
}

/// The final outline at a design location: own contours plus components,
/// resolved recursively so that editing a base glyph updates every user.
pub fn outline_at(font: &Font, gi: usize, loc: f64) -> (Vec<Contour>, f64, f64) {
    let l = layer_at(font, gi, loc);
    let mut out = l.contours.clone();
    resolve_components(font, &l.components, loc, v2(0.0, 0.0), 0, &mut out);
    (out, l.left, l.right)
}

pub fn outline_master(font: &Font, gi: usize, mi: usize) -> (Vec<Contour>, f64, f64) {
    let l = &font.glyphs[gi].layers[mi];
    let mut out = l.contours.clone();
    resolve_components(font, &l.components, font.masters[mi].location, v2(0.0, 0.0), 0, &mut out);
    (out, l.left, l.right)
}

fn resolve_components(font: &Font, comps: &[Component], loc: f64, off: V2, depth: usize, out: &mut Vec<Contour>) {
    if depth > 8 {
        return;
    }
    for c in comps {
        if let Some(ci) = font.find(&c.glyph) {
            let l = layer_at(font, ci, loc);
            let d = off.add(v2(c.dx, c.dy));
            for con in &l.contours {
                let mut con = con.clone();
                for p in &mut con.pts {
                    p.translate(d);
                }
                out.push(con);
            }
            resolve_components(font, &l.components, loc, d, depth + 1, out);
        }
    }
}

/// Every master layer of a glyph that is not point-compatible with master 0.
pub fn incompatible_masters(font: &Font, gi: usize) -> Vec<usize> {
    let g = &font.glyphs[gi];
    (1..g.layers.len()).filter(|&i| !compatible(&g.layers[0], &g.layers[i])).collect()
}
