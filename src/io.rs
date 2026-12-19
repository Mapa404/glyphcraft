//! Project files (JSON), importing TTF/OTF outlines, and user settings.

use crate::i18n::{Msg, T};
use crate::model::*;
use crate::sample::glyph_name;
use std::path::{Path, PathBuf};

/// Write to a temporary file next to the target and rename it over, so that a
/// crash halfway never leaves a broken file.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".parcial");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

pub fn save(font: &Font, path: &Path) -> Result<(), String> {
    let s = serde_json::to_string_pretty(font).map_err(|e| e.to_string())?;
    write_atomic(path, s.as_bytes())
}

pub fn load(path: &Path) -> Result<Font, Msg> {
    let s = std::fs::read_to_string(path).map_err(Msg::raw)?;
    serde_json::from_str(&s).map_err(|e| Msg::Text(T::NotAProject, vec![("error", Msg::raw(e))]))
}

struct Builder {
    contours: Vec<Contour>,
    cur: Vec<Pt>,
    s: f64,
}

impl Builder {
    fn p(&self, x: f32, y: f32) -> V2 {
        v2(x as f64 * self.s, y as f64 * self.s)
    }
    fn close_cur(&mut self) {
        if self.cur.len() > 1 {
            // drop duplicated closing point
            let first = self.cur[0].p;
            let last = self.cur.last().unwrap().p;
            if (first.x - last.x).abs() < 1e-6 && (first.y - last.y).abs() < 1e-6 {
                let l = self.cur.pop().unwrap();
                self.cur[0].hin = l.hin;
            }
            self.contours.push(Contour { pts: std::mem::take(&mut self.cur), closed: true, color: None });
        } else {
            self.cur.clear();
        }
    }
}

impl ttf_parser::OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close_cur();
        let p = self.p(x, y);
        self.cur.push(Pt { p, hin: None, hout: None, smooth: false });
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.cur.push(Pt { p, hin: None, hout: None, smooth: false });
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let q = self.p(x1, y1);
        let p = self.p(x, y);
        let p0 = self.cur.last().map(|l| l.p).unwrap_or(p);
        let c1 = p0.add(q.sub(p0).mul(2.0 / 3.0));
        let c2 = p.add(q.sub(p).mul(2.0 / 3.0));
        if let Some(l) = self.cur.last_mut() {
            l.hout = Some(c1);
        }
        self.cur.push(Pt { p, hin: Some(c2), hout: None, smooth: false });
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let c1 = self.p(x1, y1);
        let c2 = self.p(x2, y2);
        let p = self.p(x, y);
        if let Some(l) = self.cur.last_mut() {
            l.hout = Some(c1);
        }
        self.cur.push(Pt { p, hin: Some(c2), hout: None, smooth: false });
    }
    fn close(&mut self) {
        self.close_cur();
    }
}

/// Import outlines of an installed/exported TTF or OTF into a master.
pub fn import_font_file(font: &mut Font, path: &Path, master: usize) -> Result<usize, Msg> {
    let data = std::fs::read(path).map_err(Msg::raw)?;
    let face = ttf_parser::Face::parse(&data, 0).map_err(|e| Msg::Text(T::FontUnreadable, vec![("error", Msg::raw(e))]))?;
    let s = 100.0 / face.units_per_em() as f64;
    let mut count = 0;
    let mut chars: Vec<char> = vec![];
    if let Some(cmap) = face.tables().cmap {
        for st in cmap.subtables {
            if st.is_unicode() {
                st.codepoints(|c| {
                    if let Some(ch) = char::from_u32(c) {
                        chars.push(ch);
                    }
                });
            }
        }
    }
    chars.sort();
    chars.dedup();
    for ch in chars {
        let Some(gid) = face.glyph_index(ch) else { continue };
        let mut b = Builder { contours: vec![], cur: vec![], s };
        face.outline_glyph(gid, &mut b);
        b.close_cur();
        let adv = face.glyph_hor_advance(gid).unwrap_or(0) as f64 * s;
        let gi = match font.find_char(ch) {
            Some(i) => i,
            None => {
                let g = font.new_glyph(&glyph_name(ch), Some(ch as u32));
                font.glyphs.push(g);
                font.glyphs.len() - 1
            }
        };
        let layer = &mut font.glyphs[gi].layers[master];
        layer.contours = b.contours;
        layer.components.clear();
        layer.left = 0.0;
        layer.right = adv;
        count += 1;
    }
    Ok(count)
}

/// The settings folder: the one asked for with GLYPHCRAFT_CONFIG_DIR, a
/// throwaway one for checks, or the real one (bringing over what was saved
/// under the app's previous name the first time).
pub fn config_dir(check_run: bool) -> PathBuf {
    let d = if let Some(d) = std::env::var_os("GLYPHCRAFT_CONFIG_DIR") {
        PathBuf::from(d)
    } else if check_run {
        std::env::temp_dir().join(format!("glyphcraft-check-{}", std::process::id()))
    } else {
        let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
        let (base, name, old) = if cfg!(target_os = "macos") {
            (home.join("Library/Application Support"), "GlyphCraft", "TallerTipografico")
        } else {
            (home.join(".config"), "glyphcraft", "taller-tipografico")
        };
        migrate_settings(&base.join(old), &base.join(name));
        base.join(name)
    };
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Copy settings and scripts from the old folder, once. The old folder is left
/// untouched and nothing already in the new one is overwritten.
pub fn migrate_settings(old: &Path, new: &Path) {
    let marker = new.join("migrado");
    if marker.exists() || !old.is_dir() {
        return;
    }
    let mut files = vec![PathBuf::from("settings.json")];
    if let Ok(entries) = std::fs::read_dir(old.join("scripts")) {
        files.extend(entries.flatten().filter(|e| e.path().is_file()).map(|e| Path::new("scripts").join(e.file_name())));
    }
    if std::fs::create_dir_all(new.join("scripts")).is_err() {
        return;
    }
    let mut complete = true;
    for rel in files {
        let (from, to) = (old.join(&rel), new.join(&rel));
        if !from.is_file() || to.exists() {
            continue;
        }
        let Ok(data) = std::fs::read(&from) else {
            complete = false;
            continue;
        };
        let data = match String::from_utf8(data) {
            Ok(text) => text.replacen("# Script para Taller Tipográfico", "# Script para GlyphCraft", 1).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        complete &= write_atomic(&to, &data).is_ok();
    }
    if complete {
        let _ = std::fs::write(marker, "Ajustes y scripts copiados desde TallerTipografico.\n");
    }
}
