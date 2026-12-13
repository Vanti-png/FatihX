#!/bin/sh
# Pardus, Debian ve Ubuntu paketi üretir: paket/deb.sh 2.0.0
set -eu
surum=$1
kok=$(mktemp -d)
trap 'rm -rf "$kok"' EXIT
install -Dm755 target/x86_64-unknown-linux-musl/release/fatihx "$kok/usr/bin/fatihx"
install -Dm755 target/release/fatihx-gif "$kok/usr/lib/fatihx/fatihx-gif"
install -Dm644 paket/fatihx.desktop "$kok/usr/share/applications/fatihx.desktop"
install -Dm644 assets/icon.png "$kok/usr/share/icons/hicolor/512x512/apps/fatihx.png"
install -Dm644 THIRD-PARTY.md "$kok/usr/share/doc/fatihx/THIRD-PARTY.md"
install -Dm644 dist/LISANSLAR.html "$kok/usr/share/doc/fatihx/LISANSLAR.html"
cat > "$kok/usr/share/doc/fatihx/copyright" <<'C'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: FatihX
Source: https://github.com/Vanti-png/FatihX

Files: *
Copyright: 2026 Vanti-png
License: GPL-3+
 Lisansın tam metni: /usr/share/common-licenses/GPL-3
C
mkdir "$kok/DEBIAN"
# Asıl program hiçbir kitaplığa bağlı değildir; GIF penceresi WebKitGTK kuruluysa açılır.
cat > "$kok/DEBIAN/control" <<C
Package: fatihx
Version: $surum
Architecture: amd64
Maintainer: Vanti-png <80254664+Vanti-png@users.noreply.github.com>
Installed-Size: $(du -sk "$kok" | cut -f1)
Depends: zenity | kdialog, curl | wget, ca-certificates, fonts-noto-color-emoji, fonts-noto-core | fonts-open-sans | fonts-dejavu-core
Recommends: libwebkit2gtk-4.1-0, xcompmgr, xdg-utils, pulseaudio-utils | pipewire-bin | alsa-utils
Suggests: onboard, gnome-screenshot
Section: education
Priority: optional
Homepage: https://github.com/Vanti-png/FatihX
Description: Akıllı tahtalar için ekran kalemi
 Açık olan her şeyin üstüne çizer; şekil, yazı, GIF, sticker ve görsel ekler.
 Tahta zeminleri, perde, spot ışığı, sayaç ve PDF çıktısı içerir.
C
mkdir -p dist
dpkg-deb --root-owner-group -Zxz --build "$kok" "dist/fatihx_${surum}_amd64.deb"
