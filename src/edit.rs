//! Edit View: draw letters with Bezier curves and try them in real text.

use crate::app::*;
use crate::geom;
use crate::i18n::{t as tr, tf, T};
use crate::keys::{self, Action};
use crate::widgets::{tool_button, Icon};
use crate::model::*;
use eframe::egui::{self, Color32, Pos2, Stroke};

const HIT: f32 = 7.0;

pub struct View {
    pub origin: Pos2,
    pub zoom: f64,
}

impl View {
    pub fn to_screen(&self, p: V2) -> Pos2 {
        egui::pos2(self.origin.x + (p.x * self.zoom) as f32, self.origin.y - (p.y * self.zoom) as f32)
    }
    pub fn to_font(&self, s: Pos2) -> V2 {
        v2((s.x - self.origin.x) as f64 / self.zoom, (self.origin.y - s.y) as f64 / self.zoom)
    }
}

fn tool_strip(app: &mut App, ctx: &egui::Context) {
    let t = app.theme;
    egui::SidePanel::left("tools").exact_width(64.0).resizable(false).frame(egui::Frame::new().fill(t.field).inner_margin(6)).show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            let keys = app.settings.keys.clone();
            let key = |a: Action| keys.get(a.id()).cloned().unwrap_or_default();
            for (tool, icon, action) in [
                (Tool::Pen, Icon::Pen, Action::Pen),
                (Tool::Point, Icon::Point, Action::Points),
                (Tool::Hand, Icon::Hand, Action::Hand),
                (Tool::Zoom, Icon::Zoom, Action::Zoom),
                (Tool::Rect, Icon::Rect, Action::Rect),
                (Tool::Ellipse, Icon::Ellipse, Action::Ellipse),
            ] {
                let name = action.label();
                if tool_button(ui, &t, icon, app.tool == tool, 40.0, name).on_hover_text(format!("{name} ({})", key(action))).clicked() {
                    app.tool = tool;
                    app.pen_contour = None;
                }
                ui.add_space(2.0);
            }
            ui.separator();
            if tool_button(ui, &t, Icon::Grid, app.show_grid, 34.0, tr(T::ToolGrid)).on_hover_text(tf(T::ToolGridTip, &[("key", &key(Action::Grid))])).clicked() {
                app.show_grid = !app.show_grid;
            }
            if tool_button(ui, &t, Icon::Background, app.show_bg, 34.0, tr(T::ToolBackground)).on_hover_text(tf(T::ToolBackgroundTip, &[("key", &key(Action::Background))])).clicked() {
                app.show_bg = !app.show_bg;
            }
            if tool_button(ui, &t, Icon::Fit, false, 34.0, tr(T::ToolFit)).on_hover_text(tr(T::ToolFitTip)).clicked() {
                app.fit_pending = true;
            }
        });
    });
}

fn tool_keys(app: &mut App, ctx: &egui::Context) {
    if ctx.wants_keyboard_input() || ctx.input(|i| i.modifiers.command) || app.modal_open() {
        return;
    }
    let typed: Vec<String> = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.clone()) } else { None }).collect());
    for t in typed {
        match keys::action_for(&app.settings.keys, &t) {
            Some(Action::Pen) => app.tool = Tool::Pen,
            Some(Action::Points) => app.tool = Tool::Point,
            Some(Action::Hand) => app.tool = Tool::Hand,
            Some(Action::Zoom) => app.tool = Tool::Zoom,
            Some(Action::Rect) => app.tool = Tool::Rect,
            Some(Action::Ellipse) => app.tool = Tool::Ellipse,
            Some(Action::Grid) => app.show_grid = !app.show_grid,
            Some(Action::Background) => app.show_bg = !app.show_bg,
            Some(Action::CloseOutline) => {
                if let (Some(ci), Tab::Glyph(g)) = (app.pen_contour, app.current_tab()) {
                    app.checkpoint();
                    let mi = app.master;
                    if let Some(c) = app.font.glyphs[g].layers[mi].contours.get_mut(ci) {
                        c.closed = true;
                    }
                    app.pen_contour = None;
                }
            }
            None => {
                if t == "v" {
                    app.fit_pending = true;
                }
            }
        }
    }
}

fn snap(app: &App, p: V2) -> V2 {
    if app.show_grid {
        let g = app.settings.grid.max(0.01);
        v2((p.x / g).round() * g, (p.y / g).round() * g)
    } else {
        v2((p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0)
    }
}

fn hit_test(layer: &Layer, view: &View, pos: Pos2, sel: &[Sel]) -> Option<Sel> {
    // handles of selected points first
    for s in sel {
        if let Some(p) = layer.contours.get(s.c).and_then(|c| c.pts.get(s.i)) {
            for (h, part) in [(p.hin, Part::In), (p.hout, Part::Out)] {
                if let Some(h) = h {
                    if view.to_screen(h).distance(pos) < HIT {
                        return Some(Sel { c: s.c, i: s.i, part });
                    }
                }
            }
        }
    }
    let mut best: Option<(f32, Sel)> = None;
    for (ci, c) in layer.contours.iter().enumerate() {
        for (i, p) in c.pts.iter().enumerate() {
            let d = view.to_screen(p.p).distance(pos);
            if d < HIT && best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, Sel { c: ci, i, part: Part::Point }));
            }
        }
    }
    if let Some(b) = best {
        return Some(b.1);
    }
    // any handle
    for (ci, c) in layer.contours.iter().enumerate() {
        for (i, p) in c.pts.iter().enumerate() {
            for (h, part) in [(p.hin, Part::In), (p.hout, Part::Out)] {
                if let Some(h) = h {
                    if view.to_screen(h).distance(pos) < HIT - 2.0 {
                        return Some(Sel { c: ci, i, part });
                    }
                }
            }
        }
    }
    None
}

fn apply_move(layer: &mut Layer, orig: &Layer, sel: &[Sel], d: V2) {
    for s in sel {
        let Some(op) = orig.contours.get(s.c).and_then(|c| c.pts.get(s.i)).cloned() else { continue };
        let Some(p) = layer.contours.get_mut(s.c).and_then(|c| c.pts.get_mut(s.i)) else { continue };
        match s.part {
            Part::Point => {
                *p = op.clone();
                p.translate(d);
            }
            Part::In | Part::Out => {
                let (h, other) = if s.part == Part::In { (op.hin, op.hout) } else { (op.hout, op.hin) };
                let Some(h) = h else { continue };
                let nh = h.add(d);
                let mirrored = if op.smooth {
                    other.map(|o| {
                        let len = o.sub(op.p).len();
                        let dir = op.p.sub(nh);
                        let dl = dir.len().max(1e-9);
                        op.p.add(dir.mul(len / dl))
                    })
                } else {
                    other
                };
                if s.part == Part::In {
                    p.hin = Some(nh);
                    p.hout = mirrored;
                } else {
                    p.hout = Some(nh);
                    p.hin = mirrored;
                }
            }
        }
    }
}

pub fn edit_view(app: &mut App, ctx: &egui::Context, gi: usize) {
    if gi >= app.font.glyphs.len() {
        return;
    }
    tool_strip(app, ctx);
    tool_keys(app, ctx);
    let t = app.theme;
    // preview strip with real text
    egui::TopBottomPanel::bottom("preview").exact_height(118.0).frame(egui::Frame::new().fill(t.canvas).inner_margin(egui::Margin::symmetric(10, 6))).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr(T::TryText)).color(t.canvas_text));
            let mut txt = app.settings.preview_text.clone();
            // leave room for the button, however narrow the window
            let room = (ui.available_width() - 110.0).clamp(80.0, 420.0);
            if ui.add(egui::TextEdit::singleline(&mut txt).desired_width(room)).changed() {
                app.settings.preview_text = txt;
            }
            let ch = app.font.glyphs[gi].ch();
            if let Some(c) = ch {
                if ui.button(tf(T::InsertChar, &[("c", &c)])).clicked() {
                    app.settings.preview_text.push(c);
                }
            }
        });
        let (resp, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::hover());
        let run = app.shape_text(&app.settings.preview_text.clone());
        let mut px = (resp.rect.height() - 4.0).max(20.0) as u32;
        let loc = app.loc;
        // a long sample shrinks to fit instead of being cut off
        let (wide, room) = (app.run_width(&run, px, loc), resp.rect.width() - 8.0);
        if wide > room {
            px = ((px as f32 * room / wide) as u32).max(20);
        }
        app.draw_run(ctx, &painter, &run, resp.rect.left() + 4.0, resp.rect.top(), px, loc, t.ink, Some(gi));
    });

    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.canvas)).show(ctx, |ui| {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let rect = resp.rect;
        ui.data_mut(|d| d.insert_temp(egui::Id::new("lienzo"), rect));
        let mi = app.master.min(app.font.masters.len() - 1);
        let m = app.font.metrics.clone();
        if app.fit_pending {
            let em = m.top_limit - m.bottom_limit;
            app.zoom = (rect.height() as f64 * 0.78 / em).max(0.5);
            let l = &app.font.glyphs[gi].layers[mi];
            let cx = (l.left + l.right) / 2.0;
            let cy = (m.top_limit + m.bottom_limit) / 2.0;
            app.pan = v2(-cx * app.zoom, cy * app.zoom);
            app.fit_pending = false;
        }
        let view = View { origin: egui::pos2(rect.center().x + app.pan.x as f32, rect.center().y + app.pan.y as f32), zoom: app.zoom };
        let painter = painter.with_clip_rect(rect);

        // ---------------- input
        let (hover, pressed, down, released, dbl, shift, alt, scroll, space) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.button_double_clicked(egui::PointerButton::Primary),
                i.modifiers.shift,
                i.modifiers.alt,
                i.smooth_scroll_delta,
                i.key_down(egui::Key::Space),
            )
        });
        let inside = hover.map(|h| rect.contains(h)).unwrap_or(false);
        app.mouse_font = hover.filter(|_| inside).map(|h| view.to_font(h));
        if inside && (scroll.y.abs() > 0.0 || scroll.x.abs() > 0.0) {
            let h = hover.unwrap();
            if ctx.input(|i| i.modifiers.command) || scroll.y.abs() > 0.0 && !ctx.input(|i| i.modifiers.shift) {
                let before = view.to_font(h);
                let k = (1.0 + scroll.y as f64 * 0.003).clamp(0.5, 2.0);
                app.zoom = (app.zoom * k).clamp(0.3, 200.0);
                // keep the point under the mouse fixed
                let nx = h.x as f64 - before.x * app.zoom;
                let ny = h.y as f64 + before.y * app.zoom;
                app.pan = v2(nx - rect.center().x as f64, ny - rect.center().y as f64);
            }
        }
        let middle = ctx.input(|i| i.pointer.middle_down());
        if let Some(h) = hover {
            if (middle || space) && inside && app.drag.is_none() {
                app.drag = Some(Drag::Pan { last: h });
            }
        }

        if pressed && inside && app.drag.is_none() {
            let h = hover.unwrap();
            let fpos = view.to_font(h);
            match app.tool {
                Tool::Hand => app.drag = Some(Drag::Pan { last: h }),
                Tool::Zoom => {
                    let k = if alt { 0.7 } else { 1.4 };
                    let before = fpos;
                    app.zoom = (app.zoom * k).clamp(0.3, 200.0);
                    app.pan = v2(h.x as f64 - before.x * app.zoom - rect.center().x as f64, h.y as f64 + before.y * app.zoom - rect.center().y as f64);
                }
                Tool::Rect | Tool::Ellipse => app.drag = Some(Drag::Shape { start: snap(app, fpos), ellipse: app.tool == Tool::Ellipse }),
                Tool::Pen => {
                    app.checkpoint();
                    let p = snap(app, fpos);
                    let layer = &mut app.font.glyphs[gi].layers[mi];
                    let mut closed_now = false;
                    if let Some(ci) = app.pen_contour.filter(|c| *c < layer.contours.len()) {
                        let c = &mut layer.contours[ci];
                        if c.pts.len() >= 2 && view.to_screen(c.pts[0].p).distance(h) < HIT + 2.0 {
                            c.closed = true;
                            closed_now = true;
                            app.drag = Some(Drag::PenHandle { c: ci, i: 0, start: h });
                            app.pen_contour = None;
                        } else {
                            c.pts.push(Pt::corner(p.x, p.y));
                            app.drag = Some(Drag::PenHandle { c: ci, i: c.pts.len() - 1, start: h });
                        }
                    } else {
                        layer.contours.push(Contour { pts: vec![Pt::corner(p.x, p.y)], closed: false, color: None });
                        let ci = layer.contours.len() - 1;
                        app.pen_contour = Some(ci);
                        app.drag = Some(Drag::PenHandle { c: ci, i: 0, start: h });
                    }
                    if closed_now {
                        app.status = T::OutlineClosed.into();
                    }
                }
                Tool::Point => {
                    let layer = app.font.glyphs[gi].layers[mi].clone();
                    if let Some(hit) = hit_test(&layer, &view, h, &app.sel) {
                        if dbl && hit.part == Part::Point {
                            app.checkpoint();
                            toggle_smooth(&mut app.font.glyphs[gi].layers[mi], hit);
                        } else {
                            if shift {
                                if let Some(k) = app.sel.iter().position(|s| *s == hit) {
                                    app.sel.remove(k);
                                } else {
                                    app.sel.push(hit);
                                }
                            } else if !app.sel.contains(&hit) {
                                app.sel = vec![hit];
                            }
                            // a press alone changes nothing: the undo step is made when something moves
                            app.drag = Some(Drag::Points { start: fpos, orig: layer, primary: hit, press: h, moved: false });
                        }
                    } else {
                        let lx = view.to_screen(v2(layer.left, 0.0)).x;
                        let rx = view.to_screen(v2(layer.right, 0.0)).x;
                        if (h.x - lx).abs() < 5.0 || (h.x - rx).abs() < 5.0 {
                            app.drag = Some(Drag::Limit { left: (h.x - lx).abs() < 5.0, start: fpos, orig: layer, moved: false });
                        } else {
                            if !shift {
                                app.sel.clear();
                            }
                            app.drag = Some(Drag::Rect { start: h });
                        }
                    }
                }
            }
        }

        // dragging
        if let (Some(h), true) = (hover, down || middle || space) {
            let fpos = view.to_font(h);
            let grid_on = app.show_grid;
            let g = app.settings.grid.max(0.01);
            match app.drag.as_mut() {
                Some(Drag::Pan { last }) => {
                    let d = h - *last;
                    app.pan = v2(app.pan.x + d.x as f64, app.pan.y + d.y as f64);
                    *last = h;
                }
                // a few pixels of hand tremor are still a click
                Some(Drag::Points { start, orig, primary, press, moved }) if *moved || h.distance(*press) > 3.0 => {
                    let mut d = fpos.sub(*start);
                    // snap the primary point to the grid
                    if let Some(op) = orig.contours.get(primary.c).and_then(|c| c.pts.get(primary.i)) {
                        let base = match primary.part {
                            Part::Point => op.p,
                            Part::In => op.hin.unwrap_or(op.p),
                            Part::Out => op.hout.unwrap_or(op.p),
                        };
                        let target = base.add(d);
                        let snapped = if grid_on { v2((target.x / g).round() * g, (target.y / g).round() * g) } else { v2((target.x * 10.0).round() / 10.0, (target.y * 10.0).round() / 10.0) };
                        d = snapped.sub(base);
                    }
                    if *moved || d.len() > 1e-9 {
                        let first = !*moved;
                        *moved = true;
                        let orig = orig.clone();
                        if first {
                            app.checkpoint();
                        }
                        let sel = app.sel.clone();
                        apply_move(&mut app.font.glyphs[gi].layers[mi], &orig, &sel, d);
                        app.rev += 1;
                    }
                }
                Some(Drag::Limit { left, start, orig, moved }) => {
                    let d = (fpos.x - start.x).round();
                    if *moved || d != 0.0 {
                        let (left, first) = (*left, !*moved);
                        *moved = true;
                        let (l0, r0) = (orig.left, orig.right);
                        if first {
                            app.checkpoint();
                        }
                        let l = &mut app.font.glyphs[gi].layers[mi];
                        if left {
                            l.left = l0 + d;
                        } else {
                            l.right = r0 + d;
                        }
                        app.rev += 1;
                    }
                }
                Some(Drag::PenHandle { c, i, start }) => {
                    if h.distance(*start) > 3.0 {
                        let p = if grid_on { v2((fpos.x / g).round() * g, (fpos.y / g).round() * g) } else { fpos };
                        if let Some(pt) = app.font.glyphs[gi].layers[mi].contours.get_mut(*c).and_then(|c| c.pts.get_mut(*i)) {
                            pt.hout = Some(p);
                            pt.hin = Some(pt.p.mul(2.0).sub(p));
                            pt.smooth = true;
                        }
                        app.rev += 1;
                    }
                }
                _ => {}
            }
        }

        if released || (!down && !middle && !space && app.drag.is_some()) {
            if let Some(d) = app.drag.take() {
                match d {
                    Drag::Rect { start } => {
                        if let Some(h) = hover {
                            let r = egui::Rect::from_two_pos(start, h);
                            let layer = &app.font.glyphs[gi].layers[mi];
                            for (ci, c) in layer.contours.iter().enumerate() {
                                for (i, p) in c.pts.iter().enumerate() {
                                    let s = Sel { c: ci, i, part: Part::Point };
                                    if r.contains(view.to_screen(p.p)) && !app.sel.contains(&s) {
                                        app.sel.push(s);
                                    }
                                }
                            }
                        }
                    }
                    Drag::Shape { start, ellipse } => {
                        if let Some(h) = hover {
                            let e = snap(app, view.to_font(h));
                            if (e.x - start.x).abs() > 0.5 && (e.y - start.y).abs() > 0.5 {
                                app.checkpoint();
                                let (x0, x1) = (start.x.min(e.x), start.x.max(e.x));
                                let (y0, y1) = (start.y.min(e.y), start.y.max(e.y));
                                let c = if ellipse { geom::ellipse((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0, true) } else { geom::rect(x0, y0, x1, y1) };
                                app.font.glyphs[gi].layers[mi].contours.push(c);
                            }
                        }
                    }
                    Drag::Points { moved: true, .. } | Drag::Limit { moved: true, .. } | Drag::PenHandle { .. } => app.touch(),
                    Drag::Points { .. } | Drag::Limit { .. } | Drag::Pan { .. } => {}
                }
            }
        }

        // keyboard on selection
        if !ctx.wants_keyboard_input() && !app.modal_open() {
            let (del, esc, enter, cmd_a) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Enter),
                    i.modifiers.command && i.key_pressed(egui::Key::A),
                )
            });
            if esc || enter {
                app.pen_contour = None;
                if esc {
                    app.sel.clear();
                }
            }
            if cmd_a {
                let layer = &app.font.glyphs[gi].layers[mi];
                app.sel = layer.contours.iter().enumerate().flat_map(|(ci, c)| (0..c.pts.len()).map(move |i| Sel { c: ci, i, part: Part::Point })).collect();
            }
            if del && !app.sel.is_empty() {
                app.checkpoint();
                delete_selected(&mut app.font.glyphs[gi].layers[mi], &app.sel);
                app.sel.clear();
                app.pen_contour = None;
            }
            let step = if shift { 10.0 } else { app.settings.grid.max(0.1) };
            let arrows = ctx.input(|i| {
                let mut d = v2(0.0, 0.0);
                if i.key_pressed(egui::Key::ArrowLeft) {
                    d.x -= step;
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    d.x += step;
                }
                if i.key_pressed(egui::Key::ArrowUp) {
                    d.y += step;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    d.y -= step;
                }
                d
            });
            if (arrows.x != 0.0 || arrows.y != 0.0) && !app.sel.is_empty() {
                app.checkpoint();
                let orig = app.font.glyphs[gi].layers[mi].clone();
                let sel = app.sel.clone();
                apply_move(&mut app.font.glyphs[gi].layers[mi], &orig, &sel, arrows);
            }
        }

        // ---------------- drawing
        draw_canvas(app, ctx, &painter, &view, rect, gi, mi, hover);
        if let (Some(Drag::Rect { start }), Some(h)) = (&app.drag, hover) {
            let r = egui::Rect::from_two_pos(*start, h);
            painter.rect(r, 0.0, t.canvas_accent.gamma_multiply(0.08), Stroke::new(1.0, t.canvas_accent), egui::StrokeKind::Inside);
        }
        if let (Some(Drag::Shape { start, ellipse }), Some(h)) = (&app.drag, hover) {
            let r = egui::Rect::from_two_pos(view.to_screen(*start), h);
            if *ellipse {
                painter.add(egui::Shape::ellipse_stroke(r.center(), r.size() / 2.0, Stroke::new(1.0, t.canvas_accent)));
            } else {
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, t.canvas_accent), egui::StrokeKind::Inside);
            }
        }
        if app.tool == Tool::Hand || space {
            ctx.set_cursor_icon(if app.drag.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        } else if app.tool == Tool::Pen && inside {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    });
}

fn toggle_smooth(layer: &mut Layer, s: Sel) {
    let Some(c) = layer.contours.get_mut(s.c) else { return };
    let n = c.pts.len();
    let prev = c.pts[(s.i + n - 1) % n].p;
    let next = c.pts[(s.i + 1) % n].p;
    let p = &mut c.pts[s.i];
    if p.hin.is_some() || p.hout.is_some() {
        p.hin = None;
        p.hout = None;
        p.smooth = false;
    } else {
        let dir = next.sub(prev);
        let l = dir.len().max(1e-9);
        let u = dir.mul(1.0 / l);
        let a = p.p.sub(prev).len() / 3.0;
        let b = next.sub(p.p).len() / 3.0;
        p.hin = Some(p.p.sub(u.mul(a)));
        p.hout = Some(p.p.add(u.mul(b)));
        p.smooth = true;
    }
}

fn delete_selected(layer: &mut Layer, sel: &[Sel]) {
    let mut by_contour: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for s in sel {
        match s.part {
            Part::Point => by_contour.entry(s.c).or_default().push(s.i),
            Part::In => {
                if let Some(p) = layer.contours.get_mut(s.c).and_then(|c| c.pts.get_mut(s.i)) {
                    p.hin = None;
                    p.smooth = false;
                }
            }
            Part::Out => {
                if let Some(p) = layer.contours.get_mut(s.c).and_then(|c| c.pts.get_mut(s.i)) {
                    p.hout = None;
                    p.smooth = false;
                }
            }
        }
    }
    for (c, mut idx) in by_contour.into_iter().rev() {
        idx.sort();
        idx.dedup();
        if let Some(con) = layer.contours.get_mut(c) {
            for i in idx.into_iter().rev() {
                if i < con.pts.len() {
                    con.pts.remove(i);
                }
            }
        }
    }
    layer.contours.retain(|c| !c.pts.is_empty());
}

/// Where each guide's label starts, from the left edge, given the height of its
/// line and the label's width. One that would cover another moves to its right.
pub fn guide_label_offsets(guides: &[(f32, f32)], taken: &[egui::Rect]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..guides.len()).collect();
    order.sort_by(|&a, &b| guides[a].0.total_cmp(&guides[b].0));
    let mut out = vec![6.0; guides.len()];
    // `taken` is space already in use, with x measured from the left of the canvas
    let mut placed: Vec<egui::Rect> = taken.to_vec();
    for i in order {
        let (y, w) = guides[i];
        let mut label = egui::Rect::from_min_size(egui::pos2(6.0, y - 16.0), egui::vec2(w, 14.0));
        while let Some(hit) = placed.iter().find(|r| r.intersects(label)) {
            label = label.translate(egui::vec2(hit.right() + 10.0 - label.left(), 0.0));
        }
        out[i] = label.left();
        placed.push(label);
    }
    out
}

fn draw_canvas(app: &mut App, ctx: &egui::Context, painter: &egui::Painter, view: &View, rect: egui::Rect, gi: usize, mi: usize, hover: Option<Pos2>) {
    let t = app.theme;
    let m = app.font.metrics.clone();
    let layer = app.font.glyphs[gi].layers[mi].clone();
    // grid
    if app.show_grid {
        let g = app.settings.grid.max(0.01);
        let mut step = g;
        while step * view.zoom < 6.0 {
            step *= 2.0;
        }
        let f0 = view.to_font(rect.left_bottom());
        let f1 = view.to_font(rect.right_top());
        let mut x = (f0.x / step).floor() * step;
        while x <= f1.x {
            let sx = view.to_screen(v2(x, 0.0)).x;
            painter.vline(sx, rect.y_range(), Stroke::new(1.0, t.grid));
            x += step;
        }
        let mut y = (f0.y / step).floor() * step;
        while y <= f1.y {
            let sy = view.to_screen(v2(0.0, y)).y;
            painter.hline(rect.x_range(), sy, Stroke::new(1.0, t.grid));
            y += step;
        }
    }
    // guides: the two limits are dashed
    let guides = [
        (m.top_limit, tr(T::GuideTop), false),
        (m.cap, tr(T::GuideCap), true),
        (m.xheight, tr(T::GuideXHeight), true),
        (m.base, tr(T::GuideBase), true),
        (m.descender, tr(T::GuideDescender), true),
        (m.bottom_limit, tr(T::GuideBottom), false),
    ];
    let font = egui::FontId::proportional(11.0);
    let placed: Vec<(f32, f32)> = guides.iter().map(|g| (view.to_screen(v2(0.0, g.0)).y, painter.layout_no_wrap(g.1.into(), font.clone(), t.canvas_text).size().x)).collect();
    // the letter's name sits in the top left corner; guide names step around it
    let title = painter.layout_no_wrap(format!("{} · {}", app.font.glyphs[gi].name, app.font.masters[mi].name), egui::FontId::proportional(14.0), t.canvas_text);
    let title_at = rect.left_top() + egui::vec2(10.0, 8.0);
    let title_box = egui::Rect::from_min_size(egui::pos2(10.0, title_at.y), title.size()).expand2(egui::vec2(4.0, 2.0));
    for ((&(_, label, solid), &(sy, _)), x) in guides.iter().zip(&placed).zip(guide_label_offsets(&placed, &[title_box])) {
        let stroke = Stroke::new(1.0, t.guide);
        if solid {
            painter.hline(rect.x_range(), sy, stroke);
        } else {
            painter.extend(egui::Shape::dashed_line(&[egui::pos2(rect.left(), sy), egui::pos2(rect.right(), sy)], stroke, 6.0, 4.0));
        }
        painter.text(egui::pos2(rect.left() + x, sy - 2.0), egui::Align2::LEFT_BOTTOM, label, font.clone(), t.canvas_text);
    }
    for (x, lab) in [(layer.left, tr(T::LeftShort)), (layer.right, tr(T::RightShort))] {
        let sx = view.to_screen(v2(x, 0.0)).x;
        painter.vline(sx, rect.y_range(), Stroke::new(1.5, t.canvas_accent));
        painter.text(egui::pos2(sx + 3.0, rect.top() + 4.0), egui::Align2::LEFT_TOP, lab, font.clone(), t.canvas_accent);
    }
    // background: another master
    if app.show_bg && app.font.masters.len() > 1 {
        let other = if mi == 0 { 1 } else { 0 };
        let (cs, _, _) = outline_master(&app.font, gi, other);
        for c in &cs {
            let pts: Vec<Pos2> = geom::flatten(c, 16).into_iter().map(|p| view.to_screen(p)).collect();
            let mut pts = pts;
            pts.extend(pts.first().copied());
            painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, t.guide), 2.0, 3.0));
        }
    }
    // filled preview of the full glyph (contours + components)
    let (cs, _, _) = outline_master(&app.font, gi, mi);
    if let Some(bb) = geom::bbox(&cs) {
        let a = view.to_screen(v2(bb.min.x, bb.max.y));
        let b = view.to_screen(v2(bb.max.x, bb.min.y));
        let r = egui::Rect::from_min_max(a, b).expand(2.0);
        let vis = r.intersect(rect);
        if vis.width() > 1.0 && vis.height() > 1.0 && vis.width() < 4000.0 && vis.height() < 4000.0 {
            let key = format!("edit{gi}:{mi}:{}:{:.3}:{:.1}:{:.1}:{:.0}:{:.0}", app.rev, view.zoom, vis.min.x - view.origin.x, vis.min.y - view.origin.y, vis.width(), vis.height());
            app.check_tex_rev();
            let tex = if let Some(t) = app.tex.get(&key) {
                t.clone()
            } else {
                let origin = view.to_font(vis.min);
                let img = app.render_rgba(&cs, vis.width().ceil() as usize, vis.height().ceil() as usize, view.zoom, origin, t.body);
                app.tex.retain(|k, _| !k.starts_with("edit"));
                let t = ctx.load_texture(key.clone(), img, egui::TextureOptions::LINEAR);
                app.tex.insert(key, t.clone());
                t
            };
            let size = egui::vec2(tex.size()[0] as f32, tex.size()[1] as f32);
            painter.image(tex.id(), egui::Rect::from_min_size(vis.min, size), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
    }
    // components outline
    let own = layer.contours.len();
    for c in cs.iter().skip(own) {
        let pts: Vec<Pos2> = geom::flatten(c, 16).into_iter().map(|p| view.to_screen(p)).collect();
        // dashed: it belongs to another letter
        let mut pts = pts;
        pts.extend(pts.first().copied());
        painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5, t.canvas_accent), 6.0, 4.0));
    }
    // own contours
    for (ci, c) in layer.contours.iter().enumerate() {
        let pts: Vec<Pos2> = geom::flatten(c, 24).into_iter().map(|p| view.to_screen(p)).collect();
        let col = c.color.and_then(|i| app.font.palette.get(i)).map(|c| Color32::from_rgb(c[0], c[1], c[2])).unwrap_or(t.ink);
        if c.closed {
            painter.add(egui::Shape::closed_line(pts, Stroke::new(1.5, col)));
        } else {
            painter.add(egui::Shape::line(pts, Stroke::new(1.5, col)));
        }
        // pen preview segment
        if app.pen_contour == Some(ci) && app.tool == Tool::Pen {
            if let (Some(last), Some(h)) = (c.pts.last(), hover) {
                painter.line_segment([view.to_screen(last.p), h], Stroke::new(1.0, t.canvas_accent.gamma_multiply(0.6)));
            }
        }
    }
    // points and handles
    let show_all_handles = app.tool == Tool::Point || app.tool == Tool::Pen;
    for (ci, c) in layer.contours.iter().enumerate() {
        for (i, p) in c.pts.iter().enumerate() {
            let selected = app.sel.iter().any(|s| s.c == ci && s.i == i);
            let sp = view.to_screen(p.p);
            if show_all_handles {
                for (h, part) in [(p.hin, Part::In), (p.hout, Part::Out)] {
                    if let Some(h) = h {
                        let hs = view.to_screen(h);
                        let hsel = app.sel.contains(&Sel { c: ci, i, part });
                        painter.line_segment([sp, hs], Stroke::new(1.0, t.handle));
                        painter.circle_filled(hs, 3.5, if hsel { t.canvas_accent } else { t.handle });
                        if hsel {
                            painter.circle_stroke(hs, 6.5, Stroke::new(1.5, t.canvas_accent));
                        }
                    }
                }
            }
            let col = if selected { t.canvas_accent } else { t.point };
            if p.smooth || p.hin.is_some() || p.hout.is_some() {
                painter.circle_filled(sp, 4.5, col);
                painter.circle_stroke(sp, 4.5, Stroke::new(1.0, t.canvas));
            } else {
                let r = egui::Rect::from_center_size(sp, egui::vec2(8.0, 8.0));
                painter.rect_filled(r, 0.0, col);
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, t.canvas), egui::StrokeKind::Inside);
            }
            if selected {
                painter.circle_stroke(sp, 8.0, Stroke::new(1.5, t.canvas_accent));
            }
            if i == 0 && c.pts.len() > 1 {
                // start point marker shows the direction
                let next = view.to_screen(c.pts[1].hin.unwrap_or(c.pts[1].p));
                let dir = (next - sp).normalized() * 12.0;
                painter.arrow(sp, dir, Stroke::new(1.0, t.canvas_accent));
            }
        }
    }
    // zoom badge
    // both corner notes get a plain backing, so no line strikes through them
    let zoom = painter.layout_no_wrap(format!("{:.0}%", view.zoom * 100.0 / 6.0), egui::FontId::proportional(11.0), t.canvas_text);
    let zoom_at = rect.right_bottom() - egui::vec2(10.0, 8.0) - zoom.size();
    for (at, text) in [(zoom_at, zoom), (title_at, title)] {
        painter.rect_filled(egui::Rect::from_min_size(at, text.size()).expand2(egui::vec2(4.0, 2.0)), 3.0, t.canvas);
        painter.galley(at, text, t.canvas_text);
    }
}
