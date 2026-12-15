//! Linux providers: everything comes from `/proc` and `/sys`, plus NVML for NVIDIA.
//! No driver and no root needed for temperatures, fans, clocks, loads, memory, disks
//! and network. Root is needed only for CPU package power (RAPL energy counters are
//! root-only since Linux 5.10) and for the NVMe SMART / health log.

mod cpu;
mod gpu;
mod hwmon;
mod memory;
mod network;
mod storage;

use super::Provider;
use std::path::{Path, PathBuf};

pub fn create_all(nvml: bool) -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(cpu::CpuProvider::new()),
        Box::new(memory::MemoryProvider::new()),
        Box::new(gpu::GpuProvider::new(nvml)),
        Box::new(storage::StorageProvider::new()),
        Box::new(super::battery::BatteryProvider::new()),
        Box::new(network::NetworkProvider::new()),
        // Last, so the names given by the providers above win when entries are merged.
        Box::new(hwmon::HwmonProvider::new()),
    ]
}

/// What needs root on this machine, for `--dump` and Settings → Hardware access.
pub fn access_status() -> String {
    use crate::i18n::t;
    let mut lines = Vec::new();
    match cpu::rapl_access() {
        Some(true) => lines.push(t("CPU package power (RAPL): available").to_string()),
        Some(false) => lines.push(t("CPU package power (RAPL): needs root (the energy counters are root-only since Linux 5.10)").to_string()),
        None => {}
    }
    match storage::nvme_health_access() {
        Some(true) => lines.push(t("NVMe health (SMART log): available").to_string()),
        Some(false) => lines.push(t("NVMe health (SMART log): needs root; drive temperatures work without it").to_string()),
        None => {}
    }
    if lines.is_empty() {
        lines.push(t("All sensors this computer exposes are readable without root").to_string());
    }
    lines.join("\n")
}

// ------------------------------------------------------------- sysfs ----

pub(crate) fn read(p: impl AsRef<Path>) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

pub(crate) fn read_u64(p: impl AsRef<Path>) -> Option<u64> {
    read(p)?.parse().ok()
}

pub(crate) fn read_i64(p: impl AsRef<Path>) -> Option<i64> {
    read(p)?.parse().ok()
}

pub(crate) fn read_hex(p: impl AsRef<Path>) -> Option<u16> {
    let s = read(p)?;
    u16::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

/// Entry names of a directory in natural order (`hwmon2` before `hwmon10`).
pub(crate) fn dir_names(p: impl AsRef<Path>) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    v.sort_by_key(|s| super::natural_key(s));
    v
}

/// Last path component of a resolved sysfs link, e.g. the PCI slot `0000:01:00.0`.
pub(crate) fn link_name(p: impl AsRef<Path>) -> Option<String> {
    std::fs::canonicalize(p).ok()?.file_name()?.to_str().map(str::to_string)
}

/// Stable key of a disk, shared by the storage and the hwmon provider
/// (so a drive's temperature lands on the same device): its serial when known.
pub(crate) fn disk_key(block: &str) -> String {
    let dev = PathBuf::from("/sys/block").join(block).join("device");
    for f in ["serial", "wwid"] {
        if let Some(s) = read(dev.join(f)).filter(|s| !s.is_empty()) {
            return s.split_whitespace().collect::<Vec<_>>().join("_");
        }
    }
    block.to_string()
}

/// PCI vendor:device name from the system's `pci.ids`, if one is installed.
pub(crate) fn pci_name(vendor: u16, device: u16) -> Option<String> {
    for db in ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids", "/usr/share/pci.ids", "/usr/share/pciutils/pci.ids"] {
        if let Ok(text) = std::fs::read_to_string(db) {
            if let Some(n) = super::procfs::pci_ids_lookup(&text, vendor, device) {
                return Some(n);
            }
        }
    }
    None
}
