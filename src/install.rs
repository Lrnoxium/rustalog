//! Kurulum motoru: hazır paketi bul, indir, doğrula, aç; yoksa kaynaktan derle.
//!
//! Arayüzden bağımsızdır; `run` bir iş parçacığında çalışır ve ilerlemeyi bildirir.

use crate::archive::{self, Program};
use crate::github::{self, Asset, NetError, Repo};
use crate::i18n::t;
use crate::pick::{self, Format, Target};
use crate::platform;
use crate::store::{slug, Home, Installed, InstalledProgram, Source};
use crate::tf;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Looking,
    Downloading {
        done: u64,
        total: u64,
    },
    Unpacking,
    /// Programın kendi kurulum penceresi açık.
    Setup,
    Toolchain {
        done: u64,
        total: u64,
    },
    ToolchainSetup,
    /// Başka bir derlemenin bitmesi bekleniyor.
    Queued,
    Building {
        done: u32,
        total: u32,
        what: String,
    },
}

#[derive(Clone, Debug)]
pub enum End {
    Done(Box<Installed>),
    /// Depo bir kütüphane: kurulacak program yok.
    Library,
    /// Bu işletim sistemine uygun paket de derlenecek program da yok.
    NoPackage,
    /// Hazır paket yok, kaynaktan derlemek için Rust araçları gerekiyor.
    NeedToolchain {
        linker_missing: bool,
    },
    /// Depoda birden çok program var, kullanıcı seçecek.
    Choose(Vec<String>),
    Failed {
        message: String,
        log: Option<PathBuf>,
    },
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum How {
    /// Önce hazır paket, yoksa kaynaktan.
    Auto,
    Source {
        package: Option<String>,
        /// Kullanıcı Rust araçlarının indirilmesine izin verdi.
        toolchain_ok: bool,
    },
}

fn failed(message: impl Into<String>) -> End {
    End::Failed { message: message.into(), log: None }
}

impl From<NetError> for End {
    fn from(e: NetError) -> Self {
        match e {
            NetError::Cancelled => End::Cancelled,
            e => failed(e.to_string()),
        }
    }
}

struct Job<'a> {
    home: &'a Home,
    repo: &'a Repo,
    cancel: &'a AtomicBool,
    report: &'a dyn Fn(Step),
    work: PathBuf,
}

pub fn run(
    home: &Home,
    repo: &Repo,
    how: How,
    previous: Option<&Installed>,
    cancel: &AtomicBool,
    report: &dyn Fn(Step),
) -> End {
    let job = Job { home, repo, cancel, report, work: home.tmp().join(slug(&repo.full_name)) };
    let _ = fs::remove_dir_all(&job.work);
    if let Err(e) = fs::create_dir_all(&job.work) {
        return failed(tf!(
            "Klasör oluşturulamadı ({}): {}",
            "Couldn't create a folder ({}): {}",
            job.work.display(),
            e
        ));
    }
    let end = job.run(how, previous).unwrap_or_else(|e| e);
    let _ = fs::remove_dir_all(&job.work);
    end
}

impl Job<'_> {
    fn stop(&self) -> Result<(), End> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(End::Cancelled)
        } else {
            Ok(())
        }
    }

    fn run(&self, how: How, previous: Option<&Installed>) -> Result<End, End> {
        (self.report)(Step::Looking);
        let installed = match how {
            How::Auto => match self.install_release(previous)? {
                Some(done) => done,
                None => self.install_source(None, false, previous)?,
            },
            How::Source { package, toolchain_ok } => self.install_source(package, toolchain_ok, previous)?,
        };
        Ok(End::Done(Box::new(installed)))
    }

    // ------------------------------------------------------------ hazır paket

    fn install_release(&self, previous: Option<&Installed>) -> Result<Option<Installed>, End> {
        let target = Target::current();
        let releases = github::releases(&self.repo.full_name)?;
        let Some((release, assets)) = pick::choose(&releases, &self.repo.name, target) else {
            return Ok(None);
        };
        // GitHub'ın "latest" dediği sürüm her zaman seçtiğimiz sürüm olmayabilir.
        let latest =
            github::latest_tag(&self.repo.full_name).ok().flatten().unwrap_or_else(|| release.tag.clone());

        // Adı uygun görünen paketin içi boş çıkarsa sıradakini dene.
        for asset in assets.into_iter().take(3) {
            self.stop()?;
            let file = self.fetch(asset)?;
            (self.report)(Step::Unpacking);

            let format = pick::format_of(&asset.name);
            let setup = format == Some(Format::Msi)
                || (format == Some(Format::Exe)
                    && (pick::is_setup_name(&asset.name) || archive::is_setup_program(&file)));
            if setup {
                (self.report)(Step::Setup);
                let before = platform::start_menu_links();
                let code = platform::run_setup(&file).map_err(|e| {
                    failed(tf!("Kurulum penceresi açılamadı: {}", "Couldn't open the setup window: {}", e))
                })?;
                // 3010: kuruldu, yeniden başlatma bekliyor. 1602: kullanıcı vazgeçti.
                return match code {
                    0 | 3010 => Ok(Some(Installed {
                        repo: self.repo.clone(),
                        source: Source::Setup,
                        tag: release.tag.clone(),
                        latest,
                        package: None,
                        programs: setup_shortcut(&before, &platform::start_menu_links(), &self.repo.name)
                            .into_iter()
                            .collect(),
                        commands: Vec::new(),
                        bytes: 0,
                    })),
                    1602 => Err(End::Cancelled),
                    c => Err(failed(tf!(
                        "Kurulum penceresi kurulumu tamamlamadan kapandı (kod {}).",
                        "The setup window closed before finishing (code {}).",
                        c
                    ))),
                };
            }

            let content = self.work.join("icerik");
            let _ = fs::remove_dir_all(&content);
            archive::unpack(&file, &asset.name, &self.repo.name, &content).map_err(failed)?;
            let _ = fs::remove_file(&file);
            let programs = archive::programs(&content, &self.repo.name, target);
            if programs.is_empty() {
                continue;
            }
            return self
                .place(&content, programs, Source::Release, release.tag.clone(), latest, None, previous)
                .map(Some);
        }
        Ok(None)
    }

    fn fetch(&self, asset: &Asset) -> Result<PathBuf, End> {
        // Dosya adı ağdan geliyor; diskteki ad için yalnızca güvenli karakterler.
        let file = self.work.join(slug(&asset.name));
        let hash = github::download(&asset.url, &file, asset.size, self.cancel, |done, total| {
            (self.report)(Step::Downloading { done, total });
        })?;
        if let Some(expected) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
            if !expected.eq_ignore_ascii_case(&hash) {
                return Err(failed(t(
                    "İndirilen dosya GitHub'daki özetle eşleşmiyor, bu yüzden kurulmadı. Yeniden dene.",
                    "The downloaded file doesn't match GitHub's checksum, so it wasn't installed. Try again.",
                )));
            }
        }
        Ok(file)
    }

    /// Hazırlanan klasörü yerine taşır, komutları ve kısayolu oluşturur.
    #[allow(clippy::too_many_arguments)]
    fn place(
        &self,
        staged: &Path,
        programs: Vec<Program>,
        source: Source,
        tag: String,
        latest: String,
        package: Option<String>,
        previous: Option<&Installed>,
    ) -> Result<Installed, End> {
        self.stop()?;
        let name = &self.repo.full_name;
        let dir = self.home.app_dir(name);
        for p in &programs {
            archive::make_executable(&p.path);
        }
        swap(staged, &dir, &self.work.join("eski"))?;
        if let Some(old) = previous {
            for c in &old.commands {
                platform::unlink_command(self.home, name, c);
            }
        }

        let mut commands = Vec::new();
        let mut list = Vec::new();
        for p in programs {
            let rel = p.path.strip_prefix(staged).unwrap_or(&p.path).to_path_buf();
            let full = dir.join(&rel);
            if !p.gui && commands.len() < 12 {
                match platform::link_command(self.home, name, &p.name, &full) {
                    Ok(true) => commands.push(p.name.clone()),
                    Ok(false) => {}
                    Err(e) => {
                        return Err(failed(tf!(
                            "Terminal komutu oluşturulamadı: {}",
                            "Couldn't create the terminal command: {}",
                            e
                        )))
                    }
                }
            }
            list.push(InstalledProgram { name: p.name, path: rel, gui: p.gui });
        }
        let installed = Installed {
            repo: self.repo.clone(),
            source,
            tag,
            latest,
            package,
            programs: list,
            commands,
            bytes: archive::dir_size(&dir),
        };
        if let Some(p) = main_program(&installed).filter(|p| p.gui) {
            // Kısayol olmasa da program "Aç" düğmesiyle çalışır.
            let _ = platform::add_shortcut(&self.repo.name, &dir.join(&p.path));
        }
        Ok(installed)
    }

    // ------------------------------------------------------------ kaynaktan

    fn install_source(
        &self,
        package: Option<String>,
        toolchain_ok: bool,
        previous: Option<&Installed>,
    ) -> Result<Installed, End> {
        (self.report)(Step::Looking);
        if package.is_none() {
            match self.classify()? {
                Kind::Library => return Err(End::Library),
                Kind::NotCargo => return Err(End::NoPackage),
                Kind::Program | Kind::Unknown => {}
            }
        }
        let cargo = match Cargo::find(self.home, toolchain_ok) {
            Some(c) => c,
            None if toolchain_ok => self.install_toolchain()?,
            None => return Err(End::NeedToolchain { linker_missing: false }),
        };

        // Aynı anda tek derleme: işlemciyi ve cargo'nun kilidini paylaşmasınlar.
        static BUILD: Mutex<()> = Mutex::new(());
        let _guard = match BUILD.try_lock() {
            Ok(g) => g,
            Err(_) => {
                (self.report)(Step::Queued);
                BUILD.lock().unwrap_or_else(|e| e.into_inner())
            }
        };
        self.stop()?;

        let mut package = package;
        let mut locked = true;
        for _ in 0..4 {
            match self.cargo_install(&cargo, package.as_deref(), locked)? {
                Build::Ok => {
                    let bin = self.work.join("kok").join("bin");
                    let programs = archive::programs(&bin, &self.repo.name, Target::current());
                    // Kütüphane depolarında yalnızca test yardımcıları derlenebiliyor.
                    if programs.iter().all(|p| is_dev_tool(&p.name)) {
                        return Err(End::Library);
                    }
                    return self.place(
                        &bin,
                        programs,
                        Source::Cargo,
                        String::new(),
                        String::new(),
                        package,
                        previous,
                    );
                }
                Build::Unlocked if locked => locked = false,
                Build::Many(list) if package.is_none() => {
                    let list: Vec<String> = list.into_iter().filter(|p| !is_dev_tool(p)).collect();
                    match guess_package(&list, &self.repo.name) {
                        Some(p) => package = Some(p),
                        None if list.is_empty() => return Err(End::Library),
                        None => return Err(End::Choose(list)),
                    }
                }
                Build::Many(list) => return Err(End::Choose(list)),
                Build::Unlocked => break,
                Build::NoLinker if !cargo.own => return Err(End::NeedToolchain { linker_missing: true }),
                Build::NoLinker => break,
                Build::Nothing => return Err(End::Library),
                Build::Error { message, log } => return Err(End::Failed { message, log }),
            }
        }
        Err(failed(t("Derleme tamamlanamadı.", "The build didn't finish.")))
    }

    fn classify(&self) -> Result<Kind, End> {
        let name = &self.repo.full_name;
        let Some(manifest) = github::raw_file(name, "Cargo.toml")? else {
            return Ok(Kind::NotCargo);
        };
        match manifest_kind(&manifest) {
            Kind::Library => {
                let bin = format!("src/bin/{}.rs", self.repo.name);
                for path in ["src/main.rs", "src/bin/main.rs", &bin] {
                    if github::raw_file(name, path)?.is_some() {
                        return Ok(Kind::Program);
                    }
                }
                Ok(Kind::Library)
            }
            k => Ok(k),
        }
    }

    fn install_toolchain(&self) -> Result<Cargo, End> {
        let triple = toolchain_triple();
        let exe = if cfg!(windows) { "rustup-init.exe" } else { "rustup-init" };
        let url = format!("{}/{triple}/{exe}", github::rustup());
        let file = self.work.join(exe);
        let hash = github::download(&url, &file, 0, self.cancel, |done, total| {
            (self.report)(Step::Toolchain { done, total });
        })?;
        let expected = github::small_file(&format!("{url}.sha256"), 4096)?;
        let expected = String::from_utf8_lossy(&expected).to_lowercase();
        if !expected.contains(&hash) {
            return Err(failed(t(
                "Rust araçları doğrulanamadı, kurulmadı. Yeniden dene.",
                "Couldn't verify the Rust tools, so they weren't installed. Try again.",
            )));
        }
        archive::make_executable(&file);
        (self.report)(Step::ToolchainSetup);
        let cargo = Cargo::own(self.home);
        let mut cmd = Command::new(&file);
        cmd.args(["-y", "--no-modify-path", "--profile", "minimal", "--default-toolchain", "stable"])
            .args(["--default-host", triple])
            .env("RUSTUP_INIT_SKIP_PATH_CHECK", "yes");
        cargo.env(&mut cmd);
        let out = self.watch(cmd, |_| {})?;
        if !out.ok || !cargo.exe.exists() {
            return Err(End::Failed {
                message: tf!(
                    "Rust araçları kurulamadı: {}",
                    "Couldn't install the Rust tools: {}",
                    first_error(&out.lines)
                ),
                log: self.save_log(&out.lines),
            });
        }
        Ok(cargo)
    }

    fn cargo_install(&self, cargo: &Cargo, package: Option<&str>, locked: bool) -> Result<Build, End> {
        let mut cmd = Command::new(&cargo.exe);
        cmd.arg("install")
            .args(["--git", &format!("{}/{}", github::web(), self.repo.full_name)])
            .arg("--root")
            .arg(self.work.join("kok"))
            .arg("--force");
        if locked {
            cmd.arg("--locked");
        }
        if let Some(p) = package {
            cmd.arg(p);
        }
        cmd.env("CARGO_TARGET_DIR", self.work.join("derleme"))
            .env("CARGO_TERM_COLOR", "never")
            .env("CARGO_TERM_PROGRESS_WHEN", "always")
            .env("CARGO_TERM_PROGRESS_WIDTH", "100");
        cargo.env(&mut cmd);
        (self.report)(Step::Building { done: 0, total: 0, what: String::new() });
        let out = self.watch(cmd, |line| {
            if let Some((done, total, what)) = cargo_progress(line) {
                (self.report)(Step::Building { done, total, what });
            }
        })?;
        if out.ok {
            return Ok(Build::Ok);
        }
        Ok(match explain(&out.lines) {
            Build::Error { message, .. } => Build::Error { message, log: self.save_log(&out.lines) },
            other => other,
        })
    }

    /// Komutu penceresiz çalıştırır, çıktısını satır satır izler, iptalde sonlandırır.
    fn watch(&self, mut cmd: Command, mut on_line: impl FnMut(&str)) -> Result<Output, End> {
        platform::hide_console(&mut cmd);
        let mut child = cmd
            .current_dir(&self.work)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| failed(tf!("Komut başlatılamadı: {}", "Couldn't start the command: {}", e)))?;
        let mut err = child.stderr.take().expect("stderr bağlı");
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut line = Vec::new();
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    // cargo ilerleme çubuğunu \r ile yeniler.
                    if b == b'\n' || b == b'\r' {
                        if !line.is_empty() {
                            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                            line.clear();
                        }
                    } else {
                        line.push(b);
                    }
                }
            }
            if !line.is_empty() {
                let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
            }
        });
        let mut lines: Vec<String> = Vec::new();
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(End::Cancelled);
            }
            match rx.recv_timeout(Duration::from_millis(150)) {
                Ok(line) => {
                    on_line(&line);
                    if cargo_progress(&line).is_none() && !line.trim().is_empty() {
                        lines.push(line);
                        if lines.len() > 4000 {
                            lines.drain(..1000);
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let ok = child.wait().map(|s| s.success()).unwrap_or(false);
        Ok(Output { ok, lines })
    }

    fn save_log(&self, lines: &[String]) -> Option<PathBuf> {
        let path = self.home.0.join("son-hata.log");
        fs::write(&path, lines.join("\n")).ok().map(|()| path)
    }
}

struct Output {
    ok: bool,
    lines: Vec<String>,
}

enum Build {
    Ok,
    Many(Vec<String>),
    Nothing,
    NoLinker,
    /// `--locked` bu depoda işlemiyor, onsuz denenecek.
    Unlocked,
    Error {
        message: String,
        log: Option<PathBuf>,
    },
}

#[derive(Debug, PartialEq)]
enum Kind {
    Program,
    Library,
    Unknown,
    NotCargo,
}

/// Cargo.toml'un başlıklarına bakar. Çalışma alanlarında karar cargo'ya kalır.
fn manifest_kind(toml: &str) -> Kind {
    let has = |h: &str| toml.lines().any(|l| l.trim() == h);
    if has("[[bin]]") || toml.lines().any(|l| l.trim_start().starts_with("default-run")) {
        Kind::Program
    } else if has("[workspace]") || !has("[package]") {
        Kind::Unknown
    } else {
        Kind::Library
    }
}

struct Cargo {
    exe: PathBuf,
    /// Rustalog'un kendi klasöründeki, bilgisayardaki Rust'a dokunmayan kopya.
    own: bool,
    root: PathBuf,
}

impl Cargo {
    fn own(home: &Home) -> Self {
        let root = home.rust();
        let exe = root.join("cargo").join("bin").join(if cfg!(windows) { "cargo.exe" } else { "cargo" });
        Cargo { exe, own: true, root }
    }

    fn find(home: &Home, own_only: bool) -> Option<Self> {
        let own = Cargo::own(home);
        if own.exe.exists() {
            return Some(own);
        }
        if own_only {
            return None;
        }
        let name = if cfg!(windows) { "cargo.exe" } else { "cargo" };
        let dirs = std::env::var_os("PATH").unwrap_or_default();
        let user = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        std::env::split_paths(&dirs)
            .chain(user.map(|u| PathBuf::from(u).join(".cargo").join("bin")))
            .map(|d| d.join(name))
            .find(|p| p.is_file())
            .map(|exe| Cargo { exe, own: false, root: PathBuf::new() })
    }

    fn env(&self, cmd: &mut Command) {
        if let Some(bin) = self.exe.parent() {
            let old = std::env::var_os("PATH").unwrap_or_default();
            let all = std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&old));
            if let Ok(path) = std::env::join_paths(all) {
                cmd.env("PATH", path);
            }
        }
        if self.own {
            cmd.env("CARGO_HOME", self.root.join("cargo"))
                .env("RUSTUP_HOME", self.root.join("rustup"))
                .env_remove("RUSTUP_TOOLCHAIN");
        }
    }
}

pub fn has_toolchain(home: &Home) -> bool {
    Cargo::find(home, false).is_some()
}

fn toolchain_triple() -> &'static str {
    match (cfg!(windows), cfg!(target_os = "macos"), cfg!(target_arch = "aarch64")) {
        // GNU sürümü kendi bağlayıcısıyla gelir; Visual Studio istemez.
        (true, _, false) => "x86_64-pc-windows-gnu",
        (true, _, true) => "aarch64-pc-windows-msvc",
        (_, true, true) => "aarch64-apple-darwin",
        (_, true, false) => "x86_64-apple-darwin",
        (_, _, true) => "aarch64-unknown-linux-gnu",
        (_, _, false) => "x86_64-unknown-linux-gnu",
    }
}

/// "    Building [=====>   ] 45/120: syn, serde" -> (45, 120, "syn")
fn cargo_progress(line: &str) -> Option<(u32, u32, String)> {
    let rest = line.trim_start().strip_prefix("Building [")?;
    let (_, rest) = rest.split_once("] ")?;
    let (counts, what) = rest.split_once(':').unwrap_or((rest, ""));
    let (done, total) = counts.trim().split_once('/')?;
    let what = what.trim().split(',').next().unwrap_or("").trim();
    Some((done.trim().parse().ok()?, total.trim().parse().ok()?, what.to_owned()))
}

fn first_error(lines: &[String]) -> String {
    lines
        .iter()
        .map(|l| l.trim())
        .find(|l| l.starts_with("error"))
        .or_else(|| lines.last().map(|l| l.trim()))
        .unwrap_or("")
        .trim_start_matches("error:")
        .trim()
        .chars()
        .take(300)
        .collect()
}

/// cargo'nun hata çıktısını sonraki adıma çevirir.
fn explain(lines: &[String]) -> Build {
    let all = lines.join("\n");
    if let Some((_, rest)) = all.split_once("multiple packages with binaries found:") {
        let list = rest.split(". When installing").next().unwrap_or("").lines().next().unwrap_or("");
        let names: Vec<String> = list
            .split(',')
            .map(|s| s.trim().trim_end_matches('.').to_owned())
            .filter(|s| !s.is_empty() && !s.contains(' '))
            .collect();
        if !names.is_empty() {
            return Build::Many(names);
        }
    }
    if all.contains("no packages found with binaries or examples")
        || all.contains("there is nothing to install")
        || all.contains("no binaries are available for install")
    {
        return Build::Nothing;
    }
    if all.contains("because --locked was passed") || all.contains("lock file needs to be updated") {
        return Build::Unlocked;
    }
    if all.contains("linker `link.exe` not found")
        || all.contains("the msvc targets depend on the msvc linker")
    {
        return Build::NoLinker;
    }
    let message = if all.contains("linker `cc` not found") {
        t(
            "Derlemek için C derleyicisi gerekiyor. Ubuntu ve Debian'da: sudo apt install build-essential",
            "Building needs a C compiler. On Ubuntu and Debian: sudo apt install build-essential",
        )
        .to_owned()
    } else if all.contains("requires rustc") || all.contains("requires a rustc version") {
        t(
            "Bu proje daha yeni bir Rust sürümü istiyor. Terminalde “rustup update” çalıştırıp yeniden dene.",
            "This project needs a newer Rust version. Run “rustup update” in a terminal and try again.",
        )
        .to_owned()
    } else if all.contains("is `cmake` not installed")
        || all.contains("failed to find tool")
        || all.contains("pkg-config")
        || all.contains("Unable to find libclang")
        || all.contains("ToolNotFound")
    {
        t(
            "Bu proje Rust dışında araçlar da istiyor (C derleyicisi, CMake ya da sistem kütüphaneleri), bu yüzden buradan derlenemedi.",
            "This project also needs tools outside Rust (a C compiler, CMake or system libraries), so it couldn't be built here.",
        )
        .to_owned()
    } else {
        tf!("Derlenemedi: {}", "Couldn't build it: {}", first_error(lines))
    };
    Build::Error { message, log: None }
}

/// Geliştiricinin kendi işi için olan paketler: testler, ölçümler, örnekler.
fn is_dev_tool(name: &str) -> bool {
    name.to_lowercase().split(['-', '_']).any(|w| {
        matches!(
            w,
            "test"
                | "tests"
                | "testing"
                | "fuzz"
                | "bench"
                | "benches"
                | "benchmark"
                | "benchmarks"
                | "example"
                | "examples"
                | "xtask"
                | "internal"
                | "codegen"
        )
    })
}

/// Birden çok program arasından depoyla aynı adı taşıyanı seçer.
fn guess_package(list: &[String], repo: &str) -> Option<String> {
    let r = repo.to_lowercase();
    let same = |want: String| list.iter().find(|p| p.to_lowercase() == want).cloned();
    same(r.clone())
        .or_else(|| same(format!("{r}-cli")))
        .or_else(|| same(format!("{r}_cli")))
        .or_else(|| same(format!("{r}-bin")))
        .or_else(|| same(format!("cargo-{r}")))
        .or_else(|| (list.len() == 1).then(|| list[0].clone()))
}

/// Hazır klasörü yerine koyar; eskisi varsa önce kenara alır, sorun çıkarsa geri getirir.
fn swap(staged: &Path, dir: &Path, aside: &Path) -> Result<(), End> {
    let busy = || {
        failed(t(
            "Program şu anda açık görünüyor. Kapatıp yeniden dene.",
            "The program seems to be running. Close it and try again.",
        ))
    };
    if let Some(parent) = dir.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let had_old = dir.exists();
    if had_old {
        rename(dir, aside).map_err(|_| busy())?;
    }
    if let Err(e) = rename(staged, dir) {
        if had_old {
            let _ = rename(aside, dir);
        }
        return Err(failed(tf!(
            "Dosyalar yerine taşınamadı: {}",
            "Couldn't move the files into place: {}",
            e
        )));
    }
    Ok(())
}

/// Virüs tarayıcıları yeni açılan dosyaları kısa süre kilitli tutabiliyor; birkaç kez dene.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(_) if cfg!(windows) && tries < 12 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            r => return r,
        }
    }
}

/// Kurulum sihirbazının Başlat menüsüne koyduğu kısayol; "Aç" bununla çalışır.
/// Yeniden kurulumda kısayol önceden vardır, o zaman ada bakılır.
fn setup_shortcut(before: &[PathBuf], after: &[PathBuf], repo: &str) -> Option<InstalledProgram> {
    let key = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let repo = key(repo);
    let name = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let alike = |p: &&PathBuf| {
        let n = key(&name(p));
        n.len() > 2 && (n.contains(&repo) || repo.contains(&n))
    };
    let useful = |p: &&PathBuf| {
        let n = name(p).to_lowercase();
        !["uninstall", "kaldır", "readme", "website", "help"].iter().any(|w| n.contains(w))
    };
    let new: Vec<&PathBuf> = after.iter().filter(|p| !before.contains(p)).filter(useful).collect();
    let found = new
        .iter()
        .copied()
        .find(alike)
        .or_else(|| new.first().copied())
        .or_else(|| after.iter().filter(useful).find(alike))?;
    Some(InstalledProgram { name: name(found), path: found.clone(), gui: true })
}

/// "Aç" düğmesinin çalıştıracağı program.
pub fn main_program(app: &Installed) -> Option<&InstalledProgram> {
    let name = app.repo.name.to_lowercase();
    app.programs
        .iter()
        .find(|p| p.gui && (p.name == name || p.name.contains("gui")))
        .or_else(|| app.programs.first())
}

pub fn open(home: &Home, app: &Installed) -> Result<(), String> {
    let Some(p) = main_program(app) else { return Ok(()) };
    let path = home.app_dir(&app.repo.full_name).join(&p.path);
    if !path.exists() {
        return Err(t(
            "Program yerinde yok. Başka yoldan kaldırıldıysa buradan da kaldırıp yeniden kurabilirsin.",
            "The program isn't there anymore. If it was removed another way, uninstall it here and install it again.",
        )
        .to_owned());
    }
    let result = if p.gui {
        platform::open_program(&path)
    } else if app.commands.contains(&p.name) {
        match platform::open_terminal(home, &p.name) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(tf!(
                    "Terminal uygulaması bulunamadı. Bir terminalde “{}” yazarak çalıştırabilirsin.",
                    "Couldn't find a terminal app. Type “{}” in a terminal to run it.",
                    p.name
                ));
            }
            r => r,
        }
    } else {
        platform::open_folder(path.parent().unwrap_or(&path));
        Ok(())
    };
    result.map_err(|e| tf!("Açılamadı: {}", "Couldn't open it: {}", e))
}

pub fn uninstall(home: &Home, app: &Installed) -> Result<(), String> {
    let name = &app.repo.full_name;
    let dir = home.app_dir(name);
    if app.source != Source::Setup && dir.exists() {
        // Önce tek hamlede kenara al: program açıksa yarım silinmiş klasör kalmasın.
        let aside = home.tmp().join(format!("{}-silinen", slug(name)));
        let _ = fs::create_dir_all(home.tmp());
        let _ = fs::remove_dir_all(&aside);
        rename(&dir, &aside).map_err(|_| {
            t(
                "Program şu anda açık görünüyor. Kapatıp yeniden dene.",
                "The program seems to be running. Close it and try again.",
            )
            .to_owned()
        })?;
        let _ = fs::remove_dir_all(&aside);
    }
    for c in &app.commands {
        platform::unlink_command(home, name, c);
    }
    platform::remove_shortcut(&app.repo.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_owned).collect()
    }

    #[test]
    fn progress_lines() {
        assert_eq!(
            cargo_progress("    Building [=======>          ] 45/120: syn, serde_derive(build)"),
            Some((45, 120, "syn".into()))
        );
        assert_eq!(cargo_progress("   Compiling syn v2.0.0"), None);
    }

    #[test]
    fn manifests() {
        assert_eq!(manifest_kind("[package]\nname='a'\n[[bin]]\nname='a'"), Kind::Program);
        assert_eq!(manifest_kind("[package]\nname='a'\n[lib]"), Kind::Library);
        assert_eq!(manifest_kind("[workspace]\nmembers=[]"), Kind::Unknown);
    }

    #[test]
    fn finds_the_shortcut_a_setup_made() {
        let p = |s: &str| PathBuf::from(s);
        let before = [p("Menu/Notepad.lnk"), p("Menu/Eski.lnk")];
        let mut after = before.to_vec();
        after.extend([p("Menu/Jan/Uninstall Jan.lnk"), p("Menu/Jan/Jan.lnk")]);
        assert_eq!(setup_shortcut(&before, &after, "jan").unwrap().name, "Jan");
        // Güncelleme: kısayol zaten vardı.
        assert_eq!(setup_shortcut(&after, &after, "jan").unwrap().path, p("Menu/Jan/Jan.lnk"));
        // Ürünün adı deponunkinden farklı.
        let other = [p("Menu/Clash Verge.lnk")];
        assert_eq!(setup_shortcut(&[], &other, "clash-verge-rev").unwrap().name, "Clash Verge");
        assert!(setup_shortcut(&before, &before, "jan").is_none());
    }

    #[test]
    fn cargo_errors() {
        let many = "error: multiple packages with binaries found: xtask, zellij. When installing a git repository, cargo will always search the entire repo for any Cargo.toml.\nPlease specify a package, e.g. `cargo install --git x xtask`.";
        match explain(&lines(many)) {
            Build::Many(l) => {
                assert_eq!(l, ["xtask", "zellij"]);
                assert_eq!(guess_package(&l, "Zellij").as_deref(), Some("zellij"));
                assert_eq!(guess_package(&l, "baska"), None);
                assert!(is_dev_tool("xtask") && is_dev_tool("tokio-stream-fuzz") && !is_dev_tool("zellij"));
            }
            _ => panic!(),
        }
        assert!(matches!(explain(&lines("error: linker `link.exe` not found")), Build::NoLinker));
        assert!(matches!(
            explain(&lines("error: no packages found with binaries or examples")),
            Build::Nothing
        ));
    }
}
