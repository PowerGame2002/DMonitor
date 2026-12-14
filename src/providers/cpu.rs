//! CPU: name, per-core effective clocks, utilization and RAPL package power
//! (via the Windows "Energy Meter" counters - no kernel driver needed).

use super::pdh::{CounterId, PdhQuery};
use super::{win, Provider};
use crate::model::*;
use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationProcessorCore};

struct Core {
    logical: Vec<(u16, u32)>, // (group, index)
    efficiency: u8,
}

pub struct CpuProvider {
    name: String,
    cores: Vec<Core>,
    hybrid: bool,
    max_eff: u8,
    q: Option<PdhQuery>,
    perf: Option<CounterId>,
    freq: Option<CounterId>,
    util: Option<CounterId>,
    energy: Option<CounterId>,
    has_dram: bool,
}

fn topology() -> Vec<Core> {
    let mut len: u32 = 0;
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
    }
    if len == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; len as usize];
    let ok = unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, Some(buf.as_mut_ptr() as *mut _), &mut len)
    };
    if ok.is_err() {
        return Vec::new();
    }
    let mut cores = Vec::new();
    let mut off = 0usize;
    while off + 8 <= len as usize {
        let size = u32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap()) as usize;
        if size == 0 {
            break;
        }
        let rec = &buf[off..off + size];
        // PROCESSOR_RELATIONSHIP starts at offset 8
        let p = &rec[8..];
        let efficiency = p[1];
        let group_count = u16::from_le_bytes([p[22], p[23]]) as usize;
        let mut logical = Vec::new();
        for g in 0..group_count {
            let base = 24 + g * 16;
            if base + 10 > p.len() {
                break;
            }
            let mask = u64::from_le_bytes(p[base..base + 8].try_into().unwrap());
            let group = u16::from_le_bytes([p[base + 8], p[base + 9]]);
            for bit in 0..64u32 {
                if mask & (1u64 << bit) != 0 {
                    logical.push((group, bit));
                }
            }
        }
        cores.push(Core { logical, efficiency });
        off += size;
    }
    cores
}

fn parse_instance(name: &str) -> Option<(u16, u32)> {
    let (g, i) = name.split_once(',')?;
    Some((g.trim().parse().ok()?, i.trim().parse().ok()?))
}

impl CpuProvider {
    pub fn new() -> Self {
        let name = win::reg_string(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_else(|| "Processor".to_string());
        let cores = topology();
        let max_eff = cores.iter().map(|c| c.efficiency).max().unwrap_or(0);
        let min_eff = cores.iter().map(|c| c.efficiency).min().unwrap_or(0);
        let mut q = PdhQuery::new();
        let (mut perf, mut freq, mut util, mut energy) = (None, None, None, None);
        if let Some(q) = q.as_mut() {
            perf = q.add(r"\Processor Information(*)\% Processor Performance");
            freq = q.add(r"\Processor Information(*)\Processor Frequency");
            util = q.add(r"\Processor Information(*)\% Processor Utility");
            energy = q.add(r"\Energy Meter(*)\Power");
            q.collect();
        }
        Self {
            name,
            cores,
            hybrid: max_eff != min_eff,
            max_eff,
            q,
            perf,
            freq,
            util,
            energy,
            has_dram: false,
        }
    }
}

impl Provider for CpuProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let mut hw = Hardware::new("cpu", self.name.clone(), HardwareKind::Cpu);
        let Some(q) = self.q.as_ref() else {
            out.push(hw);
            return;
        };
        q.collect();

        // ---- Clocks ----
        let perf = self.perf.map(|c| q.array(c)).unwrap_or_default();
        let freq = self.freq.map(|c| q.array(c)).unwrap_or_default();
        let base = freq
            .iter()
            .find(|(n, _)| n == "_Total")
            .map(|(_, v)| *v)
            .or_else(|| freq.first().map(|(_, v)| *v));
        let lookup = |list: &Vec<(String, f64)>, key: (u16, u32)| {
            list.iter().find(|(n, _)| parse_instance(n) == Some(key)).map(|(_, v)| *v)
        };
        if let Some(base) = base {
            let mut core_clocks: Vec<Option<f64>> = Vec::new();
            for core in &self.cores {
                let mut best: Option<f64> = None;
                for &lp in &core.logical {
                    let f = lookup(&freq, lp).unwrap_or(base);
                    if let Some(p) = lookup(&perf, lp) {
                        let c = f * p / 100.0;
                        best = Some(best.map_or(c, |b: f64| b.max(c)));
                    }
                }
                core_clocks.push(best);
            }
            let valid: Vec<f64> = core_clocks.iter().flatten().copied().collect();
            let max = valid.iter().cloned().fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
            let avg = (!valid.is_empty()).then(|| valid.iter().sum::<f64>() / valid.len() as f64);
            let s = hw.add(SensorKind::Clock, "cores", "Cores (Max)", Unit::MHz, max);
            let (mut pi, mut ei) = (0, 0);
            for (i, (core, clk)) in self.cores.iter().zip(core_clocks.iter()).enumerate() {
                let label = if self.hybrid {
                    if core.efficiency == self.max_eff {
                        pi += 1;
                        format!("P-Core #{}", pi - 1)
                    } else {
                        ei += 1;
                        format!("E-Core #{}", ei - 1)
                    }
                } else {
                    format!("Core #{}", i)
                };
                s.child(&format!("c{}", i), label, *clk);
            }
            hw.add(SensorKind::Clock, "avg", "Cores (Average)", Unit::MHz, avg);
            hw.add(SensorKind::Clock, "base", "Base Clock", Unit::MHz, Some(base));
        }

        // ---- Utilization ----
        let util = self.util.map(|c| q.array(c)).unwrap_or_default();
        let total = util.iter().find(|(n, _)| n == "_Total").map(|(_, v)| v.min(100.0));
        let s = hw.add(SensorKind::Utilization, "total", "Processor", Unit::Percent, total);
        let mut threads: Vec<((u16, u32), f64)> =
            util.iter().filter_map(|(n, v)| parse_instance(n).map(|k| (k, v.min(100.0)))).collect();
        threads.sort_by_key(|(k, _)| *k);
        for (i, (_, v)) in threads.iter().enumerate() {
            s.child(&format!("t{}", i), format!("Thread #{}", i), Some(*v));
        }

        // ---- Powers (RAPL through Energy Meter, values in mW) ----
        let energy = self.energy.map(|c| q.array(c)).unwrap_or_default();
        let get = |suffix: &str| {
            energy
                .iter()
                .find(|(n, _)| n.to_ascii_uppercase().ends_with(suffix))
                .map(|(_, v)| v / 1000.0)
        };
        if let Some(pkg) = get("_PKG") {
            hw.add(SensorKind::Power, "package", "Package", Unit::Watt, Some(pkg));
        }
        if let Some(pp0) = get("_PP0") {
            hw.add(SensorKind::Power, "cores", "IA Cores", Unit::Watt, Some(pp0));
        }
        if let Some(pp1) = get("_PP1") {
            hw.add(SensorKind::Power, "gt", "GT (iGPU)", Unit::Watt, Some(pp1));
        }
        if let Some(dram) = get("_DRAM") {
            if dram > 0.0 {
                self.has_dram = true;
            }
            if self.has_dram {
                hw.add(SensorKind::Power, "dram", "DRAM", Unit::Watt, Some(dram));
            }
        }

        hw.tooltip = Some(format!(
            "{} cores / {} threads",
            self.cores.len(),
            self.cores.iter().map(|c| c.logical.len()).sum::<usize>()
        ));
        out.push(hw);
    }
}
