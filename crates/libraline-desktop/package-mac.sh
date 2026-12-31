#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
case "${1:-debug}" in
    debug) profile=debug; name="LibraLine Prototype"; identifier=dev.gitmono.libraline.prototype ;;
    release) profile=release; name=LibraLine; identifier=dev.gitmono.libraline ;;
    *) echo "usage: $0 [debug|release]" >&2; exit 2 ;;
esac
if [ "$profile" = release ]; then
    cargo build --locked --release --bin libraline-desktop --bin libraline-mcp
else
    cargo build --locked --bin libraline-desktop --bin libraline-mcp
fi
root=$(mktemp -d "${TMPDIR:-/tmp}/libraline.XXXXXXXX")
bundle="$root/$name.app"
mkdir -p "$bundle/Contents/MacOS"
cp "${CARGO_TARGET_DIR:-target}/$profile/libraline-desktop" "$bundle/Contents/MacOS/"
bridge="$bundle/Contents/MacOS/libraline-mcp"
cp "${CARGO_TARGET_DIR:-target}/$profile/libraline-mcp" "$bridge"
codesign --force --sign - "$bridge"
mkdir -p "$bundle/Contents/Resources/KaTeX"
python3 -I crates/libraline-desktop/notices.py "$bundle/Contents/Resources"
cp LICENSE "$bundle/Contents/Resources/"
cp LICENSES/KaTeX/*.txt "$bundle/Contents/Resources/KaTeX/"
icons="$root/LibraLine.iconset"
mkdir "$icons"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        if [ "$scale" = 2 ]; then suffix="@2x"; fi
        px=$((size * scale))
        sips -z "$px" "$px" assets/libra-logo-without-words.png \
            --out "$icons/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$icons" -o "$bundle/Contents/Resources/LibraLine.icns"
rm -r "$icons"
cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$identifier</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleExecutable</key><string>libraline-desktop</string>
<key>CFBundleIconFile</key><string>LibraLine.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$bundle"
codesign --verify --strict "$bridge"
codesign --verify --strict "$bundle"
echo "$bundle"
