//! Persistent settings and saved view templates.

use crate::model::{group_key, HardwareKind, SensorKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Columns {
    pub min: bool,
    pub max: bool,
    pub avg: bool,
    pub graph: bool,
}

impl Default for Columns {
    fn default() -> Self {
        Self { min: true, max: true, avg: false, graph: true }
    }
}

/// Everything that defines "what is visible": the thing a template saves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewState {
    /// Sensor types shown. Types not listed are hidden.
    pub kinds: BTreeSet<SensorKind>,
    /// Hardware categories shown.
    pub hw_kinds: BTreeSet<HardwareKind>,
    /// Individual devices hidden (by hardware id).
    pub hidden_hw: BTreeSet<String>,
    /// Individual sensors hidden (by sensor id).
    pub hidden_sensors: BTreeSet<String>,
    /// Expand/collapse overrides by node key; missing = default.
    pub open: BTreeMap<String, bool>,
    /// Per-type expansion override applied to every device ("expand all Temperatures").
    pub open_kinds: BTreeMap<SensorKind, bool>,
    pub columns: Columns,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            kinds: SensorKind::ALL.into_iter().collect(),
            hw_kinds: HardwareKind::ALL.into_iter().collect(),
            hidden_hw: BTreeSet::new(),
            hidden_sensors: BTreeSet::new(),
            open: BTreeMap::new(),
            open_kinds: BTreeMap::new(),
            columns: Columns::default(),
        }
    }
}

impl ViewState {
    pub fn only_kinds(kinds: &[SensorKind]) -> Self {
        Self { kinds: kinds.iter().copied().collect(), ..Default::default() }
    }

    pub fn only_hw(kinds: &[HardwareKind]) -> Self {
        Self { hw_kinds: kinds.iter().copied().collect(), ..Default::default() }
    }

    pub fn is_hw_open(&self, hw_id: &str) -> bool {
        self.open.get(hw_id).copied().unwrap_or(true)
    }

    pub fn is_group_open(&self, hw_id: &str, kind: SensorKind) -> bool {
        if let Some(v) = self.open.get(&group_key(hw_id, kind)) {
            return *v;
        }
        self.open_kinds.get(&kind).copied().unwrap_or(true)
    }

    pub fn is_sensor_open(&self, sensor_id: &str) -> bool {
        self.open.get(sensor_id).copied().unwrap_or(false)
    }

    /// Expand or collapse a sensor type in every device at once.
    pub fn set_kind_open(&mut self, kind: SensorKind, open: bool) {
        let suffix = format!("#{:?}", kind);
        self.open.retain(|k, _| !k.ends_with(&suffix));
        self.open_kinds.insert(kind, open);
    }

    pub fn set_all_open(&mut self, open: bool) {
        self.open.clear();
        self.open_kinds.clear();
        if !open {
            for k in SensorKind::ALL {
                self.open_kinds.insert(k, false);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    pub icon: String,
    pub view: ViewState,
}

pub fn default_templates() -> Vec<Template> {
    use egui_phosphor::regular as ph;
    let mut perf = ViewState::only_kinds(&[SensorKind::Clock, SensorKind::Utilization, SensorKind::Power]);
    perf.open.insert("cpu/Clock/cores".into(), true);
    vec![
        Template { name: "All sensors".into(), icon: ph::SQUARES_FOUR.into(), view: ViewState::default() },
        Template { name: "Temperatures".into(), icon: ph::THERMOMETER.into(), view: ViewState::only_kinds(&[SensorKind::Temperature]) },
        Template {
            name: "Thermals & Fans".into(),
            icon: ph::FAN.into(),
            view: ViewState::only_kinds(&[SensorKind::Temperature, SensorKind::Fan, SensorKind::Power]),
        },
        Template { name: "Performance".into(), icon: ph::GAUGE.into(), view: perf },
        Template { name: "GPU".into(), icon: ph::GRAPHICS_CARD.into(), view: ViewState::only_hw(&[HardwareKind::Gpu]) },
        Template { name: "Storage".into(), icon: ph::HARD_DRIVES.into(), view: ViewState::only_hw(&[HardwareKind::Storage]) },
        Template {
            name: "Battery".into(),
            icon: ph::BATTERY_HIGH.into(),
            view: ViewState::only_hw(&[HardwareKind::Battery]),
        },
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub templates: Vec<Template>,
    pub active_template: Option<String>,
    pub startup_template: Option<String>,
    pub view: ViewState,
    pub favorites: Vec<String>,
    pub refresh_ms: u64,
    pub fahrenheit: bool,
    pub always_on_top: bool,
    pub nvml: bool,
    pub color_values: bool,
    pub show_summaries: bool,
    pub compact: bool,
    pub snapshot_dir: Option<PathBuf>,
    pub snapshot_clipboard: bool,
    pub snapshot_scale: f32,
    pub log_dir: Option<PathBuf>,
    pub warn_temp: f64,
    pub hot_temp: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            templates: default_templates(),
            active_template: Some("All sensors".into()),
            startup_template: None,
            view: ViewState::default(),
            favorites: Vec::new(),
            refresh_ms: 1000,
            fahrenheit: false,
            always_on_top: false,
            nvml: true,
            color_values: true,
            show_summaries: true,
            compact: false,
            snapshot_dir: None,
            snapshot_clipboard: true,
            snapshot_scale: 2.0,
            log_dir: None,
            warn_temp: 75.0,
            hot_temp: 90.0,
        }
    }
}

pub fn app_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("DMonitor")
}

fn user_dir(sub: &str) -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join(sub).join("DMonitor")
}

impl Config {
    pub fn path() -> PathBuf {
        app_dir().join("config.json")
    }

    pub fn load() -> Self {
        let mut cfg: Config = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if cfg.templates.is_empty() {
            cfg.templates = default_templates();
        }
        cfg.refresh_ms = cfg.refresh_ms.clamp(250, 10_000);
        if let Some(name) = cfg.startup_template.clone() {
            if let Some(t) = cfg.templates.iter().find(|t| t.name == name) {
                cfg.view = t.view.clone();
                cfg.active_template = Some(name);
            }
        }
        cfg
    }

    pub fn save(&self) {
        let dir = app_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = dir.join("config.json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, Self::path());
            }
        }
    }

    pub fn snapshot_dir(&self) -> PathBuf {
        self.snapshot_dir.clone().unwrap_or_else(|| user_dir("Pictures"))
    }

    pub fn log_dir(&self) -> PathBuf {
        self.log_dir.clone().unwrap_or_else(|| user_dir("Documents").join("Logs"))
    }
}
