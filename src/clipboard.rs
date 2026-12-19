//! Copy, cut, paste and duplicate whole contours, inside a letter and between
//! letters. Each master keeps its own version of the copied shape.

use crate::app::{App, Part, Sel, Tab, Tool};
use crate::i18n::{tn, Msg, P, T};
use crate::model::*;
use eframe::egui;

/// How far a paste moves when it would land exactly on an identical shape.
const OFFSET: f64 = 4.0;

#[derive(Clone, Default)]
pub struct Clip {
    /// The copied contours as each master draws them.
    masters: Vec<Vec<Contour>>,
    /// The master that was on screen when copying.
    from: usize,
}

impl Clip {
    fn len(&self) -> usize {
        self.masters.get(self.from).map_or(0, |c| c.len())
    }
    fn for_master(&self, mi: usize, masters: usize) -> Vec<Contour> {
        let i = if self.masters.len() == masters { mi } else { self.from };
        self.masters.get(i).cloned().unwrap_or_default()
    }
}

fn same_shape(a: &Contour, b: &Contour) -> bool {
    a.pts.len() == b.pts.len() && a.pts.iter().zip(&b.pts).all(|(p, q)| p.p.sub(q.p).len() < 0.01)
}

impl App {
    /// The open letter, when there is one.
    fn editing(&self) -> Option<usize> {
        match self.current_tab() {
            Tab::Glyph(g) if g < self.font.glyphs.len() => Some(g),
            _ => None,
        }
    }

    /// Masters that a whole-contour change applies to: all of them while the
    /// letter still matches between weights, so it keeps interpolating.
    fn masters_to_change(&self, gi: usize) -> Vec<usize> {
        if incompatible_masters(&self.font, gi).is_empty() {
            (0..self.font.masters.len()).collect()
        } else {
            vec![self.master]
        }
    }

    /// Contours with at least one selected point.
    fn selected_contours(&self, gi: usize) -> Vec<usize> {
        let n = self.font.glyphs[gi].layers[self.master].contours.len();
        let mut v: Vec<usize> = self.sel.iter().map(|s| s.c).filter(|&c| c < n).collect();
        v.sort();
        v.dedup();
        v
    }

    fn clip_from_selection(&mut self) -> Option<Clip> {
        let gi = self.editing()?;
        let picked = self.selected_contours(gi);
        if picked.is_empty() {
            self.status = T::PickAPoint.into();
            return None;
        }
        let shared = self.masters_to_change(gi);
        let layers = &self.font.glyphs[gi].layers;
        let masters = (0..layers.len())
            .map(|m| {
                let layer = &layers[if shared.contains(&m) { m } else { self.master }];
                picked.iter().filter_map(|&c| layer.contours.get(c).cloned()).collect()
            })
            .collect();
        Some(Clip { masters, from: self.master })
    }

    pub fn copy_contours(&mut self, ctx: &egui::Context) -> bool {
        let Some(clip) = self.clip_from_selection() else { return false };
        // the system only reports ⌘V while its clipboard holds some text
        ctx.copy_text(tn(P::ClipboardText, clip.len()));
        self.status = Msg::Count(P::Copied, clip.len(), vec![]);
        self.clip = clip;
        true
    }

    pub fn cut_contours(&mut self, ctx: &egui::Context) {
        let Some(gi) = self.editing() else { return };
        let picked = self.selected_contours(gi);
        if !self.copy_contours(ctx) {
            return;
        }
        let masters = self.masters_to_change(gi);
        self.checkpoint();
        for m in masters {
            let contours = &mut self.font.glyphs[gi].layers[m].contours;
            for &c in picked.iter().rev() {
                if c < contours.len() {
                    contours.remove(c);
                }
            }
        }
        self.sel.clear();
        self.pen_contour = None;
        self.status = Msg::Count(P::Cut, picked.len(), vec![]);
    }

    pub fn paste_contours(&mut self) {
        let clip = self.clip.clone();
        if clip.len() == 0 {
            self.status = T::NothingCopied.into();
            return;
        }
        self.add_contours(&clip, P::Pasted);
    }

    pub fn duplicate_contours(&mut self) {
        // the copy buffer stays as it was
        if let Some(clip) = self.clip_from_selection() {
            self.add_contours(&clip, P::Duplicated);
        }
    }

    fn add_contours(&mut self, clip: &Clip, done: P) {
        let Some(gi) = self.editing() else { return };
        let (mi, count) = (self.master, self.font.masters.len());
        let new = clip.for_master(mi, count);
        let Some(first) = new.first() else { return };
        let here = &self.font.glyphs[gi].layers[mi].contours;
        let mut shift = v2(0.0, 0.0);
        loop {
            let mut moved = first.clone();
            moved.pts.iter_mut().for_each(|p| p.translate(shift));
            if !here.iter().any(|c| same_shape(c, &moved)) {
                break;
            }
            shift = shift.add(v2(OFFSET, -OFFSET));
        }
        let masters = self.masters_to_change(gi);
        let start = here.len();
        self.checkpoint();
        for m in masters {
            let mut contours = clip.for_master(m, count);
            contours.iter_mut().flat_map(|c| c.pts.iter_mut()).for_each(|p| p.translate(shift));
            self.font.glyphs[gi].layers[m].contours.extend(contours);
        }
        // leave the new shapes selected, ready to be moved
        self.sel = self.font.glyphs[gi].layers[mi].contours.iter().enumerate().skip(start).flat_map(|(c, con)| (0..con.pts.len()).map(move |i| Sel { c, i, part: Part::Point })).collect();
        self.pen_contour = None;
        self.tool = Tool::Point;
        self.status = Msg::Count(done, new.len(), vec![]);
    }

    /// ⌘C, ⌘X and ⌘V on the drawing. Text fields keep their own.
    pub fn clipboard_keys(&mut self, ctx: &egui::Context) {
        if self.editing().is_none() || self.modal_open() || ctx.wants_keyboard_input() {
            return;
        }
        for e in ctx.input(|i| i.events.clone()) {
            match e {
                egui::Event::Copy => {
                    self.copy_contours(ctx);
                }
                egui::Event::Cut => self.cut_contours(ctx),
                egui::Event::Paste(_) => self.paste_contours(),
                _ => {}
            }
        }
    }
}
