//! Depo sahiplerinin resimleri: arka planda indirilir, diskte saklanır.

use crate::github;
use crate::store::Home;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

const SIDE: u32 = 80;

pub struct Avatars {
    ask: mpsc::Sender<String>,
    ready: mpsc::Receiver<(String, Option<ColorImage>)>,
    map: HashMap<String, Option<TextureHandle>>,
}

impl Avatars {
    pub fn new(home: &Home, ctx: &egui::Context) -> Self {
        let (ask, jobs) = mpsc::channel::<String>();
        let (tx, ready) = mpsc::channel();
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..4 {
            let (jobs, tx, home, ctx) = (jobs.clone(), tx.clone(), home.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                let Ok(url) = jobs.lock().map_err(|_| ()).and_then(|j| j.recv().map_err(|_| ())) else {
                    return;
                };
                let image = load(&home, &url);
                if tx.send((url, image)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
        Avatars { ask, ready, map: HashMap::new() }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((url, image)) = self.ready.try_recv() {
            let texture = image.map(|i| ctx.load_texture(&url, i, TextureOptions::LINEAR));
            self.map.insert(url, texture);
        }
    }

    pub fn get(&mut self, url: &str) -> Option<&TextureHandle> {
        if url.is_empty() {
            return None;
        }
        if !self.map.contains_key(url) {
            self.map.insert(url.to_owned(), None);
            let _ = self.ask.send(url.to_owned());
        }
        self.map.get(url)?.as_ref()
    }
}

fn load(home: &Home, url: &str) -> Option<ColorImage> {
    let name: String = Sha256::digest(url.as_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect();
    let file = home.avatars().join(name);
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(_) => {
            let b = github::avatar(url).ok()?;
            let _ = std::fs::create_dir_all(home.avatars());
            let _ = std::fs::write(&file, &b);
            b
        }
    };
    let image = image::load_from_memory(&bytes).ok()?;
    let image = image.resize_to_fill(SIDE, SIDE, image::imageops::FilterType::Triangle).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([SIDE as usize; 2], image.as_raw()))
}
