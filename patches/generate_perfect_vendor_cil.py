import re

# 1. Load all platform types
with open("/mnt/storage/android16/all_plat_types.txt") as f:
    plat_types = set(line.strip() for line in f if line.strip())

# 2. Parse vendor_file_contexts
rules = []
vendor_file_types = set()
with open("/mnt/storage/android16/orig_ramdisk/vendor_file_contexts") as f:
    for line in f:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) >= 2:
            pat = parts[0]
            ctx = parts[-1]
            m = re.match(r"u:object_r:([a-zA-Z0-9_-]+):s0", ctx)
            if m:
                t = m.group(1)
                vendor_file_types.add(t)
                rules.append((pat, t))

# 3. Add any types from generated_vendor_sepolicy.cil
extra_vendor_types = set()
try:
    with open("/mnt/storage/android16/generated_vendor_sepolicy.cil") as f:
        for line in f:
            m = re.search(r"\(type ([a-zA-Z0-9_-]+)\)", line)
            if m:
                extra_vendor_types.add(m.group(1))
except:
    pass

all_vendor_types = vendor_file_types | extra_vendor_types

# Collect domains (from _exec or extra_vendor_types)
domains = set()
exec_to_domain = {}

for t in all_vendor_types:
    if t.endswith("_exec"):
        dom = t[:-5]
        domains.add(dom)
        exec_to_domain[t] = dom
    elif t in extra_vendor_types and not t.endswith("_file") and not t.endswith("_device") and not t.endswith("_socket") and not t.endswith("_prop") and not t.endswith("_data_file"):
        domains.add(t)

# Fix specific mappings if needed
exec_to_domain["hal-server_exec"] = "hal_server"
domains.add("hal_server")

# Generate CIL statements
lines = [";; Auto-generated comprehensive vendor_sepolicy for Android 16\n"]

# Separate types into new vs existing plat types
declared_types = set()

# Types to declare
for t in sorted(all_vendor_types | domains):
    if t in plat_types:
        continue
    declared_types.add(t)
    lines.append(f"(type {t})")
    lines.append(f"(roletype object_r {t})")
    
    # Attributes
    if t in domains:
        lines.append(f"(typeattributeset domain ({t}))")
    elif t.endswith("_exec"):
        lines.append(f"(typeattributeset exec_type ({t}))")
        lines.append(f"(typeattributeset file_type ({t}))")
        lines.append(f"(typeattributeset vendor_file_type ({t}))")
    elif t.endswith("_device") or t.endswith("_block_device"):
        lines.append(f"(typeattributeset dev_type ({t}))")
    elif t.endswith("_data_file"):
        lines.append(f"(typeattributeset file_type ({t}))")
        lines.append(f"(typeattributeset data_file_type ({t}))")
    else:
        lines.append(f"(typeattributeset file_type ({t}))")
        lines.append(f"(typeattributeset vendor_file_type ({t}))")

lines.append("\n;; Domain transitions and permissive domains\n")

# Permissive and transitions for all domains
all_active_domains = (domains | {dom for dom in exec_to_domain.values()})
for dom in sorted(all_active_domains):
    lines.append(f"(typepermissive {dom})")

for e, dom in sorted(exec_to_domain.items()):
    lines.append(f"(typetransition init {e} process {dom})")

out_file = "/mnt/storage/android16/vendor_sepolicy_complete.cil"
with open(out_file, "w") as f:
    f.write("\n".join(lines) + "\n")

print(f"Generated {out_file} with {len(declared_types)} new types and {len(all_active_domains)} permissive domains.")
