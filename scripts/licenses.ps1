<#
.SYNOPSIS
  Regenerates licenses/THIRD_PARTY_LICENSES-<platform>.txt: the license texts of every crate built
  into DMonitor (cargo-about, from Cargo.lock), the fonts egui embeds and, on Windows, the PawnIO
  IntelMSR module. The program embeds these files and the Linux / macOS packages ship them.

  Needs cargo-about:  cargo install cargo-about --locked --features cli
  scripts/release.ps1 runs this before every release.
#>
Set-Location (Split-Path $PSScriptRoot -Parent)
if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) {
    throw "cargo-about is not installed: cargo install cargo-about --locked --features cli"
}

# Fonts compiled in by eframe's default_fonts (epaint_default_fonts): their notices ship with the crate.
# (Read the version from Cargo.lock: Windows PowerShell's ConvertFrom-Json cannot parse the full
# `cargo metadata` output.)
$lock = [IO.File]::ReadAllText((Resolve-Path Cargo.lock).Path)
$fontVer = [regex]::Match($lock, 'name = "epaint_default_fonts"\r?\nversion = "([^"]+)"').Groups[1].Value
if (-not $fontVer) { throw "epaint_default_fonts is not in Cargo.lock" }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$fontDir = Get-ChildItem (Join-Path $cargoHome 'registry/src') -Directory |
    ForEach-Object { Join-Path $_.FullName "epaint_default_fonts-$fontVer/fonts" } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $fontDir) { throw "epaint_default_fonts $fontVer not found in the cargo registry (run cargo fetch)" }
$fontPkg = @{ version = $fontVer }
function Read-Text([string]$path) { ([IO.File]::ReadAllText($path)).Replace("`r`n", "`n").TrimEnd() }
$rule = '=' * 70
$thin = '-' * 70
$fonts = @"


$rule
Fonts built into the program (epaint_default_fonts $($fontPkg.version), part of egui)
$thin

Ubuntu Light: Ubuntu Font Licence 1.0

$(Read-Text (Join-Path $fontDir 'UFL.txt'))

$thin
Hack: MIT License and Bitstream Vera License

$(Read-Text (Join-Path $fontDir 'Hack-Regular.txt'))

$thin
Noto Emoji: SIL Open Font License 1.1

$(Read-Text (Join-Path $fontDir 'OFL.txt'))

$thin
emoji-icon-font (and egui-icons, a subset of it): MIT License

$(Read-Text (Join-Path $fontDir 'emoji-icon-font-mit-license.txt'))

$(Read-Text (Join-Path $fontDir 'egui-icons.txt'))
"@

$pawnio = @"


$rule
PawnIO.Modules: IntelMSR module (GNU Lesser General Public License 2.1)
$thin

DMonitor.exe contains assets/pawnio/IntelMSR.bin, the unmodified IntelMSR module from
PawnIO.Modules release 0.2.12 (SHA-256 30a5a302283de1e080dfee99e686eca91d7e53e911095cb91a320fb961f1ce12).
Source code: https://github.com/namazso/PawnIO.Modules/tree/0.2.12
It is loaded into the separately installed PawnIO driver and is not covered by DMonitor's MIT license.

$(Read-Text 'assets/pawnio/COPYING')
"@

$targets = [ordered]@{ windows = 'x86_64-pc-windows-msvc'; linux = 'x86_64-unknown-linux-gnu'; macos = 'aarch64-apple-darwin' }
foreach ($os in $targets.Keys) {
    $out = "licenses/THIRD_PARTY_LICENSES-$os.txt"
    $tmp = [IO.Path]::GetTempFileName()
    cargo about generate --locked --config licenses/about.toml --target $targets[$os] --output-file $tmp licenses/about.hbs
    if ($LASTEXITCODE -ne 0) { Remove-Item $tmp -ErrorAction SilentlyContinue; throw "cargo about failed for $os" }
    # Crates that ship no license file of their own get the standard text, whose copyright line is
    # a placeholder: point it at the crates' authors (each one's repository is listed above it).
    $text = (Read-Text $tmp).Replace('Copyright (c) <year> <copyright holders>', 'Copyright (c) the authors of each crate listed above (see the repository next to it)') + $fonts
    if ($os -eq 'windows') { $text += $pawnio }
    Remove-Item $tmp
    [IO.File]::WriteAllText((Join-Path (Get-Location) $out), $text + "`n")   # UTF-8 without BOM
    Write-Host ("{0}: {1:N0} KB" -f $out, ((Get-Item $out).Length / 1KB))
}
