//! The licenses of everything built into this program (Rust crates, fonts and, on Windows, the
//! PawnIO module), generated into `licenses/` by scripts/licenses.ps1 and embedded here, so every
//! copy of DMonitor carries them.

#[cfg(windows)]
pub const TEXT: &str = include_str!("../licenses/THIRD_PARTY_LICENSES-windows.txt");
#[cfg(target_os = "macos")]
pub const TEXT: &str = include_str!("../licenses/THIRD_PARTY_LICENSES-macos.txt");
#[cfg(all(unix, not(target_os = "macos")))]
pub const TEXT: &str = include_str!("../licenses/THIRD_PARTY_LICENSES-linux.txt");

/// DMonitor's own license.
pub const OWN: &str = include_str!("../LICENSE");

/// Both, as one text.
pub fn full() -> String {
    format!("DMonitor {}\n\n{}\n\n{}", env!("CARGO_PKG_VERSION"), OWN.trim_end(), TEXT)
}

/// Write the text to a file in the temp folder and open it in the default text viewer.
pub fn open() -> std::io::Result<()> {
    let path = std::env::temp_dir().join("DMonitor-licenses.txt");
    std::fs::write(&path, full())?;
    crate::platform::open_path(&path);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_licenses_cover_the_main_crates() {
        let t = super::full();
        assert!(t.contains("MIT License") && t.contains("DMonitor contributors"));
        for name in ["eframe", "egui", "serde", "tiny-skia", "tray-icon"] {
            assert!(t.contains(&format!("\n  {} ", name)), "{} missing", name);
        }
        assert!(t.contains("SIL OPEN FONT LICENSE"), "font licenses missing");
        #[cfg(windows)]
        assert!(t.contains("GNU LESSER GENERAL PUBLIC LICENSE") && t.contains("PawnIO.Modules"), "PawnIO section missing");
    }
}
