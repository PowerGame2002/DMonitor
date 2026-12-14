<p align="center"><img src="assets/dmonitor_128.png" width="96" alt="DMonitor logo"></p>

<h1 align="center">DMonitor</h1>
<p align="center">Modern hardverszenzor-monitor Windowsra, Rustban. A HWMonitor-féle fa nézet, mentett sablonokkal, grafikonokkal és egy kattintásos képmentéssel.</p>

![DMonitor](docs/screenshot.png)

## Mit tud

| | |
|---|---|
| **Fa nézet** | Eszköz → szenzortípus → szenzor (→ al-szenzor, pl. magonkénti órajel), Érték / Min / Max / Átlag / Előzmény oszlopokkal |
| **Rugalmas oszlopok** | Oszlopcím húzása: **átrendezés**. Oszlopszél húzása: **szélesség**, dupla katt a szélen: **automatikus illesztés**. A fejlécen jobb klikk: oszlopok be/ki, sorrend, „kitöltés az ablak szélességére”, visszaállítás. Széles ablaknál nincs többé nagy rés a nevek és az értékek között. |
| **Húzd és ejtsd** | **Eszköz** fejlécének húzása: eszközök sorrendje. **Típuscsoport** (pl. Clocks) húzása: a típusok sorrendje minden eszközben. **Kedvencek** húzása: kedvencek sorrendje. Eszközre jobb klikk: Fel / Le / sorrend visszaállítása. |
| **Sablonok** | Mentett nézetek: látható típusok, eszközök, sorrend, kinyitott csoportok, elrejtett szenzorok, oszlopelrendezés (sorrend + szélesség). Egy kattintás vagy `Ctrl+1…9`. Beépített: *All sensors, Temperatures, Thermals & Fans, Performance, GPU, Storage, Battery*. Módosítás után `•` jelzés, Mentés / Visszaállítás gomb. Indítási sablon beállítható. |
| **Típus-chipek** | Kattintás: típus be/ki. **Shift/Ctrl+kattintás vagy dupla katt: csak ez a típus, minden eszközben kinyitva.** Jobb klikk: kinyitás / becsukás mindenhol. |
| **Csoport-fejléc** | Kattintás: nyit/csuk. **Shift+kattintás: ugyanazt a típust minden eszközben nyitja/csukja.** |
| **Snapshot** 📷 | A látható sorokat **teljes hosszban** (nem csak a képernyőn látszó részt) szép PNG kártyára rendereli: logó, gépnév, idő, sablonnév, mini grafikonok. Mentés a `Képek\DMonitor` mappába és vágólapra. `Ctrl+S` / `F12`, 1×/2×/3× felbontás. |
| **Kedvencek** ★ | Bármely szenzor kitűzhető (dupla katt / jobb klikk), a lista tetején jelenik meg. |
| **Részletes grafikon** | Szenzorra kattintva alul nagy grafikon (utolsó 15 perc), hover-értékkel és Most/Min/Max/Átlag értékekkel. |
| **Keresés** | `Ctrl+F`: szűrés eszköz-, típus- vagy szenzornévre. |
| **CSV naplózás** | `F5`: minden szenzor CSV-be (`Dokumentumok\DMonitor\Logs`), Excel-barát. |
| **Egyéb** | Eszköz-összegzés a fejlécsorban (pl. `70°C · 12% · 4.55 GHz · 16.6 W`), színezett értékek állítható hőfok-küszöbbel, °C/°F, mindig felül, kompakt sorok, szövegként másolás (`Ctrl+Shift+C`), Min/Max nullázás (`Ctrl+R`), mindent kinyit/becsuk (`Ctrl+E` / `Ctrl+Shift+E`), elrejtett eszközök/szenzorok. |

![Snapshot](docs/snapshot-temperatures.png)

## Szenzorforrások (kernel driver nélkül)

| Eszköz | Forrás | Adatok |
|---|---|---|
| CPU | PDH *Processor Information*, *Energy Meter* (Intel RAPL), topológia API | Effektív órajel magonként (P/E mag felismerés), terhelés szálanként, Package / IA Cores / GT / DRAM fogyasztás |
| Alaplap | ACPI hőzónák (PDH), **ASUS ATK ACPI** (`\\.\ATKACPI`) | `\_TZ.*` hőfokok; ASUS gépeken CPU/GPU hőfok és ventilátor-RPM |
| GPU (bármely gyártó) | DXGI + PDH *GPU Engine* / *GPU Adapter Memory* | 3D / Copy / Video / Compute terhelés, dedikált és megosztott memória |
| NVIDIA GPU | NVML (`nvml.dll`) | Hőfok, fogyasztás + limit, órajelek, terhelés, NVENC/NVDEC, VRAM, PCIe sebesség/sávszélesség, fojtási okok, P-state |
| NVMe SSD | `IOCTL_STORAGE_QUERY_PROPERTY` (NVMe SMART log) | Hőfokok, állapot %, tartalék, bekapcsolt órák, ciklusok, nem biztonságos leállások, média hibák, olvasott/írt TB |
| Lemezek | PDH *PhysicalDisk*, `GetDiskFreeSpaceEx` | Foglaltság, aktivitás, olvasás/írás MB/s, IOPS, késleltetés |
| Akkumulátor | Battery IOCTL (`starship-battery`) | Feszültség, töltés/merítés W, tervezett / teljes / aktuális kapacitás, kopás, töltöttség, ciklusszám |
| Memória | `GlobalMemoryStatusEx` | Fizikai és virtuális (commit) használat |
| Hálózat | PDH *Network Adapter / Interface* | Le/fel sebesség, munkamenet-forgalom (virtuális adapterek csak forgalom után) |

Admin jog **nem kell**: ezen a gépen (ASUS GU603HR) minden fenti adat normál felhasználóként is olvasható.

### Korlátok

A HWMonitor saját kernel drivert használ, ezért lát olyat, amit driver nélkül nem lehet kiolvasni: **magonkénti CPU hőfok, VID feszültség, Intel PCH hőfok, SuperIO feszültségek/ventilátorok asztali alaplapokon**. Laptopon ezeket részben pótolja az EC (ASUS ATK) és az ACPI. SATA SMART attribútumok egyelőre nincsenek (csak NVMe), AMD/Intel dGPU hőfok sincs (csak terhelés és memória).

## Build és futtatás

```powershell
cargo build --release
.\target\release\dmonitor.exe
```

* `dmonitor.exe --dump`: minden szenzor kiírása a konzolra, provider-időzítésekkel
* `dmonitor.exe --export-logo <mappa>`: a logó PNG-k és `.ico` exportja

A beállítások és sablonok helye: `%APPDATA%\DMonitor\config.json`. **Hordozható mód** (Beállítások → Templates & data): ha az exe mellett van egy `dmonitor.json`, az app azt használja, és semmit nem ír az `%APPDATA%`-ba. Ez pendrive-on is kényelmes.

## Felépítés

```
src/
  main.rs          ablak, ikon, CLI kapcsolók
  app.rs           egész UI: fa tábla, sablonsáv, típus-chipek, grafikon, beállítások, gyorsbillentyűk
  theme.rs         sötét téma, színek, Segoe UI + Phosphor ikonok
  model.rs         Hardware → SensorGroup → Sensor modell, mértékegységek
  monitor.rs       háttérszál: mintavétel, min/max/átlag/előzmény, CSV napló
  config.rs        beállítások + nézet sablonok (ViewState)
  snapshot.rs      teljes hosszú PNG renderelés (tiny-skia + ab_glyph)
  logo.rs          procedurális logó (az app ikon és az exe .ico is ebből készül, build.rs)
  providers/       cpu, system (ACPI + ASUS ATK), memory, gpu (DXGI/PDH/NVML), storage (NVMe SMART), battery, network, pdh, win
```

Renderer: eframe/egui **glow (OpenGL)**. A wgpu-t is kipróbáltam, de DX12-vel ~380 MB memóriát használt, mert mindkét GPU-n létrehoz egy próbaeszközt. OpenGL-lel kb. 170 MB NVML nélkül, és az exe 10,5 MB.
