//! Network interfaces from `/proc/net/dev`: live download/upload speed and session totals.

use super::super::procfs;
use super::Provider;
use crate::model::*;
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

pub struct NetworkProvider {
    prev: HashMap<String, (u64, u64)>,
    totals: HashMap<String, (f64, f64)>,
    last: Instant,
}

impl NetworkProvider {
    pub fn new() -> Self {
        let mut p = Self { prev: HashMap::new(), totals: HashMap::new(), last: Instant::now() };
        for (name, rx, tx) in procfs::parse_net_dev(&std::fs::read_to_string("/proc/net/dev").unwrap_or_default()) {
            p.prev.insert(name, (rx, tx));
        }
        p
    }
}

impl Provider for NetworkProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let Ok(text) = std::fs::read_to_string("/proc/net/dev") else { return };
        let dt = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = Instant::now();
        let mut list = procfs::parse_net_dev(&text);
        list.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, rx, tx) in list {
            if name == "lo" {
                continue;
            }
            let (prx, ptx) = self.prev.insert(name.clone(), (rx, tx)).unwrap_or((rx, tx));
            // Counters restart when an interface is re-created; treat that as no traffic.
            let down = rx.saturating_sub(prx) as f64 / dt;
            let up = tx.saturating_sub(ptx) as f64 / dt;
            let t = self.totals.entry(name.clone()).or_insert((0.0, 0.0));
            t.0 += down * dt;
            t.1 += up * dt;
            // Physical adapters always show; virtual ones (docker, VPN, bridges) once they carried traffic.
            let physical = Path::new("/sys/class/net").join(&name).join("device").exists();
            if !physical && t.0 + t.1 < 1.0 {
                continue;
            }
            let mut hw = Hardware::new(format!("net/{}", name), name.clone(), HardwareKind::Network);
            if let Some(driver) = super::link_name(Path::new("/sys/class/net").join(&name).join("device/driver")) {
                hw.tooltip = Some(format!("Interface {}  ·  driver {}", name, driver));
            }
            hw.add(SensorKind::Throughput, "down", "Download Speed", Unit::Mbps, Some(down * 8.0 / 1e6));
            hw.add(SensorKind::Throughput, "up", "Upload Speed", Unit::Mbps, Some(up * 8.0 / 1e6));
            hw.add(SensorKind::Data, "down_total", "Downloaded (session)", Unit::MegaByte, Some(t.0 / 1e6));
            hw.add(SensorKind::Data, "up_total", "Uploaded (session)", Unit::MegaByte, Some(t.1 / 1e6));
            out.push(hw);
        }
    }
}
