# Credits, licenses and source compliance

This repository builds a **boot image** (GPL-2.0 Linux kernel + init) and repackages the
**AOSP Android 16 GSI** for the Samsung Galaxy J2 Pro 2018 (`j2y18lte`).

## Upstream projects

| Component | Upstream | License | Notes |
|---|---|---|---|
| Bring-up code (`src/`, `tools/`, `patches/`) | [OrkenSab/android16-msm8917-j2pro](https://github.com/OrkenSab/android16-msm8917-j2pro) | MIT / Apache-2.0 (as stated by upstream) | Original author: OrkenSab. Preserved here with attribution. |
| 64-bit kernel | [geckyn/android_kernel_samsung_msm8917_64](https://github.com/geckyn/android_kernel_samsung_msm8917_64) branch `lineage-17.1-64`, commit **a5ca5d08ebbb559944e6661f54e7decdcd167bd6** | **GPL-2.0** (Linux kernel) | We build it with the Samsung MSM8917 arm64 defconfig + the config fragment in `ci/kernel.fragment`. |
| AArch64 GCC 4.9 toolchain | [LineageOS prebuilts](https://github.com/LineageOS/android_prebuilts_gcc_linux-x86_aarch64_aarch64-linux-android-4.9) branch `lineage-19.1`, commit **5e030eafe024784a73cdf47e6936ac0dbfc763dc** | GPL-3.0 (GCC/binutils, with GCC runtime exception) | Downloaded at build time, not redistributed here. |
| Android 16 GSI | Google / AOSP, `aosp_arm64-exp-BP4A.251205.006-14401865` | Apache-2.0 and other AOSP licenses | Downloaded unmodified from `dl.google.com`; see `GSI_URL` in `.github/workflows/build-gsi.yml`. |
| Device tree blob (`dtb.img`) | Dumped from the user's own SM-J250G boot partition (Qualcomm QCDT) | Samsung kernel source is GPL-2.0 | Used only so the 64-bit kernel matches this exact board. Not claimed as original work. |

## GPL-2.0 compliance for the boot image

The Linux kernel is GPL-2.0. If you distribute `boot.img` / `rikka-os-j2y18lte.zip`
built by this repository, you must also make the **corresponding source** available.
Everything needed to rebuild the exact kernel is public:

1. Kernel source: `https://github.com/geckyn/android_kernel_samsung_msm8917_64`
   at commit `a5ca5d08ebbb559944e6661f54e7decdcd167bd6`.
2. Our kernel changes: `ci/kernel-changes.patch` (camera include-path typo).
3. Exact kernel configuration: `ci/kernel.fragment` + the generated `.config`
   (uploaded by CI as `kernel.config` with every boot artifact).
4. Build commands: `.github/workflows/build-boot.yml`.

If any of those links ever disappear, open an issue in this repository and the
maintainer will provide the source. This is a written offer valid for three years.

## Vendor blobs / GSI are NOT relicensed

* **`vendor.img`** contains proprietary Samsung/Qualcomm binaries extracted from the
  user's own device. It is **not** published in this repository or its releases.
  Build it locally from your own device (see `README-VI.md`).
* The **AOSP GSI** is redistributed only as Google publishes it; all AOSP notices
  inside the image are retained.

## Our code

The build scripts and documentation added in this repository are released under the
MIT license (see `LICENSE`), except files that are derived from GPL-2.0 kernel
sources (`ci/kernel.fragment`, `ci/kernel-changes.patch`), which remain GPL-2.0.
