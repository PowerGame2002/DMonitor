// Generates the multi-resolution app icon from the same procedural logo the app uses,
// and embeds it (plus version info) into the Windows executable.
#[path = "src/logo.rs"]
mod logo;

fn main() {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = out.join("dmonitor.ico");
    std::fs::write(&ico, logo::ico_bytes()).expect("write icon");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico.to_str().unwrap());
        res.set("ProductName", "DMonitor");
        res.set("FileDescription", "DMonitor - hardware sensor monitor");
        res.set("CompanyName", "DMonitor");
        res.set("LegalCopyright", "Copyright (c) 2026 DMonitor contributors, MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon resource not embedded: {e}");
        }
    }
}
