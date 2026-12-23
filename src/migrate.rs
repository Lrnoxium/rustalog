//! 0.3 ve öncesi "Nalbur" adıyla çıkmıştı; o sürümle kurulanları yeni klasöre taşır.

use crate::install::main_program;
use crate::platform;
use crate::store::{Home, Source};

pub fn from_nalbur(home: &Home) {
    let Some(old) = home.0.parent().map(|base| Home(base.join("Nalbur"))) else { return };
    if std::env::var_os("RUSTALOG_HOME").is_some() || home.0.exists() || !old.0.is_dir() {
        return;
    }
    // Olmazsa (dosyalar kullanımda) eski klasör yerinde kalır, sonraki açılışta yine denenir.
    if std::fs::rename(&old.0, &home.0).is_err() {
        return;
    }
    let installed = home.load_installed();
    let _ = platform::set_path(&old, false);
    if home.load_settings().add_to_path && installed.values().any(|a| !a.commands.is_empty()) {
        let _ = platform::set_path(home, true);
    }
    platform::remove_old_shortcuts();
    for app in installed.values().filter(|a| a.source != Source::Setup) {
        if let Some(p) = main_program(app).filter(|p| p.gui) {
            let program = home.app_dir(&app.repo.full_name).join(&p.path);
            let _ = platform::add_shortcut(&app.repo.name, &program);
        }
    }
}
