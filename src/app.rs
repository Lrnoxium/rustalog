//! Uygulamanın durumu ve kullanıcının yaptıkları. Çizim `ui.rs` dosyasında.

use crate::avatars::Avatars;
use crate::feed::Feed;
use crate::github::{self, NetError, Page, Repo};
use crate::i18n::{self, t};
use crate::install::{self, End, How, Step};
use crate::platform;
use crate::shelves::{self, Saved, SHELVES};
use crate::store::{Home, Installed, Settings, Source};
use crate::tf;
use crate::theme;
use eframe::egui;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    /// Bir raf ya da arama sonucu.
    List,
    Installed,
}

/// Ana sayfada seçmeleri görünen raflar.
pub const HOME_SHELVES: [usize; 4] =
    [shelves::FEATURED_SHELF, shelves::NEW_SHELF, shelves::DESKTOP_SHELF, shelves::GAME_SHELF];

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum FeedKey {
    Shelf(usize),
    Search(String),
}

pub enum JobState {
    Running(Step),
    Ended(End),
}

pub struct Job {
    pub state: JobState,
    cancel: Arc<AtomicBool>,
}

/// Arka plandan arayüze gelen haberler.
enum Msg {
    Page(FeedKey, Result<Page, NetError>),
    /// Önbellekteki rafın tazesi geldi.
    Refreshed(usize, Page),
    Step(String, Step),
    End(String, End),
    Latest(String, String),
    Checked,
    Removed(String, Result<(), String>),
    Fonts(Vec<(String, Vec<u8>)>),
    BrowserFailed(String),
}

/// Arayüzden gelen istekler; çizim bittikten sonra topluca yapılır.
#[derive(Clone)]
pub enum Act {
    Toggle(String),
    Install(Arc<Repo>),
    /// Uyarıyı gördü, yine de kurulsun.
    Trust(Arc<Repo>),
    Build {
        repo: Arc<Repo>,
        package: Option<String>,
        toolchain_ok: bool,
    },
    Cancel(String),
    Open(String),
    Remove(String),
    Forget(String),
    SystemUninstall,
    Browse(String),
    Folder(PathBuf),
    UpdateAll,
    CheckUpdates,
    Retry,
    Show(Tab),
    Pick(usize),
    /// Rafa git ve oradaki depoyu aç.
    Visit(usize, String),
    Settings(Settings),
}

pub struct App {
    pub home: Home,
    pub settings: Settings,
    pub tab: Tab,
    pub shelf: usize,
    /// Arama temizlenince dönülecek sayfa.
    back: Tab,
    pub search: String,
    /// Yazma bitince aramayı başlatmak için son tuş zamanı.
    pub typed_at: Option<f64>,
    pub feeds: HashMap<FeedKey, Feed>,
    pub key: FeedKey,
    pub installed: BTreeMap<String, Installed>,
    pub updates: HashMap<String, String>,
    pub checking: bool,
    checked_at: Option<Instant>,
    pub jobs: HashMap<String, Job>,
    /// Az bilinen proje uyarısı gösterilen depo.
    pub warned: Option<String>,
    /// Bu oturumda kurulanlar: nasıl çalıştırılacağı satırda yazar.
    pub fresh: HashSet<String>,
    /// Bir depoya özgü kısa hata ("açılamadı" gibi).
    pub note: Option<(String, String)>,
    pub open: Option<String>,
    /// Açık ya da kapanmakta olan çekmecelerin yüksekliği.
    pub drawers: HashMap<String, f32>,
    /// Ana sayfanın başındaki programlar. Sayfaya girerken belirlenir; kurulum bitince
    /// satırlar kaymasın, imlecin altındaki düğme değişmesin.
    pub shortcuts: Vec<String>,
    /// Listede görünür yere kaydırılacak depo.
    pub reveal: Option<String>,
    /// Kenar listesinde seçili raf görünür yere kaydırılsın mı?
    pub reveal_shelf: bool,
    /// Ekranın altında birkaç saniye duran bilgi: (yazı, bitiş zamanı).
    pub toast: Option<(String, f64)>,
    pub avatars: Avatars,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let home = Home::default_location();
        #[cfg(windows)]
        crate::migrate::from_nalbur(&home);
        let settings = home.load_settings();
        let (tx, rx) = mpsc::channel();

        ctx.set_fonts(theme::fonts(Vec::new()));
        theme::apply(ctx);
        apply_settings(ctx, &settings);

        // Büyük yazı tipi dosyaları açılışı bekletmesin.
        {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Fonts(theme::system_fonts()));
                ctx.request_repaint();
            });
        }
        clean_tmp(&home);

        let installed = home.load_installed();
        let shortcuts = by_name(&installed);
        let mut app = App {
            shortcuts,
            avatars: Avatars::new(&home, ctx),
            home,
            settings,
            tab: Tab::Home,
            shelf: 0,
            back: Tab::Home,
            search: String::new(),
            typed_at: None,
            feeds: HashMap::new(),
            key: FeedKey::Shelf(0),
            installed,
            updates: HashMap::new(),
            checking: false,
            checked_at: None,
            jobs: HashMap::new(),
            warned: None,
            fresh: HashSet::new(),
            note: None,
            open: None,
            drawers: HashMap::new(),
            reveal: None,
            reveal_shelf: false,
            toast: None,
            tx,
            rx,
        };
        app.check_updates(ctx);
        app
    }

    // ------------------------------------------------------------ haberler

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.avatars.poll(ctx);
        let now = ctx.input(|i| i.time);
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Page(key, result) => {
                    if let Some(feed) = self.feeds.get_mut(&key) {
                        match result {
                            Ok(page) => feed.accept(page),
                            Err(e) => feed.fail(e, now),
                        }
                    }
                }
                Msg::Refreshed(i, page) => {
                    shelves::save(&self.home, &SHELVES[i], &Saved::new(&page));
                    let key = FeedKey::Shelf(i);
                    // Kullanıcı listede ilerlediyse ya da bir çekmece açıksa satırlar yerinden oynamasın.
                    let busy = self.key == key && self.tab == Tab::List && self.open.is_some();
                    if !busy && self.feeds.get(&key).is_some_and(Feed::is_first_page) {
                        self.feeds.insert(key, shelf_feed(i).with_first_page(page));
                    }
                }
                Msg::BrowserFailed(url) => {
                    ctx.copy_text(url);
                    let text = t(
                        "Tarayıcı açılamadı. Adres kopyalandı, tarayıcına yapıştırabilirsin.",
                        "Couldn't open the browser. The address is copied, paste it into your browser.",
                    );
                    self.toast = Some((text.to_owned(), now + 8.0));
                }
                Msg::Step(name, step) => {
                    if let Some(job) = self.jobs.get_mut(&name) {
                        job.state = JobState::Running(step);
                    }
                }
                Msg::End(name, end) => self.finish(ctx, name, end),
                Msg::Latest(name, tag) => {
                    if self.installed.get(&name).is_some_and(|a| a.latest != tag) {
                        self.updates.insert(name, tag);
                    }
                }
                Msg::Checked => self.checking = false,
                Msg::Removed(name, result) => match result {
                    Ok(()) => {
                        self.installed.remove(&name);
                        self.updates.remove(&name);
                        self.fresh.remove(&name);
                        if self.open.as_deref() == Some(&name) && self.tab == Tab::Installed {
                            self.open = None;
                        }
                        self.save(&name);
                    }
                    Err(e) => self.note = Some((name, e)),
                },
                Msg::Fonts(extra) => {
                    if !extra.is_empty() {
                        ctx.set_fonts(theme::fonts(extra));
                    }
                }
            }
        }
    }

    fn save(&mut self, name: &str) {
        if let Err(e) = self.home.save_installed(&self.installed) {
            let text =
                tf!("Kurulu programlar listesi kaydedilemedi: {}", "Couldn't save the installed list: {}", e);
            self.note = Some((name.to_owned(), text));
        }
    }

    fn finish(&mut self, ctx: &egui::Context, name: String, end: End) {
        match end {
            End::Done(app) => {
                self.jobs.remove(&name);
                self.updates.remove(&name);
                self.fresh.insert(name.clone());
                let needs_path = !app.commands.is_empty() && self.settings.add_to_path;
                self.installed.insert(name.clone(), *app);
                self.save(&name);
                if needs_path {
                    self.set_path(true);
                }
            }
            End::Cancelled => {
                self.jobs.remove(&name);
            }
            end => {
                // Sonuç bir açıklama ya da karar istiyorsa çekmece kendiliğinden açılır.
                self.open_drawer(name.clone());
                if let Some(job) = self.jobs.get_mut(&name) {
                    job.state = JobState::Ended(end);
                }
            }
        }
        ctx.request_repaint();
    }

    fn set_path(&self, add: bool) {
        let home = self.home.clone();
        std::thread::spawn(move || {
            let _ = platform::set_path(&home, add);
        });
    }

    // ------------------------------------------------------------ listeler

    /// Rafı hazırlar: önce diskteki ya da uygulamayla gelen ilk sayfa, eskiyse arkada tazesi.
    pub fn ensure_shelf(&mut self, ctx: &egui::Context, i: usize) {
        let key = FeedKey::Shelf(i);
        if self.feeds.contains_key(&key) {
            return;
        }
        let Some(saved) = shelves::load(&self.home, &SHELVES[i]) else {
            self.feeds.insert(key.clone(), shelf_feed(i));
            self.load_more(ctx, &key);
            return;
        };
        let stale = saved.is_stale();
        self.feeds.insert(key, shelf_feed(i).with_first_page(saved.page()));
        if stale {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                // Olmazsa eldeki liste durur, sonraki açılışta yine denenir.
                if let Ok(page) = github::search(&SHELVES[i].query(), "stars", 1) {
                    if !page.repos.is_empty() {
                        let _ = tx.send(Msg::Refreshed(i, page));
                        ctx.request_repaint();
                    }
                }
            });
        }
    }

    /// Gerekiyorsa listenin sonraki sayfasını ister.
    pub fn load_more(&mut self, ctx: &egui::Context, key: &FeedKey) {
        let Some(feed) = self.feeds.get_mut(key).filter(|f| f.wants_more()) else { return };
        let r = feed.start();
        let (tx, ctx, key) = (self.tx.clone(), ctx.clone(), key.clone());
        std::thread::spawn(move || {
            let result = github::search(&r.query, r.sort, r.page);
            let _ = tx.send(Msg::Page(key, result));
            ctx.request_repaint();
        });
    }

    /// Yazma durunca arar; kutu boşalınca önceki sayfaya döner.
    pub fn tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if let Some(at) = self.typed_at {
            let text = self.search.trim().to_owned();
            let wait = if text.is_empty() { 0.0 } else { 0.5 };
            if now - at >= wait {
                self.typed_at = None;
                self.go_to_search(text);
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(wait - (now - at)));
            }
        }
        if let Some(feed) = self.feeds.get_mut(&self.key) {
            if let Some(at) = feed.retry_at {
                if now >= at {
                    feed.error = None;
                    feed.retry_at = None;
                } else {
                    ctx.request_repaint_after(Duration::from_secs(1));
                }
            }
        }
        match self.tab {
            Tab::Home => HOME_SHELVES.iter().for_each(|&i| self.ensure_shelf(ctx, i)),
            Tab::List => {
                let key = self.key.clone();
                if let FeedKey::Shelf(i) = key {
                    self.ensure_shelf(ctx, i);
                }
                if self.feeds.get(&key).is_some_and(|f| f.repos.is_empty()) {
                    self.load_more(ctx, &key);
                }
            }
            Tab::Installed => {}
        }
        if let Some((_, until)) = self.toast {
            if now >= until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(until - now));
            }
        }
    }

    fn go_to_search(&mut self, text: String) {
        let was_search = matches!(self.key, FeedKey::Search(_));
        if text.is_empty() {
            if was_search {
                self.go(self.back, FeedKey::Shelf(self.shelf));
            }
            return;
        }
        if !was_search {
            self.back = self.tab;
        }
        let key = FeedKey::Search(text.clone());
        if key != self.key || self.tab != Tab::List {
            self.go(Tab::List, key.clone());
            self.feeds.entry(key).or_insert_with(|| Feed::new(github::query_for(&text), "", false));
        }
    }

    /// Sayfa değiştirir; açık çekmeceleri kapatır, eski arama sonuçlarını bırakır.
    fn go(&mut self, tab: Tab, key: FeedKey) {
        if key != self.key {
            if let old @ FeedKey::Search(_) = &self.key {
                self.feeds.remove(old);
            }
        }
        if let FeedKey::Shelf(i) = key {
            self.shelf = i;
            self.search.clear();
            self.typed_at = None;
        }
        self.shortcuts = by_name(&self.installed);
        self.tab = tab;
        self.key = key;
        self.open = None;
        self.reveal = None;
        self.drawers.clear();
    }

    // ------------------------------------------------------------ istekler

    pub fn perform(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::Toggle(name) => {
                if self.open.as_deref() == Some(&name) {
                    self.open = None;
                } else {
                    self.open_drawer(name);
                }
            }
            Act::Install(repo) => {
                let name = repo.full_name.clone();
                if self.installed.contains_key(&name) || !is_little_known(&repo) {
                    self.start(ctx, repo, How::Auto);
                    return;
                }
                self.warned = Some(name.clone());
                // Ana sayfada çekmece yok; uyarı deponun rafında gösterilir.
                match self.shelf_of(&name).filter(|_| self.tab == Tab::Home) {
                    Some(i) => self.perform(ctx, Act::Visit(i, name)),
                    None => self.open_drawer(name),
                }
            }
            Act::Trust(repo) => {
                self.warned = None;
                self.start(ctx, repo, How::Auto);
            }
            Act::Build { repo, package, toolchain_ok } => {
                self.start(ctx, repo, How::Source { package, toolchain_ok });
            }
            Act::Cancel(name) => {
                if let Some(job) = self.jobs.get(&name) {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            }
            Act::Open(name) => {
                if let Some(app) = self.installed.get(&name) {
                    if let Err(e) = install::open(&self.home, app) {
                        if self.tab == Tab::Home {
                            self.toast = Some((e, ctx.input(|i| i.time) + 8.0));
                        } else {
                            self.note = Some((name.clone(), e));
                            self.open_drawer(name);
                        }
                    }
                }
            }
            Act::Remove(name) => {
                self.note = None;
                if let Some(app) = self.installed.get(&name).cloned() {
                    let (tx, ctx, home) = (self.tx.clone(), ctx.clone(), self.home.clone());
                    std::thread::spawn(move || {
                        let result = install::uninstall(&home, &app);
                        let _ = tx.send(Msg::Removed(name, result));
                        ctx.request_repaint();
                    });
                }
            }
            Act::Forget(name) => {
                self.installed.remove(&name);
                self.updates.remove(&name);
                self.save(&name);
            }
            Act::SystemUninstall => platform::open_system_uninstall(),
            Act::Browse(url) => {
                // Kabuk çağrısı pencereyi bekletebilir; ayrı iş parçacığında yapılır.
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                std::thread::spawn(move || {
                    if platform::open_url(&url).is_err() {
                        let _ = tx.send(Msg::BrowserFailed(url));
                        ctx.request_repaint();
                    }
                });
            }
            Act::Folder(path) => {
                if path.extension().is_none() {
                    let _ = std::fs::create_dir_all(&path);
                }
                platform::open_folder(&path);
            }
            Act::UpdateAll => {
                let names: Vec<String> = self.updates.keys().cloned().collect();
                for name in names {
                    if let Some(app) = self.installed.get(&name) {
                        let repo = Arc::new(app.repo.clone());
                        self.start(ctx, repo, How::Auto);
                    }
                }
            }
            Act::CheckUpdates => self.check_updates(ctx),
            Act::Retry => {
                let key = self.key.clone();
                if let Some(feed) = self.feeds.get_mut(&key) {
                    feed.error = None;
                    feed.retry_at = None;
                }
                self.load_more(ctx, &key);
            }
            Act::Show(tab) => {
                self.go(tab, FeedKey::Shelf(self.shelf));
                let old = self.checked_at.is_none_or(|t| t.elapsed() > Duration::from_secs(1800));
                if tab == Tab::Installed && old {
                    self.check_updates(ctx);
                }
            }
            Act::Pick(i) => {
                self.go(Tab::List, FeedKey::Shelf(i));
                self.reveal_shelf = true;
            }
            Act::Visit(i, name) => {
                self.go(Tab::List, FeedKey::Shelf(i));
                self.reveal_shelf = true;
                self.reveal = Some(name.clone());
                self.open_drawer(name);
            }
            Act::Settings(new) => {
                if new.add_to_path != self.settings.add_to_path {
                    self.set_path(new.add_to_path && self.installed.values().any(|a| !a.commands.is_empty()));
                }
                self.settings = new;
                apply_settings(ctx, &self.settings);
                let _ = self.home.save_settings(&self.settings);
            }
        }
    }

    fn shelf_of(&self, name: &str) -> Option<usize> {
        HOME_SHELVES.into_iter().find(|&i| {
            self.feeds.get(&FeedKey::Shelf(i)).is_some_and(|f| f.repos.iter().any(|r| r.full_name == name))
        })
    }

    pub fn open_drawer(&mut self, name: String) {
        self.drawers.entry(name.clone()).or_insert(0.0);
        self.open = Some(name);
    }

    fn start(&mut self, ctx: &egui::Context, repo: Arc<Repo>, how: How) {
        let name = repo.full_name.clone();
        if matches!(self.jobs.get(&name), Some(Job { state: JobState::Running(_), .. })) {
            return;
        }
        self.note = None;
        // Kaynaktan kurulmuş bir programı yenilerken aynı paketi yeniden derle.
        let previous = self.installed.get(&name).cloned();
        let how = match (&how, &previous) {
            (How::Auto, Some(p)) if p.source == Source::Cargo => {
                How::Source { package: p.package.clone(), toolchain_ok: false }
            }
            _ => how,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs
            .insert(name.clone(), Job { state: JobState::Running(Step::Looking), cancel: cancel.clone() });
        let (tx, ctx, home) = (self.tx.clone(), ctx.clone(), self.home.clone());
        std::thread::spawn(move || {
            let last = std::cell::Cell::new(Instant::now() - Duration::from_secs(1));
            let end = install::run(&home, &repo, how, previous.as_ref(), &cancel, &|step| {
                // Yüzde saniyede yüzlerce kez değişebilir; ekranı o kadar sık çizme.
                let frequent = matches!(&step, Step::Downloading { done, total } | Step::Toolchain { done, total } if done < total);
                if frequent && last.get().elapsed() < Duration::from_millis(50) {
                    return;
                }
                last.set(Instant::now());
                let _ = tx.send(Msg::Step(name.clone(), step));
                ctx.request_repaint();
            });
            let _ = tx.send(Msg::End(name.clone(), end));
            ctx.request_repaint();
        });
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        if self.checking {
            return;
        }
        self.checked_at = Some(Instant::now());
        let names: Vec<String> = self
            .installed
            .values()
            .filter(|a| a.source != Source::Cargo)
            .map(|a| a.repo.full_name.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        self.checking = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            for name in names {
                if let Ok(Some(tag)) = github::latest_tag(&name) {
                    let _ = tx.send(Msg::Latest(name, tag));
                    ctx.request_repaint();
                }
            }
            let _ = tx.send(Msg::Checked);
            ctx.request_repaint();
        });
    }
}

fn by_name(installed: &BTreeMap<String, Installed>) -> Vec<String> {
    let mut names: Vec<&Installed> = installed.values().collect();
    names.sort_by_key(|a| a.repo.name.to_lowercase());
    names.into_iter().map(|a| a.repo.full_name.clone()).collect()
}

fn shelf_feed(i: usize) -> Feed {
    Feed::new(SHELVES[i].query(), "stars", SHELVES[i].sliced())
}

/// Az yıldızlı ya da yeni açılmış depolar kurulmadan önce bir kez sorulur.
pub fn is_little_known(repo: &Repo) -> bool {
    repo.stars < 50 || i18n::days_since(&repo.created_at).is_some_and(|d| d < 30)
}

pub fn system_name() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    }
}

fn apply_settings(ctx: &egui::Context, s: &Settings) {
    i18n::set_lang(i18n::Lang::from_code(&s.lang));
    ctx.set_theme(match s.theme.as_str() {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
}

/// Önceki çalışmadan yarım kalmış geçici dosyaları siler.
fn clean_tmp(home: &Home) {
    let Ok(entries) = std::fs::read_dir(home.tmp()) else { return };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(6 * 3600));
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Satırda ve düğmede görünen ilerleme: (düğme yazısı, uzun açıklama, oran).
pub fn describe(step: &Step) -> (String, String, Option<f32>) {
    let part = |done: u64, total: u64| (total > 0).then(|| (done as f32 / total as f32).clamp(0.0, 1.0));
    let percent = |p: Option<f32>, other: &'static str| p.map_or_else(|| other.to_owned(), i18n::percent);
    match step {
        Step::Looking => (
            t("Bakılıyor", "Looking").into(),
            tf!("{} için uygun paket aranıyor", "Looking for a {} package", system_name()),
            None,
        ),
        Step::Downloading { done, total } => {
            let p = part(*done, *total);
            (
                percent(p, t("İndiriliyor", "Downloading")),
                tf!("İndiriliyor: {} / {}", "Downloading: {} / {}", i18n::bytes(*done), i18n::bytes(*total)),
                p,
            )
        }
        Step::Unpacking => {
            (t("Açılıyor", "Unpacking").into(), t("Paket açılıyor", "Unpacking").into(), Some(1.0))
        }
        Step::Setup => (
            t("Bekliyor", "Waiting").into(),
            t(
                "Programın kendi kurulum penceresi açıldı, oradan devam et",
                "The program's own setup window is open, continue there",
            )
            .into(),
            None,
        ),
        Step::Toolchain { done, total } => {
            let p = part(*done, *total);
            (
                percent(p, t("İndiriliyor", "Downloading")),
                t(
                    "Rust araçları indiriliyor (yalnızca ilk seferde)",
                    "Downloading the Rust tools (first time only)",
                )
                .into(),
                p,
            )
        }
        Step::ToolchainSetup => (
            t("Kuruluyor", "Setting up").into(),
            t(
                "Rust araçları kuruluyor, birkaç dakika sürebilir",
                "Setting up the Rust tools, this can take a few minutes",
            )
            .into(),
            None,
        ),
        Step::Queued => (
            t("Sırada", "Queued").into(),
            t("Önceki derlemenin bitmesi bekleniyor", "Waiting for the previous build to finish").into(),
            None,
        ),
        Step::Building { done, total, what } => {
            let p = part(u64::from(*done), u64::from(*total));
            let long = if *total == 0 {
                t("Kaynak kodu indiriliyor", "Fetching the source code").to_owned()
            } else {
                tf!("Derleniyor: {} / {}  {}", "Building: {} / {}  {}", done, total, what)
            };
            (percent(p, t("Derleniyor", "Building")), long, p)
        }
    }
}
