#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod crash;
mod logo;
mod model;
mod monitor;
mod providers;
mod snapshot;
mod theme;

use eframe::egui;

/// `dmonitor --dump` prints every sensor once (handy for bug reports / scripting).
fn dump() {
    #[cfg(windows)]
    unsafe {
        // Release builds use the GUI subsystem; attach to the parent console for output.
        windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS).ok();
    }
    let opts = providers::ProviderOptions { nvml: true };
    let mut ps = providers::create_all(&opts);
    let mut list = Vec::new();
    for p in ps.iter_mut() {
        p.update(&mut list);
    }
    std::thread::sleep(std::time::Duration::from_millis(1000));
    list.clear();
    let mut timings = Vec::new();
    for p in ps.iter_mut() {
        let t = std::time::Instant::now();
        let before = list.len();
        p.update(&mut list);
        let names: Vec<String> = list[before..].iter().map(|h| h.kind.label().to_string()).collect();
        timings.push(format!("{:>7.1} ms  {}", t.elapsed().as_secs_f64() * 1000.0, names.join(", ")));
    }
    for hw in providers::merge(list) {
        println!("{}  [{}]", hw.name, hw.kind.label());
        for g in &hw.groups {
            println!("  {}", g.kind.label());
            for s in &g.sensors {
                let v = s.value.map(|v| s.unit.format(v, false)).unwrap_or_else(|| "-".into());
                println!("    {:<34} {}", s.name, v);
                for c in &s.children {
                    let v = c.value.map(|v| c.unit.format(v, false)).unwrap_or_else(|| "-".into());
                    println!("      {:<32} {}", c.name, v);
                }
            }
        }
    }
    println!("\nProvider timings:");
    for t in timings {
        println!("  {}", t);
    }
}

/// `dmonitor --export-logo <dir>` writes the logo as PNGs and an .ico.
fn export_logo(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    for size in [16u32, 32, 48, 64, 128, 256, 512, 1024] {
        let pm = logo::render(size, true);
        let _ = pm.save_png(dir.join(format!("dmonitor_{}.png", size)));
    }
    let _ = logo::render(512, false).save_png(dir.join("dmonitor_mark_512.png"));
    let _ = std::fs::write(dir.join("dmonitor.ico"), logo::ico_bytes());
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--dump") {
        dump();
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--crash-analyze-days") {
        unsafe {
            windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS).ok();
        }
        let days = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(30);
        match crash::analyze_history(days) {
            Some(p) => println!("Report: {}", p.display()),
            None => println!("No unexpected shutdown or blue screen in the last {} days.", days),
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--export-logo") {
        let dir = args.get(i + 1).map(std::path::PathBuf::from).unwrap_or_else(|| "assets".into());
        export_logo(&dir);
        return Ok(());
    }

    crash::install_hooks();
    // Developer self-test: DMONITOR_SELFTEST_PANIC=<seconds> makes the UI panic after a delay.
    if let Some(secs) = std::env::var("DMONITOR_SELFTEST_PANIC").ok().and_then(|v| v.parse::<u64>().ok()) {
        app::SELFTEST_PANIC_AFTER.set(std::time::Duration::from_secs(secs)).ok();
    }

    let icon = {
        let pm = logo::render(256, true);
        egui::IconData { rgba: logo::rgba(&pm), width: 256, height: 256 }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DMonitor")
            .with_app_id("DMonitor")
            .with_inner_size([1040.0, 860.0])
            .with_min_inner_size([720.0, 420.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("DMonitor", options, Box::new(|cc| Ok(Box::new(app::DMonitorApp::new(cc)))))
}
