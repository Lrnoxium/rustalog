//! Bir sürümün dosyaları arasından bu bilgisayara uyanı seçer.
//!
//! Dosya adlarının ortak bir kuralı yok; ad parçalara ayrılıp işletim sistemi,
//! işlemci ve biçim ipuçlarına puan verilir.

use crate::github::{Asset, Release};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    Mac,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub os: Os,
    pub arch: Arch,
}

impl Target {
    pub fn current() -> Self {
        Target {
            os: if cfg!(windows) {
                Os::Windows
            } else if cfg!(target_os = "macos") {
                Os::Mac
            } else {
                Os::Linux
            },
            arch: if cfg!(target_arch = "aarch64") { Arch::Arm64 } else { Arch::X64 },
        }
    }
}

const REJECT_EXT: &[&str] = &[
    "sha256",
    "sha256sum",
    "sha512",
    "sha512sum",
    "sha1",
    "md5",
    "b3",
    "sig",
    "asc",
    "minisig",
    "pem",
    "crt",
    "cert",
    "sigstore",
    "sbom",
    "json",
    "jsonl",
    "txt",
    "md",
    "yml",
    "yaml",
    "xml",
    "toml",
    "deb",
    "rpm",
    "apk",
    "aab",
    "ipa",
    "dmg",
    "pkg",
    "pdb",
    "dsym",
    "whl",
    "gem",
    "vsix",
    "nupkg",
    "msix",
    "msixbundle",
    "appx",
    "blockmap",
    "zsync",
    "flatpak",
    "snap",
    "js",
    "wasm",
    "d",
    "sh",
    "ps1",
    "rb",
    "html",
    "pdf",
    "so",
    "dll",
    "dylib",
    "a",
    "lib",
    "crx",
    "xpi",
    "iso",
    "img",
    "bin",
    "elf",
    "uf2",
    "hex",
    "7z",
    "rar",
];

const REJECT_WORD: &[&str] = &[
    "source",
    "sources",
    "src",
    "symbols",
    "debug",
    "dbg",
    "dbgsym",
    "debuginfo",
    "pdbs",
    "completions",
    "manpages",
    "man",
    "docs",
    "android",
    "wasm",
    "wasm32",
    "wasi",
    "ios",
    "freebsd",
    "netbsd",
    "openbsd",
    "dragonfly",
    "illumos",
    "solaris",
    "vendor",
    "vendored",
    "checksums",
    "checksum",
    "sbom",
    "riscv64",
    "riscv64gc",
    "ppc64",
    "ppc64le",
    "powerpc",
    "powerpc64",
    "powerpc64le",
    "s390x",
    "loongarch64",
    "mips",
    "mipsel",
    "mips64",
    "mips64el",
    "sparc64",
    "ohos",
    "uefi",
    "docker",
];

/// Dosyanın ne olduğunu değiştirmeyen kelimeler.
const KNOWN_WORD: &[&str] = &[
    "windows",
    "win",
    "linux",
    "darwin",
    "macos",
    "mac",
    "osx",
    "apple",
    "pc",
    "unknown",
    "msvc",
    "gnu",
    "musl",
    "amd",
    "arm",
    "aarch",
    "universal",
    "zip",
    "tar",
    "gz",
    "tgz",
    "xz",
    "zst",
    "bz",
    "exe",
    "msi",
    "appimage",
    "setup",
    "installer",
    "install",
    "portable",
    "release",
    "stable",
    "static",
    "gui",
    "cli",
    "app",
    "bin",
    "en",
    "us",
    "gnueabihf",
    "musleabihf",
    "ubuntu",
    "debian",
];

/// "x86_64" tek parça kalsın diye önce "x64" yapılır, sonra harf/rakam olmayan her yerden bölünür.
fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .replace("x86_64", "x64")
        .replace("x86-64", "x64")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Zip,
    TarGz,
    TarXz,
    TarZst,
    TarBz2,
    /// Tek dosyanın sıkıştırılmışı (`rust-analyzer-….gz`).
    Gz,
    Exe,
    Msi,
    AppImage,
    /// Uzantısız Linux/macOS programı.
    Bare,
}

pub fn format_of(name: &str) -> Option<Format> {
    let n = name.to_lowercase();
    let ends = |s: &[&str]| s.iter().any(|e| n.ends_with(e));
    if ends(&[".tar.gz", ".tgz"]) {
        Some(Format::TarGz)
    } else if ends(&[".tar.xz", ".txz"]) {
        Some(Format::TarXz)
    } else if ends(&[".tar.zst", ".tzst"]) {
        Some(Format::TarZst)
    } else if ends(&[".tar.bz2", ".tbz", ".tbz2"]) {
        Some(Format::TarBz2)
    } else if ends(&[".zip"]) {
        Some(Format::Zip)
    } else if ends(&[".gz"]) {
        Some(Format::Gz)
    } else if ends(&[".exe"]) {
        Some(Format::Exe)
    } else if ends(&[".msi"]) {
        Some(Format::Msi)
    } else if ends(&[".appimage"]) {
        Some(Format::AppImage)
    } else {
        // Son noktadan sonrası sürüm numarası ya da platform adıysa uzantı değildir.
        match n.rsplit_once('.') {
            None => Some(Format::Bare),
            Some((_, ext)) if REJECT_EXT.contains(&ext) => None,
            Some((_, ext)) if ext.starts_with(|c: char| c.is_ascii_digit()) => Some(Format::Bare),
            Some((_, ext)) if ext.contains(['-', '_']) => Some(Format::Bare),
            Some(_) => None,
        }
    }
}

pub fn is_setup_name(name: &str) -> bool {
    words(name).iter().any(|w| matches!(w.as_str(), "setup" | "installer" | "install" | "nsis"))
}

/// Uygun değilse `None`, uygunsa ne kadar uygun olduğu.
pub fn score(name: &str, repo: &str, target: Target) -> Option<i32> {
    let format = format_of(name)?;
    let lower = name.to_lowercase();
    // Tauri'nin kendi güncelleyicisi için ürettikleri ve Arch Linux paketleri.
    if [".pkg.tar.zst", ".pkg.tar.xz", ".nsis.zip", ".msi.zip", ".app.tar.gz", ".appimage.tar.gz"]
        .iter()
        .any(|e| lower.ends_with(e))
    {
        return None;
    }
    let w = words(name);
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    let repo_words = words(repo);
    if w.iter().any(|x| REJECT_WORD.contains(&x.as_str()) && !repo_words.contains(x)) {
        return None;
    }

    // --- işletim sistemi
    let is_win = has(&["windows", "win", "win64", "win32", "winx64", "msvc"])
        || matches!(format, Format::Exe | Format::Msi)
        || lower.contains("windows");
    let is_mac =
        has(&["darwin", "macos", "mac", "osx", "apple", "macosx", "universal2"]) || lower.contains("macos");
    let is_linux = has(&["linux", "linux64", "musl", "ubuntu", "debian", "appimage", "musleabihf"])
        || matches!(format, Format::AppImage)
        || lower.contains("linux");
    let mut points = 0;
    if is_win || is_mac || is_linux {
        // "win" içeren "darwin" gibi durumlarda parça eşleşmesi belirleyicidir.
        let fits = match target.os {
            Os::Windows => is_win && !is_mac && !is_linux,
            Os::Mac => is_mac,
            Os::Linux => is_linux && !is_mac,
        };
        if !fits {
            return None;
        }
        points += 100;
    } else if matches!(format, Format::Bare | Format::Gz) {
        return None;
    }

    // --- işlemci
    let x64 = has(&["x64", "amd64", "win64", "linux64", "winx64", "64bit", "64"]);
    let arm64 = has(&["aarch64", "arm64", "armv8", "arm64ec"]);
    let arm32 =
        has(&["arm", "armv7", "armv7l", "armv6", "armv6l", "armv5te", "armhf", "armv7hf", "thumbv7neon"]);
    let x86 = has(&["i686", "i586", "i386", "x86", "32bit", "ia32", "x32"]) || (has(&["win32"]) && !x64);
    points += match target.arch {
        Arch::X64 if x64 => 40,
        Arch::X64 if arm64 || arm32 => return None,
        Arch::X64 if x86 => {
            if target.os == Os::Windows {
                5
            } else {
                return None;
            }
        }
        Arch::X64 => 20,
        Arch::Arm64 if arm64 => 40,
        Arch::Arm64 if target.os != Os::Linux && (x64 || x86) => 5,
        Arch::Arm64 if x64 || x86 || arm32 => return None,
        Arch::Arm64 => 10,
    };

    // --- biçim
    let setup = is_setup_name(name);
    points += match (target.os, format) {
        (_, Format::AppImage) if target.os != Os::Linux => return None,
        (_, Format::Exe | Format::Msi) if target.os != Os::Windows => return None,
        (Os::Windows, Format::Bare | Format::Gz) => return None,
        (Os::Windows, Format::Zip) => 30,
        (_, Format::Zip) => 27,
        (Os::Windows, Format::Exe) if setup => 13,
        (Os::Windows, Format::Exe) => 24,
        (_, Format::Msi) => 14,
        (_, Format::TarGz) => 29,
        (_, Format::TarXz | Format::TarZst | Format::TarBz2) => 26,
        (_, Format::Gz) => 22,
        (_, Format::AppImage) => 20,
        (_, Format::Bare) => 23,
        (_, Format::Exe) => return None,
    };

    // --- küçük ipuçları
    if has(&["portable"]) {
        points += 6;
    }
    match target.os {
        Os::Windows if has(&["msvc"]) => points += 3,
        Os::Windows if has(&["gnu"]) => points += 1,
        // Musl paketleri dağıtımdan bağımsız çalışır.
        Os::Linux if has(&["musl"]) => points += 3,
        _ => {}
    }
    if has(&["baseline", "unsigned", "minimal", "slim", "lite", "nodefault", "sm", "nightly", "server"]) {
        points -= 3;
    }
    if has(&["avx2", "avx512", "v3", "v4", "cuda", "cuda12", "rocm", "profile", "profiling", "test", "tests"])
    {
        points -= 8;
    }
    // Belirli bir dağıtım için derlenmiş arşivler başka sistemde çalışmayabilir.
    if format != Format::AppImage
        && ["ubuntu", "debian", "fedora", "centos", "suse"].iter().any(|d| lower.contains(d))
    {
        points -= 12;
    }
    if has(&["gui"]) {
        points += 2;
    }
    // Depo adında ve bilinen terimlerde geçmeyen her kelime, dosyanın yan bir ürün
    // olduğuna işarettir: "zed-remote-server", "krokiet_skia_vulkan"…
    let extra = w
        .iter()
        .filter(|x| !x.contains(|c: char| c.is_ascii_digit()) && x.len() > 1)
        .filter(|x| !KNOWN_WORD.contains(&x.as_str()) && !repo.to_lowercase().contains(x.as_str()))
        .count();
    points -= 4 * extra.min(5) as i32;
    let key = |s: &str| s.to_lowercase().replace(['-', '_', '.', ' '], "");
    let (n, r) = (key(name), key(repo));
    if n.starts_with(&r) {
        points += 6;
    } else if n.contains(&r) {
        points += 4;
    }
    Some(points)
}

/// Bir sürümdeki uygun dosyalar, en uygunu başta.
pub fn rank<'a>(assets: &'a [Asset], repo: &str, target: Target) -> Vec<&'a Asset> {
    let mut list: Vec<(i32, &Asset)> =
        assets.iter().filter_map(|a| Some((score(&a.name, repo, target)?, a))).collect();
    list.sort_by(|a, b| {
        b.0.cmp(&a.0).then(a.1.name.len().cmp(&b.1.name.len())).then(a.1.name.cmp(&b.1.name))
    });
    list.into_iter().map(|(_, a)| a).collect()
}

/// Uygun paketi olan en yeni sürüm. Önce kararlı sürümlere, sonra ön sürümlere bakar.
pub fn choose<'a>(
    releases: &'a [Release],
    repo: &str,
    target: Target,
) -> Option<(&'a Release, Vec<&'a Asset>)> {
    for pre in [false, true] {
        for r in releases.iter().filter(|r| r.prerelease == pre) {
            let assets = rank(&r.assets, repo, target);
            if !assets.is_empty() {
                return Some((r, assets));
            }
        }
    }
    None
}

/// "miniserve-0.35.0-x86_64-pc-windows-msvc.exe" -> "miniserve"
pub fn program_name(file: &str, repo: &str) -> String {
    let lower = file.to_lowercase();
    let stem = lower
        .trim_end_matches(".gz")
        .trim_end_matches(".exe")
        .trim_end_matches(".appimage")
        .replace("x86_64", "x64")
        .replace("x86-64", "x64");
    let platform = |w: &str| {
        matches!(
            w,
            "windows"
                | "win"
                | "win64"
                | "win32"
                | "winx64"
                | "linux"
                | "linux64"
                | "darwin"
                | "macos"
                | "mac"
                | "osx"
                | "apple"
                | "x64"
                | "amd64"
                | "aarch64"
                | "arm64"
                | "i686"
                | "x86"
                | "pc"
                | "unknown"
                | "msvc"
                | "gnu"
                | "musl"
                | "portable"
                | "universal"
        )
    };
    let version = |w: &str| {
        let w = w.strip_prefix('v').unwrap_or(w);
        !w.is_empty() && w.chars().all(|c| c.is_ascii_digit())
    };
    let mut out = String::new();
    let mut word = String::new();
    let mut sep = String::new();
    // Sondaki ayraç döngünün son kelimeyi de işlemesini sağlar.
    for c in stem.chars().chain(std::iter::once('-')) {
        if c.is_ascii_alphanumeric() {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            if platform(&word) || version(&word) {
                if !out.is_empty() {
                    break;
                }
            } else {
                if !out.is_empty() {
                    // Ad terminal komutu olacak; yalnızca zararsız ayraçlar kalır.
                    let safe = sep.chars().all(|c| "-_.+".contains(c));
                    out.push_str(if safe { &sep } else { "-" });
                }
                out.push_str(&word);
            }
            word.clear();
            sep.clear();
        }
        sep.push(c);
    }
    if out.is_empty() {
        repo.to_lowercase()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: Target = Target { os: Os::Windows, arch: Arch::X64 };
    const LINUX: Target = Target { os: Os::Linux, arch: Arch::X64 };

    fn best(repo: &str, target: Target, names: &[&str]) -> Option<String> {
        let assets: Vec<Asset> = names
            .iter()
            .map(|n| Asset { name: (*n).into(), size: 1, url: String::new(), digest: None })
            .collect();
        rank(&assets, repo, target).first().map(|a| a.name.clone())
    }

    #[test]
    fn common_triples() {
        let names = [
            "ripgrep-16.0.0-aarch64-apple-darwin.tar.gz",
            "ripgrep-16.0.0-aarch64-pc-windows-msvc.zip",
            "ripgrep-16.0.0-aarch64-unknown-linux-gnu.tar.gz",
            "ripgrep-16.0.0-armv7-unknown-linux-musleabihf.tar.gz",
            "ripgrep-16.0.0-i686-pc-windows-msvc.zip",
            "ripgrep-16.0.0-x86_64-apple-darwin.tar.gz",
            "ripgrep-16.0.0-x86_64-pc-windows-gnu.zip",
            "ripgrep-16.0.0-x86_64-pc-windows-msvc.zip",
            "ripgrep-16.0.0-x86_64-pc-windows-msvc.zip.sha256",
            "ripgrep-16.0.0-x86_64-unknown-linux-musl.tar.gz",
            "ripgrep_16.0.0-1_amd64.deb",
        ];
        assert_eq!(best("ripgrep", WIN, &names).unwrap(), "ripgrep-16.0.0-x86_64-pc-windows-msvc.zip");
        assert_eq!(
            best("ripgrep", LINUX, &names).unwrap(),
            "ripgrep-16.0.0-x86_64-unknown-linux-musl.tar.gz"
        );
        let mac = Target { os: Os::Mac, arch: Arch::Arm64 };
        assert_eq!(best("ripgrep", mac, &names).unwrap(), "ripgrep-16.0.0-aarch64-apple-darwin.tar.gz");
        let woa = Target { os: Os::Windows, arch: Arch::Arm64 };
        assert_eq!(best("ripgrep", woa, &names).unwrap(), "ripgrep-16.0.0-aarch64-pc-windows-msvc.zip");
    }

    #[test]
    fn darwin_is_not_windows() {
        assert_eq!(
            best("gping", WIN, &["gping-Darwin-x86_64.tar.gz", "gping-Linux-musl-x86_64.tar.gz"]),
            None
        );
        assert_eq!(best("x", WIN, &["x-darwin.zip"]), None);
    }

    #[test]
    fn portable_beats_installer() {
        assert_eq!(
            best(
                "alacritty",
                WIN,
                &[
                    "Alacritty-v0.17.0-installer.msi",
                    "Alacritty-v0.17.0-portable.exe",
                    "Alacritty-v0.17.0.dmg"
                ]
            )
            .unwrap(),
            "Alacritty-v0.17.0-portable.exe"
        );
        assert_eq!(
            best("lapce", WIN, &["Lapce-windows.msi", "Lapce-windows-portable.zip", "Lapce-macos.dmg"])
                .unwrap(),
            "Lapce-windows-portable.zip"
        );
        // Yalnızca kurulum sihirbazı varsa o da kabul.
        assert_eq!(
            best(
                "app",
                WIN,
                &[
                    "App_1.0.0_x64-setup.exe",
                    "App_1.0.0_x64_en-US.msi.zip",
                    "App_1.0.0_amd64.deb",
                    "latest.json"
                ]
            )
            .unwrap(),
            "App_1.0.0_x64-setup.exe"
        );
    }

    #[test]
    fn no_platform_in_name() {
        assert_eq!(best("broot", WIN, &["broot_1.63.0.zip"]).unwrap(), "broot_1.63.0.zip");
        assert_eq!(
            best("oha", LINUX, &["oha-linux-amd64", "oha-macos-amd64", "oha-windows-amd64.exe"]).unwrap(),
            "oha-linux-amd64"
        );
        assert_eq!(best("lib", WIN, &["lib-1.0.0-src.tar.gz", "checksums.txt"]), None);
    }

    #[test]
    fn program_names() {
        for (file, repo, want) in [
            ("miniserve-0.35.0-x86_64-pc-windows-msvc.exe", "miniserve", "miniserve"),
            ("oha-windows-amd64.exe", "oha", "oha"),
            ("Alacritty-v0.17.0-portable.exe", "alacritty", "alacritty"),
            ("windows_czkawka_gui.exe", "czkawka", "czkawka_gui"),
            ("rust-analyzer-x86_64-unknown-linux-gnu.gz", "rust-analyzer", "rust-analyzer"),
            ("cargo-binstall.exe", "cargo-binstall", "cargo-binstall"),
            ("x86_64.exe", "Tool", "tool"),
            ("kotu & calc.exe", "kotu", "kotu-calc"),
        ] {
            assert_eq!(program_name(file, repo), want, "{file}");
        }
    }

    /// GitHub'dan alınmış gerçek sürüm listeleri: her sistemde doğru dosya seçilmeli.
    #[test]
    fn real_release_lists() {
        let data = include_str!("../tests/veri/surum-listeleri.txt");
        for block in data.split("# ").filter(|b| !b.is_empty()) {
            let mut lines = block.lines();
            let head: Vec<&str> = lines.next().unwrap().split(' ').collect();
            let names: Vec<&str> = lines.collect();
            // "yok": o sistem için kurulabilecek dosya yayımlanmamış.
            let want = |h: &str| (h != "yok").then(|| h.to_owned());
            assert_eq!(best(head[0], WIN, &names), want(head[1]));
            assert_eq!(best(head[0], LINUX, &names), want(head[2]));
        }
    }

    /// Scoop deposundan alınmış gerçek dosya adları: hepsi seçilebilir olmalı.
    #[test]
    fn real_windows_names() {
        for line in include_str!("../tests/veri/windows-paketleri.txt").lines() {
            let (repo, name) = line.split_once(' ').unwrap();
            assert!(score(name, repo, WIN).is_some(), "{repo}: {name}");
            assert!(score(name, repo, LINUX).is_none() || !name.contains("indows"), "{repo}: {name}");
        }
    }
}
