#!/bin/sh
# SPDX-License-Identifier: MIT
#
# Fetches what building cvi-still and the LicheeRV Nano image needs into
# ~/.cache/tailvision-lichee (or $LICHEE_CACHE):
#
#   host-tools/   SOPHGO's riscv64 musl cross compiler (sparse clone, ~0.8 GB)
#   sdk/          the middleware and kernel headers of Sipeed's SDK (sparse clone)
#   image/        Sipeed's official image ($LICHEE_RELEASE)
#   sysroot/lib/  the board's shared libraries, taken out of that image
#
# Needs git, curl, xz and debugfs (e2fsprogs). Safe to run again: whatever is
# already there is kept.
set -eu

cache="${LICHEE_CACHE:-$HOME/.cache/tailvision-lichee}"
release="${LICHEE_RELEASE:-20261109}"
image_name="${LICHEE_IMAGE:-2026-11-09-10-23-a4d862}"
mkdir -p "$cache"

if [ ! -x "$cache/host-tools/gcc/riscv64-linux-musl-x86_64/bin/riscv64-unknown-linux-musl-gcc" ]; then
    echo ">> cross compiler (sophgo/host-tools)"
    rm -rf "$cache/host-tools"
    git clone --filter=blob:none --sparse --depth 1 https://github.com/sophgo/host-tools.git "$cache/host-tools"
    git -C "$cache/host-tools" sparse-checkout set gcc/riscv64-linux-musl-x86_64
fi

if [ ! -d "$cache/sdk/middleware/v2/include" ]; then
    echo ">> SDK headers (sipeed/LicheeRV-Nano-Build)"
    rm -rf "$cache/sdk"
    git clone --filter=blob:none --sparse --depth 1 https://github.com/sipeed/LicheeRV-Nano-Build.git "$cache/sdk"
    git -C "$cache/sdk" sparse-checkout set --no-cone /middleware/v2/include/ /osdrv/interdrv/v2/include/
fi

img="$cache/image/$image_name.img"
if [ ! -f "$img" ]; then
    echo ">> Sipeed image $release"
    mkdir -p "$cache/image"
    xz_file="$cache/image/$image_name.tar.xz"
    [ -f "$xz_file" ] || curl -L --progress-bar -o "$xz_file" \
        "https://github.com/sipeed/LicheeRV-Nano-Build/releases/download/$release/$image_name.tar.xz"
    tar xJf "$xz_file" -C "$cache/image"
    [ -f "$img" ] || { echo "no $img in the archive" >&2; exit 1; }
fi

if [ ! -f "$cache/sysroot/lib/libisp.so" ]; then
    echo ">> board libraries from the image"
    start=$(sfdisk -d "$img" | awk -F'[=,]' '/img2 :/ { gsub(/ /, "", $2); print $2 }')
    mkdir -p "$cache/sysroot"
    rm -rf "$cache/sysroot/lib"
    debugfs -R "rdump /mnt/system/usr/lib $cache/sysroot" "$img?offset=$((start * 512))" 2>/dev/null
    [ -f "$cache/sysroot/lib/libisp.so" ] || { echo "board libraries not found in the image" >&2; exit 1; }
fi

echo "ready: $cache"
