//! Tests that drive the whole app without a window: real frames, real clicks.
//! Everything they write goes under target/test-tmp.

use crate::app::{App, Tab, ThemeKind, Tool};
use crate::theme::{contrast, Theme};
use crate::edit::View;
use crate::model::*;
use crate::session::{self, Answer, Pending, AUTOSAVE_EVERY};
use crate::{io, sample};
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, ViewportCommand};
use std::path::PathBuf;

pub fn tmp(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp").join(format!("{name}-{stamp}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub struct Harness {
    pub ctx: egui::Context,
    pub app: App,
    time: f64,
}

impl Harness {
    pub fn new(cfg: PathBuf) -> Harness {
        let ctx = egui::Context::default();
        let app = App::create(&ctx, cfg, None);
        let mut h = Harness { ctx, app, time: 0.0 };
        h.frames(3);
        h
    }

    pub fn run(&mut self, events: Vec<Event>, close: bool) -> Vec<ViewportCommand> {
        self.time += 0.1;
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1360.0, 860.0))), time: Some(self.time), events, ..Default::default() };
        if close {
            input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        }
        let app = &mut self.app;
        let out = self.ctx.run(input, |c| app.frame(c));
        out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default()
    }

    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.run(vec![], false);
        }
    }

    pub fn rect(&self, id: &str) -> Rect {
        self.ctx.data(|d| d.get_temp::<Rect>(egui::Id::new(id))).unwrap_or_else(|| panic!("no rect for {id}"))
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    pub fn click(&mut self, at: Pos2) {
        self.run(vec![Event::PointerMoved(at)], false);
        self.run(vec![Self::button(at, true)], false);
        self.run(vec![Self::button(at, false)], false);
        self.frames(1);
    }

    pub fn drag(&mut self, from: Pos2, by: egui::Vec2) {
        self.run(vec![Event::PointerMoved(from)], false);
        self.run(vec![Self::button(from, true)], false);
        for k in 1..=8 {
            self.run(vec![Event::PointerMoved(from + by * (k as f32 / 8.0))], false);
        }
        self.run(vec![Self::button(from + by, false)], false);
        self.frames(2);
    }

    /// Where a point of the open glyph is on screen.
    pub fn on_canvas(&self, p: V2) -> Pos2 {
        let r = self.rect("lienzo");
        let view = View { origin: egui::pos2(r.center().x + self.app.pan.x as f32, r.center().y + self.app.pan.y as f32), zoom: self.app.zoom };
        view.to_screen(p)
    }

    pub fn open_glyph(&mut self, name: &str) -> usize {
        let gi = self.app.font.find(name).unwrap();
        self.app.open_tab(Tab::Glyph(gi));
        self.app.tool = Tool::Point;
        self.frames(4);
        gi
    }

    pub fn change_something(&mut self) {
        self.app.checkpoint();
        self.app.font.glyphs[0].layers[0].right += 1.0;
    }
}

fn json(f: &Font) -> String {
    session::font_json(f)
}

// ------------------------------------------------------------ undo

#[test]
fn a_click_without_moving_adds_no_undo_step() {
    let mut h = Harness::new(tmp("click"));
    let gi = h.open_glyph("H");
    let before = json(&h.app.font);
    let at = h.on_canvas(h.app.font.glyphs[gi].layers[0].contours[0].pts[1].p);
    h.click(at);
    assert!(!h.app.sel.is_empty(), "the point got selected");
    assert_eq!(h.app.undo.len(), 0);
    // nor does a hand that trembles by a pixel or two
    h.drag(at, egui::vec2(1.5, 1.0));
    assert_eq!(h.app.undo.len(), 0);
    assert_eq!(json(&h.app.font), before);
    assert!(!h.app.unsaved());
}

#[test]
fn dragging_a_point_is_one_undo_step() {
    let mut h = Harness::new(tmp("drag-point"));
    let gi = h.open_glyph("H");
    let before = json(&h.app.font);
    let at = h.on_canvas(h.app.font.glyphs[gi].layers[0].contours[0].pts[1].p);
    h.drag(at, egui::vec2(-60.0, 40.0));
    assert_ne!(json(&h.app.font), before);
    assert_eq!(h.app.undo.len(), 1);
    h.app.do_undo();
    assert_eq!(json(&h.app.font), before);
}

#[test]
fn dragging_a_number_is_one_undo_step() {
    let mut h = Harness::new(tmp("drag-number"));
    let gi = h.open_glyph("H");
    let before = json(&h.app.font);
    let width = h.app.font.glyphs[gi].layers[0].width();
    let at = h.rect("campo-ancho").center();
    h.drag(at, egui::vec2(80.0, 0.0));
    assert!(h.app.font.glyphs[gi].layers[0].width() > width + 5.0);
    assert_eq!(h.app.undo.len(), 1);
    // a second drag is a second step
    let at = h.rect("campo-ancho").center();
    h.drag(at, egui::vec2(-20.0, 0.0));
    assert_eq!(h.app.undo.len(), 2);
    h.app.do_undo();
    h.app.do_undo();
    assert_eq!(json(&h.app.font), before);
}

#[test]
fn dragging_a_number_in_font_info_can_be_undone_in_one_step() {
    let mut h = Harness::new(tmp("drag-info"));
    h.app.open_tab(Tab::Info);
    h.frames(3);
    let at = h.rect("campo-upm").center();
    h.drag(at, egui::vec2(60.0, 0.0));
    assert_ne!(h.app.font.units_per_em, 1024);
    assert_eq!(h.app.undo.len(), 1);
    h.app.do_undo();
    assert_eq!(h.app.font.units_per_em, 1024);
}

// ------------------------------------------------------------ unsaved changes

#[test]
fn closing_asks_only_when_something_changed() {
    let mut h = Harness::new(tmp("close-clean"));
    assert!(!h.run(vec![], true).contains(&ViewportCommand::CancelClose));
    assert!(h.app.pending.is_none());

    let mut h = Harness::new(tmp("close-dirty"));
    h.change_something();
    assert!(h.run(vec![], true).contains(&ViewportCommand::CancelClose));
    assert_eq!(h.app.pending, Some(Pending::Close));
    h.app.answer(Answer::Cancel, &h.ctx.clone());
    assert!(h.app.pending.is_none() && h.app.unsaved());

    h.run(vec![], true);
    h.app.answer(Answer::Discard, &h.ctx.clone());
    assert!(h.run(vec![], false).contains(&ViewportCommand::Close));
    assert!(!h.run(vec![], true).contains(&ViewportCommand::CancelClose));
}

#[test]
fn the_save_button_saves_and_then_closes() {
    let dir = tmp("close-save");
    let mut h = Harness::new(dir.join("cfg"));
    h.app.path = Some(dir.join("mia.tipo"));
    h.change_something();
    h.run(vec![], true);
    h.app.answer(Answer::Save, &h.ctx.clone());
    assert!(h.app.allow_close && !h.app.unsaved());
    assert_eq!(json(&io::load(&dir.join("mia.tipo")).unwrap()), json(&h.app.font));
}

#[test]
fn a_new_font_asks_first_and_starts_a_clean_history() {
    let mut h = Harness::new(tmp("new"));
    h.change_something();
    let edited = json(&h.app.font);
    h.app.request(Pending::New, &h.ctx.clone());
    assert_eq!(h.app.pending, Some(Pending::New));
    assert_eq!(json(&h.app.font), edited, "nothing replaced before the answer");
    h.app.answer(Answer::Discard, &h.ctx.clone());
    assert_ne!(json(&h.app.font), edited);
    assert!(h.app.undo.is_empty() && h.app.path.is_none() && !h.app.unsaved());
    h.frames(2);
}

#[test]
fn the_question_also_shows_for_opening_another_project() {
    let mut h = Harness::new(tmp("open"));
    h.change_something();
    h.app.request(Pending::Open, &h.ctx.clone());
    assert_eq!(h.app.pending, Some(Pending::Open));
    h.frames(2);
    h.app.answer(Answer::Cancel, &h.ctx.clone());
    assert!(h.app.pending.is_none() && h.app.unsaved());
}

// ------------------------------------------------------------ autosave

#[test]
fn autosave_goes_aside_and_is_offered_after_a_crash() {
    let dir = tmp("autosave");
    let project = dir.join("proyecto.tipo");
    io::save(&sample::sample_font(), &project).unwrap();
    let on_disk = std::fs::read(&project).unwrap();
    let cfg = dir.join("cfg");

    let mut h = Harness::new(cfg.clone());
    h.app.open_path(project.clone());
    h.change_something();
    let edited = json(&h.app.font);
    assert!(!h.app.autosave.file.exists(), "not before a minute has passed");
    h.app.autosave.last_run -= AUTOSAVE_EVERY;
    h.frames(1);
    assert!(h.app.autosave.file.exists());
    assert_eq!(std::fs::read(&project).unwrap(), on_disk, "the project is not touched");
    // while that run is alive nobody else offers to recover it
    assert!(session::find_recoveries(&cfg).is_empty());

    drop(h); // the app dies without a goodbye
    let mut h = Harness::new(cfg.clone());
    assert_eq!(h.app.recoveries.len(), 1);
    let r = h.app.recoveries.remove(0);
    h.app.recover(&r);
    assert_eq!(json(&h.app.font), edited);
    assert_eq!(h.app.path.as_deref(), Some(project.as_path()));
    assert!(h.app.unsaved());
    assert!(!r.file.exists() && h.app.autosave.file.exists());
}

#[test]
fn a_clean_exit_leaves_nothing_and_a_forced_one_keeps_the_work() {
    let cfg = tmp("exit");
    let mut h = Harness::new(cfg.clone());
    h.app.finish();
    drop(h);
    assert!(session::find_recoveries(&cfg).is_empty());

    // closed from the Dock with unsaved work
    let mut h = Harness::new(cfg.clone());
    h.change_something();
    h.app.finish();
    drop(h);
    assert_eq!(session::find_recoveries(&cfg).len(), 1);

    // "No guardar" really throws it away
    let cfg = tmp("exit-discard");
    let mut h = Harness::new(cfg.clone());
    h.change_something();
    h.app.write_autosave();
    h.run(vec![], true);
    h.app.answer(Answer::Discard, &h.ctx.clone());
    h.app.finish();
    drop(h);
    assert!(session::find_recoveries(&cfg).is_empty());
}

// ------------------------------------------------------------ files

#[test]
fn settings_and_scripts_are_copied_from_the_old_folder() {
    let dir = tmp("migrate");
    let (old, new) = (dir.join("TallerTipografico"), dir.join("GlyphCraft"));
    std::fs::create_dir_all(old.join("scripts")).unwrap();
    std::fs::write(old.join("settings.json"), "{\"a\":1}").unwrap();
    std::fs::write(old.join("scripts/mio.py"), "# Script para Taller Tipográfico\nprint(1)\n").unwrap();
    std::fs::write(old.join("scripts/repetido.py"), "viejo").unwrap();
    std::fs::create_dir_all(new.join("scripts")).unwrap();
    std::fs::write(new.join("scripts/repetido.py"), "nuevo").unwrap();

    io::migrate_settings(&old, &new);
    assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "{\"a\":1}");
    assert_eq!(std::fs::read_to_string(new.join("scripts/mio.py")).unwrap(), "# Script para GlyphCraft\nprint(1)\n");
    assert_eq!(std::fs::read_to_string(new.join("scripts/repetido.py")).unwrap(), "nuevo");
    // the original stays as it was
    assert_eq!(std::fs::read_to_string(old.join("scripts/mio.py")).unwrap(), "# Script para Taller Tipográfico\nprint(1)\n");
    // and a script deleted later does not come back
    std::fs::rename(new.join("scripts/mio.py"), new.join("scripts/borrado.bak")).unwrap();
    io::migrate_settings(&old, &new);
    assert!(!new.join("scripts/mio.py").exists());
}

#[test]
fn projects_saved_before_these_changes_still_open() {
    let f = io::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/proyecto_v1.tipo")).unwrap();
    assert_eq!(f.glyphs.len(), 104);
    assert!(f.kerning.iter().any(|k| k.left == "A" && k.right == "V" && k.values == vec![-5.0, -7.0]));
    assert!(f.find("eacute").is_some() && f.masters.len() == 2);
}

// ------------------------------------------------------------ contours

fn contours(h: &Harness, gi: usize, mi: usize) -> usize {
    h.app.font.glyphs[gi].layers[mi].contours.len()
}

#[test]
fn contours_can_be_copied_pasted_and_duplicated_inside_and_between_letters() {
    let mut h = Harness::new(tmp("clip"));
    let hh = h.open_glyph("H");
    let start = contours(&h, hh, 0);
    let at = h.on_canvas(h.app.font.glyphs[hh].layers[0].contours[0].pts[1].p);
    h.click(at);
    h.run(vec![Event::Copy], false);
    h.run(vec![Event::Paste("GlyphCraft".into())], false);
    assert_eq!((contours(&h, hh, 0), contours(&h, hh, 1)), (start + 1, start + 1), "one more in every master");
    assert!(incompatible_masters(&h.app.font, hh).is_empty());
    let layer = &h.app.font.glyphs[hh].layers[0];
    assert_ne!(layer.contours[0].pts[0].p, layer.contours[start].pts[0].p, "not hidden on top of the original");
    assert_eq!(h.app.undo.len(), 1);

    // into another letter: same place, and each master gets its own version
    let ee = h.open_glyph("o");
    let had = contours(&h, ee, 0);
    h.run(vec![Event::Paste("GlyphCraft".into())], false);
    for m in 0..2 {
        let got = &h.app.font.glyphs[ee].layers[m].contours;
        assert_eq!(got.len(), had + 1);
        assert_eq!(got[had].pts[0].p, h.app.font.glyphs[hh].layers[m].contours[0].pts[0].p);
    }
    // duplicate what is now selected
    h.app.duplicate_contours();
    assert_eq!(contours(&h, ee, 0), had + 2);
    h.app.do_undo();
    h.app.do_undo();
    assert_eq!(contours(&h, ee, 0), had);
}

#[test]
fn cutting_removes_the_shape_and_keeps_it_for_pasting() {
    let mut h = Harness::new(tmp("cut"));
    let gi = h.open_glyph("H");
    let start = contours(&h, gi, 0);
    let at = h.on_canvas(h.app.font.glyphs[gi].layers[0].contours[0].pts[1].p);
    h.click(at);
    h.run(vec![Event::Cut], false);
    assert_eq!((contours(&h, gi, 0), contours(&h, gi, 1)), (start - 1, start - 1));
    h.run(vec![Event::Paste("GlyphCraft".into())], false);
    assert_eq!((contours(&h, gi, 0), contours(&h, gi, 1)), (start, start));
    assert_eq!(h.app.undo.len(), 2);
}

// ------------------------------------------------------------ kerning groups

#[test]
fn kerning_a_grouped_letter_moves_the_whole_group_unless_a_pair_has_its_own_value() {
    let mut h = Harness::new(tmp("groups"));
    h.app.open_tab(Tab::Kerning);
    h.app.kern_text = "ÁV".into();
    h.app.kern_sel = Some(1);
    h.frames(3);
    let before = h.app.font.kern_at("A", "V", 300.0);
    let key = |k| Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    h.run(vec![key(egui::Key::ArrowRight)], false);
    assert_eq!(h.app.font.kern_at("aacute", "V", 300.0), 0.0);
    assert_eq!(h.app.font.kern_at("Aacute", "V", 300.0), before + 1.0);
    assert_eq!(h.app.font.kern_at("A", "V", 300.0), before + 1.0, "A follows Á: they are one group");

    // a pair of its own wins over the group, without touching the others
    h.app.font.set_kern("Aacute", "V", 0, -20.0);
    assert_eq!(h.app.font.kern_at("Aacute", "V", 300.0), -20.0);
    assert_eq!(h.app.font.kern_at("A", "V", 300.0), before + 1.0);
    h.run(vec![key(egui::Key::ArrowLeft)], false);
    assert_eq!(h.app.font.kern_at("Aacute", "V", 300.0), -21.0);
    assert_eq!(h.app.font.kern_at("A", "V", 300.0), before + 1.0);
}

#[test]
fn leaving_and_dissolving_a_group_keeps_the_kerning() {
    let mut f = sample::sample_font();
    let a_v = f.kern_at("A", "V", 300.0);
    f.set_group("Aacute", KernSide::First, None);
    assert_eq!(f.kern_at("Aacute", "V", 300.0), 0.0);
    assert_eq!(f.kern_at("A", "V", 300.0), a_v);
    f.set_group("A", KernSide::First, None);
    assert!(f.group("A", KernSide::First).is_none());
    assert_eq!(f.kern_at("A", "V", 300.0), a_v, "the pair went back to the letter");
}

#[test]
fn an_old_project_has_no_groups_until_asked() {
    let text = include_str!("../testdata/proyecto_v1.tipo");
    let mut f: Font = serde_json::from_str(text).unwrap();
    assert!(f.kern_groups.is_empty());
    assert_eq!(f.kern_at("Aacute", "V", 300.0), 0.0);
    assert!(f.group_accented() > 0);
    assert_eq!(f.kern_at("Aacute", "V", 300.0), f.kern_at("A", "V", 300.0));
    assert_eq!(f.kern_at("A", "V", 300.0), -5.0);
    assert_eq!(f.group_accented(), 0, "asking twice changes nothing");
}

// ------------------------------------------------------------ colours and marks

#[test]
fn the_colours_have_enough_contrast() {
    for (name, kind) in [("oscuro", ThemeKind::Dark), ("claro", ThemeKind::Bright), ("alto contraste", ThemeKind::HighContrast)] {
        let t = Theme::get(kind);
        for (what, fg, bg, least) in t.pairs() {
            let got = contrast(fg, bg);
            assert!(got >= least, "{name}, {what}: {got:.2}:1, needs {least}:1 ({fg:?} on {bg:?})");
        }
    }
}

#[test]
fn colours_are_only_written_down_in_the_theme() {
    for (file, text) in [("app.rs", include_str!("app.rs")), ("views.rs", include_str!("views.rs")), ("edit.rs", include_str!("edit.rs")), ("kern_panel.rs", include_str!("kern_panel.rs")), ("session.rs", include_str!("session.rs")), ("widgets.rs", include_str!("widgets.rs"))] {
        for line in text.lines() {
            // the colours of a colour font are the person's own data
            let written = ["from_gray", "from_rgba", "from_rgb(", "Color32::BLACK"].iter().any(|k| line.contains(k));
            assert!(!written || line.contains("c[0]") || line.contains("from_rgba_unmultiplied([w, h]"), "{file}: {line}");
        }
    }
}

#[test]
fn every_symbol_on_screen_has_a_drawing_in_the_interface_font() {
    let h = Harness::new(tmp("glyphs"));
    let mut missing = vec![];
    let id = egui::FontId::proportional(14.0);
    for text in [include_str!("app.rs"), include_str!("views.rs"), include_str!("edit.rs"), include_str!("kern_panel.rs"), include_str!("session.rs"), include_str!("clipboard.rs"), include_str!("tools.rs"), include_str!("i18n.rs")] {
        for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for c in line.chars().filter(|c| !c.is_ascii()) {
                if !h.ctx.fonts(|f| f.has_glyph(&id, c)) && !missing.contains(&c) {
                    missing.push(c);
                }
            }
        }
    }
    for c in sample::charset() {
        assert!(h.ctx.fonts(|f| f.has_glyph(&id, c)), "the grid cannot show {c}");
    }
    assert!(missing.is_empty(), "these would show as empty boxes: {missing:?}");
}

#[test]
fn guide_labels_never_cover_each_other() {
    let widths = [78.0, 62.0, 42.0, 52.0, 74.0, 72.0];
    let metrics = Metrics::default();
    let ys = [metrics.top_limit, metrics.cap, metrics.xheight, metrics.base, metrics.descender, metrics.bottom_limit];
    for zoom in [0.3, 1.0, 3.0, 6.0, 12.0, 40.0] {
        let guides: Vec<(f32, f32)> = ys.iter().zip(widths).map(|(y, w)| (500.0 - (*y * zoom) as f32, w)).collect();
        // the letter's name in the corner is one more thing to keep clear of
        let title = Rect::from_min_size(Pos2::new(6.0, guides[0].0 - 10.0), egui::vec2(60.0, 20.0));
        let mut boxes: Vec<Rect> = guides.iter().zip(crate::edit::guide_label_offsets(&guides, &[title])).map(|(&(y, w), x)| Rect::from_min_size(Pos2::new(x, y - 16.0), egui::vec2(w, 14.0))).collect();
        boxes.push(title);
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                assert!(!boxes[i].intersects(boxes[j]), "zoom {zoom}: labels {i} and {j}");
            }
        }
    }
}
