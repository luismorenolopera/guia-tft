#!/usr/bin/env bash
# Arma el AppImage: paquete/appimage.sh <binario> <salida>. Necesita `appimagetool` en el PATH.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dir="$(mktemp -d)"
trap 'rm -rf "$dir"' EXIT
install -Dm755 "$1" "$dir/usr/bin/guia-tft"
install -Dm644 "$here/guia-tft.png" "$dir/guia-tft.png"
install -Dm644 "$here/guia-tft.desktop" "$dir/guia-tft.desktop"
ln -s usr/bin/guia-tft "$dir/AppRun"
ARCH=x86_64 appimagetool --appimage-extract-and-run "$dir" "$2"
