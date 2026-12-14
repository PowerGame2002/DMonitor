//! Laptop battery: voltage, charge/discharge rate, capacities, wear level.

use super::Provider;
use crate::model::*;
use starship_battery::units::{electric_potential::volt, energy::watt_hour, power::watt, ratio::percent, thermodynamic_temperature::degree_celsius, time::minute};
use starship_battery::{Manager, State};

pub struct BatteryProvider {
    manager: Option<Manager>,
}

impl BatteryProvider {
    pub fn new() -> Self {
        Self { manager: Manager::new().ok() }
    }
}

impl Provider for BatteryProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let Some(manager) = self.manager.as_ref() else { return };
        let Ok(batteries) = manager.batteries() else { return };
        for (i, b) in batteries.enumerate() {
            let Ok(b) = b else { continue };
            let vendor = b.vendor().unwrap_or("").trim().to_string();
            let model = b.model().unwrap_or("").trim().to_string();
            let mut name = if model.is_empty() {
                vendor.clone()
            } else if vendor.is_empty() || model.to_lowercase().contains(&vendor.to_lowercase()) || vendor.starts_with("ASUSTeK") && model.starts_with("ASUS") {
                model.clone()
            } else {
                format!("{} {}", vendor, model)
            };
            if !name.to_lowercase().contains("battery") {
                name = format!("{} Battery", name).trim().to_string();
            }
            let mut hw = Hardware::new(format!("battery{}", i), name, HardwareKind::Battery);
            let state = b.state();
            hw.tooltip = Some(format!("State: {:?}  ·  {:?}", state, b.technology()));
            hw.add(SensorKind::Voltage, "voltage", "Current Voltage", Unit::Volt, Some(b.voltage().get::<volt>() as f64));
            if let Some(t) = b.temperature() {
                let c = t.get::<degree_celsius>() as f64;
                if c > -20.0 && c < 100.0 {
                    hw.add(SensorKind::Temperature, "temp", "Battery", Unit::Celsius, Some(c));
                }
            }
            let rate = b.energy_rate().get::<watt>() as f64;
            let (key, label, signed) = match state {
                State::Discharging => ("rate", "Discharge Rate", rate),
                _ => ("rate", "Charge Rate", rate),
            };
            hw.add(SensorKind::Power, key, label, Unit::Watt, Some(signed));
            let design = b.energy_full_design().get::<watt_hour>() as f64 * 1000.0;
            let full = b.energy_full().get::<watt_hour>() as f64 * 1000.0;
            let now = b.energy().get::<watt_hour>() as f64 * 1000.0;
            hw.add(SensorKind::Capacity, "design", "Designed Capacity", Unit::MWh, Some(design));
            hw.add(SensorKind::Capacity, "full", "Full Charge Capacity", Unit::MWh, Some(full));
            hw.add(SensorKind::Capacity, "current", "Current Capacity", Unit::MWh, Some(now));
            if design > 0.0 {
                hw.add(SensorKind::Level, "wear", "Wear Level", Unit::Percent, Some(((1.0 - full / design) * 100.0).max(0.0)));
            }
            hw.add(SensorKind::Level, "charge", "Charge Level", Unit::Percent, Some(b.state_of_charge().get::<percent>() as f64));
            if let Some(c) = b.cycle_count() {
                hw.add(SensorKind::Counter, "cycles", "Cycle Count", Unit::Count, Some(c as f64));
            }
            match state {
                State::Discharging => {
                    if let Some(t) = b.time_to_empty() {
                        hw.add(SensorKind::Counter, "remaining", "Time Remaining", Unit::Minutes, Some(t.get::<minute>() as f64));
                    }
                }
                State::Charging => {
                    if let Some(t) = b.time_to_full() {
                        hw.add(SensorKind::Counter, "tofull", "Time To Full", Unit::Minutes, Some(t.get::<minute>() as f64));
                    }
                }
                _ => {}
            }
            out.push(hw);
        }
    }
}
