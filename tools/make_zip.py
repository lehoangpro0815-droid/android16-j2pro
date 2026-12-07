#!/usr/bin/env python3
import os
import zipfile

UPDATE_BINARY_SCRIPT = """#!/sbin/sh
# Rikka OS TWRP Installer

O3=$2
ZIPFILE=$3

ui_print() {
    if [ -n "$O3" ] && [ -e "/proc/self/fd/$O3" ]; then
        echo "ui_print $1" > "/proc/self/fd/$O3"
        echo "ui_print" > "/proc/self/fd/$O3"
    else
        echo "$1"
    fi
}

ui_print " "
ui_print "=========================================="
ui_print "       🌸 Installing Rikka OS 🌸         "
ui_print "     Target: Samsung J2 Pro (j2y18lte)    "
ui_print "      Android 16 GSI + Rust init           "
ui_print "=========================================="
ui_print " "

BOOT_PART=""
for p in /dev/block/bootdevice/by-name/boot /dev/block/platform/soc/7824900.sdhci/by-name/boot /dev/block/by-name/boot; do
    if [ -e "$p" ]; then
        BOOT_PART="$p"
        break
    fi
done

if [ -z "$BOOT_PART" ]; then
    ui_print "[-] ERROR: Boot partition not found!"
    exit 1
fi

ui_print "[+] Wiping cache and dalvik..."
mke2fs -t ext4 -b 4096 /dev/block/bootdevice/by-name/cache 2>/dev/null || true
rm -rf /cache/* /data/dalvik-cache 2>/dev/null || true

ui_print "[+] Found boot partition: $BOOT_PART"
ui_print "[+] Extracting Rikka OS boot.img..."

unzip -o -q "$ZIPFILE" "boot.img" -d /tmp
if [ ! -f /tmp/boot.img ]; then
    ui_print "[-] ERROR: Failed to extract boot.img from zip!"
    exit 1
fi

ui_print "[+] Writing boot.img to $BOOT_PART..."
dd if=/tmp/boot.img of="$BOOT_PART"
rm -f /tmp/boot.img

ui_print "[+] Syncing filesystems..."
sync

ui_print " "
ui_print "=========================================="
ui_print "  🌸 Boot image flashed successfully! 🌸  "
ui_print "  Now flash the GSI zip, then reboot.     "
ui_print "=========================================="
ui_print " "
exit 0
"""

def make_zip(boot_img_path, out_zip_path):
    if not os.path.exists(boot_img_path):
        print(f"Error: {boot_img_path} does not exist.")
        exit(1)

    os.makedirs(os.path.dirname(out_zip_path) or ".", exist_ok=True)
    with zipfile.ZipFile(out_zip_path, "w", compression=zipfile.ZIP_DEFLATED) as z:
        # Add boot.img
        z.write(boot_img_path, arcname="boot.img")

        # Add META-INF/com/google/android/update-binary
        bin_info = zipfile.ZipInfo("META-INF/com/google/android/update-binary")
        bin_info.external_attr = 0o755 << 16 # executable permissions
        bin_info.create_system = 3 # Unix
        z.writestr(bin_info, UPDATE_BINARY_SCRIPT.replace("\r\n", "\n"))

        # Add dummy updater-script for compatibility
        z.writestr("META-INF/com/google/android/updater-script", "# Dummy updater-script\n")

    size_mb = os.path.getsize(out_zip_path) / (1024 * 1024)
    print(f"Created TWRP Flashable ZIP: {out_zip_path} ({size_mb:.2f} MB)")

def main():
    make_zip("build/boot.img", "build/rikka-os-j2y18lte.zip")

if __name__ == "__main__":
    main()
