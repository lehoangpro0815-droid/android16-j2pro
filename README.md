fail

# Android 16 (Baklava) Bringup on Samsung Galaxy J2 Pro (MSM8917)

Bootloader, early-init watchdog, binary patches, and runtime shims for booting 64-bit Android 16 (Baklava) AOSP GSI on Samsung Galaxy J2 Pro (`SM-J250F` / `j2y18lte`).

## Device Specs
- **SoC:** Qualcomm Snapdragon 425 (MSM8917, 4x ARM Cortex-A53 @ 1.4 GHz, ARM64)
- **GPU:** Adreno 308 (legacy OpenGL ES 3.0, no official Vulkan driver)
- **RAM:** 1.5 GB
- **Base Kernel:** 3.18.140 (64-bit build)

---

## Overview

Modern Android versions (Android 14–16) drop legacy 32-bit binders, require modern SELinux policies, enforce strict FDSAN checks, and expect Vulkan 1.1+ for SurfaceFlinger and RenderEngine (Skia Ganesh/Graphite). Stock Samsung J2 Pro shipped with 32-bit userland and an old 3.18 kernel.

This repository provides the toolchain, custom PID 1 bootloader, and runtime patches used to successfully bring up Android 16 Baklava 64-bit on this device.

### Key Components

1. **Custom Rust Bootloader / Early Init (`src/bin/android16_boot.rs`)**
   - Runs as PID 1 (`rdinit=/init`) before handing off to Android init.
   - Sets up initial mount namespaces, devtmpfs, cgroups, and early APEX containers (`com.android.runtime.apex`).
   - Automatically patches and bind-mounts modified system binaries (`surfaceflinger`, `audioserver`, `libc.so`) with proper SELinux xattrs (`libc::setxattr`) before second-stage init starts.
   - Embeds a fallback framebuffer console and watchdog for debugging early boot failures.
   - Handles USB gadget setup (`ffs`) to guarantee early ADB access.

2. **Graphics & SurfaceFlinger Patches**
   - **Vulkan HAL Shim (`patches/vulkan_pastel.c`):** Custom `hwvulkan` HAL module that hooks and loads Google SwiftShader (`libvk_swiftshader.so`) to provide software Vulkan 1.3 to SurfaceFlinger.
   - **SurfaceFlinger Texture Assert Bypass (`patches/patch_surfaceflinger.py`):** Patches Skia Ganesh texture creation checks (`GaneshBackendTexture`), `primeCache`, and `primeShaderCache` in `surfaceflinger` to prevent fatal abort loops when using software rasterization.

3. **Bionic FDSAN Bypass (`patches/patch_libc_fdsan.py`)**
   - Disables `fdsan_error` and `__libc_init_fdsan` in ARM64 `libc.so`. Legacy HALs and vendor libraries frequently close already-closed file descriptors, which triggers immediate `SIGABRT` under Android 16's strict FDSAN enforcement.

4. **Audio & Framework Fixes**
   - **Audioserver Stub (`patches/patch_audioserver.py`):** Patches `AudioFlinger::getAudioPolicyConfig` to return `-EINVAL` (`0x80028012 0xd65f03c0`) instead of null-pointer dereferencing uninitialized Android 9 audio policy configurations.
   - **Framework Services (`patches/patch_classes_audio_policies.py`, `patches/patch_classes2_audio.py`):** Modifies `services.jar` bytecode to ignore missing audio mixes and policy tracks.

5. **Legacy Kernel Configuration (`kernel_config.txt`)**
   - Tested 64-bit kernel configuration with required namespaces, binder IPC, ashmem, and netfilter options.

---

## Repository Structure

```
├── src/
│   ├── bin/
│   │   ├── android16_boot.rs       # Main Rust PID 1 early-init & bootloader
│   │   └── true_bin.rs             # Dummy binary replacement
│   ├── sys.rs                      # Raw Linux syscall wrappers (mount, reboot, kmsg)
│   ├── fb.rs                       # Framebuffer direct drawing engine
│   ├── font.rs                     # Embedded bitmap font
│   └── ui/                         # Framebuffer UI components
├── patches/
│   ├── vulkan_pastel.c             # SwiftShader Vulkan HAL wrapper
│   ├── patch_surfaceflinger.py     # Standalone SurfaceFlinger binary patcher
│   ├── patch_audioserver.py        # Audioserver null-deref patcher
│   ├── patch_libc_fdsan.py         # Bionic libc FDSAN bypass patcher
│   ├── patch_classes_audio_policies.py # services.jar AudioSystemAdapter patcher
│   ├── patch_classes2_audio.py     # services.jar ExternalCaptureStateTracker patcher
│   ├── patch_libui_gralloc.py      # libui Gralloc2Mapper patch
│   ├── fix_libui_calls.py          # libui PLT branch relocator
│   ├── generate_perfect_vendor_cil.py # Vendor SELinux CIL generator
│   └── relabel_vendor.py           # Vendor filesystem SELinux relabeler
├── tools/
│   ├── build_android16_boot.py     # Ramdisk builder and Samsung boot.img packer
│   ├── pack_boot.py                # Android boot image packer (SEANDROIDENFORCE)
│   ├── usb_stream_reader.py        # USB ACM serial dmesg & logcat stream logger
│   └── test_*.c                    # Low-level camera and gralloc HAL test programs
├── kernel_config.txt               # MSM8917 64-bit kernel config
├── build_android16.sh              # One-click build script
└── Cargo.toml
```

---

## Building

### Prerequisites
- Rust (with `aarch64-unknown-linux-musl` target):
  ```bash
  rustup target add aarch64-unknown-linux-musl
  ```
- Python 3
- LLVM / Clang (for compiling C shims and tests)

### Build Boot Image
```bash
./build_android16.sh
```

This compiles `android16_boot` with musl static linking, constructs the ramdisk cpio archive, and packages `build/boot.img` with the Samsung trailer appended.

### Custom Kernel / DTB Paths
You can pass custom paths to the packer script:
```bash
python3 tools/build_android16_boot.py --kernel /path/to/Image64.gz --dtb /path/to/dtb.img --boot-out build/boot.img
```

---

## Status

| Component | Status | Notes |
|---|---|---|
| 64-bit Kernel | Working | Boots via Samsung bootloader with 64-bit EL1 |
| Early Init / PID 1 | Working | Custom Rust init mounts partitions, handles APEX, sets SELinux |
| ADB Shell | Working | USB gadget fallback (`ffs`), root access |
| SurfaceFlinger | Working | Starts with SwiftShader software Vulkan after Ganesh asserts patch |
| Zygote64 / SystemServer | Working | Boots, FDSAN bypassed in libc.so |
| Display Output | In Progress | Framebuffer renders boot stage; SwiftShader frame handoff in progress |
| Audio Server | In Progress | Crash loop fixed via getAudioPolicyConfig stub |

---

## License
MIT / Apache-2.0
