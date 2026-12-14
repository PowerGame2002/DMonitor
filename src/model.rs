//! Core data model: hardware -> sensor groups -> sensors (with optional children).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SensorKind {
    Voltage,
    Temperature,
    Fan,
    Power,
    Current,
    Counter,
    Clock,
    Utilization,
    Data,
    Performance,
    Throughput,
    Capacity,
    Level,
}

impl SensorKind {
    pub const ALL: [SensorKind; 13] = [
        SensorKind::Voltage,
        SensorKind::Temperature,
        SensorKind::Fan,
        SensorKind::Power,
        SensorKind::Current,
        SensorKind::Counter,
        SensorKind::Clock,
        SensorKind::Utilization,
        SensorKind::Data,
        SensorKind::Performance,
        SensorKind::Throughput,
        SensorKind::Capacity,
        SensorKind::Level,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SensorKind::Temperature => crate::i18n::t("Temperatures"),
            SensorKind::Fan => crate::i18n::t("Fans"),
            SensorKind::Voltage => crate::i18n::t("Voltages"),
            SensorKind::Power => crate::i18n::t("Powers"),
            SensorKind::Current => crate::i18n::t("Currents"),
            SensorKind::Clock => crate::i18n::t("Clocks"),
            SensorKind::Utilization => crate::i18n::t("Utilization"),
            SensorKind::Data => crate::i18n::t("Memory & Data"),
            SensorKind::Throughput => crate::i18n::t("Speed"),
            SensorKind::Counter => crate::i18n::t("Counters"),
            SensorKind::Capacity => crate::i18n::t("Capacities"),
            SensorKind::Level => crate::i18n::t("Levels"),
            SensorKind::Performance => crate::i18n::t("Performance"),
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            SensorKind::Temperature => crate::i18n::t("Temps"),
            SensorKind::Fan => crate::i18n::t("Fans"),
            SensorKind::Voltage => crate::i18n::t("Volts"),
            SensorKind::Power => crate::i18n::t("Power"),
            SensorKind::Current => crate::i18n::t("Current"),
            SensorKind::Clock => crate::i18n::t("Clocks"),
            SensorKind::Utilization => crate::i18n::t("Load"),
            SensorKind::Data => crate::i18n::t("Data"),
            SensorKind::Throughput => crate::i18n::t("Speed"),
            SensorKind::Counter => crate::i18n::t("Counters"),
            SensorKind::Capacity => crate::i18n::t("Capacity"),
            SensorKind::Level => crate::i18n::t("Levels"),
            SensorKind::Performance => crate::i18n::t("Limits"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HardwareKind {
    Mainboard,
    Cpu,
    Memory,
    Gpu,
    Storage,
    Battery,
    Network,
}

impl HardwareKind {
    pub const ALL: [HardwareKind; 7] = [
        HardwareKind::Mainboard,
        HardwareKind::Cpu,
        HardwareKind::Memory,
        HardwareKind::Gpu,
        HardwareKind::Storage,
        HardwareKind::Battery,
        HardwareKind::Network,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HardwareKind::Mainboard => crate::i18n::t("Mainboard"),
            HardwareKind::Cpu => crate::i18n::t("Processor"),
            HardwareKind::Memory => crate::i18n::t("Memory"),
            HardwareKind::Gpu => crate::i18n::t("Graphics"),
            HardwareKind::Storage => crate::i18n::t("Storage"),
            HardwareKind::Battery => crate::i18n::t("Battery"),
            HardwareKind::Network => crate::i18n::t("Network"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Celsius,
    Rpm,
    Volt,
    Watt,
    Ampere,
    MHz,
    Percent,
    MegaByte,
    GigaByte,
    TeraByte,
    MBps,
    Mbps,
    KIops,
    Ms,
    Hours,
    Minutes,
    Count,
    MWh,
    GTps,
    Lanes,
    Flag,
    PState,
}

impl Unit {
    pub fn suffix(self, fahrenheit: bool) -> &'static str {
        match self {
            Unit::Celsius => {
                if fahrenheit {
                    "°F"
                } else {
                    "°C"
                }
            }
            Unit::Rpm => "RPM",
            Unit::Volt => "V",
            Unit::Watt => "W",
            Unit::Ampere => "A",
            Unit::MHz => "MHz",
            Unit::Percent => "%",
            Unit::MegaByte => "MB",
            Unit::GigaByte => "GB",
            Unit::TeraByte => "TB",
            Unit::MBps => "MB/s",
            Unit::Mbps => "Mbps",
            Unit::KIops => "KIOPS",
            Unit::Ms => "ms",
            Unit::Hours => crate::i18n::t("hrs"),
            Unit::Minutes => "min",
            Unit::Count => "",
            Unit::MWh => "mWh",
            Unit::GTps => "GT/s",
            Unit::Lanes => "x",
            Unit::Flag => "",
            Unit::PState => "",
        }
    }

    /// Convert a raw (metric) value to the display value.
    pub fn display_value(self, v: f64, fahrenheit: bool) -> f64 {
        match self {
            Unit::Celsius if fahrenheit => v * 9.0 / 5.0 + 32.0,
            _ => v,
        }
    }

    pub fn format(self, v: f64, fahrenheit: bool) -> String {
        let d = self.display_value(v, fahrenheit);
        match self {
            Unit::Celsius => format!("{:.1} {}", d, self.suffix(fahrenheit)),
            Unit::Rpm => format!("{:.0} RPM", d),
            Unit::Volt => format!("{:.3} V", d),
            Unit::Watt => format!("{:.2} W", d),
            Unit::Ampere => format!("{:.2} A", d),
            Unit::MHz => format!("{:.1} MHz", d),
            Unit::Percent => format!("{:.1} %", d),
            Unit::MegaByte => format!("{:.1} MB", d),
            Unit::GigaByte => format!("{:.1} GB", d),
            Unit::TeraByte => format!("{:.2} TB", d),
            Unit::MBps => format!("{:.2} MB/s", d),
            Unit::Mbps => format!("{:.2} Mbps", d),
            Unit::KIops => format!("{:.2} KIOPS", d),
            Unit::Ms => format!("{:.2} ms", d),
            Unit::Hours => format!("{:.0} {}", d, crate::i18n::t("hrs")),
            Unit::Minutes => format!("{:.0} min", d),
            Unit::Count => format!("{:.0}", d),
            Unit::MWh => format!("{:.0} mWh", d),
            Unit::GTps => format!("{:.2} GT/s", d),
            Unit::Lanes => format!("x{:.0}", d),
            Unit::Flag => {
                if d >= 0.5 {
                    crate::i18n::t("Yes").to_string()
                } else {
                    crate::i18n::t("No").to_string()
                }
            }
            Unit::PState => format!("P{:.0}", d),
        }
    }

    /// Compact format used in device summaries.
    pub fn format_short(self, v: f64, fahrenheit: bool) -> String {
        let d = self.display_value(v, fahrenheit);
        match self {
            Unit::Celsius => format!("{:.0}{}", d, self.suffix(fahrenheit)),
            Unit::Percent => format!("{:.0}%", d),
            Unit::Watt => format!("{:.1} W", d),
            Unit::MHz => {
                if d >= 1000.0 {
                    format!("{:.2} GHz", d / 1000.0)
                } else {
                    format!("{:.0} MHz", d)
                }
            }
            Unit::Rpm => format!("{:.0} RPM", d),
            _ => self.format(v, fahrenheit),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub avg: Option<f64>,
    pub history: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct Sensor {
    pub id: String,
    pub name: String,
    pub kind: SensorKind,
    pub unit: Unit,
    pub value: Option<f64>,
    pub children: Vec<Sensor>,
    pub stats: Stats,
}

impl Sensor {
    pub fn child(&mut self, key: &str, name: impl Into<String>, value: Option<f64>) -> &mut Sensor {
        let id = format!("{}/{}", self.id, key);
        self.children.push(Sensor {
            id,
            name: name.into(),
            kind: self.kind,
            unit: self.unit,
            value,
            children: Vec::new(),
            stats: Stats::default(),
        });
        self.children.last_mut().unwrap()
    }

    pub fn for_each_mut(&mut self, f: &mut impl FnMut(&mut Sensor)) {
        f(self);
        for c in &mut self.children {
            c.for_each_mut(f);
        }
    }
}

#[derive(Clone, Debug)]
pub struct SensorGroup {
    pub kind: SensorKind,
    pub sensors: Vec<Sensor>,
}

#[derive(Clone, Debug)]
pub struct Hardware {
    pub id: String,
    pub name: String,
    pub kind: HardwareKind,
    pub tooltip: Option<String>,
    pub groups: Vec<SensorGroup>,
}

impl Hardware {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: HardwareKind) -> Self {
        Self { id: id.into(), name: name.into(), kind, tooltip: None, groups: Vec::new() }
    }

    pub fn add(
        &mut self,
        kind: SensorKind,
        key: &str,
        name: impl Into<String>,
        unit: Unit,
        value: Option<f64>,
    ) -> &mut Sensor {
        let id = format!("{}/{:?}/{}", self.id, kind, key);
        let gi = match self.groups.iter().position(|g| g.kind == kind) {
            Some(i) => i,
            None => {
                self.groups.push(SensorGroup { kind, sensors: Vec::new() });
                self.groups.len() - 1
            }
        };
        let g = &mut self.groups[gi];
        g.sensors.push(Sensor {
            id,
            name: name.into(),
            kind,
            unit,
            value,
            children: Vec::new(),
            stats: Stats::default(),
        });
        g.sensors.last_mut().unwrap()
    }

    pub fn finalize(&mut self) {
        self.groups.retain(|g| !g.sensors.is_empty());
        self.groups.sort_by_key(|g| g.kind);
    }

    pub fn group_key(&self, kind: SensorKind) -> String {
        group_key(&self.id, kind)
    }
}

pub fn group_key(hw_id: &str, kind: SensorKind) -> String {
    format!("{}#{:?}", hw_id, kind)
}
