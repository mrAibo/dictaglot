#!/bin/sh
# target/release/dictaglot -> dist/dictaglot-linux.deb and dist/dictaglot-linux.tar.gz
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
root=target/deb
rm -rf $root
mkdir -p dist $root/DEBIAN
install -Dm755 target/release/dictaglot $root/usr/bin/dictaglot
install -Dm644 assets/dictaglot.png $root/usr/share/pixmaps/dictaglot.png
install -Dm644 LICENSE $root/usr/share/doc/dictaglot/copyright
mkdir -p $root/usr/share/applications
cat > $root/usr/share/applications/dictaglot.desktop <<END
[Desktop Entry]
Type=Application
Name=Dictaglot
Comment=Offline dictation into any window
Comment[de]=Offline-Diktat in jedes Fenster
Comment[ru]=Офлайн-диктовка в любое окно
Exec=dictaglot
Icon=dictaglot
Categories=Utility;Accessibility;
END
cat > $root/DEBIAN/control <<END
Package: dictaglot
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: mrAibo <93589172+mrAibo@users.noreply.github.com>
Section: utils
Priority: optional
Depends: libc6, libasound2 | libasound2t64, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon-x11-0, libgl1, libegl1
Recommends: libasound2-plugins
Homepage: https://github.com/mrAibo/dictaglot
Description: Offline dictation into any window
 Recognizes speech on this computer and types it where the cursor is.
END
dpkg-deb --root-owner-group --build $root dist/dictaglot-linux.deb
# a folder of its own, because the program keeps its data beside itself
tar -czf dist/dictaglot-linux.tar.gz --owner=0 --group=0 --transform 's,^,Dictaglot/,' -C target/release dictaglot -C ../.. LICENSE
