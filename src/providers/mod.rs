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

/// "GPU Total": the busiest engine, which is how Task Manager reports a GPU's load, put first.
/// The "GPU" row alone can stay low while another engine works (on NVIDIA it is the graphics
/// core only, so video encoding or a copy-heavy load hardly moves it).
/// Added when there is more than one engine load, or no "GPU" row at all.
#[cfg(any(windows, target_os = "linux", test))]
pub fn add_gpu_total(hw: &mut Hardware) {
    use crate::model::{SensorKind, Unit};
    let Some(g) = hw.groups.iter().find(|g| g.kind == SensorKind::Utilization) else { return };
    let key = |id: &str| id.rsplit('/').next().unwrap_or("").to_string();
    let mut has_core = false;
    let mut loads = Vec::new();
    for s in g.sensors.iter().filter(|s| s.unit == Unit::Percent) {
        let k = key(&s.id);
        has_core |= k == "gpu";
        if k == "gpu" || k == "video" || k.starts_with("eng_") {
            loads.extend(s.value);
        }
    }
    if loads.is_empty() || (loads.len() < 2 && has_core) {
        return;
    }
    let total = loads.iter().copied().fold(0.0, f64::max).clamp(0.0, 100.0);
    hw.add(SensorKind::Utilization, "total", "GPU Total", Unit::Percent, Some(total));
    if let Some(g) = hw.groups.iter_mut().find(|g| g.kind == SensorKind::Utilization) {
        if let Some(i) = g.sensors.iter().position(|s| s.id.ends_with("/Utilization/total")) {
            let s = g.sensors.remove(i);
            g.sensors.insert(0, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HardwareKind, SensorKind, Unit};

    fn gpu(loads: &[(&str, f64)]) -> Hardware {
        let mut hw = Hardware::new("gpu/x", "Test GPU", HardwareKind::Gpu);
        for (k, v) in loads {
            hw.add(SensorKind::Utilization, k, *k, Unit::Percent, Some(*v));
        }
        hw.add(SensorKind::Utilization, "dedicated", "Dedicated Memory", Unit::MegaByte, Some(900.0));
        hw
    }

    fn first(hw: &Hardware) -> (String, Option<f64>) {
        let s = &hw.groups.iter().find(|g| g.kind == SensorKind::Utilization).unwrap().sensors[0];
        (s.name.clone(), s.value)
    }

    #[test]
    fn gpu_total_is_the_busiest_engine_and_comes_first() {
        // NVIDIA: core 20 %, video encoder 95 %, copy 30 % (memory rows do not count).
        let mut hw = gpu(&[("gpu", 20.0), ("vram", 99.0), ("video", 95.0), ("eng_copy", 30.0)]);
        add_gpu_total(&mut hw);
        assert_eq!(first(&hw), ("GPU Total".into(), Some(95.0)));
    }

    #[test]
    fn gpu_total_only_when_it_adds_something() {
        // One load (amdgpu's busy percent, Apple's GPU load): that already is the total.
        let mut hw = gpu(&[("gpu", 40.0), ("vram", 10.0)]);
        add_gpu_total(&mut hw);
        assert_eq!(first(&hw).0, "gpu");
        // Engines only (Intel / AMD on Windows): the total is the headline, even for one engine.
        let mut hw = gpu(&[("eng_3d", 12.0)]);
        add_gpu_total(&mut hw);
        assert_eq!(first(&hw), ("GPU Total".into(), Some(12.0)));
    }
}
