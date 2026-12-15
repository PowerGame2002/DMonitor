//! Hardware data providers. Each provider owns its OS handles and appends
//! freshly-read `Hardware` entries every tick.

pub mod battery;
#[cfg(any(windows, target_os = "linux"))]
pub mod nvgpu;

// Windows: PDH counters, vendor interfaces (ATK ACPI, NVAPI), PawnIO and storage IOCTLs.
#[cfg(windows)]
pub mod cpu;
#[cfg(windows)]
pub mod gpu;
#[cfg(windows)]
pub mod memory;
#[cfg(windows)]
pub mod network;
#[cfg(windows)]
pub mod nvapi;
#[cfg(windows)]
pub mod pawnio;
#[cfg(windows)]
pub mod pdh;
#[cfg(windows)]
pub mod storage;
#[cfg(windows)]
pub mod system;
#[cfg(windows)]
pub mod win;

// Linux: /proc, /sys (hwmon, cpufreq, powercap, block, drm) and NVML.
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(any(target_os = "linux", test))]
pub mod procfs;

// macOS: sysinfo (CPU, memory, disks, network, GPU, SMC / IOHID temperatures) and SMC fans.
#[cfg(target_os = "macos")]
pub mod macos;

use crate::model::Hardware;

pub trait Provider {
    fn update(&mut self, out: &mut Vec<Hardware>);
}

pub struct ProviderOptions {
    pub nvml: bool,
}

#[cfg(windows)]
pub fn create_all(opts: &ProviderOptions) -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(system::SystemProvider::new()),
        Box::new(cpu::CpuProvider::new()),
        Box::new(memory::MemoryProvider::new()),
        Box::new(gpu::GpuProvider::new(opts.nvml)),
        Box::new(storage::StorageProvider::new()),
        Box::new(battery::BatteryProvider::new()),
        Box::new(network::NetworkProvider::new()),
    ]
}

#[cfg(target_os = "linux")]
pub fn create_all(opts: &ProviderOptions) -> Vec<Box<dyn Provider>> {
    linux::create_all(opts.nvml)
}

#[cfg(target_os = "macos")]
pub fn create_all(_opts: &ProviderOptions) -> Vec<Box<dyn Provider>> {
    macos::create_all()
}

/// One line for `--dump` and the settings page about optional hardware access.
pub fn access_status() -> String {
    #[cfg(windows)]
    {
        format!("PawnIO: {}", pawnio::status())
    }
    #[cfg(target_os = "linux")]
    {
        linux::access_status()
    }
    #[cfg(target_os = "macos")]
    {
        macos::access_status()
    }
}

#[cfg(any(unix, test))]
/// Sort key that puts `hwmon10` after `hwmon9` and "Sensor 10" after "Sensor 9".
pub fn natural_key(s: &str) -> (String, u64) {
    let digits: String = s.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    let head = s[..s.len() - digits.len()].to_string();
    (head, digits.parse().unwrap_or(0))
}

/// Merge entries that share an id (lets several providers contribute to one device).
pub fn merge(list: Vec<Hardware>) -> Vec<Hardware> {
    let mut out: Vec<Hardware> = Vec::with_capacity(list.len());
    for hw in list {
        if let Some(existing) = out.iter_mut().find(|h| h.id == hw.id) {
            if existing.name.is_empty() {
                existing.name = hw.name;
            }
            if existing.tooltip.is_none() {
                existing.tooltip = hw.tooltip;
            }
            for g in hw.groups {
                match existing.groups.iter_mut().find(|eg| eg.kind == g.kind) {
                    Some(eg) => eg.sensors.extend(g.sensors),
                    None => existing.groups.push(g),
                }
            }
        } else {
            out.push(hw);
        }
    }
    for hw in &mut out {
        hw.finalize();
    }
    out.sort_by_key(|h| h.kind); // stable: keeps provider order within a category
    out
}
