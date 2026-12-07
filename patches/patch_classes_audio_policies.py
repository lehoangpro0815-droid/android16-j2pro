#!/usr/bin/env python3
import zipfile
import hashlib
import zlib
import struct
import shutil
import os

def patch():
    src_jar = "/mnt/storage/android16/services_patched.jar"
    bak_jar = "/mnt/storage/android16/services_patched.jar.bak_run49"
    if not os.path.exists(bak_jar):
        shutil.copyfile(src_jar, bak_jar)
        print(f"Backed up {src_jar} -> {bak_jar}")

    with zipfile.ZipFile(src_jar, "r") as zin:
        entries = {}
        for item in zin.infolist():
            entries[item.filename] = zin.read(item.filename)

    dex = bytearray(entries["classes.dex"])

    # 1. registerPolicyMixes at 0x3ee8d0 (16 bytes) -> return 0 (AudioSystem.SUCCESS)
    off1 = 0x3ee8d0
    patch1 = bytes.fromhex("12000f00" + "0f00" * 6)
    assert len(patch1) == 16
    dex[off1:off1+16] = patch1
    print("Patched AudioSystemAdapter.registerPolicyMixes -> return 0")

    # 2. updateMixingRules at 0x3eeb34 (16 bytes) -> return 0
    off2 = 0x3eeb34
    patch2 = bytes.fromhex("12000f00" + "0f00" * 6)
    assert len(patch2) == 16
    dex[off2:off2+16] = patch2
    print("Patched AudioSystemAdapter.updateMixingRules -> return 0")

    # 3. getRegisteredPolicyMixes at 0x3eebec (78 bytes) -> return new ArrayList()
    off3 = 0x3eebec
    patch3 = bytes.fromhex("22008227701099fa00001100" + "1100" * 33)
    assert len(patch3) == 78
    dex[off3:off3+78] = patch3
    print("Patched AudioSystemAdapter.getRegisteredPolicyMixes -> return new ArrayList()")

    # Recompute SHA1 (offset 12..32)
    sha1 = hashlib.sha1(dex[32:]).digest()
    dex[12:32] = sha1

    # Recompute Adler32 (offset 8..12)
    adler = zlib.adler32(dex[12:]) & 0xffffffff
    struct.pack_into("<I", dex, 8, adler)
    print(f"Recomputed classes.dex checksums: SHA1={sha1.hex()}, Adler32={hex(adler)}")

    entries["classes.dex"] = bytes(dex)

    # Write out patched jar
    tmp_jar = "/mnt/storage/android16/services_patched.jar.tmp"
    with zipfile.ZipFile(tmp_jar, "w", compression=zipfile.ZIP_DEFLATED) as zout:
        for fname, data in entries.items():
            zout.writestr(fname, data)

    os.replace(tmp_jar, src_jar)
    print(f"Updated {src_jar} successfully! New size: {os.path.getsize(src_jar)}")
    return True

if __name__ == "__main__":
    patch()
