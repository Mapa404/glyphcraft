//! Keyboard shortcuts of the drawing tools. They are saved under internal ids,
//! so that the language of the interface has nothing to do with them.

use crate::i18n::{t, T};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Pen,
    Points,
    Hand,
    Zoom,
    Rect,
    Ellipse,
    Grid,
    CloseOutline,
    Background,
}

impl Action {
    pub const ALL: [Action; 9] = [Action::Pen, Action::Points, Action::Hand, Action::Zoom, Action::Rect, Action::Ellipse, Action::Grid, Action::CloseOutline, Action::Background];

    /// What goes into settings.json.
    pub fn id(self) -> &'static str {
        match self {
            Action::Pen => "pen",
            Action::Points => "points",
            Action::Hand => "hand",
            Action::Zoom => "zoom",
            Action::Rect => "rect",
            Action::Ellipse => "ellipse",
            Action::Grid => "grid",
            Action::CloseOutline => "close_outline",
            Action::Background => "background",
        }
    }

    pub fn default_key(self) -> &'static str {
        match self {
            Action::Pen => "n",
            Action::Points => "m",
            Action::Hand => "h",
            Action::Zoom => "z",
            Action::Rect => "r",
            Action::Ellipse => "e",
            Action::Grid => "g",
            Action::CloseOutline => "c",
            Action::Background => "k",
        }
    }

    pub fn label(self) -> &'static str {
        t(match self {
            Action::Pen => T::ActionPen,
            Action::Points => T::ActionPoints,
            Action::Hand => T::ActionHand,
            Action::Zoom => T::ActionZoom,
            Action::Rect => T::ActionRect,
            Action::Ellipse => T::ActionEllipse,
            Action::Grid => T::ActionGrid,
            Action::CloseOutline => T::ActionClose,
            Action::Background => T::ActionBackground,
        })
    }
}

/// Earlier versions saved each shortcut under its Spanish name. These are
/// identifiers found in old files, not texts to show.
const OLD_NAMES: [(&str, Action); 9] = [
    ("Pluma", Action::Pen),
    ("Puntos", Action::Points),
    ("Mover lienzo", Action::Hand),
    ("Zoom", Action::Zoom),
    ("Rectángulo", Action::Rect),
    ("Elipse", Action::Ellipse),
    ("Mostrar grilla", Action::Grid),
    ("Cerrar contorno", Action::CloseOutline),
    ("Mostrar fondo", Action::Background),
];

pub fn defaults() -> BTreeMap<String, String> {
    Action::ALL.iter().map(|a| (a.id().to_string(), a.default_key().to_string())).collect()
}

/// Move shortcuts saved under the old names to their ids, keeping the keys the
/// person chose, and fill in any that is missing.
pub fn migrate(keys: &mut BTreeMap<String, String>) {
    for (old, action) in OLD_NAMES {
        if let Some(key) = keys.remove(old) {
            keys.insert(action.id().to_string(), key);
        }
    }
    for action in Action::ALL {
        keys.entry(action.id().to_string()).or_insert_with(|| action.default_key().to_string());
    }
}

/// The action a typed character stands for.
pub fn action_for(keys: &BTreeMap<String, String>, typed: &str) -> Option<Action> {
    Action::ALL.into_iter().find(|a| keys.get(a.id()).is_some_and(|k| k == typed))
}
