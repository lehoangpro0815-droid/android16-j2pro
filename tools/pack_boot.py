#!/usr/bin/env python3
import hashlib
import os
import struct

def pad(data, page_size=2048):
    rem = len(data) % page_size
    return data + (b"\x00" * (page_size - rem) if rem else b"")

def pack_boot(kernel_path, ramdisk_path, dtb_path, out_path):
    page_size = 2048
    kernel_addr = 0x80008000
    ramdisk_addr = 0x82000000
    second_size = 0
    second_addr = 0x80f00000
    tags_addr = 0x81e00000
    os_version = 0x12000161
    board_name = b"SRPQH15A000KU\x00\x00\x00"
    cmdline = "console=null androidboot.hardware=qcom msm_rtb.filter=0x237 ehci-hcd.park=3 androidboot.bootdevice=7824900.sdhci lpm_levels.sleep_disabled=1 androidboot.selinux=permissive zswap.enabled=0 buildvariant=userdebug panic=0 rdinit=/init"

    with open(kernel_path, "rb") as f:
        kernel = f.read()
    with open(ramdisk_path, "rb") as f:
        ramdisk = f.read()
    with open(dtb_path, "rb") as f:
        dtb = f.read()

    dt_size = len(dtb)

    # Compute SHA1 id
    sha = hashlib.sha1()
    sha.update(kernel)
    sha.update(struct.pack("<I", len(kernel)))
    sha.update(ramdisk)
    sha.update(struct.pack("<I", len(ramdisk)))
    if second_size > 0:
        sha.update(b"")
        sha.update(struct.pack("<I", second_size))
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
        # Samsung trailer
        f.write(b"SEANDROIDENFORCE")

    total_size = os.path.getsize(out_path)
    print(f"Generated {out_path} ({total_size} bytes)")
    print(f"  Kernel:  {len(kernel)} bytes")
    print(f"  Ramdisk: {len(ramdisk)} bytes")
    print(f"  DTB:     {dt_size} bytes")

def main():
    pack_boot("vendor/kernel", "build/initramfs.cpio.gz", "vendor/dtb.img", "build/boot.img")

if __name__ == "__main__":
    main()
