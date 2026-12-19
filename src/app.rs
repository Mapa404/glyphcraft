//! Window, tabs, menus, theme, undo and the glyph texture cache.

use crate::export::ExportOptions;
use crate::features;
use crate::geom;
use crate::i18n::{self, t, t_in, tf, Lang, LangChoice, Msg, P, T};
use crate::keys::{self, Action};
use crate::model::*;
use crate::sample;
use crate::session::{self, Autosave, Pending, Recovery};
pub use crate::theme::Theme;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Overview,
    Glyph(usize),
    Kerning,
    Info,
    Features,
    Color,
    Hinting,
    Export,
    Extensions,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ThemeKind {
    Dark,
    Bright,
    HighContrast,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub theme: ThemeKind,
    pub grid: f64,
    pub preview_text: String,
    pub ui_scale: f32,
    pub keys: BTreeMap<String, String>,
    #[serde(default)]
    pub export: Option<ExportOptions>,
    #[serde(default)]
    pub language: LangChoice,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: ThemeKind::Dark, grid: 2.0, preview_text: t(T::PreviewSample).into(), ui_scale: 1.0, keys: keys::defaults(), export: None, language: LangChoice::Auto }
    }
}

/// A sample sentence the person never touched follows the language.
fn follow_language(text: &mut String, sample: T) {
    if *text == t_in(sample, Lang::Es) || *text == t_in(sample, Lang::En) {
        *text = t(sample).into();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Point,
    Hand,
    Zoom,
    Rect,
    Ellipse,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Part {
    Point,
    In,
    Out,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub struct Sel {
    pub c: usize,
    pub i: usize,
    pub part: Part,
}

pub enum Drag {
    Points { start: V2, orig: Layer, primary: Sel, press: egui::Pos2, moved: bool },
    Rect { start: egui::Pos2 },
    Pan { last: egui::Pos2 },
    PenHandle { c: usize, i: usize, start: egui::Pos2 },
    Limit { left: bool, start: V2, orig: Layer, moved: bool },
    Shape { start: V2, ellipse: bool },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OvFilter {
    All,
    Upper,
    Lower,
    Digits,
    Punct,
    Accented,
    Other,
    Empty,
    Drawn,
}

/// What the current edit belongs to: a press of the mouse, or a focused field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Pointer(u64),
    Focus(egui::Id),
}

/// A drag value that reports the number once when typed, not on every key.
pub fn num<N: egui::emath::Numeric>(v: &mut N) -> egui::DragValue<'_> {
    egui::DragValue::new(v).update_while_editing(false)
}

pub struct App {
    pub font: Font,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub rev: u64,
    pub undo: Vec<Font>,
    pub redo: Vec<Font>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub settings: Settings,
    pub theme: Theme,
    pub status: Msg,
    /// The computer's language, for the "Automatic" setting.
    pub system_lang: Lang,
    /// Language the macOS menu is written in.
    menu_lang: Option<Lang>,
    #[cfg(debug_assertions)]
    demo_events: Vec<egui::Event>,
    // overview
    pub ov_filter: OvFilter,
    pub ov_search: String,
    pub ov_sel: Option<usize>,
    // edit view
    pub tool: Tool,
    pub master: usize,
    pub loc: f64,
    pub zoom: f64,
    pub pan: V2,
    pub fit_pending: bool,
    pub sel: Vec<Sel>,
    pub drag: Option<Drag>,
    pub clip: crate::clipboard::Clip,
    pub show_grid: bool,
    pub show_bg: bool,
    pub pen_contour: Option<usize>,
    pub mouse_font: Option<V2>,
    pub add_comp: String,
    // kerning
    pub kern_text: String,
    pub kern_sel: Option<usize>,
    // features
    pub feat_test: String,
    pub feat_off: BTreeMap<String, bool>,
    // export
    pub export: ExportOptions,
    pub export_log: Vec<Msg>,
    // scripts
    pub scripts: Vec<PathBuf>,
    pub script_sel: Option<usize>,
    pub script_code: String,
    pub script_out: Msg,
    // hinting
    pub hint_text: String,
    // textures
    pub tex: HashMap<String, TextureHandle>,
    pub tex_rev: u64,
    // not losing work
    /// Settings folder (settings, scripts, autosaves).
    pub cfg: PathBuf,
    /// The document as last saved or opened.
    pub saved_json: String,
    pub dirty_checked: Instant,
    pub pending: Option<Pending>,
    pub recoveries: Vec<Recovery>,
    pub autosave: Autosave,
    pub allow_close: bool,
    pub discarded: bool,
    quit_routed: bool,
    // one undo step per gesture
    press_serial: u64,
    step: Option<Step>,
    stepped: bool,
    // screenshot
    pub frame: u64,
    pub screenshot: Option<PathBuf>,
    pub shot_sent: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, cfg: PathBuf, screenshot: Option<PathBuf>) -> App {
        App::create(&cc.egui_ctx, cfg, screenshot)
    }

    pub fn create(ctx: &egui::Context, cfg: PathBuf, screenshot: Option<PathBuf>) -> App {
        let saved: Option<Settings> = std::fs::read_to_string(cfg.join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok());
        let system_lang = i18n::system_lang();
        // the language comes first: defaults and new projects are written in it
        i18n::set(saved.as_ref().map(|s| s.language).unwrap_or_default().resolve(system_lang));
        let mut settings = saved.unwrap_or_default();
        keys::migrate(&mut settings.keys);
        follow_language(&mut settings.preview_text, T::PreviewSample);
        crate::tools::sync_example_scripts(&cfg, None);
        let recoveries = session::find_recoveries(&cfg);
        let autosave = Autosave::new(&cfg);
        let scripts = crate::tools::list_scripts(&cfg);
        let font = sample::sample_font();
        let loc = font.masters[0].location;
        let export = settings.export.clone().unwrap_or_default();
        let a_glyph = font.find("a").unwrap_or(0);
        let mut app = App {
            theme: Theme::get(settings.theme),
            settings,
            font,
            path: None,
            dirty: false,
            rev: 1,
            undo: vec![],
            redo: vec![],
            tabs: vec![Tab::Overview, Tab::Glyph(a_glyph)],
            active: 0,
            status: T::Ready.into(),
            system_lang,
            menu_lang: None,
            #[cfg(debug_assertions)]
            demo_events: vec![],
            ov_filter: OvFilter::All,
            ov_search: String::new(),
            ov_sel: Some(a_glyph),
            tool: Tool::Point,
            master: 0,
            loc,
            zoom: 6.0,
            pan: v2(0.0, 0.0),
            fit_pending: true,
            sel: vec![],
            drag: None,
            clip: Default::default(),
            show_grid: false,
            show_bg: false,
            pen_contour: None,
            mouse_font: None,
            add_comp: String::new(),
            kern_text: i18n::SPACING_SAMPLES[0].into(),
            kern_sel: None,
            feat_test: t(T::FeatureSample).into(),
            feat_off: BTreeMap::new(),
            export,
            export_log: vec![],
            scripts,
            script_sel: None,
            script_code: String::new(),
            script_out: Msg::default(),
            hint_text: t(T::HintingSample).into(),
            tex: HashMap::new(),
            tex_rev: 0,
            saved_json: String::new(),
            cfg,
            dirty_checked: Instant::now(),
            pending: None,
            recoveries,
            autosave,
            allow_close: false,
            discarded: false,
            quit_routed: false,
            press_serial: 0,
            step: None,
            stepped: false,
            frame: 0,
            screenshot,
            shot_sent: false,
        };
        if let Ok(t) = std::env::var("TT_TAB") {
            match t.as_str() {
                "edit" => app.active = 1,
                "kern" => app.open_tab(Tab::Kerning),
                "info" => app.open_tab(Tab::Info),
                "feat" => app.open_tab(Tab::Features),
                "hint" => app.open_tab(Tab::Hinting),
                "color" => app.open_tab(Tab::Color),
                "export" => app.open_tab(Tab::Export),
                "ext" => app.open_tab(Tab::Extensions),
                "set" => app.open_tab(Tab::Settings),
                _ => {}
            }
        }
        app.saved_json = session::font_json(&app.font);
        app.apply_theme(ctx);
        app
    }

    pub fn save_settings(&mut self) {
        self.settings.export = Some(self.export.clone());
        if let Ok(s) = serde_json::to_string_pretty(&self.settings) {
            let _ = std::fs::write(self.cfg.join("settings.json"), s);
        }
    }

    /// Switch the whole interface to the chosen language, right away. The
    /// project is not touched: its names and contents stay as they are.
    pub fn apply_language(&mut self) {
        i18n::set(self.settings.language.resolve(self.system_lang));
        follow_language(&mut self.settings.preview_text, T::PreviewSample);
        follow_language(&mut self.feat_test, T::FeatureSample);
        follow_language(&mut self.hint_text, T::HintingSample);
        follow_language(&mut self.kern_text, T::KerningSample);
        // the example scripts change language; an open one with edits stays
        let open = self.script_sel.and_then(|k| self.scripts.get(k)).cloned();
        let edited = open.clone().filter(|p| std::fs::read_to_string(p).is_ok_and(|s| s != self.script_code));
        let renamed = crate::tools::sync_example_scripts(&self.cfg, edited.as_deref());
        self.scripts = crate::tools::list_scripts(&self.cfg);
        if let Some(open) = open {
            let now = renamed.into_iter().find(|(old, _)| *old == open).map(|(_, new)| new).unwrap_or(open);
            self.script_sel = self.scripts.iter().position(|p| *p == now);
            if edited.is_none() {
                self.script_code = std::fs::read_to_string(&now).unwrap_or_default();
            }
        }
    }

    pub fn apply_theme(&mut self, ctx: &egui::Context) {
        self.theme = Theme::get(self.settings.theme);
        let v = self.theme.visuals(self.settings.theme == ThemeKind::Bright);
        let pref = if self.settings.theme == ThemeKind::Bright { egui::ThemePreference::Light } else { egui::ThemePreference::Dark };
        ctx.options_mut(|o| o.theme_preference = pref);
        ctx.set_visuals_of(egui::Theme::Dark, v.clone());
        ctx.set_visuals_of(egui::Theme::Light, v);
        ctx.set_zoom_factor(self.settings.ui_scale);
    }

    // ------------------------------------------------------------ editing
    /// Call before changing the font: remembers it for undo. All the changes of
    /// one gesture (dragging a number, say) share a single step.
    pub fn checkpoint(&mut self) {
        if !self.continues_step() {
            let before = self.font.clone();
            self.push_undo(before);
        }
        self.touch();
    }
    /// The same, for edits made straight into the font: `before` is how it was.
    pub fn checkpoint_with(&mut self, before: Font) {
        if !self.continues_step() {
            self.push_undo(before);
        }
        self.touch();
    }
    fn continues_step(&self) -> bool {
        self.step.is_some() && self.stepped && !self.undo.is_empty()
    }
    fn push_undo(&mut self, before: Font) {
        self.undo.push(before);
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.stepped = self.step.is_some();
    }
    fn track_step(&mut self, ctx: &egui::Context) {
        let (pressed, held) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_down() || i.pointer.any_released()));
        if pressed {
            self.press_serial += 1;
        }
        let step = if pressed || held { Some(Step::Pointer(self.press_serial)) } else { ctx.memory(|m| m.focused()).map(Step::Focus) };
        if step != self.step {
            self.step = step;
            self.stepped = false;
        }
    }
    pub fn touch(&mut self) {
        self.rev += 1;
        self.dirty = true;
    }
    pub fn do_undo(&mut self) {
        self.stepped = false;
        if let Some(f) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.font, f));
            self.after_font_swap();
            self.status = T::Undone.into();
        }
    }
    pub fn do_redo(&mut self) {
        self.stepped = false;
        if let Some(f) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.font, f));
            self.after_font_swap();
            self.status = T::Redone.into();
        }
    }
    pub fn after_font_swap(&mut self) {
        self.rev += 1;
        self.dirty = true;
        self.sel.clear();
        self.pen_contour = None;
        self.drag = None;
        if self.master >= self.font.masters.len() {
            self.master = 0;
        }
        let n = self.font.glyphs.len();
        self.tabs.retain(|t| !matches!(t, Tab::Glyph(g) if *g >= n));
        if self.active >= self.tabs.len() {
            self.active = 0;
        }
        if self.ov_sel.map(|s| s >= n).unwrap_or(false) {
            self.ov_sel = None;
        }
    }

    pub fn open_tab(&mut self, t: Tab) {
        if let Some(i) = self.tabs.iter().position(|x| *x == t) {
            self.active = i;
        } else {
            self.tabs.push(t);
            self.active = self.tabs.len() - 1;
        }
        if let Tab::Glyph(_) = t {
            self.fit_pending = true;
            self.sel.clear();
            self.pen_contour = None;
        }
    }

    pub fn current_tab(&self) -> Tab {
        self.tabs.get(self.active).copied().unwrap_or(Tab::Overview)
    }

    pub fn current_glyph(&self) -> Option<usize> {
        match self.current_tab() {
            Tab::Glyph(g) => Some(g),
            _ => self.ov_sel,
        }
    }

    pub fn set_master(&mut self, mi: usize) {
        self.master = mi.min(self.font.masters.len() - 1);
        self.loc = self.font.masters[self.master].location;
        self.sel.clear();
        self.pen_contour = None;
    }

    // ------------------------------------------------------------ text runs
    /// Glyph indices for a text, after the enabled substitution features.
    pub fn shape_text(&self, text: &str) -> Vec<Option<usize>> {
        let parsed = features::parse(&self.font.features, &self.font);
        let names: Vec<String> = text
            .chars()
            .map(|c| self.font.find_char(c).map(|g| self.font.glyphs[g].name.clone()).unwrap_or_else(|| format!("?{}", c)))
            .collect();
        let off = &self.feat_off;
        let shaped = features::shape(&parsed, &|t: &str| !off.get(t).copied().unwrap_or(false), names);
        shaped.iter().map(|n| self.font.find(n)).collect()
    }

    pub fn kern_between(&self, a: usize, b: usize, loc: f64) -> f64 {
        let (an, bn) = (&self.font.glyphs[a].name, &self.font.glyphs[b].name);
        let mut k = self.font.kern_at(an, bn, loc);
        // the feature code only speaks for letters the kerning list leaves out
        if self.font.kern_entry(an, bn).is_none() {
            let parsed = features::parse(&self.font.features, &self.font);
            if !self.feat_off.get("kern").copied().unwrap_or(false) {
                for (l, r, v) in features::pos_pairs(&parsed, &self.font, loc) {
                    if &l == an && &r == bn {
                        k = v;
                    }
                }
            }
        }
        k
    }

    // ------------------------------------------------------------ textures
    pub fn check_tex_rev(&mut self) {
        if self.tex_rev != self.rev {
            self.tex.clear();
            self.tex_rev = self.rev;
        }
    }

    /// A glyph drawn into a texture covering bottom_limit..top_limit at `px` pixels tall.
    pub fn glyph_tex(&mut self, ctx: &egui::Context, gi: usize, loc: f64, px: u32, ink: Color32) -> (TextureHandle, f64) {
        self.check_tex_rev();
        let key = format!("g{gi}@{}:{px}:{:?}", (loc * 100.0) as i64, ink.to_array());
        let (cs, l, r) = outline_at(&self.font, gi, loc);
        let width_units = (r - l).max(1.0);
        if let Some(t) = self.tex.get(&key) {
            return (t.clone(), width_units);
        }
        let m = &self.font.metrics;
        let em = m.top_limit - m.bottom_limit;
        let scale = px as f64 / em;
        let w = ((width_units * scale).ceil() as usize).max(1);
        let h = px as usize;
        let img = self.render_rgba(&cs, w, h, scale, v2(l, m.top_limit), ink);
        let t = ctx.load_texture(key.clone(), img, TextureOptions::LINEAR);
        self.tex.insert(key, t.clone());
        (t, width_units)
    }

    pub fn render_rgba(&self, cs: &[Contour], w: usize, h: usize, scale: f64, origin: V2, ink: Color32) -> ColorImage {
        let mut rgba = vec![0u8; w * h * 4];
        let plain: Vec<Contour> = cs.iter().filter(|c| c.color.is_none()).cloned().collect();
        let mut layers: Vec<(Vec<Contour>, [u8; 4])> = vec![(plain, ink.to_array())];
        for (pi, col) in self.font.palette.iter().enumerate() {
            let group: Vec<Contour> = cs.iter().filter(|c| c.color == Some(pi)).cloned().collect();
            if !group.is_empty() {
                layers.push((group, *col));
            }
        }
        for (group, col) in layers {
            if group.is_empty() {
                continue;
            }
            let mask = geom::rasterize(&group, w, h, scale, origin);
            for (i, a) in mask.iter().enumerate() {
                let a = a * col[3] as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                for k in 0..3 {
                    let d = rgba[i * 4 + k] as f32;
                    rgba[i * 4 + k] = (col[k] as f32 * a + d * (1.0 - a)) as u8;
                }
                let da = rgba[i * 4 + 3] as f32 / 255.0;
                rgba[i * 4 + 3] = ((a + da * (1.0 - a)) * 255.0).min(255.0) as u8;
            }
        }
        ColorImage::from_rgba_unmultiplied([w, h], &rgba)
    }

    /// How wide `draw_run` will paint `run` at `px` pixels tall.
    pub fn run_width(&self, run: &[Option<usize>], px: u32, loc: f64) -> f32 {
        let m = &self.font.metrics;
        let scale = px as f64 / (m.top_limit - m.bottom_limit);
        let mut x = 0.0;
        for (k, g) in run.iter().enumerate() {
            match g {
                Some(gi) => {
                    if let Some(Some(prev)) = k.checked_sub(1).and_then(|p| run.get(p)) {
                        x += (self.kern_between(*prev, *gi, loc) * scale) as f32;
                    }
                    let (_, l, r) = outline_at(&self.font, *gi, loc);
                    x += ((r - l).max(1.0) * scale) as f32;
                }
                None => x += px as f32 * 0.3,
            }
        }
        x
    }

    /// Draw a run of glyphs on a painter; returns the x positions (screen) of each glyph start.
    pub fn draw_run(&mut self, ctx: &egui::Context, painter: &egui::Painter, run: &[Option<usize>], x0: f32, baseline_top: f32, px: u32, loc: f64, ink: Color32, highlight: Option<usize>) -> Vec<(f32, f32)> {
        let m = self.font.metrics.clone();
        let em = m.top_limit - m.bottom_limit;
        let scale = px as f64 / em;
        let mut x = x0;
        let mut out = vec![];
        for (k, g) in run.iter().enumerate() {
            match g {
                Some(gi) => {
                    if k > 0 {
                        if let Some(Some(prev)) = run.get(k - 1) {
                            x += (self.kern_between(*prev, *gi, loc) * scale) as f32;
                        }
                    }
                    let marked = highlight == Some(*gi);
                    let col = if marked { self.theme.canvas_accent } else { ink };
                    let (t, wu) = self.glyph_tex(ctx, *gi, loc, px, col);
                    let w = (wu * scale) as f32;
                    let rect = egui::Rect::from_min_size(egui::pos2(x, baseline_top), egui::vec2(t.size()[0] as f32, px as f32));
                    painter.image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    if marked {
                        painter.hline(x + 1.0..=x + w - 1.0, rect.bottom() - 2.0, egui::Stroke::new(2.0, col));
                    }
                    out.push((x, w));
                    x += w;
                }
                None => {
                    let w = px as f32 * 0.3;
                    painter.rect_stroke(
                        egui::Rect::from_min_size(egui::pos2(x + 2.0, baseline_top + px as f32 * 0.25), egui::vec2(w - 4.0, px as f32 * 0.5)),
                        0.0,
                        egui::Stroke::new(1.0, self.theme.guide),
                        egui::StrokeKind::Inside,
                    );
                    out.push((x, w));
                    x += w;
                }
            }
        }
        out
    }

    // ------------------------------------------------------------ files
    pub fn file_import(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter(t(T::FilterFonts), &["ttf", "otf"]).pick_file() {
            self.checkpoint();
            match crate::io::import_font_file(&mut self.font, &p, self.master) {
                Ok(n) => self.status = Msg::Count(P::Imported, n, vec![("master", Msg::raw(&self.font.masters[self.master].name))]),
                Err(e) => self.status = e,
            }
            self.touch();
        }
    }
    pub fn do_export(&mut self) {
        match crate::export::export_all(&self.font, &self.export) {
            Ok(files) => {
                // warnings travel in the same list but are not files
                let written = files.iter().filter(|f| matches!(f, Msg::Raw(_))).count();
                self.status = Msg::Count(P::Exported, written, vec![("folder", Msg::raw(self.export.folder.display()))]);
                self.export_log = files;
            }
            Err(e) => {
                self.status = Msg::Text(T::ExportError, vec![("error", e.clone())]);
                self.export_log = vec![e];
            }
        }
        self.save_settings();
    }

    // ------------------------------------------------------------ chrome
    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").frame(egui::Frame::new().fill(self.theme.menu).inner_margin(egui::Margin::symmetric(8, 4))).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                // label on the left, shortcut aligned on the right, whatever the language
                let item = |key: T, shortcut: &'static str| egui::Button::new(t(key)).shortcut_text(shortcut);
                ui.menu_button(t(T::MenuFile), |ui| {
                    if ui.add(item(T::MenuNewFont, "⌘N")).clicked() {
                        self.request(Pending::New, ui.ctx());
                        ui.close_menu();
                    }
                    if ui.add(item(T::MenuOpen, "⌘O")).clicked() {
                        self.request(Pending::Open, ui.ctx());
                        ui.close_menu();
                    }
                    if ui.add(item(T::Save, "⌘S")).clicked() {
                        self.file_save(false);
                        ui.close_menu();
                    }
                    if ui.add(item(T::MenuSaveAs, "Shift ⌘S")).clicked() {
                        self.file_save(true);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button(t(T::MenuImport)).clicked() {
                        self.file_import();
                        ui.close_menu();
                    }
                    if ui.add(item(T::MenuExportNow, "⌘E")).clicked() {
                        self.do_export();
                        ui.close_menu();
                    }
                });
                ui.menu_button(t(T::MenuEdit), |ui| {
                    if ui.add_enabled(!self.undo.is_empty(), item(T::Undo, "⌘Z")).clicked() {
                        self.do_undo();
                        ui.close_menu();
                    }
                    if ui.add_enabled(!self.redo.is_empty(), item(T::Redo, "Shift ⌘Z")).clicked() {
                        self.do_redo();
                        ui.close_menu();
                    }
                    ui.separator();
                    let drawing = matches!(self.current_tab(), Tab::Glyph(_));
                    let picked = drawing && !self.sel.is_empty();
                    if ui.add_enabled(picked, item(T::CopyOutlines, "⌘C")).clicked() {
                        self.copy_contours(ui.ctx());
                        ui.close_menu();
                    }
                    if ui.add_enabled(picked, item(T::CutOutlines, "⌘X")).clicked() {
                        self.cut_contours(ui.ctx());
                        ui.close_menu();
                    }
                    if ui.add_enabled(drawing, item(T::PasteOutlines, "⌘V")).clicked() {
                        self.paste_contours();
                        ui.close_menu();
                    }
                    if ui.add_enabled(picked, item(T::DuplicateOutlines, "Shift ⌘D")).clicked() {
                        self.duplicate_contours();
                        ui.close_menu();
                    }
                });
                ui.menu_button(t(T::MenuView), |ui| {
                    let key = |a: Action| self.settings.keys.get(a.id()).cloned().unwrap_or_default();
                    let (grid, back) = (key(Action::Grid), key(Action::Background));
                    ui.checkbox(&mut self.show_grid, tf(T::ViewGrid, &[("key", &grid)]));
                    ui.checkbox(&mut self.show_bg, tf(T::ViewBackground, &[("key", &back)]));
                });
                ui.menu_button(t(T::MenuTabs), |ui| {
                    for (tab, shortcut) in [
                        (Tab::Overview, ""),
                        (Tab::Kerning, "⌘K"),
                        (Tab::Info, "⌘D"),
                        (Tab::Features, ""),
                        (Tab::Color, ""),
                        (Tab::Hinting, ""),
                        (Tab::Export, ""),
                        (Tab::Extensions, ""),
                        (Tab::Settings, ""),
                    ] {
                        if ui.add(egui::Button::new(self.tab_label(tab)).shortcut_text(shortcut)).clicked() {
                            self.open_tab(tab);
                            ui.close_menu();
                        }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut name = tf(T::FontName, &[("name", &self.font.family)]);
                    if self.dirty {
                        name = format!("{name}  {}", t(T::UnsavedMark));
                    }
                    ui.add(egui::Label::new(egui::RichText::new(name).color(self.theme.accent).strong()).truncate());
                });
            });
        });
    }

    pub fn tab_label(&self, tab: Tab) -> String {
        let key = match tab {
            Tab::Glyph(g) => return self.font.glyphs.get(g).map(|g| g.name.clone()).unwrap_or_default(),
            Tab::Overview => T::TabOverview,
            Tab::Kerning => T::TabKerning,
            Tab::Info => T::TabInfo,
            Tab::Features => T::TabFeatures,
            Tab::Color => T::TabColor,
            Tab::Hinting => T::TabHinting,
            Tab::Export => T::TabExport,
            Tab::Extensions => T::TabExtensions,
            Tab::Settings => T::TabSettings,
        };
        t(key).into()
    }

    fn tab_bar(&mut self, ctx: &egui::Context) {
        let th = self.theme;
        egui::TopBottomPanel::top("tabs").frame(egui::Frame::new().fill(th.bg).inner_margin(egui::Margin::symmetric(6, 0))).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                let mut close: Option<usize> = None;
                let mut activate: Option<usize> = None;
                for (i, tab) in self.tabs.clone().iter().enumerate() {
                    let selected = i == self.active;
                    let color = if selected { th.text } else { th.text_dim };
                    let font = egui::FontId::proportional(13.0);
                    let label = ui.painter().layout_no_wrap(self.tab_label(*tab), font.clone(), color);
                    let cross = (*tab != Tab::Overview).then(|| ui.painter().layout_no_wrap("×".into(), font, th.text_dim));
                    let extra = cross.as_ref().map_or(0.0, |c| c.size().x + 10.0);
                    // tabs that do not fit go to the next row
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(label.size().x + extra + 24.0, 34.0), egui::Sense::click());
                    let painter = ui.painter();
                    if selected {
                        painter.rect_filled(rect, 0.0, th.field);
                        painter.hline(rect.x_range(), rect.bottom() - 1.5, egui::Stroke::new(3.0, th.accent));
                    }
                    painter.vline(rect.right(), rect.y_range(), egui::Stroke::new(1.0, th.border));
                    let at = |x: f32, h: f32| egui::pos2(x, rect.center().y - h / 2.0);
                    let label_end = rect.left() + 12.0 + label.size().x;
                    painter.galley(at(rect.left() + 12.0, label.size().y), label, color);
                    if let Some(c) = cross {
                        painter.galley(at(label_end + 8.0, c.size().y), c, th.text_dim);
                    }
                    if resp.clicked() {
                        match resp.interact_pointer_pos() {
                            Some(p) if extra > 0.0 && p.x > label_end + 3.0 => close = Some(i),
                            _ => activate = Some(i),
                        }
                    }
                }
                if let Some(i) = activate {
                    self.active = i;
                    if let Tab::Glyph(_) = self.tabs[i] {
                        self.fit_pending = true;
                        self.sel.clear();
                    }
                }
                if let Some(i) = close {
                    self.tabs.remove(i);
                    if self.active >= i && self.active > 0 {
                        self.active -= 1;
                    }
                }
            });
        });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let th = self.theme;
        egui::TopBottomPanel::bottom("status").exact_height(24.0).frame(egui::Frame::new().fill(th.menu).inner_margin(egui::Margin::symmetric(10, 3))).show(ctx, |ui| {
            let small = |s: String| egui::RichText::new(s).color(th.text_dim).size(12.0);
            // the counter keeps its room; a long message is cut, with the rest on hover
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let drawn = (0..self.font.glyphs.len()).filter(|&g| self.font.is_drawn(g)).count();
                ui.label(small(i18n::tnf(P::DrawnCount, self.font.glyphs.len(), &[("drawn", &drawn)])));
                if let Some(p) = self.mouse_font {
                    ui.label(small(format!("x {:.1}  y {:.1}   ", p.x, p.y)));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(small(self.status.render())).truncate());
                });
            });
        });
    }

    fn global_keys(&mut self, ctx: &egui::Context) {
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        if !cmd || self.modal_open() {
            return;
        }
        let pressed = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
        // inside a text field ⌘Z undoes the typing, not the drawing
        if pressed(egui::Key::Z) && !ctx.wants_keyboard_input() {
            if shift {
                self.do_redo()
            } else {
                self.do_undo()
            }
        }
        if pressed(egui::Key::S) {
            self.file_save(shift);
        }
        if pressed(egui::Key::O) {
            self.request(Pending::Open, ctx);
        }
        if pressed(egui::Key::N) {
            self.request(Pending::New, ctx);
        }
        if pressed(egui::Key::E) {
            self.do_export();
        }
        if pressed(egui::Key::K) {
            self.open_tab(Tab::Kerning);
        }
        if pressed(egui::Key::D) {
            if !shift {
                self.open_tab(Tab::Info);
            } else if !ctx.wants_keyboard_input() {
                self.duplicate_contours();
            }
        }
        if pressed(egui::Key::W) {
            if self.active > 0 {
                self.tabs.remove(self.active);
                self.active -= 1;
            }
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        ctx.request_repaint();
        self.frame += 1;
        if self.frame >= 120 && !self.shot_sent {
            self.shot_sent = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match crate::export::encode_png(&bytes, w as u32, h as u32) {
                Ok(png) => {
                    let _ = std::fs::write(&path, png);
                }
                Err(e) => eprintln!("screenshot: {e}"),
            }
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.frame > 600 {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// One frame of the whole window.
    pub fn frame(&mut self, ctx: &egui::Context) {
        i18n::set(self.settings.language.resolve(self.system_lang));
        self.track_step(ctx);
        self.handle_screenshot(ctx);
        #[cfg(debug_assertions)]
        self.demo(ctx);
        self.handle_close(ctx);
        self.autosave_tick(ctx);
        self.global_keys(ctx);
        self.clipboard_keys(ctx);
        self.menu_bar(ctx);
        self.tab_bar(ctx);
        self.status_bar(ctx);
        let tab = self.current_tab();
        crate::views::palette(self, ctx, tab);
        match tab {
            Tab::Overview => crate::views::overview(self, ctx),
            Tab::Glyph(g) => crate::edit::edit_view(self, ctx, g),
            Tab::Kerning => crate::views::kerning(self, ctx),
            Tab::Info => crate::views::font_info(self, ctx),
            Tab::Features => crate::views::features_view(self, ctx),
            Tab::Color => crate::views::color_view(self, ctx),
            Tab::Hinting => crate::views::hinting_view(self, ctx),
            Tab::Export => crate::views::export_view(self, ctx),
            Tab::Extensions => crate::views::extensions_view(self, ctx),
            Tab::Settings => crate::views::settings_view(self, ctx),
        }
        self.dialogs(ctx);
    }

    /// Debug builds only, for checking the app without hands: GLYPHCRAFT_DEMO
    /// is a list of "frame:action", for example "20:editar,40:cerrar".
    #[cfg(debug_assertions)]
    fn demo(&mut self, ctx: &egui::Context) {
        let Ok(plan) = std::env::var("GLYPHCRAFT_DEMO") else { return };
        ctx.request_repaint();
        if self.screenshot.is_none() {
            self.frame += 1;
        }
        for step in plan.split(',') {
            let Some((at, action)) = step.split_once(':') else { continue };
            if at.parse() != Ok(self.frame) {
                continue;
            }
            eprintln!("demo {at}: {action}");
            match action {
                "editar" => {
                    self.checkpoint();
                    self.font.glyphs[0].layers[0].right += 1.0;
                }
                "cerrar" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                "autoguardar" => self.write_autosave(),
                "todo" => {
                    if let Some(gi) = self.current_glyph() {
                        let contours = &self.font.glyphs[gi].layers[self.master].contours;
                        self.sel = contours.iter().enumerate().take(1).flat_map(|(c, con)| (0..con.pts.len()).map(move |i| Sel { c, i, part: Part::Point })).collect();
                    }
                }
                "par" => {
                    self.kern_text = "ÁVATAR".into();
                    self.kern_sel = Some(1);
                }
                "salir" => eprintln!("demo: quit menu item found: {}", crate::mac::press_quit_item()),
                "dock" => crate::mac::terminate_like_the_dock(),
                "menu-mac" => eprintln!("demo: macOS menu: {}", crate::mac::app_menu_titles().join(" | ")),
                // "clic@x@y" presses the mouse there, to open menus and lists
                a if a.starts_with("clic@") => {
                    let mut xy = a.split('@').skip(1).filter_map(|v| v.parse::<f32>().ok());
                    if let (Some(x), Some(y)) = (xy.next(), xy.next()) {
                        let pos = egui::pos2(x, y);
                        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                        self.demo_events = vec![egui::Event::PointerMoved(pos), button(true), button(false)];
                    }
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.quit_routed {
            self.quit_routed = crate::mac::route_quit_to_window_close();
        }
        self.frame(ctx);
        // the menu at the top of the screen follows the language too
        if self.quit_routed && self.menu_lang != Some(i18n::lang()) {
            crate::mac::name_app_menu();
            self.menu_lang = Some(i18n::lang());
        }
    }

    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        input.events.append(&mut self.demo_events);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.finish();
    }
}
