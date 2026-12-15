//! Visual design: palette, fonts and egui style.

use crate::model::{HardwareKind, SensorKind};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle};
use egui_phosphor::regular as ph;
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x0A, 0x0D, 0x13);
pub const PANEL: Color32 = Color32::from_rgb(0x0F, 0x13, 0x1B);
pub const SURFACE: Color32 = Color32::from_rgb(0x12, 0x17, 0x21);
pub const ROW_ALT: Color32 = Color32::from_rgb(0x14, 0x1A, 0x25);
pub const HW_ROW: Color32 = Color32::from_rgb(0x19, 0x20, 0x2E);
pub const HOVER: Color32 = Color32::from_rgb(0x1D, 0x26, 0x37);
pub const BORDER: Color32 = Color32::from_rgb(0x22, 0x2B, 0x3B);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xE9, 0xF0);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x95, 0x9E, 0xB2);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x5E, 0x68, 0x7C);
pub const ACCENT: Color32 = Color32::from_rgb(0x22, 0xD3, 0xEE);
#[allow(dead_code)]
pub const ACCENT2: Color32 = Color32::from_rgb(0xA8, 0x55, 0xF7);
pub const OK: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
pub const WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const HOT: Color32 = Color32::from_rgb(0xF8, 0x5A, 0x5A);
pub const RECORD: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);

pub fn kind_color(k: SensorKind) -> Color32 {
    match k {
        SensorKind::Temperature => Color32::from_rgb(0xFF, 0x7A, 0x6B),
        SensorKind::Fan => Color32::from_rgb(0x38, 0xBD, 0xF8),
        SensorKind::Voltage => Color32::from_rgb(0xFA, 0xCC, 0x15),
        SensorKind::Power => Color32::from_rgb(0xFB, 0x92, 0x3C),
        SensorKind::Current => Color32::from_rgb(0xF4, 0x72, 0xB6),
        SensorKind::Clock => Color32::from_rgb(0xA7, 0x8B, 0xFA),
        SensorKind::Utilization => Color32::from_rgb(0x34, 0xD3, 0x99),
        SensorKind::Data => Color32::from_rgb(0x60, 0xA5, 0xFA),
        SensorKind::Throughput => Color32::from_rgb(0x2D, 0xD4, 0xBF),
        SensorKind::Counter => Color32::from_rgb(0x94, 0xA3, 0xB8),
        SensorKind::Capacity => Color32::from_rgb(0xA3, 0xE6, 0x35),
        SensorKind::Level => Color32::from_rgb(0x4A, 0xDE, 0x80),
        SensorKind::Performance => Color32::from_rgb(0xF8, 0x71, 0x71),
    }
}

pub fn kind_icon(k: SensorKind) -> &'static str {
    match k {
        SensorKind::Temperature => ph::THERMOMETER,
        SensorKind::Fan => ph::FAN,
        SensorKind::Voltage => ph::LIGHTNING,
        SensorKind::Power => ph::FIRE,
        SensorKind::Current => ph::PULSE,
        SensorKind::Clock => ph::CLOCK,
        SensorKind::Utilization => ph::CHART_BAR,
        SensorKind::Data => ph::DATABASE,
        SensorKind::Throughput => ph::SPEEDOMETER,
        SensorKind::Counter => ph::HASH,
        SensorKind::Capacity => ph::BATTERY_HIGH,
        SensorKind::Level => ph::STACK,
        SensorKind::Performance => ph::GAUGE,
    }
}

pub fn hw_color(k: HardwareKind) -> Color32 {
    match k {
        HardwareKind::Mainboard => Color32::from_rgb(0x94, 0xA3, 0xB8),
        HardwareKind::Cpu => ACCENT,
        HardwareKind::Memory => Color32::from_rgb(0x60, 0xA5, 0xFA),
        HardwareKind::Gpu => Color32::from_rgb(0x4A, 0xDE, 0x80),
        HardwareKind::Storage => Color32::from_rgb(0xFB, 0xBF, 0x24),
        HardwareKind::Battery => Color32::from_rgb(0xA3, 0xE6, 0x35),
        HardwareKind::Network => Color32::from_rgb(0xA7, 0x8B, 0xFA),
    }
}

pub fn hw_icon(k: HardwareKind) -> &'static str {
    match k {
        HardwareKind::Mainboard => ph::CIRCUITRY,
        HardwareKind::Cpu => ph::CPU,
        HardwareKind::Memory => ph::MEMORY,
        HardwareKind::Gpu => ph::GRAPHICS_CARD,
        HardwareKind::Storage => ph::HARD_DRIVE,
        HardwareKind::Battery => ph::BATTERY_HIGH,
        HardwareKind::Network => ph::NETWORK,
    }
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_sb(size: f32) -> FontId {
    FontId::new(size, semibold())
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let sys = crate::fonts::paths();
    let regular = crate::fonts::read(&sys.regular);
    let semi = crate::fonts::read(&sys.semibold);
    if let Some(bytes) = regular {
        fonts.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".into());
    }
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let mut sb_family = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(bytes) = semi {
        fonts.font_data.insert("segoe-sb".into(), Arc::new(egui::FontData::from_owned(bytes)));
        sb_family.insert(0, "segoe-sb".into());
    }
    fonts.families.insert(semibold(), sb_family);
    if let Some(bytes) = crate::fonts::read(&sys.mono) {
        fonts.font_data.insert("cascadia".into(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "cascadia".into());
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, font_sb(18.0)),
            (TextStyle::Body, font(13.5)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
            (TextStyle::Button, font(13.0)),
            (TextStyle::Small, font(11.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.window_margin = Margin::same(14);
        style.spacing.menu_margin = Margin::same(6);
        style.interaction.tooltip_delay = 0.35;

        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = Color32::from_rgb(0x12, 0x17, 0x21);
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = Color32::from_rgb(0x0B, 0x0F, 0x16);
        v.faint_bg_color = ROW_ALT;
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT.linear_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.override_text_color = None;
        let r = CornerRadius::same(7);
        v.widgets.noninteractive.bg_fill = SURFACE;
        v.widgets.noninteractive.weak_bg_fill = SURFACE;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
        v.widgets.noninteractive.corner_radius = r;
        v.widgets.inactive.bg_fill = Color32::from_rgb(0x1A, 0x21, 0x2E);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x17, 0x1D, 0x29);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x25, 0x2E, 0x40));
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.inactive.corner_radius = r;
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x22, 0x2B, 0x3C);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x20, 0x29, 0x39);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x34, 0x40, 0x58));
        v.widgets.hovered.fg_stroke = Stroke::new(1.5, TEXT);
        v.widgets.hovered.corner_radius = r;
        v.widgets.active.bg_fill = Color32::from_rgb(0x26, 0x31, 0x45);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x26, 0x31, 0x45);
        v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.active.fg_stroke = Stroke::new(1.5, TEXT);
        v.widgets.active.corner_radius = r;
        v.widgets.open = v.widgets.active;
        v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) };
        v.window_shadow = egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(160) };
    });
}

/// Temperature-aware value color.
pub fn value_color(kind: SensorKind, v: f64, warn: f64, hot: f64) -> Color32 {
    match kind {
        SensorKind::Temperature => {
            if v >= hot {
                HOT
            } else if v >= warn {
                WARN
            } else if v < 45.0 {
                Color32::from_rgb(0x7D, 0xD3, 0xFC)
            } else {
                TEXT
            }
        }
        SensorKind::Utilization => {
            if v >= 95.0 {
                WARN
            } else {
                TEXT
            }
        }
        SensorKind::Performance => {
            if v >= 0.5 {
                WARN
            } else {
                TEXT_DIM
            }
        }
        _ => TEXT,
    }
}

// ------------------------------------------------------------------ tray tiles ----

/// Tray tile without fill: the value in its colour on this dark square.
pub const TILE_DARK: Color32 = Color32::from_rgb(0x0F, 0x13, 0x1B);
/// Filled tile for values that have no hot / cold (power), or with coloring off.
pub const TILE_NEUTRAL: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
/// Filled tile while the sensor has no value.
pub const TILE_MISSING: Color32 = Color32::from_rgb(0x33, 0x41, 0x55);

const COOL: Color32 = Color32::from_rgb(0x22, 0xD3, 0xEE);
const LIME: Color32 = Color32::from_rgb(0xA3, 0xE6, 0x35);
const ORANGE: Color32 = Color32::from_rgb(0xFB, 0x92, 0x3C);
const DEEP_RED: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);

/// Fill color for a temperature (°C), following the "Warm from" / "Hot from" settings:
/// cyan when cool, green, lime, yellow at warm, orange halfway, red at hot, deep red past it.
pub fn temp_scale(v: f64, warn: f64, hot: f64) -> Color32 {
    let hot = hot.max(warn + 1.0);
    lerp_stops(&[(warn - 35.0, COOL), (warn - 20.0, OK), (warn - 10.0, LIME), (warn, WARN), ((warn + hot) / 2.0, ORANGE), (hot, HOT), (hot + 10.0, DEEP_RED)], v)
}

/// Fill color for a load percentage.
pub fn load_scale(v: f64) -> Color32 {
    lerp_stops(&[(0.0, COOL), (50.0, OK), (80.0, WARN), (90.0, ORANGE), (100.0, HOT)], v)
}

fn lerp_stops(stops: &[(f64, Color32)], v: f64) -> Color32 {
    let (first, last) = (stops[0], stops[stops.len() - 1]);
    if v.is_nan() || v <= first.0 {
        return first.1;
    }
    if v >= last.0 {
        return last.1;
    }
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if v <= b {
            let k = ((v - a) / (b - a)) as f32;
            let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
            return Color32::from_rgb(mix(ca.r(), cb.r()), mix(ca.g(), cb.g()), mix(ca.b(), cb.b()));
        }
    }
    last.1
}

/// Black or white, whichever reads better on `bg` (WCAG contrast).
pub fn ink_on(bg: Color32) -> Color32 {
    let lin = |c: u8| {
        let c = c as f64 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * lin(bg.r()) + 0.7152 * lin(bg.g()) + 0.0722 * lin(bg.b());
    let (dark, light) = ((l + 0.05) / 0.05, 1.05 / (l + 0.05));
    if dark >= light {
        Color32::from_rgb(0x0A, 0x0D, 0x13)
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_scale_follows_the_thresholds() {
        assert_eq!(temp_scale(20.0, 75.0, 90.0), COOL);
        assert_eq!(temp_scale(55.0, 75.0, 90.0), OK);
        assert_eq!(temp_scale(75.0, 75.0, 90.0), WARN);
        assert_eq!(temp_scale(90.0, 75.0, 90.0), HOT);
        assert_eq!(temp_scale(120.0, 75.0, 90.0), DEEP_RED);
        // Lower thresholds move the colors with them.
        assert_eq!(temp_scale(60.0, 60.0, 70.0), WARN);
        // Between two stops the color is in between.
        let mid = temp_scale(60.0, 75.0, 90.0);
        assert!(mid != OK && mid != LIME && mid.r() > OK.r() && mid.r() < LIME.r());
        // Hot not above warm must not divide by zero.
        assert_eq!(temp_scale(80.0, 80.0, 80.0), WARN);
    }

    #[test]
    fn ink_reads_on_every_fill() {
        for bg in [COOL, OK, LIME, WARN, ORANGE, HOT, TILE_NEUTRAL] {
            assert_eq!(ink_on(bg), Color32::from_rgb(0x0A, 0x0D, 0x13), "{:?}", bg);
        }
        assert_eq!(ink_on(TILE_MISSING), Color32::WHITE);
        assert_eq!(ink_on(TILE_DARK), Color32::WHITE);
    }
}
