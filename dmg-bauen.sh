#!/bin/bash
# Baut Farbtreu.dmg für Apple Silicon und Intel. Aufruf im Terminal: bash dmg-bauen.sh
set -euo pipefail
cd "$(dirname "$0")"
[ "$(uname)" = Darwin ] || { echo "Dieses Skript läuft nur auf einem Mac."; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "Es fehlen Apples Entwicklerwerkzeuge. Bitte 'xcode-select --install' ausführen, danach dieses Skript erneut starten."; exit 1; }
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
command -v rustup >/dev/null || { echo "Es fehlt Rust. Bitte nach der Anleitung auf https://rustup.rs installieren, danach dieses Skript erneut starten."; exit 1; }

export MACOSX_DEPLOYMENT_TARGET=11.0
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin

W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
A="$W/dmg/Farbtreu.app/Contents"; mkdir -p "$A/MacOS" "$A/Resources" "$W/farbtreu.iconset"
lipo -create -output "$A/MacOS/farbtreu" target/aarch64-apple-darwin/release/farbtreu target/x86_64-apple-darwin/release/farbtreu
for s in 16 32 128 256; do
  sips -z $s $s assets/farbtreu.png --out "$W/farbtreu.iconset/icon_${s}x${s}.png" >/dev/null
done
cp "$W/farbtreu.iconset/icon_32x32.png" "$W/farbtreu.iconset/icon_16x16@2x.png"
cp "$W/farbtreu.iconset/icon_256x256.png" "$W/farbtreu.iconset/icon_128x128@2x.png"
iconutil -c icns -o "$A/Resources/farbtreu.icns" "$W/farbtreu.iconset"
cp LICENSE DRITTLIZENZEN.txt "$A/Resources/"
cat > "$A/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Farbtreu</string>
<key>CFBundleExecutable</key><string>farbtreu</string>
<key>CFBundleIdentifier</key><string>app.farbtreu</string>
<key>CFBundleIconFile</key><string>farbtreu</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$V</string>
<key>CFBundleVersion</key><string>$V</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSDocumentsFolderUsageDescription</key><string>Farbtreu speichert Charts, Eichfotos und Einstellungen in Dokumente/Farbtreu.</string>
<key>NSRemovableVolumesUsageDescription</key><string>Farbtreu liest die Fotos von der Speicherkarte.</string>
</dict></plist>
P
plutil -lint "$A/Info.plist" >/dev/null
codesign --force --deep -s - "$W/dmg/Farbtreu.app"
ln -s /Applications "$W/dmg/Applications"
hdiutil create -volname "Farbtreu $V" -srcfolder "$W/dmg" -ov -format UDZO "Farbtreu $V.dmg"
echo; echo "Fertig: $(pwd)/Farbtreu $V.dmg"
