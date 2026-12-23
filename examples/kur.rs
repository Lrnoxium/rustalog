//! Kurulum motorunu arayüz olmadan dener:
//!
//!     cargo run --example kur -- sharkdp/hexyl
//!     cargo run --example kur -- --kaynaktan sharkdp/hexyl
//!     cargo run --example kur -- --kendi-rust sharkdp/hexyl
//!     cargo run --example kur -- --kaldir sharkdp/hexyl

use rustalog::{github, i18n, install, store::Home};
use std::sync::atomic::AtomicBool;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let Some(name) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("kullanım: kur [--kaynaktan | --kendi-rust | --kaldir] sahip/depo");
        std::process::exit(2);
    };
    let home = Home::default_location();
    i18n::set_lang(i18n::Lang::from_code(&home.load_settings().lang));
    let mut installed = home.load_installed();

    if has("--kaldir") {
        let Some(app) = installed.remove(name) else {
            eprintln!("{name} kurulu değil");
            std::process::exit(1);
        };
        install::uninstall(&home, &app).expect("kaldırılamadı");
        home.save_installed(&installed).expect("liste kaydedilemedi");
        println!("kaldırıldı: {name}");
        return;
    }

    let repo = match github::search(&github::query_for(name), "", 1) {
        Ok(p) if !p.repos.is_empty() => p.repos[0].clone(),
        Ok(_) => panic!("{name} bulunamadı"),
        Err(e) => panic!("{e}"),
    };
    let how = match (has("--kaynaktan"), has("--kendi-rust")) {
        // Bilgisayardaki Rust'a bakmadan Rustalog'un kendi araçlarını indirir.
        (_, true) => install::How::Source { package: None, toolchain_ok: true },
        (true, _) => install::How::Source { package: None, toolchain_ok: false },
        _ => install::How::Auto,
    };
    let last = std::cell::RefCell::new(String::new());
    let end = install::run(&home, &repo, how, installed.get(name), &AtomicBool::new(false), &|s| {
        let kind = format!("{s:?}");
        let kind = kind.split([' ', '{']).next().unwrap_or("").to_owned();
        if *last.borrow() != kind {
            println!("… {s:?}");
            *last.borrow_mut() = kind;
        }
    });
    match end {
        install::End::Done(app) => {
            println!("kuruldu: {} {} komutlar={:?}", app.repo.full_name, app.tag, app.commands);
            for p in &app.programs {
                println!("  {} {} gui={}", p.name, p.path.display(), p.gui);
            }
            installed.insert(app.repo.full_name.clone(), *app);
            home.save_installed(&installed).expect("liste kaydedilemedi");
        }
        other => {
            println!("{other:?}");
            std::process::exit(1);
        }
    }
}
