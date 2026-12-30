#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
cargo build --locked --bin libraline-desktop
root=$(mktemp -d "${TMPDIR:-/tmp}/ll05.XXXXXXXX")
bundle="$root/LibraLine Prototype.app"
mkdir -p "$bundle/Contents/MacOS"
cp "${CARGO_TARGET_DIR:-target}/debug/libraline-desktop" "$bundle/Contents/MacOS/"
mkdir -p "$bundle/Contents/Resources/KaTeX"
cp LICENSES/KaTeX/*.txt "$bundle/Contents/Resources/KaTeX/"
cat > "$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.gitmono.libraline.prototype</string>
<key>CFBundleName</key><string>LibraLine Prototype</string>
<key>CFBundleExecutable</key><string>libraline-desktop</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
echo "$bundle"
