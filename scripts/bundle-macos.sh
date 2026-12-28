#!/bin/sh
# Puts the release build in target/release/Sysbeat.app. Launch at login only works from a bundle.
set -eu
cd "$(dirname "$0")/.."

cargo build --release -p sysbeat
version=$(cargo pkgid -p sysbeat | sed 's/.*[#@]//')
app=target/release/Sysbeat.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp crates/app/icon/sysbeat.icns "$app/Contents/Resources/"
# As a new file: macOS ends a running copy whose program changes under it.
cp target/release/sysbeat "$app/Contents/MacOS/sysbeat.new"
mv -f "$app/Contents/MacOS/sysbeat.new" "$app/Contents/MacOS/sysbeat"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>dev.sysbeat.app</string>
    <key>CFBundleName</key><string>Sysbeat</string>
    <key>CFBundleExecutable</key><string>sysbeat</string>
    <key>CFBundleIconFile</key><string>sysbeat</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
# Ad hoc: runs on this Mac. Sharing it needs a Developer ID and notarisation.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
