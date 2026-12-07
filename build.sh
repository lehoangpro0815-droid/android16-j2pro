#!/bin/bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "========================================="
echo "   🌸 Building Rikka OS for SM-J250F 🌸   "
echo "========================================="

echo "[1/4] Compiling Rust binary (PID 1)..."
cargo build --release

echo "[2/4] Packing initramfs.cpio.gz..."
python3 tools/build_initramfs.py

echo "[3/4] Creating Samsung Android boot.img..."
python3 tools/pack_boot.py

echo "[4/4] Packaging TWRP flashable zip..."
python3 tools/make_zip.py

echo "========================================="
echo "  ✅ Build Complete!"
echo "  • Boot image: build/boot.img"
echo "  • TWRP Zip:   build/rikka-os-j2y18lte.zip"
echo "========================================="

if [ "$1" == "flash" ] || [ "$1" == "sideload" ]; then
    echo "[*] Sideloading via ADB..."
    adb sideload build/rikka-os-j2y18lte.zip
fi
