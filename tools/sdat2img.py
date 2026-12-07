#!/usr/bin/env python3
import sys
import os

def parse_range_set(rangeset_str):
    tokens = [int(x) for x in rangeset_str.split(',')]
    num_tokens = tokens[0]
    num_pairs = num_tokens // 2
    ranges = []
    for i in range(num_pairs):
        start = tokens[1 + 2 * i]
        end = tokens[2 + 2 * i]
        ranges.append((start, end))
    return ranges

def main():
    if len(sys.argv) < 4:
        print("Usage: sdat2img.py <transfer_list> <system_new_dat or -> <system_img>")
        sys.exit(1)

    transfer_list_path = sys.argv[1]
    system_new_dat_path = sys.argv[2]
    system_img_path = sys.argv[3]

    BLOCK_SIZE = 4096

    with open(transfer_list_path, 'r') as f:
        version = int(f.readline().strip())
        new_blocks = int(f.readline().strip())
        if version >= 2:
            f.readline()
            f.readline()

        commands = []
        max_block = 0
        for line in f:
            line = line.strip()
            if not line or line.startswith('#'):
                continue
            parts = line.split(maxsplit=1)
            cmd = parts[0]
            if cmd in ('erase', 'new', 'zero'):
                ranges = parse_range_set(parts[1])
                commands.append((cmd, ranges))
                for _, end in ranges:
                    if end > max_block:
                        max_block = end

    print(f"Version: {version}, Total new blocks: {new_blocks}, Max block: {max_block}")

    dat_f = sys.stdin.buffer if system_new_dat_path == '-' else open(system_new_dat_path, 'rb')

    with open(system_img_path, 'wb') as img_f:
        # Pre-allocate sparse file
        img_f.seek(max_block * BLOCK_SIZE - 1)
        img_f.write(b'\0')

        for cmd, ranges in commands:
            if cmd == 'new':
                for start, end in ranges:
                    count = end - start
                    bytes_to_read = count * BLOCK_SIZE
                    data = bytearray()
                    while len(data) < bytes_to_read:
                        chunk = dat_f.read(bytes_to_read - len(data))
                        if not chunk:
                            print(f"Warning: unexpected EOF reading {bytes_to_read} bytes")
                            break
                        data.extend(chunk)
                    img_f.seek(start * BLOCK_SIZE)
                    img_f.write(data)
            elif cmd == 'zero':
                pass # Already sparse zero
            elif cmd == 'erase':
                pass

    if system_new_dat_path != '-':
        dat_f.close()

    print(f"Done! Written to {system_img_path}")

if __name__ == '__main__':
    main()
