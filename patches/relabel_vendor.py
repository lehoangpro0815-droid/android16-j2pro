import re
import subprocess
import sys

# 1. Base relabel vendor to vendor_file
print("Setting base context u:object_r:vendor_file:s0 on /tmp/vendor...")
subprocess.check_call(["adb", "shell", "chcon -R u:object_r:vendor_file:s0 /tmp/vendor"])

# 2. Parse vendor_file_contexts
rules = []
with open("/mnt/storage/android16/orig_ramdisk/vendor_file_contexts") as f:
    for line in f:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) >= 2:
            pat = parts[0]
            ctx = parts[-1]
            try:
                rx = re.compile("^" + pat + "$")
                rules.append((rx, ctx))
            except:
                pass

# 3. Get all files and symlinks in /tmp/vendor/bin
files = subprocess.check_output(["adb", "shell", "find /tmp/vendor/bin -type f -o -type l"]).decode().splitlines()
print(f"Found {len(files)} files/symlinks in /tmp/vendor/bin")

commands = []
commands.append("chmod -R 755 /tmp/vendor/bin")

matched_count = 0
unmatched_count = 0

for file_path in files:
    file_path = file_path.strip()
    if not file_path:
        continue
    rel = file_path[4:] # strip /tmp
    
    ctx = None
    for rx, c in rules:
        if rx.match(rel):
            ctx = c
            break
            
    if ctx:
        matched_count += 1
        commands.append(f"chcon -h {ctx} '{file_path}'")
    else:
        # Check if symlink to toolbox/toybox
        unmatched_count += 1
        commands.append(f"chcon -h u:object_r:vendor_toolbox_exec:s0 '{file_path}'")

print(f"Matched: {matched_count}, Unmatched (set to vendor_toolbox_exec): {unmatched_count}")

# Batch execute via script on device
script_content = "\n".join(commands) + "\n"
with open("/mnt/storage/android16/relabel.sh", "w") as f:
    f.write(script_content)

subprocess.check_call(["adb", "push", "/mnt/storage/android16/relabel.sh", "/tmp/relabel.sh"])
print("Executing relabel script on device...")
subprocess.check_call(["adb", "shell", "sh /tmp/relabel.sh && rm /tmp/relabel.sh"])
print("Relabeling complete!")
