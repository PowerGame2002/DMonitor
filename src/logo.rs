//! The DMonitor logo, drawn procedurally so it is crisp at every size.
//! A rounded app tile with a gradient "D" and a heartbeat pulse running through it.
//! Shared with build.rs (via #[path]) to generate the .ico embedded in the exe.

#![allow(dead_code)]

use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Pixmap, Point, Shader,
    SpreadMode, Stroke, Transform,
};

const K: f32 = 0.552_284_8;

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let mut pb = PathBuilder::new();
    let k = r * K;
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
    pb.finish().unwrap()
}

fn linear(c0: Color, c1: Color, a: (f32, f32), b: (f32, f32)) -> Shader<'static> {
    LinearGradient::new(
        Point::from_xy(a.0, a.1),
        Point::from_xy(b.0, b.1),
        vec![GradientStop::new(0.0, c0), GradientStop::new(1.0, c1)],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap()
}

/// Render the logo into a new pixmap of `size` x `size` pixels.
/// `tile` = draw the rounded background tile (false for a bare mark on transparent background).
pub fn render(size: u32, tile: bool) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    let s = size as f32 / 256.0;
    let ts = Transform::from_scale(s, s);

    let bg0 = Color::from_rgba8(0x14, 0x1C, 0x2E, 255);
    let bg1 = Color::from_rgba8(0x20, 0x14, 0x3A, 255);
    let cyan = Color::from_rgba8(0x22, 0xD3, 0xEE, 255);
    let violet = Color::from_rgba8(0xA8, 0x55, 0xF7, 255);

    if tile {
        let tile = rounded_rect(8.0, 8.0, 240.0, 240.0, 58.0);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = linear(bg0, bg1, (8.0, 8.0), (248.0, 248.0));
        pm.fill_path(&tile, &paint, FillRule::Winding, ts, None);
        // inner highlight border
        let mut p2 = Paint::default();
        p2.anti_alias = true;
        p2.set_color_rgba8(255, 255, 255, 22);
        let st = Stroke { width: 3.0, ..Default::default() };
        let inner = rounded_rect(9.5, 9.5, 237.0, 237.0, 56.5);
        pm.stroke_path(&inner, &p2, &st, ts, None);
    }

    // The "D": a stroked rounded letterform.
    let mut pb = PathBuilder::new();
    let (cx, cy, r) = (124.0, 128.0, 64.0);
    pb.move_to(76.0, cy - r);
    pb.line_to(cx, cy - r);
    pb.cubic_to(cx + r * K, cy - r, cx + r, cy - r * K, cx + r, cy);
    pb.cubic_to(cx + r, cy + r * K, cx + r * K, cy + r, cx, cy + r);
    pb.line_to(76.0, cy + r);
    pb.close();
    let d = pb.finish().unwrap();
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.shader = linear(cyan, violet, (60.0, 60.0), (200.0, 200.0));
    let st = Stroke { width: 26.0, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Default::default() };
    pm.stroke_path(&d, &paint, &st, ts, None);

    // Heartbeat pulse crossing the letter, with a "cut-out" halo in the tile color.
    let mut pb = PathBuilder::new();
    let pts = [(30.0, 128.0), (92.0, 128.0), (108.0, 96.0), (128.0, 164.0), (148.0, 104.0), (162.0, 128.0), (214.0, 128.0)];
    pb.move_to(pts[0].0, pts[0].1);
    for p in &pts[1..] {
        pb.line_to(p.0, p.1);
    }
    let pulse = pb.finish().unwrap();
    if tile {
        let mut halo = Paint::default();
        halo.anti_alias = true;
        halo.shader = linear(bg0, bg1, (8.0, 8.0), (248.0, 248.0));
        let hst = Stroke { width: 30.0, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Default::default() };
        pm.stroke_path(&pulse, &halo, &hst, ts, None);
    }
    let mut white = Paint::default();
    white.anti_alias = true;
    white.set_color_rgba8(0xF1, 0xF5, 0xF9, 255);
    let wst = Stroke { width: 13.0, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Default::default() };
    pm.stroke_path(&pulse, &white, &wst, ts, None);

    // Live dot at the end of the trace.
    let mut pb = PathBuilder::new();
    pb.push_circle(214.0, 128.0, 13.0);
    let dot = pb.finish().unwrap();
    let mut dp = Paint::default();
    dp.anti_alias = true;
    dp.set_color(cyan);
    pm.fill_path(&dot, &dp, FillRule::Winding, ts, None);
    pm
}

/// Straight (non-premultiplied) RGBA bytes.
pub fn rgba(pm: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pm.data().len());
    for p in pm.pixels() {
        let c = p.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}

/// Build a multi-resolution .ico (PNG-compressed entries).
pub fn ico_bytes() -> Vec<u8> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&s| render(s, true).encode_png().unwrap()).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (i, &s) in sizes.iter().enumerate() {
        let b = if s >= 256 { 0u8 } else { s as u8 };
        out.push(b);
        out.push(b);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(pngs[i].len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += pngs[i].len() as u32;
    }
    for p in &pngs {
        out.extend_from_slice(p);
    }
    out
}
