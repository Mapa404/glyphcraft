//! The side panel of the kerning tab: the selected pair, its groups and the
//! list of all pairs.

use crate::app::*;
use crate::geom;
use crate::i18n::{t as tr, tf, Msg, P, T};
use crate::model::*;
use crate::views::heading;
use eframe::egui::{self, RichText};

/// "@A" reads as "[A]": the group A.
pub fn pair_name(key: &str) -> String {
    match key.strip_prefix('@') {
        Some(name) if !name.is_empty() => format!("[{name}]"),
        _ => key.to_string(),
    }
}

/// The letters a side of a pair stands for.
fn letters(font: &Font, key: &str, side: KernSide) -> String {
    match key.strip_prefix('@').and_then(|n| font.group(n, side)) {
        Some(g) => g.members.iter().map(|m| font.find(m).and_then(|i| font.glyphs[i].ch()).map(String::from).unwrap_or_else(|| m.clone())).collect::<Vec<_>>().join(" "),
        None => key.to_string(),
    }
}

/// Change one master's value of a pair, creating the pair if needed.
pub fn adjust(app: &mut App, left: &str, right: &str, master: usize, value: f64) {
    app.checkpoint();
    app.font.set_kern(left, right, master, value);
}

fn group_picker(app: &mut App, ui: &mut egui::Ui, glyph: &str, side: KernSide) {
    let current = app.font.group_of(glyph, side).map(|g| g.name.clone());
    let mut chosen = current.clone();
    let place = if side == KernSide::First { T::GlyphOnLeft } else { T::GlyphOnRight };
    ui.horizontal_wrapped(|ui| {
        ui.label(tf(place, &[("glyph", &glyph)]));
        egui::ComboBox::from_id_salt(("grupo", side == KernSide::First))
            .selected_text(current.as_ref().map(|n| format!("[{n}]")).unwrap_or_else(|| tr(T::NoGroupShort).into()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen, None, tr(T::NoGroup));
                for g in app.font.kern_groups.iter().filter(|g| g.side == side) {
                    ui.selectable_value(&mut chosen, Some(g.name.clone()), format!("[{}]  {}", g.name, letters(&app.font, &format!("@{}", g.name), side)));
                }
                if app.font.group(glyph, side).is_none() {
                    ui.selectable_value(&mut chosen, Some(glyph.to_string()), tf(T::NewGroup, &[("glyph", &glyph)]));
                }
            });
    });
    if chosen != current {
        app.checkpoint();
        app.font.set_group(glyph, side, chosen.as_deref());
    }
}

fn selected_pair(app: &mut App, ui: &mut egui::Ui, a: usize, b: usize) {
    let t = app.theme;
    let mi = app.master;
    let (an, bn) = (app.font.glyphs[a].name.clone(), app.font.glyphs[b].name.clone());
    ui.label(RichText::new(format!("{an}  {bn}")).size(20.0).color(t.accent));

    let (left, right) = app.font.kern_target(&an, &bn);
    let group_keys = (app.font.class_key(&an, KernSide::First), app.font.class_key(&bn, KernSide::Second));
    let grouped = group_keys.0.starts_with('@') || group_keys.1.starts_with('@');
    if grouped {
        if (&left, &right) == (&group_keys.0, &group_keys.1) {
            ui.label(tf(T::AppliesToGroup, &[("left", &letters(&app.font, &left, KernSide::First)), ("right", &letters(&app.font, &right, KernSide::Second))]));
            if ui.button(tr(T::MakeException)).clicked() {
                app.checkpoint();
                let values = app.font.kern_entry(&an, &bn).map(|k| k.values.clone()).unwrap_or_else(|| vec![0.0; app.font.masters.len()]);
                app.font.kerning.push(KernPair { left: an.clone(), right: bn.clone(), values });
            }
        } else {
            ui.label(tr(T::IsException));
            if ui.button(tr(T::BackToGroup)).clicked() {
                app.checkpoint();
                app.font.kerning.retain(|k| !(k.left == left && k.right == right));
            }
        }
    }

    // the buttons above may have changed which pair rules
    let (left, right) = app.font.kern_target(&an, &bn);
    for m in 0..app.font.masters.len() {
        let mut v = app.font.kern_entry(&an, &bn).and_then(|k| k.values.get(m).copied()).unwrap_or(0.0);
        let before = v;
        ui.horizontal(|ui| {
            ui.label(format!("{}:", app.font.masters[m].name));
            ui.add(num(&mut v).speed(0.5).max_decimals(1));
        });
        if v != before {
            adjust(app, &left, &right, m, v);
        }
    }
    ui.label(RichText::new(tr(T::ArrowsAdjust)).size(11.0).color(t.text_dim));

    heading(ui, &t, tr(T::PairGroups));
    group_picker(app, ui, &an, KernSide::First);
    group_picker(app, ui, &bn, KernSide::Second);

    heading(ui, &t, tr(T::RightGlyphSpacing));
    let l = app.font.glyphs[b].layers[mi].clone();
    let (cs, _, _) = outline_master(&app.font, b, mi);
    let bb = geom::bbox(&cs);
    let mut lsb = bb.map(|x| x.min.x - l.left).unwrap_or(0.0);
    let mut rsb = bb.map(|x| l.right - x.max.x).unwrap_or(0.0);
    let (l0, r0) = (lsb, rsb);
    ui.horizontal(|ui| {
        ui.label(tr(T::LeftShort));
        ui.add(num(&mut lsb).speed(0.5).max_decimals(1));
        ui.label(tr(T::RightShort));
        ui.add(num(&mut rsb).speed(0.5).max_decimals(1));
    });
    if lsb != l0 || rsb != r0 {
        app.checkpoint();
        let layer = &mut app.font.glyphs[b].layers[mi];
        layer.left -= lsb - l0;
        layer.right += rsb - r0;
    }
}

pub fn palette_kerning(app: &mut App, ui: &mut egui::Ui) {
    let t = app.theme;
    let run = app.shape_text(&app.kern_text.clone());
    heading(ui, &t, tr(T::SelectedPair));
    let pair = app.kern_sel.filter(|k| *k > 0 && *k < run.len()).and_then(|k| Some((run[k - 1]?, run[k]?)));
    match pair {
        Some((a, b)) => selected_pair(app, ui, a, b),
        None => {
            ui.label(tr(T::ClickForPair));
        }
    }

    heading(ui, &t, tr(T::Groups));
    ui.label(RichText::new(tr(T::GroupsShare)).size(11.0).color(t.text_dim));
    if ui.button(tr(T::GroupAccented)).clicked() {
        let before = app.font.clone();
        match app.font.group_accented() {
            0 => app.status = T::AlreadyGrouped.into(),
            n => {
                app.checkpoint_with(before);
                app.status = Msg::Count(P::AddedToGroups, n, vec![]);
            }
        }
    }
    for side in [KernSide::First, KernSide::Second] {
        let first = side == KernSide::First;
        let title = if first { T::GroupsOnLeft } else { T::GroupsOnRight };
        let names: Vec<String> = app.font.kern_groups.iter().filter(|g| g.side == side).map(|g| g.name.clone()).collect();
        if names.is_empty() {
            continue;
        }
        // the id does not depend on the words, so it stays open across languages
        egui::CollapsingHeader::new(tf(title, &[("count", &names.len())])).id_salt(("grupos", first)).show(ui, |ui| {
            for n in names {
                ui.label(format!("[{n}]  {}", letters(&app.font, &format!("@{n}"), side)));
            }
        });
    }

    heading(ui, &t, tr(T::AllPairs));
    let mut remove: Option<usize> = None;
    egui::Grid::new("pairs").striped(true).num_columns(3).show(ui, |ui| {
        for (k, p) in app.font.kerning.iter().enumerate() {
            ui.label(format!("{} {}", pair_name(&p.left), pair_name(&p.right)));
            ui.label(p.values.iter().map(|v| format!("{v:.0}")).collect::<Vec<_>>().join(" / "));
            if ui.small_button("×").on_hover_text(tr(T::DeletePair)).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        app.checkpoint();
        app.font.kerning.remove(k);
    }
}
