//! Crash Watch: a black-box recorder for all sensors plus a watcher for
//! blue screens, unexpected shutdowns, app crashes, GPU driver resets and
//! hardware errors. Each incident gets an analysis and an HTML report.

pub mod analysis;
pub mod events;
pub mod recorder;
pub mod report;

use analysis::{Incident, Inputs, Severity};
use events::WinEvent;
use recorder::{BlackBox, Recording};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct CrashOptions {
    pub enabled: bool,
    pub watch_apps: bool,
    pub keep: usize,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct LatestIncident {
    pub id: String,
    pub title: String,
    pub severity: Option<Severity>,
    pub after_restart: bool,
}

/// Shared between the sampler thread and the UI.
#[derive(Clone, Debug, Default)]
pub struct CrashShared {
    pub rev: u64,
    pub armed: bool,
    /// Status line, already in the UI language of the moment it was set.
    pub status: String,
    pub latest: Option<LatestIncident>,
}

impl CrashShared {
    /// The status line in the current UI language (also covers a status stored in English).
    pub fn status_text(&self) -> &str {
        crate::i18n::td(&self.status)
    }
}

pub fn dir() -> PathBuf {
    crate::config::app_dir().join("crash")
}

fn incidents_dir() -> PathBuf {
    dir().join("incidents")
}

fn blackbox_dir() -> PathBuf {
    dir().join("blackbox")
}

#[derive(Serialize, Deserialize)]
struct Session {
    pid: u32,
    start_ms: i64,
    boot_ms: i64,
    version: String,
    clean: bool,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn boot_ms() -> i64 {
    let up = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } as i64;
    now_ms() - up
}

fn take_file(p: PathBuf) -> Option<String> {
    let s = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    Some(s)
}

fn query_all(since: i64, until: i64) -> Vec<WinEvent> {
    let mut v = events::query("System", since, Some(until));
    v.extend(events::query("Application", since, Some(until)));
    v.sort_by_key(|e| e.time_ms);
    v
}

pub struct CrashWatch {
    opts: CrashOptions,
    shared: Arc<Mutex<CrashShared>>,
    _lock: Option<File>,
    recorder: Option<BlackBox>,
    last_record_ms: i64,
    last_poll: Instant,
    poll_since: i64,
    seen: HashSet<(String, u32, i64)>,
}

impl CrashWatch {
    pub fn start(opts: CrashOptions, shared: Arc<Mutex<CrashShared>>) -> Self {
        let mut w = Self {
            opts: opts.clone(),
            shared,
            _lock: None,
            recorder: None,
            last_record_ms: 0,
            last_poll: Instant::now(),
            poll_since: now_ms(),
            seen: HashSet::new(),
        };
        if !opts.enabled {
            w.set_status(false, "Crash watch is turned off (Settings)");
            return w;
        }
        let _ = std::fs::create_dir_all(blackbox_dir());
        let _ = std::fs::create_dir_all(incidents_dir());

        // Exclusive lock: only one DMonitor instance records. Retry a little for "restart as admin".
        let lock_path = dir().join("session.lock");
        for _ in 0..20 {
            use std::os::windows::fs::OpenOptionsExt;
            if let Ok(f) = std::fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(&lock_path) {
                w._lock = Some(f);
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if w._lock.is_none() {
            w.set_status(false, "Crash watch is active in another DMonitor window");
            return w;
        }

        w.check_previous_session();

        recorder::clear_dir(&blackbox_dir());
        let session = Session { pid: std::process::id(), start_ms: now_ms(), boot_ms: boot_ms(), version: env!("CARGO_PKG_VERSION").into(), clean: false };
        let _ = std::fs::write(dir().join("session.json"), serde_json::to_string_pretty(&session).unwrap_or_default());
        w.recorder = Some(BlackBox::new(blackbox_dir(), 600));
        w.poll_since = now_ms();
        w.set_status(true, "Crash watch armed: recording the last 10 minutes of every sensor");
        w
    }

    /// `s` is the fixed English text (the translation key).
    fn set_status(&self, armed: bool, s: &'static str) {
        let mut g = self.shared.lock().unwrap();
        g.armed = armed;
        g.status = crate::i18n::t(s).to_string();
    }

    fn publish(&self, inc: &Incident) {
        let mut g = self.shared.lock().unwrap();
        g.rev += 1;
        g.latest = Some(LatestIncident { id: inc.id.clone(), title: inc.title.clone(), severity: Some(inc.severity), after_restart: inc.after_restart });
    }

    /// Look at how the previous run ended and report a crash if it did not end cleanly.
    fn check_previous_session(&mut self) {
        let prev: Option<Session> = std::fs::read_to_string(dir().join("session.json")).ok().and_then(|s| serde_json::from_str(&s).ok());
        let panic = take_file(dir().join("last_panic.txt"));
        let exception = take_file(dir().join("last_exception.txt"));
        // Release builds carry no symbols, so keep the readable part of a panic report only.
        let dm_crash = panic.map(|p| p.split("\n\nBacktrace:").next().unwrap_or("").trim().to_string()).or(exception);
        let unclean = prev.as_ref().map(|p| !p.clean).unwrap_or(false);
        if !unclean && dm_crash.is_none() {
            return;
        }
        let rec = recorder::load_dir(&blackbox_dir());
        let now = now_ms();
        let last_seen = rec.end_ms().or(prev.as_ref().map(|p| p.start_ms)).unwrap_or(now);
        let rebooted = prev.as_ref().map(|p| (p.boot_ms - boot_ms()).abs() > 120_000).unwrap_or(false);

        let inc = if unclean && rebooted {
            let evs = query_all(last_seen - 10 * 60_000, now);
            let after: Vec<&WinEvent> = evs.iter().filter(|e| e.time_ms >= last_seen - 5_000).collect();
            let crashed = after.iter().any(|e| matches!(analysis::classify(e), Some(analysis::Ev::KernelPower { .. }) | Some(analysis::Ev::BugCheck { .. }) | Some(analysis::Ev::UnexpectedShutdownLogged)));
            let clean_shutdown = after.iter().any(|e| matches!(analysis::classify(e), Some(analysis::Ev::CleanShutdown)));
            if clean_shutdown && !crashed {
                None // Windows was shut down / restarted normally while DMonitor was open.
            } else {
                Some(analysis::build(Inputs { events: &evs, recording: Some(&rec), time_ms: last_seen, after_restart: true, dmonitor_crash: dm_crash }))
            }
        } else if let Some(msg) = dm_crash {
            let evs = query_all(last_seen - 2 * 60_000, now);
            // Only our own crash entries matter here.
            let own: Vec<WinEvent> = evs
                .into_iter()
                .filter(|e| match analysis::classify(e) {
                    Some(analysis::Ev::AppCrash { app, .. }) => app.to_ascii_lowercase().starts_with("dmonitor"),
                    _ => false,
                })
                .collect();
            let mut inc = analysis::build(Inputs { events: &[], recording: Some(&rec), time_ms: last_seen, after_restart: true, dmonitor_crash: Some(msg) });
            for e in &own {
                if let Some(c) = analysis::classify(e) {
                    let (src, text) = analysis::describe(&c);
                    inc.events.push(analysis::EventLine { time_ms: e.time_ms, source: src, text });
                }
            }
            Some(inc)
        } else {
            None // same boot, no crash info: DMonitor was killed or closed abruptly.
        };
        if let Some(inc) = inc {
            let inc = save_incident(inc, Some(&rec), self.opts.keep);
            self.publish(&inc);
        }
    }

    /// Called by the sampler after every sample.
    pub fn tick(&mut self, hw: &[crate::model::Hardware]) {
        let Some(rec) = self.recorder.as_mut() else { return };
        let t = now_ms();
        if t - self.last_record_ms >= 950 {
            rec.record(t, hw);
            self.last_record_ms = t;
        }
        if !self.opts.watch_apps || self.last_poll.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_poll = Instant::now();
        let until = now_ms();
        let fresh: Vec<WinEvent> = query_all(self.poll_since - 3_000, until)
            .into_iter()
            .filter(|e| self.seen.insert((e.provider.clone(), e.id, e.time_ms)))
            .collect();
        self.poll_since = until;
        if self.seen.len() > 5000 {
            self.seen.clear();
        }
        let triggers: Vec<&WinEvent> = fresh
            .iter()
            .filter(|e| match analysis::classify(e) {
                Some(analysis::Ev::AppCrash { app, .. }) => !app.to_ascii_lowercase().starts_with("dmonitor"),
                Some(ev) => analysis::is_trigger(&ev),
                None => false,
            })
            .collect();
        let Some(first) = triggers.first() else { return };
        let time_ms = first.time_ms;
        // Context: other relevant (non-crash) events of the last two minutes.
        let mut evs: Vec<WinEvent> = query_all(until - 120_000, self.poll_since - 3_000)
            .into_iter()
            .filter(|e| matches!(analysis::classify(e), Some(analysis::Ev::Whea { .. }) | Some(analysis::Ev::CpuLimited) | Some(analysis::Ev::DiskError { .. }) | Some(analysis::Ev::Tdr { .. }) | Some(analysis::Ev::GpuXid { .. })))
            .collect();
        evs.extend(fresh.iter().cloned());
        evs.sort_by(|a, b| a.time_ms.cmp(&b.time_ms).then(a.id.cmp(&b.id)));
        evs.dedup_by(|a, b| a.time_ms == b.time_ms && a.id == b.id && a.provider == b.provider);
        let snapshot = self.recorder.as_ref().map(|r| r.snapshot());
        let inc = analysis::build(Inputs { events: &evs, recording: snapshot.as_ref(), time_ms, after_restart: false, dmonitor_crash: None });
        let inc = save_incident(inc, snapshot.as_ref(), self.opts.keep);
        self.publish(&inc);
    }

    pub fn flush(&mut self) {
        if let Some(r) = self.recorder.as_mut() {
            r.flush();
        }
    }
}

fn save_incident(mut inc: Incident, rec: Option<&Recording>, keep: usize) -> Incident {
    let base = incidents_dir();
    let _ = std::fs::create_dir_all(&base);
    let mut id = inc.id.clone();
    let mut n = 2;
    while base.join(&id).exists() {
        id = format!("{}-{}", inc.id, n);
        n += 1;
    }
    inc.id = id;
    let d = base.join(&inc.id);
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(d.join("incident.json"), serde_json::to_string_pretty(&inc).unwrap_or_default());
    let _ = std::fs::write(d.join("report.html"), report::html(&inc));
    if let Some(r) = rec.filter(|r| !r.is_empty()) {
        let _ = r.write_csv(&d.join("sensors.csv"));
    }
    prune(keep);
    inc
}

fn prune(keep: usize) {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(incidents_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    if dirs.len() > keep.max(1) {
        for d in &dirs[..dirs.len() - keep.max(1)] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// Developer aid: analyse the most recent unexpected shutdown / blue screen in the
/// last `days` from the real event log and save it as an incident (no sensor data).
pub fn analyze_history(days: i64) -> Option<PathBuf> {
    let now = now_ms();
    let evs = events::query("System", now - days * 86_400_000, Some(now));
    let last = evs.iter().rev().find(|e| matches!(analysis::classify(e), Some(analysis::Ev::KernelPower { .. }) | Some(analysis::Ev::BugCheck { .. })))?;
    let t = last.time_ms;
    let ctx = query_all(t - 15 * 60_000, t + 5 * 60_000);
    let inc = analysis::build(Inputs { events: &ctx, recording: None, time_ms: t, after_restart: true, dmonitor_crash: None });
    let inc = save_incident(inc, None, 200);
    println!("{}\n{}\n", inc.title, inc.summary);
    for f in &inc.findings {
        println!("[{:?}] {} - {}", f.severity, f.title, f.detail);
    }
    for e in &inc.events {
        println!("  {}  {}: {}", report::local_time(e.time_ms), e.source, e.text);
    }
    Some(report_path(&inc.id))
}

// ------------------------------------------------------------- UI API ----

pub fn list() -> Vec<Incident> {
    let mut v: Vec<Incident> = std::fs::read_dir(incidents_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("incident.json")).ok())
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect();
    v.sort_by(|a, b| b.time_ms.cmp(&a.time_ms));
    v
}

pub fn folder(id: &str) -> PathBuf {
    incidents_dir().join(id)
}

pub fn report_path(id: &str) -> PathBuf {
    folder(id).join("report.html")
}

pub fn set_seen(inc: &Incident) {
    let mut i = inc.clone();
    i.seen = true;
    let _ = std::fs::write(folder(&i.id).join("incident.json"), serde_json::to_string_pretty(&i).unwrap_or_default());
}

pub fn delete(id: &str) {
    if !id.is_empty() && !id.contains(['/', '\\', '.']) {
        let _ = std::fs::remove_dir_all(folder(id));
    }
}

/// Mark this run as cleanly finished (called on normal exit).
pub fn mark_clean() {
    let p = dir().join("session.json");
    if let Some(mut s) = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Session>(&s).ok()) {
        if s.pid == std::process::id() {
            s.clean = true;
            let _ = std::fs::write(&p, serde_json::to_string_pretty(&s).unwrap_or_default());
        }
    }
}

// --------------------------------------------------------- crash hooks ----

static CRASH_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Records DMonitor's own panics and native crashes so the next start can report them.
pub fn install_hooks() {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    let _ = CRASH_DIR.set(d.clone());
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let bt = std::backtrace::Backtrace::force_capture();
        let text = format!(
            "Panic in thread '{}' at {}: {}\nTime: {}\nVersion: {}\n\nBacktrace:\n{}",
            thread,
            loc,
            msg,
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            env!("CARGO_PKG_VERSION"),
            bt
        );
        let _ = std::fs::write(d.join("last_panic.txt"), text);
        prev(info);
    }));
    unsafe {
        windows::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(exception_filter));
    }
}

unsafe extern "system" fn exception_filter(info: *const windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    if let Some(d) = CRASH_DIR.get() {
        let (code, addr) = unsafe {
            info.as_ref()
                .and_then(|i| i.ExceptionRecord.as_ref())
                .map(|r| (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize))
                .unwrap_or((0, 0))
        };
        let _ = std::fs::write(
            d.join("last_exception.txt"),
            format!("Native exception 0x{:08X} at address 0x{:X} (version {})", code, addr, env!("CARGO_PKG_VERSION")),
        );
    }
    0 // EXCEPTION_CONTINUE_SEARCH: let Windows Error Reporting handle it as usual
}
