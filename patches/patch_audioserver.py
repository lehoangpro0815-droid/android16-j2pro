#!/usr/bin/env python3
"""
Audioserver patcher for Android 16 (Baklava) GSI with legacy Audio HAL.
Bypasses NULL pointer dereference in AudioFlinger::getAudioPolicyConfig.
"""
import sys
import os
import shutil

def patch_as(file_path):
    if not os.path.exists(file_path):
        print(f"[-] File not found: {file_path}")
        return False

    bak = file_path + ".bak"
    if not os.path.exists(bak):
        shutil.copyfile(file_path, bak)
        print(f"[+] Backup created: {bak}")

    data = bytearray(open(file_path, "rb").read())
    off = 0xc6a3c
    if len(data) > off + 8:
        # mov w0, #-22 (0xa0028012); ret (0xd65f03c0)
        data[off:off+8] = b"\x12\x80\x02\xa0\xc0\x03\x5f\xd6"
        open(file_path, "wb").write(data)
        print(f"[+] Patched AudioFlinger::getAudioPolicyConfig at 0x{off:x} -> return -EINVAL")
        return True
    else:
        print("[-] Target file too small for offset.")
        return False

if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else "audioserver"
    patch_as(target)
