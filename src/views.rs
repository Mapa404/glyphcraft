//! Font View (overview), contextual palette, spacing & kerning, Font Info,
//! OpenType features, colour, hinting, export, extensions and settings.

use crate::app::*;
use crate::features;
use crate::geom;
use crate::i18n::{self, t as tr, tf, tn, tnf, LangChoice, Msg, P, T};
use crate::keys::{self, Action};
use crate::model::*;
use crate::sample;
use crate::tools::{self, Filter, FILTERS};
use crate::widgets::{chip, color_button, draw_icon, primary, Icon};
use eframe::egui::{self, Color32, RichText, Stroke};

// Overview item size from the original (OverviewItem.width/height/margin, 0x5c5e28..0x5c5e38).
pub const ITEM_W: f32 = 100.0;
pub const ITEM_H: f32 = 130.0;
pub const ITEM_MARGIN: f32 = 20.0;

pub fn heading(ui: &mut egui::Ui, t: &Theme, s: &str) {
    heading_as_is(ui, t, &s.to_uppercase());
}

/// For a heading that carries a name from the project, which keeps its own case.
fn heading_as_is(ui: &mut egui::Ui, t: &Theme, s: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(s).size(11.0).color(t.text_dim).strong());
    ui.add_space(2.0);
}

fn matches_filter(f: OvFilter, font: &Font, gi: usize) -> bool {
    let g = &font.glyphs[gi];
    let c = g.ch();
    match f {
        OvFilter::All => true,
        OvFilter::Upper => c.map(|c| c.is_uppercase()).unwrap_or(false),
        OvFilter::Lower => c.map(|c| c.is_lowercase()).unwrap_or(false),
        OvFilter::Digits => c.map(|c| c.is_ascii_digit()).unwrap_or(false),
        OvFilter::Punct => c.map(|c| !c.is_alphanumeric()).unwrap_or(false),
        OvFilter::Accented => c.map(|c| sample::decomposition(c).is_some()).unwrap_or(false),
        OvFilter::Other => c.is_none(),
        OvFilter::Empty => !font.is_drawn(gi),
        OvFilter::Drawn => font.is_drawn(gi),
    }
}

// ------------------------------------------------------------------ overview
pub fn overview(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::TopBottomPanel::top("ovbar").frame(egui::Frame::new().fill(t.bg).inner_margin(egui::Margin::symmetric(12, 8))).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (f, label) in [
                (OvFilter::All, T::OvAll),
                (OvFilter::Upper, T::OvUpper),
                (OvFilter::Lower, T::OvLower),
                (OvFilter::Digits, T::OvDigits),
                (OvFilter::Punct, T::OvPunct),
                (OvFilter::Accented, T::OvAccented),
                (OvFilter::Other, T::OvOther),
                (OvFilter::Empty, T::OvEmpty),
                (OvFilter::Drawn, T::OvDrawn),
            ] {
                let n = (0..app.font.glyphs.len()).filter(|&g| matches_filter(f, &app.font, g)).count();
                if chip(ui, &t, app.ov_filter == f, format!("{} {n}", tr(label))).clicked() {
                    app.ov_filter = f;
                }
            }
            ui.add_space(12.0);
            ui.add(egui::TextEdit::singleline(&mut app.ov_search).hint_text(RichText::new(tr(T::SearchHint)).color(t.text_dim)).desired_width(190.0));
        });
        let drawn = (0..app.font.glyphs.len()).filter(|&g| app.font.is_drawn(g)).count();
        let total = app.font.glyphs.len().max(1);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let percent = drawn * 100 / total;
            ui.label(RichText::new(tnf(P::Progress, total, &[("drawn", &drawn), ("percent", &percent)])).color(t.text_dim));
            ui.add(egui::ProgressBar::new(drawn as f32 / total as f32).desired_width(180.0).desired_height(10.0).fill(t.accent));
            // in a narrow window "Show:" and its masters move down together
            if ui.max_rect().width() < 700.0 {
                ui.end_row();
            } else {
                ui.add_space(12.0);
            }
            ui.label(RichText::new(tr(T::ViewAt)).color(t.text_dim));
            for mi in 0..app.font.masters.len() {
                let loc = app.font.masters[mi].location;
                if chip(ui, &t, (app.loc - loc).abs() < 1e-6, app.font.masters[mi].name.clone()).clicked() {
                    app.set_master(mi);
                }
            }
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.canvas)).show(ctx, |ui| {
        let search = app.ov_search.to_lowercase();
        let list: Vec<usize> = (0..app.font.glyphs.len())
            .filter(|&g| matches_filter(app.ov_filter, &app.font, g))
            .filter(|&g| {
                search.is_empty() || app.font.glyphs[g].name.to_lowercase().contains(&search) || app.font.glyphs[g].ch().map(|c| search.contains(c)).unwrap_or(false)
            })
            .collect();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let avail = ui.available_width();
            let cols = ((avail / ITEM_W).floor() as usize).max(1);
            let rows = list.len().div_ceil(cols);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(avail, rows as f32 * ITEM_H + 4.0), egui::Sense::click());
            let painter = ui.painter_at(rect);
            let loc = app.loc;
            let clip = ui.clip_rect();
            for (k, &gi) in list.iter().enumerate() {
                let (r, c) = (k / cols, k % cols);
                let cell = egui::Rect::from_min_size(rect.min + egui::vec2(c as f32 * ITEM_W, r as f32 * ITEM_H), egui::vec2(ITEM_W, ITEM_H));
                if !cell.intersects(clip) {
                    continue;
                }
                let selected = app.ov_sel == Some(gi);
                let drawn = app.font.is_drawn(gi);
                let bg = if selected { t.cell_sel } else if (r + c) % 2 == 0 { t.cell1 } else { t.cell2 };
                painter.rect_filled(cell, 0.0, bg);
                painter.rect_stroke(cell, 0.0, Stroke::new(1.0, t.cell_line), egui::StrokeKind::Inside);
                let label_h = 22.0;
                let gl_area = egui::Rect::from_min_max(cell.min + egui::vec2(4.0, 6.0), egui::pos2(cell.max.x - 4.0, cell.max.y - label_h));
                if drawn {
                    let px = (gl_area.height() * (ITEM_W - ITEM_MARGIN) / ITEM_W) as u32;
                    let (tex, _) = app.glyph_tex(ctx, gi, loc, px, t.ink);
                    let sz = egui::vec2(tex.size()[0] as f32, tex.size()[1] as f32);
                    let scale = (gl_area.width() / sz.x).min(1.0);
                    let r = egui::Rect::from_center_size(gl_area.center(), sz * scale);
                    painter.image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                } else if let Some(ch) = app.font.glyphs[gi].ch() {
                    painter.text(gl_area.center(), egui::Align2::CENTER_CENTER, ch.to_string(), egui::FontId::proportional(48.0), t.cell_empty);
                }
                if !app.font.glyphs[gi].layers.iter().all(|l| l.components.is_empty()) {
                    draw_icon(&painter, cell.min + egui::vec2(12.0, 11.0), 16.0, Icon::Link, t.canvas_accent);
                }
                if !incompatible_masters(&app.font, gi).is_empty() {
                    painter.text(cell.right_top() + egui::vec2(-5.0, 4.0), egui::Align2::RIGHT_TOP, "⚠", egui::FontId::proportional(13.0), t.canvas_accent);
                } else if !drawn {
                    painter.text(cell.right_top() + egui::vec2(-5.0, 4.0), egui::Align2::RIGHT_TOP, tr(T::EmptyCell), egui::FontId::proportional(10.0), t.canvas_text);
                }
                let lab = egui::Rect::from_min_max(egui::pos2(cell.min.x, cell.max.y - label_h), cell.max);
                painter.rect_filled(lab.shrink(1.0), 0.0, if selected { t.fill } else { bg });
                if selected {
                    // a thick frame, so the chosen letter does not rest on colour
                    painter.rect_stroke(cell, 0.0, Stroke::new(3.0, t.canvas_accent), egui::StrokeKind::Inside);
                }
                let name = &app.font.glyphs[gi].name;
                let name = if name.chars().count() > 13 { format!("{}…", name.chars().take(12).collect::<String>()) } else { name.clone() };
                painter.text(lab.center(), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(11.5), if selected { t.on_fill } else { t.ink });
            }
            if let Some(p) = resp.interact_pointer_pos() {
                let rel = p - rect.min;
                let k = (rel.y / ITEM_H).floor() as usize * cols + (rel.x / ITEM_W).floor() as usize;
                if let Some(&gi) = list.get(k) {
                    if resp.clicked() {
                        app.ov_sel = Some(gi);
                    }
                    if resp.double_clicked() {
                        app.ov_sel = Some(gi);
                        app.open_tab(Tab::Glyph(gi));
                    }
                }
            }
        });
    });
}

// ------------------------------------------------------------------ palette
pub fn palette(app: &mut App, ctx: &egui::Context, tab: Tab) {
    let t = app.theme;
    if matches!(tab, Tab::Info | Tab::Features | Tab::Export | Tab::Extensions | Tab::Settings | Tab::Hinting) {
        return;
    }
    egui::SidePanel::right("palette").exact_width(290.0).resizable(false).frame(egui::Frame::new().fill(t.menu).inner_margin(12)).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            // masters always available
            heading(ui, &t, tr(T::Master));
            ui.horizontal_wrapped(|ui| {
                for mi in 0..app.font.masters.len() {
                    let name = app.font.masters[mi].name.clone();
                    if chip(ui, &t, app.master == mi, name).clicked() {
                        app.set_master(mi);
                    }
                }
            });
            let (lo, hi) = app.font.master_range();
            if hi > lo {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr(T::Preview)).color(t.text_dim));
                    ui.add(egui::Slider::new(&mut app.loc, lo..=hi).step_by(1.0));
                });
            }
            match tab {
                Tab::Overview => palette_overview(app, ui),
                Tab::Glyph(gi) => palette_glyph(app, ui, gi),
                Tab::Kerning => crate::kern_panel::palette_kerning(app, ui),
                Tab::Color => palette_overview(app, ui),
                _ => {}
            }
        });
    });
}

fn palette_overview(app: &mut App, ui: &mut egui::Ui) {
    let t = app.theme;
    let Some(gi) = app.ov_sel.filter(|g| *g < app.font.glyphs.len()) else {
        heading(ui, &t, tr(T::Selection));
        ui.label(tr(T::PickInGrid));
        return;
    };
    let g = app.font.glyphs[gi].clone();
    heading(ui, &t, tr(T::SelectedGlyph));
    ui.label(RichText::new(&g.name).size(20.0).color(t.accent));
    let code = g.unicode.map(|u| format!("U+{u:04X}")).unwrap_or("—".into());
    ui.label(tf(T::UnicodeValue, &[("code", &code)]));
    let l = &g.layers[app.master];
    ui.label(tf(T::WidthValue, &[("width", &format!("{:.0}", l.width()))]));
    ui.label(format!("{}   ·   {}", tn(P::Outlines, l.contours.len()), tn(P::Components, l.components.len())));
    let inc = incompatible_masters(&app.font, gi);
    if !inc.is_empty() {
        ui.colored_label(t.accent, tr(T::MastersDontMatch));
    }
    let users = app.font.users_of(&g.name);
    if !users.is_empty() {
        let names: Vec<String> = users.iter().map(|u| app.font.glyphs[*u].name.clone()).collect();
        ui.label(RichText::new(tf(T::UsedIn, &[("names", &names.join(", "))])).color(t.text_dim));
    }
    ui.add_space(6.0);
    if ui.button(tr(T::OpenToDraw)).clicked() {
        app.open_tab(Tab::Glyph(gi));
    }
    if let Some(c) = g.ch() {
        if let Some((b, a)) = sample::decomposition(c) {
            if ui.button(tf(T::BuildComposite, &[("base", &b), ("accent", &a)])).on_hover_text(tr(T::BuildCompositeTip)).clicked() {
                app.checkpoint();
                sample::build_from_components(&mut app.font, c, b, a);
            }
        }
    }
    if ui.button(tr(T::DuplicateAlternate)).clicked() {
        app.checkpoint();
        let mut ng = g.clone();
        let mut name = format!("{}.alt", g.name);
        while app.font.find(&name).is_some() {
            name.push('1');
        }
        ng.name = name;
        ng.unicode = None;
        app.font.glyphs.push(ng);
        app.ov_sel = Some(app.font.glyphs.len() - 1);
    }
    if ui.button(tr(T::ClearMaster)).clicked() {
        app.checkpoint();
        let l = &mut app.font.glyphs[gi].layers[app.master];
        l.contours.clear();
        l.components.clear();
    }
    heading(ui, &t, tr(T::NewGlyph));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut app.add_comp).hint_text(RichText::new(tr(T::NameOrCharacter)).color(t.text_dim)).desired_width(140.0));
        if ui.button(tr(T::Add)).clicked() && !app.add_comp.trim().is_empty() {
            let s = app.add_comp.trim().to_string();
            let mut chars = s.chars();
            let (name, uni) = match (chars.next(), chars.next()) {
                (Some(c), None) => (sample::glyph_name(c), Some(c as u32)),
                _ => (s.clone(), None),
            };
            if app.font.find(&name).is_none() {
                app.checkpoint();
                let g = app.font.new_glyph(&name, uni);
                app.font.glyphs.push(g);
                app.ov_sel = Some(app.font.glyphs.len() - 1);
                app.add_comp.clear();
            } else {
                app.status = Msg::Text(T::AlreadyExists, vec![("name", Msg::Raw(name))]);
            }
        }
    });
}

fn filters_ui(app: &mut App, ui: &mut egui::Ui, gi: usize) {
    let t = app.theme;
    heading(ui, &t, tr(T::Filters));
    let mut chosen: Option<(Filter, bool)> = None;
    // as many per row as fit, whatever the length of the names
    ui.horizontal_wrapped(|ui| {
        for (f, name, tip) in FILTERS {
            if ui.button(tr(name)).on_hover_text(tr(tip)).clicked() {
                chosen = Some((f, ui.input(|i| i.modifiers.shift)));
            }
        }
    });
    ui.label(RichText::new(tr(T::FiltersAllMasters)).size(11.0).color(t.text_dim));
    if let Some((f, all)) = chosen {
        app.checkpoint();
        let grid = app.settings.grid;
        let masters: Vec<usize> = if all { (0..app.font.masters.len()).collect() } else { vec![app.master] };
        for mi in masters {
            tools::apply_filter(&mut app.font.glyphs[gi].layers[mi], f, grid);
        }
        app.status = T::FilterApplied.into();
    }
}

fn palette_glyph(app: &mut App, ui: &mut egui::Ui, gi: usize) {
    let t = app.theme;
    let mi = app.master;
    if gi >= app.font.glyphs.len() {
        return;
    }
    // ---- selection
    heading(ui, &t, tr(T::OutlinesTitle));
    ui.horizontal_wrapped(|ui| {
        let picked = !app.sel.is_empty();
        if ui.add_enabled(picked, egui::Button::new(tr(T::Copy))).on_hover_text("⌘C").clicked() {
            app.copy_contours(ui.ctx());
        }
        if ui.add_enabled(picked, egui::Button::new(tr(T::CutShort))).on_hover_text("⌘X").clicked() {
            app.cut_contours(ui.ctx());
        }
        if ui.button(tr(T::Paste)).on_hover_text("⌘V").clicked() {
            app.paste_contours();
        }
        if ui.add_enabled(picked, egui::Button::new(tr(T::Duplicate))).on_hover_text("Shift ⌘D").clicked() {
            app.duplicate_contours();
        }
    });
    heading(ui, &t, tr(T::Selection));
    let sel = app.sel.clone();
    if sel.is_empty() {
        ui.label(RichText::new(tr(match app.tool {
            Tool::Pen => T::HelpPen,
            Tool::Point => T::HelpPoints,
            Tool::Hand => T::HelpHand,
            Tool::Zoom => T::HelpZoom,
            Tool::Rect => T::HelpRect,
            Tool::Ellipse => T::HelpEllipse,
        })).color(t.text_dim));
    } else if let Some(s) = sel.first().copied() {
        let layer = &app.font.glyphs[gi].layers[mi];
        if let Some(p) = layer.contours.get(s.c).and_then(|c| c.pts.get(s.i)).cloned() {
            ui.label(tn(P::PointsSelected, sel.len()));
            let mut v = match s.part {
                Part::Point => p.p,
                Part::In => p.hin.unwrap_or(p.p),
                Part::Out => p.hout.unwrap_or(p.p),
            };
            let before = v;
            ui.horizontal(|ui| {
                ui.label("x");
                ui.add(num(&mut v.x).speed(0.5).max_decimals(1));
                ui.label("y");
                ui.add(num(&mut v.y).speed(0.5).max_decimals(1));
            });
            if v != before {
                app.checkpoint();
                let d = v.sub(before);
                let l = &mut app.font.glyphs[gi].layers[mi];
                if let Some(pt) = l.contours.get_mut(s.c).and_then(|c| c.pts.get_mut(s.i)) {
                    match s.part {
                        Part::Point => pt.translate(d),
                        Part::In => pt.hin = Some(v),
                        Part::Out => pt.hout = Some(v),
                    }
                }
            }
            let mut smooth = p.smooth;
            if ui.checkbox(&mut smooth, tr(T::SmoothPoint)).changed() {
                app.checkpoint();
                if let Some(pt) = app.font.glyphs[gi].layers[mi].contours.get_mut(s.c).and_then(|c| c.pts.get_mut(s.i)) {
                    pt.smooth = smooth;
                }
            }
            // contour actions
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr(T::ReverseOutline)).clicked() {
                    app.checkpoint();
                    if let Some(c) = app.font.glyphs[gi].layers[mi].contours.get_mut(s.c) {
                        geom::reverse(c);
                    }
                    app.sel.clear();
                }
                let closed = app.font.glyphs[gi].layers[mi].contours.get(s.c).map(|c| c.closed).unwrap_or(true);
                if ui.button(tr(if closed { T::OpenOutline } else { T::CloseOutline })).clicked() {
                    app.checkpoint();
                    if let Some(c) = app.font.glyphs[gi].layers[mi].contours.get_mut(s.c) {
                        c.closed = !c.closed;
                    }
                }
                if ui.button(tr(T::StartPoint)).on_hover_text(tr(T::StartPointTip)).clicked() {
                    app.checkpoint();
                    if let Some(c) = app.font.glyphs[gi].layers[mi].contours.get_mut(s.c) {
                        c.pts.rotate_left(s.i);
                    }
                    app.sel.clear();
                }
            });
        }
    }
    // ---- metrics
    heading(ui, &t, tr(T::Spacing));
    let (cs, _, _) = outline_master(&app.font, gi, mi);
    let bb = geom::bbox(&cs);
    let l = app.font.glyphs[gi].layers[mi].clone();
    let mut lsb = bb.map(|b| b.min.x - l.left).unwrap_or(0.0);
    let mut rsb = bb.map(|b| l.right - b.max.x).unwrap_or(0.0);
    let mut width = l.width();
    let (l0, r0, w0) = (lsb, rsb, width);
    egui::Grid::new("metrics").num_columns(2).show(ui, |ui| {
        ui.label(tr(T::LeftBearing));
        ui.add(num(&mut lsb).speed(0.5).max_decimals(1));
        ui.end_row();
        ui.label(tr(T::RightBearing));
        ui.add(num(&mut rsb).speed(0.5).max_decimals(1));
        ui.end_row();
        ui.label(tr(T::Width));
        let r = ui.add(num(&mut width).speed(0.5).max_decimals(1));
        ui.data_mut(|d| d.insert_temp(egui::Id::new("campo-ancho"), r.rect));
        ui.end_row();
    });
    if lsb != l0 || rsb != r0 || width != w0 {
        app.checkpoint();
        let layer = &mut app.font.glyphs[gi].layers[mi];
        layer.left -= lsb - l0;
        layer.right += rsb - r0;
        layer.right += width - w0;
    }
    // ---- components
    heading(ui, &t, tr(T::ComponentsTitle));
    let comps = app.font.glyphs[gi].layers[mi].components.clone();
    let mut remove: Option<usize> = None;
    let mut changed: Option<(usize, f64, f64)> = None;
    let mut open: Option<usize> = None;
    for (k, c) in comps.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.link(&c.glyph).on_hover_text(tr(T::OpenComponent)).clicked() {
                open = app.font.find(&c.glyph);
            }
            let (mut dx, mut dy) = (c.dx, c.dy);
            ui.add(num(&mut dx).speed(0.5).prefix("x ").max_decimals(1));
            ui.add(num(&mut dy).speed(0.5).prefix("y ").max_decimals(1));
            if dx != c.dx || dy != c.dy {
                changed = Some((k, dx, dy));
            }
            if ui.small_button("×").clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(g) = open {
        app.open_tab(Tab::Glyph(g));
    }
    if let Some((k, dx, dy)) = changed {
        app.checkpoint();
        let c = &mut app.font.glyphs[gi].layers[mi].components[k];
        c.dx = dx;
        c.dy = dy;
    }
    if let Some(k) = remove {
        app.checkpoint();
        for l in &mut app.font.glyphs[gi].layers {
            if k < l.components.len() {
                l.components.remove(k);
            }
        }
    }
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("addcomp").selected_text(if app.add_comp.is_empty() { tr(T::PickGlyph).to_string() } else { app.add_comp.clone() }).width(130.0).show_ui(ui, |ui| {
            for g in &app.font.glyphs {
                if g.name != app.font.glyphs[gi].name {
                    ui.selectable_value(&mut app.add_comp, g.name.clone(), &g.name);
                }
            }
        });
        if ui.button(tr(T::Add)).clicked() && app.font.find(&app.add_comp).is_some() {
            app.checkpoint();
            let name = app.add_comp.clone();
            for l in &mut app.font.glyphs[gi].layers {
                l.components.push(Component { glyph: name.clone(), dx: 0.0, dy: 0.0 });
            }
        }
    });
    if !comps.is_empty() && ui.button(tr(T::Decompose)).clicked() {
        app.checkpoint();
        for m in 0..app.font.masters.len() {
            let (cs, _, _) = outline_master(&app.font, gi, m);
            let l = &mut app.font.glyphs[gi].layers[m];
            l.contours = cs;
            l.components.clear();
        }
    }
    let users = app.font.users_of(&app.font.glyphs[gi].name);
    if !users.is_empty() {
        let names: Vec<String> = users.iter().map(|u| app.font.glyphs[*u].name.clone()).collect();
        ui.label(RichText::new(tf(T::UpdatesToo, &[("names", &names.join(", "))])).size(11.5).color(t.text_dim));
    }
    // ---- interpolation
    heading(ui, &t, tr(T::Interpolation));
    let inc = incompatible_masters(&app.font, gi);
    if inc.is_empty() {
        ui.colored_label(t.text, tr(T::Compatible));
    } else {
        ui.colored_label(t.accent, tr(T::PointsDiffer));
    }
    if app.font.masters.len() > 1 && ui.button(tr(T::CopyToMasters)).clicked() {
        app.checkpoint();
        let src = app.font.glyphs[gi].layers[mi].clone();
        for (k, l) in app.font.glyphs[gi].layers.iter_mut().enumerate() {
            if k != mi {
                *l = src.clone();
            }
        }
    }
    filters_ui(app, ui, gi);
}

// ------------------------------------------------------------------ kerning
pub fn kerning(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::TopBottomPanel::top("kbar").frame(egui::Frame::new().fill(t.bg).inner_margin(egui::Margin::symmetric(12, 8))).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(T::TextLabel));
            let room = (ui.available_width() - 20.0).clamp(160.0, 400.0);
            ui.add(egui::TextEdit::singleline(&mut app.kern_text).desired_width(room));
            let [first, second, third] = i18n::SPACING_SAMPLES;
            for s in [first, second, third, tr(T::KerningSample)] {
                if ui.small_button(s).clicked() {
                    app.kern_text = s.into();
                    app.kern_sel = None;
                }
            }
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.canvas)).show(ctx, |ui| {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click());
        let run = app.shape_text(&app.kern_text.clone());
        let loc = app.font.masters[app.master].location;
        let px = ((resp.rect.height() * 0.45).min(260.0)) as u32;
        let top = resp.rect.top() + 40.0;
        let m = app.font.metrics.clone();
        let em = m.top_limit - m.bottom_limit;
        let scale = px as f64 / em;
        let base_y = top + ((m.top_limit - m.base) * scale) as f32;
        painter.hline(resp.rect.x_range(), base_y, Stroke::new(1.0, t.guide));
        let pos = app.draw_run(ctx, &painter, &run, resp.rect.left() + 30.0, top, px, loc, t.ink, None);
        // side bearings and kerning marks
        for (k, (x, w)) in pos.iter().enumerate() {
            painter.vline(*x, (top + px as f32 * 0.05)..=(top + px as f32 * 0.95), Stroke::new(1.0, t.kern_guide));
            painter.vline(*x + *w, (top + px as f32 * 0.05)..=(top + px as f32 * 0.95), Stroke::new(1.0, t.kern_guide));
            if k > 0 {
                if let (Some(a), Some(b)) = (run[k - 1], run[k]) {
                    let kv = app.kern_between(a, b, loc);
                    if kv != 0.0 {
                        painter.text(egui::pos2(*x, top + px as f32 + 6.0), egui::Align2::CENTER_TOP, format!("{kv:.0}"), egui::FontId::proportional(13.0), t.canvas_accent);
                    }
                }
            }
        }
        if let Some(k) = app.kern_sel {
            if let Some((x, w)) = pos.get(k) {
                let r = egui::Rect::from_min_size(egui::pos2(*x, top), egui::vec2(*w, px as f32));
                painter.rect_stroke(r, 0.0, Stroke::new(2.0, t.canvas_accent), egui::StrokeKind::Outside);
            }
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                app.kern_sel = pos.iter().position(|(x, w)| p.x >= *x && p.x < x + w);
            }
        }
        // wraps when the window is narrow
        let help = tf(T::KerningFooter, &[("master", &app.font.masters[app.master].name)]);
        let galley = painter.layout(help, egui::FontId::proportional(13.0), t.canvas_text, (resp.rect.width() - 60.0).max(100.0));
        painter.galley(resp.rect.left_bottom() + egui::vec2(30.0, -20.0 - galley.size().y), galley, t.canvas_text);
        // arrows adjust kerning
        if !ctx.wants_keyboard_input() {
            if let Some(k) = app.kern_sel.filter(|k| *k > 0 && *k < run.len()) {
                let step = if ctx.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
                let d = ctx.input(|i| if i.key_pressed(egui::Key::ArrowLeft) { -step } else if i.key_pressed(egui::Key::ArrowRight) { step } else { 0.0 });
                if d != 0.0 {
                    if let (Some(a), Some(b)) = (run[k - 1], run[k]) {
                        let (an, bn) = (app.font.glyphs[a].name.clone(), app.font.glyphs[b].name.clone());
                        let mi = app.master;
                        let cur = app.font.kern_entry(&an, &bn).and_then(|p| p.values.get(mi).copied()).unwrap_or(0.0);
                        let (left, right) = app.font.kern_target(&an, &bn);
                        crate::kern_panel::adjust(app, &left, &right, mi, cur + d);
                    }
                }
            }
        }
    });
}

// ------------------------------------------------------------------ font info
pub fn font_info(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg).inner_margin(20)).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let before = serde_json::to_string(&(&app.font.family, &app.font.subfamily, &app.font.version, &app.font.designer, &app.font.copyright, app.font.units_per_em, &app.font.metrics, &app.font.axis_tag, &app.font.axis_name, &app.font.masters, &app.font.instances)).unwrap_or_default();
            let snapshot = app.font.clone();
            // two columns side by side, or one under the other when narrow
            let count = if ui.available_width() >= 900.0 { 2 } else { 1 };
            ui.columns(count, |cols| {
                let ui = &mut cols[0];
                heading(ui, &t, tr(T::FontData));
                egui::Grid::new("names").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr(T::Family));
                    ui.text_edit_singleline(&mut app.font.family);
                    ui.end_row();
                    ui.label(tr(T::Style));
                    ui.text_edit_singleline(&mut app.font.subfamily);
                    ui.end_row();
                    ui.label(tr(T::Version));
                    ui.text_edit_singleline(&mut app.font.version);
                    ui.end_row();
                    ui.label(tr(T::Designer));
                    ui.text_edit_singleline(&mut app.font.designer);
                    ui.end_row();
                    ui.label(tr(T::Copyright));
                    ui.text_edit_singleline(&mut app.font.copyright);
                    ui.end_row();
                    ui.label(tr(T::UnitsPerEm));
                    let r = ui.add(num(&mut app.font.units_per_em).range(16..=16384));
                    ui.data_mut(|d| d.insert_temp(egui::Id::new("campo-upm"), r.rect));
                    ui.end_row();
                });
                heading(ui, &t, tr(T::VerticalMetrics));
                egui::Grid::new("metrics_info").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    let m = &mut app.font.metrics;
                    for (label, v) in [(T::TopLimit, &mut m.top_limit), (T::CapHeight, &mut m.cap), (T::XHeight, &mut m.xheight), (T::Baseline, &mut m.base), (T::Descender, &mut m.descender), (T::BottomLimit, &mut m.bottom_limit)] {
                        ui.label(tr(label));
                        ui.add(num(v).speed(0.5));
                        ui.end_row();
                    }
                });
                heading(ui, &t, tr(T::TypeFeatures));
                let parsed = features::parse(&app.font.features, &app.font);
                for f in &parsed.features {
                    ui.label(format!("{} — {}, {}", f.tag, tn(P::Substitutions, f.subs.len()), tn(P::Adjustments, f.pos.len())));
                }
                if ui.button(tr(T::EditFeatures)).clicked() {
                    app.open_tab(Tab::Features);
                }

                let ui = &mut cols[count - 1];
                heading(ui, &t, tr(T::DesignAxis));
                ui.horizontal(|ui| {
                    ui.label(tr(T::AxisTag));
                    ui.add(egui::TextEdit::singleline(&mut app.font.axis_tag).desired_width(50.0).char_limit(4));
                    ui.label(tr(T::Name));
                    ui.add(egui::TextEdit::singleline(&mut app.font.axis_name).desired_width(100.0));
                });
                heading(ui, &t, tr(T::Masters));
                let mut del: Option<usize> = None;
                let var_names: Vec<String> = {
                    let mut v: Vec<String> = app.font.masters.iter().flat_map(|m| m.vars.keys().cloned()).collect();
                    v.sort();
                    v.dedup();
                    v
                };
                egui::Grid::new("masters").striped(true).num_columns(3 + var_names.len()).show(ui, |ui| {
                    ui.label(RichText::new(tr(T::Name)).color(t.text_dim));
                    ui.label(RichText::new(tr(T::Position)).color(t.text_dim));
                    for v in &var_names {
                        ui.label(RichText::new(format!("${v}")).color(t.text_dim));
                    }
                    ui.label("");
                    ui.end_row();
                    let n = app.font.masters.len();
                    for (k, m) in app.font.masters.iter_mut().enumerate() {
                        ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(90.0));
                        ui.add(num(&mut m.location).speed(1.0));
                        for v in &var_names {
                            let val = m.vars.entry(v.clone()).or_insert(0.0);
                            ui.add(num(val).speed(0.5));
                        }
                        if n > 1 && ui.small_button("×").clicked() {
                            del = Some(k);
                        }
                        ui.end_row();
                    }
                });
                if let Some(k) = del {
                    app.checkpoint_with(snapshot.clone());
                    app.font.remove_master(k);
                    app.set_master(0);
                }
                ui.horizontal(|ui| {
                    if ui.button(tr(T::AddMaster)).clicked() {
                        app.checkpoint_with(snapshot.clone());
                        let (_, hi) = app.font.master_range();
                        let cur = app.master;
                        let n = app.font.masters.len() + 1;
                        app.font.add_master(&tf(T::NewMasterName, &[("n", &n)]), hi + 100.0, cur);
                    }
                    if ui.button(tr(T::AddVariable)).on_hover_text(tr(T::AddVariableTip)).clicked() {
                        let mut k = 1;
                        while app.font.masters[0].vars.contains_key(&format!("var{k}")) {
                            k += 1;
                        }
                        for m in &mut app.font.masters {
                            m.vars.insert(format!("var{k}"), 0.0);
                        }
                    }
                });
                heading(ui, &t, tr(T::Instances));
                let (lo, hi) = app.font.master_range();
                let mut del: Option<usize> = None;
                // plain rows: a grid squeezes the name field until the name is cut off
                for (k, i) in app.font.instances.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut i.export, "");
                        ui.add(egui::TextEdit::singleline(&mut i.name).desired_width(110.0));
                        ui.add(egui::Slider::new(&mut i.location, lo..=hi.max(lo + 1.0)).step_by(1.0));
                        if ui.small_button("×").clicked() {
                            del = Some(k);
                        }
                    });
                }
                if let Some(k) = del {
                    app.font.instances.remove(k);
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr(T::AddInstance)).clicked() {
                        app.font.instances.push(Instance { name: tr(T::NewInstanceName).into(), location: (lo + hi) / 2.0, export: true });
                    }
                    if ui.button(tr(T::WeightInstances)).on_hover_text(tr(T::WeightInstancesTip)).clicked() {
                        app.font.instances.clear();
                        for (w, name) in i18n::WEIGHT_NAMES {
                            if w >= lo && w <= hi {
                                app.font.instances.push(Instance { name: name.into(), location: w, export: true });
                            }
                        }
                    }
                });
                heading(ui, &t, tr(T::Compatibility));
                let bad: Vec<String> = (0..app.font.glyphs.len()).filter(|&g| !incompatible_masters(&app.font, g).is_empty()).map(|g| app.font.glyphs[g].name.clone()).collect();
                if bad.is_empty() {
                    ui.colored_label(t.text, tr(T::AllInterpolate));
                } else {
                    ui.colored_label(t.accent, tnf(P::Incompatible, bad.len(), &[("names", &bad.join(", "))]));
                }
            });
            let after = serde_json::to_string(&(&app.font.family, &app.font.subfamily, &app.font.version, &app.font.designer, &app.font.copyright, app.font.units_per_em, &app.font.metrics, &app.font.axis_tag, &app.font.axis_name, &app.font.masters, &app.font.instances)).unwrap_or_default();
            if before != after {
                app.checkpoint_with(snapshot.clone());
            }
        });
    });
}

// ------------------------------------------------------------------ features
pub fn features_view(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    let parsed = features::parse(&app.font.features, &app.font);
    let width = (ctx.screen_rect().width() * 0.4).min(420.0);
    egui::SidePanel::right("feat_test").exact_width(width).frame(egui::Frame::new().fill(t.menu).inner_margin(14)).show(ctx, |ui| {
        egui::ScrollArea::vertical().id_salt("feat_side").show(ui, |ui| {
        heading(ui, &t, tr(T::TryIt));
        ui.add(egui::TextEdit::singleline(&mut app.feat_test).desired_width(f32::INFINITY));
        ui.horizontal_wrapped(|ui| {
            for tag in features::feature_tags(&parsed) {
                let mut on = !app.feat_off.get(&tag).copied().unwrap_or(false);
                if ui.checkbox(&mut on, &tag).changed() {
                    app.feat_off.insert(tag.clone(), !on);
                    app.rev += 1;
                }
            }
        });
        let (resp, painter) = ui.allocate_painter(egui::vec2(ui.available_width(), 130.0), egui::Sense::hover());
        painter.rect_filled(resp.rect, 4.0, t.canvas);
        let run = app.shape_text(&app.feat_test.clone());
        let loc = app.loc;
        app.draw_run(ctx, &painter, &run, resp.rect.left() + 8.0, resp.rect.top() + 8.0, 110, loc, t.ink, None);
        let names: Vec<String> = run.iter().map(|g| g.map(|g| app.font.glyphs[g].name.clone()).unwrap_or("?".into())).collect();
        ui.label(RichText::new(tf(T::GlyphList, &[("names", &names.join(" "))])).size(12.0).color(t.text_dim));
        heading(ui, &t, tr(T::Review));
        if parsed.errors.is_empty() {
            ui.colored_label(t.text, tr(T::NoErrors));
        } else {
            for e in &parsed.errors {
                ui.colored_label(t.accent, format!("⚠ {e}"));
            }
        }
        heading(ui, &t, tr(T::VarsPerInstance));
        let vars: Vec<String> = {
            let mut v: Vec<String> = app.font.masters.iter().flat_map(|m| m.vars.keys().cloned()).collect();
            v.sort();
            v.dedup();
            v
        };
        egui::Grid::new("varsinst").striped(true).show(ui, |ui| {
            ui.label("");
            for i in &app.font.instances {
                ui.label(&i.name);
            }
            ui.end_row();
            for v in &vars {
                ui.label(format!("${v}"));
                for i in &app.font.instances {
                    ui.label(format!("{:.1}", app.font.var_at(v, i.location).unwrap_or(0.0)));
                }
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new(tr(T::SyntaxHelp)).size(11.5).color(t.text_dim));
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg).inner_margin(14)).show(ctx, |ui| {
        heading(ui, &t, tr(T::FeatureCode));
        egui::ScrollArea::vertical().show(ui, |ui| {
            let r = ui.add(egui::TextEdit::multiline(&mut app.font.features).code_editor().desired_width(f32::INFINITY).desired_rows(30));
            if r.changed() {
                app.touch();
            }
        });
    });
}

// ------------------------------------------------------------------ colour
pub fn color_view(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg).inner_margin(20)).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
        heading(ui, &t, tr(T::PaletteTitle));
        let before = app.font.clone();
        ui.horizontal_wrapped(|ui| {
            let mut del: Option<usize> = None;
            let mut picked = false;
            for (k, c) in app.font.palette.iter_mut().enumerate() {
                ui.vertical(|ui| {
                    if color_button(ui, &t, c, tr(T::EditColor), tr(T::Opacity)) {
                        picked = true;
                    }
                    if ui.small_button(format!("× {k}")).clicked() {
                        del = Some(k);
                    }
                });
            }
            if picked {
                app.checkpoint_with(before.clone());
            }
            if let Some(k) = del {
                app.checkpoint();
                app.font.palette.remove(k);
            }
            if ui.button(tr(T::AddColor)).clicked() {
                app.checkpoint();
                app.font.palette.push([120, 120, 120, 255]);
            }
        });
        ui.add_space(10.0);
        let Some(gi) = app.ov_sel.filter(|g| *g < app.font.glyphs.len()) else {
            ui.label(tr(T::PickToColor));
            return;
        };
        let mi = app.master;
        heading_as_is(ui, &t, &crate::i18n::upper_with_name(T::ColorLayers, &app.font.glyphs[gi].name));
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            let n = app.font.glyphs[gi].layers[mi].contours.len();
            if n == 0 {
                ui.label(tr(T::NoOwnOutlines));
            }
            for k in 0..n {
                let cur = app.font.glyphs[gi].layers[mi].contours[k].color;
                ui.horizontal(|ui| {
                    ui.label(tf(T::OutlineNumber, &[("n", &(k + 1))]));
                    let txt = cur.map(|c| tf(T::ColorNumber, &[("n", &c)])).unwrap_or(tr(T::TextColor).into());
                    let mut newc = cur;
                    egui::ComboBox::from_id_salt(("col", k)).selected_text(txt).show_ui(ui, |ui| {
                        ui.selectable_value(&mut newc, None, tr(T::TextColor));
                        for (pi, c) in app.font.palette.iter().enumerate() {
                            // the sample of the colour is a square; the name stays readable
                            ui.horizontal(|ui| {
                                let (sw, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                                ui.painter().rect(sw, 2.0, Color32::from_rgb(c[0], c[1], c[2]), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                                ui.selectable_value(&mut newc, Some(pi), tf(T::ColorNumber, &[("n", &pi)]));
                            });
                        }
                    });
                    if newc != cur {
                        app.checkpoint();
                        for l in &mut app.font.glyphs[gi].layers {
                            if let Some(c) = l.contours.get_mut(k) {
                                c.color = newc;
                            }
                        }
                    }
                });
            }
            heading(ui, &t, tr(T::BitmapEmoji));
            if app.font.glyphs[gi].bitmap_png.is_some() {
                ui.label(tr(T::HasImage));
                if ui.button(tr(T::RemoveImage)).clicked() {
                    app.checkpoint();
                    app.font.glyphs[gi].bitmap_png = None;
                }
            } else {
                ui.label(RichText::new(tr(T::NoImage)).color(t.text_dim));
            }
            if ui.button(tr(T::ImportPng)).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() {
                    if let Ok(b) = std::fs::read(&p) {
                        app.checkpoint();
                        app.font.glyphs[gi].bitmap_png = Some(b);
                    }
                }
            }
            ui.checkbox(&mut app.export.sbix, tr(T::IncludeSbix));
            let ui = &mut cols[1];
            let (resp, painter) = ui.allocate_painter(egui::vec2(ui.available_width(), 300.0), egui::Sense::hover());
            painter.rect_filled(resp.rect, 4.0, t.canvas);
            let loc = app.font.masters[mi].location;
            let (tex, _) = app.glyph_tex(ctx, gi, loc, 280, t.ink);
            let sz = egui::vec2(tex.size()[0] as f32, tex.size()[1] as f32);
            let s = (resp.rect.width() / sz.x).min(1.0);
            painter.image(tex.id(), egui::Rect::from_center_size(resp.rect.center(), sz * s), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        });
        });
    });
}

// ------------------------------------------------------------------ hinting
pub fn hinting_view(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg).inner_margin(20)).show(ctx, |ui| {
        heading(ui, &t, tr(T::HintingMode));
        ui.horizontal_wrapped(|ui| {
            for (m, label) in [(HintMode::None, T::NoHinting), (HintMode::TrueTypeAuto, T::TrueTypeAuto), (HintMode::PostScriptAuto, T::PostScriptAuto)] {
                if chip(ui, &t, app.font.hinting == m, tr(label)).clicked() {
                    app.font.hinting = m;
                    app.touch();
                }
            }
        });
        ui.label(RichText::new(tr(T::HintingHelp)).color(t.text_dim));
        ui.horizontal(|ui| {
            ui.label(tr(T::TextLabel));
            ui.text_edit_singleline(&mut app.hint_text);
        });
        ui.add_space(8.0);
        let run = app.shape_text(&app.hint_text.clone());
        let loc = app.loc;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for ppem in [9u32, 11, 13, 16, 20, 28] {
                ui.label(RichText::new(format!("{ppem} px")).color(t.text_dim));
                ui.horizontal(|ui| {
                    for mode in [HintMode::None, app.font.hinting] {
                        let key = format!("hint{ppem}:{:?}:{}:{}", mode, app.hint_text, app.rev);
                        app.check_tex_rev();
                        let tex = if let Some(t) = app.tex.get(&key) {
                            t.clone()
                        } else {
                            let img = render_hinted(app, &run, ppem, mode, loc);
                            let t = ctx.load_texture(key.clone(), img, egui::TextureOptions::NEAREST);
                            app.tex.insert(key, t.clone());
                            t
                        };
                        let z = 3.0;
                        let sz = egui::vec2(tex.size()[0] as f32 * z, tex.size()[1] as f32 * z);
                        egui::Frame::new().fill(t.canvas).inner_margin(4).show(ui, |ui| {
                            ui.image((tex.id(), sz));
                        });
                        ui.add_space(10.0);
                    }
                });
            }
        });
    });
}

fn render_hinted(app: &App, run: &[Option<usize>], ppem: u32, mode: HintMode, loc: f64) -> egui::ColorImage {
    let m = &app.font.metrics;
    let s = ppem as f64 / 100.0;
    let mut contours = vec![];
    let mut x = 0.0;
    let mut prev: Option<usize> = None;
    for g in run.iter().flatten() {
        if let Some(p) = prev {
            x += app.kern_between(p, *g, loc);
        }
        let (cs, l, r) = outline_at(&app.font, *g, loc);
        let w = r - l;
        let adv = if mode == HintMode::TrueTypeAuto { ((w * s).round() / s).max(0.0) } else { w };
        let shift = x - l;
        let moved: Vec<Contour> = cs
            .into_iter()
            .map(|mut c| {
                for p in &mut c.pts {
                    p.translate(v2(shift, 0.0));
                }
                c
            })
            .collect();
        contours.extend(tools::hint_contours(&moved, ppem as f64, m, mode));
        x += adv;
        prev = Some(*g);
    }
    let wpx = ((x * s).ceil() as usize + 2).max(4);
    let hpx = (((m.top_limit - m.bottom_limit) * s).ceil() as usize + 2).max(4);
    let top = ((m.top_limit * s).ceil()) / s;
    app.render_rgba(&contours, wpx, hpx, s, v2(-1.0 / s, top), app.theme.ink)
}

// ------------------------------------------------------------------ export
pub fn export_view(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg).inner_margin(24)).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        heading(ui, &t, tr(T::Formats));
        ui.checkbox(&mut app.export.otf, tr(T::FormatOtf));
        ui.checkbox(&mut app.export.ttf, tr(T::FormatTtf));
        ui.checkbox(&mut app.export.woff, tr(T::FormatWoff));
        ui.checkbox(&mut app.export.variable, tr(T::FormatVariable));
        ui.checkbox(&mut app.export.sbix, tr(T::FormatSbix));
        ui.label(RichText::new(tr(T::ExportNote)).color(t.text_dim));
        heading(ui, &t, tr(T::Instances));
        for i in &mut app.font.instances {
            ui.checkbox(&mut i.export, format!("{}  ({} {:.0})", i.name, app.font.axis_tag, i.location));
        }
        heading(ui, &t, tr(T::Folder));
        ui.horizontal(|ui| {
            let mut s = app.export.folder.display().to_string();
            let room = (ui.available_width() - 100.0).clamp(120.0, 460.0);
            if ui.add(egui::TextEdit::singleline(&mut s).desired_width(room)).changed() {
                app.export.folder = s.into();
            }
            if ui.button(tr(T::Choose)).clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    app.export.folder = p;
                }
            }
        });
        ui.add_space(14.0);
        if primary(ui, &t, RichText::new(format!("  {}  (⌘E)  ", tr(T::ExportAll))).size(18.0), egui::vec2(240.0, 44.0)).clicked() {
            app.do_export();
        }
        ui.add_space(10.0);
        if !app.export_log.is_empty() {
            heading(ui, &t, tr(T::Result));
            for l in &app.export_log {
                ui.label(format!("• {l}"));
            }
            if ui.button(tr(T::ShowInFinder)).clicked() {
                let _ = std::process::Command::new("open").arg(&app.export.folder).spawn();
            }
        }
        });
    });
}

// ------------------------------------------------------------------ extensions
pub fn extensions_view(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::SidePanel::left("scripts").exact_width(260.0).frame(egui::Frame::new().fill(t.menu).inner_margin(12)).show(ctx, |ui| {
        egui::ScrollArea::vertical().id_salt("script_side").show(ui, |ui| {
        heading(ui, &t, tr(T::ScriptsTitle));
        let list = app.scripts.clone();
        for (k, p) in list.iter().enumerate() {
            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if chip(ui, &t, app.script_sel == Some(k), name).clicked() {
                app.script_sel = Some(k);
                app.script_code = std::fs::read_to_string(p).unwrap_or_default();
                app.script_out = Msg::default();
            }
        }
        ui.add_space(8.0);
        if ui.button(tr(T::NewScript)).clicked() {
            let dir = tools::scripts_dir(&app.cfg);
            let named = |k: u32| dir.join(format!("{}.py", tf(T::MyScript, &[("n", &k)])));
            let mut k = 1;
            while named(k).exists() {
                k += 1;
            }
            let p = named(k);
            let _ = std::fs::write(&p, tools::new_script_template());
            app.scripts = tools::list_scripts(&app.cfg);
            app.script_sel = app.scripts.iter().position(|x| *x == p);
            app.script_code = tools::new_script_template();
        }
        if ui.button(tr(T::OpenPlugins)).clicked() {
            let _ = std::process::Command::new("open").arg(tools::scripts_dir(&app.cfg)).spawn();
        }
        if ui.button(tr(T::RefreshList)).clicked() {
            app.scripts = tools::list_scripts(&app.cfg);
        }
        ui.add_space(8.0);
        ui.label(RichText::new(tr(T::ScriptsHelp)).size(11.5).color(t.text_dim));
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg).inner_margin(14)).show(ctx, |ui| {
        let Some(k) = app.script_sel.filter(|k| *k < app.scripts.len()) else {
            ui.label(tr(T::PickScript));
            return;
        };
        let path = app.scripts[k].clone();
        ui.horizontal(|ui| {
            if ui.button(tr(T::SaveScript)).clicked() {
                let _ = std::fs::write(&path, &app.script_code);
                app.status = T::ScriptSaved.into();
            }
            if primary(ui, &t, RichText::new(tr(T::Run)), egui::Vec2::ZERO).clicked() {
                let _ = std::fs::write(&path, &app.script_code);
                match tools::run_script(&app.font, &path) {
                    Ok((out, changed)) => {
                        app.script_out = out;
                        if let Some(f) = changed {
                            app.checkpoint();
                            app.font = f;
                            app.after_font_swap();
                            app.script_out = Msg::Lines(vec![std::mem::take(&mut app.script_out), T::FontUpdated.into()]);
                        }
                    }
                    Err(e) => app.script_out = e,
                }
            }
        });
        let h = ui.available_height() * 0.68;
        egui::ScrollArea::vertical().id_salt("code").max_height(h).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut app.script_code).code_editor().desired_width(f32::INFINITY).desired_rows(22));
        });
        heading(ui, &t, tr(T::Output));
        let out = app.script_out.render();
        egui::ScrollArea::vertical().id_salt("out").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut out.as_str()).code_editor().desired_width(f32::INFINITY));
        });
    });
}

// ------------------------------------------------------------------ settings
pub fn settings_view(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg).inner_margin(24)).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let mut changed = false;
        heading(ui, &t, tr(T::Language));
        ui.horizontal_wrapped(|ui| {
            for (choice, label) in [(LangChoice::Auto, T::LanguageAuto), (LangChoice::Es, T::LanguageSpanish), (LangChoice::En, T::LanguageEnglish)] {
                if chip(ui, &t, app.settings.language == choice, tr(label)).clicked() {
                    app.settings.language = choice;
                    app.apply_language();
                    ctx.request_repaint();
                    changed = true;
                }
            }
        });
        heading(ui, &t, tr(T::Appearance));
        ui.horizontal_wrapped(|ui| {
            for (k, label) in [(ThemeKind::Dark, T::ThemeDark), (ThemeKind::Bright, T::ThemeLight), (ThemeKind::HighContrast, T::ThemeContrast)] {
                if chip(ui, &t, app.settings.theme == k, tr(label)).clicked() {
                    app.settings.theme = k;
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr(T::InterfaceSize));
            if ui.add(egui::Slider::new(&mut app.settings.ui_scale, 0.8..=1.6).step_by(0.05)).changed() {
                changed = true;
            }
        });
        heading(ui, &t, tr(T::Behavior));
        ui.horizontal(|ui| {
            ui.label(tr(T::GridSize));
            changed |= ui.add(num(&mut app.settings.grid).range(0.5..=50.0).speed(0.5)).changed();
        });
        ui.horizontal(|ui| {
            ui.label(tr(T::SampleText));
            changed |= ui.text_edit_singleline(&mut app.settings.preview_text).changed();
        });
        heading(ui, &t, tr(T::Shortcuts));
        egui::Grid::new("keys").striped(true).num_columns(2).show(ui, |ui| {
            for action in Action::ALL {
                let key = app.settings.keys.entry(action.id().to_string()).or_default();
                ui.label(action.label());
                changed |= ui.add(egui::TextEdit::singleline(key).desired_width(30.0).char_limit(1)).changed();
                ui.end_row();
            }
        });
        if ui.button(tr(T::RestoreShortcuts)).clicked() {
            app.settings.keys = keys::defaults();
            changed = true;
        }
        ui.add_space(6.0);
        ui.label(RichText::new(tr(T::FixedShortcuts)).color(t.text_dim));
        if changed {
            app.apply_theme(ctx);
            app.save_settings();
        }
        });
    });
}
