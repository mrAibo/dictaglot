#!/bin/sh
# target/release/voice-auto -> dist/voice-auto-linux.deb and dist/voice-auto-linux.tar.gz
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
root=target/deb
rm -rf $root
mkdir -p dist $root/DEBIAN
install -Dm755 target/release/voice-auto $root/usr/bin/voice-auto
install -Dm644 assets/voice-auto.png $root/usr/share/pixmaps/voice-auto.png
install -Dm644 LICENSE $root/usr/share/doc/voice-auto/copyright
mkdir -p $root/usr/share/applications
cat > $root/usr/share/applications/voice-auto.desktop <<END
[Desktop Entry]
Type=Application
Name=Voice Auto
Comment=Offline dictation into any window
Comment[de]=Offline-Diktat in jedes Fenster
Comment[ru]=Офлайн-диктовка в любое окно
Exec=voice-auto
Icon=voice-auto
Categories=Utility;Accessibility;
END
cat > $root/DEBIAN/control <<END
Package: voice-auto
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: mrAibo <93589172+mrAibo@users.noreply.github.com>
Section: utils
Priority: optional
Depends: libc6, libasound2 | libasound2t64, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon-x11-0, libgl1, libegl1
Recommends: libasound2-plugins
Homepage: https://github.com/mrAibo/voice-auto
Description: Offline dictation into any window
 Recognizes speech on this computer and types it where the cursor is.
END
dpkg-deb --root-owner-group --build $root dist/voice-auto-linux.deb
tar -czf dist/voice-auto-linux.tar.gz --owner=0 --group=0 -C target/release voice-auto -C ../.. LICENSE
