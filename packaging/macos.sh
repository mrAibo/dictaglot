#!/bin/sh
# Builds for both processors -> dist/voice-auto-macos.zip with "Voice Auto.app"
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
export MACOSX_DEPLOYMENT_TARGET=11.0
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --locked --target $target
done
app="dist/Voice Auto.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/icon.iconset
lipo -create -output "$app/Contents/MacOS/voice-auto" \
    target/aarch64-apple-darwin/release/voice-auto target/x86_64-apple-darwin/release/voice-auto
for size in 16 32 128 256; do
    sips -z $size $size assets/voice-auto.png --out target/icon.iconset/icon_${size}x$size.png > /dev/null
done
iconutil -c icns target/icon.iconset -o "$app/Contents/Resources/voice-auto.icns"
cat > "$app/Contents/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleIdentifier</key><string>io.github.mraibo.voice-auto</string>
    <key>CFBundleName</key><string>Voice Auto</string>
    <key>CFBundleExecutable</key><string>voice-auto</string>
    <key>CFBundleIconFile</key><string>voice-auto</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Voice Auto turns your speech into text on this Mac.</string>
</dict></plist>
END
# no developer certificate: this only keeps the parts together, the user has to allow the first start
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" dist/voice-auto-macos.zip
