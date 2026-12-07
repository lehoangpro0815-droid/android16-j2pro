#!/usr/bin/env python3
import subprocess
import tempfile
import sys
import shutil

def assemble_at(asm, base_vma):
    with tempfile.NamedTemporaryFile("w", suffix=".s") as s_file, tempfile.NamedTemporaryFile("r", suffix=".o") as o_file:
        full_asm = f".org 0x{base_vma:x}\n" + asm
        s_file.write(full_asm)
        s_file.flush()
        res = subprocess.run(["llvm-mc", "--triple=aarch64", "-filetype=obj", s_file.name, "-o", o_file.name], capture_output=True)
        if res.returncode != 0:
            print("Assembly error:", res.stderr.decode())
            sys.exit(1)
        res2 = subprocess.run(["llvm-objcopy", "-O", "binary", "--only-section=.text", o_file.name, o_file.name + ".bin"], capture_output=True)
        raw = open(o_file.name + ".bin", "rb").read()
        return raw[base_vma:]

# Load libui.so
shutil.copy("/mnt/storage/android16/libui_original.so", "/mnt/storage/android16/libui_patched.so")
data = bytearray(open("/mnt/storage/android16/libui_patched.so", "rb").read())

# 1. Patch GraphicBufferMapper constructor at 0x2f55c:
# 2f55c: tbz w0, #0, 0x2f5a4 -> replace with nop (1f 20 03 d5) so it falls through to w8=2 (Gralloc2Mapper)
data[0x2f55c:0x2f560] = bytes([0x1f, 0x20, 0x03, 0xd5])
print("[+] Patched GraphicBufferMapper constructor at 0x2f55c with NOP")

# 2. Patch Gralloc2Mapper::isLoaded at 0x42208:
# returns 1 (mov w0, #1; ret)
asm_is_loaded = """
    mov w0, #1
    ret
"""
bin_is_loaded = assemble_at(asm_is_loaded, 0x42208)
data[0x42208:0x42208+len(bin_is_loaded)] = bin_is_loaded
print(f"[+] Patched Gralloc2Mapper::isLoaded at 0x42208 ({len(bin_is_loaded)} bytes)")

# 3. Patch Gralloc2Mapper::createDescriptor at 0x422b4:
# Target malloc@plt is at 0x63ff0.
asm_create_desc = """
    stp x29, x30, [sp, #-32]!
    mov x29, sp
    stp x19, x20, [sp, #16]

    mov x19, x1
    mov x20, x2

    mov x0, #28
    bl 0x63ff0
    cbz x0, .Lalloc_fail

    mov w8, #0
    movk w8, #0x9487, lsl #16
    str w8, [x0, #0]

    ldr w8, [x19, #0]
    str w8, [x0, #4]

    ldr w8, [x19, #4]
    str w8, [x0, #8]

    ldr w8, [x19, #8]
    str w8, [x0, #12]

    ldr w8, [x19, #12]
    str w8, [x0, #16]

    ldr x8, [x19, #16]
    str x8, [x0, #20]

    str x0, [x20, #0]
    mov w8, #7
    str w8, [x20, #8]
    mov w8, #1
    strb w8, [x20, #12]

    mov w0, wzr
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #32
    ret

.Lalloc_fail:
    mov w0, #5
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #32
    ret
"""
bin_create_desc = assemble_at(asm_create_desc, 0x422b4)
data[0x422b4:0x422b4+len(bin_create_desc)] = bin_create_desc
print(f"[+] Patched Gralloc2Mapper::createDescriptor at 0x422b4 ({len(bin_create_desc)} bytes)")

# 4. Patch Gralloc2Mapper::importBuffer at 0x42434:
# Target native_handle_clone@plt is at 0x644e0.
asm_import_buf = """
    stp x29, x30, [sp, #-32]!
    mov x29, sp
    str x19, [sp, #16]

    mov x19, x2
    cbz x1, .Lnull_hnd

    mov x0, x1
    bl 0x644e0
    str x0, [x19]
    cbz x0, .Lclone_fail

    mov w0, wzr
    ldr x19, [sp, #16]
    ldp x29, x30, [sp], #32
    ret

.Lnull_hnd:
    str xzr, [x19]
    mov w0, wzr
    ldr x19, [sp, #16]
    ldp x29, x30, [sp], #32
    ret

.Lclone_fail:
    mov w0, #5
    ldr x19, [sp, #16]
    ldp x29, x30, [sp], #32
    ret
"""
bin_import_buf = assemble_at(asm_import_buf, 0x42434)
data[0x42434:0x42434+len(bin_import_buf)] = bin_import_buf
print(f"[+] Patched Gralloc2Mapper::importBuffer at 0x42434 ({len(bin_import_buf)} bytes)")

# 5. Patch Gralloc2Mapper::freeBuffer at 0x42530:
# Target native_handle_close@plt is at 0x64bb0.
# Target native_handle_delete@plt is at 0x647f0.
asm_free_buf = """
    stp x29, x30, [sp, #-32]!
    mov x29, sp
    str x19, [sp, #16]

    cbz x1, .Lfree_done
    mov x19, x1

    // Check if buffer->base at offset 64 is mapped (64-bit pointer)
    ldr x0, [x19, #64]
    lsr x8, x0, #32
    cbz x8, .Lskip_unmap

    // munmap(ptr, size)
    ldr w1, [x19, #52]
    mov x8, #215
    svc #0
    str xzr, [x19, #64]

.Lskip_unmap:
    mov x0, x19
    bl 0x64bb0
    mov x0, x19
    bl 0x647f0

.Lfree_done:
    mov w0, wzr
    ldr x19, [sp, #16]
    ldp x29, x30, [sp], #32
    ret
"""
bin_free_buf = assemble_at(asm_free_buf, 0x42530)
data[0x42530:0x42530+len(bin_free_buf)] = bin_free_buf
print(f"[+] Patched Gralloc2Mapper::freeBuffer at 0x42530 ({len(bin_free_buf)} bytes)")

# 6. Patch Gralloc2Mapper::validateBufferSize at 0x425e0:
asm_val_buf = """
    mov w0, wzr
    ret
"""
bin_val_buf = assemble_at(asm_val_buf, 0x425e0)
data[0x425e0:0x425e0+len(bin_val_buf)] = bin_val_buf
print(f"[+] Patched Gralloc2Mapper::validateBufferSize at 0x425e0 ({len(bin_val_buf)} bytes)")

# 7. Patch Gralloc2Mapper::lock at 0x427b4:
# x0 = this, x1 = buffer, x2 = usage, x3 = bounds, x4 = fence, x5 = outData, x6 = outBytesPerPixel, x7 = outBytesPerStride
asm_lock = """
    stp x29, x30, [sp, #-48]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]

    mov x19, x1
    mov x20, x5
    mov x21, x6
    mov x22, x7

    // Close fence if >= 0
    cmp w4, #0
    b.lt .Lskip_fence
    mov w0, w4
    mov x8, #57
    svc #0
.Lskip_fence:

    // If outData == NULL or buffer == NULL, skip mapping
    cbz x20, .Lskip_mmap
    cbz x19, .Lskip_mmap

    // Check if buffer->base at offset 64 is already a 64-bit mapped pointer
    ldr x0, [x19, #64]
    lsr x8, x0, #32
    cbnz x8, .Lhave_ptr

    // mmap(NULL, size, PROT_READ|PROT_WRITE, MAP_SHARED, fd, offset)
    mov x0, #0
    ldr w1, [x19, #52]    // size = buffer->size (offset 52)
    mov x2, #3            // PROT_READ | PROT_WRITE
    mov x3, #1            // MAP_SHARED
    ldr w4, [x19, #12]    // fd = buffer->fd (offset 12)
    ldr w5, [x19, #56]    // offset = buffer->offset (offset 56)
    mov x8, #222          // __NR_mmap
    svc #0

    cmn x0, #4096
    b.hi .Lmmap_err
    str x0, [x19, #64]    // cache mapped pointer in buffer->base
.Lhave_ptr:
    str x0, [x20]         // *outData = pointer
    b .Lskip_mmap

.Lmmap_err:
    str xzr, [x20]

.Lskip_mmap:
    cbz x21, .Lskip_bpp
    mov w8, #4
    str w8, [x21]         // *outBytesPerPixel = 4

.Lskip_bpp:
    cbz x22, .Lskip_stride
    cbz x19, .Lskip_stride
    ldr w8, [x19, #28]    // width = buffer->width (offset 28)
    lsl w8, w8, #2        // stride bytes = width * 4
    str w8, [x22]

.Lskip_stride:
    mov w0, wzr
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x29, x30, [sp], #48
    ret
"""
bin_lock = assemble_at(asm_lock, 0x427b4)
data[0x427b4:0x427b4+len(bin_lock)] = bin_lock
print(f"[+] Patched Gralloc2Mapper::lock at 0x427b4 ({len(bin_lock)} bytes)")

# 8. Patch Gralloc2Mapper::unlock at 0x42b1c:
asm_unlock = """
    mov w0, wzr
    ret
"""
bin_unlock = assemble_at(asm_unlock, 0x42b1c)
data[0x42b1c:0x42b1c+len(bin_unlock)] = bin_unlock
print(f"[+] Patched Gralloc2Mapper::unlock at 0x42b1c ({len(bin_unlock)} bytes)")

# Save output
open("/mnt/storage/android16/libui_patched.so", "wb").write(data)
print("[+] Successfully generated /mnt/storage/android16/libui_patched.so!")
