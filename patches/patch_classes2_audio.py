#!/usr/bin/env python3
import zipfile
import hashlib
import zlib
import struct
import shutil
import os

def patch_services():
    src_jar = "/mnt/storage/android16/services_patched.jar"
    bak_jar = "/mnt/storage/android16/services_patched.jar.bak_run48"
    if not os.path.exists(bak_jar):
        shutil.copyfile(src_jar, bak_jar)
        print(f"Backed up {src_jar} -> {bak_jar}")

    with zipfile.ZipFile(src_jar, "r") as zin:
        entries = {}
        for item in zin.infolist():
            entries[item.filename] = zin.read(item.filename)

    dex = bytearray(entries["classes2.dex"])
    
    # Check ExternalCaptureStateTracker.run at 0x4b7ba0
    off = 0x4b7ba0
    expected = bytes.fromhex("5410bd446e104ff7000070101cc5010028f8")
    actual = bytes(dex[off:off+18])
    if actual != expected:
        print(f"Error: expected {expected.hex()}, found {actual.hex()}")
        if actual == bytes.fromhex("0e000e000e000e000e000e000e000e000e00"):
            print("Already patched!")
        else:
            return False
    else:
        # Patch with 9 x return-void (0x0e 0x00)
        replacement = bytes.fromhex("0e000e000e000e000e000e000e000e000e00")
        dex[off:off+18] = replacement
        print("Successfully replaced ExternalCaptureStateTracker.run with return-void instructions.")

        # Recompute SHA1 (offset 12..32)
        sha1 = hashlib.sha1(dex[32:]).digest()
        dex[12:32] = sha1

        # Recompute Adler32 (offset 8..12)
        adler = zlib.adler32(dex[12:]) & 0xffffffff
        struct.pack_into("<I", dex, 8, adler)
        print(f"Recomputed checksums: SHA1={sha1.hex()}, Adler32={hex(adler)}")

    entries["classes2.dex"] = bytes(dex)

    # Write out patched jar
    tmp_jar = "/mnt/storage/android16/services_patched.jar.tmp"
    with zipfile.ZipFile(tmp_jar, "w", compression=zipfile.ZIP_DEFLATED) as zout:
        for fname, data in entries.items():
            zout.writestr(fname, data)

    os.replace(tmp_jar, src_jar)
    print(f"Updated {src_jar} successfully! New size: {os.path.getsize(src_jar)}")
    return True

if __name__ == "__main__":
    patch_services()
