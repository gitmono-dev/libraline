#!/bin/sh
set -eu
cd "$(dirname "$0")"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
cargo build --locked --features gui --bin outline-probe
root=$(mktemp -d "${TMPDIR:-/tmp}/ll03.XXXXXXXX")
bundle="$root/LibraLine Probe.app"
mkdir -p "$bundle/Contents/MacOS"
cp "${CARGO_TARGET_DIR:-target}/debug/outline-probe" "$bundle/Contents/MacOS/"
cat > "$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.gitmono.libraline.probe</string>
<key>CFBundleName</key><string>LibraLine Probe</string>
<key>CFBundleExecutable</key><string>outline-probe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
echo "$bundle"
