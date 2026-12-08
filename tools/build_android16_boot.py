#!/usr/bin/env python3
import gzip
import hashlib
import os
import struct

def pad4(n):
    rem = n % 4
    return (4 - rem) if rem != 0 else 0

def pad(data, page_size=2048):
    rem = len(data) % page_size
    return data + (b"\x00" * (page_size - rem) if rem else b"")

class CpioWriter:
    def __init__(self):
        self.data = bytearray()
        self.ino = 1

    def add_entry(self, name, mode, file_data=b"", rdevmajor=0, rdevminor=0):
        clean_name = name.lstrip("/")
        name_bytes = clean_name.encode("utf-8") + b"\x00"
        namesize = len(name_bytes)
        filesize = len(file_data)

        header_str = (
            f"070701"
            f"{self.ino:08X}"
            f"{mode:08X}"
            f"{0:08X}"
            f"{0:08X}"
            f"{1:08X}"
            f"{0:08X}"
            f"{filesize:08X}"
            f"{0:08X}"
            f"{0:08X}"
            f"{rdevmajor:08X}"
            f"{rdevminor:08X}"
            f"{namesize:08X}"
            f"{0:08X}"
        )
        self.ino += 1

        self.data.extend(header_str.encode("ascii"))
        self.data.extend(name_bytes)
        self.data.extend(b"\x00" * pad4(110 + namesize))

        if filesize > 0:
            self.data.extend(file_data)
            self.data.extend(b"\x00" * pad4(filesize))

    def finalize(self):
        self.add_entry("TRAILER!!!", 0, b"")
        rem = len(self.data) % 512
        if rem != 0:
            self.data.extend(b"\x00" * (512 - rem))
        return bytes(self.data)

def pack_boot(kernel_path, ramdisk_path, dtb_path, out_path, kernel_addr=0x80008000):
    page_size = 2048
    ramdisk_addr = 0x82000000
    second_size = 0
    second_addr = 0x80f00000
    tags_addr = 0x81e00000
    os_version = 0x20000196  # Android 16.0.0, 2025-06
    board_name = b"\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"
    cmdline = "console=null androidboot.hardware=qcom msm_rtb.filter=0x237 ehci-hcd.park=3 androidboot.bootdevice=7824900.sdhci lpm_levels.sleep_disabled=1 androidboot.selinux=permissive loop.max_part=7 zswap.enabled=0 buildvariant=userdebug panic=0 rdinit=/init printk.devkmsg=on log_buf_len=4M audit=0 initcall_debug hung_task_panic=1 softlockup_panic=1 hung_task_timeout_secs=30"


    with open(kernel_path, "rb") as f:
        kernel = f.read()
    with open(ramdisk_path, "rb") as f:
        ramdisk = f.read()
    with open(dtb_path, "rb") as f:
        dtb = f.read()

    dt_size = len(dtb)

    sha = hashlib.sha1()
    sha.update(kernel)
    sha.update(struct.pack("<I", len(kernel)))
    sha.update(ramdisk)
    sha.update(struct.pack("<I", len(ramdisk)))
    if dt_size > 0:
        sha.update(dtb)
        sha.update(struct.pack("<I", dt_size))
    id_digest = sha.digest()

    header = bytearray(page_size)
    header[0:8] = b"ANDROID!"
    struct.pack_into(
        "<10I",
        header,
        8,
        len(kernel),
        kernel_addr,
        len(ramdisk),
        ramdisk_addr,
        second_size,
        second_addr,
        tags_addr,
        page_size,
        dt_size,
        os_version,
    )
    header[48:64] = board_name
    header[64 : 64 + len(cmdline)] = cmdline.encode("latin1")
    header[576 : 576 + len(id_digest)] = id_digest

    os.makedirs(os.path.dirname(out_path) or ".", exist_ok=True)
    with open(out_path, "wb") as f:
        f.write(header)
        f.write(pad(kernel, page_size))
        f.write(pad(ramdisk, page_size))
        f.write(dtb)
        f.write(b"SEANDROIDENFORCE")

    print(f"Generated {out_path} ({os.path.getsize(out_path)} bytes)")

def main():
    import argparse
    parser = argparse.ArgumentParser(description="Pack Android 16 Boot Image for MSM8917 (J2 Pro)")
    parser.add_argument("--kernel", default="/mnt/storage/android16/Image64.gz" if os.path.exists("/mnt/storage/android16/Image64.gz") else "vendor/kernel", help="Path to 64-bit kernel (Image64.gz)")
    parser.add_argument("--dtb", default="vendor/dtb.img", help="Path to dtb.img")
    parser.add_argument("--init", default="target/aarch64-unknown-linux-musl/release/android16_boot", help="Path to compiled init binary")
    parser.add_argument("--ramdisk-out", default="build/boot_ramdisk.cpio.gz", help="Path to output ramdisk")
    parser.add_argument("--boot-out", default="build/boot.img", help="Path to output boot.img")
    args = parser.parse_args()

    init_bin = args.init
    ramdisk_out = args.ramdisk_out
    boot_out = args.boot_out

    if not os.path.exists(init_bin):
        print(f"Error: init binary not found at {init_bin}. Run `cargo build --bin android16_boot --target aarch64-unknown-linux-musl --release` first.")
        return

    with open(init_bin, "rb") as f:
        init_data = f.read()

    cpio = CpioWriter()
    cpio.add_entry("dev", 0o040755)
    cpio.add_entry("dev/null", 0o020666, b"", rdevmajor=1, rdevminor=3)
    cpio.add_entry("dev/console", 0o020600, b"", rdevmajor=5, rdevminor=1)
    cpio.add_entry("dev/kmsg", 0o020600, b"", rdevmajor=1, rdevminor=11)
    cpio.add_entry("proc", 0o040755)
    cpio.add_entry("sys", 0o040755)
    cpio.add_entry("system_root", 0o040755)
    cpio.add_entry("system", 0o040755)
    cpio.add_entry("data", 0o040771)
    cpio.add_entry("bin", 0o040755)
    cpio.add_entry("sbin", 0o040755)
    cpio.add_entry("etc", 0o040755)
    cpio.add_entry("bootstrap-apex", 0o040755)
    cpio.add_entry("apex", 0o040755)
    cpio.add_entry("linkerconfig", 0o040755)
    cpio.add_entry("vendor", 0o040755)
    cpio.add_entry("odm", 0o040755)
    cpio.add_entry("product", 0o040755)
    cpio.add_entry("system_ext", 0o040755)
    cpio.add_entry("mnt", 0o040755)
    cpio.add_entry("metadata", 0o040755)
    cpio.add_entry("second_stage_resources", 0o040755)
    cpio.add_entry("data/misc", 0o040777)
    cpio.add_entry("data/misc/adb", 0o040700)

    # Add adb key if present on build host
    pubkey = os.path.expanduser("~/.android/adbkey.pub")
    if os.path.exists(pubkey):
        with open(pubkey, "rb") as f:
            cpio.add_entry("data/misc/adb/adb_keys", 0o100600, f.read())

    # Add init
    cpio.add_entry("init", 0o100755, init_data)

    # Add adbd & sh if available
    if os.path.exists("tools/adbd"):
        with open("tools/adbd", "rb") as f:
            adbd_data = f.read()
        cpio.add_entry("bin/adbd", 0o100755, adbd_data)
        cpio.add_entry("sbin/adbd", 0o100755, adbd_data)

    if os.path.exists("tools/sh"):
        with open("tools/sh", "rb") as f:
            sh_data = f.read()
        cpio.add_entry("bin/sh", 0o100755, sh_data)
        cpio.add_entry("sbin/sh", 0o100755, sh_data)

    true_bin = "target/aarch64-unknown-linux-musl/release/true_bin"
    if os.path.exists(true_bin):
        with open(true_bin, "rb") as f:
            true_data = f.read()
        cpio.add_entry("bin/true_bin", 0o100755, true_data)

    raw_cpio = cpio.finalize()
    os.makedirs(os.path.dirname(ramdisk_out) or ".", exist_ok=True)
    with gzip.open(ramdisk_out, "wb", compresslevel=9) as f:
        f.write(raw_cpio)

    print(f"Packed {ramdisk_out} ({len(raw_cpio)} uncompressed -> {os.path.getsize(ramdisk_out)} compressed)")

    if os.path.exists(args.kernel) and os.path.exists(args.dtb):
        pack_boot(args.kernel, ramdisk_out, args.dtb, boot_out, kernel_addr=0x80008000)
    else:
        print(f"Note: kernel ({args.kernel}) or dtb ({args.dtb}) not found, ramdisk generated at {ramdisk_out}")

if __name__ == "__main__":
    main()

