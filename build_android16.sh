#!/bin/bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "=== Building Android 16 Bootloader & Ramdisk for MSM8917 ==="

echo "[1/2] Compiling android16_boot (aarch64-unknown-linux-musl)..."
cargo build --bin android16_boot --target aarch64-unknown-linux-musl --release

echo "[2/2] Packing ramdisk and boot.img..."
python3 tools/build_android16_boot.py "$@"

echo "=== Build Finished ==="
