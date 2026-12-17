# Third-party notices

DMonitor is MIT-licensed ([LICENSE](LICENSE)). It includes software by others, under their own licenses.

## Licenses of everything built into the program

The full license texts of every Rust crate and font built into DMonitor are in
[`licenses/`](licenses), one file per platform:

- Windows: [`licenses/THIRD_PARTY_LICENSES-windows.txt`](licenses/THIRD_PARTY_LICENSES-windows.txt)
- Linux: [`licenses/THIRD_PARTY_LICENSES-linux.txt`](licenses/THIRD_PARTY_LICENSES-linux.txt)
- macOS: [`licenses/THIRD_PARTY_LICENSES-macos.txt`](licenses/THIRD_PARTY_LICENSES-macos.txt)

The same text ships with every download: inside the program (Settings → About → *Open-source
licenses*, or `dmonitor --licenses`), as `THIRD_PARTY_LICENSES.txt` in the Linux archive and in
`DMonitor.app/Contents/Resources` on macOS. The files are generated from `Cargo.lock` with
[cargo-about](https://github.com/EmbarkStudios/cargo-about) by `scripts/licenses.ps1`, which
`scripts/release.ps1` runs before every release. Where a crate offers a choice of licenses, the
permissive one (MIT, Apache-2.0, …) is used.

## PawnIO IntelMSR module (Windows)

`DMonitor.exe` contains one third-party binary: `assets/pawnio/IntelMSR.bin`, the **unmodified**
`IntelMSR` module from [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) release
[0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12)
(SHA-256 `30a5a302283de1e080dfee99e686eca91d7e53e911095cb91a320fb961f1ce12`, from
`release_0_2_12.zip`). It is licensed under the GNU Lesser General Public License 2.1, whose text
is in [`assets/pawnio/COPYING`](assets/pawnio/COPYING) and in the Windows license file above. Its
source code is available at <https://github.com/namazso/PawnIO.Modules/tree/0.2.12>. The module is
loaded into the separately installed PawnIO driver; it is not covered by DMonitor's MIT license.

The PawnIO driver itself is not part of DMonitor: Settings → Hardware access installs it from the
winget sources only when you ask for it.

## Website fonts

The website in `docs/` uses Anybody, Geist and JetBrains Mono under the SIL Open Font License 1.1:
[`docs/fonts/LICENSE.txt`](docs/fonts/LICENSE.txt).
