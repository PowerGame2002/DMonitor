//! NVIDIA sensors through NVML, shared by Windows and Linux. On Windows the GPU
//! provider adds NVAPI-only readings (core voltage, hot spot, …) through `Extras`.

use crate::model::*;
use nvml_wrapper::bitmasks::device::ThrottleReasons;
use nvml_wrapper::enum_wrappers::device::{Clock, PcieUtilCounter, PerformanceState, TemperatureSensor};
use nvml_wrapper::Device;

/// Readings NVML does not have (from NVAPI on Windows); all optional.
#[derive(Default)]
pub struct Extras {
    pub core_voltage: Option<f64>,
    /// (key, name, °C) in display order.
    pub temps: Vec<(&'static str, &'static str, f64)>,
    pub gpu: Option<f64>,
    pub frame_buffer: Option<f64>,
    pub video_engine: Option<f64>,
    pub bus_interface: Option<f64>,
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

/// Adds every NVML sensor of `d`; returns (has utilization, has memory load).
pub fn add_sensors(hw: &mut Hardware, d: &Device, x: &Extras) -> (bool, bool) {
    let mut has_util = false;
    let mut has_mem = false;

    // Voltages
    if let Some(v) = x.core_voltage {
        hw.add(SensorKind::Voltage, "gpu", "GPU", Unit::Volt, Some(v));
    }

    // Temperatures
    if let Ok(t) = d.temperature(TemperatureSensor::Gpu) {
        hw.add(SensorKind::Temperature, "gpu", "GPU", Unit::Celsius, Some(t as f64));
    }
    for &(key, name, v) in &x.temps {
        hw.add(SensorKind::Temperature, key, name, Unit::Celsius, Some(v));
    }

    // Powers
    if let Ok(p) = d.power_usage() {
        hw.add(SensorKind::Power, "gpu", "GPU", Unit::Watt, Some(p as f64 / 1000.0));
    }
    if let Ok(p) = d.enforced_power_limit() {
        hw.add(SensorKind::Power, "limit", "Power Limit", Unit::Watt, Some(p as f64 / 1000.0));
    }

    // Clocks: Graphics, Memory, Video
    for (clk, key, name) in [(Clock::Graphics, "graphics", "Graphics"), (Clock::Memory, "memory", "Memory"), (Clock::Video, "video", "Video")] {
        if let Ok(v) = d.clock_info(clk) {
            hw.add(SensorKind::Clock, key, name, Unit::MHz, Some(v as f64));
        }
    }

    // Utilization: GPU, Memory, Frame Buffer, Video Engine, Bus Interface, …
    let rates = d.utilization_rates().ok();
    if let Some(v) = x.gpu.or(rates.as_ref().map(|u| u.gpu as f64)) {
        hw.add(SensorKind::Utilization, "gpu", "GPU", Unit::Percent, Some(v));
        has_util = true;
    }
    if let Ok(m) = d.memory_info() {
        if m.total > 0 {
            hw.add(SensorKind::Utilization, "vram", "Memory", Unit::Percent, Some(m.used as f64 / m.total as f64 * 100.0));
            has_mem = true;
        }
    }
    if let Some(v) = x.frame_buffer.or(rates.as_ref().map(|u| u.memory as f64)) {
        hw.add(SensorKind::Utilization, "memctl", "Frame Buffer", Unit::Percent, Some(v));
    }
    let nv_video = match (d.encoder_utilization(), d.decoder_utilization()) {
        (Ok(e), Ok(dd)) => Some(e.utilization.max(dd.utilization) as f64),
        (Ok(e), _) => Some(e.utilization as f64),
        (_, Ok(dd)) => Some(dd.utilization as f64),
        _ => None,
    };
    if let Some(v) = x.video_engine.or(nv_video) {
        hw.add(SensorKind::Utilization, "video", "Video Engine", Unit::Percent, Some(v));
    }
    if let Some(v) = x.bus_interface {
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

    // Performance limits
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
