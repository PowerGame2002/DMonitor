//! Network adapters: live download/upload speed and session totals.

use super::pdh::{CounterId, PdhQuery};
use super::Provider;
use crate::model::*;
use std::collections::HashMap;
use std::time::Instant;

pub struct NetworkProvider {
    q: Option<PdhQuery>,
    rx: Option<CounterId>,
    tx: Option<CounterId>,
    phys: Option<CounterId>,
    totals: HashMap<String, (f64, f64)>,
    last: Instant,
}

const IGNORE: &[&str] = &[
    "isatap", "teredo", "6to4", "kernel debug", "loopback", "wan miniport", "pseudo-interface", "switch extension",
    "ip-https", "*",
];

impl NetworkProvider {
    pub fn new() -> Self {
        let mut q = PdhQuery::new();
        let (mut rx, mut tx, mut phys) = (None, None, None);
        if let Some(q) = q.as_mut() {
            // "Network Interface" = physical NICs (always shown); "Network Adapter" adds virtual/VPN ones.
            phys = q.add(r"\Network Interface(*)\Bytes Total/sec");
            rx = q.add(r"\Network Adapter(*)\Bytes Received/sec");
            tx = q.add(r"\Network Adapter(*)\Bytes Sent/sec");
            if rx.is_none() {
                rx = q.add(r"\Network Interface(*)\Bytes Received/sec");
                tx = q.add(r"\Network Interface(*)\Bytes Sent/sec");
            }
            q.collect();
        }
        Self { q, rx, tx, phys, totals: HashMap::new(), last: Instant::now() }
    }
}

impl Provider for NetworkProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let Some(q) = self.q.as_ref() else { return };
        q.collect();
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        let rx = self.rx.map(|c| q.array(c)).unwrap_or_default();
        let tx = self.tx.map(|c| q.array(c)).unwrap_or_default();
        let phys: Vec<String> = self.phys.map(|c| q.array(c)).unwrap_or_default().into_iter().map(|(n, _)| n).collect();
        let mut names: Vec<String> = rx.iter().map(|(n, _)| n.clone()).collect();
        names.sort();
        names.dedup();
        for name in names {
            let lower = name.to_lowercase();
            if IGNORE.iter().any(|i| lower.contains(i)) {
                continue;
            }
            let down = rx.iter().find(|(n, _)| *n == name).map(|(_, v)| *v).unwrap_or(0.0);
            let up = tx.iter().find(|(n, _)| *n == name).map(|(_, v)| *v).unwrap_or(0.0);
            let t = self.totals.entry(name.clone()).or_insert((0.0, 0.0));
            t.0 += down * dt;
            t.1 += up * dt;
            // Virtual adapters only appear once they have carried traffic.
            if !phys.contains(&name) && t.0 + t.1 < 1.0 {
                continue;
            }
            let display = name.replace('[', "(").replace(']', ")");
            let mut hw = Hardware::new(format!("net/{}", name), display, HardwareKind::Network);
            hw.add(SensorKind::Throughput, "down", "Download Speed", Unit::Mbps, Some(down * 8.0 / 1e6));
            hw.add(SensorKind::Throughput, "up", "Upload Speed", Unit::Mbps, Some(up * 8.0 / 1e6));
            hw.add(SensorKind::Data, "down_total", "Downloaded (session)", Unit::MegaByte, Some(t.0 / 1e6));
            hw.add(SensorKind::Data, "up_total", "Uploaded (session)", Unit::MegaByte, Some(t.1 / 1e6));
            out.push(hw);
        }
    }
}
