//! GPUs: listed from `/sys/class/drm`. NVIDIA cards get the full NVML sensor set;
//! AMD cards report load and VRAM through amdgpu's sysfs files; Intel the GPU clock.
//! Temperatures, fans, power and clocks of AMD / Intel / nouveau come from hwmon,
//! merged in by the same id (`gpu/<PCI slot>`).

use super::{read, read_hex, read_u64, Provider};
use crate::model::*;
use nvml_wrapper::Nvml;
use std::path::PathBuf;

struct Card {
    slot: String,
    vendor: u16,
    device: u16,
    name: String,
    dev: PathBuf,
    drm: PathBuf,
    nvml_index: Option<u32>,
}

pub struct GpuProvider {
    cards: Vec<Card>,
    nvml: Option<Nvml>,
}

/// NVML's `00000000:01:00.0` → sysfs' `0000:01:00.0`.
fn nvml_slot(bus_id: &str) -> String {
    let b = bus_id.trim_end_matches('\0').to_ascii_lowercase();
    match b.split_once(':') {
        Some((dom, rest)) if dom.len() > 4 => format!("{}:{}", &dom[dom.len() - 4..], rest),
        _ => b,
    }
}

fn list_cards() -> Vec<Card> {
    let mut out: Vec<Card> = Vec::new();
    for n in super::dir_names("/sys/class/drm") {
        // card0, card1 … (connectors are card0-eDP-1 and so on)
        if !n.strip_prefix("card").map(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit())).unwrap_or(false) {
            continue;
        }
        let drm = PathBuf::from("/sys/class/drm").join(&n);
        let dev = drm.join("device");
        let (Some(vendor), Some(device)) = (read_hex(dev.join("vendor")), read_hex(dev.join("device"))) else { continue };
        let Some(slot) = super::link_name(&dev) else { continue };
        if out.iter().any(|c| c.slot == slot) {
            continue;
        }
        let name = read(dev.join("product_name"))
            .filter(|s| !s.is_empty())
            .or_else(|| super::pci_name(vendor, device).map(|n| super::super::procfs::gpu_display_name(vendor, &n)))
            .unwrap_or_else(|| {
                let brand = match vendor {
                    0x1002 => "AMD",
                    0x10de => "NVIDIA",
                    0x8086 => "Intel",
                    _ => "GPU",
                };
                format!("{} Graphics ({:04x}:{:04x})", brand, vendor, device)
            });
        out.push(Card { slot, vendor, device, name, dev, drm, nvml_index: None });
    }
    out
}

impl GpuProvider {
    pub fn new(use_nvml: bool) -> Self {
        let mut cards = list_cards();
        // The proprietary driver may be loaded without a DRM card listed; ask NVML then too.
        let want_nvml = use_nvml && (cards.iter().any(|c| c.vendor == 0x10de) || std::path::Path::new("/proc/driver/nvidia").exists());
        let nvml = if want_nvml { Nvml::init().ok() } else { None };
        if let Some(nvml) = nvml.as_ref() {
            for idx in 0..nvml.device_count().unwrap_or(0) {
                let Ok(d) = nvml.device_by_index(idx) else { continue };
                let Ok(pci) = d.pci_info() else { continue };
                let slot = nvml_slot(&pci.bus_id);
                match cards.iter_mut().find(|c| c.slot == slot) {
                    Some(c) => {
                        c.nvml_index = Some(idx);
                        if let Ok(n) = d.name() {
                            c.name = n;
                        }
                    }
                    None => cards.push(Card {
                        dev: PathBuf::from("/sys/bus/pci/devices").join(&slot),
                        drm: PathBuf::new(),
                        slot,
                        vendor: 0x10de,
                        device: (pci.pci_device_id >> 16) as u16,
                        name: d.name().unwrap_or_else(|_| "NVIDIA GPU".into()),
                        nvml_index: Some(idx),
                    }),
                }
            }
        }
        Self { cards, nvml }
    }
}

impl Provider for GpuProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        for c in &self.cards {
            let mut hw = Hardware::new(format!("gpu/{}", c.slot), c.name.clone(), HardwareKind::Gpu);
            hw.tooltip = Some(format!("Vendor 0x{:04X}  ·  Device 0x{:04X}  ·  PCI {}", c.vendor, c.device, c.slot));
            if let (Some(i), Some(nvml)) = (c.nvml_index, self.nvml.as_ref()) {
                if let Ok(d) = nvml.device_by_index(i) {
                    super::super::nvgpu::add_sensors(&mut hw, &d, &Default::default());
                    super::super::add_gpu_total(&mut hw);
                }
            } else if c.vendor == 0x1002 {
                // amdgpu
                if let Some(v) = read_u64(c.dev.join("gpu_busy_percent")) {
                    hw.add(SensorKind::Utilization, "gpu", "GPU", Unit::Percent, Some(v as f64));
                }
                let used = read_u64(c.dev.join("mem_info_vram_used"));
                let total = read_u64(c.dev.join("mem_info_vram_total")).filter(|&t| t > 0);
                if let (Some(u), Some(t)) = (used, total) {
                    hw.add(SensorKind::Utilization, "vram", "Memory", Unit::Percent, Some(u as f64 / t as f64 * 100.0));
                }
                if let Some(v) = read_u64(c.dev.join("mem_busy_percent")) {
                    hw.add(SensorKind::Utilization, "memctl", "Memory Controller", Unit::Percent, Some(v as f64));
                }
                if let Some(u) = used {
                    hw.add(SensorKind::Utilization, "dedicated", "Dedicated Memory", Unit::MegaByte, Some(u as f64 / 1048576.0));
                }
                if let Some(g) = read_u64(c.dev.join("mem_info_gtt_used")) {
                    hw.add(SensorKind::Utilization, "shared", "Shared Memory", Unit::MegaByte, Some(g as f64 / 1048576.0));
                }
            } else if c.vendor == 0x8086 {
                // i915 / xe: current GPU clock
                let mhz = read_u64(c.drm.join("gt_cur_freq_mhz"))
                    .or_else(|| read_u64(c.drm.join("gt/gt0/rps_cur_freq_mhz")))
                    .or_else(|| read_u64(c.dev.join("tile0/gt0/freq0/cur_freq")));
                if let Some(m) = mhz {
                    hw.add(SensorKind::Clock, "graphics", "Graphics", Unit::MHz, Some(m as f64));
                }
            }
            out.push(hw);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn slots() {
        assert_eq!(super::nvml_slot("00000000:01:00.0"), "0000:01:00.0");
        assert_eq!(super::nvml_slot("0000:0A:00.0"), "0000:0a:00.0");
    }
}
