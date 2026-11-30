//! Bettet unter Windows das Programmsymbol und die Versionsinfo in die .exe ein.
//! Auf allen anderen Systemen tut dieses Skript nichts.
//!
//! Wichtig: Es wird nach dem *Ziel* gefragt (`CARGO_CFG_TARGET_OS`), nicht nach
//! dem Rechner, auf dem gebaut wird.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../packaging/icon/funkloch.ico");
    #[cfg(windows)]
    windows_resources();
}

#[cfg(windows)]
fn windows_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../packaging/icon/funkloch.ico");
    res.set("ProductName", "Funkloch");
    res.set("FileDescription", "Funkloch");
    res.set("InternalName", "funkloch");
    res.set("OriginalFilename", "funkloch.exe");
    res.set("CompanyName", "Chaosinstitut");
    res.set("LegalCopyright", "MIT OR Apache-2.0");
    // Version kommt aus Cargo.toml (CARGO_PKG_VERSION) – winresource übernimmt sie selbst.
    if let Err(e) = res.compile() {
        // Das Symbol ist nett, aber kein Grund, den Build scheitern zu lassen.
        println!("cargo:warning=Windows-Ressourcen nicht eingebettet: {e}");
    }
}
