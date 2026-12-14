<p align="center"><img src="assets/dmonitor_128.png" width="96" alt="DMonitor logo"></p>

<h1 align="center">DMonitor</h1>
<p align="center"><a href="README.md">English</a> · <b>Magyar</b></p>
<p align="center">Modern hardverszenzor-monitor Windowsra, Rustban. Áttekinthető fa nézet minden szenzorral, mentett sablonokkal, grafikonokkal és egy kattintásos képmentéssel.</p>

<p align="center">
  <a href="https://github.com/tothdavid201/DMonitor/releases/latest/download/DMonitor.exe"><b>⬇ Letöltés (DMonitor.exe)</b></a>
  &nbsp;·&nbsp;
  <a href="https://tothdavid201.github.io/DMonitor/">Weboldal</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/tothdavid201/DMonitor/releases">Kiadások</a>
</p>

![DMonitor](docs/screenshot.png)

## Mit tud

| | |
|---|---|
| **Fa nézet** | Eszköz → szenzortípus → szenzor (→ al-szenzor, pl. magonkénti órajel), Érték / Min / Max / Átlag / Előzmény oszlopokkal |
| **Rugalmas oszlopok** | Oszlopcím húzása: **átrendezés**. Oszlopszél húzása: **szélesség**, dupla katt a szélen: **automatikus illesztés**. A fejlécen jobb klikk: oszlopok be/ki, sorrend, visszaállítás. Széles ablakban az oszlopok **arányosan széthúzódnak** (az előzménygrafikon a legjobban), a beállított szélességek a minimumok. |
| **Húzd és ejtsd** | **Eszköz** fejlécének húzása: eszközök sorrendje. **Típuscsoport** (pl. Clocks) húzása: a típusok sorrendje minden eszközben. **Kedvencek** húzása: kedvencek sorrendje. Eszközre jobb klikk: Fel / Le / sorrend visszaállítása. |
| **Sablonok** | Mentett nézetek: látható típusok, eszközök, sorrend, kinyitott csoportok, elrejtett szenzorok, oszlopelrendezés (sorrend + szélesség). Egy kattintás vagy `Ctrl+1…9`. Beépített: *All sensors, Temperatures, Thermals & Fans, Performance, GPU, Storage, Battery*. Módosítás után `•` jelzés, Mentés / Visszaállítás gomb. Indítási sablon beállítható. |
| **Típus-chipek** | Kattintás: típus be/ki. **Shift/Ctrl+kattintás vagy dupla katt: csak ez a típus, minden eszközben kinyitva.** Jobb klikk: kinyitás / becsukás mindenhol. |
| **Csoport-fejléc** | Kattintás: nyit/csuk. **Shift+kattintás: ugyanazt a típust minden eszközben nyitja/csukja.** |
| **Snapshot** 📷 | A látható sorokat **teljes hosszban** (nem csak a képernyőn látszó részt) szép PNG kártyára rendereli: logó, gépnév, idő, sablonnév, mini grafikonok. Mentés a `Képek\DMonitor` mappába és vágólapra. `Ctrl+S` / `F12`, 1×/2×/3× felbontás. |
| **Kedvencek** ★ | Bármely szenzor kitűzhető (dupla katt / jobb klikk), a lista tetején jelenik meg. |
| **Részletes grafikon** | Szenzorra kattintva alul nagy grafikon (utolsó 15 perc), hover-értékkel és Most/Min/Max/Átlag értékekkel. |
| **Keresés** | `Ctrl+F`: szűrés eszköz-, típus- vagy szenzornévre. |
| **CSV naplózás** | `F5`: minden szenzor CSV-be (`Dokumentumok\DMonitor\Logs`), Excel-barát. |
| **Nyelv** | A felület alapból angol, a Beállítások → *Language* alatt magyarra váltható (azonnal, újraindítás nélkül). A szenzornevek angolok maradnak. |
| **Egyéb** | Eszköz-összegzés a fejlécsorban (pl. `70°C · 12% · 4.55 GHz · 16.6 W`), színezett értékek állítható hőfok-küszöbbel, °C/°F, mindig felül, kompakt sorok, szövegként másolás (`Ctrl+Shift+C`), Min/Max nullázás (`Ctrl+R`), mindent kinyit/becsuk (`Ctrl+E` / `Ctrl+Shift+E`), elrejtett eszközök/szenzorok. |

![Snapshot](docs/snapshot-temperatures.png)

## Crash Watch (crash-figyelő) ♥

A DMonitor futás közben egy **„fekete dobozt”** vezet: minden szenzor utolsó 10 percét memóriában tartja, és kis, forgó CSV szeletekben (2–3 mp-enként fsync-elve) a lemezre is írja. Így kékhalál vagy áramszünet után is megmarad, mi történt a legvégén.

| Mit érzékel | Hogyan |
|---|---|
| **Kékhalál (BSOD)** | Újraindítás után: `WER-SystemErrorReporting 1001`, `Kernel-Power 41` stop kóddal. A stop kód neve és magyarázata (pl. `0x116 VIDEO_TDR_FAILURE` → GPU driver) |
| **Váratlan leállás / lefagyás** | `Kernel-Power 41` stop kód nélkül, `EventLog 6008`, nyomva tartott bekapcsológomb felismerése. A normál Windows leállást (`1074`/`6006`/`13`) **nem** jelzi hibának |
| **Program összeomlása** | Élőben, 5 mp-enként: `Application Error 1000`. App neve, hibás modul (pl. NVIDIA driver DLL), kivételkód magyarázattal (`c0000005`, `c000001d`, …) |
| **GPU driver reset** | `Display 4101`, `nvlddmkm` Xid, `LiveKernelEvent 141/117/1b0/193` |
| **Hardverhiba** | `WHEA-Logger` (fatális és javított), CPU fojtás a firmware-től, kevés memória, lemezhibák |
| **A DMonitor saját összeomlása** | Panic hook és natív kivételszűrő, a következő indításkor jelentéssel |

Minden eseményhez **jelentés** készül (Crash Watch ablak + `report.html` + `sensors.csv`):
* **Valószínű okok:** a stop kód vagy kivétel jelentése, és szenzoralapú szabályok. Ilyen például a CPU ≥ 95 °C, a GPU ≥ 88 °C, az SSD ≥ 72 °C, a GPU termikus fojtása vagy teljesítménylimitje, az órajel-esés terhelés alatt, a megtelt RAM/commit/VRAM, a lemerült akku, a leállt ventilátor, illetve a terhelés vagy üresjárat jellege.
* **Utolsó értékek:** utolsó, max (utolsó 30 mp), max és átlag (5 perc).
* **Grafikonok** az esemény előtti percekről.

Rendszerösszeomlás után az ablak magától megnyílik; élő eseménynél értesítés jön „View report” linkkel. A fejlécben a ♥ gomb pirossal jelzi az új jelentéseket. A jelentések helye: `%APPDATA%\DMonitor\crash\incidents`.

## Szenzorforrások (kernel driver nélkül)

| Eszköz | Forrás | Adatok |
|---|---|---|
| CPU | PDH *Processor Information*, *Energy Meter* (Intel RAPL), topológia API | Effektív órajel magonként (P/E mag felismerés), terhelés szálanként, Package / IA Cores / GT / DRAM fogyasztás |
| CPU (PawnIO, admin) | [PawnIO](https://pawnio.eu) driver + beépített `IntelMSR` modul, **csak olvasás** | **Magonkénti hőfok** (Cores (Max) + Core #n), **Package**, **VID** magonként, **PL1 / PL2 / PL4** |
| Alaplap | ACPI hőzónák (PDH), **ASUS ATK ACPI** (`\\.\ATKACPI`) | `\_TZ.*` hőfokok; ASUS gépeken CPU / PCH / GPU hőfok és ventilátor-RPM |
| GPU (bármely gyártó) | DXGI + PDH *GPU Engine* / *GPU Adapter Memory* | 3D / Copy / Video / Compute terhelés, dedikált és megosztott memória |
| NVIDIA GPU | NVML (`nvml.dll`) + NVAPI (`nvapi64.dll`) | **GPU feszültség**, GPU / **Hot Spot** (+ Memory Junction / Board, ha van), GPU teljesítmény + Power Limit, Graphics / Memory / Video órajel, GPU / Memory / **Frame Buffer** / **Video Engine** / **Bus Interface** / 3D / Copy terhelés, Dedicated / Shared Memory, PCIe, Power / Temperature / Utilization Limit, P-state |
| NVMe SSD | `IOCTL_STORAGE_QUERY_PROPERTY` (NVMe SMART log) | Hőfokok, állapot %, tartalék, bekapcsolt órák, ciklusok, nem biztonságos leállások, média hibák, olvasott/írt TB |
| Lemezek | PDH *PhysicalDisk*, `GetDiskFreeSpaceEx` | Foglaltság, aktivitás, olvasás/írás MB/s, IOPS, késleltetés |
| Akkumulátor | Battery IOCTL (`starship-battery`) | Feszültség, töltés/merítés W, tervezett / teljes / aktuális kapacitás, kopás, töltöttség, ciklusszám |
| Memória | `GlobalMemoryStatusEx` | Fizikai és virtuális (commit) használat |
| Hálózat | PDH *Network Adapter / Interface* | Le/fel sebesség, munkamenet-forgalom (virtuális adapterek csak forgalom után) |

**Rendszergazda mód:** a DMonitor alapból rendszergazdaként indul (UAC kérdés), mert a magonkénti CPU adatokhoz kell. Ha a UAC-ot elutasítod, admin nélkül fut tovább. A PawnIO-n kívül minden adat így is olvasható. Kikapcsolás: Beállítások → *Hardware access* → „Always start as administrator”, vagy a `--no-elevate` kapcsoló.

**PawnIO:** ingyenes, aláírt, nyílt forrású driver. Ha nincs telepítve, a Beállítások → *Hardware access* részben egy gombbal feltelepíthető (`winget install namazso.PawnIO`). Az állapotsor jelzi, ha a magonkénti hőfokok ki vannak kapcsolva. A DMonitor a hivatalos `IntelMSR.bin` modult tartalmazza ([PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 0.2.12, LGPL-2.1, licenc: `assets/pawnio/COPYING`), és csak olvasható regisztereket kérdez le.

## Frissítések

A DMonitor indításkor (és futás közben naponta egyszer) megnézi a GitHubon a legújabb kiadást. Ha van újabb, a fejlécben megjelenik egy zöld **Update** gomb és egy értesítés. Az **Install & restart** letölti az új `DMonitor.exe`-t, ellenőrzi a méretét és az SHA-256 lenyomatát (a GitHub által közölt digest alapján), kicseréli a futó exét, és újraindul. Egy verzió kihagyható („Skip this version”), az automatikus ellenőrzés kikapcsolható: Beállítások → *Updates*. Az ellenőrzés egyetlen kérés az `api.github.com` felé, a gépről semmilyen adatot nem küld.

**Új verzió kiadása** (fejlesztőknek): egy parancs, ami átírja a verziót a `Cargo.toml`-ban, lefordítja az exét, commitol, taggel, pushol, és létrehozza a GitHub kiadást a `DMonitor.exe`-vel:

```powershell
.\scripts\release.ps1 0.2.0 -Notes "- Új: ...`n- Javítás: ..."
```

A futó DMonitorok a következő indításkor (vagy legkésőbb egy napon belül) felajánlják a frissítést.

### Korlátok

Egyelőre nem támogatott: SuperIO feszültségek/ventilátorok asztali alaplapokon, a GPU tápágai (Core Power Supply / Frame Buffer / 8-PIN feszültség-áram), a GPU Crossbar / System Domain órajelei, az IccMax, valamint AMD processzoron a magonkénti hőfok (ahhoz másik PawnIO modul kell). SATA SMART attribútumok egyelőre nincsenek (csak NVMe), AMD/Intel dGPU hőfok sincs (csak terhelés és memória).

## Build és futtatás

```powershell
cargo build --release
.\target\release\dmonitor.exe
```

* `dmonitor.exe --dump` / `--dump-file <fájl>`: minden szenzor kiírása (konzolra vagy fájlba), PawnIO-állapottal és provider-időzítésekkel
* `dmonitor.exe --no-elevate`: indulás rendszergazda kérés nélkül
* `dmonitor.exe --export-logo <mappa>`: a logó PNG-k és `.ico` exportja
* `dmonitor.exe --check-update`: van-e újabb kiadás a GitHubon
* `dmonitor.exe --install-update [--force]`: a legújabb kiadás letöltése és telepítése grafikus felület nélkül
* `dmonitor.exe --crash-analyze-days <n>`: az utolsó n nap legutóbbi váratlan leállásáról / kékhaláláról jelentés készül a valódi eseménynaplóból (szenzoradat nélkül)

A beállítások és sablonok helye: `%APPDATA%\DMonitor\config.json`. **Hordozható mód** (Beállítások → Templates & data): ha az exe mellett van egy `dmonitor.json`, az app azt használja, és semmit nem ír az `%APPDATA%`-ba. Ez pendrive-on is kényelmes.

## Felépítés

```
src/
  main.rs          ablak, ikon, CLI kapcsolók
  app.rs           egész UI: fa tábla, sablonsáv, típus-chipek, grafikon, beállítások, gyorsbillentyűk
  theme.rs         sötét téma, színek, Segoe UI + Phosphor ikonok
  i18n/            felület nyelve: t() / tr!() fordítás, magyar szótárak (hu_ui.rs, hu_crash.rs)
  model.rs         Hardware → SensorGroup → Sensor modell, mértékegységek
  monitor.rs       háttérszál: mintavétel, min/max/átlag/előzmény, CSV napló
  config.rs        beállítások + nézet sablonok (ViewState)
  snapshot.rs      teljes hosszú PNG renderelés (tiny-skia + ab_glyph)
  crash/           Crash Watch: recorder.rs (fekete doboz), events.rs (eseménynapló), analysis.rs (okok), report.rs (HTML), mod.rs (figyelő, session, panic hook)
  crash_view.rs    Crash Watch ablak
  update.rs        frissítéskeresés (GitHub Releases, WinHTTP), letöltés, SHA-256, exe csere
  update_view.rs   frissítés gomb, ablak és beállítások
  logo.rs          procedurális logó (az app ikon és az exe .ico is ebből készül, build.rs)
  providers/       cpu (+ PawnIO MSR), system (ACPI + ASUS ATK), memory, gpu (DXGI/PDH/NVML/NVAPI), nvapi, pawnio, storage (NVMe SMART), battery, network, pdh, win
```

Renderer: eframe/egui **glow (OpenGL)**. A wgpu-t is kipróbáltam, de DX12-vel ~380 MB memóriát használt, mert mindkét GPU-n létrehoz egy próbaeszközt. OpenGL-lel kb. 170 MB NVML nélkül, és az exe 10,5 MB.
