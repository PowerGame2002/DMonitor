#!/usr/bin/env bash
# Builds DMonitor-linux-<arch>.tar.gz from target/release/dmonitor (run after cargo build --release).
# Contents: dmonitor, dmonitor.png, dmonitor.desktop, README.txt, LICENSE and
# THIRD_PARTY_LICENSES.txt (the licenses of everything built into the binary).
set -euo pipefail
cd "$(dirname "$0")/.."
arch="$(uname -m)"
name="DMonitor-linux-${arch}"
bin="target/release/dmonitor"
out="dist/${name}"
rm -rf "dist" && mkdir -p "$out"
install -m 0755 "$bin" "$out/dmonitor"
"$bin" --export-logo "dist/logo" >/dev/null
cp "dist/logo/dmonitor_256.png" "$out/dmonitor.png"
cat > "$out/dmonitor.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=DMonitor
GenericName=Hardware Monitor
Comment=Hardware sensor monitor: temperatures, fans, voltages, power, loads
Exec=dmonitor
Icon=dmonitor
Terminal=false
Categories=System;Monitor;
DESKTOP
cat > "$out/README.txt" <<'README'
DMonitor for Linux
==================

Run:      ./dmonitor
Sensors:  ./dmonitor --dump

Install for your user (optional):
  install -Dm755 dmonitor ~/.local/bin/dmonitor
  install -Dm644 dmonitor.png ~/.local/share/icons/hicolor/256x256/apps/dmonitor.png
  install -Dm644 dmonitor.desktop ~/.local/share/applications/dmonitor.desktop

Updates: DMonitor can update itself in place when its file is writable by your user.
Root is never required. CPU package power (RAPL) and NVMe health need root, e.g.
  sudo ./dmonitor --dump
README
[ -f LICENSE ] && cp LICENSE "$out/"
cp licenses/THIRD_PARTY_LICENSES-linux.txt "$out/THIRD_PARTY_LICENSES.txt"
tar -C dist -czf "dist/${name}.tar.gz" "$name"
echo "dist/${name}.tar.gz"
