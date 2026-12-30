#!/usr/bin/env bash
# Compila la página en ./sitio. Los datos se preparan aparte con el programa `datos`.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p sitio
cargo build --lib --profile web --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir sitio target/wasm32-unknown-unknown/web/guia_tft.wasm
wasm-opt -O3 --strip-debug --strip-producers sitio/guia_tft_bg.wasm -o sitio/guia_tft_bg.wasm
cp web/index.html web/icono.svg sitio/
ls -l sitio
