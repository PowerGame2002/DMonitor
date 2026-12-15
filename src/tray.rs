//! Sensor values in the tray: one small tile per sensor in the Windows notification area and
//! the Linux system tray (StatusNotifierItem), one text item in the macOS menu bar.
//!
//! Everything here runs on the UI thread, from `App::logic`, which eframe keeps calling while
//! the window is minimized (the sampler asks for a repaint after every sample).

use crate::i18n::t;
use std::sync::mpsc::{channel, Receiver};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// One sensor to show, already formatted by the app.
#[derive(Clone, PartialEq)]
#[cfg_attr(target_os = "macos", allow(dead_code))] // value and colour are for the tiles
pub struct Entry {
    /// Sensor id (also the key in `Config::tray`).
    pub id: String,
    /// Tile text: "58", "100", "8.8".
    pub value: String,
    /// Menu bar text: "CPU 58°".
    pub label: String,
    /// Hover text: "Apple M2 Pro · SoC (Max): 51.9 °C".
    pub tooltip: String,
    /// Sensor name for the menu ("SoC (Max)").
    pub name: String,
    pub color: [u8; 3],
}

pub enum Action {
    Show,
    Remove(String),
    Quit,
}

enum Event {
    Click,
    Menu(String),
}

const SHOW: &str = "dm-show";
const QUIT: &str = "dm-quit";
const REMOVE: &str = "dm-remove:";

pub fn show_label() -> &'static str {
    if cfg!(target_os = "macos") {
        t("Show in menu bar")
    } else {
        t("Show in tray")
    }
}

pub fn remove_label() -> &'static str {
    if cfg!(target_os = "macos") {
        t("Remove from menu bar")
    } else {
        t("Remove from tray")
    }
}

struct Shown {
    entry: Entry,
    icon: TrayIcon,
    /// Language and icon size the icon was drawn for.
    style: (crate::i18n::Lang, u32),
}

pub struct Tray {
    rx: Receiver<Event>,
    shown: Vec<Shown>,
    #[cfg(not(target_os = "macos"))]
    font: Option<ab_glyph::FontArc>,
    pub error: Option<String>,
    /// After a failed create (no tray host, no D-Bus session), wait before trying again.
    retry_at: Option<std::time::Instant>,
}

impl Tray {
    pub fn new(ctx: &eframe::egui::Context) -> Self {
        let (tx, rx) = channel();
        let (c, tx2) = (ctx.clone(), tx.clone());
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = tx2.send(Event::Click);
                c.request_repaint();
            }
        }));
        let c = ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let _ = tx.send(Event::Menu(e.id.0));
            c.request_repaint();
        })));
        Self {
            rx,
            shown: Vec::new(),
            #[cfg(not(target_os = "macos"))]
            font: None,
            error: None,
            retry_at: None,
        }
    }

    /// Bring the icons in line with `entries` and return what the user clicked.
    /// `icon_px` is the tray's icon size in physical pixels (unused on macOS).
    pub fn update(&mut self, entries: Vec<Entry>, icon_px: u32) -> Vec<Action> {
        let mut actions = Vec::new();
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Click => actions.push(Action::Show),
                Event::Menu(id) if id == SHOW => actions.push(Action::Show),
                Event::Menu(id) if id == QUIT => actions.push(Action::Quit),
                Event::Menu(id) => {
                    if let Some(s) = id.strip_prefix(REMOVE) {
                        actions.push(Action::Remove(s.to_string()));
                    }
                }
            }
        }
        self.sync(entries, icon_px);
        actions
    }

    fn may_create(&self) -> bool {
        self.retry_at.is_none_or(|t| std::time::Instant::now() >= t)
    }

    fn created(&mut self, result: Result<TrayIcon, tray_icon::Error>) -> Option<TrayIcon> {
        match result {
            Ok(icon) => {
                self.error = None;
                self.retry_at = None;
                Some(icon)
            }
            Err(err) => {
                self.error = Some(err.to_string());
                self.retry_at = Some(std::time::Instant::now() + std::time::Duration::from_secs(30));
                None
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn sync(&mut self, entries: Vec<Entry>, icon_px: u32) {
        let lang = crate::i18n::get();
        // Dropping a TrayIcon removes it. Icons that stay keep their place (and their Windows
        // id, which is what "show on the taskbar" is remembered by).
        self.shown.retain(|s| entries.iter().any(|e| e.id == s.entry.id));
        for e in entries {
            let style = (lang, icon_px);
            match self.shown.iter_mut().find(|s| s.entry.id == e.id) {
                Some(s) => {
                    if s.entry.value != e.value || s.entry.color != e.color || s.style != style {
                        if let Some(icon) = self.font.as_ref().and_then(|f| tile(f, &e.value, e.color, icon_px)) {
                            let _ = s.icon.set_icon(Some(icon));
                        }
                    }
                    if s.entry.tooltip != e.tooltip {
                        let _ = s.icon.set_tooltip(Some(&e.tooltip));
                    }
                    if s.entry.name != e.name || s.style.0 != lang {
                        s.icon.set_menu(Some(Box::new(menu(std::slice::from_ref(&e)))));
                    }
                    s.entry = e;
                    s.style = style;
                }
                None => {
                    if !self.may_create() {
                        continue;
                    }
                    if self.font.is_none() {
                        self.font = load_font();
                    }
                    let Some(icon) = self.font.as_ref().and_then(|f| tile(f, &e.value, e.color, icon_px)) else {
                        self.error = Some("no usable font".into());
                        continue;
                    };
                    let built = TrayIconBuilder::new()
                        .with_id(format!("dm:{}", e.id))
                        .with_icon(icon)
                        .with_tooltip(&e.tooltip)
                        .with_menu(Box::new(menu(std::slice::from_ref(&e))))
                        .with_menu_on_left_click(false)
                        .build();
                    if let Some(icon) = self.created(built) {
                        #[cfg(windows)]
                        allow_clicks_when_elevated(&icon);
                        self.shown.push(Shown { entry: e, icon, style });
                    }
                }
            }
        }
    }

    /// macOS: one status item whose title lists every value ("CPU 58°  GPU 45°").
    #[cfg(target_os = "macos")]
    fn sync(&mut self, entries: Vec<Entry>, _icon_px: u32) {
        let lang = crate::i18n::get();
        if entries.is_empty() {
            self.shown.clear();
            return;
        }
        let title = entries.iter().map(|e| e.label.as_str()).collect::<Vec<_>>().join("   ");
        let tooltip = entries.iter().map(|e| e.tooltip.as_str()).collect::<Vec<_>>().join("\n");
        // `name` holds what the menu is built from, to know when to rebuild it.
        let menu_key = entries.iter().map(|e| format!("{}\u{1}{}", e.id, e.name)).collect::<Vec<_>>().join("\u{2}");
        let entry = Entry { id: String::new(), value: String::new(), label: title, tooltip, name: menu_key, color: [0; 3] };
        if let Some(s) = self.shown.first_mut() {
            if s.entry.label != entry.label {
                s.icon.set_title(Some(&entry.label));
            }
            if s.entry.tooltip != entry.tooltip {
                let _ = s.icon.set_tooltip(Some(&entry.tooltip));
            }
            if s.entry.name != entry.name || s.style.0 != lang {
                s.icon.set_menu(Some(Box::new(menu(&entries))));
            }
            s.entry = entry;
            s.style = (lang, 0);
            return;
        }
        if !self.may_create() {
            return;
        }
        let built = TrayIconBuilder::new()
            .with_id("dm:menubar")
            .with_title(&entry.label)
            .with_tooltip(&entry.tooltip)
            .with_menu(Box::new(menu(&entries)))
            .build();
        if let Some(icon) = self.created(built) {
            self.shown.push(Shown { entry, icon, style: (lang, 0) });
        }
    }
}

/// DMonitor runs elevated by default (for PawnIO), and UIPI drops messages that Explorer
/// (not elevated) posts to an elevated window, which would leave the icon deaf to clicks.
#[cfg(windows)]
fn allow_clicks_when_elevated(icon: &TrayIcon) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW};
    const TRAY_CALLBACK: u32 = 6002; // tray-icon's WM_USER_TRAYICON
    unsafe {
        let _ = ChangeWindowMessageFilterEx(HWND(icon.window_handle()), TRAY_CALLBACK, MSGFLT_ALLOW, None);
    }
}

/// Right-click menu (Windows, Linux) or click menu (macOS).
fn menu(entries: &[Entry]) -> Menu {
    let m = Menu::new();
    let _ = m.append(&MenuItem::with_id(SHOW, t("Open DMonitor"), true, None));
    let _ = m.append(&PredefinedMenuItem::separator());
    for e in entries {
        let _ = m.append(&MenuItem::with_id(format!("{}{}", REMOVE, e.id), format!("{}: {}", remove_label(), e.name), true, None));
    }
    let _ = m.append(&PredefinedMenuItem::separator());
    let _ = m.append(&MenuItem::with_id(QUIT, t("Quit DMonitor"), true, None));
    m
}

/// Bold faces read best at 16 px; the UI's semibold and regular faces are the fallback.
#[cfg(windows)]
const BOLD: &[&str] = &[r"C:\Windows\Fonts\segoeuib.ttf", r"C:\Windows\Fonts\arialbd.ttf"];
#[cfg(target_os = "linux")]
const BOLD: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
];

#[cfg(not(target_os = "macos"))]
fn load_font() -> Option<ab_glyph::FontArc> {
    let sys = crate::fonts::paths();
    let read = |p: &Option<std::path::PathBuf>| crate::fonts::read(p).and_then(|b| ab_glyph::FontArc::try_from_vec(b).ok());
    let bold = BOLD.iter().find_map(|p| std::fs::read(p).ok().and_then(|b| ab_glyph::FontArc::try_from_vec(b).ok()));
    bold.or_else(|| read(&sys.semibold)).or_else(|| read(&sys.regular)).or_else(|| {
        let defs = eframe::egui::FontDefinitions::default();
        let fd = defs.font_data.get("Ubuntu-Light")?;
        let bytes: &[u8] = (*fd.font).as_ref();
        ab_glyph::FontArc::try_from_vec(bytes.to_vec()).ok()
    })
}

/// The value as large as it fits, in the sensor's colour, on a dark rounded tile
/// (readable on light and dark taskbars alike).
#[cfg(not(target_os = "macos"))]
fn tile(font: &ab_glyph::FontArc, text: &str, color: [u8; 3], size: u32) -> Option<tray_icon::Icon> {
    let size = size.clamp(16, 64);
    tray_icon::Icon::from_rgba(tile_rgba(font, text, color, size)?, size, size).ok()
}

#[cfg(not(target_os = "macos"))]
fn tile_rgba(font: &ab_glyph::FontArc, text: &str, color: [u8; 3], size: u32) -> Option<Vec<u8>> {
    use ab_glyph::{point, Font, PxScale, ScaleFont};
    let s = size as f32;
    let mut pm = tiny_skia::Pixmap::new(size, size)?;
    crate::snapshot::fill_round(&mut pm, 0.0, 0.0, s, s, (s * 0.22).round(), [0x0F, 0x13, 0x1B, 0xFF], None);

    // Glyph boxes at 100 px, then scaled so the ink fills the tile without touching its edge.
    // Long values ("100", "8.8") may be squeezed sideways (down to 72 %) to stay tall.
    let layout = |scale: PxScale| {
        let sf = font.as_scaled(scale);
        let mut caret = 0.0;
        let mut prev = None;
        let mut glyphs = Vec::new();
        for ch in text.chars() {
            let id = sf.glyph_id(ch);
            if let Some(p) = prev {
                caret += sf.kern(p, id);
            }
            glyphs.push(id.with_scale_and_position(scale, point(caret, 0.0)));
            caret += sf.h_advance(id);
            prev = Some(id);
        }
        let mut b: Option<ab_glyph::Rect> = None;
        let outlined: Vec<_> = glyphs.into_iter().filter_map(|g| font.outline_glyph(g)).collect();
        for o in &outlined {
            let r = o.px_bounds();
            b = Some(match b {
                Some(a) => ab_glyph::Rect { min: point(a.min.x.min(r.min.x), a.min.y.min(r.min.y)), max: point(a.max.x.max(r.max.x), a.max.y.max(r.max.y)) },
                None => r,
            });
        }
        (outlined, b)
    };
    let (_, b100) = layout(PxScale::from(100.0));
    let b100 = b100?;
    // Height comes from a digit, so "–" or "." stay digit-sized instead of being blown up.
    let digit = font.outline_glyph(font.glyph_id('0').with_scale(100.0)).map(|o| o.px_bounds().height()).unwrap_or(b100.height());
    let pad = (s * 0.08).max(1.5);
    let (room_w, room_h) = (s - 2.0 * pad, s * 0.62);
    let ky = (room_h / digit.max(b100.height())).min(room_w / (b100.width() * 0.72)) * 100.0;
    let kx = ky.min(room_w / b100.width() * 100.0);
    let (outlined, b) = layout(PxScale { x: kx, y: ky });
    let b = b?;
    let dx = ((s - b.width()) / 2.0 - b.min.x).round();
    let dy = ((s - b.height()) / 2.0 - b.min.y).round();
    let w = size as i32;
    let data = pm.data_mut();
    for o in &outlined {
        let r = o.px_bounds();
        o.draw(|gx, gy, cov| {
            let (x, y) = (r.min.x as i32 + gx as i32 + dx as i32, r.min.y as i32 + gy as i32 + dy as i32);
            if x < 0 || y < 0 || x >= w || y >= w || cov <= 0.0 {
                return;
            }
            let i = ((y * w + x) * 4) as usize;
            let a = cov.min(1.0);
            for k in 0..3 {
                data[i + k] = (color[k] as f32 * a + data[i + k] as f32 * (1.0 - a)).round() as u8;
            }
        });
    }
    // tiny-skia stores premultiplied colour; tray icons take straight RGBA.
    Some(
        pm.pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    /// The digits are drawn, stay inside the tile and sit in its middle.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn tile_text_is_centred() {
        let Some(font) = super::load_font() else { return };
        for (text, size) in [("58", 16u32), ("100", 24), ("8.8", 32), ("7", 20)] {
            let px = super::tile_rgba(&font, text, [255, 255, 255], size).expect("tile");
            assert_eq!(px.len(), (size * size * 4) as usize);
            let (mut n, mut x0, mut x1, mut y0, mut y1) = (0, size, 0, size, 0);
            for y in 0..size {
                for x in 0..size {
                    let i = ((y * size + x) * 4) as usize;
                    if px[i] > 128 {
                        n += 1;
                        (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                    }
                }
            }
            assert!(n > 0, "{} at {}: no ink", text, size);
            let c = (size as f32 - 1.0) / 2.0;
            let (bx, by) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
            assert!((bx - c).abs() <= 1.0 && (by - c).abs() <= 1.0, "{} at {}: ink box centre {:.1},{:.1}", text, size, bx, by);
            assert!(x0 >= 1 && x1 <= size - 2, "{} at {}: touches the edge", text, size);
            assert!((y1 - y0 + 1) as f32 >= size as f32 * 0.45, "{} at {}: too small", text, size);
        }
    }
}
