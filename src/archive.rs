//! İndirilen paketi açar, içindeki çalıştırılabilir dosyaları bulur.

use crate::i18n::t;
use crate::pick::{format_of, program_name, Arch, Format, Os, Target};
use crate::tf;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

fn bad(e: impl std::fmt::Display) -> String {
    tf!("Paket açılamadı: {}", "Couldn't unpack the package: {}", e)
}

/// Paketi `dest` içine açar. Arşiv değilse dosyayı program adıyla kopyalar.
pub fn unpack(file: &Path, name: &str, repo: &str, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(bad)?;
    let open = || File::open(file).map(BufReader::new).map_err(bad);
    match format_of(name) {
        Some(Format::Zip) => unzip(open()?, dest),
        Some(Format::TarGz) => untar(flate2::read::MultiGzDecoder::new(open()?), dest),
        Some(Format::TarXz) => untar(lzma_rust2::XzReader::new(open()?, true), dest),
        Some(Format::TarBz2) => untar(bzip2::read::MultiBzDecoder::new(open()?), dest),
        Some(Format::TarZst) => untar(ruzstd::decoding::StreamingDecoder::new(open()?).map_err(bad)?, dest),
        Some(Format::Gz) => {
            let mut out = File::create(dest.join(program_name(name, repo))).map_err(bad)?;
            io::copy(&mut flate2::read::MultiGzDecoder::new(open()?), &mut out).map_err(bad)?;
            Ok(())
        }
        Some(f @ (Format::Exe | Format::Bare | Format::AppImage | Format::Msi)) => {
            let ext = match f {
                Format::Exe => ".exe",
                Format::Msi => ".msi",
                Format::AppImage => ".AppImage",
                _ => "",
            };
            fs::copy(file, dest.join(program_name(name, repo) + ext)).map_err(bad)?;
            Ok(())
        }
        None => Err(bad(t("bilinmeyen dosya türü", "unknown file type"))),
    }
}

fn unzip(reader: impl Read + Seek, dest: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(reader).map_err(bad)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(bad)?;
        // Hedef klasörün dışına çıkmaya çalışan yollar (../../) atlanır.
        let Some(rel) = entry.enclosed_name() else { continue };
        let path = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(bad)?;
            continue;
        }
        if entry.is_symlink() {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(bad)?;
        }
        let mut out = File::create(&path).map_err(bad)?;
        io::copy(&mut entry, &mut out).map_err(bad)?;
    }
    Ok(())
}

fn untar(reader: impl Read, dest: &Path) -> Result<(), String> {
    let mut tar = tar::Archive::new(reader);
    tar.set_preserve_mtime(false);
    for entry in tar.entries().map_err(bad)? {
        let mut entry = entry.map_err(bad)?;
        // `unpack_in` hedef klasörün dışına yazmaz.
        match entry.unpack_in(dest) {
            Ok(_) => {}
            // Windows'ta sembolik bağ oluşturmak izin ister; program için gerekmez.
            Err(_) if entry.header().entry_type().is_symlink() => {}
            Err(e) => return Err(bad(e)),
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub path: PathBuf,
    /// Uzantısız ve platform ekinden arındırılmış ad: terminalde yazılacak komut.
    pub name: String,
    /// Kendi penceresi olan program mı, terminal aracı mı?
    pub gui: bool,
}

struct Binary {
    gui: bool,
}

/// Dosya başlığına bakarak bu bilgisayarda çalışır mı diye denetler.
/// Bir arşivde birkaç platformun programı bir arada olabiliyor.
fn inspect(path: &Path, target: Target) -> Option<Binary> {
    let mut f = File::open(path).ok()?;
    let mut head = [0u8; 64];
    f.read_exact(&mut head).ok()?;
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    match target.os {
        Os::Windows => {
            if &head[..2] != b"MZ" {
                return None;
            }
            let at = u32::from_le_bytes([head[60], head[61], head[62], head[63]]) as u64;
            f.seek(SeekFrom::Start(at)).ok()?;
            let mut pe = [0u8; 96];
            f.read_exact(&mut pe).ok()?;
            if &pe[..4] != b"PE\0\0" {
                return None;
            }
            let machine = u16_at(&pe, 4);
            let runs = match target.arch {
                Arch::X64 => matches!(machine, 0x8664 | 0x014c),
                Arch::Arm64 => matches!(machine, 0xAA64 | 0x8664 | 0x014c),
            };
            // Alt sistem 2: pencereli program, 3: konsol.
            runs.then_some(Binary { gui: u16_at(&pe, 24 + 68) == 2 })
        }
        Os::Linux => {
            if &head[..4] != b"\x7fELF" {
                return None;
            }
            let kind = u16_at(&head, 16);
            let machine = u16_at(&head, 18);
            let runs = match target.arch {
                Arch::X64 => machine == 0x3E,
                Arch::Arm64 => machine == 0xB7,
            };
            (runs && matches!(kind, 2 | 3)).then_some(Binary { gui: false })
        }
        Os::Mac => {
            let magic = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            matches!(magic, 0xFEED_FACF | 0xBEBA_FECA).then_some(Binary { gui: false })
        }
    }
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 7 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&e.path(), depth + 1, out),
            Ok(t) if t.is_file() => out.push(e.path()),
            _ => {}
        }
    }
}

/// Klasördeki programlar; ana program başta.
pub fn programs(dir: &Path, repo: &str, target: Target) -> Vec<Program> {
    let mut files = Vec::new();
    walk(dir, 0, &mut files);
    let mut found: Vec<(i64, Program)> = Vec::new();
    for path in files {
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let lower = file.to_lowercase();
        let appimage = lower.ends_with(".appimage");
        match target.os {
            Os::Windows if !lower.ends_with(".exe") => continue,
            Os::Linux if lower.ends_with(".so") || lower.contains(".so.") => continue,
            Os::Mac if lower.ends_with(".dylib") => continue,
            _ => {}
        }
        if ["unins", "vc_redist", "vcredist", "crashpad", "build-script", "elevate"]
            .iter()
            .any(|s| lower.contains(s))
        {
            continue;
        }
        let Some(info) = inspect(&path, target) else { continue };
        let name = program_name(&file, repo);
        let r = repo.to_lowercase();
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        // Depo adıyla aynı olan önce, sonra ona benzeyen, sonra en büyük dosya.
        let rank = if name == r {
            3
        } else if name.starts_with(&r) || r.starts_with(&name) {
            2
        } else if name.contains(&r) || r.contains(&name) {
            1
        } else {
            0
        };
        found.push((
            rank * (1 << 40) + size.min(1 << 39) as i64,
            Program { path, name, gui: info.gui || appimage },
        ));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    // Aynı adlı ikinci kopyalar (farklı mimariler) elenir.
    let mut out: Vec<Program> = Vec::new();
    for (_, p) in found {
        if !out.iter().any(|q| q.name == p.name) {
            out.push(p);
        }
    }
    out
}

/// Adında "setup" geçmeyen kurulum sihirbazlarını içindeki imzadan tanır.
pub fn is_setup_program(path: &Path) -> bool {
    let Ok(f) = File::open(path) else { return false };
    let mut data = Vec::new();
    if f.take(6 * 1024 * 1024).read_to_end(&mut data).is_err() {
        return false;
    }
    let marks: [&[u8]; 4] = [b"NullsoftInst", b"Inno Setup Setup Data", b"JR.Inno.Setup", b".wixburn"];
    marks.iter().any(|m| data.windows(m.len()).any(|w| w == *m))
}

#[cfg(unix)]
pub fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
}
#[cfg(not(unix))]
pub fn make_executable(_path: &Path) {}

pub fn dir_size(dir: &Path) -> u64 {
    let mut files = Vec::new();
    walk(dir, 0, &mut files);
    files.iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rustalog-arsiv-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn zip_cannot_escape() {
        let d = temp("zip");
        let file = d.join("a.zip");
        let mut z = zip::ZipWriter::new(File::create(&file).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("ic/dosya.txt", o).unwrap();
        z.write_all(b"tamam").unwrap();
        z.start_file("../kacak.txt", o).unwrap();
        z.write_all(b"olmaz").unwrap();
        z.finish().unwrap();
        unpack(&file, "a.zip", "a", &d.join("cikti")).unwrap();
        assert_eq!(fs::read(d.join("cikti/ic/dosya.txt")).unwrap(), b"tamam");
        assert!(!d.join("kacak.txt").exists());
        let _ = fs::remove_dir_all(d);
    }

    fn pe(machine: u16, subsystem: u16) -> Vec<u8> {
        let mut b = vec![0u8; 256];
        b[..2].copy_from_slice(b"MZ");
        b[60] = 64;
        b[64..68].copy_from_slice(b"PE\0\0");
        b[68..70].copy_from_slice(&machine.to_le_bytes());
        b[64 + 92..64 + 94].copy_from_slice(&subsystem.to_le_bytes());
        b
    }

    #[test]
    fn finds_programs_for_this_machine() {
        let d = temp("exe");
        fs::create_dir_all(d.join("arm")).unwrap();
        fs::write(d.join("arm/yazi.exe"), pe(0xAA64, 3)).unwrap();
        fs::write(d.join("yazi.exe"), pe(0x8664, 3)).unwrap();
        fs::write(d.join("ya.exe"), pe(0x8664, 3)).unwrap();
        fs::write(d.join("pencere.exe"), pe(0x8664, 2)).unwrap();
        fs::write(d.join("unins000.exe"), pe(0x8664, 2)).unwrap();
        fs::write(d.join("benioku.exe"), b"metin").unwrap();
        let t = Target { os: Os::Windows, arch: Arch::X64 };
        let p = programs(&d, "yazi", t);
        let names: Vec<_> = p.iter().map(|p| (p.name.as_str(), p.gui)).collect();
        assert_eq!(names, [("yazi", false), ("ya", false), ("pencere", true)]);
        assert_eq!(p[0].path, d.join("yazi.exe"));
        let _ = fs::remove_dir_all(d);
    }
}
