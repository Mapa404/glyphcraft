//! GlyphCraft's own colours, built from the icon's pink, black and white.
//! Text keeps at least 4.5:1 against what it sits on, and icons, outlines and
//! controls at least 3:1; `the_colours_have_enough_contrast` checks every pair.

use crate::app::ThemeKind;
use eframe::egui::{self, Color32, Stroke};

/// The pink of the icon.
pub const PINK: Color32 = Color32::from_rgb(0xFF, 0x9E, 0xB5);

#[derive(Clone, Copy)]
pub struct Theme {
    // ---- panels
    pub bg: Color32,
    pub menu: Color32,
    /// Buttons, text fields and the tool strip.
    pub field: Color32,
    pub hover: Color32,
    /// Outline of controls.
    pub border: Color32,
    /// Checkbox boxes, slider rails and scroll handles.
    pub knob: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    /// Coloured text, icons and marks on panels.
    pub accent: Color32,
    /// What fills a chosen option or a main button, and the text on it.
    pub fill: Color32,
    pub on_fill: Color32,
    /// Behind selected text.
    pub select_bg: Color32,

    // ---- drawing surfaces (white in every theme)
    pub canvas: Color32,
    pub canvas_text: Color32,
    pub canvas_accent: Color32,
    pub ink: Color32,
    pub cell1: Color32,
    pub cell2: Color32,
    pub cell_sel: Color32,
    pub cell_line: Color32,
    pub cell_empty: Color32,
    pub handle: Color32,
    pub point: Color32,
    pub guide: Color32,
    pub grid: Color32,
    pub kern_guide: Color32,
    /// The letter's filled shape while drawing.
    pub body: Color32,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Theme {
    pub fn get(k: ThemeKind) -> Theme {
        let dark = Theme {
            bg: rgb(0x221C1F),
            menu: rgb(0x181315),
            field: rgb(0x0E0A0C),
            hover: rgb(0x3A2F34),
            border: rgb(0x7D6C72),
            knob: rgb(0x7D6C72),
            text: rgb(0xFAF3F4),
            text_dim: rgb(0xC2AEB3),
            accent: PINK,
            fill: PINK,
            on_fill: rgb(0x1C0B11),
            select_bg: rgb(0x6E2A3D),

            canvas: rgb(0xFFFFFF),
            canvas_text: rgb(0x5E4A50),
            canvas_accent: rgb(0xA8244A),
            ink: rgb(0x141012),
            cell1: rgb(0xFFFFFF),
            cell2: rgb(0xFDF2F4),
            cell_sel: rgb(0xFFE0E7),
            cell_line: rgb(0xE9C9D1),
            cell_empty: rgb(0x947A82),
            handle: rgb(0x8A6A74),
            point: rgb(0x2B2024),
            guide: rgb(0xA07C87),
            grid: Color32::from_rgba_premultiplied(0x40, 0x28, 0x2D, 0x40),
            kern_guide: rgb(0xB87488),
            body: Color32::from_rgba_premultiplied(12, 8, 10, 70),
        };
        match k {
            ThemeKind::Dark => dark,
            ThemeKind::Bright => Theme {
                bg: rgb(0xFFF6F8),
                menu: rgb(0xFBE9ED),
                field: rgb(0xFFFFFF),
                hover: rgb(0xFFDCE4),
                border: rgb(0x8C6B74),
                knob: rgb(0x8C6B74),
                text: rgb(0x140A0D),
                text_dim: rgb(0x634D54),
                accent: rgb(0xA8244A),
                select_bg: rgb(0xFFC4D2),
                ..dark
            },
            ThemeKind::HighContrast => Theme {
                bg: rgb(0x000000),
                menu: rgb(0x000000),
                field: rgb(0x000000),
                hover: rgb(0x3A1620),
                border: rgb(0xFFFFFF),
                knob: rgb(0x707070),
                text: rgb(0xFFFFFF),
                text_dim: rgb(0xE8E8E8),
                accent: rgb(0xFFB3C4),
                fill: rgb(0xFFB3C4),
                on_fill: rgb(0x000000),
                canvas_text: rgb(0x000000),
                canvas_accent: rgb(0x8A1538),
                cell_empty: rgb(0x6B555C),
                guide: rgb(0x6B555C),
                handle: rgb(0x4A343B),
                point: rgb(0x000000),
                kern_guide: rgb(0x8A1538),
                ..dark
            },
        }
    }

    /// Every combination the interface draws: what, foreground, background and
    /// the least contrast it needs.
    #[cfg(test)]
    pub fn pairs(&self) -> Vec<(&'static str, Color32, Color32, f64)> {
        let mut v = vec![];
        for (bg_name, bg) in [("fondo", self.bg), ("panel", self.menu), ("campo", self.field)] {
            let _ = bg_name;
            v.push(("texto", self.text, bg, 4.5));
            v.push(("texto secundario", self.text_dim, bg, 4.5));
            v.push(("texto de color", self.accent, bg, 4.5));
        }
        for bg in [self.bg, self.menu] {
            v.push(("borde de control", self.border, bg, 3.0));
            v.push(("casilla y deslizador", self.knob, bg, 3.0));
        }
        v.push(("tilde en la casilla", self.text, self.knob, 3.0));
        v.push(("texto al pasar el mouse", self.text, self.hover, 4.5));
        v.push(("texto en opción elegida", self.on_fill, self.fill, 4.5));
        v.push(("texto seleccionado", self.text, self.select_bg, 4.5));
        v.push(("opción elegida en lista", self.accent, self.select_bg, 4.5));
        v.push(("rótulo del lienzo", self.canvas_text, self.canvas, 4.5));
        v.push(("acento del lienzo", self.canvas_accent, self.canvas, 4.5));
        for bg in [self.cell1, self.cell2, self.cell_sel] {
            v.push(("letra y nombre en la grilla", self.ink, bg, 4.5));
            v.push(("marca en la grilla", self.canvas_accent, bg, 3.0));
        }
        v.push(("letra sin dibujar", self.cell_empty, self.cell2, 3.0));
        v.push(("rótulo de letra sin dibujar", self.canvas_text, self.cell2, 4.5));
        v.push(("guías", self.guide, self.canvas, 3.0));
        v.push(("manijas", self.handle, self.canvas, 3.0));
        v.push(("puntos", self.point, self.canvas, 3.0));
        v.push(("líneas de kerning", self.kern_guide, self.canvas, 3.0));
        v
    }

    /// The same colours for egui's own widgets.
    pub fn visuals(&self, light: bool) -> egui::Visuals {
        let t = self;
        let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
        v.panel_fill = t.bg;
        v.window_fill = t.bg;
        v.window_stroke = Stroke::new(1.0, t.border);
        v.extreme_bg_color = t.field;
        v.faint_bg_color = t.menu;
        v.code_bg_color = t.field;
        v.selection.bg_fill = t.select_bg;
        v.selection.stroke = Stroke::new(1.0, t.accent);
        v.text_cursor.stroke = Stroke::new(2.0, t.accent);
        v.hyperlink_color = t.accent;
        v.warn_fg_color = t.accent;
        v.error_fg_color = t.accent;
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, t.border.gamma_multiply(0.5));
        for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.fg_stroke = Stroke::new(1.0, t.text);
        }
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.bg_fill = t.knob;
            s.bg_stroke = Stroke::new(1.0, t.border);
        }
        w.inactive.weak_bg_fill = t.field;
        w.hovered.weak_bg_fill = t.hover;
        w.open.weak_bg_fill = t.hover;
        w.active.weak_bg_fill = t.hover;
        w.hovered.bg_stroke = Stroke::new(1.5, t.accent);
        w.active.bg_stroke = Stroke::new(2.0, t.accent);
        v
    }
}

/// WCAG contrast ratio between two opaque colours.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let lum = |c: Color32| {
        let f = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
