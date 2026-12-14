//! GPUs: enumerated through DXGI, engine utilization / memory from the
//! Windows GPU performance counters (works for any vendor), plus rich
//! telemetry from NVML on NVIDIA cards.

use super::pdh::{CounterId, PdhQuery};
use super::Provider;
use crate::model::*;
use nvml_wrapper::bitmasks::device::ThrottleReasons;
use nvml_wrapper::enum_wrappers::device::{Clock, PcieUtilCounter, PerformanceState, TemperatureSensor};
use nvml_wrapper::Nvml;
use std::collections::HashMap;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};

struct Adapter {
    name: String,
    vendor: u32,
    device: u32,
    luid: String, // "LUID_0X00000000_0X00011747" (upper-case, PDH style)
    dedicated_total: u64,
    nvml_index: Option<u32>,
    nv_bus: Option<u32>,
}

struct EngineQuery {
    q: PdhQuery,
    engine: CounterId,
    dedicated: Option<CounterId>,
    shared: Option<CounterId>,
}

impl EngineQuery {
    fn new() -> Option<Self> {
        let mut q = PdhQuery::new()?;
        let engine = q.add(r"\GPU Engine(*)\Utilization Percentage")?;
        let dedicated = q.add(r"\GPU Adapter Memory(*)\Dedicated Usage");
        let shared = q.add(r"\GPU Adapter Memory(*)\Shared Usage");
        q.collect();
        Some(Self { q, engine, dedicated, shared })
    }
}

pub struct GpuProvider {
    adapters: Vec<Adapter>,
    nvml: Option<Nvml>,
    nvapi: Option<super::nvapi::NvApi>,
    query: Option<EngineQuery>,
    pending: Option<EngineQuery>,
    ticks: u32,
}

fn list_adapters() -> Vec<Adapter> {
    let mut out = Vec::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return out };
    let mut i = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(i) } {
        i += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 || desc.VendorId == 0x1414 {
            continue;
        }
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(128);
        let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
        let luid = format!("LUID_0X{:08X}_0X{:08X}", desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart);
        if out.iter().any(|a: &Adapter| a.luid == luid) {
            continue;
        }
        out.push(Adapter {
            name,
            vendor: desc.VendorId,
            device: desc.DeviceId,
            luid,
            dedicated_total: desc.DedicatedVideoMemory as u64,
            nvml_index: None,
            nv_bus: None,
        });
    }
    out
}

fn luid_of(instance: &str) -> Option<String> {
    let up = instance.to_ascii_uppercase();
    let start = up.find("LUID_")?;
    let rest = &up[start..];
    // LUID_0X........_0X........
    let end = rest.match_indices('_').nth(2).map(|(i, _)| i).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

fn engine_of(instance: &str) -> Option<(u32, String)> {
    let i = instance.find("_eng_")?;
    let rest = &instance[i + 5..];
    let (num, rest) = rest.split_once('_')?;
    let ty = rest.strip_prefix("engtype_")?;
    Some((num.parse().ok()?, ty.to_string()))
}

fn engine_label(ty: &str) -> Option<&'static str> {
    let t = ty.to_ascii_lowercase();
    Some(match t.as_str() {
        "3d" => "3D",
        "copy" => "Copy",
        "videodecode" => "Video Decode",
        "videoencode" => "Video Encode",
        "videoprocessing" => "Video Processing",
        "cuda" => "CUDA",
        _ if t.starts_with("compute") => "Compute",
        _ if t.starts_with("graphics") => "Graphics",
        _ => return None,
    })
}

fn pstate_num(p: PerformanceState) -> Option<f64> {
    use PerformanceState::*;
    Some(match p {
        Zero => 0.0,
        One => 1.0,
        Two => 2.0,
        Three => 3.0,
        Four => 4.0,
        Five => 5.0,
        Six => 6.0,
        Seven => 7.0,
        Eight => 8.0,
        Nine => 9.0,
        Ten => 10.0,
        Eleven => 11.0,
        Twelve => 12.0,
        Thirteen => 13.0,
        Fourteen => 14.0,
        Fifteen => 15.0,
        Unknown => return None,
    })
}

impl GpuProvider {
    pub fn new(use_nvml: bool) -> Self {
        let mut adapters = list_adapters();
        let nvml = if use_nvml && adapters.iter().any(|a| a.vendor == 0x10DE) { Nvml::init().ok() } else { None };
        if let Some(nvml) = nvml.as_ref() {
            let count = nvml.device_count().unwrap_or(0);
            for idx in 0..count {
                let Ok(dev) = nvml.device_by_index(idx) else { continue };
                let Ok(pci) = dev.pci_info() else { continue };
                let did = pci.pci_device_id;
                if let Some(a) = adapters
                    .iter_mut()
                    .find(|a| a.vendor == 0x10DE && a.nvml_index.is_none() && ((a.device << 16) | a.vendor) == did)
                {
                    a.nvml_index = Some(idx);
                    a.nv_bus = Some(pci.bus);
                }
            }
        }
        let nvapi = if use_nvml && adapters.iter().any(|a| a.vendor == 0x10DE) { super::nvapi::NvApi::load() } else { None };
        Self { adapters, nvml, nvapi, query: EngineQuery::new(), pending: None, ticks: 0 }
    }

    fn add_nvml(&self, hw: &mut Hardware, idx: u32, bus: Option<u32>) -> (bool, bool) {
        let Some(nvml) = self.nvml.as_ref() else { return (false, false) };
        let Ok(d) = nvml.device_by_index(idx) else { return (false, false) };
        let api = self.nvapi.as_ref();
        let nv = api.and_then(|a| a.gpus.iter().find(|g| Some(g.bus) == bus).or(if a.gpus.len() == 1 { a.gpus.first() } else { None }));
        let mut has_util = false;
        let mut has_mem = false;

        // Voltages
        if let (Some(a), Some(g)) = (api, nv) {
            if let Some(v) = a.core_voltage(g) {
                hw.add(SensorKind::Voltage, "gpu", "GPU", Unit::Volt, Some(v));
            }
        }

        // Temperatures
        if let Ok(t) = d.temperature(TemperatureSensor::Gpu) {
            hw.add(SensorKind::Temperature, "gpu", "GPU", Unit::Celsius, Some(t as f64));
        }
        if let (Some(a), Some(g)) = (api, nv) {
            let t = a.temps(g);
            for (key, name, v) in [
                ("hotspot", "Hot Spot", t.hot_spot),
                ("memjunction", "Memory Junction", t.memory_junction),
                ("memory", "Memory", t.memory),
                ("board", "Board", t.board),
                ("psu", "Power Supply", t.power_supply),
            ] {
                if let Some(v) = v {
                    hw.add(SensorKind::Temperature, key, name, Unit::Celsius, Some(v));
                }
            }
        }

        // Powers
        if let Ok(p) = d.power_usage() {
            hw.add(SensorKind::Power, "gpu", "GPU", Unit::Watt, Some(p as f64 / 1000.0));
        }
        if let Ok(p) = d.enforced_power_limit() {
            hw.add(SensorKind::Power, "limit", "Power Limit", Unit::Watt, Some(p as f64 / 1000.0));
        }

        // Clocks (HWMonitor: Graphics, Memory, Video)
        for (clk, key, name) in [(Clock::Graphics, "graphics", "Graphics"), (Clock::Memory, "memory", "Memory"), (Clock::Video, "video", "Video")] {
            if let Ok(v) = d.clock_info(clk) {
                hw.add(SensorKind::Clock, key, name, Unit::MHz, Some(v as f64));
            }
        }

        // Utilization (HWMonitor: GPU, Memory, Frame Buffer, Video Engine, Bus Interface, …)
        let loads = match (api, nv) {
            (Some(a), Some(g)) => a.loads(g),
            _ => Default::default(),
        };
        let rates = d.utilization_rates().ok();
        if let Some(v) = loads.gpu.or(rates.as_ref().map(|u| u.gpu as f64)) {
            hw.add(SensorKind::Utilization, "gpu", "GPU", Unit::Percent, Some(v));
            has_util = true;
        }
        if let Ok(m) = d.memory_info() {
            if m.total > 0 {
                hw.add(SensorKind::Utilization, "vram", "Memory", Unit::Percent, Some(m.used as f64 / m.total as f64 * 100.0));
                has_mem = true;
            }
        }
        if let Some(v) = loads.frame_buffer.or(rates.as_ref().map(|u| u.memory as f64)) {
            hw.add(SensorKind::Utilization, "memctl", "Frame Buffer", Unit::Percent, Some(v));
        }
        let nv_video = match (d.encoder_utilization(), d.decoder_utilization()) {
            (Ok(e), Ok(dd)) => Some(e.utilization.max(dd.utilization) as f64),
            (Ok(e), _) => Some(e.utilization as f64),
            (_, Ok(dd)) => Some(dd.utilization as f64),
            _ => None,
        };
        if let Some(v) = loads.video_engine.or(nv_video) {
            hw.add(SensorKind::Utilization, "video", "Video Engine", Unit::Percent, Some(v));
        }
        if let Some(v) = loads.bus_interface {
            hw.add(SensorKind::Utilization, "bus", "Bus Interface", Unit::Percent, Some(v));
        }

        // Fans
        if let Ok(f) = d.fan_speed(0) {
            hw.add(SensorKind::Fan, "fan0", "GPU", Unit::Percent, Some(f as f64));
        }

        // Speed
        if let Ok(v) = d.pcie_throughput(PcieUtilCounter::Receive) {
            hw.add(SensorKind::Throughput, "pcie_rx", "PCIe Read Throughput", Unit::MBps, Some(v as f64 / 1000.0));
        }
        if let Ok(v) = d.pcie_throughput(PcieUtilCounter::Send) {
            hw.add(SensorKind::Throughput, "pcie_tx", "PCIe Write Throughput", Unit::MBps, Some(v as f64 / 1000.0));
        }
        if let Ok(g) = d.current_pcie_link_gen() {
            let gts = match g {
                1 => 2.5,
                2 => 5.0,
                3 => 8.0,
                4 => 16.0,
                5 => 32.0,
                6 => 64.0,
                _ => 0.0,
            };
            if gts > 0.0 {
                hw.add(SensorKind::Throughput, "pcie_speed", "PCIe Link Speed", Unit::GTps, Some(gts));
            }
        }
        if let Ok(w) = d.current_pcie_link_width() {
            hw.add(SensorKind::Throughput, "pcie_width", "PCIe Link Width", Unit::Lanes, Some(w as f64));
        }

        // Performance limits (HWMonitor names)
        if let Ok(r) = d.current_throttle_reasons() {
            let flag = |b: bool| Some(if b { 1.0 } else { 0.0 });
            hw.add(SensorKind::Performance, "pwr", "Power Limit", Unit::Flag, flag(r.contains(ThrottleReasons::SW_POWER_CAP)));
            hw.add(
                SensorKind::Performance,
                "thermal",
                "Temperature Limit",
                Unit::Flag,
                flag(r.intersects(ThrottleReasons::SW_THERMAL_SLOWDOWN | ThrottleReasons::HW_THERMAL_SLOWDOWN)),
            );
            hw.add(
                SensorKind::Performance,
                "hw",
                "Hardware Slowdown",
                Unit::Flag,
                flag(r.intersects(ThrottleReasons::HW_SLOWDOWN | ThrottleReasons::HW_POWER_BRAKE_SLOWDOWN)),
            );
            hw.add(SensorKind::Performance, "idle", "Utilization Limit", Unit::Flag, flag(r.contains(ThrottleReasons::GPU_IDLE)));
        }
        if let Ok(p) = d.performance_state() {
            if let Some(n) = pstate_num(p) {
                hw.add(SensorKind::Performance, "pstate", "Performance State", Unit::PState, Some(n));
            }
        }

        // Counters
        if let Ok(c) = d.pcie_replay_counter() {
            hw.add(SensorKind::Counter, "replay", "PCIe Replay Counter", Unit::Count, Some(c as f64));
        }
        (has_util, has_mem)
    }
}

impl Provider for GpuProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        // Refresh the wildcard query periodically so new processes' engine instances are picked up.
        self.ticks += 1;
        if let Some(p) = self.pending.take() {
            self.query = Some(p);
        } else if self.ticks % 15 == 0 {
            self.pending = EngineQuery::new();
        }

        // luid -> engine# -> (type, summed utilization)
        let mut engines: HashMap<String, HashMap<u32, (String, f64)>> = HashMap::new();
        let mut dedicated: HashMap<String, f64> = HashMap::new();
        let mut shared: HashMap<String, f64> = HashMap::new();
        if let Some(eq) = self.query.as_ref() {
            eq.q.collect();
            for (inst, v) in eq.q.array(eq.engine) {
                let (Some(luid), Some((num, ty))) = (luid_of(&inst), engine_of(&inst)) else { continue };
                let e = engines.entry(luid).or_default().entry(num).or_insert((ty, 0.0));
                e.1 += v;
            }
            if let Some(c) = eq.dedicated {
                for (inst, v) in eq.q.array(c) {
                    if let Some(l) = luid_of(&inst) {
                        *dedicated.entry(l).or_default() += v;
                    }
                }
            }
            if let Some(c) = eq.shared {
                for (inst, v) in eq.q.array(c) {
                    if let Some(l) = luid_of(&inst) {
                        *shared.entry(l).or_default() += v;
                    }
                }
            }
        }
        if let Some(p) = self.pending.as_ref() {
            p.q.collect();
        }

        for a in &self.adapters {
            let mut hw = Hardware::new(format!("gpu/{:04x}:{:04x}/{}", a.vendor, a.device, a.luid), a.name.clone(), HardwareKind::Gpu);
            hw.tooltip = Some(format!("Vendor 0x{:04X}  ·  Device 0x{:04X}", a.vendor, a.device));
            let (nv_util, nv_mem) = match a.nvml_index {
                Some(i) => self.add_nvml(&mut hw, i, a.nv_bus),
                None => (false, false),
            };
            if let Some(eng) = engines.get(&a.luid) {
                let mut by_type: Vec<(&'static str, f64)> = Vec::new();
                let mut overall: f64 = 0.0;
                for (ty, v) in eng.values() {
                    let v = v.min(100.0);
                    overall = overall.max(v);
                    if let Some(label) = engine_label(ty) {
                        match by_type.iter_mut().find(|(l, _)| *l == label) {
                            Some(e) => e.1 = e.1.max(v),
                            None => by_type.push((label, v)),
                        }
                    }
                }
                if !nv_util {
                    hw.add(SensorKind::Utilization, "gpu", "GPU", Unit::Percent, Some(overall));
                }
                if !nv_mem && a.dedicated_total > 256 * 1048576 {
                    if let Some(&d) = dedicated.get(&a.luid) {
                        hw.add(SensorKind::Utilization, "vram", "Memory", Unit::Percent, Some(d / a.dedicated_total as f64 * 100.0));
                    }
                }
                let order = ["3D", "Copy", "Compute", "Graphics", "CUDA", "Video Decode", "Video Encode", "Video Processing"];
                by_type.sort_by_key(|(l, _)| order.iter().position(|o| o == l).unwrap_or(99));
                for (label, v) in by_type {
                    // NVIDIA already reports its video engine through NVML/NVAPI ("Video Engine").
                    if nv_util && label.starts_with("Video") {
                        continue;
                    }
                    let key = format!("eng_{}", label.replace(' ', "").to_lowercase());
                    hw.add(SensorKind::Utilization, &key, label, Unit::Percent, Some(v));
                }
            }
            // HWMonitor lists the memory amounts under Utilization too.
            if let Some(&d) = dedicated.get(&a.luid) {
                hw.add(SensorKind::Utilization, "dedicated", "Dedicated Memory", Unit::MegaByte, Some(d / 1048576.0));
            }
            if let Some(&s) = shared.get(&a.luid) {
                hw.add(SensorKind::Utilization, "shared", "Shared Memory", Unit::MegaByte, Some(s / 1048576.0));
            }
            out.push(hw);
        }
    }
}
