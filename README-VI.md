# Android 16 cho Samsung Galaxy J2 Pro 2018 (j2y18lte / SM-J250G)

Repo này tự động build bằng **GitHub Actions**:

1. **`Build Android 16 boot image`** – kernel 64-bit MSM8917 + init Rust + DTB gốc → `boot.img` và zip flash TWRP.
2. **`Build Android 16 GSI flashable zip`** – tải AOSP Android 16 GSI arm64, đóng gói thành zip flash TWRP (tự nhận ảnh sparse).

> Đây là bản bring-up thử nghiệm dựa trên repo `OrkenSab/android16-msm8917-j2pro`.
> Kernel 64-bit lấy từ `geckyn/android_kernel_samsung_msm8917_64` (defconfig Samsung MSM8917 arm64).
> DTB lấy từ boot gốc của máy (QCDT) nên đúng phần cứng J2 Pro.

## Cách build

1. Vào tab **Actions** của repo.
2. Chọn workflow → **Run workflow** → nhánh `master`.
3. Đợi ~30–60 phút.
4. Tải artifact:
   - `j2pro-android16-boot` → `boot.img`, `rikka-os-j2y18lte.zip`
   - `j2pro-android16-gsi` → `android16-gsi-j2y18lte.zip`

## Cách flash (TWRP 3.7.0)

Sao lưu trước bằng TWRP: **Backup → Boot, System, Data**.

Chuẩn bị 3 file trên bộ nhớ trong:
- `rikka-os-j2y18lte.zip` (boot/kernel + init)
- `android16-gsi-j2y18lte.zip` (system Android 16)
- `vendor.img` (tự tạo từ máy — xem mục dưới, **không** tải từ repo)

Thứ tự đúng (quan trọng):

1. TWRP → **Wipe → Format Data** → gõ `yes`.
   (Format Data xoá luôn `/data/vendor.img`, nên phải làm bước này trước.)
2. TWRP → **Install** → `rikka-os-j2y18lte.zip` (ghi boot).
3. TWRP → **Install** → `android16-gsi-j2y18lte.zip` (ghi system, ~5–10 phút).
4. Đẩy vendor vào `/data` (sau khi đã Format Data):
   ```sh
   adb push vendor.img /data/vendor.img
   adb shell chmod 644 /data/vendor.img
   adb shell sync
   ```
5. **Reboot → System**.

Nếu muốn ADB ngay từ đầu: bật trong TWRP, dùng `adb logcat`/`adb shell` để xem log.

## Tự tạo `vendor.img` từ chính máy

`vendor.img` chứa blob độc quyền Samsung/Qualcomm nên **không được phát hành**.
Cách tạo (khi máy còn ROM cũ, ví dụ LineageOS 21):

```sh
# Trong TWRP shell: chép vendor đang dùng ra bộ nhớ trong
adb shell "mkdir -p /sdcard/vendor_root && cp -a /system_root/system/vendor/. /sdcard/vendor_root/"
adb pull /sdcard/vendor_root ./vendor_root

# Trên PC (Linux) đóng gói thành ext4, không journal, label vendor
mke2fs -t ext4 -b 4096 -L vendor -O ^has_journal -d vendor_root vendor.img 512M
```

Nếu vendor của bạn lớn hơn 512 MB, tăng số cuối cho phù hợp.

## Giới hạn đã biết

- Repo gốc ghi **Display Output: In Progress**, **Audio: In Progress** → chưa phải ROM dùng hằng ngày.
- `init` của repo cần `/data/vendor.img` (ở đây lấy vendor VNDK 34 từ LineageOS 21 của máy) để có camera/gralloc/audio.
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
