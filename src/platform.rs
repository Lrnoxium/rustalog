//! İşletim sistemine özgü işler: PATH, kısayollar, programı ya da terminali açmak.

use crate::store::Home;
use std::io;
use std::path::Path;

pub use imp::*;

/// Terminal komutunu (`bin` klasöründe) programa bağlar.
/// Aynı adda, başka bir programa ait komut varsa dokunmaz, `false` döner.
pub fn link_command(home: &Home, full_name: &str, name: &str, program: &Path) -> io::Result<bool> {
    let link = command_path(home, name);
    if link.symlink_metadata().is_ok() && !belongs_to(home, &link, full_name) {
        return Ok(false);
    }
    std::fs::create_dir_all(home.bin())?;
    write_command(home, &link, program)?;
    Ok(true)
}

pub fn unlink_command(home: &Home, full_name: &str, name: &str) {
    let link = command_path(home, name);
    if belongs_to(home, &link, full_name) {
        let _ = std::fs::remove_file(link);
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Command;
    use windows::core::{w, Interface, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{
        IShellLinkW, ShellExecuteExW, ShellLink, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
        SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, SendMessageTimeoutW, HWND_BROADCAST, MB_ICONERROR, SMTO_ABORTIFHUNG, SW_SHOWNORMAL,
        WM_SETTINGCHANGE,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

    fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain(Some(0)).collect()
    }

    pub fn hide_console(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    pub fn command_path(home: &Home, name: &str) -> PathBuf {
        home.bin().join(format!("{name}.cmd"))
    }

    pub fn belongs_to(_home: &Home, link: &Path, full_name: &str) -> bool {
        let app = format!("\\apps\\{}\\", crate::store::slug(full_name));
        std::fs::read_to_string(link).is_ok_and(|text| text.contains(&app))
    }

    /// Yol `%~dp0` ile göreli yazılır: kullanıcı adında Türkçe harf olsa da cmd bozmaz.
    pub fn write_command(home: &Home, link: &Path, program: &Path) -> io::Result<()> {
        let rel = program.strip_prefix(&home.0).unwrap_or(program);
        let text = format!(
            "@\"%~dp0..\\{}\" %*\r\n",
            rel.display().to_string().replace('/', "\\").replace('%', "%%")
        );
        std::fs::write(link, text)
    }

    /// `bin` klasörünü kullanıcının PATH değişkenine ekler ya da çıkarır.
    pub fn set_path(home: &Home, add: bool) -> io::Result<()> {
        use winreg::enums::{RegType, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
        let bin = home.bin().display().to_string();
        let env = winreg::RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)?;
        // Değerin türü (REG_EXPAND_SZ) korunmalı; yoksa %USERPROFILE% gibi parçalar çalışmaz olur.
        let (old, kind) = match env.get_raw_value("Path") {
            Ok(v) => {
                let units: Vec<u16> =
                    v.bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                let text = String::from_utf16(&units)
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "PATH"))?;
                (text.trim_end_matches('\0').to_owned(), v.vtype)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (String::new(), RegType::REG_EXPAND_SZ),
            Err(e) => return Err(e),
        };
        let same = |p: &str| p.trim_end_matches('\\').eq_ignore_ascii_case(bin.trim_end_matches('\\'));
        let present = old.split(';').any(same);
        if present == add {
            return Ok(());
        }
        let new = if add {
            let sep = if old.is_empty() || old.ends_with(';') { "" } else { ";" };
            format!("{old}{sep}{bin}")
        } else {
            old.split(';').filter(|p| !same(p)).collect::<Vec<_>>().join(";")
        };
        let bytes: Vec<u8> = wide(&new).into_iter().flat_map(u16::to_le_bytes).collect();
        env.set_raw_value("Path", &winreg::RegValue { bytes: bytes.into(), vtype: kind })?;
        // Yeni açılan terminaller değişikliği görsün.
        unsafe {
            let name = w!("Environment");
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(name.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                2000,
                None,
            );
        }
        Ok(())
    }

    pub const PATH_IS_AUTOMATIC: bool = true;

    fn shortcut_path(title: &str) -> Option<PathBuf> {
        let base = PathBuf::from(std::env::var_os("APPDATA")?);
        Some(base.join(r"Microsoft\Windows\Start Menu\Programs\Rustalog").join(format!("{title}.lnk")))
    }

    /// Pencereli programlar için Başlat menüsü kısayolu.
    pub fn add_shortcut(title: &str, program: &Path) -> io::Result<()> {
        let Some(path) = shortcut_path(title) else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let target = wide(program);
        let dir = wide(program.parent().unwrap_or(program));
        let file = wide(&path);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(PCWSTR(target.as_ptr()))?;
            link.SetWorkingDirectory(PCWSTR(dir.as_ptr()))?;
            link.cast::<IPersistFile>()?.Save(PCWSTR(file.as_ptr()), true)?;
        }
        Ok(())
    }

    /// "Nalbur" adlı eski sürümün Başlat menüsü klasörü.
    pub fn remove_old_shortcuts() {
        if let Some(base) = std::env::var_os("APPDATA") {
            let dir = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Nalbur");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    pub fn remove_shortcut(title: &str) {
        if let Some(p) = shortcut_path(title) {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Kurulum sihirbazını açar ve kapanmasını bekler. Yönetici onayını Windows kendisi sorar.
    pub fn run_setup(file: &Path) -> io::Result<u32> {
        let msi = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi"));
        let (exe, args) = if msi {
            (wide("msiexec.exe"), wide(format!("/i \"{}\"", file.display())))
        } else {
            (wide(file), wide(""))
        };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut info = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOCLOSEPROCESS,
                hwnd: HWND::default(),
                lpFile: PCWSTR(exe.as_ptr()),
                lpParameters: PCWSTR(args.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            ShellExecuteExW(&mut info)?;
            if info.hProcess.is_invalid() {
                return Ok(0);
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 0;
            let result = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
            result?;
            Ok(code)
        }
    }

    /// Başlat menüsündeki kısayollar (kullanıcının ve herkesin).
    pub fn start_menu_links() -> Vec<PathBuf> {
        fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = e.path();
                if path.is_dir() && depth < 4 {
                    walk(&path, depth + 1, out);
                } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                    out.push(path);
                }
            }
        }
        let mut out = Vec::new();
        for var in ["APPDATA", "ProgramData"] {
            if let Some(base) = std::env::var_os(var) {
                walk(&PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"), 0, &mut out);
            }
        }
        out
    }

    pub fn open_program(program: &Path) -> io::Result<()> {
        if program.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            return Command::new("explorer.exe").arg(program).spawn().map(drop);
        }
        Command::new(program).current_dir(program.parent().unwrap_or(program)).spawn().map(drop)
    }

    /// Terminal aracını, yardımı ekranda olacak şekilde yeni bir terminalde açar.
    pub fn open_terminal(home: &Home, command: &str) -> io::Result<()> {
        let path = std::env::var("PATH").unwrap_or_default();
        let mut cmd = Command::new("cmd.exe");
        cmd.raw_arg(format!("/K \"title {command} & {command} --help\""))
            .env("PATH", format!("{};{path}", home.bin().display()))
            .creation_flags(CREATE_NEW_CONSOLE);
        if let Some(user) = std::env::var_os("USERPROFILE") {
            cmd.current_dir(user);
        }
        cmd.spawn().map(drop)
    }

    /// Adresi varsayılan tarayıcıda açar. Yalnızca https: kabuk her şeyi çalıştırabilir.
    pub fn open_url(url: &str) -> io::Result<()> {
        if !url.starts_with("https://") {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let file = wide(url);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut info = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
                lpFile: PCWSTR(file.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            ShellExecuteExW(&mut info)?;
        }
        Ok(())
    }

    pub fn open_folder(dir: &Path) {
        let _ = Command::new("explorer.exe").arg(dir).spawn();
    }

    /// Pencere hiç açılamadığında gösterilen ileti.
    pub fn fatal(text: &str) {
        let text = wide(text);
        unsafe {
            MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Rustalog"), MB_ICONERROR);
        }
    }

    pub fn open_system_uninstall() {
        let _ = Command::new("explorer.exe").arg("ms-settings:appsfeatures").spawn();
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    pub fn hide_console(_cmd: &mut Command) {}

    pub fn command_path(home: &Home, name: &str) -> PathBuf {
        home.bin().join(name)
    }

    pub fn belongs_to(home: &Home, link: &Path, full_name: &str) -> bool {
        std::fs::read_link(link).is_ok_and(|to| to.starts_with(home.app_dir(full_name)))
    }

    pub fn write_command(_home: &Home, link: &Path, program: &Path) -> io::Result<()> {
        let _ = std::fs::remove_file(link);
        std::os::unix::fs::symlink(program, link)
    }

    pub fn set_path(_home: &Home, _add: bool) -> io::Result<()> {
        Ok(())
    }

    pub const PATH_IS_AUTOMATIC: bool = false;

    fn shortcut_path(title: &str) -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(home.join(".local/share/applications").join(format!("rustalog-{title}.desktop")))
    }

    pub fn add_shortcut(title: &str, program: &Path) -> io::Result<()> {
        let Some(path) = shortcut_path(title) else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            path,
            format!(
                "[Desktop Entry]\nType=Application\nName={title}\nExec=\"{}\"\nTerminal=false\nCategories=Utility;\n",
                program.display()
            ),
        )
    }

    pub fn remove_shortcut(title: &str) {
        if let Some(p) = shortcut_path(title) {
            let _ = std::fs::remove_file(p);
        }
    }

    pub fn run_setup(_file: &Path) -> io::Result<u32> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn start_menu_links() -> Vec<PathBuf> {
        Vec::new()
    }

    pub fn open_program(program: &Path) -> io::Result<()> {
        Command::new(program).stdin(Stdio::null()).spawn().map(drop)
    }

    pub fn open_terminal(home: &Home, command: &str) -> io::Result<()> {
        let program = command_path(home, command);
        let script = "\"$0\" --help; exec \"${SHELL:-sh}\"";
        let program = program.to_string_lossy().into_owned();
        let attempts: [(&str, &[&str]); 5] = [
            ("x-terminal-emulator", &["-e"]),
            ("gnome-terminal", &["--"]),
            ("konsole", &["-e"]),
            ("xfce4-terminal", &["-x"]),
            ("xterm", &["-e"]),
        ];
        let mut last = io::Error::from(io::ErrorKind::NotFound);
        for (terminal, args) in attempts {
            match Command::new(terminal).args(args).args(["sh", "-c", script, &program]).spawn() {
                Ok(_) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    pub fn open_url(url: &str) -> io::Result<()> {
        if !url.starts_with("https://") {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let status = Command::new(opener).arg(url).stdin(Stdio::null()).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }

    pub fn open_folder(dir: &Path) {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = Command::new(opener).arg(dir).spawn();
    }

    pub fn open_system_uninstall() {}

    pub fn fatal(text: &str) {
        eprintln!("{text}");
    }
}
