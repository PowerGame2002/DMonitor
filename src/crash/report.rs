//! Self-contained HTML crash report (dark theme, inline SVG charts).

use super::analysis::{Incident, Severity};
use crate::i18n::t;
use std::fmt::Write as _;

const LOGO: &str = include_str!("../../assets/logo.svg");

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn local_time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "?".into())
}

fn sev_class(s: Severity) -> &'static str {
    match s {
        Severity::Critical => "crit",
        Severity::Warning => "warn",
        Severity::Info => "info",
    }
}

fn sev_label(s: Severity) -> &'static str {
    t(match s {
        Severity::Critical => "Critical",
        Severity::Warning => "Warning",
        Severity::Info => "Info",
    })
}

fn color_for(kind: crate::model::SensorKind) -> &'static str {
    use crate::model::SensorKind::*;
    match kind {
        Temperature => "#FF7A6B",
        Power => "#FB923C",
        Utilization => "#34D399",
        Clock => "#A78BFA",
        Fan => "#38BDF8",
        _ => "#60A5FA",
    }
}

fn chart(values: &[f32], color: &str, unit: crate::model::Unit) -> String {
    let pts: Vec<(usize, f32)> = values.iter().copied().enumerate().filter(|(_, v)| v.is_finite()).collect();
    if pts.len() < 2 {
        return format!("<div class=\"nochart\">{}</div>", esc(t("not enough data")));
    }
    let (w, h, pad) = (620.0f32, 96.0f32, 4.0f32);
    let lo = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let hi = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
    let (lo, hi) = if (hi - lo).abs() < 1e-3 { (lo - 1.0, hi + 1.0) } else { (lo, hi) };
    let n = values.len().max(2) - 1;
    let mut line = String::new();
    for (i, v) in &pts {
        let x = *i as f32 / n as f32 * w;
        let y = pad + (1.0 - (v - lo) / (hi - lo)) * (h - pad * 2.0);
        let _ = write!(line, "{:.1},{:.1} ", x, y);
    }
    let area = format!("0,{h} {line}{w},{h}");
    format!(
        "<svg viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"none\" class=\"chart\">\
         <polygon points=\"{area}\" fill=\"{color}\" fill-opacity=\"0.13\"/>\
         <polyline points=\"{line}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1.6\" vector-effect=\"non-scaling-stroke\"/>\
         <line x1=\"{w}\" y1=\"0\" x2=\"{w}\" y2=\"{h}\" stroke=\"#F85A5A\" stroke-width=\"2\" stroke-dasharray=\"4 3\" vector-effect=\"non-scaling-stroke\"/>\
         </svg><div class=\"range\"><span>min {}</span><span>max {}</span></div>",
        esc(&unit.format(lo as f64, false)),
        esc(&unit.format(hi as f64, false))
    )
}

pub fn html(inc: &Incident) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<!DOCTYPE html><html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{doc_title}</title>
<style>
:root{{--bg:#0A0D13;--card:#121721;--line:#222B3B;--text:#E6E9F0;--dim:#959EB2;--faint:#5E687C;--acc:#22D3EE;--crit:#F85A5A;--warn:#FBBF24;--info:#60A5FA}}
*{{box-sizing:border-box}}body{{margin:0;background:var(--bg);color:var(--text);font:14px/1.5 "Segoe UI",system-ui,sans-serif}}
.wrap{{max-width:980px;margin:0 auto;padding:32px 24px 48px}}
header{{display:flex;gap:16px;align-items:center;margin-bottom:22px}}header svg{{width:56px;height:56px;flex:none}}
h1{{font-size:22px;margin:0}}.sub{{color:var(--dim);font-size:13px}}
.pill{{display:inline-block;padding:2px 10px;border-radius:999px;font-size:12px;font-weight:600;margin-left:8px;vertical-align:middle}}
.pill.crit{{background:rgba(248,90,90,.15);color:var(--crit);border:1px solid rgba(248,90,90,.5)}}
.pill.warn{{background:rgba(251,191,36,.12);color:var(--warn);border:1px solid rgba(251,191,36,.5)}}
.pill.info{{background:rgba(96,165,250,.12);color:var(--info);border:1px solid rgba(96,165,250,.5)}}
.card{{background:var(--card);border:1px solid var(--line);border-radius:12px;padding:18px 20px;margin:14px 0}}
h2{{font-size:13px;letter-spacing:.06em;text-transform:uppercase;color:var(--acc);margin:0 0 12px}}
.summary{{font-size:15px}}
.f{{border-left:3px solid var(--line);padding:6px 12px;margin:8px 0}}.f b{{display:block}}.f span{{color:var(--dim)}}
.f.crit{{border-color:var(--crit)}}.f.warn{{border-color:var(--warn)}}.f.info{{border-color:var(--info)}}
table{{width:100%;border-collapse:collapse;font-size:13px}}th{{text-align:left;color:var(--faint);font-weight:600;font-size:11px;text-transform:uppercase;padding:6px 8px;border-bottom:1px solid var(--line)}}
td{{padding:6px 8px;border-bottom:1px solid #182030}}td.n{{text-align:right;white-space:nowrap}}tr:nth-child(even) td{{background:#141A25}}
.charts{{display:grid;grid-template-columns:1fr 1fr;gap:14px}}.ch{{background:#0E131C;border-radius:10px;padding:10px 12px}}
.ch .t{{font-size:12px;color:var(--dim);margin-bottom:4px}}.chart{{width:100%;height:96px;display:block}}
.range{{display:flex;justify-content:space-between;color:var(--faint);font-size:11px}}.nochart{{color:var(--faint);font-size:12px}}
footer{{color:var(--faint);font-size:12px;margin-top:26px;text-align:right}}
@media(max-width:720px){{.charts{{grid-template-columns:1fr}}}}
</style></head><body><div class="wrap">"#,
        lang = if crate::i18n::get() == crate::i18n::Lang::Hu { "hu" } else { "en" },
        doc_title = esc(&tr!("DMonitor crash report · {}", inc.title))
    );
    let _ = write!(
        s,
        "<header>{logo}<div><h1>{title}<span class=\"pill {cls}\">{sev}</span></h1><div class=\"sub\">{kind} · {time}{restart}</div></div></header>",
        logo = LOGO,
        title = esc(&inc.title),
        cls = sev_class(inc.severity),
        sev = sev_label(inc.severity),
        kind = esc(inc.kind.label()),
        time = local_time(inc.time_ms),
        restart = if inc.after_restart { esc(t(" · found after restart")) } else { String::new() }
    );
    let _ = write!(s, "<div class=\"card\"><h2>{}</h2><div class=\"summary\">{}</div></div>", esc(t("Summary")), esc(&inc.summary));

    let _ = write!(s, "<div class=\"card\"><h2>{}</h2>", esc(t("Likely causes & observations")));
    for f in &inc.findings {
        let _ = write!(s, "<div class=\"f {}\"><b>{}</b><span>{}</span></div>", sev_class(f.severity), esc(&f.title), esc(&f.detail));
    }
    s.push_str("</div>");

    if !inc.events.is_empty() {
        let _ = write!(
            s,
            "<div class=\"card\"><h2>{}</h2><table><tr><th>{}</th><th>{}</th><th>{}</th></tr>",
            esc(if cfg!(windows) { t("Windows events") } else { t("System log events") }),
            esc(t("Time")),
            esc(t("Source")),
            esc(t("Details"))
        );
        for e in &inc.events {
            let _ = write!(s, "<tr><td class=\"n\">{}</td><td>{}</td><td>{}</td></tr>", local_time(e.time_ms), esc(&e.source), esc(&e.text));
        }
        s.push_str("</table></div>");
    }

    if !inc.stats.is_empty() {
        let window = match (inc.window_start_ms, inc.window_end_ms) {
            (Some(a), Some(b)) => format!(" ({} – {})", local_time(a), local_time(b)),
            _ => String::new(),
        };
        let _ = write!(
            s,
            "<div class=\"card\"><h2>{}{}</h2><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
            esc(t("Final sensor readings")),
            esc(&window),
            esc(t("Device")),
            esc(t("Sensor")),
            esc(t("Last")),
            esc(t("Max · last 30 s")),
            esc(t("Max · 5 min")),
            esc(t("Avg · 5 min"))
        );
        let f = |v: Option<f32>, u: crate::model::Unit| v.map(|x| u.format(x as f64, false)).unwrap_or_else(|| "–".into());
        for k in &inc.stats {
            let _ = write!(
                s,
                "<tr><td>{}</td><td>{}</td><td class=\"n\"><b>{}</b></td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                esc(&k.device),
                esc(&k.name),
                esc(&f(k.last, k.unit)),
                esc(&f(k.max_final, k.unit)),
                esc(&f(k.max, k.unit)),
                esc(&f(k.avg, k.unit))
            );
        }
        s.push_str("</table></div>");
    }

    if !inc.series.is_empty() {
        let _ = write!(
            s,
            "<div class=\"card\"><h2>{} <span style=\"color:var(--crit);text-transform:none;letter-spacing:0\">{}</span></h2><div class=\"charts\">",
            esc(t("Last minutes before the event")),
            esc(t("┊ = event"))
        );
        for se in &inc.series {
            let _ = write!(s, "<div class=\"ch\"><div class=\"t\">{}</div>{}</div>", esc(&se.label), chart(&se.values, color_for(se.kind), se.unit));
        }
        s.push_str("</div></div>");
    }
    let _ = write!(s, "<footer>{}</footer></div></body></html>", esc(&tr!("Generated by DMonitor {} · {}", env!("CARGO_PKG_VERSION"), local_time(inc.detected_ms))));
    s
}
