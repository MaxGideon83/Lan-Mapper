#!/usr/bin/env bash
set -euo pipefail

VERSION=${VERSION:-1.0.0}
PKG=lan-mapper
BIN=target/release/lan-mapper

if [ ! -f "$BIN" ]; then
    cargo build --release
fi

ARCH=$(uname -m)
case "$ARCH" in
    x86_64) ARCH=amd64 ;;
    aarch64) ARCH=arm64 ;;
    *) ARCH=$ARCH ;;
esac

STAGE=build/rpm
rm -rf "$STAGE"

mkdir -p "$STAGE/usr/bin"
mkdir -p "$STAGE/usr/share/applications"

cp "$BIN" "$STAGE/usr/bin/$PKG"
cp installer/linux/lan-mapper.desktop "$STAGE/usr/share/applications/$PKG.desktop"

fpm \
    -s dir \
    -t rpm \
    -n "$PKG" \
    -v "$VERSION" \
    -a "$ARCH" \
    --description "LAN network mapper and switch port finder" \
    --vendor "Your Company" \
    "$STAGE" \
    -p "${PKG}_${VERSION}_${ARCH}.rpm"
