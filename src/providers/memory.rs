//! System memory usage.

use super::Provider;
use crate::model::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

pub struct MemoryProvider;

impl MemoryProvider {
    pub fn new() -> Self {
        Self
    }
}

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

impl Provider for MemoryProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let mut st = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut st) }.is_err() {
            return;
        }
        let total = st.ullTotalPhys as f64 / GB;
        let avail = st.ullAvailPhys as f64 / GB;
        let used = total - avail;
        let vtotal = st.ullTotalPageFile as f64 / GB;
        let vavail = st.ullAvailPageFile as f64 / GB;
        let vused = vtotal - vavail;
        let mut hw = Hardware::new("memory", format!("System Memory ({:.0} GB)", total.round()), HardwareKind::Memory);
        hw.add(SensorKind::Utilization, "load", "Physical Memory", Unit::Percent, Some(used / total * 100.0));
        if vtotal > 0.0 {
            hw.add(SensorKind::Utilization, "vload", "Virtual Memory (Commit)", Unit::Percent, Some(vused / vtotal * 100.0));
        }
        hw.add(SensorKind::Data, "used", "Used Memory", Unit::GigaByte, Some(used));
        hw.add(SensorKind::Data, "avail", "Available Memory", Unit::GigaByte, Some(avail));
        hw.add(SensorKind::Data, "vused", "Committed", Unit::GigaByte, Some(vused));
        hw.add(SensorKind::Data, "vtotal", "Commit Limit", Unit::GigaByte, Some(vtotal));
        out.push(hw);
    }
}
