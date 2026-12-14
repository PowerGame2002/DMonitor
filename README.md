<p align="center"><img src="assets/dmonitor_128.png" width="96" alt="DMonitor logo"></p>

<h1 align="center">DMonitor</h1>
<p align="center"><b>English</b> · <a href="README.hu.md">Magyar</a></p>
<p align="center">A modern hardware sensor monitor for Windows, written in Rust. A clean tree view of every sensor, with saved templates, graphs and one-click snapshots.</p>

<p align="center">
  <a href="https://github.com/tothdavid201/DMonitor/releases/latest/download/DMonitor.exe"><b>⬇ Download (DMonitor.exe)</b></a>
  &nbsp;·&nbsp;
  <a href="https://tothdavid201.github.io/DMonitor/">Website</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/tothdavid201/DMonitor/releases">Releases</a>
</p>

![DMonitor](docs/screenshot.png)

## Features

| | |
|---|---|
| **Tree view** | Device → sensor type → sensor (→ sub-sensor, e.g. per-core clocks), with Value / Min / Max / Average / History columns |
| **Flexible columns** | Drag a column title to **reorder**, drag its edge to **resize**, double-click the edge to **auto-fit**. Right-click the header: show / hide columns, order, reset. In wide windows the columns **stretch proportionally** (the history graph the most); the widths you set act as minimums. |
| **Drag & drop** | Drag a **device** header to reorder devices, a **type group** (e.g. Clocks) to reorder types in every device, **favorites** to reorder favorites. Right-click a device: Up / Down / reset order. |
| **Templates** | Saved views: visible types, devices, order, expanded groups, hidden sensors and the column layout (order + width). One click or `Ctrl+1…9`. Built in: *All sensors, Temperatures, Thermals & Fans, Performance, GPU, Storage, Battery*. A `•` marks a modified template, with Save / Revert buttons. A startup template can be set. |
| **Type chips** | Click: show / hide a type. **Shift/Ctrl+click or double-click: only this type, expanded in every device.** Right-click: expand / collapse everywhere. |
| **Group headers** | Click: expand / collapse. **Shift+click: expand / collapse the same type in every device.** |
| **Snapshot** 📷 | Renders the visible rows **at full length** (not just what fits on screen) onto a clean PNG card: logo, time, template name, mini graphs. Saved to `Pictures\DMonitor` and copied to the clipboard. `Ctrl+S` / `F12`, 1×/2×/3× resolution. |
| **Favorites** ★ | Pin any sensor (double-click / right-click); favorites show at the top. |
| **Detail graph** | Click a sensor for a large graph of the last 15 minutes, with hover values and Now / Min / Max / Avg. |
| **Search** | `Ctrl+F`: filter by device, type or sensor name. |
| **CSV logging** | `F5`: every sensor to CSV (`Documents\DMonitor\Logs`), Excel friendly. |
| **Language** | English by default; switch to Hungarian in Settings → *Language* (instantly, no restart). Sensor names stay in English. |
| **More** | Device summary in the device row (e.g. `70°C · 12% · 4.55 GHz · 16.6 W`), colored values with adjustable temperature thresholds, °C/°F, always on top, compact rows, copy as text (`Ctrl+Shift+C`), reset Min/Max (`Ctrl+R`), expand / collapse all (`Ctrl+E` / `Ctrl+Shift+E`), hidden devices / sensors. |

![Snapshot](docs/snapshot-temperatures.png)

## Crash Watch ♥

While it runs, DMonitor keeps a **black box**: the last 10 minutes of every sensor in memory and in small rotating CSV segments on disk (fsynced every 2–3 s), so the final minutes survive a blue screen or a power cut.

| What it detects | How |
|---|---|
| **Blue screen (BSOD)** | After the reboot: `WER-SystemErrorReporting 1001`, `Kernel-Power 41` with a stop code. The stop code's name and meaning (e.g. `0x116 VIDEO_TDR_FAILURE` → GPU driver) |
| **Unexpected shutdown / freeze** | `Kernel-Power 41` without a stop code, `EventLog 6008`, a held power button. Normal Windows shutdowns (`1074`/`6006`/`13`) are **not** reported |
| **App crashes** | Live, every 5 s: `Application Error 1000`. App name, faulting module (e.g. an NVIDIA driver DLL), exception code with an explanation (`c0000005`, `c000001d`, …) |
| **GPU driver resets** | `Display 4101`, `nvlddmkm` Xid, `LiveKernelEvent 141/117/1b0/193` |
| **Hardware errors** | `WHEA-Logger` (fatal and corrected), firmware CPU throttling, low memory, disk errors |
| **DMonitor's own crashes** | Panic hook and native exception filter, reported at the next start |

Every incident gets a **report** (Crash Watch window + `report.html` + `sensors.csv`):
* **Likely causes:** the meaning of the stop code or exception, plus sensor-based rules: CPU ≥ 95 °C, GPU ≥ 88 °C, SSD ≥ 72 °C, GPU thermal throttling or power limit, clock drops under load, full RAM / commit / VRAM, empty battery, stopped fan, load vs. idle pattern.
* **Final readings:** last, max (last 30 s), max and average (5 minutes).
* **Graphs** of the minutes before the incident.

After a system crash the window opens by itself; live incidents raise a notification with a "View report" link. The ♥ button in the header turns red for new reports. Reports live in `%APPDATA%\DMonitor\crash\incidents`.

## Sensor sources (no kernel driver needed)

| Device | Source | Data |
|---|---|---|
| CPU | PDH *Processor Information*, *Energy Meter* (Intel RAPL), topology API | Effective clock per core (P/E core aware), load per thread, Package / IA Cores / GT / DRAM power |
| CPU (PawnIO, admin) | [PawnIO](https://pawnio.eu) driver + the bundled `IntelMSR` module, **read-only** | **Per-core temperatures** (Cores (Max) + Core #n), **Package**, **VID** per core, **PL1 / PL2 / PL4** |
| Mainboard | ACPI thermal zones (PDH), **ASUS ATK ACPI** (`\\.\ATKACPI`) | `\_TZ.*` temperatures; on ASUS machines CPU / PCH / GPU temperature and fan RPM |
| GPU (any vendor) | DXGI + PDH *GPU Engine* / *GPU Adapter Memory* | 3D / Copy / Video / Compute load, dedicated and shared memory |
| NVIDIA GPU | NVML (`nvml.dll`) + NVAPI (`nvapi64.dll`) | **GPU voltage**, GPU / **Hot Spot** (+ Memory Junction / Board when present), GPU power + Power Limit, Graphics / Memory / Video clocks, GPU / Memory / **Frame Buffer** / **Video Engine** / **Bus Interface** / 3D / Copy load, Dedicated / Shared Memory, PCIe, Power / Temperature / Utilization limits, P-state |
| NVMe SSD | `IOCTL_STORAGE_QUERY_PROPERTY` (NVMe SMART log) | Temperatures, health %, spare, power-on hours, cycles, unsafe shutdowns, media errors, TB read / written |
| Disks | PDH *PhysicalDisk*, `GetDiskFreeSpaceEx` | Used space, activity, read / write MB/s, IOPS, latency |
| Battery | Battery IOCTL (`starship-battery`) | Voltage, charge / discharge W, design / full / current capacity, wear, charge level, cycle count |
| Memory | `GlobalMemoryStatusEx` | Physical and virtual (commit) usage |
| Network | PDH *Network Adapter / Interface* | Down / up speed, session traffic (virtual adapters only after traffic) |

**Administrator mode:** DMonitor starts as administrator by default (UAC prompt) because the per-core CPU data needs it. Decline the prompt and it keeps running without admin rights; everything except PawnIO still works. Turn it off in Settings → *Hardware access* → "Always start as administrator", or use `--no-elevate`.

**PawnIO:** a free, signed, open-source driver. If it is missing, Settings → *Hardware access* installs it with one button (`winget install namazso.PawnIO`). The status bar tells you when per-core temperatures are off. DMonitor ships the official `IntelMSR.bin` module ([PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 0.2.12, LGPL-2.1, license: `assets/pawnio/COPYING`) and only reads registers.

## Updates

At start (and once a day while running) DMonitor looks for the latest release on GitHub. When there is a newer one, a green **Update** button and a notification appear. **Install & restart** downloads the new `DMonitor.exe`, checks its size and SHA-256 (against GitHub's published digest), swaps the running exe and restarts. You can skip a version ("Skip this version") or turn the check off in Settings → *Updates*. The check is a single request to `api.github.com`; nothing about your PC is sent.

**Publishing a new version** (for developers): one command sets the version in `Cargo.toml`, builds the exe, commits, tags, pushes and creates the GitHub release with `DMonitor.exe` attached:

```powershell
.\scripts\release.ps1 0.2.0 -Notes "- New: ...`n- Fixed: ..."
```

Running copies of DMonitor offer the update at their next start (or within a day).

### Limitations

Not supported yet: SuperIO voltages / fans on desktop boards, GPU power rails (Core Power Supply / Frame Buffer / 8-PIN voltage and current), GPU Crossbar / System Domain clocks, IccMax, and per-core temperatures on AMD CPUs (that needs another PawnIO module). No SATA SMART attributes yet (NVMe only), and no AMD/Intel dGPU temperatures (load and memory only).

## Build and run

```powershell
cargo build --release
.\target\release\dmonitor.exe
```

* `dmonitor.exe --dump` / `--dump-file <file>`: print every sensor (to the console or a file), with PawnIO status and provider timings
* `dmonitor.exe --no-elevate`: start without asking for admin rights
* `dmonitor.exe --export-logo <dir>`: export the logo PNGs and `.ico`
* `dmonitor.exe --check-update`: is there a newer release on GitHub?
* `dmonitor.exe --install-update [--force]`: download and install the latest release without the UI
* `dmonitor.exe --crash-analyze-days <n>`: report on the latest unexpected shutdown / blue screen of the last n days from the real event log (no sensor data)

Settings and templates live in `%APPDATA%\DMonitor\config.json`. **Portable mode** (Settings → Templates & data): with a `dmonitor.json` next to the exe the app uses that and writes nothing to `%APPDATA%`, handy on a USB stick.

## Structure

```
src/
  main.rs          window, icon, CLI switches
  app.rs           the whole UI: tree table, template bar, type chips, graph, settings, shortcuts
  theme.rs         dark theme, colors, Segoe UI + Phosphor icons
  i18n/            UI language: t() / tr!() lookup, Hungarian dictionaries (hu_ui.rs, hu_crash.rs)
  model.rs         Hardware → SensorGroup → Sensor model, units
  monitor.rs       background thread: sampling, min/max/avg/history, CSV log
  config.rs        settings + view templates (ViewState)
  snapshot.rs      full-length PNG rendering (tiny-skia + ab_glyph)
  crash/           Crash Watch: recorder.rs (black box), events.rs (event log), analysis.rs (causes), report.rs (HTML), mod.rs (watcher, session, panic hook)
  crash_view.rs    Crash Watch window
  update.rs        update check (GitHub Releases, WinHTTP), download, SHA-256, exe swap
  update_view.rs   update button, window and settings
  logo.rs          procedural logo (the app icon and the exe .ico are rendered from it, build.rs)
  providers/       cpu (+ PawnIO MSR), system (ACPI + ASUS ATK), memory, gpu (DXGI/PDH/NVML/NVAPI), nvapi, pawnio, storage (NVMe SMART), battery, network, pdh, win
```

Renderer: eframe/egui **glow (OpenGL)**. wgpu was tried too, but with DX12 it used ~380 MB of memory because it creates a probe device on both GPUs. With OpenGL it is about 170 MB without NVML, and the exe is about 11 MB.
