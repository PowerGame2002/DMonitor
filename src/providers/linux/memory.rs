//! System memory from `/proc/meminfo`.

use super::super::procfs;
use super::Provider;
use crate::model::*;

pub struct MemoryProvider;

impl MemoryProvider {
    pub fn new() -> Self {
        Self
    }
}

const KB_PER_GB: f64 = 1024.0 * 1024.0;

impl Provider for MemoryProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let Ok(text) = std::fs::read_to_string("/proc/meminfo") else { return };
        let m = procfs::parse_meminfo(&text);
        let get = |k: &str| m.get(k).map(|&v| v as f64 / KB_PER_GB);
        let Some(total) = get("MemTotal").filter(|&t| t > 0.0) else { return };
        // MemAvailable exists since Linux 3.14; older kernels: free + caches.
        let avail = get("MemAvailable").unwrap_or_else(|| get("MemFree").unwrap_or(0.0) + get("Buffers").unwrap_or(0.0) + get("Cached").unwrap_or(0.0));
        let used = (total - avail).max(0.0);
        let mut hw = Hardware::new("memory", format!("System Memory ({:.0} GB)", total.round()), HardwareKind::Memory);
        hw.add(SensorKind::Utilization, "load", "Physical Memory", Unit::Percent, Some(used / total * 100.0));
        let swap_total = get("SwapTotal").unwrap_or(0.0);
        let swap_used = (swap_total - get("SwapFree").unwrap_or(0.0)).max(0.0);
        if swap_total > 0.0 {
            hw.add(SensorKind::Utilization, "swap", "Swap", Unit::Percent, Some(swap_used / swap_total * 100.0));
        }
        hw.add(SensorKind::Data, "used", "Used Memory", Unit::GigaByte, Some(used));
        hw.add(SensorKind::Data, "avail", "Available Memory", Unit::GigaByte, Some(avail));
        if swap_total > 0.0 {
            hw.add(SensorKind::Data, "swap_used", "Swap Used", Unit::GigaByte, Some(swap_used));
        }
        if let Some(c) = get("Committed_AS") {
            hw.add(SensorKind::Data, "vused", "Committed", Unit::GigaByte, Some(c));
        }
        if let Some(c) = get("CommitLimit") {
            hw.add(SensorKind::Data, "vtotal", "Commit Limit", Unit::GigaByte, Some(c));
        }
        out.push(hw);
    }
}
