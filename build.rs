fn main() {
    println!("cargo:rerun-if-changed=assets/rustalog.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/rustalog.ico")
        .set("ProductName", "Rustalog")
        .set("FileDescription", "Rustalog")
        .set("LegalCopyright", "MIT");
    if let Err(e) = res.compile() {
        // Simge olmadan da çalışır; derlemeyi durdurma.
        println!("cargo:warning=simge eklenemedi: {e}");
    }
}
