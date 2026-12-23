//! Kurulum motorunu, GitHub'ı taklit eden küçük bir sunucuyla uçtan uca dener.
//! İnternet gerektirmez.

use rustalog::github::{self, NetError};
use rustalog::install::{self, End, How, Step};
use rustalog::store::{Home, Installed, Source};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

type Routes = Arc<Mutex<HashMap<String, (u16, String, Vec<u8>)>>>;

fn serve(routes: Routes) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let routes = routes.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(stream.try_clone().unwrap());
                let mut w = stream;
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    loop {
                        let mut h = String::new();
                        if r.read_line(&mut h).unwrap_or(0) <= 2 {
                            break;
                        }
                    }
                    let mut parts = line.split(' ');
                    let head = parts.next() == Some("HEAD");
                    let path = parts.next().unwrap_or("").split('?').next().unwrap_or("").to_owned();
                    let (status, header, body) = routes.lock().unwrap().get(&path).cloned().unwrap_or((
                        404,
                        String::new(),
                        b"{}".to_vec(),
                    ));
                    let _ =
                        write!(w, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n{header}\r\n", body.len());
                    if !head {
                        let _ = w.write_all(&body);
                    }
                }
            });
        }
    });
    addr
}

/// Testin kendisi: bu bilgisayarda çalıştığı kesin olan bir program.
fn program() -> Vec<u8> {
    let mut b = Vec::new();
    std::fs::File::open(std::env::current_exe().unwrap()).unwrap().read_to_end(&mut b).unwrap();
    b
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in files {
        z.start_file(*name, options).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
}

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
const TRIPLE: &str = if cfg!(windows) { "x86_64-pc-windows-msvc" } else { "x86_64-unknown-linux-musl" };

#[test]
fn install_update_and_remove() {
    let routes: Routes = Arc::default();
    let addr = serve(routes.clone());
    let root = std::env::temp_dir().join(format!("rustalog-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for var in ["RUSTALOG_API", "RUSTALOG_WEB", "RUSTALOG_RAW"] {
        std::env::set_var(var, &addr);
    }
    // PATH'teki gerçek cargo bulunmasın.
    std::env::set_var("RUSTALOG_HOME", &root);
    std::env::set_var("PATH", "");
    std::env::set_var("HOME", &root);
    std::env::set_var("USERPROFILE", &root);
    let home = Home(root.clone());
    let set = |path: &str, status: u16, header: &str, body: &[u8]| {
        routes.lock().unwrap().insert(path.into(), (status, header.into(), body.to_vec()));
    };
    let publish = |tag: &str, body: &[u8], digest: &str| {
        let name = format!("arac-{tag}-{TRIPLE}.zip");
        set(&format!("/dl/{name}"), 200, "", body);
        set(
            "/repos/ali/arac/releases",
            200,
            "",
            serde_json::json!([{
                "tag_name": tag, "draft": false, "prerelease": false,
                "assets": [
                    {"name": "arac-src.tar.gz", "size": 1, "browser_download_url": "x", "digest": null, "state": "uploaded"},
                    {"name": name, "size": body.len(), "browser_download_url": format!("{addr}/dl/{name}"),
                     "digest": format!("sha256:{digest}"), "state": "uploaded"}
                ]
            }])
            .to_string()
            .as_bytes(),
        );
        set("/ali/arac/releases/latest", 302, &format!("Location: /ali/arac/releases/tag/{tag}\r\n"), b"");
        set(&format!("/ali/arac/releases/tag/{tag}"), 200, "", b"");
    };
    let repo = github::Repo { full_name: "ali/arac".into(), name: "arac".into(), ..Default::default() };
    let go = |how: How, prev: Option<&Installed>, cancel: bool| -> (End, Vec<Step>) {
        let steps = RefCell::new(Vec::new());
        let end =
            install::run(&home, &repo, how, prev, &AtomicBool::new(cancel), &|s| steps.borrow_mut().push(s));
        (end, steps.into_inner())
    };
    let exe = program();
    let v1 = zip_of(&[(&format!("arac-v1/arac{EXE}"), &exe), ("arac-v1/BENIOKU.md", b"v1")]);

    // Özet tutmuyorsa hiçbir şey kurulmaz.
    publish("v1", &v1, &"0".repeat(64));
    assert!(matches!(go(How::Auto, None, false).0, End::Failed { .. }));
    assert!(!home.app_dir("ali/arac").exists());

    // Kurulum.
    publish("v1", &v1, &sha(&v1));
    let (end, steps) = go(How::Auto, None, false);
    let End::Done(first) = end else { panic!("{end:?}") };
    assert_eq!((first.tag.as_str(), first.latest.as_str(), first.source), ("v1", "v1", Source::Release));
    assert_eq!(first.commands, ["arac"]);
    assert!(steps
        .iter()
        .any(|s| matches!(s, Step::Downloading { done, total } if done == total && *done > 0)));
    let command = rustalog::platform::command_path(&home, "arac");
    assert!(command.exists());
    let run = std::process::Command::new(&command).arg("--list").output().unwrap();
    assert!(String::from_utf8_lossy(&run.stdout).contains("install_update_and_remove"));

    // Vazgeçme, kurulu olana dokunmaz.
    assert!(matches!(go(How::Auto, Some(&first), true).0, End::Cancelled));
    assert!(command.exists());

    // Güncelleme: eski dosyalar gider.
    let v2 = zip_of(&[(&format!("arac{EXE}"), &exe), ("YENI.md", b"v2")]);
    publish("v2", &v2, &sha(&v2));
    assert_eq!(github::latest_tag("ali/arac"), Ok(Some("v2".into())));
    let (end, _) = go(How::Auto, Some(&first), false);
    let End::Done(second) = end else { panic!("{end:?}") };
    assert_eq!(second.tag, "v2");
    assert!(home.app_dir("ali/arac").join("YENI.md").exists());
    assert!(!home.app_dir("ali/arac").join("arac-v1").exists());

    // Kaldırma.
    install::uninstall(&home, &second).unwrap();
    assert!(!home.app_dir("ali/arac").exists());
    assert!(!command.exists());
    assert_eq!(std::fs::read_dir(home.tmp()).unwrap().count(), 0);

    // Hazır paket yok: kütüphane, program ve cargo projesi olmayan depo ayırt edilir.
    set("/repos/ali/arac/releases", 200, "", b"[]");
    assert!(matches!(go(How::Auto, None, false).0, End::NoPackage));
    set("/ali/arac/HEAD/Cargo.toml", 200, "", b"[package]\nname = \"arac\"\n");
    assert!(matches!(go(How::Auto, None, false).0, End::Library));
    set("/ali/arac/HEAD/src/main.rs", 200, "", b"fn main() {}");
    assert!(matches!(go(How::Auto, None, false).0, End::NeedToolchain { linker_missing: false }));

    // Kota dolunca ne kadar bekleneceği bildirilir.
    set("/repos/ali/arac/releases", 403, "x-ratelimit-remaining: 0\r\nretry-after: 30\r\n", b"{}");
    assert_eq!(github::releases("ali/arac").unwrap_err(), NetError::RateLimited(31));

    let _ = std::fs::remove_dir_all(root);
}
