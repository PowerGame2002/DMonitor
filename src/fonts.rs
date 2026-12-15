//! The operating system's UI fonts, used by the window (egui) and by PNG snapshots.
//! Windows: Segoe UI / Cascadia Mono. macOS: San Francisco. Linux: whatever fontconfig
//! picks for sans-serif and monospace, with common paths as a fallback. When nothing is
//! found, both fall back to the font bundled with egui.

use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Paths {
    pub regular: Option<PathBuf>,
    pub semibold: Option<PathBuf>,
    pub mono: Option<PathBuf>,
}

#[cfg(windows)]
const REGULAR: &[&str] = &[r"C:\Windows\Fonts\segoeui.ttf"];
#[cfg(windows)]
const SEMIBOLD: &[&str] = &[r"C:\Windows\Fonts\seguisb.ttf"];
#[cfg(windows)]
const MONO: &[&str] = &[r"C:\Windows\Fonts\CascadiaMono.ttf"];

#[cfg(target_os = "macos")]
const REGULAR: &[&str] = &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"];
#[cfg(target_os = "macos")]
const SEMIBOLD: &[&str] = &[];
#[cfg(target_os = "macos")]
const MONO: &[&str] = &["/System/Library/Fonts/SFNSMono.ttf"];

#[cfg(all(unix, not(target_os = "macos")))]
const REGULAR: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];
#[cfg(all(unix, not(target_os = "macos")))]
const SEMIBOLD: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
];
#[cfg(all(unix, not(target_os = "macos")))]
const MONO: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
];

/// A font file that exists and parses (a broken file would otherwise reach egui).
fn usable(p: &PathBuf) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "ttf" | "otf" | "ttc") && std::fs::read(p).map(|b| ab_glyph::FontRef::try_from_slice(&b).is_ok()).unwrap_or(false)
}

fn first(list: &[&str]) -> Option<PathBuf> {
    list.iter().map(PathBuf::from).find(usable)
}

/// fontconfig's choice for a pattern such as `sans-serif:weight=semibold`.
#[cfg(all(unix, not(target_os = "macos")))]
fn fc_match(pattern: &str) -> Option<PathBuf> {
    let out = std::process::Command::new("fc-match").args(["-f", "%{file}", pattern]).stderr(std::process::Stdio::null()).output().ok()?;
    let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    (out.status.success() && usable(&p)).then_some(p)
}

fn resolve() -> Paths {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let regular = fc_match("sans-serif").or_else(|| first(REGULAR));
        // A variable font answers every weight with the same file: no separate semibold then.
        let semibold = fc_match("sans-serif:weight=semibold").or_else(|| first(SEMIBOLD)).filter(|p| Some(p) != regular.as_ref());
        let mono = fc_match("monospace").or_else(|| first(MONO));
        Paths { regular, semibold, mono }
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        Paths { regular: first(REGULAR), semibold: first(SEMIBOLD), mono: first(MONO) }
    }
}

/// Resolved once per run; the files themselves are read when needed.
pub fn paths() -> &'static Paths {
    static P: OnceLock<Paths> = OnceLock::new();
    P.get_or_init(resolve)
}

pub fn read(p: &Option<PathBuf>) -> Option<Vec<u8>> {
    std::fs::read(p.as_ref()?).ok()
}
