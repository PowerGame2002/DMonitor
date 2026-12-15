//! macOS events for Crash Watch: crash and kernel panic reports from the
//! DiagnosticReports folders, and the "Previous shutdown cause" the kernel logs at boot.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use super::analysis::unix_ids::*;
use super::events::WinEvent;
use std::path::{Path, PathBuf};

fn ev(time_ms: i64, id: u32, data: Vec<(&str, String)>) -> WinEvent {
    WinEvent {
        channel: "DiagnosticReports".into(),
        provider: PROVIDER.into(),
        id,
        time_ms,
        level: 2,
        data: data.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    }
}

fn first_line(s: &str) -> String {
    let l = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    l.chars().take(200).collect()
}

/// One report file → an event. `.ips` files are a JSON header line followed by a JSON body;
/// `.panic` / `.crash` are the older plain-text formats.
pub fn parse_report(name: &str, text: &str, time_ms: i64) -> Option<WinEvent> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".ips") || (lower.ends_with(".panic") && text.starts_with('{')) {
        let (head, body) = text.split_once('\n').unwrap_or((text, ""));
        let h: serde_json::Value = serde_json::from_str(head).ok()?;
        let bug = h["bug_type"].as_str().unwrap_or("");
        let b: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        match bug {
            // kernel panic (full / base report)
            "210" | "110" => {
                let p = b["panicString"].as_str().or_else(|| b["macOSPanicString"].as_str()).unwrap_or("");
                Some(ev(time_ms, PANIC, vec![("text", first_line(p))]))
            }
            // application crash
            "309" | "109" => {
                let app = h["app_name"].as_str().or_else(|| h["name"].as_str()).or_else(|| b["procName"].as_str()).unwrap_or("?").to_string();
                let ex = &b["exception"];
                let sig = match (ex["type"].as_str(), ex["signal"].as_str()) {
                    (Some(t), Some(s)) => format!("{} ({})", t, s),
                    (Some(t), None) => t.to_string(),
                    (None, Some(s)) => s.to_string(),
                    _ => String::new(),
                };
                Some(ev(time_ms, CORE_DUMP, vec![("app", app), ("signal", sig)]))
            }
            _ => None,
        }
    } else if lower.ends_with(".panic") {
        let line = text.lines().find(|l| l.contains("panic(")).unwrap_or("");
        Some(ev(time_ms, PANIC, vec![("text", first_line(line))]))
    } else if lower.ends_with(".crash") {
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_string());
        let app = get("Process:").map(|p| p.split('[').next().unwrap_or("").trim().to_string()).unwrap_or_else(|| "?".into());
        Some(ev(time_ms, CORE_DUMP, vec![("app", app), ("signal", get("Exception Type:").unwrap_or_default())]))
    } else {
        None
    }
}

fn report_dirs() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("/Library/Logs/DiagnosticReports")];
    if let Some(h) = std::env::var_os("HOME") {
        v.push(Path::new(&h).join("Library/Logs/DiagnosticReports"));
    }
    v
}

/// Reports written between two times.
pub fn query(since_ms: i64, until_ms: i64) -> Vec<WinEvent> {
    let mut out = Vec::new();
    for dir in report_dirs() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            let Some(name) = p.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            let Ok(meta) = e.metadata() else { continue };
            let t = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
            if t < since_ms || t > until_ms || !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&p) {
                if let Some(ev) = parse_report(&name, &text, t) {
                    out.push(ev);
                }
            }
        }
    }
    out.sort_by_key(|e| e.time_ms);
    out
}

/// "Previous shutdown cause: N" from the unified log since `since_ms` (logged at boot).
pub fn shutdown_cause(since_ms: i64, until_ms: i64) -> Vec<WinEvent> {
    let fmt = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default()
    };
    let Ok(out) = std::process::Command::new("/usr/bin/log")
        .args(["show", "--style", "ndjson", "--predicate", "eventMessage CONTAINS \"Previous shutdown cause\"", "--start", &fmt(since_ms), "--end", &fmt(until_ms)])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    let mut v = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(j) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let Some(msg) = j["eventMessage"].as_str() else { continue };
        if let Some(code) = parse_cause(msg) {
            // Logged right after boot; callers pass `since` = boot time minus two minutes.
            v.push(ev(until_ms.min(since_ms + 120_000), MAC_SHUTDOWN_CAUSE, vec![("code", code.to_string())]));
        }
    }
    v.truncate(1);
    v
}

pub fn parse_cause(msg: &str) -> Option<i32> {
    msg.split_once("Previous shutdown cause:")?.1.trim().split(|c: char| !(c.is_ascii_digit() || c == '-')).next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports() {
        let ips = "{\"app_name\":\"Safari\",\"timestamp\":\"2026-01-01 10:00:00.00 +0100\",\"bug_type\":\"309\",\"name\":\"Safari\"}\n{\"procName\":\"Safari\",\"exception\":{\"type\":\"EXC_BAD_ACCESS\",\"signal\":\"SIGSEGV\"}}";
        let e = parse_report("Safari-2026-01-01-100000.ips", ips, 5).unwrap();
        assert_eq!((e.id, e.get("app"), e.get("signal")), (CORE_DUMP, Some("Safari"), Some("EXC_BAD_ACCESS (SIGSEGV)")));
        let panic = "{\"bug_type\":\"210\",\"timestamp\":\"x\"}\n{\"panicString\":\"panic(cpu 2 caller 0x1): watchdog timeout\\nmore\"}";
        let p = parse_report("panic-full-2026-01-01-100000.panic", panic, 5).unwrap();
        assert_eq!((p.id, p.get("text")), (PANIC, Some("panic(cpu 2 caller 0x1): watchdog timeout")));
        assert!(parse_report("x.ips", "{\"bug_type\":\"288\"}\n{}", 0).is_none());
        let crash = "Process:               Finder [123]\nException Type:        EXC_CRASH (SIGABRT)\n";
        let c = parse_report("Finder_2020.crash", crash, 1).unwrap();
        assert_eq!((c.get("app"), c.get("signal")), (Some("Finder"), Some("EXC_CRASH (SIGABRT)")));
        assert_eq!(parse_cause("Previous shutdown cause: -128"), Some(-128));
        assert_eq!(parse_cause("Previous shutdown cause: 5"), Some(5));
    }
}
