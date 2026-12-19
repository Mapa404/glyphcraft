//! Spanish and English: every text in both, switching changes nothing of the
//! person's work, and what earlier versions saved keeps working.

use crate::app::{Settings, Tab, ThemeKind, Tool};
use crate::i18n::{self, Lang, LangChoice, Msg, P, T};
use crate::keys::{self, Action};
use crate::session;
use crate::tests::{tmp, Harness};
use eframe::egui::{self, Event};
use std::path::Path;

const TABS: [Tab; 9] = [Tab::Overview, Tab::Kerning, Tab::Info, Tab::Features, Tab::Color, Tab::Hinting, Tab::Export, Tab::Extensions, Tab::Settings];

fn choose(h: &mut Harness, choice: LangChoice) {
    h.app.settings.language = choice;
    h.app.apply_language();
    h.frames(3);
}

/// The `{name}` places of a text.
fn places(text: &str) -> Vec<&str> {
    let mut found: Vec<&str> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase()))
        .collect();
    found.sort();
    found.dedup();
    found
}

#[test]
fn every_text_exists_in_both_languages() {
    for &key in T::ALL {
        let (es, en) = key.pair();
        assert!(!es.trim().is_empty() && !en.trim().is_empty(), "{key:?} is missing a language");
        assert_eq!(places(es), places(en), "{key:?} carries different values");
        assert!(!es.contains("(s)") && !en.contains("(s)"), "{key:?}");
    }
    for &key in P::ALL {
        let (one, many) = key.forms();
        for text in [one.0, one.1, many.0, many.1] {
            assert!(!text.trim().is_empty() && !text.contains("(s)"), "{key:?}: {text:?}");
        }
        // "a minute ago" needs no number, so only the other places must agree
        let without_n = |s| places(s).into_iter().filter(|p| *p != "n").collect::<Vec<_>>();
        assert_eq!(without_n(one.0), without_n(one.1), "{key:?}");
        assert_eq!(without_n(many.0), without_n(many.1), "{key:?}");
    }
}

#[test]
fn a_heading_in_capitals_keeps_the_name_as_written() {
    i18n::set(Lang::Es);
    assert_eq!(i18n::upper_with_name(T::ColorLayers, "a"), "CAPAS DE COLOR DE «a» (COLR)");
    i18n::set(Lang::En);
    assert_eq!(i18n::upper_with_name(T::ColorLayers, "a.alt"), "COLOR LAYERS OF “a.alt” (COLR)");
}

#[test]
fn singular_and_plural_are_right_in_both_languages() {
    for (lang, one, two) in [(Lang::Es, "1 contorno", "2 contornos"), (Lang::En, "1 outline", "2 outlines")] {
        i18n::set(lang);
        assert_eq!(i18n::tn(P::Outlines, 1), one);
        assert_eq!(i18n::tn(P::Outlines, 2), two);
    }
    i18n::set(Lang::En);
    assert_eq!(i18n::tn(P::MinutesAgo, 1), "a minute ago");
    assert_eq!(i18n::tn(P::DaysAgo, 1), "1 day ago");
    i18n::set(Lang::Es);
    assert_eq!(i18n::tn(P::DaysAgo, 3), "hace 3 días");
}

#[test]
fn automatic_follows_the_computer_and_only_spanish_means_spanish() {
    for tag in ["es", "es-AR", "es-419", "ES_es"] {
        assert_eq!(i18n::from_tag(tag), Lang::Es, "{tag}");
    }
    for tag in ["en-US", "fr-FR", "pt-BR", "et", ""] {
        assert_eq!(i18n::from_tag(tag), Lang::En, "{tag}");
    }
    assert_eq!(LangChoice::Auto.resolve(Lang::En), Lang::En);
    assert_eq!(LangChoice::Auto.resolve(Lang::Es), Lang::Es);
    assert_eq!(LangChoice::Es.resolve(Lang::En), Lang::Es);
    assert_eq!(LangChoice::En.resolve(Lang::Es), Lang::En);
}

#[test]
fn a_kept_message_changes_language_with_the_rest() {
    let failed = Msg::Text(T::ExportError, vec![("error", T::NeedTwoMasters.into())]);
    i18n::set(Lang::Es);
    assert_eq!(failed.render(), "Error al exportar: Hacen falta al menos dos másteres para una fuente variable.");
    i18n::set(Lang::En);
    assert_eq!(failed.render(), "Export failed: A variable font needs at least two masters.");
    i18n::set(Lang::Es);
}

#[test]
fn switching_language_does_not_touch_the_project() {
    let cfg = tmp("lang-switch");
    let mut h = Harness::new(cfg.clone());
    let project = session::font_json(&h.app.font);
    let gi = h.app.font.find("a").unwrap();
    for choice in [LangChoice::En, LangChoice::Es, LangChoice::En, LangChoice::Auto] {
        choose(&mut h, choice);
        for tab in TABS.into_iter().chain([Tab::Glyph(gi)]) {
            h.app.open_tab(tab);
            h.frames(2);
        }
        assert_eq!(session::font_json(&h.app.font), project, "{choice:?}");
        assert!(!h.app.unsaved() && !h.app.dirty && h.app.undo.is_empty(), "{choice:?}");
    }
    // and the choice is remembered
    choose(&mut h, LangChoice::En);
    h.app.save_settings();
    let again = Harness::new(cfg);
    assert_eq!(again.app.settings.language, LangChoice::En);
    assert_eq!(i18n::lang(), Lang::En);
    assert_eq!(again.app.status.render(), "Ready");
}

#[test]
fn the_interface_changes_at_once() {
    let mut h = Harness::new(tmp("lang-now"));
    choose(&mut h, LangChoice::Es);
    assert_eq!(h.app.tab_label(Tab::Kerning), "Espaciado y kerning");
    assert_eq!(h.app.status.render(), "Listo");
    let spanish_sample = h.app.settings.preview_text.clone();
    choose(&mut h, LangChoice::En);
    assert_eq!(h.app.tab_label(Tab::Kerning), "Spacing & kerning");
    assert_eq!(h.app.status.render(), "Ready");
    assert_ne!(h.app.settings.preview_text, spanish_sample, "an untouched sample follows");
    h.app.settings.preview_text = "mi texto".into();
    choose(&mut h, LangChoice::Es);
    assert_eq!(h.app.settings.preview_text, "mi texto", "a written one stays");
}

/// settings.json as the previous version wrote it, with keys the person changed.
const OLD_SETTINGS: &str = r#"{"theme":"Bright","grid":4.0,"preview_text":"hola","ui_scale":1.0,"keys":{"Cerrar contorno":"c","Elipse":"e","Mostrar fondo":"k","Mostrar grilla":"j","Mover lienzo":"h","Pluma":"p","Puntos":"q","Rectángulo":"r","Zoom":"z"}}"#;

#[test]
fn shortcuts_saved_by_the_previous_version_keep_working() {
    let cfg = tmp("old-keys");
    std::fs::write(cfg.join("settings.json"), OLD_SETTINGS).unwrap();
    let mut h = Harness::new(cfg.clone());
    assert!(h.app.settings.theme == ThemeKind::Bright && h.app.settings.grid == 4.0, "the rest is kept");
    assert_eq!(h.app.settings.language, LangChoice::Auto);
    assert_eq!(h.app.settings.keys.len(), Action::ALL.len());
    for (action, key) in [(Action::Pen, "p"), (Action::Points, "q"), (Action::Grid, "j"), (Action::Rect, "r")] {
        assert_eq!(h.app.settings.keys[action.id()], key, "{action:?}");
    }
    h.open_glyph("H");
    for choice in [LangChoice::Es, LangChoice::En] {
        choose(&mut h, choice);
        h.app.tool = Tool::Zoom;
        let grid = h.app.show_grid;
        for (typed, tool) in [("p", Tool::Pen), ("q", Tool::Point)] {
            h.run(vec![Event::Text(typed.into())], false);
            assert_eq!(h.app.tool, tool, "{typed} in {choice:?}");
        }
        h.run(vec![Event::Text("j".into())], false);
        assert_eq!(h.app.show_grid, !grid);
    }
    h.app.save_settings();
    let written: Settings = serde_json::from_str(&std::fs::read_to_string(cfg.join("settings.json")).unwrap()).unwrap();
    assert_eq!(written.keys["pen"], "p");
    assert!(!written.keys.contains_key("Pluma"));
    let mut twice = written.keys.clone();
    keys::migrate(&mut twice);
    assert_eq!(twice, written.keys, "nothing changes the second time");
}

#[test]
fn example_scripts_follow_the_language_and_own_scripts_stay() {
    let cfg = tmp("lang-scripts");
    let scripts = cfg.join("scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    // one as the previous version wrote it, one the person edited, one of their own
    let header = i18n::t_in(T::ScriptHeader, Lang::Es);
    std::fs::write(scripts.join("Listar letras vacías.py"), format!("{header}\n{}", i18n::OLD_EXAMPLE_EMPTY)).unwrap();
    std::fs::write(scripts.join("Redondear coordenadas.py"), "print('lo cambié')\n").unwrap();
    std::fs::write(scripts.join("Mi script 1.py"), "print('mío')\n").unwrap();
    let read = |name: &str| std::fs::read_to_string(scripts.join(name)).ok();
    let mut h = Harness::new(cfg.clone());
    choose(&mut h, LangChoice::En);
    assert!(read("List empty glyphs.py").unwrap().contains("'empty glyphs:'"));
    assert_eq!(read("Listar letras vacías.py"), None, "the untouched example was renamed");
    assert!(read("Round coordinates.py").unwrap().contains("Done"));
    assert_eq!(read("Redondear coordenadas.py").unwrap(), "print('lo cambié')\n");
    assert_eq!(read("Mi script 1.py").unwrap(), "print('mío')\n");
    choose(&mut h, LangChoice::Es);
    assert!(read("Listar letras vacías.py").unwrap().contains("'letras sin dibujar:'"));
    assert_eq!(read("List empty glyphs.py"), None);
    assert_eq!(read("Redondear coordenadas.py").unwrap(), "print('lo cambié')\n");
    // the one on screen stays selected under its new name
    h.app.open_tab(Tab::Extensions);
    let open = h.app.scripts.iter().position(|p| p.ends_with("Listar letras vacías.py")).unwrap();
    h.app.script_sel = Some(open);
    h.app.script_code = read("Listar letras vacías.py").unwrap();
    choose(&mut h, LangChoice::En);
    assert!(h.app.scripts[h.app.script_sel.unwrap()].ends_with("List empty glyphs.py"));
    assert_eq!(h.app.script_code, read("List empty glyphs.py").unwrap());
}

#[test]
fn the_example_scripts_run_in_both_languages() {
    let cfg = tmp("lang-run");
    let font = crate::sample::sample_font();
    for lang in [Lang::Es, Lang::En] {
        i18n::set(lang);
        crate::tools::sync_example_scripts(&cfg, None);
        for script in crate::tools::list_scripts(&cfg) {
            let (out, _) = crate::tools::run_script(&font, &script).unwrap();
            assert!(matches!(out, Msg::Raw(_)), "{}: {out}", script.display());
        }
    }
    i18n::set(Lang::Es);
}

#[test]
fn every_screen_draws_at_the_largest_size_in_both_languages() {
    let mut h = Harness::new(tmp("lang-big"));
    h.app.settings.ui_scale = 1.6;
    h.app.apply_theme(&h.ctx.clone());
    let gi = h.app.font.find("a").unwrap();
    for choice in [LangChoice::Es, LangChoice::En] {
        choose(&mut h, choice);
        for tab in TABS.into_iter().chain([Tab::Glyph(gi)]) {
            h.app.open_tab(tab);
            h.frames(3);
            assert!(h.ctx.used_size().x <= h.ctx.screen_rect().width() + 1.0, "{tab:?} {choice:?}: too wide");
        }
    }
}

// ------------------------------------------------------------ no loose texts

/// The string literals of a source file, leaving out comments and its tests.
fn literals(source: &str) -> Vec<String> {
    let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
    let c: Vec<char> = code.chars().collect();
    let (mut i, mut found) = (0, vec![]);
    while i < c.len() {
        if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if c[i] == '\'' && c.get(i + 2) == Some(&'\'') {
            i += 3; // a character such as '"'
        } else if c[i] == '\'' && c.get(i + 1) == Some(&'\\') {
            i += 3;
            while i < c.len() && c[i] != '\'' {
                i += 1;
            }
            i += 1;
        } else if c[i] == '"' {
            let mut s = String::new();
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' {
                    s.push(' ');
                    i += 1;
                } else {
                    s.push(c[i]);
                }
                i += 1;
            }
            found.push(s);
            i += 1;
        } else {
            i += 1;
        }
    }
    found
}

/// Does it read like something written for a person?
fn is_words(s: &str) -> bool {
    let accented = s.chars().any(|c| "áéíóúñÁÉÍÓÚÑ¿¡".contains(c));
    let words: Vec<&str> = s.split(' ').map(|w| w.trim_matches(|c: char| !c.is_alphabetic())).collect();
    let two_words = words.windows(2).any(|w| w.iter().all(|w| w.len() >= 2 && w.chars().all(char::is_alphabetic)));
    let capitalised = s.chars().next().is_some_and(char::is_uppercase) && s.chars().skip(1).take(2).filter(|c| c.is_lowercase()).count() == 2;
    accented || two_words || capitalised
}

#[test]
fn no_text_is_written_outside_the_texts_module() {
    // names of things, not words to translate
    let technical = [
        "GlyphCraft", "TallerTipografico", "Library/Application Support", "Desktop", "Version 1.0", "Typeface", "Regular",
        "# Script para Taller Tipográfico", "# Script para GlyphCraft", "Ajustes y scripts copiados desde TallerTipografico. ",
        // key names and units
        "Shift ⌘S", "Shift ⌘Z", "Shift ⌘D", "{ppem} px", "R ", "G ", "B ",
        // debug builds only, printed to the terminal or typed by a check
        "demo {at}: {action}", "demo: quit menu item found: {}", "demo: macOS menu: {}", "ÁVATAR",
    ];
    // tables of accented letters
    let letters = |s: &str| !s.is_empty() && s.chars().all(|c| !c.is_ascii() && c.is_alphabetic());
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut loose = vec![];
    for file in ["app", "clipboard", "edit", "features", "io", "kern_panel", "mac", "main", "model", "session", "tools", "union", "views", "widgets"] {
        let source = std::fs::read_to_string(src.join(format!("{file}.rs"))).unwrap();
        loose.extend(literals(&source).into_iter().filter(|s| is_words(s) && !letters(s) && !technical.contains(&s.as_str())).map(|s| format!("{file}.rs: {s:?}")));
    }
    assert!(loose.is_empty(), "move these into i18n.rs:\n{}", loose.join("\n"));
}

/// export.rs is mostly names from the font file formats; look for Spanish and
/// for sentences in what it hands back.
#[test]
fn export_messages_come_from_the_texts_module() {
    let source = include_str!("export.rs");
    let spanish: Vec<String> = literals(source).into_iter().filter(|s| s.chars().any(|c| "áéíóúñ¿¡«»⚠".contains(c))).collect();
    assert!(spanish.is_empty(), "{spanish:?}");
}

#[test]
fn the_interface_font_can_draw_every_text() {
    let h = Harness::new(tmp("lang-symbols"));
    let id = egui::FontId::proportional(14.0);
    let mut all: Vec<&str> = T::ALL.iter().flat_map(|k| [k.pair().0, k.pair().1]).collect();
    all.extend(P::ALL.iter().flat_map(|k| [k.forms().0 .0, k.forms().0 .1, k.forms().1 .0, k.forms().1 .1]));
    let missing: std::collections::BTreeSet<char> = all.iter().flat_map(|s| s.chars()).filter(|&c| !c.is_ascii() && !h.ctx.fonts(|f| f.has_glyph(&id, c))).collect();
    assert!(missing.is_empty(), "these would show as empty boxes: {missing:?}");
}
