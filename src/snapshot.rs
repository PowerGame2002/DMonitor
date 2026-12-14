//! Renders the currently visible sensor rows into a clean, full-length PNG card
//! (independent of window size / scroll position).

use crate::config::Columns;
use crate::logo;
use ab_glyph::{point, Font, FontArc, GlyphId, PxScale, ScaleFont};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};

#[derive(Clone)]
pub enum SnapKind {
    Hardware { icon: char, color: [u8; 3] },
    Group { icon: char, color: [u8; 3] },
    Sensor,
}

#[derive(Clone)]
pub struct SnapRow {
    pub kind: SnapKind,
    pub depth: u8,
    pub name: String,
    pub value: String,
    pub min: String,
    pub max: String,
    pub avg: String,
    pub value_color: [u8; 3],
    pub history: Vec<f32>,
    pub graph_color: [u8; 3],
    pub summary: String,
}

pub struct SnapMeta {
    pub title: String,
    pub subtitle: String,
    pub columns: Columns,
}

struct Fonts {
    regular: FontArc,
    semibold: FontArc,
    icons: FontArc,
}

fn load_fonts() -> Option<Fonts> {
    let fallback = || -> Option<FontArc> {
        let defs = eframe::egui::FontDefinitions::default();
        let fd = defs.font_data.get("Ubuntu-Light")?;
        let bytes: &[u8] = (*fd.font).as_ref();
        FontArc::try_from_vec(bytes.to_vec()).ok()
    };
    let read = |p: &str| std::fs::read(p).ok().and_then(|b| FontArc::try_from_vec(b).ok());
    let regular = read(r"C:\Windows\Fonts\segoeui.ttf").or_else(fallback)?;
    let semibold = read(r"C:\Windows\Fonts\seguisb.ttf").unwrap_or_else(|| regular.clone());
    let icons = FontArc::try_from_slice(egui_phosphor::Variant::Regular.font_bytes()).ok()?;
    Some(Fonts { regular, semibold, icons })
}

fn blend(pm: &mut Pixmap, x: i32, y: i32, c: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= pm.width() as i32 || y >= pm.height() as i32 || alpha <= 0.0 {
        return;
    }
    let a = alpha.min(1.0);
    let i = ((y as u32 * pm.width() + x as u32) * 4) as usize;
    let d = pm.data_mut();
    for k in 0..3 {
        d[i + k] = (c[k] as f32 * a + d[i + k] as f32 * (1.0 - a)).round() as u8;
    }
    d[i + 3] = (255.0 * a + d[i + 3] as f32 * (1.0 - a)).round() as u8;
}

fn measure(font: &FontArc, text: &str, px: f32) -> f32 {
    let sf = font.as_scaled(PxScale::from(px));
    let mut w = 0.0;
    let mut prev: Option<GlyphId> = None;
    for ch in text.chars() {
        let g = sf.glyph_id(ch);
        if let Some(p) = prev {
            w += sf.kern(p, g);
        }
        w += sf.h_advance(g);
        prev = Some(g);
    }
    w
}

fn draw_text(pm: &mut Pixmap, font: &FontArc, text: &str, x: f32, baseline: f32, px: f32, color: [u8; 3]) -> f32 {
    let sf = font.as_scaled(PxScale::from(px));
    let mut caret = x;
    let mut prev: Option<GlyphId> = None;
    for ch in text.chars() {
        let gid = sf.glyph_id(ch);
        if let Some(p) = prev {
            caret += sf.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(px, point(caret, baseline));
        caret += sf.h_advance(gid);
        prev = Some(gid);
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bb = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                blend(pm, bb.min.x as i32 + gx as i32, bb.min.y as i32 + gy as i32, color, cov);
            });
        }
    }
    caret - x
}

fn draw_text_right(pm: &mut Pixmap, font: &FontArc, text: &str, right: f32, baseline: f32, px: f32, color: [u8; 3]) {
    let w = measure(font, text, px);
    draw_text(pm, font, text, right - w, baseline, px, color);
}

fn ellipsize(font: &FontArc, text: &str, px: f32, max_w: f32) -> String {
    if measure(font, text, px) <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && measure(font, &format!("{}…", s), px) > max_w {
        s.pop();
    }
    format!("{}…", s.trim_end())
}

fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: [u8; 4]) {
    if let Some(r) = Rect::from_xywh(x, y, w, h) {
        let mut p = Paint::default();
        p.set_color_rgba8(c[0], c[1], c[2], c[3]);
        pm.fill_rect(r, &p, Transform::identity(), None);
    }
}

fn fill_round(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 4], stroke: Option<([u8; 4], f32)>) {
    let k = 0.5523 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    let Some(path) = pb.finish() else { return };
    let mut p = Paint::default();
    p.anti_alias = true;
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
    if let Some((sc, sw)) = stroke {
        p.set_color_rgba8(sc[0], sc[1], sc[2], sc[3]);
        pm.stroke_path(&path, &p, &Stroke { width: sw, ..Default::default() }, Transform::identity(), None);
    }
}

fn sparkline(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, data: &[f32], c: [u8; 3]) {
    let n = data.len();
    if n < 2 {
        return;
    }
    let take = n.min(120);
    let d = &data[n - take..];
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for &v in d {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if (hi - lo).abs() < 1e-6 {
        hi = lo + 1.0;
        lo -= 1.0;
    }
    let pt = |i: usize, v: f32| (x + w * i as f32 / (take - 1).max(1) as f32, y + h - (v - lo) / (hi - lo) * h);
    let mut line = PathBuilder::new();
    let mut area = PathBuilder::new();
    area.move_to(x, y + h);
    for (i, &v) in d.iter().enumerate() {
        let (px, py) = pt(i, v);
        if i == 0 {
            line.move_to(px, py);
        } else {
            line.line_to(px, py);
        }
        area.line_to(px, py);
    }
    area.line_to(x + w, y + h);
    area.close();
    let mut p = Paint::default();
    p.anti_alias = true;
    if let Some(a) = area.finish() {
        p.set_color_rgba8(c[0], c[1], c[2], 34);
        pm.fill_path(&a, &p, FillRule::Winding, Transform::identity(), None);
    }
    if let Some(l) = line.finish() {
        p.set_color_rgba8(c[0], c[1], c[2], 230);
        pm.stroke_path(&l, &p, &Stroke { width: 1.4 * (h / 14.0).max(1.0), ..Default::default() }, Transform::identity(), None);
    }
}

pub fn render(rows: &[SnapRow], meta: &SnapMeta, scale: f32) -> Option<image::RgbaImage> {
    let fonts = load_fonts()?;
    let s = scale.clamp(1.0, 3.0);
    let pad = 20.0;
    let name_w = 330.0;
    let col_w = 108.0;
    let mut cols: Vec<&str> = vec!["Value"];
    if meta.columns.min {
        cols.push("Min");
    }
    if meta.columns.max {
        cols.push("Max");
    }
    if meta.columns.avg {
        cols.push("Avg");
    }
    let graph_w = if meta.columns.graph { 130.0 } else { 0.0 };
    let width = pad * 2.0 + name_w + col_w * cols.len() as f32 + graph_w + 16.0;
    let header_h = 76.0;
    let colhead_h = 28.0;
    let row_h = |r: &SnapRow| match r.kind {
        SnapKind::Hardware { .. } => 34.0,
        SnapKind::Group { .. } => 26.0,
        SnapKind::Sensor => 23.0,
    };
    let body_h: f32 = rows.iter().map(row_h).sum::<f32>();
    let footer_h = 30.0;
    let height = header_h + colhead_h + body_h + footer_h + pad;

    let (pw, ph) = ((width * s).ceil() as u32, (height * s).ceil() as u32);
    let mut pm = Pixmap::new(pw, ph)?;
    pm.fill(tiny_skia::Color::from_rgba8(0x0A, 0x0D, 0x13, 255));

    let text = [0xE6, 0xE9, 0xF0];
    let dim = [0x95, 0x9E, 0xB2];
    let faint = [0x5E, 0x68, 0x7C];

    // Header: logo + title + subtitle
    let logo_px = (44.0 * s) as u32;
    let lp = logo::render(logo_px, true);
    pm.draw_pixmap((pad * s) as i32, (16.0 * s) as i32, lp.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let tx = (pad + 56.0) * s;
    draw_text(&mut pm, &fonts.semibold, &meta.title, tx, 38.0 * s, 20.0 * s, text);
    draw_text(&mut pm, &fonts.regular, &meta.subtitle, tx, 58.0 * s, 12.5 * s, dim);

    // Card
    let card_x = pad;
    let card_y = header_h;
    let card_w = width - pad * 2.0;
    let card_h = colhead_h + body_h + 6.0;
    fill_round(
        &mut pm,
        card_x * s,
        card_y * s,
        card_w * s,
        card_h * s,
        12.0 * s,
        [0x12, 0x17, 0x21, 255],
        Some(([0x22, 0x2B, 0x3B, 255], 1.0 * s)),
    );

    // Column header
    let value_right = |i: usize| card_x + name_w + col_w * (i + 1) as f32;
    let mut y = card_y;
    draw_text(&mut pm, &fonts.semibold, "SENSOR", (card_x + 14.0) * s, (y + 19.0) * s, 10.5 * s, faint);
    for (i, c) in cols.iter().enumerate() {
        draw_text_right(&mut pm, &fonts.semibold, &c.to_uppercase(), (value_right(i) - 10.0) * s, (y + 19.0) * s, 10.5 * s, faint);
    }
    if graph_w > 0.0 {
        let gx = value_right(cols.len() - 1) + 16.0;
        draw_text(&mut pm, &fonts.semibold, "HISTORY", gx * s, (y + 19.0) * s, 10.5 * s, faint);
    }
    y += colhead_h;
    fill_rect(&mut pm, (card_x + 1.0) * s, y * s, (card_w - 2.0) * s, 1.0 * s, [0x22, 0x2B, 0x3B, 255]);

    let mut zebra = false;
    for r in rows {
        let h = row_h(r);
        let indent = card_x + 14.0 + r.depth as f32 * 18.0;
        match &r.kind {
            SnapKind::Hardware { icon, color } => {
                zebra = false;
                fill_rect(&mut pm, (card_x + 1.0) * s, (y + 2.0) * s, (card_w - 2.0) * s, (h - 2.0) * s, [0x19, 0x20, 0x2E, 255]);
                fill_rect(&mut pm, (card_x + 1.0) * s, (y + 2.0) * s, 3.0 * s, (h - 2.0) * s, [color[0], color[1], color[2], 255]);
                draw_text(&mut pm, &fonts.icons, &icon.to_string(), indent * s, (y + 23.0) * s, 16.0 * s, *color);
                let name = ellipsize(&fonts.semibold, &r.name, 14.0 * s, (name_w + col_w * 2.0 - 40.0) * s);
                draw_text(&mut pm, &fonts.semibold, &name, (indent + 24.0) * s, (y + 23.0) * s, 14.0 * s, text);
                if !r.summary.is_empty() {
                    let right = card_x + card_w - 14.0;
                    draw_text_right(&mut pm, &fonts.regular, &r.summary, right * s, (y + 23.0) * s, 12.0 * s, dim);
                }
            }
            SnapKind::Group { icon, color } => {
                draw_text(&mut pm, &fonts.icons, &icon.to_string(), indent * s, (y + 18.0) * s, 13.5 * s, *color);
                draw_text(&mut pm, &fonts.semibold, &r.name, (indent + 21.0) * s, (y + 18.0) * s, 12.5 * s, dim);
            }
            SnapKind::Sensor => {
                if zebra {
                    fill_rect(&mut pm, (card_x + 1.0) * s, y * s, (card_w - 2.0) * s, h * s, [0x14, 0x1A, 0x25, 255]);
                }
                zebra = !zebra;
                let name = ellipsize(&fonts.regular, &r.name, 12.8 * s, (name_w - (indent - card_x) - 8.0) * s);
                draw_text(&mut pm, &fonts.regular, &name, indent * s, (y + 16.0) * s, 12.8 * s, text);
                let vals = {
                    let mut v = vec![(&r.value, r.value_color)];
                    if meta.columns.min {
                        v.push((&r.min, dim));
                    }
                    if meta.columns.max {
                        v.push((&r.max, dim));
                    }
                    if meta.columns.avg {
                        v.push((&r.avg, dim));
                    }
                    v
                };
                for (i, (t, c)) in vals.iter().enumerate() {
                    let f = if i == 0 { &fonts.semibold } else { &fonts.regular };
                    draw_text_right(&mut pm, f, t, (value_right(i) - 10.0) * s, (y + 16.0) * s, 12.8 * s, *c);
                }
                if graph_w > 0.0 && !r.history.is_empty() {
                    let gx = value_right(cols.len() - 1) + 16.0;
                    sparkline(&mut pm, gx * s, (y + 4.0) * s, (graph_w - 20.0) * s, (h - 8.0) * s, &r.history, r.graph_color);
                }
            }
        }
        y += h;
    }

    // Footer
    draw_text_right(
        &mut pm,
        &fonts.regular,
        "Captured with DMonitor",
        (width - pad) * s,
        (height - pad / 2.0 - 4.0) * s,
        11.0 * s,
        faint,
    );

    let rgba = logo::rgba(&pm);
    image::RgbaImage::from_raw(pw, ph, rgba)
}
