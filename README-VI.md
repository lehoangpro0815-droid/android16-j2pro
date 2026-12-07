# Android 16 cho Samsung Galaxy J2 Pro 2018 (j2y18lte / SM-J250G)

Repo này tự động build bằng **GitHub Actions**:

1. **`Build Android 16 boot image`** – kernel 64-bit MSM8917 + init Rust + DTB gốc → `boot.img` và zip flash TWRP.
2. **`Build Android 16 GSI flashable zip`** – tải AOSP Android 16 GSI arm64, đóng gói thành zip flash TWRP (tự nhận ảnh sparse).

> Đây là bản bring-up thử nghiệm dựa trên repo `OrkenSab/android16-msm8917-j2pro`.
> Kernel 64-bit lấy từ `geckyn/android_kernel_samsung_msm8917_64` (defconfig Samsung MSM8917 arm64).
> DTB lấy từ boot gốc của máy (QCDT) nên đúng phần cứng J2 Pro.

## Cách build

1. Vào tab **Actions** của repo.
2. Chọn workflow → **Run workflow** → nhánh `main`.
3. Đợi ~30–60 phút.
4. Tải artifact:
   - `j2pro-android16-boot` → `boot.img`, `rikka-os-j2y18lte.zip`
   - `j2pro-android16-gsi` → `android16-gsi-j2y18lte.zip`

## Cách flash (TWRP 3.7.0)

Sao lưu trước bằng TWRP: **Backup → Boot, System, Data**.

1. Chép 2 file zip vào bộ nhớ trong.
2. TWRP → **Install** → chọn `rikka-os-j2y18lte.zip` (flash boot).
3. TWRP → **Install** → chọn `android16-gsi-j2y18lte.zip` (flash system, mất ~5–10 phút).
4. **Wipe → Format Data** (bắt buộc nếu trước đó là Android 7.1 có mã hoá).
5. Reboot System.

Nếu muốn ADB ngay từ đầu: bật trong TWRP, dùng `adb logcat`/`adb shell` để xem log.

## Giới hạn đã biết

- Repo gốc ghi **Display Output: In Progress**, **Audio: In Progress** → chưa phải ROM dùng hằng ngày.
- `init` của repo cần `/data/vendor.img` (vendor Android 9 / VNDK 28 đã patch) để có camera/gralloc/audio.
  Chưa có file này thì máy có thể chỉ lên tới ADB + framebuffer, không có UI đầy đủ.
- Máy thực tế là **SM-J250G**, repo gốc ghi SM-J250F. Cùng SoC MSM8917, nhưng vẫn có rủi ro.
- Kernel 64-bit build từ source Samsung/MSM8917; Wi-Fi/Bluetooth/camera có thể chưa hoạt động.

## Giấy phép / GPL (quan trọng)

- **Kernel Linux là GPL-2.0.** Khi chia sẻ `boot.img`/zip flash, bắt buộc phải kèm
  source tương ứng. Repo này công khai đầy đủ:
  - Kernel gốc: `geckyn/android_kernel_samsung_msm8917_64` @ `a5ca5d08ebbb559944e6661f54e7decdcd167bd6`
  - Thay đổi của mình: `ci/kernel-changes.patch`
  - Cấu hình kernel: `ci/kernel.fragment` + `kernel.config` (CI upload kèm artifact)
  - Lệnh build: `.github/workflows/build-boot.yml`
- **Không đăng công khai `vendor.img`**: đây là blob độc quyền của Samsung/Qualcomm,
  chỉ được tách từ chính máy của bạn và dùng cho máy đó.
- GSI Android 16 là AOSP (Apache-2.0), tải nguyên bản từ Google, giữ nguyên notice.
- Ghi công đầy đủ ở [`CREDITS.md`](CREDITS.md): OrkenSab (bring-up gốc),
  geckyn (kernel 64-bit), LineageOS (toolchain), Google/AOSP (GSI).

## Cứu máy

Boot gốc và recovery TWRP đã được dump sẵn (không nằm trong repo):
`boot_stock.img`, `recovery_twrp.img` (33 MB mỗi file).

Flash lại bằng TWRP **Install → Install Image → Boot** hoặc:
```sh
adb shell dd if=/sdcard/boot_stock.img of=/dev/block/bootdevice/by-name/boot
```
