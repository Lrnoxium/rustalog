//! Diskte tutulanlar: ayarlar ve kurulu programların listesi.

use crate::github::Repo;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    /// "en", "tr", "az", "ru" ya da boş (İngilizce).
    #[serde(default)]
    pub lang: String,
    /// "light", "dark" ya da boş (sistem teması).
    #[serde(default)]
    pub theme: String,
    /// Terminal araçları her terminalden çalışsın diye PATH'e eklensin mi?
    #[serde(default = "yes")]
    pub add_to_path: bool,
}
fn yes() -> bool {
    true
}
impl Default for Settings {
    fn default() -> Self {
        Settings { lang: String::new(), theme: String::new(), add_to_path: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// GitHub sürüm sayfasındaki hazır paket.
    Release,
    /// `cargo install` ile kaynaktan.
    Cargo,
    /// Programın kendi kurulum sihirbazı; dosyaları Rustalog yönetmez.
    Setup,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installed {
    pub repo: Repo,
    pub source: Source,
    /// Kurulu sürümün etiketi; kaynaktan derlenenlerde boş.
    pub tag: String,
    /// Kurulum anında `releases/latest`ın gösterdiği etiket. Güncelleme bununla karşılaştırılır.
    pub latest: String,
    /// Kaynaktan derlemede seçilen cargo paketi.
    #[serde(default)]
    pub package: Option<String>,
    pub programs: Vec<InstalledProgram>,
    /// Terminalde yazılabilecek komutlar.
    pub commands: Vec<String>,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstalledProgram {
    pub name: String,
    /// `apps` klasörüne göre yol.
    pub path: PathBuf,
    pub gui: bool,
}

/// Rustalog'un kendi klasörü. Her şey bunun altında durur.
#[derive(Clone, Debug)]
pub struct Home(pub PathBuf);

impl Home {
    pub fn default_location() -> Self {
        if let Some(p) = std::env::var_os("RUSTALOG_HOME") {
            return Home(p.into());
        }
        #[cfg(windows)]
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
        let name = if cfg!(windows) { "Rustalog" } else { "rustalog" };
        Home(base.unwrap_or_else(std::env::temp_dir).join(name))
    }
    pub fn apps(&self) -> PathBuf {
        self.0.join("apps")
    }
    /// Terminal komutlarının durduğu, PATH'e eklenen klasör.
    pub fn bin(&self) -> PathBuf {
        // Linux'ta ~/.local/bin çoğu dağıtımda zaten PATH'tedir.
        #[cfg(unix)]
        if std::env::var_os("RUSTALOG_HOME").is_none() {
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home).join(".local/bin");
            }
        }
        self.0.join("bin")
    }
    pub fn tmp(&self) -> PathBuf {
        self.0.join("tmp")
    }
    pub fn avatars(&self) -> PathBuf {
        self.0.join("avatars")
    }
    pub fn rust(&self) -> PathBuf {
        self.0.join("rust")
    }
    pub fn app_dir(&self, full_name: &str) -> PathBuf {
        self.apps().join(slug(full_name))
    }

    pub fn load_settings(&self) -> Settings {
        read(&self.0.join("ayarlar.json")).unwrap_or_default()
    }
    pub fn save_settings(&self, s: &Settings) -> std::io::Result<()> {
        write(&self.0.join("ayarlar.json"), s)
    }
    pub fn load_installed(&self) -> BTreeMap<String, Installed> {
        read(&self.0.join("kurulu.json")).unwrap_or_default()
    }
    pub fn save_installed(&self, m: &BTreeMap<String, Installed>) -> std::io::Result<()> {
        write(&self.0.join("kurulu.json"), m)
    }
}

/// "BurntSushi/ripgrep" -> "BurntSushi.ripgrep" (her zaman ASCII ve güvenli bir klasör adı)
pub fn slug(full_name: &str) -> String {
    full_name
        .chars()
        .map(|c| match c {
            '/' => '.',
            c if c.is_ascii_alphanumeric() || "-_.".contains(c) => c,
            _ => '_',
        })
        .collect()
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(v) => Some(v),
        Err(_) => {
            // Bozuk dosyanın üstüne yazmadan önce bir kopyası kenara ayrılır.
            let _ = fs::rename(path, path.with_extension("json.bozuk"));
            None
        }
    }
}

/// Yarım kalmış yazma listeyi bozmasın diye önce yan dosyaya yazar.
fn write<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.yeni");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, path)
}
