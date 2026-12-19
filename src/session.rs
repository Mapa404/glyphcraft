//! Not losing work: knowing whether there are unsaved changes, asking before
//! they would be thrown away, autosaving on the side and offering to recover.

use crate::app::{App, Tab};
use crate::i18n::{t as tr, tf, tn, Msg, P, T};
use crate::model::Font;
use crate::{io, sample};
use crate::widgets;
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const AUTOSAVE_EVERY: Duration = Duration::from_secs(60);

/// What the person asked for while there were unsaved changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pending {
    Close,
    New,
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Save,
    Discard,
    Cancel,
}

#[derive(Serialize, Deserialize)]
struct AutosaveFile {
    proyecto: Option<PathBuf>,
    fuente: Font,
}

/// The autosave of this run. It lives in the settings folder, never on top of
/// the project, and is locked while the app is open so that another run does
/// not offer to "recover" it.
pub struct Autosave {
    pub file: PathBuf,
    lock_path: PathBuf,
    _lock: Option<File>,
    pub last_run: Instant,
    written: String,
}

/// An autosave left behind by a run that did not end well.
#[derive(Clone, Debug)]
pub struct Recovery {
    pub file: PathBuf,
    pub project: Option<PathBuf>,
    pub when: SystemTime,
}

impl Autosave {
    pub fn new(cfg: &Path) -> Autosave {
        let dir = cfg.join("autoguardado");
        let _ = std::fs::create_dir_all(&dir);
        let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let name = format!("{}-{stamp}", std::process::id());
        let lock_path = dir.join(format!("{name}.lock"));
        let lock = File::create(&lock_path).ok().filter(|f| f.try_lock().is_ok());
        Autosave { file: dir.join(format!("{name}.tipo")), lock_path, _lock: lock, last_run: Instant::now(), written: String::new() }
    }

    pub fn remove(&mut self) {
        let _ = std::fs::remove_file(&self.file);
        self.written.clear();
    }

    /// Called when the app ends: only the lock goes, the autosave (if any) stays.
    pub fn release(&mut self) {
        self._lock = None;
        let _ = std::fs::remove_file(&self.lock_path);
    }
}

/// Autosaves whose owner is no longer running, newest first.
pub fn find_recoveries(cfg: &Path) -> Vec<Recovery> {
    let mut found = vec![];
    let Ok(entries) = std::fs::read_dir(cfg.join("autoguardado")) else { return found };
    let paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    for file in &paths {
        if file.extension().is_none_or(|e| e != "tipo") {
            continue;
        }
        let lock_path = file.with_extension("lock");
        if let Ok(lock) = File::open(&lock_path) {
            if lock.try_lock().is_err() {
                continue; // that run is still open
            }
        }
        let Some(a) = std::fs::read_to_string(file).ok().and_then(|s| serde_json::from_str::<AutosaveFile>(&s).ok()) else { continue };
        let when = std::fs::metadata(file).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        found.push(Recovery { file: file.clone(), project: a.proyecto, when });
    }
    // locks left over from runs that had nothing to save
    for p in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "lock")) {
        if !p.with_extension("tipo").exists() && File::open(p).is_ok_and(|f| f.try_lock().is_ok()) {
            let _ = std::fs::remove_file(p);
        }
    }
    found.sort_by_key(|r| std::cmp::Reverse(r.when));
    found
}

pub fn font_json(font: &Font) -> String {
    serde_json::to_string(font).unwrap_or_default()
}

fn ago(when: SystemTime) -> String {
    let s = SystemTime::now().duration_since(when).map(|d| d.as_secs()).unwrap_or(0);
    match s {
        0..=89 => tn(P::MinutesAgo, 1),
        90..=3599 => tn(P::MinutesAgo, (s / 60) as usize),
        3600..=86_399 => tn(P::HoursAgo, (s / 3600) as usize),
        _ => tn(P::DaysAgo, (s / 86_400) as usize),
    }
}

impl App {
    /// Compares with what was last saved, so no edit can slip through unnoticed.
    pub fn unsaved(&self) -> bool {
        font_json(&self.font) != self.saved_json
    }

    pub fn mark_saved(&mut self) {
        self.saved_json = font_json(&self.font);
        self.dirty = false;
        self.autosave.remove();
    }

    /// Do `what`, asking first if it would throw away unsaved changes.
    pub fn request(&mut self, what: Pending, ctx: &egui::Context) {
        if self.unsaved() {
            self.pending = Some(what);
            ctx.request_repaint();
        } else {
            self.perform(what, ctx);
        }
    }

    fn perform(&mut self, what: Pending, ctx: &egui::Context) {
        match what {
            Pending::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Pending::New => self.file_new(),
            Pending::Open => self.file_open(),
        }
    }

    pub fn answer(&mut self, answer: Answer, ctx: &egui::Context) {
        let Some(what) = self.pending.take() else { return };
        match answer {
            Answer::Cancel => {}
            // a cancelled or failed save keeps everything as it was
            Answer::Save => {
                if self.file_save(false) {
                    self.perform(what, ctx);
                }
            }
            Answer::Discard => {
                if what == Pending::Close {
                    self.discarded = true;
                    self.autosave.remove();
                }
                self.perform(what, ctx);
            }
        }
    }

    pub fn handle_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if !self.allow_close && self.unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            self.pending = Some(Pending::Close);
            ctx.request_repaint();
        }
    }

    /// Last words. Anything still unsaved (the app was closed from the Dock or
    /// the computer is shutting down) goes to the autosave.
    pub fn finish(&mut self) {
        if !self.discarded && self.unsaved() {
            self.write_autosave();
        } else {
            self.autosave.remove();
        }
        self.autosave.release();
    }

    pub fn write_autosave(&mut self) {
        let json = font_json(&self.font);
        if json == self.autosave.written && self.autosave.file.exists() {
            return;
        }
        let content = AutosaveFile { proyecto: self.path.clone(), fuente: self.font.clone() };
        let Ok(s) = serde_json::to_string(&content) else { return };
        match io::write_atomic(&self.autosave.file, s.as_bytes()) {
            Ok(()) => self.autosave.written = json,
            Err(e) => self.status = Msg::Text(T::AutosaveFailed, vec![("error", Msg::raw(e))]),
        }
    }

    pub fn autosave_tick(&mut self, ctx: &egui::Context) {
        // the "sin guardar" mark, refreshed a couple of times a second
        if self.dirty_checked.elapsed() > Duration::from_millis(400) && self.drag.is_none() {
            self.dirty_checked = Instant::now();
            self.dirty = self.unsaved();
        }
        if self.autosave.last_run.elapsed() >= AUTOSAVE_EVERY {
            self.autosave.last_run = Instant::now();
            if self.unsaved() {
                self.write_autosave();
            } else {
                self.autosave.remove();
            }
        }
        ctx.request_repaint_after(AUTOSAVE_EVERY.saturating_sub(self.autosave.last_run.elapsed()).max(Duration::from_millis(100)));
    }

    pub fn recover(&mut self, r: &Recovery) {
        let Some(a) = std::fs::read_to_string(&r.file).ok().and_then(|s| serde_json::from_str::<AutosaveFile>(&s).ok()) else {
            self.status = T::RecoveryUnreadable.into();
            return;
        };
        // keep pointing at the project only if nobody saved it after the autosave
        let original = a.proyecto.filter(|p| std::fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t <= r.when));
        self.font = a.fuente;
        self.saved_json = original.as_ref().and_then(|p| io::load(p).ok()).map(|f| font_json(&f)).unwrap_or_default();
        self.path = original;
        self.reset_document();
        self.write_autosave();
        if self.autosave.file.exists() {
            let _ = std::fs::remove_file(&r.file);
        }
        self.status = T::Recovered.into();
    }

    /// Forget everything that belonged to the previous document.
    pub fn reset_document(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.tabs = vec![Tab::Overview];
        self.active = 0;
        self.master = 0;
        self.after_font_swap();
        self.loc = self.font.masters.first().map(|m| m.location).unwrap_or(400.0);
        self.kern_sel = None;
        self.dirty = self.unsaved();
    }

    pub fn file_new(&mut self) {
        self.font = sample::blank_font();
        self.path = None;
        self.saved_json = font_json(&self.font);
        self.autosave.remove();
        self.reset_document();
        self.status = T::NewFontDone.into();
    }

    /// Replace the document with the project at `p`.
    pub fn open_path(&mut self, p: PathBuf) {
        match io::load(&p) {
            Ok(f) => {
                self.font = f;
                self.path = Some(p);
                self.saved_json = font_json(&self.font);
                self.autosave.remove();
                self.reset_document();
                self.status = T::ProjectOpened.into();
            }
            Err(e) => self.status = e,
        }
    }

    pub fn file_open(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter(tr(T::ProjectFilter), &["tipo", "json"]).pick_file() {
            self.open_path(p);
        }
    }

    pub fn save_to(&mut self, p: PathBuf) -> bool {
        match io::save(&self.font, &p) {
            Ok(()) => {
                self.status = Msg::Text(T::SavedTo, vec![("path", Msg::raw(p.display()))]);
                self.path = Some(p);
                self.mark_saved();
                true
            }
            Err(e) => {
                self.status = Msg::Text(T::SaveFailed, vec![("error", Msg::raw(e))]);
                false
            }
        }
    }

    /// False when the person cancels or the file cannot be written.
    pub fn file_save(&mut self, save_as: bool) -> bool {
        let path = if save_as || self.path.is_none() {
            rfd::FileDialog::new().add_filter(tr(T::ProjectFilter), &["tipo"]).set_file_name(format!("{}.tipo", self.font.family)).save_file()
        } else {
            self.path.clone()
        };
        path.is_some_and(|p| self.save_to(p))
    }

    pub fn modal_open(&self) -> bool {
        self.pending.is_some() || !self.recoveries.is_empty()
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        if self.pending.is_some() {
            let mut answer = None;
            egui::Modal::new(egui::Id::new("unsaved")).show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(RichText::new(tr(T::UnsavedTitle)).size(18.0).strong());
                ui.add_space(4.0);
                ui.label(tr(match self.pending {
                    Some(Pending::Close) => T::LoseOnClose,
                    Some(Pending::New) => T::LoseOnNew,
                    _ => T::LoseOnOpen,
                }));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if widgets::primary(ui, &t, RichText::new(tr(T::Save)), egui::Vec2::ZERO).clicked() {
                        answer = Some(Answer::Save);
                    }
                    if ui.button(tr(T::DontSave)).clicked() {
                        answer = Some(Answer::Discard);
                    }
                    if ui.button(tr(T::Cancel)).clicked() {
                        answer = Some(Answer::Cancel);
                    }
                });
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(Answer::Cancel);
            }
            if let Some(a) = answer {
                self.answer(a, ctx);
            }
        } else if let Some(r) = self.recoveries.first().cloned() {
            #[derive(PartialEq)]
            enum Choice {
                Recover,
                Drop,
                Later,
            }
            let mut choice = None;
            egui::Modal::new(egui::Id::new("recovery")).show(ctx, |ui| {
                ui.set_max_width(400.0);
                ui.label(RichText::new(tr(T::RecoveryTitle)).size(18.0).strong());
                ui.add_space(4.0);
                let name = r.project.as_ref().and_then(|p| p.file_name()).map(|n| tf(T::Quoted, &[("name", &n.to_string_lossy())])).unwrap_or_else(|| tr(T::AnUnsavedFont).into());
                ui.label(tf(T::RecoveryBody, &[("name", &name), ("when", &ago(r.when))]));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if widgets::primary(ui, &t, RichText::new(tr(T::Recover)), egui::Vec2::ZERO).clicked() {
                        choice = Some(Choice::Recover);
                    }
                    if ui.button(tr(T::Discard)).clicked() {
                        choice = Some(Choice::Drop);
                    }
                    if ui.button(tr(T::NotNow)).clicked() {
                        choice = Some(Choice::Later);
                    }
                });
            });
            match choice {
                Some(Choice::Recover) => {
                    self.recoveries.clear();
                    self.recover(&r);
                }
                Some(Choice::Drop) => {
                    let _ = std::fs::remove_file(&r.file);
                    self.recoveries.remove(0);
                }
                Some(Choice::Later) => self.recoveries.clear(),
                None => {}
            }
        }
    }
}
