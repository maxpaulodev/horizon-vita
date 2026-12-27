#!/usr/bin/env bash
# Builds HorizonVita.vpk. Needs a nightly Rust with rust-src and VitaSDK with vitaGL ($VITASDK set).
# Usage: ./build-vpk.sh [out.vpk]
set -euo pipefail
cd "$(dirname "$0")"
: "${VITASDK:?set VITASDK to your VitaSDK folder}"
export PATH="$VITASDK/bin:$PATH"
out="$(realpath -m "${1:-HorizonVita.vpk}")"
target="${CARGO_TARGET_DIR:-target}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
IFS=. read -r major minor patch <<< "$version"
vita_version="$(printf '%02d.%02d' "$major" "$((minor * 10 + patch))")"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

# The world that comes with the game.
cargo run --release -q -p horizon-vita-convert -- demo "$work/world.hvw"

cargo build --release -Z build-std=std,panic_abort --target armv7-sony-vita-newlibeabihf -p horizon-vita
cp "$target/armv7-sony-vita-newlibeabihf/release/horizon-vita.elf" "$work/game.elf"
arm-vita-eabi-strip -g "$work/game.elf"
vita-elf-create "$work/game.elf" "$work/game.velf"
# Not a safe self: vitaGL reads the shader compiler from ur0:, which some consoles keep from safe ones.
vita-make-fself -c "$work/game.velf" "$work/eboot.bin"
# ATTRIBUTE2: 109 MB more than a game usually gets.
vita-mksfoex -d ATTRIBUTE2=12 -s TITLE_ID=HRZN00001 -s APP_VER="$vita_version" -s VERSION="$vita_version" "Horizon Vita" "$work/param.sfo"
rm -f -- "$out"
vita-pack-vpk -s "$work/param.sfo" -b "$work/eboot.bin" \
  -a "$work/world.hvw=world.hvw" \
  -a sce_sys/icon0.png=sce_sys/icon0.png \
  -a sce_sys/livearea/contents/bg.png=sce_sys/livearea/contents/bg.png \
  -a sce_sys/livearea/contents/startup.png=sce_sys/livearea/contents/startup.png \
  -a sce_sys/livearea/contents/template.xml=sce_sys/livearea/contents/template.xml \
  "$out"
echo "$out"
