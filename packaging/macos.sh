#!/bin/sh
# Builds for both processors -> dist/dictaglot-macos.zip with "Dictaglot.app"
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
export MACOSX_DEPLOYMENT_TARGET=11.0
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --locked --target $target
done
app="dist/Dictaglot.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/icon.iconset
lipo -create -output "$app/Contents/MacOS/dictaglot" \
    target/aarch64-apple-darwin/release/dictaglot target/x86_64-apple-darwin/release/dictaglot
for size in 16 32 128 256; do
    sips -z $size $size assets/dictaglot.png --out target/icon.iconset/icon_${size}x$size.png > /dev/null
done
iconutil -c icns target/icon.iconset -o "$app/Contents/Resources/dictaglot.icns"
cat > "$app/Contents/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleIdentifier</key><string>io.github.mraibo.dictaglot</string>
    <key>CFBundleName</key><string>Dictaglot</string>
    <key>CFBundleExecutable</key><string>dictaglot</string>
    <key>CFBundleIconFile</key><string>dictaglot</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Dictaglot turns your speech into text on this Mac.</string>
</dict></plist>
END
# no developer certificate: this only keeps the parts together, the user has to allow the first start
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" dist/dictaglot-macos.zip
