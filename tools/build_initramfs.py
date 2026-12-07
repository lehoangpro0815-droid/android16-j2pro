#!/usr/bin/env python3
import gzip
import os

def pad4(n):
    rem = n % 4
    return (4 - rem) if rem != 0 else 0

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
            f"{0:08X}" # uid
            f"{0:08X}" # gid
            f"{1:08X}" # nlink
            f"{0:08X}" # mtime
            f"{filesize:08X}"
            f"{0:08X}" # devmajor
            f"{0:08X}" # devminor
            f"{rdevmajor:08X}"
            f"{rdevminor:08X}"
            f"{namesize:08X}"
            f"{0:08X}" # check
        )
        self.ino += 1
        assert len(header_str) == 110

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

def main():
    binary_path = "target/armv7-unknown-linux-musleabi/release/rikka-os"
    out_path = "build/initramfs.cpio.gz"
    orig_ramdisk_path = "vendor/ramdisk.cpio.gz"

    if not os.path.exists(binary_path):
        print(f"Error: {binary_path} not found.")
        exit(1)

    with open(binary_path, "rb") as f:
        init_binary = f.read()

    cpio = CpioWriter()

    # Read original ramdisk entries
    with gzip.open(orig_ramdisk_path, "rb") as f:
        orig_data = f.read()

    pos = 0
    preserved = 0
    while pos < len(orig_data) - 110:
        if orig_data[pos:pos+6] != b"070701":
            break
        mode = int(orig_data[pos+14:pos+22].decode("ascii"), 16)
        namesize = int(orig_data[pos+94:pos+102].decode("ascii"), 16)
        filesize = int(orig_data[pos+54:pos+62].decode("ascii"), 16)
        rdevmaj = int(orig_data[pos+78:pos+86].decode("ascii"), 16)
        rdevmin = int(orig_data[pos+86:pos+94].decode("ascii"), 16)
        name = orig_data[pos+110:pos+110+namesize-1].decode("utf-8", errors="ignore")

        header_end = pos + 110 + namesize + pad4(110 + namesize)
        content = orig_data[header_end:header_end+filesize]
        pos = header_end + filesize + pad4(filesize)

        if name == "TRAILER!!!":
            break

        # Skip original init (we replace it with our Rust binary)
        if name == "init":
            continue

        # Keep important files (default.prop, contexts, directories)
        cpio.add_entry(name, mode, content, rdevmaj, rdevmin)
        preserved += 1

    # Add our compiled Rust binary as /init
    cpio.add_entry("init", 0o100755, init_binary)

    # Static character device nodes (S_IFCHR = 0o020000)
    CHR_MODE_600 = 0o020600
    CHR_MODE_666 = 0o020666
    CHR_MODE_660 = 0o020660
    DIR_MODE = 0o040755

    cpio.add_entry("dev", DIR_MODE)
    cpio.add_entry("dev/console", CHR_MODE_600, b"", 5, 1)
    cpio.add_entry("dev/null", CHR_MODE_666, b"", 1, 3)
    cpio.add_entry("dev/zero", CHR_MODE_666, b"", 1, 5)
    cpio.add_entry("dev/kmsg", CHR_MODE_600, b"", 1, 11)
    cpio.add_entry("dev/fb0", CHR_MODE_660, b"", 29, 0)
    cpio.add_entry("dev/graphics", DIR_MODE)
    cpio.add_entry("dev/graphics/fb0", CHR_MODE_660, b"", 29, 0)
    cpio.add_entry("dev/input", DIR_MODE)
    for i in range(10):
        cpio.add_entry(f"dev/input/event{i}", CHR_MODE_660, b"", 13, 64 + i)

    # ION, GPU, Camera nodes
    cpio.add_entry("dev/ion", CHR_MODE_666, b"", 10, 95)
    cpio.add_entry("dev/kgsl-3d0", CHR_MODE_666, b"", 241, 0)
    cpio.add_entry("dev/media0", CHR_MODE_660, b"", 250, 0)
    cpio.add_entry("dev/video0", CHR_MODE_660, b"", 81, 2)
    cpio.add_entry("dev/video32", CHR_MODE_660, b"", 81, 0)
    cpio.add_entry("dev/video33", CHR_MODE_660, b"", 81, 1)
    for i in range(15):
        cpio.add_entry(f"dev/v4l-subdev{i}", CHR_MODE_660, b"", 81, 3 + i)

    # Pmsg, Binder, System dir
    cpio.add_entry("dev/pmsg0", CHR_MODE_666, b"", 252, 0)
    cpio.add_entry("dev/binder", CHR_MODE_666, b"", 10, 58)
    cpio.add_entry("dev/hwbinder", CHR_MODE_666, b"", 10, 57)
    cpio.add_entry("dev/vndbinder", CHR_MODE_666, b"", 10, 56)
    # Directories for partitions, mounts and sockets
    cpio.add_entry("system", DIR_MODE)
    cpio.add_entry("vendor", DIR_MODE)
    cpio.add_entry("bin", DIR_MODE)
    cpio.add_entry("lib", DIR_MODE)
    cpio.add_entry("lib/firmware", DIR_MODE)
    cpio.add_entry("etc", DIR_MODE)
    cpio.add_entry("etc/firmware", DIR_MODE)
    cpio.add_entry("vendor/firmware", DIR_MODE)
    cpio.add_entry("firmware", 0o040771)
    cpio.add_entry("firmware-modem", 0o040771)
    cpio.add_entry("dsp", 0o040771)
    cpio.add_entry("persist", 0o040771)
    cpio.add_entry("tmp", 0o040777)
    cpio.add_entry("data", 0o040777)
    cpio.add_entry("data/misc", 0o040777)
    cpio.add_entry("data/misc/camera", 0o040777)
    cpio.add_entry("data/vendor", 0o040777)
    cpio.add_entry("data/vendor/camera", 0o040777)
    cpio.add_entry("data/photos", 0o040777)
    cpio.add_entry("dev/block", DIR_MODE)
    cpio.add_entry("dev/block/bootdevice", DIR_MODE)
    cpio.add_entry("dev/block/bootdevice/by-name", DIR_MODE)
    cpio.add_entry("dev/block/by-name", DIR_MODE)

    # Embed Critical Adreno GPU & Camera Post-Processor Firmware
    for fw_name in ["a300_pm4.fw", "a300_pfp.fw", "cpp_firmware_v1_5_0.fw"]:
        fw_path = f"vendor/firmware/{fw_name}"
        if os.path.exists(fw_path):
            with open(fw_path, "rb") as f:
                fw_data = f.read()
            cpio.add_entry(f"lib/firmware/{fw_name}", 0o100644, fw_data)
            cpio.add_entry(f"etc/firmware/{fw_name}", 0o100644, fw_data)
            cpio.add_entry(f"vendor/firmware/{fw_name}", 0o100644, fw_data)

    # Embed Rikka OS Camera Bridge
    if os.path.exists("tools/cam_bridge"):
        with open("tools/cam_bridge", "rb") as f:
            bridge_bytes = f.read()
        cpio.add_entry("bin/cam_bridge", 0o100755, bridge_bytes)

    # Embed ADB daemon and authorized host keys
    cpio.add_entry("sbin", DIR_MODE)
    cpio.add_entry("data/misc/adb", 0o040700)
    pubkey_path = os.path.expanduser("~/.android/adbkey.pub")
    if os.path.exists(pubkey_path):
        with open(pubkey_path, "rb") as f:
            pubkey_data = f.read()
        cpio.add_entry("data/misc/adb/adb_keys", 0o100600, pubkey_data)

    prop_bytes = b"ro.secure=0\nro.debuggable=1\nro.adb.secure=0\npersist.sys.usb.config=adb\n"
    cpio.add_entry("default.prop", 0o100644, prop_bytes)
    cpio.add_entry("prop.default", 0o100644, prop_bytes)

    if os.path.exists("tools/adbd"):
        with open("tools/adbd", "rb") as f:
            adbd_bytes = f.read()
        cpio.add_entry("bin/adbd", 0o100755, adbd_bytes)
        cpio.add_entry("sbin/adbd", 0o100755, adbd_bytes)

    # Embed Patched Qualcomm Camera HAL
    if os.path.exists("tools/camera.msm8937.patched.so"):
        with open("tools/camera.msm8937.patched.so", "rb") as f:
            hal_bytes = f.read()
        cpio.add_entry("lib/camera.msm8937.patched.so", 0o100644, hal_bytes)
        cpio.add_entry("etc/camera.msm8937.so", 0o100644, hal_bytes)
        cpio.add_entry("tmp/camera.msm8937.so", 0o100644, hal_bytes)
        cpio.add_entry("vendor/lib", DIR_MODE)
        cpio.add_entry("vendor/lib/hw", DIR_MODE)
        cpio.add_entry("vendor/lib/hw/camera.msm8937.so", 0o100644, hal_bytes)

    raw_cpio = cpio.finalize()
    compressed = gzip.compress(raw_cpio, compresslevel=9)

    os.makedirs("build", exist_ok=True)
    with open(out_path, "wb") as f:
        f.write(compressed)

    print(f"Built {out_path} (preserved {preserved} files, total size {len(compressed)} bytes)")

if __name__ == "__main__":
    main()
