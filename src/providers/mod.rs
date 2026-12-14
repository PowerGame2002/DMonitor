//! Hardware data providers. Each provider owns its OS handles and appends
//! freshly-read `Hardware` entries every tick.

pub mod battery;
pub mod cpu;
pub mod gpu;
pub mod memory;
pub mod network;
pub mod nvapi;
pub mod pawnio;
pub mod pdh;
pub mod storage;
pub mod system;
pub mod win;

use crate::model::Hardware;

pub trait Provider {
    fn update(&mut self, out: &mut Vec<Hardware>);
}

pub struct ProviderOptions {
    pub nvml: bool,
}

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
