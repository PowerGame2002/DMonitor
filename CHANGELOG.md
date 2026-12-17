# Changelog

What changed in each DMonitor release. The newest is at the top; "Unreleased" is what the
next release will contain.

## Unreleased

**New**
- **The first start follows the system language:** Hungarian on a Hungarian Windows, macOS or Linux, English otherwise. A language picked in Settings → Language stays as it is.
- **CPU package power on Intel Macs** (SMC `PCPC`), under the CPU.
- **Per-core temperatures on Intel Macs** (SMC `TC<n>C`): *Cores (Max)* with each core under it.
- **Fans by name on Macs** ("Left side", "Right side" from the SMC) and how fast each runs against its maximum, in %.
- **Network ports by name on macOS:** "Wi-Fi (en0)" instead of "en0"; Thunderbolt ports show only once they carry traffic.

**Fixed**
- **Total system power was missing on Intel Macs:** their SMC reports `PSTR` as a signed fixed-point value (`sp87`), which was not decoded.
- **Two "Battery" temperatures on Macs:** the SMC's is now *Battery (SMC)*, and sensors that share a label get a number.

## 0.1.7

**New**
- **Load rings on the overview cards:** the CPU's and GPU's load (GPU Total), the memory in use and the battery's charge as a ring that fills with the value, in the same colors as the tiles. Where a device has a temperature, its tile stays on the left and the ring sits on the right.

**Fixed**
- **Only one DMonitor runs at a time.** Starting it again (a second double-click, or the sign-in start while it already runs) no longer opens another copy: the running one comes to the front, also from the tray, and the new start closes. On Windows this happens before any administrator prompt, so starting it twice never asks UAC for nothing.

## 0.1.6

**New**
- **Overview cards** above the table: CPU, each GPU, memory, the system drive and the battery at a glance. Each card shows the hottest temperature on a tile colored like the tray tiles (or the load where there is no temperature), the load, clock, power or memory in use beside it, and a small graph. Click a card for the big graph of its value.
- **The overview cards can be turned on and off** with the new button next to *Expand* / *Collapse* (four squares), or in Settings → Display → *Show overview cards above the table*. They are on at the first start.
- **GPU Total:** a new first row under the GPU's loads, the busiest engine, as Task Manager reports a GPU's load. The "GPU" row alone can stay low while video encoding or copying keeps the card busy and warm.
- **Settings → Privacy:** what DMonitor does with data, in plain words: everything stays on this computer, nothing is collected or sent; the only automatic connection is the update check to GitHub, which can be turned off. A one-time note says so at the first start.
- **Open-source licenses:** the full license texts of every crate and font built into DMonitor are now inside the program (Settings → About → *Open-source licenses*, or `dmonitor --licenses`) and in the Linux and macOS packages.

**Fixed**
- **Start at sign-in (Windows, as administrator):** the task now runs a copy of DMonitor in Program Files, which only administrators can change, instead of the exe wherever it was (Downloads, for example), where any program could have replaced it before the next sign-in. A task set up with 0.1.5 is moved over automatically the next time DMonitor runs as administrator. Turning the option off removes the copy again.
- The download page and README said code signing was on its way; releases are not code-signed yet, and the texts now say so.

## 0.1.5

**New**
- **Start at sign-in** (Settings → Startup). On Windows, while DMonitor runs as administrator, a Task Scheduler task starts it as administrator without a UAC prompt, on battery too; otherwise an entry under Startup apps. macOS: a LaunchAgent. Linux: an XDG autostart entry.
- **Start minimized** when started at sign-in, or hidden in the tray with *Keep running in the tray*, without taking the focus.

## 0.1.4

**Fixed**
- *Keep running in the tray* did nothing until a sensor was pinned to the tray. Now the DMonitor icon stands in the tray while no sensor is picked.

**New**
- With *Keep running in the tray*, minimizing also hides the window in the tray.
- Settings → Tray: an *Add a sensor…* list.

## 0.1.3

**New**
- Tray tiles colored by temperature (cyan, green, yellow from *Warm from*, red from *Hot from*); loads use the same scale.
- macOS: the same colored tiles in the menu bar.
- *Keep running in the tray when the window is closed*.
- Settings → Tray: live preview of the tiles and, on Windows, a *Taskbar settings…* button.

## 0.1.2

**New**
- Values in the tray: right-click a temperature, load or power sensor → *Show in tray*.

**Fixed**
- macOS: the system and data volumes of an APFS container showed as two drives.
- macOS: the CPU clock, which macOS only reports as the rated maximum, moved to the CPU's tooltip.
- macOS: no NVIDIA option in Settings.
- Settings scroll when they don't fit the window.

## 0.1.1

**New**
- Linux and macOS versions.
- Releases are built on GitHub Actions; code signing through SignPath Foundation is being set up.

## 0.1.0

- First release.
