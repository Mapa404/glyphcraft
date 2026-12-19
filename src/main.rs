mod app;
mod clipboard;
mod edit;
mod export;
mod features;
mod geom;
mod i18n;
mod io;
mod kern_panel;
mod keys;
#[cfg(test)]
mod lang_tests;
mod mac;
mod model;
mod sample;
mod session;
#[cfg(test)]
mod tests;
mod theme;
mod tools;
mod union;
mod views;
mod widgets;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" {
            screenshot = args.get(i + 1).map(PathBuf::from);
            i += 1;
        }
        i += 1;
    }

    // used by crear-app.command: the macOS permission questions in one language
    if let Some(k) = args.iter().position(|a| a == "--infoplist-strings") {
        let lang = i18n::from_tag(args.get(k + 1).map_or("", |s| s.as_str()));
        print!("{}", i18n::info_plist_strings(lang));
        return Ok(());
    }

    i18n::set(i18n::system_lang());
    if let Some(k) = args.iter().position(|a| a == "--export-to") {
        let dir = PathBuf::from(args.get(k + 1).cloned().unwrap_or_else(|| "export".into()));
        let font = sample::sample_font();
        let opts = export::ExportOptions { otf: true, ttf: true, woff: true, variable: true, sbix: true, folder: dir };
        match export::export_all(&font, &opts) {
            Ok(files) => println!("{}", i18n::Msg::Lines(files)),
            Err(e) => eprintln!("{e}"),
        }
        return Ok(());
    }
    let cfg = io::config_dir(screenshot.is_some());
    let mut viewport =egui::ViewportBuilder::default().with_inner_size([1360.0, 860.0]).with_min_inner_size([900.0, 600.0]).with_title("GlyphCraft");
    // The swan icon (drawn by examples/make_icon.rs).
    match eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => eprintln!("icon: {e}"),
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    if screenshot.is_some() {
        options.run_and_return = true;
        // A check leaves the person's own window settings alone.
        options.persist_window = false;
        options.persistence_path = Some(cfg.join("ventana.ron"));
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    eframe::run_native("GlyphCraft", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, cfg, screenshot)))))
}
