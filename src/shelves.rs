//! Raflar: GitHub konularına göre hazır listeler.
//!
//! GitHub hesapsız kullanımda dakikada 10 arama yaptırır. Raflar arasında hızlı
//! gezince bu sınıra takılmamak için her rafın ilk sayfası uygulamanın içinde
//! gelir (`assets/raflar.json.gz`), sonra arka planda tazelenip diske yazılır.

use crate::github::{Page, Repo};
use crate::i18n;
use crate::store::Home;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct Shelf {
    /// Dosya adı ve konu; değişirse eski önbellek kullanılmaz.
    pub id: &'static str,
    pub tr: &'static str,
    pub en: &'static str,
    kind: Kind,
}

enum Kind {
    Featured,
    All,
    New,
    Topic,
}

pub struct Group {
    pub tr: &'static str,
    pub en: &'static str,
    /// `SHELVES` içindeki aralık.
    pub from: usize,
    pub to: usize,
}

/// İlk rafta duran, hazır paketi olan tanınmış programlar.
const FEATURED: &[&str] = &[
    "BurntSushi/ripgrep",
    "sharkdp/bat",
    "sharkdp/fd",
    "starship/starship",
    "ajeetdsouza/zoxide",
    "alacritty/alacritty",
    "helix-editor/helix",
    "dandavison/delta",
    "eza-community/eza",
    "ClementTsang/bottom",
    "bootandy/dust",
    "sharkdp/hyperfine",
    "gitui-org/gitui",
    "sxyazi/yazi",
    "nushell/nushell",
    "astral-sh/uv",
    "astral-sh/ruff",
    "typst/typst",
    "casey/just",
    "rustdesk/rustdesk",
    "qarmin/czkawka",
    "lapce/lapce",
    "wezterm/wezterm",
    "jj-vcs/jj",
    "Wilfred/difftastic",
    "GyulyVGC/sniffnet",
    "sigoden/dufs",
    "atuinsh/atuin",
    "svenstaro/miniserve",
    "zed-industries/zed",
    "neovide/neovide",
    "alexpasmantier/television",
    "ducaale/xh",
    "orf/gping",
    "hatoo/oha",
    "Canop/broot",
    "lsd-rs/lsd",
    "rust-lang/mdBook",
    "oxipng/oxipng",
    "chmln/sd",
];

const fn topic(id: &'static str, tr: &'static str, en: &'static str) -> Shelf {
    Shelf { id, tr, en, kind: Kind::Topic }
}

pub const FEATURED_SHELF: usize = 0;
pub const NEW_SHELF: usize = 2;
pub const DESKTOP_SHELF: usize = 3;
pub const GAME_SHELF: usize = 13;

pub const SHELVES: &[Shelf] = &[
    Shelf { id: "one-cikanlar", tr: "Öne çıkanlar", en: "Featured", kind: Kind::Featured },
    Shelf { id: "tumu", tr: "Tümü", en: "All", kind: Kind::All },
    Shelf { id: "yeni", tr: "Yeni çıkanlar", en: "New", kind: Kind::New },
    // Günlük kullanım
    topic("desktop-app", "Masaüstü", "Desktop"),
    topic("windows", "Windows", "Windows"),
    topic("productivity", "Verimlilik", "Productivity"),
    topic("notes", "Not tutma", "Notes"),
    topic("pdf", "PDF ve belge", "PDF and documents"),
    topic("file-manager", "Dosya yönetimi", "File managers"),
    topic("backup", "Yedekleme", "Backup"),
    topic("downloader", "İndirme", "Downloaders"),
    topic("browser", "Tarayıcı", "Browsers"),
    topic("chat", "Sohbet", "Chat"),
    // Eğlence ve medya
    topic("game", "Oyun", "Games"),
    topic("emulator", "Emülatör", "Emulators"),
    topic("music", "Müzik", "Music"),
    topic("audio", "Ses", "Audio"),
    topic("video", "Video", "Video"),
    topic("image-processing", "Fotoğraf ve çizim", "Photo and drawing"),
    topic("3d", "3B", "3D"),
    topic("screenshot", "Ekran görüntüsü", "Screenshots"),
    // Geliştirme
    topic("terminal", "Terminal", "Terminal"),
    topic("cli", "Komut satırı", "Command line"),
    topic("text-editor", "Metin editörü", "Text editors"),
    topic("git", "Git", "Git"),
    topic("developer-tools", "Geliştirici araçları", "Developer tools"),
    topic("database", "Veritabanı", "Databases"),
    topic("ai", "Yapay zekâ", "AI"),
    topic("embedded", "Gömülü sistemler", "Embedded"),
    // Ağ ve sistem
    topic("networking", "Ağ", "Networking"),
    topic("vpn", "VPN", "VPN"),
    topic("security", "Güvenlik", "Security"),
    topic("self-hosted", "Sunucu", "Self-hosted"),
    topic("monitoring", "Sistem izleme", "Monitoring"),
    topic("automation", "Otomasyon", "Automation"),
    // Öğrenme
    topic("education", "Eğitim", "Education"),
    topic("math", "Matematik", "Math"),
    topic("simulation", "Simülasyon", "Simulation"),
];

pub const GROUPS: &[Group] = &[
    Group { tr: "", en: "", from: 0, to: 3 },
    Group { tr: "Günlük kullanım", en: "Everyday", from: 3, to: 13 },
    Group { tr: "Eğlence ve medya", en: "Fun and media", from: 13, to: 21 },
    Group { tr: "Geliştirme", en: "Development", from: 21, to: 29 },
    Group { tr: "Ağ ve sistem", en: "Network and system", from: 29, to: 35 },
    Group { tr: "Öğrenme", en: "Learning", from: 35, to: 38 },
];

impl Shelf {
    pub fn title(&self) -> &'static str {
        i18n::t(self.tr, self.en)
    }

    pub fn query(&self) -> String {
        match self.kind {
            Kind::Featured => FEATURED.iter().map(|r| format!("repo:{r}")).collect::<Vec<_>>().join(" "),
            Kind::All => "language:rust archived:false".into(),
            Kind::New => format!("language:rust archived:false created:>{}", i18n::iso_days_ago(60)),
            Kind::Topic => format!("language:rust archived:false topic:{}", self.id),
        }
    }

    /// 1000 sonuçtan sonrası yıldız sayısına göre dilimlenerek sürer mi?
    pub fn sliced(&self) -> bool {
        !matches!(self.kind, Kind::Featured)
    }
}

/// Yetişkin içeriği ve saldırı araçları raflarda gösterilmez. Aramada adıyla bulunabilir.
pub fn is_fit(repo: &Repo) -> bool {
    const UNFIT: &[&str] = &["hentai", "porn", "nsfw", "keylogger", "ddos", "stealer", "grabber"];
    let text = format!("{} {}", repo.name, repo.description).to_lowercase();
    !UNFIT.iter().any(|w| text.contains(w))
}

// ---------------------------------------------------------------- önbellek

#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub saved_at: u64,
    pub total: u64,
    pub repos: Vec<Repo>,
}

impl Saved {
    pub fn new(page: &Page) -> Self {
        Saved { saved_at: now(), total: page.total, repos: page.repos.clone() }
    }

    /// Yarım günden eskiyse arka planda yenilenir.
    pub fn is_stale(&self) -> bool {
        now().saturating_sub(self.saved_at) > Duration::from_secs(12 * 3600).as_secs()
    }

    pub fn page(self) -> Page {
        Page { total: self.total, repos: self.repos }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn file(home: &Home, shelf: &Shelf) -> std::path::PathBuf {
    home.0.join("raflar").join(format!("{}.json", shelf.id))
}

/// Diskteki son hâli; yoksa uygulamayla gelen.
pub fn load(home: &Home, shelf: &Shelf) -> Option<Saved> {
    let disk = std::fs::read(file(home, shelf)).ok().and_then(|b| serde_json::from_slice::<Saved>(&b).ok());
    let built_in = built_in().get(shelf.id);
    match (disk, built_in) {
        (Some(d), Some(b)) if b.saved_at > d.saved_at => Some(b.clone()),
        (Some(d), _) => Some(d),
        (None, b) => b.cloned(),
    }
    .filter(|s| !s.repos.is_empty())
}

pub fn save(home: &Home, shelf: &Shelf, saved: &Saved) {
    let path = file(home, shelf);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(saved) {
        let _ = std::fs::write(path, bytes);
    }
}

fn built_in() -> &'static HashMap<String, Saved> {
    static MAP: OnceLock<HashMap<String, Saved>> = OnceLock::new();
    MAP.get_or_init(|| {
        let gz: &[u8] = include_bytes!("../assets/raflar.json.gz");
        serde_json::from_reader(flate2::read::GzDecoder::new(gz)).unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_cover_every_shelf() {
        let mut next = 0;
        for g in GROUPS {
            assert_eq!(g.from, next);
            next = g.to;
        }
        assert_eq!(next, SHELVES.len());
        assert_eq!(SHELVES[NEW_SHELF].id, "yeni");
        assert_eq!(SHELVES[DESKTOP_SHELF].id, "desktop-app");
        assert_eq!(SHELVES[GAME_SHELF].id, "game");
        let ids: std::collections::HashSet<_> = SHELVES.iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), SHELVES.len());
    }

    #[test]
    fn every_shelf_ships_with_content() {
        for s in SHELVES {
            let saved = built_in().get(s.id).unwrap_or_else(|| panic!("{} boş", s.id));
            assert!(saved.repos.len() >= 20, "{}: {}", s.id, saved.repos.len());
            assert!(saved.repos.iter().all(is_fit), "{}", s.id);
        }
    }
}
