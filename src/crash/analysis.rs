//! Turns Windows events + the black-box recording into an incident with a
//! plain-language verdict ("likely causes") and the final sensor readings.

use super::events::WinEvent;
use super::recorder::Recording;
use crate::i18n::t;
use crate::model::{HardwareKind, SensorKind, Unit};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Severity {
    Info,
    Warning,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IncidentKind {
    SystemCrash,
    UnexpectedShutdown,
    HardwareError,
    AppCrash,
    GpuReset,
    LowMemory,
    DMonitorCrash,
}

impl IncidentKind {
    pub fn label(self) -> &'static str {
        t(match self {
            IncidentKind::SystemCrash if cfg!(windows) => "Blue screen",
            IncidentKind::SystemCrash => "Kernel panic",
            IncidentKind::UnexpectedShutdown => "Unexpected shutdown",
            IncidentKind::HardwareError => "Hardware error",
            IncidentKind::AppCrash => "App crash",
            IncidentKind::GpuReset => "GPU driver reset",
            IncidentKind::LowMemory => "Out of memory",
            IncidentKind::DMonitorCrash => "DMonitor crash",
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EventLine {
    pub time_ms: i64,
    pub source: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeyStat {
    pub device: String,
    pub name: String,
    pub kind: SensorKind,
    pub unit: Unit,
    pub last: Option<f32>,
    pub max: Option<f32>,
    pub avg: Option<f32>,
    pub max_final: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeySeries {
    pub label: String,
    pub kind: SensorKind,
    pub unit: Unit,
    pub values: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Incident {
    pub id: String,
    pub kind: IncidentKind,
    pub severity: Severity,
    pub time_ms: i64,
    pub detected_ms: i64,
    pub after_restart: bool,
    pub title: String,
    pub summary: String,
    pub findings: Vec<Finding>,
    pub events: Vec<EventLine>,
    pub stats: Vec<KeyStat>,
    pub series: Vec<KeySeries>,
    pub window_start_ms: Option<i64>,
    pub window_end_ms: Option<i64>,
    #[serde(default)]
    pub seen: bool,
}

// ------------------------------------------------------------ events ----

#[derive(Clone, Debug)]
pub enum Ev {
    BugCheck { code: u32, params: String },
    KernelPower { bugcheck: u32, power_button: bool, sleep: bool },
    UnexpectedShutdownLogged,
    CleanShutdown,
    Whea { fatal: bool, detail: String },
    Tdr { driver: String },
    GpuXid { provider: String, id: u32 },
    LiveKernel { code: String },
    AppCrash { app: String, module: String, exception: String, offset: String },
    AppHang { app: String },
    DotNet { text: String },
    CpuLimited,
    LowMemory,
    DiskError { provider: String, id: u32 },
    // Linux and macOS (synthetic events from the journal / diagnostic reports):
    KernelPanic { text: String },
    GpuHang { driver: String, text: String },
    OomKill { process: String },
    CoreDump { app: String, signal: String },
    /// macOS "Previous shutdown cause" (5 = normal shutdown).
    MacShutdown { code: i32 },
}

/// Provider names and ids of the events the Linux and macOS log readers produce.
pub mod unix_ids {
    pub const PROVIDER: &str = "dmonitor-syslog";
    pub const MCE_CORRECTED: u32 = 1;
    pub const MCE_FATAL: u32 = 2;
    pub const NV_XID: u32 = 3;
    pub const GPU_HANG: u32 = 4;
    pub const THROTTLE: u32 = 5;
    pub const OOM: u32 = 6;
    pub const DISK_ERROR: u32 = 7;
    pub const PANIC: u32 = 8;
    pub const CORE_DUMP: u32 = 9;
    pub const CLEAN_SHUTDOWN: u32 = 10;
    pub const UNEXPECTED_SHUTDOWN: u32 = 11;
    pub const MAC_SHUTDOWN_CAUSE: u32 = 12;
}

pub fn classify(e: &WinEvent) -> Option<Ev> {
    let p = e.provider.as_str();
    let pl = p.to_ascii_lowercase();
    Some(match (pl.as_str(), e.id) {
        ("microsoft-windows-wer-systemerrorreporting", 1001) | ("bugcheck", 1001) => {
            let raw = e.field("param1", 0).unwrap_or("").to_string();
            let code = parse_hex(raw.split_whitespace().next().unwrap_or(""));
            Ev::BugCheck { code, params: raw }
        }
        ("microsoft-windows-kernel-power", 41) => Ev::KernelPower {
            bugcheck: e.get("BugcheckCode").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) as u32,
            power_button: e.get("LongPowerButtonPressDetected").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false),
            sleep: e.get("SleepInProgress").map(|v| v != "0" && !v.eq_ignore_ascii_case("false")).unwrap_or(false),
        },
        ("eventlog", 6008) => Ev::UnexpectedShutdownLogged,
        ("eventlog", 6006) | ("user32", 1074) | ("microsoft-windows-kernel-general", 13) => Ev::CleanShutdown,
        ("microsoft-windows-whea-logger", id) if matches!(id, 1 | 18 | 20 | 46) => Ev::Whea { fatal: true, detail: whea_detail(e) },
        ("microsoft-windows-whea-logger", id) if matches!(id, 17 | 19 | 47) => Ev::Whea { fatal: false, detail: whea_detail(e) },
        ("display", 4101) => Ev::Tdr { driver: e.pos(0).unwrap_or("display driver").to_string() },
        ("nvlddmkm", id) if matches!(id, 13 | 14 | 153 | 109) => Ev::GpuXid { provider: p.to_string(), id },
        ("windows error reporting", 1001) => {
            let name = e.field("EventName", 2).unwrap_or("");
            match name {
                "LiveKernelEvent" => Ev::LiveKernel { code: e.field("P1", 5).unwrap_or("").to_string() },
                "BlueScreen" => Ev::BugCheck {
                    code: parse_hex(e.field("P1", 5).unwrap_or("")),
                    params: e.field("P1", 5).unwrap_or("").to_string(),
                },
                _ => return None,
            }
        }
        ("application error", 1000) => Ev::AppCrash {
            app: e.field("AppName", 0).unwrap_or("?").to_string(),
            module: e.field("ModuleName", 3).unwrap_or("?").to_string(),
            exception: e.field("ExceptionCode", 6).unwrap_or("").to_string(),
            offset: e.field("FaultingOffset", 7).unwrap_or("").to_string(),
        },
        ("application hang", 1002) => Ev::AppHang { app: e.field("AppName", 0).unwrap_or("?").to_string() },
        (".net runtime", 1026) => Ev::DotNet { text: e.pos(0).unwrap_or("").chars().take(400).collect() },
        ("microsoft-windows-kernel-processor-power", 37) => Ev::CpuLimited,
        ("microsoft-windows-resource-exhaustion-detector", 2004) => Ev::LowMemory,
        ("disk", id) | ("stornvme", id) if matches!(id, 7 | 11 | 51 | 153) => Ev::DiskError { provider: p.to_string(), id },
        ("ntfs", 55) => Ev::DiskError { provider: p.to_string(), id: 55 },
        (unix_ids::PROVIDER, id) => {
            use unix_ids::*;
            let text = || e.get("text").unwrap_or("").to_string();
            match id {
                MCE_CORRECTED => Ev::Whea { fatal: false, detail: text() },
                MCE_FATAL => Ev::Whea { fatal: true, detail: text() },
                NV_XID => Ev::GpuXid { provider: "NVRM Xid".into(), id: e.get("xid").and_then(|v| v.parse().ok()).unwrap_or(0) },
                GPU_HANG => Ev::GpuHang { driver: e.get("driver").unwrap_or("GPU").to_string(), text: text() },
                THROTTLE => Ev::CpuLimited,
                OOM => Ev::OomKill { process: e.get("process").unwrap_or("?").to_string() },
                DISK_ERROR => Ev::DiskError { provider: e.get("device").unwrap_or("disk").to_string(), id: 0 },
                PANIC => Ev::KernelPanic { text: text() },
                CORE_DUMP => Ev::CoreDump { app: e.get("app").unwrap_or("?").to_string(), signal: e.get("signal").unwrap_or("").to_string() },
                CLEAN_SHUTDOWN => Ev::CleanShutdown,
                UNEXPECTED_SHUTDOWN => Ev::UnexpectedShutdownLogged,
                MAC_SHUTDOWN_CAUSE => {
                    let code = e.get("code").and_then(|v| v.parse().ok()).unwrap_or(0);
                    if code == 5 {
                        Ev::CleanShutdown
                    } else {
                        Ev::MacShutdown { code }
                    }
                }
                _ => return None,
            }
        }
        _ => return None,
    })
}

fn hw_error_title() -> &'static str {
    if cfg!(windows) {
        t("Fatal hardware error (WHEA)")
    } else {
        t("Fatal hardware error (machine check)")
    }
}

/// A short hint for the signal a Unix program died from.
pub fn signal_info(sig: &str) -> &'static str {
    let s = sig.to_ascii_uppercase();
    if s.contains("SEGV") || s.contains("BUS") || s.contains("BAD_ACCESS") {
        "Invalid memory access: usually a bug in the program or a plugin; with many different programs crashing like this, test the RAM."
    } else if s.contains("ABRT") || s.contains("CRASH") {
        "The program stopped itself after detecting an internal error."
    } else if s.contains("ILL") || s.contains("BAD_INSTRUCTION") {
        "Illegal instruction: a bug, or a program built for a newer CPU."
    } else if s.contains("FPE") || s.contains("ARITHMETIC") {
        "Arithmetic error (such as a division by zero) in the program."
    } else {
        "If it happens again, update or reinstall the program."
    }
}

/// What a macOS shutdown cause code means (the codes Apple's kernel logs at boot).
pub fn mac_shutdown_info(code: i32) -> &'static str {
    match code {
        3 => "the power button was held down to force the Mac off",
        0 => "the power was lost (or the battery ran completely empty)",
        -3 | -71 | -74 | -86 | -95 | -100 => "a temperature sensor exceeded its limit (thermal protection)",
        -60 | -103 | -104 => "a battery or power problem",
        -62 | -128 => "a watchdog: the system froze and was restarted",
        _ => "an unexpected cause",
    }
}

/// Events that open a new incident while DMonitor is running.
pub fn is_trigger(ev: &Ev) -> bool {
    matches!(
        ev,
        Ev::AppCrash { .. }
            | Ev::Tdr { .. }
            | Ev::GpuXid { .. }
            | Ev::LiveKernel { .. }
            | Ev::LowMemory
            | Ev::Whea { fatal: true, .. }
            | Ev::BugCheck { .. }
            | Ev::KernelPanic { .. }
            | Ev::GpuHang { .. }
            | Ev::OomKill { .. }
            | Ev::CoreDump { .. }
    )
}

fn is_gpu_live_kernel(code: &str) -> bool {
    matches!(code.to_ascii_lowercase().as_str(), "141" | "117" | "1b0" | "193")
}

fn whea_detail(e: &WinEvent) -> String {
    let mut parts = Vec::new();
    for key in ["ErrorSource", "ErrorType", "Component", "PrimaryDeviceName", "ApicId", "MCABank", "Length"] {
        if let Some(v) = e.get(key) {
            if !v.is_empty() && key != "Length" {
                parts.push(format!("{} {}", key, v));
            }
        }
    }
    parts.join(", ")
}

fn parse_hex(s: &str) -> u32 {
    let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(t.split(|c: char| !c.is_ascii_hexdigit()).next().unwrap_or("0"), 16).unwrap_or(0) as u32
}

/// Stop code name and the (English) hint; translate the hint with `t` where it is shown.
pub fn bugcheck_info(code: u32) -> (&'static str, &'static str) {
    const GPU: &str = "Graphics driver or GPU: update or clean-install the GPU driver, undo GPU overclock/undervolt, check GPU temperatures and power.";
    const HW: &str = "Hardware instability: CPU/RAM overclock or undervolt, too low voltage, overheating, or a failing component.";
    const MEM: &str = "RAM or a faulty driver: test memory (Windows Memory Diagnostic / MemTest86), reset XMP, update drivers.";
    const DISK: &str = "Storage: check SSD health and firmware, the storage driver and cabling.";
    const POWER: &str = "A driver failed a sleep/wake (power) transition: update chipset, GPU, Wi-Fi and storage drivers.";
    const DRIVER: &str = "A driver bug: the crash dump names the module; update or remove recently installed drivers.";
    match code {
        0x0A => ("IRQL_NOT_LESS_OR_EQUAL", MEM),
        0x19 => ("BAD_POOL_HEADER", MEM),
        0x1A => ("MEMORY_MANAGEMENT", MEM),
        0x1E => ("KMODE_EXCEPTION_NOT_HANDLED", DRIVER),
        0x24 => ("NTFS_FILE_SYSTEM", DISK),
        0x3B => ("SYSTEM_SERVICE_EXCEPTION", DRIVER),
        0x50 => ("PAGE_FAULT_IN_NONPAGED_AREA", MEM),
        0x77 => ("KERNEL_STACK_INPAGE_ERROR", DISK),
        0x7A => ("KERNEL_DATA_INPAGE_ERROR", DISK),
        0x7E => ("SYSTEM_THREAD_EXCEPTION_NOT_HANDLED", DRIVER),
        0x7F => ("UNEXPECTED_KERNEL_MODE_TRAP", HW),
        0x9F => ("DRIVER_POWER_STATE_FAILURE", POWER),
        0xA0 => ("INTERNAL_POWER_ERROR", POWER),
        0xBE => ("ATTEMPTED_WRITE_TO_READONLY_MEMORY", MEM),
        0xC2 => ("BAD_POOL_CALLER", MEM),
        0xC4 => ("DRIVER_VERIFIER_DETECTED_VIOLATION", DRIVER),
        0xD1 => ("DRIVER_IRQL_NOT_LESS_OR_EQUAL", DRIVER),
        0xEF => ("CRITICAL_PROCESS_DIED", "A critical Windows process died: check the disk and system files (sfc /scannow, chkdsk)."),
        0xF4 => ("CRITICAL_OBJECT_TERMINATION", DISK),
        0xFC => ("ATTEMPTED_EXECUTE_OF_NOEXECUTE_MEMORY", MEM),
        0x101 => ("CLOCK_WATCHDOG_TIMEOUT", HW),
        0x109 => ("CRITICAL_STRUCTURE_CORRUPTION", MEM),
        0x10E => ("VIDEO_MEMORY_MANAGEMENT_INTERNAL", GPU),
        0x113 => ("VIDEO_DXGKRNL_FATAL_ERROR", GPU),
        0x116 => ("VIDEO_TDR_FAILURE", GPU),
        0x117 => ("VIDEO_TDR_TIMEOUT_DETECTED", GPU),
        0x119 => ("VIDEO_SCHEDULER_INTERNAL_ERROR", GPU),
        0x124 => ("WHEA_UNCORRECTABLE_ERROR", HW),
        0x133 => ("DPC_WATCHDOG_VIOLATION", "A driver stalled the system: update storage/chipset drivers and SSD firmware."),
        0x139 => ("KERNEL_SECURITY_CHECK_FAILURE", DRIVER),
        0x13A => ("KERNEL_MODE_HEAP_CORRUPTION", DRIVER),
        0x14F => ("PDC_WATCHDOG_TIMEOUT", POWER),
        0x154 => ("UNEXPECTED_STORE_EXCEPTION", DISK),
        _ => ("UNKNOWN_BUGCHECK", "Look up the stop code; the crash dump (C:\\Windows\\Minidump) names the faulting driver."),
    }
}

fn exception_info(code: &str) -> &'static str {
    match code.trim().to_ascii_lowercase().trim_start_matches("0x") {
        "c0000005" => "Access violation: the program touched invalid memory (a bug in the app, a mod/overlay or a driver).",
        "c0000409" => "Stack buffer overrun / fail-fast: the program aborted itself after detecting corruption.",
        "c000001d" => "Illegal instruction: often an unstable CPU overclock/undervolt, or a CPU feature the app expects but is missing.",
        "c0000374" => "Heap corruption: memory got corrupted (app bug, overlay/injector, or unstable RAM).",
        "c00000fd" => "Stack overflow inside the program.",
        "80000003" => "Breakpoint: the program crashed deliberately (assertion / anti-tamper).",
        "e06d7363" => "Unhandled C++ exception inside the program.",
        "c0000006" => "In-page error: the file could not be read from disk (storage problem).",
        "c0000096" => "Privileged instruction executed (program bug or corruption).",
        "c000041d" => "Fatal exception during a user callback (usually a bug in the app or a hooked DLL).",
        "c0000142" => "The program could not start (DLL initialization failed).",
        _ => "Software exception inside the program.",
    }
}

fn module_hint(module: &str) -> Option<&'static str> {
    let m = module.to_ascii_lowercase();
    Some(if m.starts_with("nvwgf2um") || m.starts_with("nvoglv") || m.starts_with("nvd3dum") || m.starts_with("nvcuda") || m.starts_with("nvlddmkm") {
        "The faulting module belongs to the NVIDIA graphics driver: try a clean driver reinstall, a different driver version, and stock GPU clocks."
    } else if m.starts_with("atidxx") || m.starts_with("amdxx") || m.starts_with("atio6axx") || m.starts_with("amdvlk") {
        "The faulting module belongs to the AMD graphics driver."
    } else if m.starts_with("igd") || m.starts_with("igc") || m.starts_with("ig9") {
        "The faulting module belongs to the Intel graphics driver."
    } else if m == "ntdll.dll" {
        "ntdll.dll usually means heap or memory corruption inside the program (or an injected DLL / overlay)."
    } else if m == "kernelbase.dll" {
        "KERNELBASE.dll means the program raised an error it did not handle (software problem)."
    } else if m.starts_with("d3d") || m == "dxgi.dll" {
        "The crash happened in DirectX: often a graphics driver or overlay problem."
    } else if m == "ucrtbase.dll" || m.starts_with("msvcr") || m.starts_with("vcruntime") {
        "C runtime abort: reinstall the Visual C++ runtime or the program."
    } else {
        return None;
    })
}

/// Event line for the report: (source, text). Sources that name a Windows event
/// provider stay as they are; the text is in the current UI language.
pub fn describe(ev: &Ev) -> (String, String) {
    match ev {
        Ev::BugCheck { code, params } => {
            let (name, _) = bugcheck_info(*code);
            (t("Blue screen").into(), tr!("Stop code 0x{} {} ({})", format!("{:08X}", code), name, params))
        }
        Ev::KernelPower { bugcheck, power_button, sleep } => (
            "Kernel-Power 41".into(),
            tr!(
                "The system rebooted without cleanly shutting down{}{}{}",
                if *bugcheck != 0 { tr!(" (bugcheck 0x{})", format!("{:X}", bugcheck)) } else { String::new() },
                if *power_button { t("; the power button was held down") } else { "" },
                if *sleep { t("; it happened during sleep") } else { "" }
            ),
        ),
        Ev::UnexpectedShutdownLogged => ("EventLog 6008".into(), t("The previous system shutdown was unexpected").into()),
        Ev::CleanShutdown => (t("Shutdown").into(), t("Windows shut down or restarted normally").into()),
        Ev::Whea { fatal, detail } => {
            let suffix = if detail.is_empty() { String::new() } else { format!(": {}", detail) };
            (if cfg!(windows) { "WHEA" } else { "MCE" }.into(), if *fatal { tr!("Fatal hardware error reported{}", suffix) } else { tr!("Corrected hardware error reported{}", suffix) })
        }
        Ev::Tdr { driver } => ("Display 4101".into(), tr!("Display driver {} stopped responding and was recovered", driver)),
        Ev::GpuXid { provider, id } => (format!("{} {}", provider, id), t("The GPU driver reported an error (Xid)").into()),
        Ev::LiveKernel { code } => (
            "LiveKernelEvent".into(),
            tr!(
                "Windows recorded a live kernel event {}{}",
                code,
                match code.to_ascii_lowercase().as_str() {
                    "141" => t(" (GPU engine timeout: the graphics card hung and was reset)"),
                    "117" => t(" (graphics driver timeout)"),
                    "1b0" => t(" (graphics driver failure: the GPU driver crashed and was restarted)"),
                    "193" => t(" (DirectX graphics kernel live dump)"),
                    "15f" => t(" (connected-standby watchdog)"),
                    "1a1" | "1a8" => t(" (desktop / win32k watchdog)"),
                    "144" => t(" (USB 3 driver problem)"),
                    _ => "",
                }
            ),
        ),
        Ev::AppCrash { app, module, exception, offset } => (
            "Application Error".into(),
            tr!("{} crashed in {} (exception {}, offset {})", app, module, exception, offset),
        ),
        Ev::AppHang { app } => ("Application Hang".into(), tr!("{} stopped responding and was closed", app)),
        Ev::DotNet { text } => (".NET Runtime".into(), text.clone()),
        Ev::CpuLimited => ("Processor-Power 37".into(), t("Firmware limited the CPU speed (thermal or power throttling)").into()),
        Ev::LowMemory => ("Resource-Exhaustion".into(), t("Windows ran low on virtual memory").into()),
        Ev::DiskError { provider, id } => (if *id == 0 { provider.clone() } else { format!("{} {}", provider, id) }, t("A storage error was logged").into()),
        Ev::KernelPanic { text } => (t("Kernel panic").into(), if text.is_empty() { t("The kernel stopped with a fatal error").into() } else { text.clone() }),
        Ev::GpuHang { driver, text } => (driver.clone(), if text.is_empty() { t("The GPU stopped responding and was reset").into() } else { text.clone() }),
        Ev::OomKill { process } => (t("Out of memory").into(), tr!("The kernel ran out of memory and ended {}", process)),
        Ev::CoreDump { app, signal } => (
            if cfg!(target_os = "macos") { "Crash report".into() } else { "systemd-coredump".into() },
            if signal.is_empty() { tr!("{} crashed", app) } else { tr!("{} crashed ({})", app, signal) },
        ),
        Ev::MacShutdown { code } => ("Shutdown cause".into(), tr!("Previous shutdown cause {}: {}", code, t(mac_shutdown_info(*code)))),
    }
}

// -------------------------------------------------------- recording ----

struct Col {
    idx: usize,
    label: String,
}

fn find_cols(rec: &Recording, pred: impl Fn(&super::recorder::ColumnMeta) -> bool) -> Vec<Col> {
    rec.columns
        .iter()
        .enumerate()
        .filter(|(_, c)| pred(c))
        .map(|(i, c)| Col { idx: i, label: format!("{} › {}", short(&c.hw), c.name) })
        .collect()
}

fn short(s: &str) -> String {
    let t: String = s.chars().take(26).collect();
    if s.chars().count() > 26 {
        format!("{}…", t.trim_end())
    } else {
        t
    }
}

fn stats_of(vals: &[f32]) -> (Option<f32>, Option<f32>, Option<f32>) {
    let v: Vec<f32> = vals.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return (None, None, None);
    }
    let max = v.iter().cloned().fold(f32::MIN, f32::max);
    let avg = v.iter().sum::<f32>() / v.len() as f32;
    (v.last().copied(), Some(max), Some(avg))
}

struct Window<'a> {
    rec: &'a Recording,
    full: usize,  // first row of the analysed window
    fin: usize,   // first row of the final 30 s
    last60: usize,
}

impl Window<'_> {
    fn vals(&self, col: usize, from: usize) -> Vec<f32> {
        self.rec.values[from..].iter().map(|r| r.get(col).copied().unwrap_or(f32::NAN)).collect()
    }
    fn max(&self, col: usize, from: usize) -> Option<f32> {
        stats_of(&self.vals(col, from)).1
    }
    fn avg(&self, col: usize, from: usize) -> Option<f32> {
        stats_of(&self.vals(col, from)).2
    }
    fn min(&self, col: usize, from: usize) -> Option<f32> {
        self.vals(col, from).into_iter().filter(|x| x.is_finite()).reduce(f32::min)
    }
}

fn by_id_suffix(rec: &Recording, suffix: &str) -> Option<usize> {
    rec.columns.iter().position(|c| c.id.ends_with(suffix))
}

fn hottest(w: &Window, cols: &[Col], from: usize) -> Option<(String, f32)> {
    cols.iter().filter_map(|c| w.max(c.idx, from).map(|v| (c.label.clone(), v))).max_by(|a, b| a.1.total_cmp(&b.1))
}

fn sensor_findings(rec: &Recording, end_ms: i64, out: &mut Vec<Finding>) -> (Vec<KeyStat>, Vec<KeySeries>) {
    let w = Window {
        rec,
        full: rec.first_row_since(end_ms - 5 * 60_000),
        fin: rec.first_row_since(end_ms - 30_000),
        last60: rec.first_row_since(end_ms - 60_000),
    };
    let mut warnings = 0;
    let push = |out: &mut Vec<Finding>, s: Severity, t: String, d: String, warnings: &mut i32| {
        if s >= Severity::Warning {
            *warnings += 1;
        }
        out.push(Finding { severity: s, title: t, detail: d });
    };

    let cpu_temps = find_cols(rec, |c| {
        c.kind == SensorKind::Temperature && (c.hw_kind == HardwareKind::Cpu || c.id.ends_with("/atk_cpu"))
    });
    let gpu_temps = find_cols(rec, |c| c.kind == SensorKind::Temperature && c.hw_kind == HardwareKind::Gpu);
    let ssd_temps = find_cols(rec, |c| c.kind == SensorKind::Temperature && c.hw_kind == HardwareKind::Storage);

    // Whole numbers for the texts (placeholders take no format specs).
    let n0 = |v: f32| format!("{:.0}", v);

    // --- temperatures
    if let Some((name, t)) = hottest(&w, &cpu_temps, w.fin) {
        let peak = hottest(&w, &cpu_temps, w.full).map(|x| x.1).unwrap_or(t);
        if t >= 95.0 {
            push(out, Severity::Critical, tr!("CPU was overheating ({} °C)", n0(t)),
                tr!("{} reached {} °C in the last 30 s (5-min peak {} °C). Intel CPUs throttle hard at ~100 °C; overheating can cause freezes and shutdowns. Clean the fans/heatsink, check the cooler mount and thermal paste, use a cooler power profile.", name, n0(t), n0(peak)), &mut warnings);
        } else if t >= 90.0 {
            push(out, Severity::Warning, tr!("CPU was running very hot ({} °C)", n0(t)),
                tr!("{} was at {} °C right before the event (5-min peak {} °C).", name, n0(t), n0(peak)), &mut warnings);
        }
        if let Some(lo) = cpu_temps.iter().filter_map(|c| w.min(c.idx, w.last60)).reduce(f32::min) {
            if t - lo >= 20.0 {
                push(out, Severity::Info, crate::i18n::t("CPU temperature jumped quickly").into(),
                    tr!("It rose by {} °C within the last minute (sudden heavy load).", n0(t - lo)), &mut warnings);
            }
        }
    }
    if let Some((name, t)) = hottest(&w, &gpu_temps, w.fin) {
        if t >= 88.0 {
            push(out, Severity::Critical, tr!("GPU was overheating ({} °C)", n0(t)),
                tr!("{} reached {} °C in the last 30 s. Improve airflow, clean the cooler, lower the GPU power limit.", name, n0(t)), &mut warnings);
        } else if t >= 83.0 {
            push(out, Severity::Warning, tr!("GPU was hot ({} °C)", n0(t)), tr!("{} was at {} °C right before the event.", name, n0(t)), &mut warnings);
        }
    }
    if let Some((name, t)) = hottest(&w, &ssd_temps, w.fin) {
        if t >= 80.0 {
            push(out, Severity::Critical, tr!("SSD was overheating ({} °C)", n0(t)), tr!("{} at {} °C: NVMe drives throttle or drop out when this hot.", name, n0(t)), &mut warnings);
        } else if t >= 72.0 {
            push(out, Severity::Warning, tr!("SSD was hot ({} °C)", n0(t)), tr!("{} at {} °C (thermal throttling range).", name, n0(t)), &mut warnings);
        }
    }

    // --- GPU limits
    if let Some(c) = by_id_suffix(rec, "/Performance/thermal") {
        if w.max(c, w.fin).unwrap_or(0.0) >= 0.5 {
            push(out, Severity::Warning, t("GPU was thermally throttling").into(), t("The NVIDIA driver reported a thermal slowdown in the last 30 s.").into(), &mut warnings);
        }
    }
    if let (Some(p), Some(l)) = (by_id_suffix(rec, "/Power/gpu"), by_id_suffix(rec, "/Power/limit")) {
        if let (Some(pw), Some(lim)) = (w.max(p, w.fin), w.max(l, w.fin)) {
            if lim > 0.0 && pw >= lim * 0.97 {
                push(out, Severity::Info, tr!("GPU was at its power limit ({} / {} W)", n0(pw), n0(lim)),
                    t("Full power draw right before a crash can point at power delivery (PSU / charger) or an unstable GPU overclock.").into(), &mut warnings);
            }
        }
    }

    // --- CPU throttling (clock drop under load)
    if let (Some(clk), Some(load)) = (by_id_suffix(rec, "cpu/Clock/cores"), by_id_suffix(rec, "cpu/Utilization/total")) {
        if let (Some(peak), Some(fin), Some(l)) = (w.max(clk, w.full), w.avg(clk, w.fin), w.avg(load, w.fin)) {
            if l > 50.0 && peak > 0.0 && fin < peak * 0.7 {
                push(out, Severity::Warning, t("CPU clocks dropped under load").into(),
                    tr!("Average clock fell to {} MHz (peak {} MHz) while the CPU was {}% busy: thermal or power throttling.", n0(fin), n0(peak), n0(l)), &mut warnings);
            }
        }
    }

    // --- memory
    if let Some(c) = by_id_suffix(rec, "memory/Utilization/vload") {
        if let Some(v) = w.max(c, w.fin) {
            if v >= 95.0 {
                push(out, Severity::Critical, tr!("Out of memory (commit {}%)", n0(v)),
                    t("The commit charge hit the limit: programs crash when they cannot allocate memory. Close memory-hungry apps or enlarge the page file.").into(), &mut warnings);
            }
        }
    }
    if let Some(c) = by_id_suffix(rec, "memory/Utilization/load") {
        if let Some(v) = w.max(c, w.fin) {
            if v >= 95.0 {
                push(out, Severity::Warning, tr!("RAM almost full ({}%)", n0(v)), t("Physical memory was nearly exhausted.").into(), &mut warnings);
            }
        }
    }
    for c in find_cols(rec, |c| c.id.ends_with("/Utilization/vram") && c.hw_kind == HardwareKind::Gpu) {
        if let Some(v) = w.max(c.idx, w.fin) {
            if v >= 97.0 {
                push(out, Severity::Warning, tr!("VRAM full ({}%)", n0(v)), tr!("{}: games can crash when video memory runs out; lower texture settings.", c.label), &mut warnings);
            }
        }
    }

    // --- battery
    if let Some(c) = by_id_suffix(rec, "/Level/charge") {
        if let Some(v) = stats_of(&w.vals(c, w.fin)).0 {
            if v <= 5.0 {
                push(out, Severity::Critical, tr!("Battery was empty ({}%)", n0(v)), t("The laptop most likely shut down because the battery ran out.").into(), &mut warnings);
            } else if v <= 10.0 {
                push(out, Severity::Warning, tr!("Battery very low ({}%)", n0(v)), t("Charge was almost depleted.").into(), &mut warnings);
            }
        }
    }

    // --- fans
    let hot_cpu = hottest(&w, &cpu_temps, w.fin).map(|x| x.1).unwrap_or(0.0);
    for c in find_cols(rec, |c| c.kind == SensorKind::Fan && c.name.to_ascii_lowercase().contains("cpu")) {
        if hot_cpu >= 80.0 && w.max(c.idx, w.fin) == Some(0.0) {
            push(out, Severity::Warning, t("CPU fan was not spinning").into(), tr!("{} read 0 RPM while the CPU was at {} °C.", c.label, n0(hot_cpu)), &mut warnings);
        }
    }

    // --- load context
    let cpu_load = by_id_suffix(rec, "cpu/Utilization/total").and_then(|c| w.avg(c, w.fin));
    let gpu_load = rec.columns.iter().position(|c| c.hw_kind == HardwareKind::Gpu && c.id.ends_with("/Utilization/gpu")).and_then(|c| w.avg(c, w.fin));
    if cpu_load.is_some() || gpu_load.is_some() {
        let busy = cpu_load.unwrap_or(0.0) > 60.0 || gpu_load.unwrap_or(0.0) > 60.0;
        push(
            out,
            Severity::Info,
            if busy { t("The system was under heavy load").into() } else { t("The system was mostly idle").into() },
            tr!(
                "Average load in the last 30 s: CPU {}, GPU {}. {}",
                cpu_load.map(|v| format!("{:.0}%", v)).unwrap_or("–".into()),
                gpu_load.map(|v| format!("{:.0}%", v)).unwrap_or("–".into()),
                if busy {
                    t("Crashes under load point at heat, power delivery or an unstable overclock/undervolt.")
                } else {
                    t("Crashes at idle point more at drivers, sleep/power transitions or software.")
                }
            ),
            &mut warnings,
        );
    }

    if warnings == 0 {
        out.push(Finding {
            severity: Severity::Info,
            title: t("Sensor data looked normal").into(),
            detail: t("Temperatures, memory and limits stayed in a healthy range until the end, so overheating or running out of memory is unlikely. Look at drivers and software first.").into(),
        });
    }

    // --- key stats + series
    let mut keys: Vec<usize> = Vec::new();
    let mut add = |i: Option<usize>| {
        if let Some(i) = i {
            if !keys.contains(&i) {
                keys.push(i);
            }
        }
    };
    for c in cpu_temps.iter().chain(&gpu_temps) {
        add(Some(c.idx));
    }
    for suf in ["cpu/Power/package", "/Power/gpu", "cpu/Clock/cores", "cpu/Utilization/total"] {
        add(by_id_suffix(rec, suf));
    }
    for (i, c) in rec.columns.iter().enumerate() {
        if c.hw_kind == HardwareKind::Gpu && (c.id.ends_with("/Utilization/gpu") || c.id.ends_with("/Clock/graphics") || c.id.ends_with("/Utilization/vram")) {
            add(Some(i));
        }
    }
    for c in find_cols(rec, |c| c.kind == SensorKind::Fan) {
        add(Some(c.idx));
    }
    for suf in ["memory/Utilization/load", "memory/Utilization/vload", "/Level/charge", "/Power/rate"] {
        add(by_id_suffix(rec, suf));
    }
    for c in &ssd_temps {
        add(Some(c.idx));
    }
    for (i, c) in rec.columns.iter().enumerate() {
        if c.kind == SensorKind::Temperature {
            add(Some(i));
        }
    }
    let mut stats = Vec::new();
    let mut series = Vec::new();
    for &i in keys.iter().take(28) {
        let c = &rec.columns[i];
        let all = w.vals(i, w.full);
        let (last, max, avg) = stats_of(&all);
        if last.is_none() && max.is_none() {
            continue;
        }
        stats.push(KeyStat {
            device: c.hw.clone(),
            name: c.name.clone(),
            kind: c.kind,
            unit: c.unit,
            last,
            max,
            avg,
            max_final: w.max(i, w.fin),
        });
        if series.len() < 12 && matches!(c.kind, SensorKind::Temperature | SensorKind::Power | SensorKind::Utilization | SensorKind::Clock | SensorKind::Fan) {
            series.push(KeySeries { label: format!("{} › {}", short(&c.hw), c.name), kind: c.kind, unit: c.unit, values: all });
        }
    }
    (stats, series)
}

// ---------------------------------------------------------- building ----

pub struct Inputs<'a> {
    pub events: &'a [WinEvent],
    pub recording: Option<&'a Recording>,
    /// Best estimate of when it happened (last sample for crashes found after a restart).
    pub time_ms: i64,
    pub after_restart: bool,
    pub dmonitor_crash: Option<String>,
}

pub fn build(inp: Inputs) -> Incident {
    let classified: Vec<(&WinEvent, Ev)> = inp.events.iter().filter_map(|e| classify(e).map(|c| (e, c))).collect();
    let mut findings = Vec::new();
    let mut events = Vec::new();
    for (e, c) in &classified {
        if matches!(c, Ev::CleanShutdown) {
            continue;
        }
        let (src, text) = describe(c);
        events.push(EventLine { time_ms: e.time_ms, source: src, text });
    }

    let bugcheck = classified.iter().find_map(|(_, c)| match c {
        Ev::BugCheck { code, .. } if *code != 0 => Some(*code),
        Ev::KernelPower { bugcheck, .. } if *bugcheck != 0 => Some(*bugcheck),
        _ => None,
    });
    let kp = classified.iter().find_map(|(_, c)| match c {
        Ev::KernelPower { power_button, sleep, .. } => Some((*power_button, *sleep)),
        _ => None,
    });
    let mac_cause = classified.iter().find_map(|(_, c)| match c {
        Ev::MacShutdown { code } => Some(*code),
        _ => None,
    });
    let unexpected = kp.is_some() || mac_cause.is_some() || classified.iter().any(|(_, c)| matches!(c, Ev::UnexpectedShutdownLogged));
    let panic = classified.iter().find_map(|(_, c)| match c {
        Ev::KernelPanic { text } => Some(text.clone()),
        _ => None,
    });
    let core_dump = classified.iter().find_map(|(_, c)| match c {
        Ev::CoreDump { app, signal } => Some((app.clone(), signal.clone())),
        _ => None,
    });
    let oom = classified.iter().find_map(|(_, c)| match c {
        Ev::OomKill { process } => Some(process.clone()),
        _ => None,
    });
    let whea_fatal = classified.iter().find_map(|(_, c)| match c {
        Ev::Whea { fatal: true, detail } => Some(detail.clone()),
        _ => None,
    });
    let app = classified.iter().find_map(|(_, c)| match c {
        Ev::AppCrash { app, module, exception, .. } => Some((app.clone(), module.clone(), exception.clone())),
        _ => None,
    });
    let gpu_reset = classified.iter().any(|(_, c)| matches!(c, Ev::Tdr { .. } | Ev::GpuXid { .. } | Ev::GpuHang { .. }))
        || classified.iter().any(|(_, c)| matches!(c, Ev::LiveKernel { code } if is_gpu_live_kernel(code)));
    let low_mem = classified.iter().any(|(_, c)| matches!(c, Ev::LowMemory | Ev::OomKill { .. }));

    let (kind, title) = if let Some(code) = bugcheck {
        let (name, hint) = bugcheck_info(code);
        let hex = format!("{:X}", code);
        findings.push(Finding { severity: Severity::Critical, title: tr!("Blue screen: {} (0x{})", name, hex), detail: t(hint).into() });
        (IncidentKind::SystemCrash, tr!("Blue screen 0x{} {}", hex, name))
    } else if let Some(text) = panic.clone() {
        findings.push(Finding {
            severity: Severity::Critical,
            title: t("Kernel panic").into(),
            detail: tr!(
                "The operating system stopped with a fatal error{}. Typical causes: a faulty driver or kernel module, unstable overclock/undervolt, failing RAM, or overheating.",
                if text.is_empty() { String::new() } else { format!(" ({})", text.chars().take(200).collect::<String>()) }
            ),
        });
        (IncidentKind::SystemCrash, t("Kernel panic").into())
    } else if let Some(detail) = whea_fatal.clone() {
        findings.push(Finding {
            severity: Severity::Critical,
            title: hw_error_title().into(),
            detail: tr!("The CPU or a PCIe device reported an uncorrectable error{}. Typical causes: unstable overclock/undervolt, overheating, insufficient voltage, failing hardware.", if detail.is_empty() { String::new() } else { format!(" ({})", detail) }),
        });
        (IncidentKind::HardwareError, hw_error_title().into())
    } else if unexpected && inp.after_restart {
        let (pb, sleep) = kp.unwrap_or((mac_cause == Some(3), false));
        let detail = if let Some(code) = mac_cause.filter(|&c| c != 3) {
            tr!("macOS recorded shutdown cause {}: {}.", code, t(mac_shutdown_info(code)))
        } else if pb {
            t("The power button was held down to force the PC off, so the system had most likely frozen. Freezes come from overheating, unstable overclock/undervolt, failing RAM/SSD or a driver hang.").to_string()
        } else if sleep {
            t("The PC died while entering or leaving sleep. Usually a driver or firmware (BIOS) problem; update chipset/GPU drivers and the BIOS.").to_string()
        } else if cfg!(windows) {
            t("Windows restarted without a blue screen and without shutting down: the power was cut or the PC hard-reset. Causes: power loss, PSU / charger / battery problems, overheating protection, or a hard freeze followed by a reset.").to_string()
        } else {
            t("The system restarted without a kernel panic and without shutting down: the power was cut or the computer hard-reset. Causes: power loss, PSU / charger / battery problems, overheating protection, or a hard freeze followed by a reset.").to_string()
        };
        findings.push(Finding { severity: Severity::Critical, title: t("The PC turned off unexpectedly").into(), detail });
        (
            IncidentKind::UnexpectedShutdown,
            if pb {
                t("Forced power-off after a freeze").into()
            } else if cfg!(windows) {
                t("Unexpected shutdown (no blue screen)").into()
            } else {
                t("Unexpected shutdown").into()
            },
        )
    } else if let Some((a, sig)) = core_dump.clone() {
        findings.push(Finding {
            severity: Severity::Warning,
            title: tr!("{} crashed", a),
            detail: if sig.is_empty() {
                t("The program ended abnormally. If it happens again, update or reinstall it; a crash right after a driver or system update points at that update.").into()
            } else {
                tr!("The program ended with {}. {}", sig, t(signal_info(&sig)))
            },
        });
        (IncidentKind::AppCrash, tr!("{} crashed", a))
    } else if let Some((a, m, x)) = app.clone() {
        findings.push(Finding { severity: Severity::Warning, title: tr!("{} crashed", a), detail: tr!("Exception {}: {}", x, t(exception_info(&x))) });
        if let Some(h) = module_hint(&m) {
            findings.push(Finding { severity: Severity::Warning, title: tr!("Faulting module: {}", m), detail: t(h).into() });
        } else {
            findings.push(Finding { severity: Severity::Info, title: tr!("Faulting module: {}", m), detail: t("The module where the crash happened. If it belongs to the program itself, it is most likely a software bug (update / verify game files).").into() });
        }
        (IncidentKind::AppCrash, tr!("{} crashed", a))
    } else if gpu_reset {
        findings.push(Finding {
            severity: Severity::Warning,
            title: t("The graphics driver stopped responding").into(),
            detail: if cfg!(windows) {
                t("Windows reset the GPU driver (TDR). Typical causes: unstable GPU overclock/undervolt, overheating, insufficient power, or a driver bug. Try stock clocks and a clean driver install.").into()
            } else {
                t("The GPU driver reported a hang or a GPU error and reset the GPU. Typical causes: unstable GPU overclock/undervolt, overheating, insufficient power, or a driver bug. Try stock clocks and the latest driver.").into()
            },
        });
        (IncidentKind::GpuReset, if cfg!(windows) { t("GPU driver reset (TDR)").into() } else { t("GPU driver reset").into() })
    } else if let Some(p) = oom.clone() {
        findings.push(Finding { severity: Severity::Critical, title: tr!("Out of memory: {} was ended", p), detail: t("The kernel ran out of memory and its out-of-memory killer ended a process. Check which app was using the most RAM, or add swap.").into() });
        (IncidentKind::LowMemory, t("Out of memory").into())
    } else if low_mem {
        findings.push(Finding { severity: Severity::Critical, title: t("Windows ran out of memory").into(), detail: t("The system was low on virtual memory; programs may have been closed. Check which app was using the most RAM.").into() });
        (IncidentKind::LowMemory, t("Low virtual memory").into())
    } else if let Some(msg) = inp.dmonitor_crash.as_ref() {
        findings.push(Finding { severity: Severity::Warning, title: t("DMonitor itself crashed").into(), detail: msg.clone() });
        (IncidentKind::DMonitorCrash, t("DMonitor crashed").into())
    } else {
        findings.push(Finding {
            severity: Severity::Warning,
            title: t("The session ended unexpectedly").into(),
            detail: if cfg!(windows) {
                t("Windows restarted without a matching crash entry in the event log (yet). It may have been a power cut or a hard reset.").into()
            } else {
                t("The computer restarted without a matching entry in the system log. It may have been a power cut or a hard reset (or the log is not kept across restarts).").into()
            },
        });
        (IncidentKind::UnexpectedShutdown, t("Unexpected end of session").into())
    };

    // Secondary signals.
    if let Some(d) = whea_fatal.filter(|_| kind != IncidentKind::HardwareError) {
        let title = if cfg!(windows) { t("Fatal hardware error (WHEA) logged too") } else { t("Fatal hardware error (machine check) logged too") };
        findings.push(Finding { severity: Severity::Critical, title: title.into(), detail: d });
    }
    if gpu_reset && kind != IncidentKind::GpuReset {
        findings.push(Finding { severity: Severity::Warning, title: t("The GPU driver was reset around the same time").into(), detail: t("A TDR / GPU timeout was logged near the crash: the graphics card or its driver is a strong suspect.").into() });
    }
    let corrected = classified.iter().filter(|(_, c)| matches!(c, Ev::Whea { fatal: false, .. })).count();
    if corrected > 0 {
        let detail = if cfg!(windows) {
            t("WHEA corrected errors (often PCIe link or CPU cache) were logged. Harmless in small numbers, but many of them hint at instability.")
        } else {
            t("Corrected machine-check errors (often PCIe link, CPU cache or ECC memory) were logged. Harmless in small numbers, but many of them hint at instability.")
        };
        findings.push(Finding { severity: Severity::Info, title: tr!("{} corrected hardware error(s)", corrected), detail: detail.into() });
    }
    if classified.iter().any(|(_, c)| matches!(c, Ev::CpuLimited)) {
        let detail = if cfg!(windows) {
            t("Windows logged that the firmware limited the processor speed (overheating or power limit).")
        } else {
            t("The kernel logged that the processor was throttled (overheating or power limit).")
        };
        findings.push(Finding { severity: Severity::Warning, title: t("Firmware throttled the CPU").into(), detail: detail.into() });
    }
    if classified.iter().any(|(_, c)| matches!(c, Ev::DiskError { .. })) {
        findings.push(Finding { severity: Severity::Warning, title: t("Storage errors were logged").into(), detail: t("Disk/NVMe errors appeared near the crash: check the SSD health and connections.").into() });
    }
    if low_mem && kind != IncidentKind::LowMemory {
        if cfg!(windows) {
            findings.push(Finding { severity: Severity::Critical, title: t("Windows was low on memory").into(), detail: t("Resource-Exhaustion-Detector logged low virtual memory.").into() });
        } else {
            findings.push(Finding { severity: Severity::Critical, title: t("The system ran out of memory").into(), detail: t("The kernel's out-of-memory killer ended a process around the same time.").into() });
        }
    }
    if let Some(msg) = inp.dmonitor_crash.as_ref().filter(|_| kind != IncidentKind::DMonitorCrash) {
        findings.push(Finding { severity: Severity::Info, title: t("DMonitor also crashed").into(), detail: msg.clone() });
    }

    // Sensor data.
    let (mut stats, mut series) = (Vec::new(), Vec::new());
    let (mut ws, mut we) = (None, None);
    match inp.recording.filter(|r| !r.is_empty()) {
        Some(rec) => {
            let end = rec.end_ms().unwrap_or(inp.time_ms).min(inp.time_ms.max(rec.end_ms().unwrap_or(0)));
            let gap = inp.time_ms - rec.end_ms().unwrap_or(inp.time_ms);
            if !inp.after_restart && gap > 60_000 {
                findings.push(Finding { severity: Severity::Info, title: t("Sensor data is older than the event").into(), detail: tr!("The last sample is {} s older than the crash.", gap / 1000) });
            }
            let (s, se) = sensor_findings(rec, end, &mut findings);
            stats = s;
            series = se;
            ws = Some(rec.times[rec.first_row_since(end - 5 * 60_000)]);
            we = rec.end_ms();
        }
        None => findings.push(Finding {
            severity: Severity::Info,
            title: t("No sensor recording available").into(),
            detail: t("DMonitor was not recording right before this event, so temperatures and loads are unknown.").into(),
        }),
    }

    findings.sort_by(|a, b| b.severity.cmp(&a.severity));
    let severity = findings.iter().map(|f| f.severity).max().unwrap_or(Severity::Info);
    let summary = {
        let top: Vec<String> = findings.iter().filter(|f| f.severity >= Severity::Warning).take(3).map(|f| f.title.clone()).collect();
        if top.is_empty() { findings.first().map(|f| f.title.clone()).unwrap_or_default() } else { top.join(" · ") }
    };
    let detected = chrono::Utc::now().timestamp_millis();
    let stamp = chrono::DateTime::from_timestamp_millis(inp.time_ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d_%H-%M-%S").to_string())
        .unwrap_or_else(|| "unknown".into());
    let slug: String = format!("{:?}", kind).chars().filter(|c| c.is_alphanumeric()).collect();
    Incident {
        id: format!("{}_{}", stamp, slug),
        kind,
        severity,
        time_ms: inp.time_ms,
        detected_ms: detected,
        after_restart: inp.after_restart,
        title,
        summary,
        findings,
        events,
        stats,
        series,
        window_start_ms: ws,
        window_end_ms: we,
        seen: false,
    }
}
