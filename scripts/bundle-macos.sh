#!/bin/sh
# Puts the release build in target/release/Sysbeat.app. Launch at login only works from a bundle.
# With "universal", for a release: for Apple and Intel, into target/universal/, not signed.
set -eu
cd "$(dirname "$0")/.."
kind=${1:-native}
# The oldest macOS it runs on, also in Info.plist below.
export MACOSX_DEPLOYMENT_TARGET=13.0

case $kind in
native)
    cargo build --release -p sysbeat
    program=target/release/sysbeat
    app=target/release/Sysbeat.app
    ;;
universal)
    cargo build --release --locked -p sysbeat --target aarch64-apple-darwin --target x86_64-apple-darwin
    mkdir -p target/universal
    program=target/universal/sysbeat
    lipo -create target/aarch64-apple-darwin/release/sysbeat target/x86_64-apple-darwin/release/sysbeat \
        -output "$program"
    app=target/universal/Sysbeat.app
    ;;
*)
    echo "usage: scripts/bundle-macos.sh [universal]" >&2
    exit 2
    ;;
esac

# A release passes its version in APP_VERSION, as the program gets it too (crates/update/build.rs).
version=${APP_VERSION:-$(cargo pkgid -p sysbeat | sed 's/.*[#@]//')}
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp crates/app/icon/sysbeat.icns "$app/Contents/Resources/"
# The notices of others' code and fonts, which go wherever the program does.
if [ "$kind" = universal ]; then
    python3 -I release/notices.py "$app/Contents/Resources/THIRD-PARTY-NOTICES.txt"
fi
# As a new file: macOS ends a running copy whose program changes under it.
cp "$program" "$app/Contents/MacOS/sysbeat.new"
mv -f "$app/Contents/MacOS/sysbeat.new" "$app/Contents/MacOS/sysbeat"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>com.phinbits.sysbeat</string>
    <key>CFBundleName</key><string>Sysbeat</string>
    <key>CFBundleExecutable</key><string>sysbeat</string>
    <key>CFBundleIconFile</key><string>sysbeat</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
# Ad hoc: runs on this Mac. A release is signed by release/sign.sh.
if [ "$kind" = native ]; then
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
fi
echo "$app"
