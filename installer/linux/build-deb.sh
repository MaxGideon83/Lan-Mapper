#!/usr/bin/env bash
set -euo pipefail

VERSION=${VERSION:-1.0.0}
PKG=lan-mapper
BIN=target/release/lan-mapper

if [ ! -f "$BIN" ]; then
    cargo build --release
fi

ARCH=$(dpkg --print-architecture 2>/dev/null || uname -m)

WORK=build/deb
rm -rf "$WORK"

mkdir -p "$WORK/usr/bin"
mkdir -p "$WORK/usr/share/applications"
mkdir -p "$WORK/DEBIAN"

cp "$BIN" "$WORK/usr/bin/$PKG"
cp installer/linux/lan-mapper.desktop "$WORK/usr/share/applications/$PKG.desktop"

cat > "$WORK/DEBIAN/control" <<EOF
Package: $PKG
Version: $VERSION
Architecture: $ARCH
Maintainer: Your Company <you@example.com>
Section: utils
Priority: optional
Depends: libc6
Description: LAN network mapper
 Maps LAN devices and finds switch ports by IP, MAC or hostname.
EOF

dpkg-deb --build --root-owner-group "$WORK" "${PKG}_${VERSION}_${ARCH}.deb"
