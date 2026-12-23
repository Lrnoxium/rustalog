#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use rustalog::app::App;
use rustalog::{i18n, platform, store::Home, tf};

fn main() {
    let icon = image::load_from_memory(include_bytes!("../assets/rustalog.png"))
        .map(|i| i.to_rgba8())
        .map(|i| egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() })
        .unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rustalog")
            .with_app_id("rustalog")
            .with_inner_size([1140.0, 760.0])
            .with_min_inner_size([820.0, 520.0])
            .with_icon(icon),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("Rustalog", options, Box::new(|cc| Ok(Box::new(App::new(cc))))) {
        // Konsolu olmayan program sessizce kapanmasın.
        i18n::set_lang(i18n::Lang::from_code(&Home::default_location().load_settings().lang));
        platform::fatal(&tf!(
            "Rustalog açılamadı. Ekran kartı sürücüsünü güncellemek çoğu zaman çözer.\n\n{}",
            "Rustalog couldn't start. Updating your graphics driver usually fixes this.\n\n{}",
            e
        ));
        std::process::exit(1);
    }
}
