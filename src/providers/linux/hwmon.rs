//! hwmon (`/sys/class/hwmon`): temperatures, fans, voltages, currents, power and clocks
//! of every chip the kernel has a driver for. Each chip is attached to the device it
//! belongs to (CPU, GPU, drive, network adapter) or, for super-I/O, EC and ACPI
//! chips, to the mainboard. Entries share ids with the other providers and merge.

use super::super::procfs::pretty_label;
use super::{read, read_i64, Provider};
use crate::model::*;
use std::path::{Path, PathBuf};

const HWMON: &str = "/sys/class/hwmon";

#[derive(Clone, PartialEq)]
enum Target {
    Cpu,
    Gpu(String),
    Disk(String),
    Net(String),
    Mainboard,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Plain,
    /// coretemp "Core N": shown as a child of "Cores (Max)".
    CpuCore,
}

struct Input {
    file: PathBuf,
    kind: SensorKind,
    unit: Unit,
    scale: f64,
    key: String,
    name: String,
    role: Role,
}

struct Chip {
    target: Target,
    fallback_name: String,
    inputs: Vec<Input>,
}

pub struct HwmonProvider {
    chips: Vec<Chip>,
    board: String,
}

fn board_name() -> String {
    let dmi = Path::new("/sys/class/dmi/id");
    let pick = |a: &str, b: &str| {
        let v = read(dmi.join(a)).unwrap_or_default();
        let p = read(dmi.join(b)).unwrap_or_default();
        let bad = |s: &str| s.is_empty() || s.to_lowercase().contains("to be filled") || s.eq_ignore_ascii_case("default string");
        (!bad(&p)).then(|| if bad(&v) || p.to_lowercase().starts_with(&v.to_lowercase()) { p.clone() } else { format!("{} {}", v, p) })
    };
    pick("board_vendor", "board_name")
        .or_else(|| pick("sys_vendor", "product_name"))
        .or_else(|| std::fs::read_to_string("/proc/device-tree/model").ok().map(|s| s.trim_end_matches('\0').trim().to_string()).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "Mainboard".into())
}

fn target_of(chip: &str, dir: &Path) -> Option<Target> {
    let dev = dir.join("device");
    let c = chip.to_ascii_lowercase();
    // Batteries and chargers are covered by the battery provider.
    if c.starts_with("bat") || c == "ac" || c.starts_with("adp") || c.starts_with("ucsi_source") || c.contains("charger") {
        return None;
    }
    if matches!(c.as_str(), "coretemp" | "k10temp" | "k8temp" | "zenpower" | "cpu_thermal" | "fam15h_power" | "via_cputemp") {
        return Some(Target::Cpu);
    }
    if matches!(c.as_str(), "amdgpu" | "radeon" | "nouveau" | "i915" | "xe") {
        return super::link_name(&dev).map(Target::Gpu);
    }
    if c == "nvme" {
        let ctrl = super::link_name(&dev)?;
        let block = super::dir_names(Path::new("/sys/class/nvme").join(&ctrl)).into_iter().find(|n| n.starts_with(&format!("{}n", ctrl)))?;
        return Some(Target::Disk(super::disk_key(&block)));
    }
    if c == "drivetemp" {
        let block = super::dir_names(dev.join("block")).into_iter().next()?;
        return Some(Target::Disk(super::disk_key(&block)));
    }
    if let Some(ifname) = super::dir_names(dev.join("net")).into_iter().next() {
        return Some(Target::Net(ifname));
    }
    Some(Target::Mainboard)
}

/// (kind, unit, scale to display unit)
fn kind_of(prefix: &str) -> Option<(SensorKind, Unit, f64)> {
    Some(match prefix {
        "temp" => (SensorKind::Temperature, Unit::Celsius, 1e-3),
        "fan" => (SensorKind::Fan, Unit::Rpm, 1.0),
        "in" => (SensorKind::Voltage, Unit::Volt, 1e-3),
        "curr" => (SensorKind::Current, Unit::Ampere, 1e-3),
        "power" => (SensorKind::Power, Unit::Watt, 1e-6),
        "freq" => (SensorKind::Clock, Unit::MHz, 1e-6),
        _ => return None,
    })
}

/// Sensor key and name for one input of a chip; `None` hides it.
fn naming(chip: &str, target: &Target, prefix: &str, n: u32, label: Option<&str>, multi: Option<usize>) -> Option<(String, String, Role)> {
    let c = chip.to_ascii_lowercase();
    let l = label.unwrap_or("");
    let ll = l.to_ascii_lowercase();
    let generic = || {
        let what = match prefix {
            "temp" => "Temperature",
            "fan" => "Fan",
            "in" => "Voltage",
            "curr" => "Current",
            "power" => "Power",
            _ => "Clock",
        };
        format!("{} #{}", what, n)
    };
    let named = |key: &str, name: &str| Some((key.to_string(), name.to_string(), Role::Plain));
    match target {
        Target::Cpu => {
            let pkg = multi.map(|i| format!(" #{}", i)).unwrap_or_default();
            let kp = multi.map(|i| i.to_string()).unwrap_or_default();
            if prefix == "temp" {
                if let Some(core) = ll.strip_prefix("core ") {
                    return Some((format!("c{}{}", kp, core.trim()), format!("Core #{}", core.trim()), Role::CpuCore));
                }
                if ll.starts_with("package id") || (c == "cpu_thermal" && n == 1) {
                    return Some((format!("package{}", kp), format!("Package{}", pkg), Role::Plain));
                }
                return match ll.as_str() {
                    "tctl" => named(&format!("tctl{}", kp), &format!("Package (Tctl){}", pkg)),
                    "tdie" => named(&format!("tdie{}", kp), &format!("Die (Tdie){}", pkg)),
                    s if s.starts_with("tccd") => named(&format!("ccd{}{}", kp, &s[4..]), &format!("CCD #{}{}", &s[4..], pkg)),
                    _ => Some((format!("{}{}{}", c, kp, n), if l.is_empty() { generic() } else { pretty_label(l) }, Role::Plain)),
                };
            }
            Some((format!("{}{}_{}{}", c, kp, prefix, n), if l.is_empty() { generic() } else { pretty_label(l) }, Role::Plain))
        }
        Target::Gpu(_) => match (prefix, ll.as_str()) {
            ("temp", "edge") => named("gpu", "GPU"),
            ("temp", "junction") => named("hotspot", "Hot Spot"),
            ("temp", "mem") => named("memory", "Memory"),
            ("temp", "") if n == 1 => named("gpu", "GPU"),
            ("fan", _) => Some((format!("fan{}", n - 1), if n == 1 { "GPU".into() } else { format!("GPU #{}", n) }, Role::Plain)),
            ("power", _) if n == 1 => named("gpu", "GPU"),
            ("in", "vddgfx") => named("gpu", "GPU"),
            ("in", "vddnb") => named("soc", "SoC"),
            ("freq", "sclk") => named("graphics", "Graphics"),
            ("freq", "mclk") => named("memory", "Memory"),
            _ => Some((format!("{}{}", prefix, n), if l.is_empty() { generic() } else { pretty_label(l) }, Role::Plain)),
        },
        Target::Disk(_) => match prefix {
            "temp" if ll == "composite" || (c == "drivetemp" && n == 1) || (ll.is_empty() && n == 1) => named("composite", "Assembly"),
            "temp" if ll.starts_with("sensor ") => named(&format!("s{}", &ll[7..]), &format!("Sensor {}", &ll[7..])),
            _ => Some((format!("{}{}", prefix, n), if l.is_empty() { generic() } else { pretty_label(l) }, Role::Plain)),
        },
        Target::Net(_) => Some((format!("{}{}", prefix, n), if l.is_empty() { if prefix == "temp" { "Adapter".into() } else { generic() } } else { pretty_label(l) }, Role::Plain)),
        Target::Mainboard => {
            let key = format!("{}{}_{}{}", c, multi.map(|i| i.to_string()).unwrap_or_default(), prefix, n);
            let name = if c == "acpitz" {
                format!("ACPI Thermal Zone{}", multi.map(|i| format!(" #{}", i)).unwrap_or_default())
            } else if c.starts_with("pch_") {
                "PCH".to_string()
            } else if !l.is_empty() {
                pretty_label(l)
            } else {
                format!("{} {}", chip, generic())
            };
            Some((key, name, Role::Plain))
        }
    }
}

fn scan_chip(dir: &Path, chip: &str, target: &Target, multi: Option<usize>) -> Vec<Input> {
    // (prefix, n) -> file ("_input" preferred over "_average")
    let mut found: Vec<(String, u32, PathBuf)> = Vec::new();
    for f in super::dir_names(dir) {
        let (stem, kind) = match f.rsplit_once('_') {
            Some(x) => x,
            None => continue,
        };
        if kind != "input" && kind != "average" {
            continue;
        }
        let prefix: String = stem.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        let Ok(n) = stem[prefix.len()..].parse::<u32>() else { continue };
        if kind_of(&prefix).is_none() {
            continue;
        }
        match found.iter_mut().find(|(p, i, _)| *p == prefix && *i == n) {
            Some(e) if kind == "input" => e.2 = dir.join(&f),
            Some(_) => {}
            None => found.push((prefix, n, dir.join(&f))),
        }
    }
    let order = ["temp", "fan", "in", "curr", "power", "freq"];
    found.sort_by_key(|(p, n, _)| (order.iter().position(|o| o == p).unwrap_or(9), *n));
    let mut out = Vec::new();
    for (prefix, n, file) in found {
        let Some((kind, unit, scale)) = kind_of(&prefix) else { continue };
        // Inputs that cannot be read now (unplugged, EIO) are skipped for good.
        let Some(raw) = read_i64(&file) else { continue };
        let v = raw as f64 * scale;
        if kind == SensorKind::Temperature && !(-40.0..150.0).contains(&v) {
            continue; // unconnected thermistor (-128, 127.5 …)
        }
        let label = read(dir.join(format!("{}{}_label", prefix, n)));
        let Some((key, name, role)) = naming(chip, target, &prefix, n, label.as_deref(), multi) else { continue };
        out.push(Input { file, kind, unit, scale, key, name, role });
    }
    out
}

impl HwmonProvider {
    pub fn new() -> Self {
        let mut found: Vec<(String, PathBuf, Target)> = Vec::new();
        for h in super::dir_names(HWMON) {
            let dir = PathBuf::from(HWMON).join(&h);
            let Some(chip) = read(dir.join("name")) else { continue };
            let Some(target) = target_of(&chip, &dir) else { continue };
            found.push((chip, dir, target));
        }
        let mut chips = Vec::new();
        for (i, (chip, dir, target)) in found.iter().enumerate() {
            // Several chips of the same driver on one device (two CPU packages, two ACPI zones).
            let same: Vec<usize> = found.iter().enumerate().filter(|(_, (c, _, t))| c == chip && t == target).map(|(j, _)| j).collect();
            let multi = (same.len() > 1).then(|| same.iter().position(|&j| j == i).unwrap_or(0));
            let inputs = scan_chip(dir, chip, target, multi);
            if !inputs.is_empty() {
                chips.push(Chip { target: target.clone(), fallback_name: chip.clone(), inputs });
            }
        }
        let board = if chips.iter().any(|c| c.target == Target::Mainboard) { board_name() } else { String::new() };
        Self { chips, board }
    }
}

impl Provider for HwmonProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let mut list: Vec<Hardware> = Vec::new();
        let mut cores: Vec<(String, String, Option<f64>)> = Vec::new();
        for chip in &self.chips {
            let (id, name, kind) = match &chip.target {
                Target::Cpu => ("cpu".to_string(), String::new(), HardwareKind::Cpu),
                Target::Gpu(slot) => (format!("gpu/{}", slot), chip.fallback_name.clone(), HardwareKind::Gpu),
                Target::Disk(key) => (format!("disk/{}", key), String::new(), HardwareKind::Storage),
                Target::Net(ifname) => (format!("net/{}", ifname), ifname.clone(), HardwareKind::Network),
                Target::Mainboard => ("mainboard".to_string(), self.board.clone(), HardwareKind::Mainboard),
            };
            let hi = match list.iter().position(|h| h.id == id) {
                Some(i) => i,
                None => {
                    list.push(Hardware::new(id, name, kind));
                    list.len() - 1
                }
            };
            for inp in &chip.inputs {
                let v = read_i64(&inp.file).map(|r| r as f64 * inp.scale).filter(|v| inp.kind != SensorKind::Temperature || (-40.0..150.0).contains(v));
                match inp.role {
                    Role::CpuCore => cores.push((inp.key.clone(), inp.name.clone(), v)),
                    Role::Plain => {
                        list[hi].add(inp.kind, &inp.key, inp.name.clone(), inp.unit, v);
                    }
                }
            }
        }
        if !cores.is_empty() {
            let max = cores.iter().filter_map(|c| c.2).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
            let i = match list.iter().position(|h| h.id == "cpu") {
                Some(i) => i,
                None => {
                    list.push(Hardware::new("cpu", "", HardwareKind::Cpu));
                    list.len() - 1
                }
            };
            // "Cores (Max)" first, like on Windows.
            let mut tmp = Hardware::new("cpu", "", HardwareKind::Cpu);
            let s = tmp.add(SensorKind::Temperature, "cores", "Cores (Max)", Unit::Celsius, max);
            for (key, name, v) in cores {
                s.child(&key, name, v);
            }
            let parent = tmp.groups.remove(0).sensors.remove(0);
            match list[i].groups.iter_mut().find(|g| g.kind == SensorKind::Temperature) {
                Some(g) => g.sensors.insert(0, parent),
                None => list[i].groups.push(SensorGroup { kind: SensorKind::Temperature, sensors: vec![parent] }),
            }
        }
        out.extend(list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let n = |chip: &str, t: Target, p: &str, i: u32, l: Option<&str>| naming(chip, &t, p, i, l, None).map(|(k, n, _)| (k, n));
        assert_eq!(n("coretemp", Target::Cpu, "temp", 1, Some("Package id 0")), Some(("package".into(), "Package".into())));
        assert_eq!(naming("coretemp", &Target::Cpu, "temp", 2, Some("Core 4"), None).map(|x| (x.0, x.1, x.2 == Role::CpuCore)), Some(("c4".into(), "Core #4".into(), true)));
        assert_eq!(n("k10temp", Target::Cpu, "temp", 1, Some("Tctl")), Some(("tctl".into(), "Package (Tctl)".into())));
        assert_eq!(n("amdgpu", Target::Gpu("x".into()), "temp", 2, Some("junction")), Some(("hotspot".into(), "Hot Spot".into())));
        assert_eq!(n("nvme", Target::Disk("x".into()), "temp", 1, Some("Composite")), Some(("composite".into(), "Assembly".into())));
        assert_eq!(n("nvme", Target::Disk("x".into()), "temp", 2, Some("Sensor 1")), Some(("s1".into(), "Sensor 1".into())));
        assert_eq!(n("asus", Target::Mainboard, "fan", 1, Some("cpu_fan")), Some(("asus_fan1".into(), "CPU Fan".into())));
        assert_eq!(n("acpitz", Target::Mainboard, "temp", 1, None), Some(("acpitz_temp1".into(), "ACPI Thermal Zone".into())));
    }
}
