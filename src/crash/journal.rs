//! Linux events for Crash Watch, read from the systemd journal with `journalctl`.
//! Only the lines that matter become events: kernel panics (from pstore after a reboot),
//! machine-check / EDAC hardware errors, GPU hangs and NVIDIA Xid errors, CPU thermal
//! throttling, the out-of-memory killer, disk I/O errors and core dumps (systemd-coredump).
//! The journal needs read access: members of the `systemd-journal`, `adm` or `wheel`
//! group have it on most distributions; without it only the black box works.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use super::analysis::unix_ids::*;
use super::events::WinEvent;

const FIELDS: &str = "MESSAGE,MESSAGE_ID,SYSLOG_IDENTIFIER,PRIORITY,COREDUMP_COMM,COREDUMP_SIGNAL_NAME";
/// logind: "System is powering down." / "System is rebooting." (SD_MESSAGE_SHUTDOWN)
const MSG_SHUTDOWN: &str = "98268866d1d54a499c4e98921d93bc40";

fn ev(time_ms: i64, id: u32, data: Vec<(&str, String)>) -> WinEvent {
    WinEvent {
        channel: "journal".into(),
        provider: PROVIDER.into(),
        id,
        time_ms,
        level: 2,
        data: data.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    }
}

fn short(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() > 200 {
        s.chars().take(200).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

/// Text between the first `(` and the following `)`.
fn in_parens(s: &str) -> Option<String> {
    let a = s.find('(')?;
    let b = s[a + 1..].find(')')? + a + 1;
    Some(s[a + 1..b].to_string()).filter(|x| !x.is_empty())
}

/// Turn one journal line into an event, if it is one Crash Watch cares about.
/// `coredump` is (COREDUMP_COMM, COREDUMP_SIGNAL_NAME) of a systemd-coredump entry.
pub fn classify_line(time_ms: i64, ident: &str, msg: &str, coredump: Option<(&str, &str)>) -> Option<WinEvent> {
    if let Some((comm, sig)) = coredump {
        return Some(ev(time_ms, CORE_DUMP, vec![("app", comm.to_string()), ("signal", sig.to_string())]));
    }
    let m = msg.trim();
    let lower = m.to_ascii_lowercase();
    if lower.contains("kernel panic - not syncing") {
        return Some(ev(time_ms, PANIC, vec![("text", short(m))]));
    }
    if m.contains("[Hardware Error]") || lower.starts_with("edac ") || lower.contains(" edac ") {
        let fatal = lower.contains("uncorrect") || lower.contains("fatal") || lower.contains(" ue ") || lower.contains("panic");
        return Some(ev(time_ms, if fatal { MCE_FATAL } else { MCE_CORRECTED }, vec![("text", short(m))]));
    }
    if let Some(rest) = m.split_once("NVRM: Xid").map(|x| x.1) {
        let xid = rest.split_once("):").map(|x| x.1).unwrap_or(rest).trim().split(|c: char| !c.is_ascii_digit()).next().unwrap_or("").to_string();
        return Some(ev(time_ms, NV_XID, vec![("xid", xid), ("text", short(m))]));
    }
    let gpu_driver = ["amdgpu", "i915", "xe", "nouveau", "radeon"].into_iter().find(|d| lower.starts_with(&format!("{} ", d)) || lower.contains(&format!("[{}]", d)) || lower.contains(&format!("{}:", d)));
    if let Some(d) = gpu_driver {
        let hang = lower.contains("gpu hang") || (lower.contains("ring") && lower.contains("timeout")) || lower.contains("gpu reset begin") || lower.contains("gpu fault") || lower.contains("gpu lockup");
        if hang {
            return Some(ev(time_ms, GPU_HANG, vec![("driver", d.to_string()), ("text", short(m))]));
        }
    }
    if lower.contains("temperature above threshold") || lower.contains("temperature is above threshold") {
        return Some(ev(time_ms, THROTTLE, vec![("text", short(m))]));
    }
    if lower.contains("out of memory: kill") {
        let process = m.split_once("process").and_then(|x| in_parens(x.1)).unwrap_or_else(|| "?".into());
        return Some(ev(time_ms, OOM, vec![("process", process)]));
    }
    if let Some(rest) = m.split_once("I/O error, dev ").map(|x| x.1) {
        let dev = rest.split(|c: char| c == ',' || c.is_whitespace()).next().unwrap_or("disk").to_string();
        return Some(ev(time_ms, DISK_ERROR, vec![("device", dev), ("text", short(m))]));
    }
    if ident == "kernel" && lower.starts_with("nvme nvme") && lower.contains("timeout") {
        let dev = m.split_whitespace().nth(1).unwrap_or("nvme").trim_end_matches(':').to_string();
        return Some(ev(time_ms, DISK_ERROR, vec![("device", dev), ("text", short(m))]));
    }
    None
}

/// A journal field as text (binary fields come as byte arrays).
fn field(v: &serde_json::Value, k: &str) -> Option<String> {
    match &v[k] {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Array(a) => Some(String::from_utf8_lossy(&a.iter().filter_map(|b| b.as_u64().map(|b| b as u8)).collect::<Vec<u8>>()).into_owned()),
        _ => None,
    }
}

fn time_of(v: &serde_json::Value) -> Option<i64> {
    field(v, "__REALTIME_TIMESTAMP")?.parse::<i64>().ok().map(|us| us / 1000)
}

fn journalctl(args: &[String]) -> Vec<serde_json::Value> {
    let Ok(out) = std::process::Command::new("journalctl").args(["--no-pager", "-q", "-o", "json"]).args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn since_until(since_ms: i64, until_ms: i64) -> [String; 2] {
    [format!("--since=@{}", since_ms.div_euclid(1000)), format!("--until=@{}", (until_ms + 999).div_euclid(1000))]
}

/// Relevant events between two times (warnings and worse, plus core dumps).
pub fn query(since_ms: i64, until_ms: i64) -> Vec<WinEvent> {
    let mut args: Vec<String> = since_until(since_ms, until_ms).into();
    args.push("-p".into());
    args.push("0..5".into());
    args.push(format!("--output-fields={}", FIELDS));
    journalctl(&args)
        .iter()
        .filter_map(|v| {
            let t = time_of(v)?;
            let msg = field(v, "MESSAGE").unwrap_or_default();
            let ident = field(v, "SYSLOG_IDENTIFIER").unwrap_or_default();
            let comm = field(v, "COREDUMP_COMM");
            let sig = field(v, "COREDUMP_SIGNAL_NAME").unwrap_or_default();
            classify_line(t, &ident, &msg, comm.as_deref().map(|c| (c, sig.as_str())))
        })
        .collect()
}

/// Kernel panics the firmware kept across the reboot (pstore), archived by systemd-pstore.
/// These directories are usually root-only; without access nothing is found.
fn pstore_panics(since_ms: i64) -> Vec<WinEvent> {
    let mut out = Vec::new();
    let mut files = Vec::new();
    for dir in ["/sys/fs/pstore", "/var/lib/systemd/pstore"] {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                files.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
            } else {
                files.push(p);
            }
        }
    }
    for p in files {
        let Ok(meta) = p.metadata() else { continue };
        let t = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
        if t < since_ms || !p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("dmesg")).unwrap_or(false) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        if let Some(line) = text.lines().find(|l| l.contains("Kernel panic - not syncing")) {
            out.push(ev(t, PANIC, vec![("text", short(line.split_once("Kernel panic").map(|x| x.1).map(|r| format!("Kernel panic{}", r)).unwrap_or_default().as_str()))]));
        }
    }
    out
}

/// How the boot in which DMonitor last ran ended: a clean-shutdown or an unexpected-shutdown
/// event, plus any kernel panic kept in pstore. Empty when the journal of earlier boots
/// cannot be read (not persistent, or no permission): then nothing is claimed.
pub fn previous_boot(last_seen_ms: i64, boot_ms: i64) -> Vec<WinEvent> {
    let mut out = pstore_panics(last_seen_ms - 10 * 60_000);
    // Kernel lines of the previous boot are visible only with a persistent journal and read access.
    let readable = !journalctl(&["-b".into(), "-1".into(), "-n".into(), "1".into(), "_TRANSPORT=kernel".into()]).is_empty();
    if !readable {
        return out;
    }
    let mut args: Vec<String> = since_until(last_seen_ms - 180_000, boot_ms).into();
    args.push(format!("MESSAGE_ID={}", MSG_SHUTDOWN));
    let marker = journalctl(&args).iter().filter_map(time_of).next();
    match marker {
        Some(t) => out.push(ev(t.max(last_seen_ms), CLEAN_SHUTDOWN, vec![])),
        None => {
            let last = journalctl(&["-b".into(), "-1".into(), "-n".into(), "1".into()]).iter().filter_map(time_of).next().unwrap_or(last_seen_ms);
            out.push(ev(last.max(last_seen_ms), UNEXPECTED_SHUTDOWN, vec![]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(ident: &str, msg: &str) -> Option<u32> {
        classify_line(0, ident, msg, None).map(|e| e.id)
    }

    #[test]
    fn lines() {
        assert_eq!(id("kernel", "Kernel panic - not syncing: Fatal exception in interrupt"), Some(PANIC));
        assert_eq!(id("kernel", "mce: [Hardware Error]: Machine check events logged"), Some(MCE_CORRECTED));
        assert_eq!(id("kernel", "mce: [Hardware Error]: PROCESSOR 2:a20f10 TIME 1 SOCKET 0 APIC 0 microcode 1 Uncorrected error"), Some(MCE_FATAL));
        assert_eq!(id("kernel", "EDAC MC0: 1 CE memory read error on CPU_SrcID#0_Ha#0_Chan#1_DIMM#0"), Some(MCE_CORRECTED));
        let x = classify_line(0, "kernel", "NVRM: Xid (PCI:0000:01:00): 79, pid=1234, name=Xorg, GPU has fallen off the bus.", None).unwrap();
        assert_eq!((x.id, x.get("xid")), (NV_XID, Some("79")));
        assert_eq!(id("kernel", "[drm:amdgpu_job_timedout [amdgpu]] *ERROR* ring gfx_0.0.0 timeout, signaled seq=1, emitted seq=2"), Some(GPU_HANG));
        assert_eq!(id("kernel", "i915 0000:00:02.0: [drm] GPU HANG: ecode 12:1:85dffffb, in Xorg [1234]"), Some(GPU_HANG));
        assert_eq!(id("kernel", "amdgpu 0000:03:00.0: amdgpu: SMU is initialized successfully!"), None);
        assert_eq!(id("kernel", "CPU3: Core temperature above threshold, cpu clock throttled (total events = 1)"), Some(THROTTLE));
        let o = classify_line(0, "kernel", "Out of memory: Killed process 4321 (firefox) total-vm:1234kB, anon-rss:1kB", None).unwrap();
        assert_eq!((o.id, o.get("process")), (OOM, Some("firefox")));
        let d = classify_line(0, "kernel", "I/O error, dev sda, sector 123456 op 0x0:(READ) flags 0x0 phys_seg 1 prio class 2", None).unwrap();
        assert_eq!((d.id, d.get("device")), (DISK_ERROR, Some("sda")));
        assert_eq!(id("kernel", "nvme nvme0: I/O 123 QID 4 timeout, aborting"), Some(DISK_ERROR));
        let c = classify_line(0, "systemd-coredump", "Process 1 (foo) of user 1000 dumped core.", Some(("foo", "SIGSEGV"))).unwrap();
        assert_eq!((c.id, c.get("app"), c.get("signal")), (CORE_DUMP, Some("foo"), Some("SIGSEGV")));
        assert_eq!(id("systemd", "Started Session 2 of User x."), None);
    }

    #[test]
    fn classified_by_analysis() {
        use crate::crash::analysis::{classify, Ev};
        let e = classify_line(0, "kernel", "Out of memory: Killed process 4321 (firefox)", None).unwrap();
        assert!(matches!(classify(&e), Some(Ev::OomKill { process }) if process == "firefox"));
        let p = classify_line(0, "kernel", "Kernel panic - not syncing: VFS: Unable to mount root fs", None).unwrap();
        assert!(matches!(classify(&p), Some(Ev::KernelPanic { .. })));
    }
}
