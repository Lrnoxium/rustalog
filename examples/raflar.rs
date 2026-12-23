//! Uygulamayla gelen raf listelerini tazeler (`assets/raflar.json.gz`):
//!
//!     cargo run --example raflar
//!
//! GITHUB_TOKEN tanımlıysa daha hızlı biter.

use rustalog::{github, shelves};
use std::collections::BTreeMap;
use std::time::Duration;

fn main() {
    let wait = if std::env::var("GITHUB_TOKEN").is_ok_and(|t| !t.is_empty()) { 2300 } else { 6500 };
    let mut all = BTreeMap::new();
    for shelf in shelves::SHELVES {
        let mut page = loop {
            match github::search(&shelf.query(), "stars", 1) {
                Ok(p) => break p,
                Err(github::NetError::RateLimited(s)) => std::thread::sleep(Duration::from_secs(s)),
                Err(e) => panic!("{}: {e}", shelf.id),
            }
        };
        println!("{:<18} {:>4} / {}", shelf.id, page.repos.len(), page.total);
        page.repos.retain(shelves::is_fit);
        all.insert(shelf.id, shelves::Saved::new(&page));
        std::thread::sleep(Duration::from_millis(wait));
    }
    let file = std::fs::File::create("assets/raflar.json.gz").expect("assets klasörü bulunamadı");
    let mut gz = flate2::write::GzEncoder::new(file, flate2::Compression::best());
    serde_json::to_writer(&mut gz, &all).expect("yazılamadı");
    gz.finish().expect("yazılamadı");
}
