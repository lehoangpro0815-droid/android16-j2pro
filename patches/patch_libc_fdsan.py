#!/usr/bin/env python3
"""
Bionic libc.so FDSAN patcher for Android 16 (Baklava) GSI on legacy kernels / HALs.
Disables FDSAN aborts that crash SystemUI, Settings, and other system services on closed FDs.
"""
import sys
import os
import shutil

def patch_libc(file_path):
    if not os.path.exists(file_path):
        print(f"[-] File not found: {file_path}")
        return False

    bak = file_path + ".bak"
    if not os.path.exists(bak):
        shutil.copyfile(file_path, bak)
        print(f"[+] Backup created: {bak}")

    data = bytearray(open(file_path, "rb").read())
    # Offsets in Android 16 ARM64 Bionic libc.so:
    # 1. __libc_init_fdsan (0x82d498) -> ret
    # 2. fdsan_error (0x82da78) -> ret
    # 3. android_fdsan_set_error_level (0x82e0f0) -> ret
    offsets = [0x82d498, 0x82da78, 0x82e0f0]
    ret_instruction = b"\xc0\x03\x5f\xd6" # ret

    for off in offsets:
        if len(data) > off + 4:
            data[off:off+4] = ret_instruction
            print(f"[+] Patched FDSAN entry at 0x{off:x} -> ret")

    open(file_path, "wb").write(data)
    print(f"[+] Successfully patched FDSAN out of {file_path}")
    return True

if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else "libc.so"
    patch_libc(target)
