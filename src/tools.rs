//! Automatic work: outline filters, auto-hinting for small sizes, and
//! user scripts (Python) that read and rewrite the font.

use crate::geom;
use crate::i18n::{self, t, t_in, Lang, Msg, T};
use crate::model::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    Bold,
    Thin,
    Slant,
    RoundCoords,
    Reverse,
    FixDirection,
    RemoveDuplicates,
    Scale110,
    Scale90,
    Mirror,
}

/// Each filter with its name and its explanation.
pub const FILTERS: [(Filter, T, T); 10] = [
    (Filter::Bold, T::FilterBold, T::FilterBoldTip),
    (Filter::Thin, T::FilterThin, T::FilterThinTip),
    (Filter::Slant, T::FilterSlant, T::FilterSlantTip),
    (Filter::RoundCoords, T::FilterRound, T::FilterRoundTip),
    (Filter::Reverse, T::FilterReverse, T::FilterReverseTip),
    (Filter::FixDirection, T::FilterFix, T::FilterFixTip),
    (Filter::RemoveDuplicates, T::FilterDoubled, T::FilterDoubledTip),
    (Filter::Scale110, T::FilterGrow, T::FilterGrowTip),
    (Filter::Scale90, T::FilterShrink, T::FilterShrinkTip),
    (Filter::Mirror, T::FilterMirror, T::FilterMirrorTip),
];

fn map_pts(l: &mut Layer, f: impl Fn(V2) -> V2) {
    for c in &mut l.contours {
        for p in &mut c.pts {
            p.p = f(p.p);
            p.hin = p.hin.map(&f);
            p.hout = p.hout.map(&f);
        }
    }
}

fn offset(l: &mut Layer, d: f64) {
    for c in &mut l.contours {
        let n = c.pts.len();
        if n < 3 {
            continue;
        }
        let orig = c.pts.clone();
        for i in 0..n {
            let p = &orig[i];
            let prev = &orig[(i + n - 1) % n];
            let next = &orig[(i + 1) % n];
            let tin = p.p.sub(p.hin.unwrap_or(prev.hout.unwrap_or(prev.p)));
            let tout = p.hout.unwrap_or(next.hin.unwrap_or(next.p)).sub(p.p);
            let nrm = |t: V2| {
                let l = t.len();
                if l < 1e-9 {
                    v2(0.0, 0.0)
                } else {
                    v2(-t.y / l, t.x / l)
                }
            };
            let a = nrm(tin);
            let b = nrm(tout);
            let mut m = a.add(b);
            let ml = m.len();
            if ml < 1e-9 {
                m = a;
            } else {
                m = m.mul(1.0 / ml);
            }
            let cos = (m.x * a.x + m.y * a.y).max(0.35);
            let delta = m.mul(d / cos);
            c.pts[i].translate(delta);
        }
    }
}

pub fn apply_filter(l: &mut Layer, f: Filter, grid: f64) {
    match f {
        Filter::Bold => {
            offset(l, 1.0);
            l.left -= 1.0; // TransformTask auto_bold_keep_spacing (0x5c5e7c)
            l.right += 1.0;
        }
        Filter::Thin => {
            offset(l, -1.0);
            l.left += 1.0;
            l.right -= 1.0;
        }
        Filter::Slant => {
            let t = 12f64.to_radians().tan();
            map_pts(l, |p| v2(p.x + p.y * t, p.y));
        }
        Filter::RoundCoords => {
            let g = grid.max(0.01);
            map_pts(l, |p| v2((p.x / g).round() * g, (p.y / g).round() * g));
        }
        Filter::Reverse => {
            for c in &mut l.contours {
                geom::reverse(c);
            }
        }
        Filter::FixDirection => fix_direction(l),
        Filter::RemoveDuplicates => {
            for c in &mut l.contours {
                let mut out: Vec<Pt> = vec![];
                for p in c.pts.drain(..) {
                    if let Some(last) = out.last_mut() {
                        if last.p.sub(p.p).len() < 0.01 {
                            last.hout = p.hout;
                            continue;
                        }
                    }
                    out.push(p);
                }
                c.pts = out;
            }
            l.contours.retain(|c| !c.pts.is_empty());
        }
        Filter::Scale110 | Filter::Scale90 => {
            let k = if f == Filter::Scale110 { 1.1 } else { 0.9 };
            let cx = (l.left + l.right) / 2.0;
            map_pts(l, |p| v2(cx + (p.x - cx) * k, p.y * k));
            let w = (l.right - l.left) * k;
            l.left = cx - w / 2.0;
            l.right = cx + w / 2.0;
        }
        Filter::Mirror => {
            let cx = (l.left + l.right) / 2.0;
            map_pts(l, |p| v2(2.0 * cx - p.x, p.y));
            for c in &mut l.contours {
                geom::reverse(c);
            }
        }
    }
}

fn point_in(poly: &[V2], p: V2) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn fix_direction(l: &mut Layer) {
    let polys: Vec<Vec<V2>> = l.contours.iter().map(|c| geom::flatten(c, 6)).collect();
    for i in 0..l.contours.len() {
        let Some(&p) = polys[i].first() else { continue };
        let depth = (0..polys.len()).filter(|&j| j != i && point_in(&polys[j], p)).count();
        let cw = geom::area(&l.contours[i]) < 0.0;
        let want_cw = depth % 2 == 0;
        if cw != want_cw {
            geom::reverse(&mut l.contours[i]);
        }
    }
}

// ------------------------------------------------------------------ hinting

/// Auto-hint preview: snaps alignment zones (baseline, x-height, caps,
/// descender) to whole pixels at `ppem` and moves the points between them
/// proportionally. PostScript mode also flattens overshoots (blue zones).
pub fn hint_contours(contours: &[Contour], ppem: f64, m: &Metrics, mode: HintMode) -> Vec<Contour> {
    if mode == HintMode::None {
        return contours.to_vec();
    }
    let px = 100.0 / ppem; // units per pixel
    let mut zones = vec![m.bottom_limit, m.descender, m.base, m.xheight, m.cap, m.top_limit];
    zones.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let snapped: Vec<f64> = zones.iter().map(|z| (z / px).round() * px).collect();
    let overshoot: f64 = if mode == HintMode::PostScriptAuto { 2.0 } else { 0.0 };
    let map_y = |y: f64| -> f64 {
        // overshoot suppression
        for (z, s) in zones.iter().zip(&snapped) {
            if overshoot > 0.0 && (y - z).abs() <= overshoot.max(px * 0.4) {
                return *s;
            }
        }
        if y <= zones[0] {
            return y - zones[0] + snapped[0];
        }
        for k in 0..zones.len() - 1 {
            if y <= zones[k + 1] {
                let t = (y - zones[k]) / (zones[k + 1] - zones[k]).max(1e-9);
                let v = snapped[k] + t * (snapped[k + 1] - snapped[k]);
                return if mode == HintMode::TrueTypeAuto { (v / px).round() * px } else { v };
            }
        }
        y - zones[zones.len() - 1] + snapped[zones.len() - 1]
    };
    let map_x = |x: f64| if mode == HintMode::TrueTypeAuto { (x / px).round() * px } else { x };
    contours
        .iter()
        .map(|c| {
            let mut c = c.clone();
            for p in &mut c.pts {
                let f = |v: V2| v2(map_x(v.x), map_y(v.y));
                let np = f(p.p);
                let d = np.sub(p.p);
                p.hin = p.hin.map(|h| v2(h.x + d.x, map_y(h.y)));
                p.hout = p.hout.map(|h| v2(h.x + d.x, map_y(h.y)));
                p.p = np;
            }
            c
        })
        .collect()
}

// ------------------------------------------------------------------ scripts

pub fn scripts_dir(cfg: &Path) -> PathBuf {
    let d = cfg.join("scripts");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// (name, body, body written by earlier versions) of each example script.
const EXAMPLES: [(T, T, Option<&str>); 3] = [
    (T::ExampleEmptyName, T::ExampleEmptyBody, Some(i18n::OLD_EXAMPLE_EMPTY)),
    (T::ExampleRoundName, T::ExampleRoundBody, None),
    (T::ExampleSpaceName, T::ExampleSpaceBody, Some(i18n::OLD_EXAMPLE_SPACE)),
];

fn script(body: &str, lang: Lang) -> String {
    format!("{}\n{body}", t_in(T::ScriptHeader, lang))
}

/// Is the file at `path` still exactly an example as the app wrote it?
fn untouched(path: &Path, body: T, old: Option<&str>) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    text == script(t_in(body, Lang::Es), Lang::Es) || text == script(t_in(body, Lang::En), Lang::En) || old.is_some_and(|b| text == script(b, Lang::Es))
}

/// Keep the example scripts in the language of the interface. Only copies the
/// person never edited change: a script of theirs is left as it is, and so is
/// `keep`, the one being edited. Returns the files that changed name.
pub fn sync_example_scripts(cfg: &Path, keep: Option<&Path>) -> Vec<(PathBuf, PathBuf)> {
    let d = scripts_dir(cfg);
    let lang = i18n::lang();
    let other = if lang == Lang::Es { Lang::En } else { Lang::Es };
    let mut renamed = vec![];
    for (name, body, old) in EXAMPLES {
        let here = d.join(t_in(name, lang));
        let there = d.join(t_in(name, other));
        if keep.is_some_and(|k| k == here || k == there) {
            continue;
        }
        if untouched(&there, body, old) {
            if !here.exists() {
                if std::fs::rename(&there, &here).is_err() {
                    continue;
                }
            } else {
                let _ = std::fs::remove_file(&there);
            }
            renamed.push((there, here.clone()));
        }
        if !here.exists() || untouched(&here, body, old) {
            let _ = std::fs::write(&here, script(t_in(body, lang), lang));
        }
    }
    renamed
}

pub fn list_scripts(cfg: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(scripts_dir(cfg))
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().map(|e| e == "py").unwrap_or(false)).collect())
        .unwrap_or_default();
    v.sort();
    v
}

pub fn new_script_template() -> String {
    script(t(T::NewScriptBody), i18n::lang())
}

/// Run a script on a copy of the font. Returns (output, changed font).
pub fn run_script(font: &Font, script: &Path) -> Result<(Msg, Option<Font>), Msg> {
    let tmp = std::env::temp_dir().join(format!("glyphcraft-{}.json", std::process::id()));
    let before = serde_json::to_string(font).map_err(Msg::raw)?;
    std::fs::write(&tmp, &before).map_err(Msg::raw)?;
    let out = std::process::Command::new("python3")
        .arg(script)
        .arg(&tmp)
        .output()
        .map_err(|e| Msg::Text(T::PythonFailed, vec![("error", Msg::raw(e))]))?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        text.push_str("\n");
        text.push_str(&err);
    }
    let after = std::fs::read_to_string(&tmp).unwrap_or_default();
    let _ = std::fs::remove_file(&tmp);
    if !out.status.success() {
        return Ok((Msg::Text(T::ScriptFailed, vec![("output", Msg::Raw(text))]), None));
    }
    if after != before {
        match serde_json::from_str::<Font>(&after) {
            Ok(f) => return Ok((Msg::Raw(text), Some(f))),
            Err(e) => return Ok((Msg::Lines(vec![Msg::Raw(text), Msg::Text(T::BadJson, vec![("error", Msg::raw(e))])]), None)),
        }
    }
    Ok((Msg::Raw(text), None))
}
