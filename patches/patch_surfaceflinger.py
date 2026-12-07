#!/usr/bin/env python3
"""
SurfaceFlinger patcher for Android 16 (Baklava) GSI on MSM8917 / Adreno 308 / SwiftShader.
Bypasses Ganesh/Skia texture creation asserts, display init asserts, and disables shader cache crashes.
"""
import sys
import os
import shutil

def patch_sf(file_path):
    if not os.path.exists(file_path):
        print(f"[-] File not found: {file_path}")
        return False

    bak = file_path + ".bak"
    if not os.path.exists(bak):
        shutil.copyfile(file_path, bak)
        print(f"[+] Backup created: {bak}")

    data = bytearray(open(file_path, "rb").read())
    patches_applied = 0

    # 1. getMaxTextureSize (0x4ed3cc) -> mov w0, #4096; ret
    off = 0x4ed3cc
    if len(data) > off + 8:
        data[off:off+8] = b"\x00\x00\x82\x52\xc0\x03\x5f\xd6"
        patches_applied += 1

    # 2. getMaxViewportDims (0x4ed3dc) -> mov w0, #4096; ret
    off = 0x4ed3dc
    if len(data) > off + 8:
        data[off:off+8] = b"\x00\x00\x82\x52\xc0\x03\x5f\xd6"
        patches_applied += 1

    # 3. ~SkiaGLRenderEngine (0x4f2a2c, 0x4f2abc) -> ret
    for off in [0x4f2a2c, 0x4f2abc]:
        if len(data) > off + 4:
            data[off:off+4] = b"\xc0\x03\x5f\xd6"
            patches_applied += 1

    # 4. isProtected & supportsProtectedContent -> return 0
    for off in [0x4ec6b4, 0x4ed3ec]:
        if len(data) > off + 8:
            data[off:off+8] = b"\xe0\x03\x1f\x2a\xc0\x03\x5f\xd6"
            patches_applied += 1

    # 5. chooseEglConfig cbnz (0x4f2194) -> nop
    off = 0x4f2194
    if len(data) > off + 4:
        data[off:off+4] = b"\x1f\x20\x03\xd5"
        patches_applied += 1

    # 6. init display asserts (0x45be14, 0x45be30, 0x45be4c) -> nop
    for off in [0x45be14, 0x45be30, 0x45be4c]:
        if len(data) > off + 4:
            data[off:off+4] = b"\x1f\x20\x03\xd5"
            patches_applied += 1

    # 7. primeCache (0x4ec7a8) -> nop
    off = 0x4ec7a8
    if len(data) > off + 4:
        data[off:off+4] = b"\x1f\x20\x03\xd5"
        patches_applied += 1

    # 8. primeShaderCache (0x2ed158) -> ret
    off = 0x2ed158
    if len(data) > off + 4:
        data[off:off+4] = b"\xc0\x03\x5f\xd6"
        patches_applied += 1

    # 9. output buffer gpu writeable assert tbz (0x3dfb54) -> nop
    off = 0x3dfb54
    if len(data) > off + 4:
        data[off:off+4] = b"\x1f\x20\x03\xd5"
        patches_applied += 1

    # 10. GaneshBackendTexture assert (0x24ab90) -> clean return
    off = 0x24ab90
    if len(data) > off + 12:
        # b.ne 0x24abbc, cbz w4, 0x24abbc, cbz w5, 0x24abbc
        data[off:off+12] = b"\x61\x01\x00\x54\x44\x01\x00\x34\x25\x01\x00\x34"
        patches_applied += 1

    open(file_path, "wb").write(data)
    print(f"[+] Successfully applied {patches_applied} patches to {file_path}")
    return True

if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else "surfaceflinger"
    patch_sf(target)
