//! Small OS helpers the UI needs on every platform: elevation state, the computer's
//! name, and opening folders, files or links with the desktop's default handler.

use std::path::Path;

/// Administrator (Windows) or root (Linux / macOS).
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        crate::providers::win::is_elevated()
    }
    #[cfg(unix)]
    {
        unsafe { libc::geteuid() == 0 }
    }
}

/// Whether DMonitor can restart itself with more rights (Windows UAC only).
pub const CAN_ELEVATE: bool = cfg!(windows);

/// Relaunch elevated (Windows). Elsewhere this is not offered and returns false.
pub fn restart_elevated() -> bool {
    #[cfg(windows)]
    {
        crate::providers::win::restart_elevated()
    }
    #[cfg(unix)]
    {
        false
    }
}

pub fn computer_name() -> String {
    #[cfg(windows)]
    {
        crate::providers::win::computer_name()
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        let ok = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) } == 0;
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let name = if ok { String::from_utf8_lossy(&buf[..end]).trim().to_string() } else { String::new() };
        // macOS often reports "name.local"; the short name reads better.
        let name = name.strip_suffix(".local").map(str::to_string).unwrap_or(name);
        if name.is_empty() {
            "This computer".to_string()
        } else {
            name
        }
    }
}

/// Open a folder, or show a file in its folder, in the file manager.
pub fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    crate::providers::win::reveal_in_explorer(path);
    #[cfg(target_os = "macos")]
    {
        if path.is_file() {
            spawn_detached("open", &["-R".as_ref(), path.as_os_str()]);
        } else {
            spawn_detached("open", &[path.as_os_str()]);
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Most Linux file managers cannot select a file, so open its folder.
        let dir = if path.is_file() { path.parent().unwrap_or(path) } else { path };
        spawn_detached("xdg-open", &[dir.as_os_str()]);
    }
}

/// Open a file or link with its default application (e.g. an HTML report in the browser).
pub fn open_path(path: &Path) {
    #[cfg(windows)]
    crate::providers::win::open_path(path);
    #[cfg(target_os = "macos")]
    spawn_detached("open", &[path.as_os_str()]);
    #[cfg(all(unix, not(target_os = "macos")))]
    spawn_detached("xdg-open", &[path.as_os_str()]);
}

/// Run a helper without leaving a zombie process behind: a thread waits for it.
#[cfg(unix)]
fn spawn_detached(program: &str, args: &[&std::ffi::OsStr]) {
    if let Ok(mut child) = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
