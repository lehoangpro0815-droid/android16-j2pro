#!/usr/bin/env python3

data = bytearray(open("/mnt/storage/android16/libui_patched.so", "rb").read())

def set_bl(offset, target):
    rel = target - offset
    assert rel % 4 == 0, f"Offset {rel} not aligned!"
    imm26 = (rel // 4) & 0x03ffffff
    opcode = 0x94000000 | imm26
    data[offset:offset+4] = opcode.to_bytes(4, "little")
    print(f"[+] Encoded BL at 0x{offset:x} -> 0x{target:x} (opcode: 0x{opcode:08x})")

# 1. In createDescriptor at 0x422cc -> malloc@plt at 0x63ff0
set_bl(0x422cc, 0x63ff0)

# 2. In importBuffer at 0x4244c -> native_handle_clone@plt at 0x644e0
set_bl(0x4244c, 0x644e0)

# 3. In freeBuffer:
# at 0x42564 -> native_handle_close@plt at 0x64bb0
set_bl(0x42564, 0x64bb0)
# at 0x4256c -> native_handle_delete@plt at 0x647f0
set_bl(0x4256c, 0x647f0)

open("/mnt/storage/android16/libui_patched.so", "wb").write(data)
print("[+] Successfully updated branch targets in /mnt/storage/android16/libui_patched.so!")
