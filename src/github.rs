//! GitHub ile konuşan tek yer.
//!
//! Arama ve sürüm listesi için resmî API, güncelleme denetimi ve indirme için
//! `github.com` kullanılır; ikincisi saatlik API kotasından yemez.

use crate::i18n::t;
use crate::tf;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::ResponseExt;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Repo {
    pub full_name: String,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub stars: u64,
    pub avatar: String,
    pub url: String,
    pub license: Option<String>,
    pub pushed_at: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub url: String,
    /// GitHub'ın kendi hesapladığı "sha256:..." özeti.
    pub digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NetError {
    /// Kota doldu; şu kadar saniye sonra açılacak.
    RateLimited(u64),
    Offline,
    NotFound,
    Cancelled,
    Other(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::RateLimited(s) if *s < 90 => f.write_str(&tf!(
                "GitHub'ın istek sınırına ulaşıldı. {} saniye sonra yeniden denenebilir.",
                "GitHub's request limit was reached. Try again in {} seconds.",
                s
            )),
            NetError::RateLimited(s) => f.write_str(&tf!(
                "GitHub'ın saatlik istek sınırına ulaşıldı. {} dakika sonra yeniden denenebilir.",
                "GitHub's hourly request limit was reached. Try again in {} minutes.",
                s.div_ceil(60)
            )),
            NetError::Offline => f.write_str(t(
                "GitHub'a ulaşılamıyor. İnternet bağlantısını denetle.",
                "Can't reach GitHub. Check your internet connection.",
            )),
            NetError::NotFound => f.write_str(t("GitHub'da bulunamadı.", "Not found on GitHub.")),
            NetError::Cancelled => f.write_str(t("Vazgeçildi.", "Cancelled.")),
            NetError::Other(m) => f.write_str(m),
        }
    }
}

/// Adresler ortam değişkeniyle değiştirilebilir (testler ve GitHub Enterprise için).
fn host(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.to_owned())
}
pub fn api() -> String {
    host("RUSTALOG_API", "https://api.github.com")
}
pub fn web() -> String {
    host("RUSTALOG_WEB", "https://github.com")
}
pub fn raw() -> String {
    host("RUSTALOG_RAW", "https://raw.githubusercontent.com")
}
pub fn rustup() -> String {
    host("RUSTALOG_RUSTUP", "https://static.rust-lang.org/rustup/dist")
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // aws-lc-rs C derleyicisi ister; ring ile her yerde sorunsuz derlenir.
        #[allow(deprecated)]
        let crypto = rustls::crypto::ring::default_provider();
        let tls = TlsConfig::builder()
            // İşletim sisteminin sertifikaları: okul ve iş ağlarında da çalışır.
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(crypto))
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(concat!(
                "rustalog/",
                env!("CARGO_PKG_VERSION"),
                " (+",
                env!("CARGO_PKG_REPOSITORY"),
                ")"
            ))
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(Duration::from_secs(45)))
            .build()
            .into()
    })
}

fn net_error(e: ureq::Error) -> NetError {
    match e {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => {
            NetError::Offline
        }
        ureq::Error::Io(e) => match e.kind() {
            std::io::ErrorKind::ConnectionRefused
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::NotConnected
            | std::io::ErrorKind::TimedOut => NetError::Offline,
            _ => NetError::Other(e.to_string()),
        },
        e => NetError::Other(e.to_string()),
    }
}

fn check(resp: &ureq::http::Response<ureq::Body>) -> Result<(), NetError> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(());
    }
    let header = |name: &str| -> Option<u64> { resp.headers().get(name)?.to_str().ok()?.parse().ok() };
    if (status == 403 || status == 429)
        && (header("x-ratelimit-remaining") == Some(0) || header("retry-after").is_some())
    {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let wait = header("retry-after")
            .or_else(|| header("x-ratelimit-reset").map(|r| r.saturating_sub(now)))
            .unwrap_or(60);
        return Err(NetError::RateLimited(wait.clamp(1, 3600) + 1));
    }
    match status {
        404 | 410 => Err(NetError::NotFound),
        // Var olmayan bir "repo:sahip/ad" araması 422 döner.
        422 => Err(NetError::NotFound),
        s => Err(NetError::Other(tf!(
            "GitHub beklenmeyen bir yanıt verdi ({}).",
            "GitHub returned an unexpected response ({}).",
            s
        ))),
    }
}

fn get_json<T: serde::de::DeserializeOwned>(url: &str, query: &[(&str, &str)]) -> Result<T, NetError> {
    let mut req = agent()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    for (k, v) in query {
        req = req.query(k, v);
    }
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        if !token.is_empty() {
            req = req.header("Authorization", format!("Bearer {token}"));
        }
    }
    let mut resp = req.call().map_err(net_error)?;
    check(&resp)?;
    resp.body_mut().with_config().limit(64 * 1024 * 1024).read_json().map_err(net_error)
}

// ---------------------------------------------------------------- arama

#[derive(Deserialize)]
struct SearchBody {
    total_count: u64,
    items: Vec<RawRepo>,
}
#[derive(Deserialize)]
struct RawRepo {
    full_name: String,
    name: String,
    owner: RawOwner,
    description: Option<String>,
    stargazers_count: u64,
    html_url: String,
    license: Option<RawLicense>,
    pushed_at: Option<String>,
    created_at: Option<String>,
}
#[derive(Deserialize)]
struct RawOwner {
    login: String,
    avatar_url: String,
}
#[derive(Deserialize)]
struct RawLicense {
    spdx_id: Option<String>,
}

impl From<RawRepo> for Repo {
    fn from(r: RawRepo) -> Self {
        Repo {
            full_name: r.full_name,
            name: r.name,
            owner: r.owner.login,
            description: clean(&r.description.unwrap_or_default()),
            stars: r.stargazers_count,
            avatar: r.owner.avatar_url,
            url: r.html_url,
            license: r.license.and_then(|l| l.spdx_id),
            pushed_at: r.pushed_at.unwrap_or_default(),
            created_at: r.created_at.unwrap_or_default(),
        }
    }
}

/// Açıklamalardaki emoji, `:kısa_kod:` ve fazla boşlukları temizler.
fn clean(text: &str) -> String {
    let is_code = |w: &str| {
        w.len() > 2
            && w.starts_with(':')
            && w.ends_with(':')
            && w[1..w.len() - 1].chars().all(|c| c.is_ascii_alphanumeric() || "_+-".contains(c))
    };
    text.split_whitespace()
        .filter(|w| !is_code(w))
        .map(|w| {
            w.chars()
                .filter(|&c| {
                    let c = c as u32;
                    !((0x2600..0x27C0).contains(&c)
                        || (0x1F000..0x20000).contains(&c)
                        || (0xFE00..0xFE10).contains(&c)
                        || (0x2B00..0x2C00).contains(&c)
                        || c == 0x200D)
                })
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct Page {
    pub total: u64,
    pub repos: Vec<Repo>,
}

pub const PER_PAGE: usize = 100;

/// `sort` boşsa GitHub'ın "en iyi eşleşme" sırası kullanılır.
pub fn search(query: &str, sort: &str, page: u32) -> Result<Page, NetError> {
    let page = page.to_string();
    let per_page = PER_PAGE.to_string();
    let mut params = vec![("q", query), ("per_page", &per_page), ("page", &page)];
    if !sort.is_empty() {
        params.push(("sort", sort));
        params.push(("order", "desc"));
    }
    let body: SearchBody = get_json(&format!("{}/search/repositories", api()), &params)?;
    Ok(Page { total: body.total_count, repos: body.items.into_iter().map(Repo::from).collect() })
}

/// Arama kutusuna yazılanı GitHub sorgusuna çevirir. Depo adresi de yapıştırılabilir.
pub fn query_for(text: &str) -> String {
    let text = text.trim();
    let path = text
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.")
        .trim_start_matches("github.com/");
    let mut parts = path.split('/');
    if let (Some(owner), Some(name)) = (parts.next(), parts.next()) {
        let name = name.split(['?', '#']).next().unwrap_or("").trim_end_matches(".git");
        let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if ok(owner) && ok(name) {
            return format!("repo:{owner}/{name} language:rust");
        }
    }
    format!("{text} language:rust")
}

/// Sahibin profil resmi, küçük boyda.
pub fn avatar(url: &str) -> Result<Vec<u8>, NetError> {
    let sep = if url.contains('?') { '&' } else { '?' };
    small_file(&format!("{url}{sep}s=96"), 4 * 1024 * 1024)
}

// ---------------------------------------------------------------- sürümler

pub fn releases(full_name: &str) -> Result<Vec<Release>, NetError> {
    #[derive(Deserialize)]
    struct R {
        tag_name: String,
        draft: bool,
        prerelease: bool,
        assets: Vec<A>,
    }
    #[derive(Deserialize)]
    struct A {
        name: String,
        size: u64,
        browser_download_url: String,
        digest: Option<String>,
        state: Option<String>,
    }
    let list: Vec<R> = get_json(&format!("{}/repos/{full_name}/releases", api()), &[("per_page", "15")])?;
    Ok(list
        .into_iter()
        .filter(|r| !r.draft)
        .map(|r| Release {
            tag: r.tag_name,
            prerelease: r.prerelease,
            assets: r
                .assets
                .into_iter()
                .filter(|a| a.state.as_deref().unwrap_or("uploaded") == "uploaded")
                .map(|a| Asset { name: a.name, size: a.size, url: a.browser_download_url, digest: a.digest })
                .collect(),
        })
        .collect())
}

/// Son sürümün etiketi. `github.com/…/releases/latest` yönlendirmesini izler, API kotası harcamaz.
pub fn latest_tag(full_name: &str) -> Result<Option<String>, NetError> {
    let resp = agent().head(format!("{}/{full_name}/releases/latest", web())).call().map_err(net_error)?;
    check(&resp)?;
    let path = resp.get_uri().path().to_owned();
    Ok(path.split_once("/releases/tag/").map(|(_, tag)| percent_decode(tag)))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let Some(v) = hex {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Depodaki tek bir dosyayı okur; yoksa `None`.
pub fn raw_file(full_name: &str, path: &str) -> Result<Option<String>, NetError> {
    let mut resp = agent().get(format!("{}/{full_name}/HEAD/{path}", raw())).call().map_err(net_error)?;
    match check(&resp) {
        Ok(()) => resp
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .lossy_utf8(true)
            .read_to_string()
            .map(Some)
            .map_err(net_error),
        Err(NetError::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn small_file(url: &str, limit: u64) -> Result<Vec<u8>, NetError> {
    let mut resp = agent().get(url).call().map_err(net_error)?;
    check(&resp)?;
    resp.body_mut().with_config().limit(limit).read_to_vec().map_err(net_error)
}

/// Büyük dosyayı diske indirir ve SHA-256 özetini döner.
pub fn download(
    url: &str,
    dest: &std::path::Path,
    size_hint: u64,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<String, NetError> {
    use sha2::{Digest, Sha256};
    let resp = agent()
        .get(url)
        .header("Accept", "application/octet-stream")
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(net_error)?;
    check(&resp)?;
    let total = resp.body().content_length().unwrap_or(size_hint);
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let disk =
        |e: std::io::Error| NetError::Other(tf!("Dosya yazılamadı: {}", "Couldn't write the file: {}", e));
    let mut file = std::fs::File::create(dest).map_err(disk)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut done = 0u64;
    progress(0, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(NetError::Cancelled);
        }
        let n = reader.read(&mut buf).map_err(|_| {
            NetError::Other(
                t("İndirme yarıda kesildi. Yeniden dene.", "The download was interrupted. Try again.")
                    .to_owned(),
            )
        })?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(disk)?;
        done += n as u64;
        progress(done, total.max(done));
    }
    file.flush().map_err(disk)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries() {
        assert_eq!(query_for("resim düzenleyici"), "resim düzenleyici language:rust");
        for s in [
            "BurntSushi/ripgrep",
            "https://github.com/BurntSushi/ripgrep",
            "https://github.com/BurntSushi/ripgrep/releases?page=2",
            "github.com/BurntSushi/ripgrep.git",
        ] {
            assert_eq!(query_for(s), "repo:BurntSushi/ripgrep language:rust", "{s}");
        }
        assert_eq!(query_for("a/b testing tool"), "a/b testing tool language:rust");
    }

    #[test]
    fn descriptions() {
        assert_eq!(clean("Blazing 💥 fast  terminal ⚡️"), "Blazing fast terminal");
        assert_eq!(clean(":cherry_blossom: A command-line fuzzy finder"), "A command-line fuzzy finder");
        assert_eq!(clean("std::fs & a:b"), "std::fs & a:b");
    }

    #[test]
    fn tags() {
        assert_eq!(percent_decode("gping-v1.21.0"), "gping-v1.21.0");
        assert_eq!(percent_decode("app%2Fv1%2B2"), "app/v1+2");
    }
}
