//! Controls GlyphCraft draws itself: options that show which one is chosen
//! with a tick (not only with colour), and the toolbar's icons.

use crate::theme::Theme;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Shape, Stroke};

const TICK: f32 = 14.0;

/// One option in a row. The chosen one is filled, outlined and ticked.
pub fn chip(ui: &mut egui::Ui, t: &Theme, selected: bool, label: impl Into<String>) -> egui::Response {
    let label = label.into();
    let font = egui::TextStyle::Button.resolve(ui.style());
    let ink = if selected { t.on_fill } else { t.text };
    let galley = ui.painter().layout_no_wrap(label.clone(), font, ink);
    let pad = vec2(6.0, 2.0);
    // room for the tick is always there, so choosing does not move the row
    let size = vec2(galley.size().x + TICK + 2.0 * pad.x, (galley.size().y + 2.0 * pad.y).max(ui.spacing().interact_size.y));
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            t.fill
        } else if resp.hovered() {
            t.hover
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if selected {
            Stroke::new(1.5, t.accent)
        } else if resp.hovered() || resp.has_focus() {
            Stroke::new(1.0, t.border)
        } else {
            Stroke::NONE
        };
        let p = ui.painter();
        p.rect(rect, 4.0, fill, stroke, egui::StrokeKind::Inside);
        let text_at = pos2(rect.left() + pad.x + TICK, rect.center().y - galley.size().y / 2.0);
        if selected {
            let c = pos2(rect.left() + pad.x + 5.0, rect.center().y);
            p.add(Shape::line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.0), c + vec2(5.0, -4.0)], Stroke::new(2.0, ink)));
        }
        p.galley(text_at, galley, ink);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), selected, &label));
    resp
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Pen,
    Point,
    Hand,
    Zoom,
    Rect,
    Ellipse,
    Grid,
    Background,
    Fit,
    Link,
}

/// Outline icons on a 20 × 20 grid, all with the same stroke.
pub fn draw_icon(p: &egui::Painter, center: Pos2, size: f32, icon: Icon, color: Color32) {
    let k = size / 20.0;
    let at = |x: f32, y: f32| center + vec2((x - 10.0) * k, (y - 10.0) * k);
    let s = Stroke::new((1.7 * k).max(1.2), color);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    };
    let closed = |pts: &[(f32, f32)]| {
        p.add(Shape::closed_line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    };
    match icon {
        Icon::Pen => {
            closed(&[(10.0, 18.0), (5.0, 9.0), (7.0, 5.0), (13.0, 5.0), (15.0, 9.0)]);
            closed(&[(7.0, 5.0), (7.0, 2.0), (13.0, 2.0), (13.0, 5.0)]);
            line(&[(10.0, 18.0), (10.0, 12.0)]);
            p.circle_stroke(at(10.0, 10.5), 1.5 * k, s);
        }
        Icon::Point => closed(&[(5.0, 2.0), (5.0, 16.0), (8.5, 12.8), (11.0, 18.0), (13.6, 16.8), (11.2, 11.8), (16.0, 11.5)]),
        Icon::Hand => {
            line(&[(10.0, 2.0), (10.0, 18.0)]);
            line(&[(2.0, 10.0), (18.0, 10.0)]);
            line(&[(7.5, 4.5), (10.0, 2.0), (12.5, 4.5)]);
            line(&[(7.5, 15.5), (10.0, 18.0), (12.5, 15.5)]);
            line(&[(4.5, 7.5), (2.0, 10.0), (4.5, 12.5)]);
            line(&[(15.5, 7.5), (18.0, 10.0), (15.5, 12.5)]);
        }
        Icon::Zoom => {
            p.circle_stroke(at(8.5, 8.5), 5.5 * k, s);
            line(&[(12.5, 12.5), (18.0, 18.0)]);
        }
        Icon::Rect => closed(&[(3.0, 4.0), (17.0, 4.0), (17.0, 16.0), (3.0, 16.0)]),
        Icon::Ellipse => {
            p.circle_stroke(center, 7.5 * k, s);
        }
        Icon::Grid => {
            for v in [7.0, 13.0] {
                line(&[(v, 2.0), (v, 18.0)]);
                line(&[(2.0, v), (18.0, v)]);
            }
        }
        Icon::Background => {
            closed(&[(7.0, 7.0), (17.0, 7.0), (17.0, 17.0), (7.0, 17.0)]);
            // the shape behind is dashed
            p.extend(Shape::dashed_line(&[at(7.0, 13.0), at(3.0, 13.0), at(3.0, 3.0), at(13.0, 3.0), at(13.0, 7.0)], s, 3.0 * k, 2.0 * k));
        }
        Icon::Fit => {
            line(&[(3.0, 7.0), (3.0, 3.0), (7.0, 3.0)]);
            line(&[(13.0, 3.0), (17.0, 3.0), (17.0, 7.0)]);
            line(&[(17.0, 13.0), (17.0, 17.0), (13.0, 17.0)]);
            line(&[(7.0, 17.0), (3.0, 17.0), (3.0, 13.0)]);
        }
        Icon::Link => {
            // two rings, one through the other
            p.circle_stroke(at(7.0, 10.0), 5.0 * k, s);
            p.circle_stroke(at(13.0, 10.0), 5.0 * k, s);
        }
    }
}

/// A square toolbar button with a drawn icon. When on, it is filled and has a
/// bar at its left side.
pub fn tool_button(ui: &mut egui::Ui, t: &Theme, icon: Icon, on: bool, height: f32, name: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, height), egui::Sense::click());
    let p = ui.painter();
    let fill = if on {
        t.fill
    } else if resp.hovered() {
        t.hover
    } else {
        t.field
    };
    let stroke = if on || resp.hovered() || resp.has_focus() { Stroke::new(1.5, t.accent) } else { Stroke::NONE };
    p.rect(rect, 5.0, fill, stroke, egui::StrokeKind::Inside);
    let ink = if on { t.on_fill } else { t.text_dim };
    if on {
        p.rect_filled(Rect::from_min_size(rect.min + vec2(3.0, 6.0), vec2(3.0, height - 12.0)), 1.5, ink);
    }
    draw_icon(p, rect.center(), 22.0, icon, ink);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), on, name));
    resp
}

/// A square filled by a function of its corners, `n` by `n` steps.
fn gradient(p: &egui::Painter, rect: Rect, n: u32, color: impl Fn(f32, f32) -> Color32) {
    let mut mesh = egui::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f32 / n as f32, j as f32 / n as f32);
            mesh.colored_vertex(pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height()), color(x, y));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            let b = a + n + 1;
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(a + 1, b + 1, b);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// An area where pressing or dragging picks a position from (0, 0) to (1, 1).
fn pad(ui: &mut egui::Ui, size: egui::Vec2) -> (egui::Response, Option<egui::Vec2>) {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let at = resp.interact_pointer_pos().map(|p| ((p - rect.min) / rect.size()).clamp(vec2(0.0, 0.0), vec2(1.0, 1.0)));
    (resp, at)
}

/// The colour editor of the palette. The library's own one has its help texts
/// in English only. `tip` is shown over the swatch and `opacity` names the
/// transparency slider. Returns whether the colour changed.
pub fn color_button(ui: &mut egui::Ui, t: &Theme, c: &mut [u8; 4], tip: &str, opacity: &str) -> bool {
    let shown = |c: &[u8; 4]| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 20.0), egui::Sense::click());
    ui.painter().rect(rect, 3.0, shown(c), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    let resp = resp.on_hover_text(tip);
    let id = resp.id.with("colour");
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let mut changed = false;
    egui::popup_below_widget(ui, id, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(200.0);
        // the hue is remembered, or greys would forget it
        let mut hsv = ui.data(|d| d.get_temp::<(egui::ecolor::Hsva, [u8; 4])>(id)).filter(|(_, of)| of == c).map(|(h, _)| h).unwrap_or_else(|| egui::ecolor::Hsva::from_srgba_unmultiplied(*c));
        let pure = |h: f32, s: f32, v: f32| Color32::from(egui::ecolor::Hsva::new(h, s, v, 1.0));
        let mark = |p: &egui::Painter, at: Pos2| {
            p.circle_stroke(at, 5.0, Stroke::new(3.0, Color32::from_black_alpha(200)));
            p.circle_stroke(at, 5.0, Stroke::new(1.5, Color32::WHITE));
        };
        let mut moved = false;
        let (area, at) = pad(ui, vec2(200.0, 130.0));
        if let Some(v) = at {
            (hsv.s, hsv.v) = (v.x, 1.0 - v.y);
            moved = true;
        }
        gradient(ui.painter(), area.rect, 24, |x, y| pure(hsv.h, x, 1.0 - y));
        mark(ui.painter(), area.rect.lerp_inside(vec2(hsv.s, 1.0 - hsv.v)));
        let (strip, at) = pad(ui, vec2(200.0, 16.0));
        if let Some(v) = at {
            hsv.h = v.x.min(0.999);
            moved = true;
        }
        gradient(ui.painter(), strip.rect, 36, |x, _| pure(x, 1.0, 1.0));
        mark(ui.painter(), strip.rect.lerp_inside(vec2(hsv.h, 0.5)));
        if moved {
            let [r, g, b, _] = hsv.to_srgba_unmultiplied();
            changed = [r, g, b] != [c[0], c[1], c[2]];
            *c = [r, g, b, c[3]];
        }
        ui.horizontal(|ui| {
            for (k, name) in ["R ", "G ", "B "].into_iter().enumerate() {
                changed |= ui.add(egui::DragValue::new(&mut c[k]).prefix(name)).changed();
            }
        });
        ui.horizontal(|ui| {
            ui.label(opacity);
            changed |= ui.add(egui::Slider::new(&mut c[3], 0..=255)).changed();
        });
        ui.data_mut(|d| d.insert_temp(id, (hsv, *c)));
    });
    changed
}

/// A main action: filled with the pink of the brand.
pub fn primary(ui: &mut egui::Ui, t: &Theme, label: egui::RichText, min: egui::Vec2) -> egui::Response {
    ui.add(egui::Button::new(label.color(t.on_fill)).fill(t.fill).stroke(Stroke::new(1.5, t.accent)).min_size(min))
}
