#[path = "../sys.rs"]
mod sys;
#[path = "../fb.rs"]
mod fb;
#[path = "../font.rs"]
mod font;

use std::fs::File;
use std::io::{Read, Write};
use std::ffi::CString;

fn mount(source: &str, target: &str, fstype: &str, flags: libc::c_ulong) -> bool {
    let _ = std::fs::create_dir_all(target);
    let c_source = CString::new(source).unwrap();
    let c_target = CString::new(target).unwrap();
    let c_fstype = CString::new(fstype).unwrap();
    let ret = unsafe {
        libc::mount(
            c_source.as_ptr(),
            c_target.as_ptr(),
            c_fstype.as_ptr(),
            flags,
            std::ptr::null(),
        )
    };
    if ret == 0 {
        sys::log_kmsg(&format!("Mounted {} on {} ({})", source, target, fstype));
        true
    } else {
        let err = std::io::Error::last_os_error();
        sys::log_kmsg(&format!("Failed to mount {} on {}: {}", source, target, err));
        false
    }
}

fn mount_with_opts(source: &str, target: &str, fstype: &str, flags: libc::c_ulong, opts: &str) -> bool {
    let _ = std::fs::create_dir_all(target);
    let c_source = CString::new(source).unwrap();
    let c_target = CString::new(target).unwrap();
    let c_fstype = CString::new(fstype).unwrap();
    let c_opts = CString::new(opts).unwrap();
    let ret = unsafe {
        libc::mount(
            c_source.as_ptr(),
            c_target.as_ptr(),
            c_fstype.as_ptr(),
            flags,
            c_opts.as_ptr() as *const libc::c_void,
        )
    };
    if ret == 0 {
        sys::log_kmsg(&format!("Mounted {} on {} ({}) opts={}", source, target, fstype, opts));
        true
    } else {
        let err = std::io::Error::last_os_error();
        sys::log_kmsg(&format!("Failed to mount {} on {}: {}", source, target, err));
        false
    }
}

fn setup_loop_device(file_path: &str, loop_dev: &str) -> bool {
    unsafe {
        let file_c = CString::new(file_path).unwrap();
        let loop_c = CString::new(loop_dev).unwrap();

        let mut fd_file = libc::open(file_c.as_ptr(), libc::O_RDWR);
        if fd_file < 0 {
            fd_file = libc::open(file_c.as_ptr(), libc::O_RDONLY);
        }
        if fd_file < 0 {
            sys::log_kmsg(&format!("Failed to open loop backing file {}: {}", file_path, std::io::Error::last_os_error()));
            return false;
        }

        let fd_loop = libc::open(loop_c.as_ptr(), libc::O_RDWR);
        if fd_loop < 0 {
            libc::close(fd_file);
            sys::log_kmsg(&format!("Failed to open loop device {}: {}", loop_dev, std::io::Error::last_os_error()));
            return false;
        }

        const LOOP_SET_FD: libc::c_ulong = 0x4C00;
        let ret = libc::ioctl(fd_loop, LOOP_SET_FD as i32, fd_file);
        libc::close(fd_file);
        libc::close(fd_loop);

        if ret == 0 {
            sys::log_kmsg(&format!("Attached {} to {}", file_path, loop_dev));
            true
        } else {
            sys::log_kmsg(&format!("LOOP_SET_FD failed: {}", std::io::Error::last_os_error()));
            false
        }
    }
}

// ---------------------------------------------------------------------------
// APEX support
//
// Android 11+ keeps bionic, the ART runtime, the VNDK and most core libraries
// inside APEX packages, and the dynamic linker resolves them through
// /apex/<name>/... .  A GSI therefore cannot start even /system/bin/init unless
// the APEX payloads are mounted, and normally init's *first stage* does that
// (loop-mounting each apex_payload.img) before chrooting.  This init does the
// same thing itself, since it replaces the first stage of a normal boot image.
// ---------------------------------------------------------------------------

const LOOP_SET_FD: libc::c_ulong = 0x4C00;
const LOOP_SET_STATUS64: libc::c_ulong = 0x4C04;
const LO_FLAGS_READ_ONLY: u32 = 1;

#[repr(C)]
struct LoopInfo64 {
    lo_device: u64,
    lo_inode: u64,
    lo_rdev: u64,
    lo_offset: u64,
    lo_sizelimit: u64,
    lo_number: u32,
    lo_encrypt_type: u32,
    lo_encrypt_key_size: u32,
    lo_flags: u32,
    lo_file_name: [u8; 64],
    lo_crypt_name: [u8; 64],
    lo_encrypt_key: [u8; 32],
    lo_init: [u64; 2],
}

fn rd_u16(buf: &[u8], off: usize) -> u64 {
    u16::from_le_bytes([buf[off], buf[off + 1]]) as u64
}

fn rd_u32(buf: &[u8], off: usize) -> u64 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as u64
}

/// Offset and length of `apex_payload.img` inside an .apex file.
///
/// An APEX is a ZIP with an "APEX" prefix, and the payload image is stored
/// uncompressed.  The ZIP keeps its own offsets relative to its start, so the
/// real position is `local_header_offset + (eocd_pos - cd_size - cd_offset)`.
fn apex_payload_range(path: &str) -> Option<(u64, u64)> {
    use std::io::{Read, Seek, SeekFrom};

    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    if len < 4096 {
        return None;
    }

    let tail_len = std::cmp::min(len, 512 * 1024);
    let tail_start = len - tail_len;
    let mut tail = vec![0u8; tail_len as usize];
    f.seek(SeekFrom::Start(tail_start)).ok()?;
    f.read_exact(&mut tail).ok()?;

    let mut eocd = None;
    let mut i = tail.len().saturating_sub(22);
    loop {
        if &tail[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    let eocd = match eocd {
        Some(v) => v,
        None => return payload_by_scan(f, len),
    };

    let entries = rd_u16(&tail, eocd + 10);
    let cd_size = rd_u32(&tail, eocd + 12);
    let cd_off = rd_u32(&tail, eocd + 16);
    let eocd_abs = tail_start + eocd as u64;
    let base = eocd_abs as i64 - cd_size as i64 - cd_off as i64;
    if base < 0 {
        return payload_by_scan(f, len);
    }

    let mut cd = vec![0u8; cd_size as usize];
    f.seek(SeekFrom::Start((base + cd_off as i64) as u64)).ok()?;
    f.read_exact(&mut cd).ok()?;

    let mut p = 0usize;
    for _ in 0..entries {
        if p + 46 > cd.len() || &cd[p..p + 4] != b"PK\x01\x02" {
            break;
        }
        let method = rd_u16(&cd, p + 10);
        let csize = rd_u32(&cd, p + 20);
        let usize_ = rd_u32(&cd, p + 24);
        let fnlen = rd_u16(&cd, p + 28) as usize;
        let extlen = rd_u16(&cd, p + 30) as usize;
        let cmtlen = rd_u16(&cd, p + 32) as usize;
        let loff = rd_u32(&cd, p + 42);
        if p + 46 + fnlen <= cd.len()
            && &cd[p + 46..p + 46 + fnlen] == b"apex_payload.img"
            && method == 0
            && csize == usize_
        {
            let lh = (base + loff as i64) as u64;
            let mut hdr = [0u8; 30];
            f.seek(SeekFrom::Start(lh)).ok()?;
            f.read_exact(&mut hdr).ok()?;
            if &hdr[0..4] != b"PK\x03\x04" {
                // Offsets are not file-relative; let the byte scan take over.
                break;
            }
            let lfn = rd_u16(&hdr, 26);
            let lex = rd_u16(&hdr, 28);
            return Some((lh + 30 + lfn + lex, usize_));
        }
        p += 46 + fnlen + extlen + cmtlen;
    }

    payload_by_scan(f, len)
}

/// Fallback for APEX files whose central directory offsets are not relative to
/// the start of the file (APK signing block, extra prefix, ...): look for the
/// literal local header of the payload entry and read its lengths there.
fn payload_by_scan(mut f: std::fs::File, len: u64) -> Option<(u64, u64)> {
    use std::io::{Read, Seek, SeekFrom};

    // The payload is at most the file size; refuse anything absurd.
    if len > 256 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    f.seek(SeekFrom::Start(0)).ok()?;
    f.read_exact(&mut buf).ok()?;

    let magic = b"PK\x03\x04apex_payload.img";
    let mut i = 0usize;
    while i + magic.len() <= buf.len() {
        if &buf[i..i + magic.len()] == magic {
            let name_len = rd_u16(&buf, i + 26) as usize;
            let extra_len = rd_u16(&buf, i + 28) as usize;
            let method = rd_u16(&buf, i + 8);
            let usize_ = rd_u32(&buf, i + 22);
            if method == 0 && usize_ > 0 {
                let off = i as u64 + 30 + name_len as u64 + extra_len as u64;
                if off + usize_ <= len {
                    return Some((off, usize_));
                }
            }
        }
        i += 1;
    }
    None
}

/// Attach `backing` at `offset` to `loop_dev` read-only; returns true on success.
fn loop_attach_slice(backing: &str, loop_dev: &str, offset: u64, size: u64) -> bool {
    unsafe {
        let c_file = CString::new(backing).unwrap();
        let c_loop = CString::new(loop_dev).unwrap();

        let fd_backing = libc::open(c_file.as_ptr(), libc::O_RDONLY);
        if fd_backing < 0 {
            return false;
        }
        let fd_loop = libc::open(c_loop.as_ptr(), libc::O_RDWR);
        if fd_loop < 0 {
            libc::close(fd_backing);
            return false;
        }

        if libc::ioctl(fd_loop, LOOP_SET_FD as i32, fd_backing) != 0 {
            libc::close(fd_loop);
            libc::close(fd_backing);
            return false;
        }

        let mut info: LoopInfo64 = std::mem::zeroed();
        info.lo_offset = offset;
        info.lo_sizelimit = size;
        info.lo_flags = LO_FLAGS_READ_ONLY;
        let bytes = backing.as_bytes();
        let n = bytes.len().min(63);
        info.lo_file_name[..n].copy_from_slice(&bytes[..n]);

        let ret = libc::ioctl(
            fd_loop,
            LOOP_SET_STATUS64 as i32,
            &info as *const LoopInfo64,
        );
        libc::close(fd_loop);
        libc::close(fd_backing);
        ret == 0
    }
}

fn mount_read_only(loop_dev: &str, target: &str) -> bool {
    for fstype in ["ext4", "erofs"] {
        if mount(loop_dev, target, fstype, libc::MS_RDONLY) {
            return true;
        }
    }
    false
}

/// Mount every APEX of the system image under `<root>/apex`.
fn mount_system_apexes(root: &str) -> (usize, usize) {
    let src = format!("{}/system/apex", root);
    let dst = format!("{}/apex", root);
    let _ = std::fs::create_dir_all(&dst);

    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;

    let mut entries: Vec<_> = match std::fs::read_dir(&src) {
        Ok(rd) => rd.flatten().collect(),
        Err(e) => {
            sys::log_kmsg(&format!("APEX: cannot list {}: {}", src, e));
            return (0, 0);
        }
    };
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let fname = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let path_str = match path.to_str() {
            Some(p) => p.to_string(),
            None => continue,
        };

        // Flattened apex (a plain directory) or a packaged .apex file?
        if path.is_dir() {
            let target = format!("{}/{}", dst, fname);
            let _ = std::fs::create_dir_all(&target);
            if mount(&path_str, &target, "none", libc::MS_BIND | libc::MS_REC) {
                ok += 1;
            } else {
                failed += 1;
            }
            continue;
        }
        if fname.ends_with(".capex") {
            // Compressed APEX (zstd payload): only Android's own apexd can
            // unpack these, so leave them alone and let it do the work once
            // /data is available.  Nothing that runs before apexd lives here.
            skipped += 1;
            continue;
        }
        if !fname.ends_with(".apex") {
            continue;
        }
        let name = fname.trim_end_matches(".apex").to_string();
        let target = format!("{}/{}", dst, name);

        let (offset, size) = match apex_payload_range(&path_str) {
            Some(v) => v,
            None => {
                sys::log_kmsg(&format!("APEX: no stored apex_payload.img in {}", path_str));
                failed += 1;
                continue;
            }
        };

        let mut mounted = false;
        for n in 0..64u32 {
            let loop_dev = format!("/dev/block/loop{}", n);
            if !std::path::Path::new(&loop_dev).exists() {
                continue;
            }
            if loop_attach_slice(&path_str, &loop_dev, offset, size) {
                let _ = std::fs::create_dir_all(&target);
                if mount_read_only(&loop_dev, &target) {
                    sys::log_kmsg(&format!(
                        "APEX: {} -> {} (offset {}, size {})",
                        fname, target, offset, size
                    ));
                    mounted = true;
                }
                break;
            }
        }
        if mounted {
            ok += 1;
        } else {
            sys::log_kmsg(&format!("APEX: FAILED to mount {}", fname));
            failed += 1;
        }
    }

    sys::log_kmsg(&format!(
        "APEX: {} mounted, {} failed, {} compressed (.capex) left for apexd",
        ok, failed, skipped
    ));
    (ok, failed)
}

/// Vendor fstab files use Qualcomm platform paths, while this init publishes
/// /dev/block/bootdevice/by-name/*.  Make every alias point at the same node so
/// Android's fs_mgr can resolve the entries it is given.
fn mirror_partition_paths(root: &str) {
    let src = format!("{}/dev/block/bootdevice/by-name", root);
    let aliases = [
        format!("{}/dev/block/platform/soc/7824900.sdhci/by-name", root),
        format!("{}/dev/block/platform/7824900.sdhci/by-name", root),
        format!("{}/dev/block/platform/soc/by-name", root),
        format!("{}/dev/block/by-name", root),
    ];

    let entries: Vec<String> = match std::fs::read_dir(&src) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect(),
        Err(_) => return,
    };

    // Inside /system_root the link text must not carry the /system_root prefix:
    // after chroot(2) Android resolves it as an absolute path from "/".
    let target_base = if root.is_empty() {
        src.clone()
    } else {
        "/dev/block/bootdevice/by-name".to_string()
    };

    for alias in &aliases {
        let _ = std::fs::create_dir_all(alias);
        for name in &entries {
            let link = format!("{}/{}", alias, name);
            if !std::path::Path::new(&link).exists() {
                let _ = std::os::unix::fs::symlink(format!("{}/{}", target_base, name), &link);
            }
        }
    }
}

/// Size of the ext4 filesystem stored on `dev`, from its superblock.
fn ext4_fs_size(dev: &str) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};

    let mut f = std::fs::File::open(dev).ok()?;
    let mut sb = [0u8; 1024];
    f.seek(SeekFrom::Start(1024)).ok()?;
    f.read_exact(&mut sb).ok()?;

    if u16::from_le_bytes([sb[0x38], sb[0x39]]) != 0xEF53 {
        return None;
    }
    let blocks = u32::from_le_bytes([sb[4], sb[5], sb[6], sb[7]]) as u64;
    let log = u32::from_le_bytes([sb[24], sb[25], sb[26], sb[27]]);
    if log > 6 || blocks == 0 {
        return None;
    }
    Some(blocks * (1024u64 << log))
}

/// True when an ext4 filesystem starts at `offset` on `dev`.
fn ext4_at(dev: &str, offset: u64) -> bool {
    use std::io::{Read, Seek, SeekFrom};

    let mut f = match std::fs::File::open(dev) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut magic = [0u8; 2];
    if f.seek(SeekFrom::Start(offset + 1080)).is_err() {
        return false;
    }
    if f.read_exact(&mut magic).is_err() {
        return false;
    }
    u16::from_le_bytes(magic) == 0xEF53
}

/// Mount the vendor image that `pack-gsi` appends to the *free tail* of the
/// system partition.
///
/// The GSI only occupies 3,122,057,216 of the 3,514,826,752 bytes of p45.  The
/// flasher writes vendor.img at the first MiB boundary after the end of the
/// system filesystem, so the blobs live inside the system partition itself:
/// no vendor partition, nothing in /data, and the GSI stays byte-identical.
/// The offset is derived from the filesystem superblock, never hard-coded.
fn mount_vendor_from_system_tail(sys_dev: &str) -> bool {
    let fs_size = match ext4_fs_size(sys_dev) {
        Some(v) => v,
        None => {
            sys::log_kmsg("VENDOR: cannot read the system ext4 superblock");
            return false;
        }
    };
    // 1 MiB aligned, matching the seek used by update-binary.
    let offset = (fs_size + 0xF_FFFF) & !0xF_FFFFu64;
    sys::log_kmsg(&format!(
        "VENDOR: system fs is {} bytes, looking for a vendor image at {}",
        fs_size, offset
    ));

    if !ext4_at(sys_dev, offset) {
        return false;
    }

    for n in 0..64u32 {
        let loop_dev = format!("/dev/block/loop{}", n);
        if !std::path::Path::new(&loop_dev).exists() {
            continue;
        }
        // sizelimit 0 = up to the end of the block device.
        if loop_attach_slice(sys_dev, &loop_dev, offset, 0) {
            if mount_read_only(&loop_dev, "/system_root/vendor") {
                sys::log_kmsg(&format!(
                    "VENDOR: mounted the tail image of {} via {} at offset {}",
                    sys_dev, loop_dev, offset
                ));
                return true;
            }
            return false;
        }
    }
    false
}

fn makedev(maj: u32, min: u32) -> libc::dev_t {
    let dev = (((maj & 0xfffff000) as u64) << 32)
        | (((maj & 0x00000fff) as u64) << 8)
        | (((min & 0xffffff00) as u64) << 12)
        | ((min & 0x000000ff) as u64);
    dev as libc::dev_t
}

fn ensure_nod(path: &str, mode: libc::mode_t, maj: u32, min: u32) {
    if !std::path::Path::new(path).exists() {
        if let Ok(c_path) = CString::new(path) {
            unsafe {
                libc::mknod(c_path.as_ptr(), mode, makedev(maj, min));
            }
        }
    }
}

fn setup_zram_swap(disksize_bytes: usize) {
    let _ = std::fs::create_dir_all("/dev/block");
    ensure_nod("/dev/block/zram0", libc::S_IFBLK | 0o660, 254, 0);
    ensure_nod("/dev/zram0", libc::S_IFBLK | 0o660, 254, 0);

    let _ = std::fs::write("/sys/block/zram0/reset", "1\n");
    let _ = std::fs::write("/sys/block/zram0/disksize", format!("{}\n", disksize_bytes));
    let mut page = vec![0u8; 4096];
    let num_pages = (disksize_bytes / 4096) as u32;
    page[1024..1028].copy_from_slice(&1u32.to_le_bytes()); // version = 1
    page[1028..1032].copy_from_slice(&(num_pages - 1).to_le_bytes()); // last_page
    page[1032..1036].copy_from_slice(&0u32.to_le_bytes()); // nr_badpages = 0
    page[1036..1052].copy_from_slice(b"RIKKASWAP1234567"); // 16-byte UUID
    page[4086..4096].copy_from_slice(b"SWAPSPACE2"); // magic

    let zram_dev = if std::path::Path::new("/dev/block/zram0").exists() {
        "/dev/block/zram0"
    } else {
        "/dev/zram0"
    };
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(zram_dev) {
        let _ = f.write_all(&page);
        let _ = f.sync_all();
    }
    let c_path = CString::new(zram_dev).unwrap();
    let ret = unsafe { libc::swapon(c_path.as_ptr(), 0) };
    if ret == 0 {
        sys::log_kmsg(&format!("ZRAM swap ({} MB) initialized and ACTIVE on {}", disksize_bytes / (1024 * 1024), zram_dev));
    } else {
        sys::log_kmsg(&format!("ZRAM swapon failed on {}: ret={}, err={}", zram_dev, ret, std::io::Error::last_os_error()));
    }
    let _ = std::fs::write("/proc/sys/vm/swappiness", "100\n");
    let _ = std::fs::write("/proc/sys/vm/page-cluster", "0\n");
    if let Ok(swaps) = std::fs::read_to_string("/proc/swaps") {
        sys::log_kmsg(&format!("ACTIVE SWAPS:\n{}", swaps));
    }
}

static mut BOOT_FB: Option<fb::Framebuffer> = None;

fn init_display() {
    let _ = std::fs::write("/sys/class/graphics/fb0/blank", "0\n");
    let _ = std::fs::write("/sys/class/leds/lcd-backlight/brightness", "365\n");
    match fb::Framebuffer::open() {
        Ok(fb) => {
            sys::log_kmsg(&format!("DISPLAY: Framebuffer opened successfully: {}x{} @ {} bpp", fb.width, fb.height, fb.bpp));
            unsafe {
                BOOT_FB = Some(fb);
            }
        }
        Err(e) => {
            sys::log_kmsg(&format!("DISPLAY: Failed to open Framebuffer: {}", e));
        }
    }
}

fn draw_status(lines: &[String]) {
    if let Some(last) = lines.last() {
        sys::log_kmsg(&format!("BOOT: {}", last));
    }
    unsafe {
        if let Some(ref mut fb) = BOOT_FB {
            // Dark navy AMOLED background
            fb.clear(0x000c1017);

            // Header Banner
            fb.draw_rect(0, 0, fb.width, 95, 0x00161b22);
            fb.draw_text(24, 20, "Android 16 (Baklava GSI)", 2, 0x0058a6ff);
            fb.draw_text(24, 48, "Samsung Galaxy J2 Pro (SM-J250F)", 1, 0x008b949e);
            fb.draw_text(24, 68, "Rikka OS Treble 64-bit Bootloader", 1, 0x003fb950);
            fb.draw_rect(0, 95, fb.width, 2, 0x0030363d);

            // Log output area
            let max_lines = 30;
            let start = if lines.len() > max_lines { lines.len() - max_lines } else { 0 };
            let mut y = 110;
            for line in &lines[start..] {
                let color = if line.starts_with("[+]") {
                    0x003fb950 // Green
                } else if line.starts_with("[*]") {
                    0x0058a6ff // Cyan/Blue
                } else if line.starts_with("[-]") || line.contains("failed") || line.contains("error") {
                    0x00f85149 // Red
                } else if line.starts_with("[!]") {
                    0x00d29922 // Gold
                } else {
                    0x00e6edf3 // White
                };
                fb.draw_text(24, y, line, 1, color);
                y += 22;
            }

            // Footer Bar
            let footer_y = fb.height.saturating_sub(60);
            fb.draw_rect(0, footer_y, fb.width, 60, 0x00161b22);
            fb.draw_rect(0, footer_y, fb.width, 2, 0x0030363d);
            fb.draw_text(24, footer_y + 16, "Status: Booting system services...", 1, 0x0058a6ff);
            fb.draw_text(24, footer_y + 36, "Do not disconnect USB or power off", 1, 0x008b949e);

            fb.swap_buffers();
            let _ = std::fs::write("/sys/class/leds/lcd-backlight/brightness", "365\n");
        }
    }
}

fn render_live_boot_console(fb: &mut fb::Framebuffer, elapsed: u32, max_timeout: u32) {
    let mut kbuf = vec![0u8; 128 * 1024];
    let n = unsafe { libc::klogctl(3, kbuf.as_mut_ptr() as *mut libc::c_char, kbuf.len() as libc::c_int) };

    // Header (32px)
    fb.draw_rect(0, 0, fb.width, 32, 0x00161b22);
    fb.draw_rect(0, 31, fb.width, 1, 0x0030363d);
    fb.draw_text(16, 9, "Rikka OS :: Android 16 Live Boot Console", 1, 0x0058a6ff);

    let footer_h = 60;
    let footer_y = fb.height.saturating_sub(footer_h);
    let log_y = 34;
    let log_h = footer_y.saturating_sub(log_y);
    fb.draw_rect(0, log_y, fb.width, log_h, 0x000d1117);

    if n > 0 {
        let valid_len = (n as usize).min(kbuf.len());
        let s = String::from_utf8_lossy(&kbuf[..valid_len]);
        let mut clean_lines = Vec::new();
        for raw in s.lines() {
            let t = raw.trim();
            if t.is_empty() { continue; }
            let line = if t.starts_with('<') {
                if let Some(idx) = t.find('>') {
                    t[idx + 1..].trim()
                } else {
                    t
                }
            } else {
                t
            };
            if !line.is_empty() {
                clean_lines.push(line);
            }
        }

        let line_h = 13;
        let max_lines = log_h / line_h;
        let start_idx = clean_lines.len().saturating_sub(max_lines);
        let visible = &clean_lines[start_idx..];

        for (i, line) in visible.iter().enumerate() {
            let y = log_y + i * line_h + 2;
            let color = if line.contains("fail") || line.contains("error") || line.contains("SIGSEGV") || line.contains("signal") {
                0x00f85149 // Red
            } else if line.contains("VulkanPastel") || line.contains("surfaceflinger") || line.contains("SwiftShader") || line.contains("boot_completed") {
                0x003fb950 // Green
            } else if line.contains("init:") || line.contains("Rikka OS") {
                0x0058a6ff // Blue
            } else {
                0x008b949e // Gray
            };

            let max_chars = (fb.width / 8).saturating_sub(2);
            let display_str: String = line.chars().take(max_chars).collect();
            fb.draw_text(8, y, &display_str, 1, color);
        }
    }

    // Footer
    fb.draw_rect(0, footer_y, fb.width, footer_h, 0x00161b22);
    fb.draw_rect(0, footer_y, fb.width, 2, 0x0030363d);
    fb.draw_text(24, footer_y + 14, &format!("Status: Booting Android 16... [ {}s / {}s ]", elapsed, max_timeout), 1, 0x0058a6ff);
    fb.draw_text(24, footer_y + 34, "System Server running, awaiting completed...", 1, 0x008b949e);

    fb.swap_buffers();
}


fn stage(name: &str) {
    sys::log_kmsg(&format!("STAGE: {}", name));
    let _ = std::fs::write("/data/boot_stage.txt", format!("{}\n", name));
}

/// This fork runs before the long system-patching phase. It persists the
/// kernel log to /data and, if userspace never finishes, reboots to recovery
/// so the log can be read from TWRP. Without it a hang during patching leaves
/// no externally visible trace (no adbd in the ramdisk yet).
fn start_early_watchdog() {
    unsafe {
        let pid = libc::fork();
        if pid != 0 {
            return;
        }
        let mut buf = vec![0u8; 4 * 1024 * 1024];
        for tick in 0..90u32 {
            if std::path::Path::new("/data/boot_completed").exists()
                || std::path::Path::new("/data/early_watchdog_disable").exists()
            {
                libc::_exit(0);
            }
            let n = libc::klogctl(3, buf.as_mut_ptr() as *mut libc::c_char, buf.len() as libc::c_int);
            if n > 0 {
                let _ = std::fs::write("/data/boot_kmsg.txt", &buf[..n as usize]);
            }
            if tick >= 45 {
                let _ = std::fs::write("/data/boot_stage.txt", "early_watchdog: rebooting to recovery\n");
                libc::sync();
                let cmd = CString::new("recovery").unwrap();
                libc::syscall(
                    libc::SYS_reboot,
                    0xfee1deadu64 as libc::c_long,
                    672274793 as libc::c_long,
                    0xA1B2C3D4u64 as libc::c_long,
                    cmd.as_ptr(),
                );
                libc::reboot(libc::RB_AUTOBOOT);
                libc::_exit(0);
            }
            libc::sleep(2);
        }
        libc::_exit(0);
    }
}

fn main() {
    sys::log_kmsg("==================================================");
    sys::log_kmsg("   ANDROID TREBLE FIRST-STAGE BOOTLOADER           ");
    sys::log_kmsg("==================================================");

    // 1. Mount virtual filesystems
    mount("proc", "/proc", "proc", 0);
    mount("sysfs", "/sys", "sysfs", 0);
    let _ = std::fs::create_dir_all("/sys/fs/selinux");
    mount("selinuxfs", "/sys/fs/selinux", "selinuxfs", 0);
    mount_with_opts("tmpfs", "/dev", "tmpfs", libc::MS_NOSUID, "mode=0755");
    let _ = std::fs::create_dir_all("/dev/pts");
    mount("devpts", "/dev/pts", "devpts", 0);
    let _ = std::fs::create_dir_all("/dev/socket");
    let _ = std::fs::create_dir_all("/dev/__properties__");
    unsafe {
        let prop_c = CString::new("/dev/__properties__").unwrap();
        libc::chmod(prop_c.as_ptr(), 0o777);
    }

    // Ensure character & block device nodes exist
    ensure_nod("/dev/null", libc::S_IFCHR | 0o666, 1, 3);
    ensure_nod("/dev/zero", libc::S_IFCHR | 0o666, 1, 5);
    ensure_nod("/dev/console", libc::S_IFCHR | 0o600, 5, 1);
    ensure_nod("/dev/kmsg", libc::S_IFCHR | 0o600, 1, 11);
    ensure_nod("/dev/fb0", libc::S_IFCHR | 0o666, 29, 0);
    let _ = std::fs::create_dir_all("/dev/graphics");
    ensure_nod("/dev/graphics/fb0", libc::S_IFCHR | 0o666, 29, 0);
    ensure_nod("/dev/watchdog", libc::S_IFCHR | 0o600, 10, 130);

    // Redirect stdout/stderr to /dev/kmsg early so panics are logged to dmesg/ramoops
    unsafe {
        let kmsg_c = CString::new("/dev/kmsg").unwrap();
        let kfd = libc::open(kmsg_c.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        if kfd >= 0 {
            libc::dup2(kfd, 1);
            libc::dup2(kfd, 2);
            libc::close(kfd);
        }
    }

    // Vibrate haptic pattern so user immediately feels bootloader has started
    sys::haptic_boot_pattern();

    // Initialize physical AMOLED framebuffer and backlight
    init_display();

    let mut status_lines: Vec<String> = Vec::new();
    status_lines.push("[*] Android 16 First-Stage Init Started".to_string());
    status_lines.push("[+] Mounted /proc, /sys, /dev (tmpfs)".to_string());
    draw_status(&status_lines);
    stage("display_ready");

    // Ensure block device directories exist
    let _ = std::fs::create_dir_all("/dev/block");
    let _ = std::fs::create_dir_all("/dev/block/bootdevice/by-name");

    // Wait up to 5 seconds for eMMC block devices
    for _ in 0..50 {
        if std::path::Path::new("/dev/block/mmcblk0p45").exists()
            || std::path::Path::new("/dev/mmcblk0p45").exists()
            || std::path::Path::new("/sys/block/mmcblk0").exists()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    ensure_nod("/dev/block/loop0", libc::S_IFBLK | 0o660, 7, 0);
    ensure_nod("/dev/loop0", libc::S_IFBLK | 0o660, 7, 0);
    ensure_nod("/dev/loop-control", libc::S_IFCHR | 0o660, 10, 237);
    ensure_nod("/dev/block/mmcblk0p45", libc::S_IFBLK | 0o660, 259, 13);
    ensure_nod("/dev/block/mmcblk0p48", libc::S_IFBLK | 0o660, 259, 16);
    ensure_nod("/dev/block/mmcblk0p23", libc::S_IFBLK | 0o660, 259, 7);
    ensure_nod("/dev/block/zram0", libc::S_IFBLK | 0o660, 254, 0);
    ensure_nod("/dev/zram0", libc::S_IFBLK | 0o660, 254, 0);

    // p49 only exists after make_vendor_partition.sh; creating the node
    // unconditionally would make the mount attempt look real on stock tables.
    if std::path::Path::new("/sys/class/block/mmcblk0p49").exists() {
        ensure_nod("/dev/block/mmcblk0p49", libc::S_IFBLK | 0o660, 259, 17);
    }

    let _ = std::os::unix::fs::symlink("/dev/block/mmcblk0p45", "/dev/block/bootdevice/by-name/system");
    let _ = std::os::unix::fs::symlink("/dev/block/mmcblk0p48", "/dev/block/bootdevice/by-name/userdata");
    let _ = std::os::unix::fs::symlink("/dev/block/mmcblk0p23", "/dev/block/bootdevice/by-name/boot");
    if std::path::Path::new("/dev/block/mmcblk0p49").exists() {
        let _ = std::os::unix::fs::symlink(
            "/dev/block/mmcblk0p49",
            "/dev/block/bootdevice/by-name/vendor",
        );
    }


    // 2. Mount System partition (Android 16 GSI)
    let sys_dev = if std::path::Path::new("/dev/block/mmcblk0p45").exists() {
        "/dev/block/mmcblk0p45"
    } else {
        "/dev/mmcblk0p45"
    };
    stage("system_mount_begin");
    let sys_mounted = mount(sys_dev, "/system_root", "ext4", libc::MS_RDONLY);
    if sys_mounted {
        status_lines.push("[+] Mounted Android 16 /system (ext4)".to_string());
        stage("system_mounted");
    } else {
        status_lines.push("[!] FAILED to mount /system".to_string());
        stage("system_mount_failed");
    }
    draw_status(&status_lines);

    // 3. Mount Userdata partition to access /data/vendor.img
    let data_dev = if std::path::Path::new("/dev/block/mmcblk0p48").exists() {
        "/dev/block/mmcblk0p48"
    } else {
        "/dev/mmcblk0p48"
    };
    let data_mounted = mount(data_dev, "/data", "ext4", 0);
    if data_mounted {
        status_lines.push("[+] Mounted /data (userdata)".to_string());
        stage("data_mounted");
        start_early_watchdog();
    } else {
        status_lines.push("[!] FAILED to mount /data".to_string());
    }
    draw_status(&status_lines);

    // Initialize 1.5GB ZRAM swap immediately
    setup_zram_swap(1610612736);
    status_lines.push("[+] Initialized 1.5GB ZRAM Swap".to_string());
    draw_status(&status_lines);
    stage("zram_swap_ready");

    // 4. Mount /vendor.
    //
    // The handset is **not** Treble: the stock partition table has no vendor
    // partition at all, so /vendor has to be synthesised at boot.  Three
    // sources are tried, in order:
    //
    //   1. a real p49 partition  (only on a repartitioned device, see
    //      make_vendor_partition.sh),
    //   2. /data/vendor.img      (ext4 image, survives reboots, wiped by a
    //      Format Data),
    //   3. /data/vendor/         (a plain directory with etc/, lib/, bin/ ...
    //      bind-mounted read-only — no image, no dataset size limit, and it
    //      can be updated with adb push).
    //
    // Without any of them the GSI has no HALs and cannot get past init, so the
    // reason is recorded clearly in the boot log.
    let _ = std::fs::create_dir_all("/system_root/vendor");
    let mut vendor_mounted = false;

    for vendor_dev in [
        "/dev/block/bootdevice/by-name/vendor",
        "/dev/block/mmcblk0p49",
    ] {
        if std::path::Path::new(vendor_dev).exists()
            && mount(vendor_dev, "/system_root/vendor", "ext4", libc::MS_RDONLY)
        {
            status_lines.push(format!("[+] Mounted /vendor ({})", vendor_dev));
            vendor_mounted = true;
            break;
        }
    }

    // The blobs may also live inside the free tail of the system partition
    // (written by pack-gsi), which needs no vendor partition and no /data.
    if !vendor_mounted {
        let sys_dev = "/dev/block/bootdevice/by-name/system";
        let sys_dev = if std::path::Path::new(sys_dev).exists() {
            sys_dev
        } else {
            "/dev/block/mmcblk0p45"
        };
        if std::path::Path::new(sys_dev).exists() && mount_vendor_from_system_tail(sys_dev) {
            status_lines.push("[+] Mounted /vendor (tail of the system partition)".to_string());
            vendor_mounted = true;
        }
    }

    if !vendor_mounted && std::path::Path::new("/data/vendor.img").exists() {
        let loop_dev = if std::path::Path::new("/dev/block/loop0").exists() {
            "/dev/block/loop0"
        } else {
            "/dev/loop0"
        };
        if setup_loop_device("/data/vendor.img", loop_dev)
            && mount(loop_dev, "/system_root/vendor", "ext4", libc::MS_RDONLY)
        {
            status_lines.push("[+] Mounted /vendor (loop0 /data/vendor.img)".to_string());
            vendor_mounted = true;
        }
    }

    if !vendor_mounted {
        let dir = "/data/vendor";
        let looks_like_vendor = std::path::Path::new("/data/vendor/etc/build.prop").exists()
            || std::path::Path::new("/data/vendor/build.prop").exists();
        if looks_like_vendor {
            if mount(dir, "/system_root/vendor", "none", libc::MS_BIND | libc::MS_REC) {
                // Read-only again for the chroot: userspace must not edit blobs.
                let _ = mount(
                    "none",
                    "/system_root/vendor",
                    "none",
                    libc::MS_REMOUNT | libc::MS_BIND | libc::MS_RDONLY,
                );
                status_lines.push("[+] Mounted /vendor (bind /data/vendor)".to_string());
                vendor_mounted = true;
            }
        } else if std::path::Path::new(dir).exists() {
            status_lines.push("[!] /data/vendor exists but has no build.prop".to_string());
        }
    }

    if !vendor_mounted {
        status_lines.push(
            "[!] no /vendor: no p49, no /data/vendor.img, no /data/vendor".to_string(),
        );
        sys::log_kmsg(
            "VENDOR: this device has no vendor partition (non-Treble); push vendor.img to \
             /data/vendor.img or unzip the blobs to /data/vendor/ and reboot",
        );
    }
    draw_status(&status_lines);
    stage("vendor_ready");

    // 5. Inspect Android 16 init binary architecture
    let init_path = "/system_root/system/bin/init";
    if let Ok(mut f) = File::open(init_path) {
        let mut header = [0u8; 20];
        if f.read_exact(&mut header).is_ok() {
            let is_elf = &header[0..4] == b"\x7fELF";
            let elf_class = header[4]; // 1 = 32-bit, 2 = 64-bit
            let machine = u16::from_le_bytes([header[18], header[19]]);
            
            sys::log_kmsg(&format!("Init binary: is_elf={}, class={}, machine=0x{:04x}", is_elf, elf_class, machine));
            if elf_class == 2 {
                status_lines.push("[*] Target Init: ELF64 AArch64 (ARMv8)".to_string());
                status_lines.push("[*] Current Kernel: Linux ARM64 (64-bit)".to_string());
            } else {
                status_lines.push("[*] Target Init: ELF32 ARMv7".to_string());
            }
        }
    } else {
        status_lines.push("[!] /system_root/system/bin/init not found!".to_string());
    }
    draw_status(&status_lines);

    // Bind mount virtual filesystems into /system_root
    let _ = std::fs::create_dir_all("/system_root/proc");
    let _ = std::fs::create_dir_all("/system_root/sys");
    let _ = std::fs::create_dir_all("/system_root/sys/fs/selinux");
    let _ = std::fs::create_dir_all("/system_root/dev");
    let _ = std::fs::create_dir_all("/system_root/data");
    let _ = std::fs::create_dir_all("/system_root/mnt");
    let _ = std::fs::create_dir_all("/system_root/apex");
    let _ = std::fs::create_dir_all("/system_root/linkerconfig");
    let _ = std::fs::create_dir_all("/system_root/debug_ramdisk");

    mount("/proc", "/system_root/proc", "none", libc::MS_BIND);
    mount("/sys", "/system_root/sys", "none", libc::MS_BIND | libc::MS_REC);
    mount("selinuxfs", "/system_root/sys/fs/selinux", "selinuxfs", 0);

    // Initialize LCD backlight brightness to max (365)
    let _ = std::fs::write("/sys/class/leds/lcd-backlight/brightness", "365\n");
    let _ = std::fs::write("/system_root/sys/class/leds/lcd-backlight/brightness", "365\n");
    unsafe {
        let bl_c = CString::new("/sys/class/leds/lcd-backlight/brightness").unwrap();
        libc::chmod(bl_c.as_ptr(), 0o666);
    }
    sys::log_kmsg("Initialized LCD backlight brightness to 365");

    // Directly mount dedicated tmpfs on /system_root/dev
    mount_with_opts("tmpfs", "/system_root/dev", "tmpfs", libc::MS_NOSUID, "mode=0755");
    let _ = std::fs::create_dir_all("/system_root/dev/pts");
    mount("devpts", "/system_root/dev/pts", "devpts", 0);
    let _ = std::fs::create_dir_all("/system_root/dev/socket");
    let _ = std::fs::create_dir_all("/system_root/dev/__properties__");
    unsafe {
        let prop_c = CString::new("/system_root/dev/__properties__").unwrap();
        libc::chmod(prop_c.as_ptr(), 0o777);
    }

    // Populate all character and block device nodes inside /system_root/dev
    let _ = std::fs::create_dir_all("/system_root/dev/block");
    let _ = std::fs::create_dir_all("/system_root/dev/block/bootdevice/by-name");

    ensure_nod("/system_root/dev/null", libc::S_IFCHR | 0o666, 1, 3);
    ensure_nod("/system_root/dev/zero", libc::S_IFCHR | 0o666, 1, 5);
    ensure_nod("/system_root/dev/full", libc::S_IFCHR | 0o666, 1, 7);
    ensure_nod("/system_root/dev/random", libc::S_IFCHR | 0o666, 1, 8);
    ensure_nod("/system_root/dev/urandom", libc::S_IFCHR | 0o666, 1, 9);
    ensure_nod("/system_root/dev/console", libc::S_IFCHR | 0o600, 5, 1);
    ensure_nod("/system_root/dev/kmsg", libc::S_IFCHR | 0o600, 1, 11);
    ensure_nod("/system_root/dev/ptmx", libc::S_IFCHR | 0o666, 5, 2);
    ensure_nod("/system_root/dev/tty", libc::S_IFCHR | 0o666, 5, 0);

    // Populate character devices from all /sys/class subsystems (qseecom, kgsl, misc, etc.)
    if let Ok(classes) = std::fs::read_dir("/sys/class") {
        for cls in classes.flatten() {
            if let Ok(entries) = std::fs::read_dir(cls.path()) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let dev_path = entry.path().join("dev");
                    if let Ok(content) = std::fs::read_to_string(&dev_path) {
                        let parts: Vec<&str> = content.trim().split(':').collect();
                        if parts.len() == 2 {
                            let maj: u32 = parts[0].parse().unwrap_or(0);
                            let min: u32 = parts[1].parse().unwrap_or(0);
                            if maj > 0 && !name.starts_with("loop") && !name.starts_with("mmcblk") && !name.starts_with("dm-") && !name.starts_with("ram") {
                                ensure_nod(&format!("/dev/{}", name), libc::S_IFCHR | 0o666, maj, min);
                                ensure_nod(&format!("/system_root/dev/{}", name), libc::S_IFCHR | 0o666, maj, min);
                            }
                        }
                    }
                }
            }
        }
    }
    ensure_nod("/dev/qseecom", libc::S_IFCHR | 0o666, 240, 0);
    ensure_nod("/system_root/dev/qseecom", libc::S_IFCHR | 0o666, 240, 0);
    ensure_nod("/dev/kgsl-3d0", libc::S_IFCHR | 0o666, 241, 0);
    ensure_nod("/system_root/dev/kgsl-3d0", libc::S_IFCHR | 0o666, 241, 0);
    ensure_nod("/dev/ion", libc::S_IFCHR | 0o666, 10, 95);
    ensure_nod("/system_root/dev/ion", libc::S_IFCHR | 0o666, 10, 95);
    let _ = std::fs::create_dir_all("/dev/graphics");
    let _ = std::fs::create_dir_all("/system_root/dev/graphics");
    ensure_nod("/dev/graphics/fb0", libc::S_IFCHR | 0o666, 29, 0);
    ensure_nod("/system_root/dev/graphics/fb0", libc::S_IFCHR | 0o666, 29, 0);
    sys::log_kmsg("Populated character devices from /sys/class (qseecom, kgsl, ion, fb0, binder, etc.)");

    // Ensure character device-mapper node exists
    ensure_nod("/dev/device-mapper", libc::S_IFCHR | 0o600, 10, 236);
    ensure_nod("/system_root/dev/device-mapper", libc::S_IFCHR | 0o600, 10, 236);
    let _ = std::fs::create_dir_all("/dev/mapper");
    let _ = std::fs::create_dir_all("/dev/block/mapper");
    let _ = std::fs::create_dir_all("/system_root/dev/mapper");
    let _ = std::fs::create_dir_all("/system_root/dev/block/mapper");
    ensure_nod("/dev/mapper/control", libc::S_IFCHR | 0o600, 10, 236);
    ensure_nod("/system_root/dev/mapper/control", libc::S_IFCHR | 0o600, 10, 236);

    // Pre-create loop devices 0..63 and device-mapper block devices 0..63 (major 253)
    for i in 0..64 {
        ensure_nod(&format!("/dev/block/loop{}", i), libc::S_IFBLK | 0o660, 7, i);
        ensure_nod(&format!("/dev/loop{}", i), libc::S_IFBLK | 0o660, 7, i);
        ensure_nod(&format!("/system_root/dev/block/loop{}", i), libc::S_IFBLK | 0o660, 7, i);
        ensure_nod(&format!("/system_root/dev/loop{}", i), libc::S_IFBLK | 0o660, 7, i);
    }
    for i in 0..64 {
        ensure_nod(&format!("/dev/block/dm-{}", i), libc::S_IFBLK | 0o660, 253, i);
        ensure_nod(&format!("/dev/dm-{}", i), libc::S_IFBLK | 0o660, 253, i);
        ensure_nod(&format!("/system_root/dev/block/dm-{}", i), libc::S_IFBLK | 0o660, 253, i);
        ensure_nod(&format!("/system_root/dev/dm-{}", i), libc::S_IFBLK | 0o660, 253, i);
    }
    ensure_nod("/system_root/dev/block/zram0", libc::S_IFBLK | 0o660, 254, 0);
    ensure_nod("/system_root/dev/zram0", libc::S_IFBLK | 0o660, 254, 0);

    // Pre-create graphics and input devices
    let _ = std::fs::create_dir_all("/system_root/dev/graphics");
    ensure_nod("/system_root/dev/graphics/fb0", libc::S_IFCHR | 0o660, 29, 0);
    ensure_nod("/system_root/dev/graphics/fb1", libc::S_IFCHR | 0o660, 29, 1);
    let _ = std::fs::create_dir_all("/system_root/dev/input");
    for i in 0..16 {
        ensure_nod(&format!("/system_root/dev/input/event{}", i), libc::S_IFCHR | 0o660, 13, 64 + i);
    }

    // Dynamically discover and populate all eMMC partitions
    if let Ok(entries) = std::fs::read_dir("/sys/class/block") {
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !file_name.starts_with("mmcblk0p") {
                continue;
            }
            let uevent_path = entry.path().join("uevent");
            if let Ok(content) = std::fs::read_to_string(&uevent_path) {
                let mut major = 0u32;
                let mut minor = 0u32;
                let mut partname = String::new();
                for line in content.lines() {
                    if let Some(val) = line.strip_prefix("MAJOR=") {
                        major = val.parse().unwrap_or(0);
                    } else if let Some(val) = line.strip_prefix("MINOR=") {
                        minor = val.parse().unwrap_or(0);
                    } else if let Some(val) = line.strip_prefix("PARTNAME=") {
                        partname = val.to_string();
                    }
                }
                if major > 0 {
                    let dev_node = format!("/dev/block/{}", file_name);
                    let sys_dev_node = format!("/system_root/dev/block/{}", file_name);
                    ensure_nod(&dev_node, libc::S_IFBLK | 0o660, major, minor);
                    ensure_nod(&sys_dev_node, libc::S_IFBLK | 0o660, major, minor);

                    if !partname.is_empty() {
                        let link1 = format!("/dev/block/bootdevice/by-name/{}", partname);
                        let link2 = format!("/system_root/dev/block/bootdevice/by-name/{}", partname);
                        let _ = std::os::unix::fs::symlink(&dev_node, &link1);
                        let _ = std::os::unix::fs::symlink(&dev_node, &link2);
                    }
                }
            }
        }
    }
    sys::log_kmsg("Populated all partition block nodes and by-name symlinks.");
    mirror_partition_paths("");
    mirror_partition_paths("/system_root");

    mount("/data", "/system_root/data", "none", libc::MS_BIND);
    mount_with_opts("tmpfs", "/system_root/mnt", "tmpfs", libc::MS_NOSUID, "mode=0755");
    mount_with_opts("tmpfs", "/system_root/apex", "tmpfs", libc::MS_NOSUID, "mode=0755");

    // bionic/ART/VNDK live in APEX packages of an Android 11+ system image, so
    // they must be mounted before anything can be executed from /system/bin.
    let (apex_ok, apex_failed) = mount_system_apexes("/system_root");
    status_lines.push(format!(
        "[{}] APEX mounted: {} ok, {} failed",
        if apex_failed == 0 { "+" } else { "!" },
        apex_ok,
        apex_failed
    ));
    draw_status(&status_lines);
    stage("apex_mounted");

    // Pre-mount /data/runtime_apex into /apex/com.android.runtime (fallback only:
    // skip it when the real com.android.runtime APEX was mounted above, so the
    // stale copy in /data cannot shadow the image's own bionic/ART).
    let _ = std::fs::create_dir_all("/system_root/apex/com.android.runtime");
    let runtime_apex_live = std::path::Path::new("/system_root/apex/com.android.runtime/bin").exists();
    if runtime_apex_live {
        sys::log_kmsg("APEX: com.android.runtime mounted from /system/apex, skipping /data copy");
    }
    if !runtime_apex_live && std::path::Path::new("/data/runtime_apex").exists() {
        let mounted_apex = mount("/data/runtime_apex", "/system_root/apex/com.android.runtime", "none", libc::MS_BIND | libc::MS_REC);
        sys::log_kmsg(&format!("Pre-mounted /data/runtime_apex to /apex/com.android.runtime: {}", mounted_apex));
    }

    // Pre-mount /data/com.android.runtime.apex over /system/apex/com.android.runtime.apex
    let runtime_apex_src = "/data/com.android.runtime.apex";
    let runtime_apex_dst = "/system_root/system/apex/com.android.runtime.apex";
    if std::path::Path::new(runtime_apex_src).exists() && std::path::Path::new(runtime_apex_dst).exists() {
        let mounted_rt_apex = mount(runtime_apex_src, runtime_apex_dst, "none", libc::MS_BIND);
        sys::log_kmsg(&format!("Pre-mounted /data/com.android.runtime.apex over /system/apex/com.android.runtime.apex: {}", mounted_rt_apex));
    }

    // Pre-mount /data/vndk28_apex into /apex/com.android.vndk.v28
    let _ = std::fs::create_dir_all("/system_root/apex/com.android.vndk.v28");
    let vndk_live = std::path::Path::new("/system_root/apex/com.android.vndk.v28/lib64").exists()
        || std::path::Path::new("/system_root/apex/com.android.vndk.v28/lib").exists();
    if !vndk_live && std::path::Path::new("/data/vndk28_apex").exists() {
        let mounted_vndk = mount("/data/vndk28_apex", "/system_root/apex/com.android.vndk.v28", "none", libc::MS_BIND | libc::MS_REC);
        sys::log_kmsg(&format!("Pre-mounted /data/vndk28_apex to /apex/com.android.vndk.v28: {}", mounted_vndk));
    }

    mount_with_opts("tmpfs", "/system_root/linkerconfig", "tmpfs", libc::MS_NOSUID, "mode=0755");
    mount_with_opts("tmpfs", "/system_root/metadata", "tmpfs", libc::MS_NOSUID, "mode=0755");
    mount_with_opts("tmpfs", "/system_root/debug_ramdisk", "tmpfs", libc::MS_NOSUID, "mode=0755");
    mount_with_opts("tmpfs", "/system_root/second_stage_resources", "tmpfs", libc::MS_NOSUID, "mode=0755");
    mount_with_opts("tmpfs", "/system_root/tmp", "tmpfs", libc::MS_NOSUID, "mode=0777");

    // Mount essential Qualcomm hardware partitions for TrustZone/modem/crypto
    let _ = std::fs::create_dir_all("/system_root/firmware");
    let _ = std::fs::create_dir_all("/system_root/firmware-modem");
    let _ = std::fs::create_dir_all("/system_root/persist");
    let _ = std::fs::create_dir_all("/system_root/efs");
    let _ = std::fs::create_dir_all("/system_root/dsp");

    mount("/dev/block/bootdevice/by-name/apnhlos", "/system_root/firmware", "vfat", libc::MS_RDONLY);
    mount("/dev/block/bootdevice/by-name/apnhlos", "/system_root/firmware-modem", "vfat", libc::MS_RDONLY);
    mount("/dev/block/bootdevice/by-name/persist", "/system_root/persist", "ext4", 0);
    mount("/dev/block/bootdevice/by-name/efs", "/system_root/efs", "ext4", 0);
    mount("/dev/block/bootdevice/by-name/dsp", "/system_root/dsp", "ext4", libc::MS_RDONLY);
    sys::log_kmsg("Mounted /firmware, /persist, /efs, /dsp partitions");

    // Copy adbd and sh into system_root so ADB rescue shell is available
    let _ = std::fs::create_dir_all("/system_root/sbin");
    let _ = std::fs::create_dir_all("/system_root/bin");
    if std::path::Path::new("/sbin/adbd").exists() {
        let _ = std::fs::copy("/sbin/adbd", "/system_root/sbin/adbd");
        let _ = std::fs::copy("/sbin/adbd", "/system_root/bin/adbd");
    }
    if std::path::Path::new("/sbin/sh").exists() {
        let _ = std::fs::copy("/sbin/sh", "/system_root/sbin/sh");
        let _ = std::fs::copy("/sbin/sh", "/system_root/bin/sh");
    }

    // Ensure all APEX and runtime directories exist
    let _ = std::fs::create_dir_all("/system_root/bootstrap-apex");
    let _ = std::fs::create_dir_all("/system_root/apex");
    let _ = std::fs::create_dir_all("/system_root/linkerconfig");

    // Make rootfs private to allow mount moving
    mount("none", "/", "none", libc::MS_REC | libc::MS_PRIVATE);

    // Neutralize BoringSSL self-test to prevent reboot_on_failure
    let empty_rc = "/system_root/tmp/empty.rc";
    let _ = std::fs::write(empty_rc, "# Disabled\n");
    let boringssl_rcs = [
        "/system_root/system/etc/init/hw/init.boringssl.zygote64_32.rc",
        "/system_root/system/etc/init/hw/init.boringssl.zygote64.rc",
        "/system_root/system/etc/init/hw/init.boringssl.zygote32.rc",
        "/system_root/system/etc/init/hw/init.boringssl.no_zygote.rc",
    ];
    for rc in &boringssl_rcs {
        if std::path::Path::new(rc).exists() {
            mount(empty_rc, rc, "none", libc::MS_BIND);
        }
    }

    let drm_rc = "/system_root/vendor/etc/init/android.hardware.drm@1.0-service.rc";
    if std::path::Path::new(drm_rc).exists() {
        mount(empty_rc, drm_rc, "none", libc::MS_BIND);
        sys::log_kmsg("Disabled crashing vendor drm@1.0-service");
    }

    let true_bin = "/bin/true_bin";
    if std::path::Path::new(true_bin).exists() {
        let dummy_bins = [
            "/system_root/system/bin/boringssl_self_test32",
            "/system_root/system/bin/boringssl_self_test64",
            "/system_root/system/bin/bpfloader",
            "/system_root/system/bin/netbpfload",
        ];
        for b in &dummy_bins {
            if std::path::Path::new(b).exists() {
                mount(true_bin, b, "none", libc::MS_BIND);
            }
        }
    }

    let patch_file = |src_path: &str, replacements: &[(&str, &str)], tag: &str| {
        if std::path::Path::new(src_path).exists() {
            if let Ok(mut content) = std::fs::read_to_string(src_path) {
                for &(find_str, repl_str) in replacements {
                    content = content.replace(find_str, repl_str);
                }
                let tmp = format!("/system_root/tmp/tmp_{}.rc", tag);
                if std::fs::write(&tmp, content).is_ok() {
                    mount(&tmp, src_path, "none", libc::MS_BIND);
                    sys::log_kmsg(&format!("Patched {}: applied {} replacements (tag={})", src_path, replacements.len(), tag));
                }
            }
        }
    };

    // Neutralize reboot triggers across critical services
    patch_file(
        "/system_root/system/etc/init/hw/init.rc",
        &[
            ("reboot_on_failure", "# reboot_on_failure"),
            ("exec_start boringssl_self_test", "# exec_start boringssl_self_test"),
            ("exec_start bpfloader", "# exec_start bpfloader"),
            ("wait_for_prop keystore.module_hash.sent true", "# wait_for_prop keystore.module_hash.sent true"),
            ("wait_for_prop odsign.key.done 1", "# wait_for_prop odsign.key.done 1"),
            ("wait_for_prop odsign.verification.done 1", "# wait_for_prop odsign.verification.done 1"),
            ("exec - system system -- /system/bin/vdc keymaster earlyBootEnded\n", "# exec - system system -- /system/bin/vdc keymaster earlyBootEnded\n"),
            ("mkdir /dev/net 0755 root root\n", "mkdir /dev/net 0755 root root\n    mkdir /dev/shm 0777 system system\n"),
            ("class_start early_hal\n", "class_start early_hal\n    start qseecomd\n"),
            ("class_start core\n", "class_start core\n    class_start main\n    class_start late_start\n"),
            ("on property:sys.boot_completed=1\n", "on property:sys.boot_completed=1\n    write /data/boot_completed 1\n    write /sys/class/leds/lcd-backlight/brightness 365\n    write /sys/class/graphics/fb0/blank 0\n"),
        ],
        "init_rc",
    );
    patch_file(
        "/system_root/vendor/etc/init/hw/init.target.rc",
        &[
            ("service qseecomd /vendor/bin/qseecomd\n   class core", "service qseecomd /vendor/bin/qseecomd\n   class early_hal"),
            ("service adsprpcd /system/vendor/bin/adsprpcd\n    class main", "service adsprpcd /system/vendor/bin/adsprpcd\n    class main\n    disabled"),
            ("service qcamerasvr /system/vendor/bin/mm-qcamera-daemon\n    class late_start", "service qcamerasvr /system/vendor/bin/mm-qcamera-daemon\n    class late_start\n    disabled"),
            ("on property:init.svc.qcamerasvr=running\n    restart media", "# on property:init.svc.qcamerasvr=running\n    # restart media"),
        ],
        "qseecomd_early",
    );
    patch_file(
        "/system_root/vendor/etc/init/hw/init.qcom.rc",
        &[
            (
                "on property:init.svc.surfaceflinger=restarting\n    stop vendor.hwcomposer-2-1\n    start vendor.hwcomposer-2-1",
                "on property:init.svc.surfaceflinger=restarting\n    # stop vendor.hwcomposer-2-1\n    # start vendor.hwcomposer-2-1",
            ),
            ("service loc_launcher /system/vendor/bin/loc_launcher", "service loc_launcher /system/vendor/bin/loc_launcher\n    disabled"),
        ],
        "qcom_no_hwc_kill",
    );
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.camera.provider@2.4-service.rc",
        &[
            ("service vendor.camera-provider-2-4 /vendor/bin/hw/android.hardware.camera.provider@2.4-service\n    class hal", "service vendor.camera-provider-2-4 /vendor/bin/hw/android.hardware.camera.provider@2.4-service\n    class hal\n    disabled"),
        ],
        "camera_provider_disable",
    );
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.bluetooth@1.0-service-qti.rc",
        &[
            ("service vendor.bluetooth-1-0-qti /vendor/bin/hw/android.hardware.bluetooth@1.0-service-qti\n    class hal", "service vendor.bluetooth-1-0-qti /vendor/bin/hw/android.hardware.bluetooth@1.0-service-qti\n    class hal\n    disabled"),
        ],
        "bt_disable",
    );
    patch_file(
        "/system_root/vendor/etc/init/init.vendor.rilchip.rc",
        &[
            ("class main", "class main\n    disabled"),
        ],
        "ril_disable",
    );
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.audio@2.0-service.rc",
        &[("class hal", "class hal\n    disabled")],
        "audio_disable",
    );
    patch_file("/system_root/system/etc/init/apexd.rc", &[("reboot_on_failure", "# reboot_on_failure")], "apexd");
    patch_file("/system_root/system/etc/init/keystore2.rc", &[("\n    critical", "\n    # critical")], "keystore2");
    patch_file("/system_root/system/etc/init/vold.rc", &[("reboot_on_failure", "# reboot_on_failure")], "vold");
    patch_file(
        "/system_root/system/etc/init/servicemanager.rc",
        &[
            ("\n    critical\n", "\n    # critical\n"),
            (
                "onrestart class_restart --only-enabled main",
                "# onrestart class_restart --only-enabled main",
            ),
        ],
        "sm",
    );
    patch_file("/system_root/system/etc/init/lmkd.rc", &[("\n    critical", "\n    # critical")], "lmkd");
    patch_file(
        "/system_root/system/etc/init/hw/init.zygote64.rc",
        &[
            ("priority -20\n", "priority -20\n    stdio_to_kmsg\n    setenv BOOTCLASSPATH /apex/com.android.art/javalib/core-oj.jar:/apex/com.android.art/javalib/core-libart.jar:/apex/com.android.art/javalib/okhttp.jar:/apex/com.android.art/javalib/bouncycastle.jar:/apex/com.android.art/javalib/apache-xml.jar:/system/framework/framework.jar:/system/framework/framework-graphics.jar:/system/framework/framework-location.jar:/system/framework/ext.jar:/system/framework/telephony-common.jar:/system/framework/voip-common.jar:/system/framework/ims-common.jar:/system/framework/framework-ondeviceintelligence-platform.jar:/apex/com.android.i18n/javalib/core-icu4j.jar:/apex/com.android.adservices/javalib/framework-adservices.jar:/apex/com.android.adservices/javalib/framework-sdksandbox.jar:/apex/com.android.appsearch/javalib/framework-appsearch.jar:/apex/com.android.bt/javalib/framework-bluetooth.jar:/apex/com.android.configinfrastructure/javalib/framework-configinfrastructure.jar:/apex/com.android.conscrypt/javalib/conscrypt.jar:/apex/com.android.crashrecovery/javalib/framework-crashrecovery.jar:/apex/com.android.devicelock/javalib/framework-devicelock.jar:/apex/com.android.healthfitness/javalib/framework-healthfitness.jar:/apex/com.android.ipsec/javalib/android.net.ipsec.ike.jar:/apex/com.android.media/javalib/updatable-media.jar:/apex/com.android.mediaprovider/javalib/framework-mediaprovider.jar:/apex/com.android.mediaprovider/javalib/framework-pdf.jar:/apex/com.android.mediaprovider/javalib/framework-pdf-v.jar:/apex/com.android.mediaprovider/javalib/framework-photopicker.jar:/apex/com.android.nfcservices/javalib/framework-nfc.jar:/apex/com.android.ondevicepersonalization/javalib/framework-ondevicepersonalization.jar:/apex/com.android.os.statsd/javalib/framework-statsd.jar:/apex/com.android.permission/javalib/framework-permission.jar:/apex/com.android.permission/javalib/framework-permission-s.jar:/apex/com.android.profiling/javalib/framework-profiling.jar:/apex/com.android.scheduling/javalib/framework-scheduling.jar:/apex/com.android.sdkext/javalib/framework-sdkextensions.jar:/apex/com.android.tethering/javalib/framework-connectivity.jar:/apex/com.android.tethering/javalib/framework-connectivity-b.jar:/apex/com.android.tethering/javalib/framework-connectivity-t.jar:/apex/com.android.tethering/javalib/framework-tethering.jar:/apex/com.android.uwb/javalib/framework-ranging.jar:/apex/com.android.uwb/javalib/framework-uwb.jar:/apex/com.android.virt/javalib/framework-virtualization.jar:/apex/com.android.wifi/javalib/framework-wifi.jar\n    setenv DEX2OATBOOTCLASSPATH /apex/com.android.art/javalib/core-oj.jar:/apex/com.android.art/javalib/core-libart.jar:/apex/com.android.art/javalib/okhttp.jar:/apex/com.android.art/javalib/bouncycastle.jar:/apex/com.android.art/javalib/apache-xml.jar:/system/framework/framework.jar:/system/framework/framework-graphics.jar:/system/framework/framework-location.jar:/system/framework/ext.jar:/system/framework/telephony-common.jar:/system/framework/voip-common.jar:/system/framework/ims-common.jar:/system/framework/framework-ondeviceintelligence-platform.jar:/apex/com.android.i18n/javalib/core-icu4j.jar\n    setenv SYSTEMSERVERCLASSPATH /system/framework/com.android.location.provider.jar:/system/framework/services.jar:/apex/com.android.adservices/javalib/service-adservices.jar:/apex/com.android.adservices/javalib/service-sdksandbox.jar:/apex/com.android.appsearch/javalib/service-appsearch.jar:/apex/com.android.art/javalib/service-art.jar:/apex/com.android.compos/javalib/service-compos.jar:/apex/com.android.configinfrastructure/javalib/service-configinfrastructure.jar:/apex/com.android.crashrecovery/javalib/service-crashrecovery.jar:/apex/com.android.healthfitness/javalib/service-healthfitness.jar:/apex/com.android.media/javalib/service-media-s.jar:/apex/com.android.ondevicepersonalization/javalib/service-ondevicepersonalization.jar:/apex/com.android.permission/javalib/service-permission.jar:/apex/com.android.rkpd/javalib/service-rkp.jar:/apex/com.android.virt/javalib/service-virtualization.jar\n    setenv STANDALONE_SYSTEMSERVER_JARS /apex/com.android.bt/javalib/service-bluetooth.jar:/apex/com.android.devicelock/javalib/service-devicelock.jar:/apex/com.android.os.statsd/javalib/service-statsd.jar:/apex/com.android.profiling/javalib/service-profiling.jar:/apex/com.android.scheduling/javalib/service-scheduling.jar:/apex/com.android.tethering/javalib/service-connectivity.jar:/apex/com.android.uwb/javalib/service-uwb.jar:/apex/com.android.uwb/javalib/service-ranging.jar:/apex/com.android.wifi/javalib/service-wifi.jar\n"),
            ("\n    critical", "\n    # critical"),
            ("onrestart restart audioserver", "# onrestart restart audioserver"),
            ("onrestart restart cameraserver", "# onrestart restart cameraserver"),
            ("onrestart restart media", "# onrestart restart media"),
            ("onrestart restart --only-if-running media.tuner", "# onrestart restart --only-if-running media.tuner"),
            ("onrestart restart netd", "# onrestart restart netd"),
            ("onrestart restart wificond", "# onrestart restart wificond"),
        ],
        "zygote64",
    );
    patch_file("/system_root/system/etc/init/hw/init.zygote32.rc", &[("\n    critical", "\n    # critical")], "zygote32");
    patch_file("/system_root/system/etc/init/vndk.rc", &[("start watchdogd-gsi", "# start watchdogd-gsi")], "vndk_wd");
    // Patch vendor fstab to remove duplicate userdata mount that causes busy errors
    if std::path::Path::new("/system_root/vendor/etc/fstab.qcom").exists() {
        if let Ok(content) = std::fs::read_to_string("/system_root/vendor/etc/fstab.qcom") {
            let patched = content.replace("/dev/block/bootdevice/by-name/userdata", "#/dev/block/bootdevice/by-name/userdata");
            let tmp = "/system_root/tmp/fstab.qcom";
            if std::fs::write(tmp, patched).is_ok() {
                mount(tmp, "/system_root/vendor/etc/fstab.qcom", "none", libc::MS_BIND);
                sys::log_kmsg("Patched vendor fstab.qcom: disabled duplicate userdata mount");
            }
        }
    }

    // Neutralize netbpfload.rc completely (incompatible with 3.18 kernel, triggers instant reboot)
    let netbpfload_rc = "/system_root/system/etc/init/netbpfload.rc";
    if std::path::Path::new(netbpfload_rc).exists() {
        mount(empty_rc, netbpfload_rc, "none", libc::MS_BIND);
        sys::log_kmsg("Disabled netbpfload.rc with empty_rc");
    }

    // Neutralize flags_health_check.rc (prevents infinite CPU starvation loop on crashing services)
    let flags_health_rc = "/system_root/system/etc/init/flags_health_check.rc";
    if std::path::Path::new(flags_health_rc).exists() {
        mount(empty_rc, flags_health_rc, "none", libc::MS_BIND);
        sys::log_kmsg("Disabled flags_health_check.rc with empty_rc");
    }

    // Neutralize broken vendor HALs with empty_rc:
    // 1. android.hardware.audio@2.0-service (prevents effect API 2.0 abort)
    // 2. vendor.lineage.touch@1.0-service.samsung (prevents missing lib linker abort)
    // 3. vendor.lineage.trust@1.0-service (prevents missing lib linker abort)
    for rc in &[
        "/system_root/vendor/etc/init/android.hardware.audio@2.0-service.rc",
        "/system_root/vendor/etc/init/vendor.lineage.touch@1.0-service.samsung.rc",
        "/system_root/vendor/etc/init/vendor.lineage.trust@1.0-service.rc",
    ] {
        if std::path::Path::new(rc).exists() {
            mount(empty_rc, *rc, "none", libc::MS_BIND);
            sys::log_kmsg(&format!("Disabled {} with empty_rc", rc));
        }
    }

    // Force pure 64-bit Zygote by bind-mounting init.zygote64.rc over init.zygote64_32.rc
    let zygote64_rc = "/system_root/system/etc/init/hw/init.zygote64.rc";
    let zygote64_32_rc = "/system_root/system/etc/init/hw/init.zygote64_32.rc";
    if std::path::Path::new(zygote64_rc).exists() && std::path::Path::new(zygote64_32_rc).exists() {
        mount(zygote64_rc, zygote64_32_rc, "none", libc::MS_BIND);
        sys::log_kmsg("Bind-mounted init.zygote64.rc over init.zygote64_32.rc (pure 64-bit zygote)");
    }

    // Neutralize netd onrestart triggers so netd cannot kill zygote
    if std::path::Path::new("/system_root/system/etc/init/netd.rc").exists() {
        if let Ok(content) = std::fs::read_to_string("/system_root/system/etc/init/netd.rc") {
            let patched = content
                .replace("onrestart restart zygote\n", "# onrestart restart zygote\n")
                .replace("onrestart restart zygote_secondary\n", "# onrestart restart zygote_secondary\n")
                .replace("updatable\n", "# updatable\n");
            let tmp = "/system_root/tmp/tmp_netd.rc";
            let _ = std::fs::write(tmp, patched);
            mount(tmp, "/system_root/system/etc/init/netd.rc", "none", libc::MS_BIND);
            sys::log_kmsg("Patched netd.rc: disabled onrestart zygote and updatable");
        }
    }

    // Neutralize surfaceflinger onrestart so it cannot kill zygote
    patch_file(
        "/system_root/system/etc/init/surfaceflinger.rc",
        &[("onrestart restart --only-if-running zygote", "# onrestart restart --only-if-running zygote")],
        "sf_no_zygote_kill",
    );

    // Neutralize allocator onrestart so it cannot restart surfaceflinger
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.graphics.allocator@2.0-service.rc",
        &[("onrestart restart surfaceflinger", "# onrestart restart surfaceflinger")],
        "allocator_no_sf_restart",
    );

    // Inject mandatory 64-bit ABI, ANGLE EGL, and Dalvik heap properties into /system/build.prop for app_process64
    if let Ok(content) = std::fs::read_to_string("/system_root/system/build.prop") {
        let mut patched = content;
        patched.push_str("\nro.product.cpu.abilist=arm64-v8a\n");
        patched.push_str("ro.product.cpu.abilist64=arm64-v8a\n");
        patched.push_str("ro.product.cpu.abilist32=\n");
        patched.push_str("ro.product.cpu.abi=arm64-v8a\n");
        patched.push_str("ro.zygote.disable_gl_preload=true\n");
        patched.push_str("ro.hardware.vulkan=pastel\n");
        patched.push_str("ro.cpuvulkan.version=4202752\n");
        patched.push_str("ro.hardware.egl=angle\n");
        patched.push_str("persist.graphics.egl=angle\n");
        patched.push_str("ro.config.avoid_gfx_accel=true\n");
        patched.push_str("ro.adb.secure=0\n");
        patched.push_str("ro.secure=0\n");
        patched.push_str("ro.debuggable=1\n");
        patched.push_str("ro.board.platform=msm8937\n");
        patched.push_str("ro.product.board=MSM8937\n");
        patched.push_str("debug.fdsan=0\n");
        patched.push_str("debug.fdsan.default=0\n");
        patched.push_str("persist.sys.screen_off_timeout=2147483647\n");
        patched.push_str("debug.sf.latch_unsignaled=1\n");
        patched.push_str("debug.renderengine.backend=skiagl\n");
        patched.push_str("debug.renderengine.vulkan=0\n");
        patched.push_str("debug.sf.disable_backpressure=1\n");
        patched.push_str("debug.sf.enable_gl_backpressure=0\n");
        patched.push_str("debug.sf.disable_client_composition_cache=1\n");
        patched.push_str("debug.sf.vsync_reactor=0\n");
        patched.push_str("debug.sf.early_phase_offset_ns=0\n");
        patched.push_str("debug.sf.early_app_phase_offset_ns=0\n");
        patched.push_str("debug.sf.early_gl_phase_offset_ns=0\n");
        patched.push_str("debug.sf.early_gl_app_phase_offset_ns=0\n");
        patched.push_str("debug.sf.hw=0\n");
        patched.push_str("debug.sf.disable_hwc_cursor=1\n");
        patched.push_str("ro.sf.hwc_cursor=0\n");
        patched.push_str("persist.sys.sf.hwc_cursor=0\n");
        patched.push_str("ro.surface_flinger.running_without_sync_framework=true\n");
        patched.push_str("debug.hwui.renderer=skiagl\n");
        patched.push_str("ro.surface_flinger.max_frame_buffer_acquired_buffers=3\n");
        patched.push_str("ro.surface_flinger.use_color_management=false\n");
        patched.push_str("ro.surface_flinger.has_wide_color_display=false\n");
        patched.push_str("ro.surface_flinger.has_HDR_display=false\n");
        patched.push_str("dalvik.vm.dex2oat-filter=verify\n");
        patched.push_str("dalvik.vm.image-dex2oat-filter=verify\n");
        patched.push_str("dalvik.vm.dex2oat-minidebuginfo=false\n");
        patched.push_str("dalvik.vm.boot-dex2oat-threads=2\n");
        patched.push_str("dalvik.vm.dex2oat-threads=2\n");
        patched.push_str("pm.dexopt.boot-complete=verify\n");
        patched.push_str("pm.dexopt.core-app=verify\n");
        patched.push_str("pm.dexopt.bg-dexopt=verify\n");
        patched.push_str("dalvik.vm.heapstartsize=16m\n");
        patched.push_str("dalvik.vm.heapgrowthlimit=192m\n");
        patched.push_str("dalvik.vm.heapsize=384m\n");
        patched.push_str("dalvik.vm.heaptargetutilization=0.75\n");
        patched.push_str("dalvik.vm.heapminfree=2m\n");
        patched.push_str("dalvik.vm.heapmaxfree=16m\n");
        patched.push_str("ro.lockscreen.disable.default=true\n");
        patched.push_str("config.disable_lockscreen=true\n");
        patched.push_str("persist.sys.stayon=7\n");
        patched.push_str("debug.power.stayon=1\n");
        patched.push_str("svc.power.stayon=true\n");
        patched.push_str("lockscreen.disabled=1\n");
        patched.push_str("ro.setupwizard.mode=DISABLED\n");
        patched.push_str("persist.sys.setupwizard=DISABLED\n");
        patched.push_str("init.svc_debug.no_reboot.zygote=true\n");
        patched.push_str("persist.sys.usb.config=adb\n");
        patched.push_str("sys.usb.config=adb\n");
        patched.push_str("sys.usb.configfs=0\n");
        patched.push_str("persist.sys.vndk=28\n");
        patched.push_str("ro.vndk.version=28\n");
        patched.push_str("ro.zygote=zygote64\n");
        patched.push_str("ro.serialno=2c4bceaa\n");
        patched.push_str("ro.boot.serialno=2c4bceaa\n");
        let tmp = "/system_root/tmp/tmp_build.prop";
        let _ = std::fs::write(tmp, patched);
        mount(tmp, "/system_root/system/build.prop", "none", libc::MS_BIND);
        sys::log_kmsg("Patched /system/build.prop with 64-bit ABI, ANGLE EGL, USB adb and Dalvik heap properties");
    }

    // Inject canonical BOOTCLASSPATH and classpaths into /system_root/init.environ.rc
    if let Ok(content) = std::fs::read_to_string("/system_root/init.environ.rc") {
        let mut patched = content;
        patched.push_str("\n    export BOOTCLASSPATH /apex/com.android.art/javalib/core-oj.jar:/apex/com.android.art/javalib/core-libart.jar:/apex/com.android.art/javalib/okhttp.jar:/apex/com.android.art/javalib/bouncycastle.jar:/apex/com.android.art/javalib/apache-xml.jar:/system/framework/framework.jar:/system/framework/framework-graphics.jar:/system/framework/framework-location.jar:/system/framework/ext.jar:/system/framework/telephony-common.jar:/system/framework/voip-common.jar:/system/framework/ims-common.jar:/system/framework/framework-ondeviceintelligence-platform.jar:/apex/com.android.i18n/javalib/core-icu4j.jar:/apex/com.android.adservices/javalib/framework-adservices.jar:/apex/com.android.adservices/javalib/framework-sdksandbox.jar:/apex/com.android.appsearch/javalib/framework-appsearch.jar:/apex/com.android.bt/javalib/framework-bluetooth.jar:/apex/com.android.configinfrastructure/javalib/framework-configinfrastructure.jar:/apex/com.android.conscrypt/javalib/conscrypt.jar:/apex/com.android.crashrecovery/javalib/framework-crashrecovery.jar:/apex/com.android.devicelock/javalib/framework-devicelock.jar:/apex/com.android.healthfitness/javalib/framework-healthfitness.jar:/apex/com.android.ipsec/javalib/android.net.ipsec.ike.jar:/apex/com.android.media/javalib/updatable-media.jar:/apex/com.android.mediaprovider/javalib/framework-mediaprovider.jar:/apex/com.android.mediaprovider/javalib/framework-pdf.jar:/apex/com.android.mediaprovider/javalib/framework-pdf-v.jar:/apex/com.android.mediaprovider/javalib/framework-photopicker.jar:/apex/com.android.nfcservices/javalib/framework-nfc.jar:/apex/com.android.ondevicepersonalization/javalib/framework-ondevicepersonalization.jar:/apex/com.android.os.statsd/javalib/framework-statsd.jar:/apex/com.android.permission/javalib/framework-permission.jar:/apex/com.android.permission/javalib/framework-permission-s.jar:/apex/com.android.profiling/javalib/framework-profiling.jar:/apex/com.android.scheduling/javalib/framework-scheduling.jar:/apex/com.android.sdkext/javalib/framework-sdkextensions.jar:/apex/com.android.tethering/javalib/framework-connectivity.jar:/apex/com.android.tethering/javalib/framework-connectivity-b.jar:/apex/com.android.tethering/javalib/framework-connectivity-t.jar:/apex/com.android.tethering/javalib/framework-tethering.jar:/apex/com.android.uwb/javalib/framework-ranging.jar:/apex/com.android.uwb/javalib/framework-uwb.jar:/apex/com.android.virt/javalib/framework-virtualization.jar:/apex/com.android.wifi/javalib/framework-wifi.jar\n");
        patched.push_str("    export DEX2OATBOOTCLASSPATH /apex/com.android.art/javalib/core-oj.jar:/apex/com.android.art/javalib/core-libart.jar:/apex/com.android.art/javalib/okhttp.jar:/apex/com.android.art/javalib/bouncycastle.jar:/apex/com.android.art/javalib/apache-xml.jar:/system/framework/framework.jar:/system/framework/framework-graphics.jar:/system/framework/framework-location.jar:/system/framework/ext.jar:/system/framework/telephony-common.jar:/system/framework/voip-common.jar:/system/framework/ims-common.jar:/system/framework/framework-ondeviceintelligence-platform.jar:/apex/com.android.i18n/javalib/core-icu4j.jar\n");
        patched.push_str("    export SYSTEMSERVERCLASSPATH /system/framework/com.android.location.provider.jar:/system/framework/services.jar:/apex/com.android.adservices/javalib/service-adservices.jar:/apex/com.android.adservices/javalib/service-sdksandbox.jar:/apex/com.android.appsearch/javalib/service-appsearch.jar:/apex/com.android.art/javalib/service-art.jar:/apex/com.android.compos/javalib/service-compos.jar:/apex/com.android.configinfrastructure/javalib/service-configinfrastructure.jar:/apex/com.android.crashrecovery/javalib/service-crashrecovery.jar:/apex/com.android.healthfitness/javalib/service-healthfitness.jar:/apex/com.android.media/javalib/service-media-s.jar:/apex/com.android.ondevicepersonalization/javalib/service-ondevicepersonalization.jar:/apex/com.android.permission/javalib/service-permission.jar:/apex/com.android.rkpd/javalib/service-rkp.jar:/apex/com.android.virt/javalib/service-virtualization.jar\n");
        patched.push_str("    export STANDALONE_SYSTEMSERVER_JARS /apex/com.android.bt/javalib/service-bluetooth.jar:/apex/com.android.devicelock/javalib/service-devicelock.jar:/apex/com.android.os.statsd/javalib/service-statsd.jar:/apex/com.android.profiling/javalib/service-profiling.jar:/apex/com.android.scheduling/javalib/service-scheduling.jar:/apex/com.android.tethering/javalib/service-connectivity.jar:/apex/com.android.uwb/javalib/service-uwb.jar:/apex/com.android.uwb/javalib/service-ranging.jar:/apex/com.android.wifi/javalib/service-wifi.jar\n");
        let tmp = "/system_root/tmp/tmp_init_environ.rc";
        let _ = std::fs::write(tmp, patched);
        mount(tmp, "/system_root/init.environ.rc", "none", libc::MS_BIND);
        sys::log_kmsg("Patched /init.environ.rc with canonical BOOTCLASSPATH on early-init");
    }

    // Skip 18,454 class preloads on low-RAM device for instant Zygote boot
    let empty_preloaded = "/system_root/tmp/empty_preloaded";
    if std::fs::write(empty_preloaded, "").is_ok() {
        mount(empty_preloaded, "/system_root/system/etc/preloaded-classes", "none", libc::MS_BIND);
        sys::log_kmsg("Bind-mounted empty file over /system/etc/preloaded-classes (instant Zygote boot)");
    }

    // Patch vendor HAL rc files to declare interfaces for hwservicemanager lazy startup
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.configstore@1.1-service.rc",
        &[(
            "group system\n",
            "group system\n    interface android.hardware.configstore@1.0::ISurfaceFlingerConfigs default\n    interface android.hardware.configstore@1.1::ISurfaceFlingerConfigs default\n",
        )],
        "configstore_iface",
    );
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.memtrack@1.0-service.rc",
        &[(
            "group system\n",
            "group system\n    interface android.hardware.memtrack@1.0::IMemtrack default\n",
        )],
        "memtrack_iface",
    );
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.keymaster@3.0-service.rc",
        &[(
            "group system drmrpc\n",
            "group system drmrpc\n    interface android.hardware.keymaster@3.0::IKeymasterDevice default\n",
        )],
        "keymaster_iface",
    );
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.graphics.composer@2.1-service.rc",
        &[(
            "group graphics drmrpc\n",
            "group graphics drmrpc\n    interface android.hardware.graphics.composer@2.1::IComposer default\n",
        )],
        "composer_iface",
    );
    patch_file(
        "/system_root/vendor/etc/init/android.hardware.graphics.allocator@2.0-service.rc",
        &[(
            "group graphics drmrpc\n",
            "group graphics drmrpc\n    interface android.hardware.graphics.allocator@2.0::IAllocator default\n",
        )],
        "allocator_iface",
    );

    // Patch init.usb.rc to use Samsung 04E8:6860 pure adb (no acm, no teardown!)
    patch_file(
        "/system_root/system/etc/init/hw/init.usb.rc",
        &[
            (
                "on property:sys.usb.config=adb && property:sys.usb.configfs=0\n    write /sys/class/android_usb/android0/enable 0\n    write /sys/class/android_usb/android0/idVendor 18d1\n    write /sys/class/android_usb/android0/idProduct 4EE7\n    write /sys/class/android_usb/android0/functions ${sys.usb.config}\n    write /sys/class/android_usb/android0/enable 1\n    start adbd\n    setprop sys.usb.state ${sys.usb.config}",
                "on property:sys.usb.config=adb && property:sys.usb.configfs=0\n    write /sys/class/android_usb/android0/idVendor 04E8\n    write /sys/class/android_usb/android0/idProduct 6860\n    write /sys/class/android_usb/android0/f_ffs/aliases adb\n    write /sys/class/android_usb/android0/functions ffs\n    write /sys/class/android_usb/android0/enable 1\n    start adbd\n    setprop sys.usb.state adb",
            ),
        ],
        "usb_samsung_adb",
    );

    // Patch SystemServer startMemtrackProxyService in libandroid_servers.so to return immediately (bypasses 66s watchdog hang)
    let libservers_path = "/system_root/system/lib64/libandroid_servers.so";
    if std::path::Path::new(libservers_path).exists() {
        if let Ok(mut data) = std::fs::read(libservers_path) {
            let patch_offset = 0x9c1d0;
            if data.len() > patch_offset + 4 && &data[patch_offset..patch_offset + 4] == b"\xff\x03\x02\xd1" {
                data[patch_offset..patch_offset + 4].copy_from_slice(&[0xc0, 0x03, 0x5f, 0xd6]);
                let tmp = "/system_root/tmp/libandroid_servers.so";
                if std::fs::write(tmp, &data).is_ok() {
                    mount(tmp, libservers_path, "none", libc::MS_BIND);
                    sys::log_kmsg("Patched libandroid_servers.so: startMemtrackProxyService returns immediately");
                }
            } else {
                let pattern = b"\xff\x03\x02\xd1\xfd\x7b\x04\xa9";
                if let Some(pos) = data.windows(pattern.len()).position(|w| w == pattern) {
                    data[pos..pos + 4].copy_from_slice(&[0xc0, 0x03, 0x5f, 0xd6]);
                    let tmp = "/system_root/tmp/libandroid_servers.so";
                    if std::fs::write(tmp, &data).is_ok() {
                        mount(tmp, libservers_path, "none", libc::MS_BIND);
                        sys::log_kmsg(&format!("Patched libandroid_servers.so at 0x{:x}: startMemtrackProxyService returns immediately", pos));
                    }
                }
            }
        }
    }

    // Patch libhidlbase.so:
    // 1. waitForHwService -> ret (bypasses 66s watchdog timeout on missing/slow HALs)
    // 2. Waiter::wait -> ret (bypasses condition_variable wait loop on missing/slow HALs)
    // 3. getRawServiceInternal -> force retry=false (prevents infinite 1s HIDL retry loop)
    let libhidl_path = "/system_root/system/lib64/libhidlbase.so";
    if std::path::Path::new(libhidl_path).exists() {
        if let Ok(mut data) = std::fs::read(libhidl_path) {
            let mut modified = false;
            let wait_offset = 0x64490;
            if data.len() > wait_offset + 4 && &data[wait_offset..wait_offset + 4] == b"\xff\x43\x01\xd1" {
                data[wait_offset..wait_offset + 4].copy_from_slice(&[0xc0, 0x03, 0x5f, 0xd6]); // ret
                modified = true;
            }
            let waiter_wait_offset = 0x64640;
            if data.len() > waiter_wait_offset + 4 && &data[waiter_wait_offset..waiter_wait_offset + 4] == b"\xff\xc3\x01\xd1" {
                data[waiter_wait_offset..waiter_wait_offset + 4].copy_from_slice(&[0xc0, 0x03, 0x5f, 0xd6]); // ret
                modified = true;
            }
            let retry_offset = 0x4bbb4;
            if data.len() > retry_offset + 4 && &data[retry_offset..retry_offset + 4] == b"\xf7\x03\x02\x2a" {
                data[retry_offset..retry_offset + 4].copy_from_slice(&[0xf7, 0x03, 0x1f, 0x2a]); // mov w23, wzr
                modified = true;
            }
            if modified {
                let tmp = "/system_root/tmp/libhidlbase.so";
                if std::fs::write(tmp, &data).is_ok() {
                    mount(tmp, libhidl_path, "none", libc::MS_BIND);
                    sys::log_kmsg("Patched libhidlbase.so: waitForHwService & Waiter::wait return ret (0ms) & retry=false");
                }
            }
        }
    }

    // Patch /vendor/bin/time_daemon:
    // Mount /data/time_daemon on /system_root/vendor/bin/time_daemon
    let time_daemon_path = "/system_root/vendor/bin/time_daemon";
    let data_td = "/data/time_daemon";
    if std::path::Path::new(data_td).exists() {
        mount(data_td, time_daemon_path, "none", libc::MS_BIND);
        sys::log_kmsg("Mounted /data/time_daemon on /vendor/bin/time_daemon (bind)");
    } else if std::path::Path::new(time_daemon_path).exists() {
        if let Ok(mut data) = std::fs::read(time_daemon_path) {
            let entry_offset = 0x29a8;
            if data.len() > entry_offset + 4 && &data[entry_offset..entry_offset + 4] == b"\x2d\xe9\xf0\x4f" {
                data[entry_offset..entry_offset + 4].copy_from_slice(&[0x00, 0x20, 0x70, 0x47]); // movs r0, #0; bx lr
                if std::fs::write(data_td, &data).is_ok() {
                    let _ = std::process::Command::new("/bin/chmod").args(&["755", data_td]).status();
                    let ctx = CString::new("u:object_r:time_daemon_exec:s0").unwrap();
                    let attr = CString::new("security.selinux").unwrap();
                    let c_tmp = CString::new(data_td).unwrap();
                    let _ = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
                    mount(data_td, time_daemon_path, "none", libc::MS_BIND);
                    sys::log_kmsg("Patched /data/time_daemon: main returns 0 immediately (prevents SIGILL)");
                }
            }
        }
    }

    // Patch /vendor/lib/hw/hwcomposer.msm8937.so:
    // 1. Replace libbfqio.so in DT_NEEDED with libc.so so composer HAL can load
    // 2. Replace android_set_rt_ioprio with sched_yield to prevent dlopen failure
    let hwc_path = "/system_root/vendor/lib/hw/hwcomposer.msm8937.so";
    let data_hwc = "/data/hwcomposer.msm8937.so";
    let hwc_bytes = if std::path::Path::new(data_hwc).exists() {
        std::fs::read(data_hwc).ok()
    } else if std::path::Path::new(hwc_path).exists() {
        std::fs::read(hwc_path).ok()
    } else {
        None
    };

    if let Some(mut data) = hwc_bytes {
        let mut modified = false;
        if let Some(pos) = data.windows(12).position(|w| w == b"libbfqio.so\x00") {
            data[pos..pos + 12].copy_from_slice(b"libc.so\x00\x00\x00\x00\x00");
            modified = true;
        }
        if let Some(pos) = data.windows(22).position(|w| w == b"android_set_rt_ioprio\x00") {
            data[pos..pos + 22].copy_from_slice(b"sched_yield\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00");
            modified = true;
        }
        // 3. Bypass QService::init + defaultServiceManager hang in HWCSession::Init (file offset 0x1658a)
        let qservice_needle = &[0x15, 0xf0, 0x6d, 0xf9, 0x05, 0xa8, 0x15, 0xf0, 0x72, 0xf9];
        if let Some(pos) = data.windows(qservice_needle.len()).position(|w| w == qservice_needle) {
            let patch = [0x00, 0x20, 0xc8, 0xf8, 0xb8, 0x00, 0x00, 0xf0, 0x4c, 0xb8];
            data[pos..pos + 10].copy_from_slice(&patch);
            let mut p = pos + 10;
            while p + 2 <= pos + 162 {
                data[p..p + 2].copy_from_slice(&[0x00, 0xbf]);
                p += 2;
            }
            modified = true;
            sys::log_kmsg("Patched hwcomposer.msm8937.so (bypassed QService hang)");
        }
        if modified || !std::path::Path::new(data_hwc).exists() {
            if std::fs::write(data_hwc, &data).is_ok() {
                let _ = std::process::Command::new("/bin/chmod").args(&["644", data_hwc]).status();
                let ctx = CString::new("u:object_r:vendor_file:s0").unwrap();
                let attr = CString::new("security.selinux").unwrap();
                let c_tmp = CString::new(data_hwc).unwrap();
                let _ = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
                sys::log_kmsg("Patched hwcomposer.msm8937.so (bfqio->libc, ioprio->sched_yield, qservice bypass)");
            }
        }
        mount(data_hwc, hwc_path, "none", libc::MS_BIND);
        mount(data_hwc, "/vendor/lib/hw/hwcomposer.msm8937.so", "none", libc::MS_BIND);
        sys::log_kmsg("Mounted /data/hwcomposer.msm8937.so on vendor hwc (bind)");
    }

    // Mount patched libqservice.so if present
    if std::path::Path::new("/data/libqservice.so").exists() {
        let ctx = CString::new("u:object_r:same_process_hal_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new("/data/libqservice.so").unwrap();
        let _ = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        mount("/data/libqservice.so", "/system_root/vendor/lib/libqservice.so", "none", libc::MS_BIND);
        mount("/data/libqservice.so", "/vendor/lib/libqservice.so", "none", libc::MS_BIND);
        sys::log_kmsg("Mounted /data/libqservice.so on vendor lib (bind)");
    }

    // Mount patched libsdmcore.so (disables hardware cursor to prevent atomic commit errno 22 & async cursor errno 38)
    let sdm_path = "/system_root/vendor/lib/libsdmcore.so";
    let data_sdm = "/data/libsdmcore.so";
    if std::path::Path::new(data_sdm).exists() && std::path::Path::new(sdm_path).exists() {
        let _ = std::process::Command::new("/bin/chmod").args(&["644", data_sdm]).status();
        let ctx = CString::new("u:object_r:vendor_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_sdm).unwrap();
        let _ = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        let c_src = CString::new(data_sdm).unwrap();
        let c_tgt = CString::new(sdm_path).unwrap();
        let _ = unsafe { libc::mount(c_src.as_ptr(), c_tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
        let c_vnd = CString::new("/vendor/lib/libsdmcore.so").unwrap();
        let _ = unsafe { libc::mount(c_src.as_ptr(), c_vnd.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
        sys::log_kmsg("Mounted /data/libsdmcore.so on vendor lib (bind, disabled HW cursor)");
    }

    // Mount patched /data/audioserver to bypass null pointer dereference in AudioFlinger::onFirstRef()
    let as_path = "/system_root/system/bin/audioserver";
    let data_as = "/data/audioserver";
    if std::path::Path::new(data_as).exists() && std::path::Path::new(as_path).exists() {
        let _ = std::process::Command::new("/bin/chmod").args(&["755", data_as]).status();
        let ctx = CString::new("u:object_r:audioserver_exec:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_as).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        let _ = std::process::Command::new("/sbin/chcon").args(&["u:object_r:audioserver_exec:s0", data_as]).status();
        let c_src = CString::new(data_as).unwrap();
        let c_tgt = CString::new(as_path).unwrap();
        let m_ret = unsafe { libc::mount(c_src.as_ptr(), c_tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
        sys::log_kmsg(&format!("Mounted /data/audioserver on {} (bind ret={}, setxattr ret={})", as_path, m_ret, ret));
        let c_sys = CString::new("/system/bin/audioserver").unwrap();
        let m_ret2 = unsafe { libc::mount(c_src.as_ptr(), c_sys.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
        sys::log_kmsg(&format!("Mounted /data/audioserver on /system/bin/audioserver (bind ret={})", m_ret2));
    }

    // Patch /system_root/system/bin/surfaceflinger:
    // 1. Replace RenderEngine::create at 0x4e97b0 with dummy stub returning initialized RenderEngine
    // 2. Patch getMaxTextureSize (0x4ed3cc) -> mov w0, #4096; ret
    // 3. Patch getMaxViewportDims (0x4ed3dc) -> mov w0, #4096; ret
    // 4. Patch destructor ~SkiaGLRenderEngine (0x4f2a2c & 0x4f2abc) -> ret
    // 5. Patch isProtected (0x4ec6b4) & supportsProtectedContent (0x4ed3ec) -> mov w0, wzr; ret
    // 6. Patch chooseEglConfig assert (0x4f2194) -> nop
    // 7. Patch display hotplug asserts (0x45be14, 0x45be30, 0x45be4c) -> nop
    let sf_path = "/system_root/system/bin/surfaceflinger";
    let data_sf = "/data/surfaceflinger";
    if std::path::Path::new(data_sf).exists() {
        let _ = std::process::Command::new("/bin/chmod").args(&["755", data_sf]).status();
        let ctx = CString::new("u:object_r:surfaceflinger_exec:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_sf).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        let _ = std::process::Command::new("/sbin/chcon").args(&["u:object_r:surfaceflinger_exec:s0", data_sf]).status();
        mount(data_sf, sf_path, "none", libc::MS_BIND);
        sys::log_kmsg(&format!("Mounted /data/surfaceflinger on /system/bin/surfaceflinger (bind, setxattr ret={})", ret));
    } else if std::path::Path::new(sf_path).exists() {
        if let Ok(mut data) = std::fs::read(sf_path) {
            let mut modified = false;

            // getMaxTextureSize (0x4ed3cc) -> mov w0, #4096; ret
            let tex_size_off = 0x4ed3cc;
            if data.len() > tex_size_off + 8 && &data[tex_size_off..tex_size_off + 8] == b"\x00\x8c\x40\xf9\x08\x00\x40\xf9" {
                data[tex_size_off..tex_size_off + 8].copy_from_slice(&[0x00, 0x00, 0x82, 0x52, 0xc0, 0x03, 0x5f, 0xd6]);
                modified = true;
            }

            // getMaxViewportDims (0x4ed3dc) -> mov w0, #4096; ret
            let vp_dim_off = 0x4ed3dc;
            if data.len() > vp_dim_off + 8 && &data[vp_dim_off..vp_dim_off + 8] == b"\x00\x8c\x40\xf9\x08\x00\x40\xf9" {
                data[vp_dim_off..vp_dim_off + 8].copy_from_slice(&[0x00, 0x00, 0x82, 0x52, 0xc0, 0x03, 0x5f, 0xd6]);
                modified = true;
            }

            // ~SkiaGLRenderEngine (0x4f2a2c & 0x4f2abc) -> ret
            let dtor1 = 0x4f2a2c;
            if data.len() > dtor1 + 4 && &data[dtor1..dtor1 + 4] == b"\xfd\x7b\xbe\xa9" {
                data[dtor1..dtor1 + 4].copy_from_slice(&[0xc0, 0x03, 0x5f, 0xd6]);
                modified = true;
            }
            let dtor2 = 0x4f2abc;
            if data.len() > dtor2 + 4 && &data[dtor2..dtor2 + 4] == b"\xfd\x7b\xbe\xa9" {
                data[dtor2..dtor2 + 4].copy_from_slice(&[0xc0, 0x03, 0x5f, 0xd6]);
                modified = true;
            }

            // isProtected (0x4ec6b4) -> mov w0, wzr; ret
            let is_prot_off = 0x4ec6b4;
            if data.len() > is_prot_off + 8 && &data[is_prot_off..is_prot_off + 8] == b"\x08\x00\x40\xf9\x01\x59\x40\xf9" {
                data[is_prot_off..is_prot_off + 8].copy_from_slice(&[0xe0, 0x03, 0x1f, 0x2a, 0xc0, 0x03, 0x5f, 0xd6]);
                modified = true;
            }

            // supportsProtectedContent (0x4ed3ec) -> mov w0, wzr; ret
            let supp_prot_off = 0x4ed3ec;
            if data.len() > supp_prot_off + 8 && &data[supp_prot_off..supp_prot_off + 8] == b"\xfd\x7b\xbd\xa9\xf5\x0b\x00\xf9" {
                data[supp_prot_off..supp_prot_off + 8].copy_from_slice(&[0xe0, 0x03, 0x1f, 0x2a, 0xc0, 0x03, 0x5f, 0xd6]);
                modified = true;
            }

            // chooseEglConfig cbnz (0x4f2194) -> nop
            let cbnz_off = 0x4f2194;
            if data.len() > cbnz_off + 4 && &data[cbnz_off..cbnz_off + 4] == b"\x20\x0b\x00\x35" {
                data[cbnz_off..cbnz_off + 4].copy_from_slice(&[0x1f, 0x20, 0x03, 0xd5]); // nop
                modified = true;
            }

            // init display asserts: 0x45be14, 0x45be30, 0x45be4c -> nop
            for &assert_off in &[0x45be14usize, 0x45be30usize, 0x45be4cusize] {
                if data.len() > assert_off + 4 && (data[assert_off + 3] == 0x94) {
                    data[assert_off..assert_off + 4].copy_from_slice(&[0x1f, 0x20, 0x03, 0xd5]); // nop
                    modified = true;
                }
            }

            // 8. primeCache (0x4ec7a8) -> nop
            let prime_off = 0x4ec7a8;
            if data.len() > prime_off + 4 {
                data[prime_off..prime_off + 4].copy_from_slice(&[0x1f, 0x20, 0x03, 0xd5]); // nop
                modified = true;
            }

            // 9. primeShaderCache (0x2ed158) -> ret
            let prime_cache_off = 0x2ed158;
            if data.len() > prime_cache_off + 4 {
                data[prime_cache_off..prime_cache_off + 4].copy_from_slice(&[0xc0, 0x03, 0x5f, 0xd6]); // ret
                modified = true;
            }

            // 10. output buffer gpu writeable assert tbz (0x3dfb54) -> nop
            let gpu_w_off = 0x3dfb54;
            if data.len() > gpu_w_off + 4 {
                data[gpu_w_off..gpu_w_off + 4].copy_from_slice(&[0x1f, 0x20, 0x03, 0xd5]); // nop
                modified = true;
            }

            // 11. GaneshBackendTexture texture creation assert (0x24ab90, 0x24ab94, 0x24ab98) -> clean return (0x24abbc)
            let tex_assert_off = 0x24ab90;
            if data.len() > tex_assert_off + 12 && &data[tex_assert_off..tex_assert_off + 4] == b"\x41\x03\x00\x54" {
                data[tex_assert_off..tex_assert_off + 12].copy_from_slice(&[
                    0x61, 0x01, 0x00, 0x54, // b.ne 0x24abbc
                    0x44, 0x01, 0x00, 0x34, // cbz w4, 0x24abbc
                    0x25, 0x01, 0x00, 0x34, // cbz w5, 0x24abbc
                ]);
                modified = true;
            }

            if modified {
                if std::fs::write(data_sf, &data).is_ok() {
                    let _ = std::process::Command::new("/bin/chmod").args(&["755", data_sf]).status();
                    let ctx = CString::new("u:object_r:surfaceflinger_exec:s0").unwrap();
                    let attr = CString::new("security.selinux").unwrap();
                    let c_tmp = CString::new(data_sf).unwrap();
                    let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
                    let _ = std::process::Command::new("/sbin/chcon").args(&["u:object_r:surfaceflinger_exec:s0", data_sf]).status();
                    mount(data_sf, sf_path, "none", libc::MS_BIND);
                    sys::log_kmsg(&format!("Patched /data/surfaceflinger (setxattr ret={}): safe asserts with real RenderEngine", ret));
                }
            }
        }
    }

    // Verify Vulkan software driver (SwiftShader) in /vendor/lib64/hw
    let vk_pastel = "/system_root/vendor/lib64/hw/vulkan.pastel.so";
    let vk_swift = "/system_root/vendor/lib64/libvk_swiftshader.so";
    if std::path::Path::new(vk_pastel).exists() && std::path::Path::new(vk_swift).exists() {
        sys::log_kmsg("Vulkan SwiftShader driver verified in /vendor/lib64 (pastel, default, qcom)");
    } else {
        sys::log_kmsg("WARNING: Vulkan driver not found in /vendor/lib64");
    }

    // Bind-mount patched libvk_swiftshader.so to eliminate swapchain NULL dereference
    let data_swift = "/data/libvk_swiftshader.so";
    if std::path::Path::new(data_swift).exists() && std::path::Path::new(vk_swift).exists() {
        let _ = std::process::Command::new("/bin/chmod").args(&["644", data_swift]).status();
        let ctx = CString::new("u:object_r:vendor_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_swift).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        let _ = std::process::Command::new("/sbin/chcon").args(&["u:object_r:vendor_file:s0", data_swift]).status();
        let c_src = CString::new(data_swift).unwrap();
        let c_tgt = CString::new(vk_swift).unwrap();
        let m_ret = unsafe { libc::mount(c_src.as_ptr(), c_tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
        sys::log_kmsg(&format!("Mounted /data/libvk_swiftshader.so on /vendor/lib64/libvk_swiftshader.so (bind ret={}, setxattr ret={})", m_ret, ret));
        let c_vnd = CString::new("/vendor/lib64/libvk_swiftshader.so").unwrap();
        let m_ret2 = unsafe { libc::mount(c_src.as_ptr(), c_vnd.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
        sys::log_kmsg(&format!("Mounted /data/libvk_swiftshader.so on /vendor/lib64 (bind ret={})", m_ret2));
    }

    // Bind-mount patched libvulkan.so to prevent device destruction on extension quirks
    let vk_path = "/system_root/system/lib64/libvulkan.so";
    let data_vk = "/data/libvulkan.so";
    if std::path::Path::new(data_vk).exists() && std::path::Path::new(vk_path).exists() {
        let _ = std::process::Command::new("/bin/chmod").args(&["644", data_vk]).status();
        let ctx = CString::new("u:object_r:system_lib_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_vk).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        let _ = std::process::Command::new("/sbin/chcon").args(&["u:object_r:system_lib_file:s0", data_vk]).status();
        let c_src = CString::new(data_vk).unwrap();
        let c_tgt = CString::new(vk_path).unwrap();
        let m_ret = unsafe {
            libc::mount(
                c_src.as_ptr(),
                c_tgt.as_ptr(),
                std::ptr::null(),
                libc::MS_BIND,
                std::ptr::null(),
            )
        };
        sys::log_kmsg(&format!("Mounted /data/libvulkan.so on /system_root/system/lib64/libvulkan.so (bind ret={}, setxattr ret={})", m_ret, ret));
        let c_sys = CString::new("/system/lib64/libvulkan.so").unwrap();
        let m_ret2 = unsafe {
            libc::mount(
                c_src.as_ptr(),
                c_sys.as_ptr(),
                std::ptr::null(),
                libc::MS_BIND,
                std::ptr::null(),
            )
        };
        sys::log_kmsg(&format!("Mounted /data/libvulkan.so on /system/lib64/libvulkan.so (bind ret={})", m_ret2));
    }

    // Patch /system/lib64/libkm_compat.so:
    // Mount /data/libkm_compat.so on /system_root/system/lib64/libkm_compat.so
    let km_compat_path = "/system_root/system/lib64/libkm_compat.so";
    let data_km = "/data/libkm_compat.so";
    if std::path::Path::new(data_km).exists() && std::path::Path::new(km_compat_path).exists() {
        let ctx = CString::new("u:object_r:system_lib_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_km).unwrap();
        let _ = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        mount(data_km, km_compat_path, "none", libc::MS_BIND);
        sys::log_kmsg("Mounted /data/libkm_compat.so on /system/lib64/libkm_compat.so (bind)");
    }

    // Mount /data/libui.so on /system_root/system/lib64/libui.so
    let libui_path = "/system_root/system/lib64/libui.so";
    let data_libui = "/data/libui.so";
    if std::path::Path::new(data_libui).exists() && std::path::Path::new(libui_path).exists() {
        let ctx = CString::new("u:object_r:system_lib_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_libui).unwrap();
        let _ = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        mount(data_libui, libui_path, "none", libc::MS_BIND);
        sys::log_kmsg("Mounted /data/libui.so on /system/lib64/libui.so (bind)");
    }

    // Mount patched /data/libEGL.so on /system_root/system/lib64/libEGL.so
    let libegl_path = "/system_root/system/lib64/libEGL.so";
    let data_libegl = "/data/libEGL.so";
    if std::path::Path::new(data_libegl).exists() && std::path::Path::new(libegl_path).exists() {
        let ctx = CString::new("u:object_r:system_lib_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_libegl).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        mount(data_libegl, libegl_path, "none", libc::MS_BIND);
        sys::log_kmsg(&format!("Mounted /data/libEGL.so on /system/lib64/libEGL.so (bind, setxattr ret={})", ret));
    }

    // Mount patched /data/services.jar on /system/framework/services.jar and mask oat files
    let services_path = "/system_root/system/framework/services.jar";
    let data_services = "/data/services.jar";
    if std::path::Path::new(data_services).exists() && std::path::Path::new(services_path).exists() {
        let ctx = CString::new("u:object_r:system_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_services).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        mount(data_services, services_path, "none", libc::MS_BIND);
        sys::log_kmsg(&format!("Mounted /data/services.jar on /system/framework/services.jar (bind, setxattr ret={})", ret));

        // Mask out pre-compiled odex/vdex/art files so ART uses the patched jar cleanly
        let empty_oat = "/system_root/tmp/empty_oat";
        let _ = std::fs::write(empty_oat, "");
        let c_empty = CString::new(empty_oat).unwrap();
        let _ = unsafe { libc::setxattr(c_empty.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        for oat in &[
            "/system_root/system/framework/oat/arm64/services.odex",
            "/system_root/system/framework/oat/arm64/services.vdex",
            "/system_root/system/framework/oat/arm64/services.art",
        ] {
            if std::path::Path::new(oat).exists() {
                mount(empty_oat, *oat, "none", libc::MS_BIND);
                sys::log_kmsg(&format!("Masked oat file {}", oat));
            }
        }
    }

    // Mount patched /data/framework.jar on /system/framework/framework.jar
    let framework_path = "/system_root/system/framework/framework.jar";
    let data_framework = "/data/framework.jar";
    if std::path::Path::new(data_framework).exists() && std::path::Path::new(framework_path).exists() {
        let ctx = CString::new("u:object_r:system_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_framework).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        mount(data_framework, framework_path, "none", libc::MS_BIND);
        sys::log_kmsg(&format!("Mounted /data/framework.jar on /system/framework/framework.jar (bind, setxattr ret={})", ret));
    }

    // Mount patched /data/libhwui.so on /system_root/system/lib64/libhwui.so
    let libhwui_path = "/system_root/system/lib64/libhwui.so";
    let data_libhwui = "/data/libhwui.so";
    if std::path::Path::new(data_libhwui).exists() && std::path::Path::new(libhwui_path).exists() {
        let ctx = CString::new("u:object_r:system_lib_file:s0").unwrap();
        let attr = CString::new("security.selinux").unwrap();
        let c_tmp = CString::new(data_libhwui).unwrap();
        let ret = unsafe { libc::setxattr(c_tmp.as_ptr(), attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0) };
        mount(data_libhwui, libhwui_path, "none", libc::MS_BIND);
        sys::log_kmsg(&format!("Mounted /data/libhwui.so on /system/lib64/libhwui.so (bind, setxattr ret={})", ret));
    }

    // Note: adbd is located in /apex/com.android.adbd/bin/adbd and is dynamically bind-mounted in the watchdog daemon

    unsafe {
        let test_p = CString::new("/system_root/dev/__properties__/selftest").unwrap();
        let fd = libc::open(test_p.as_ptr(), libc::O_RDWR | libc::O_CREAT | libc::O_CLOEXEC, 0o444);
        if fd >= 0 {
            let ctx = CString::new("u:object_r:default_prop:s0").unwrap();
            let attr = CString::new("security.selinux").unwrap();
            let x_ret = libc::fsetxattr(fd, attr.as_ptr(), ctx.as_ptr() as *const libc::c_void, ctx.to_bytes_with_nul().len(), 0);
            let tr_ret = libc::ftruncate(fd, 0x20000);
            let m_ptr = libc::mmap(std::ptr::null_mut(), 0x20000, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0);
            sys::log_kmsg(&format!("SELFTEST: fd={}, xattr_ret={}, tr_ret={}, mmap_ok={}", fd, x_ret, tr_ret, m_ptr != libc::MAP_FAILED));
            if m_ptr != libc::MAP_FAILED {
                libc::munmap(m_ptr, 0x20000);
            }
            libc::close(fd);
            libc::unlink(test_p.as_ptr());
        } else {
            sys::log_kmsg(&format!("SELFTEST: open failed: {}", std::io::Error::last_os_error()));
        }
    }

    status_lines.push("[*] Chrooting into /system_root and starting /system/bin/init...".to_string());
    draw_status(&status_lines);
    stage("patching_complete_chroot_begin");

    // 6. Attempt execution of Android 16 init
    unsafe {
        // Change directory into /system_root BEFORE moving it
        let sys_root_c = CString::new("/system_root").unwrap();
        if libc::chdir(sys_root_c.as_ptr()) != 0 {
            sys::log_kmsg("chdir /system_root failed!");
        }

        let moved = mount("/system_root", "/", "none", libc::MS_MOVE);
        sys::log_kmsg(&format!("mount /system_root to / (MS_MOVE) result: {}", moved));

        let dot_c = CString::new(".").unwrap();
        if libc::chroot(dot_c.as_ptr()) != 0 {
            sys::log_kmsg("chroot . failed!");
        }
        let root_dir = CString::new("/").unwrap();
        let _ = libc::chdir(root_dir.as_ptr());

        // Background kmsg persistence, live ACM streaming and 85-second watchdog daemon
        let bg_pid = libc::fork();
        if bg_pid == 0 {
            let mut buf = vec![0u8; 4 * 1024 * 1024]; // 4MB log buffer
            let mut elapsed = 0;
            let mut boot_finished = false;
            let max_timeout = 320; // 320 seconds (allows cold boot / package scans to complete)
            let mut tty_fd: libc::c_int = -1;
            let mut last_stream_offset: usize = 0;

            let _ = std::fs::remove_file("/data/boot_completed");

            let write_kmsg_atomic = |buf: &[u8], n: usize| {
                let tmp_path = "/data/boot_kmsg.tmp";
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(tmp_path) {
                    if file.write_all(&buf[..n]).is_ok() && file.sync_all().is_ok() {
                        let _ = std::fs::rename(tmp_path, "/data/boot_kmsg.txt");
                    }
                }
            };

            let send_input_key = |device_path: &str, key_code: u16| {
                if let Ok(c_path) = CString::new(device_path) {
                    let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK) };
                    if fd >= 0 {
                        let ev_down = libc::input_event {
                            time: libc::timeval { tv_sec: 0, tv_usec: 0 },
                            type_: 1, // EV_KEY
                            code: key_code,
                            value: 1, // Key down
                        };
                        let ev_syn = libc::input_event {
                            time: libc::timeval { tv_sec: 0, tv_usec: 0 },
                            type_: 0, // EV_SYN
                            code: 0,
                            value: 0,
                        };
                        let ev_up = libc::input_event {
                            time: libc::timeval { tv_sec: 0, tv_usec: 0 },
                            type_: 1, // EV_KEY
                            code: key_code,
                            value: 0, // Key up
                        };
                        unsafe {
                            libc::write(fd, &ev_down as *const _ as *const libc::c_void, std::mem::size_of::<libc::input_event>());
                            libc::write(fd, &ev_syn as *const _ as *const libc::c_void, std::mem::size_of::<libc::input_event>());
                            libc::usleep(40_000);
                            libc::write(fd, &ev_up as *const _ as *const libc::c_void, std::mem::size_of::<libc::input_event>());
                            libc::write(fd, &ev_syn as *const _ as *const libc::c_void, std::mem::size_of::<libc::input_event>());
                            libc::close(fd);
                        }
                    }
                }
            };

            let wake_display_hardware = || {
                let _ = std::fs::write("/sys/class/graphics/fb0/blank", "0\n");
                let _ = std::fs::write("/sys/class/leds/lcd-backlight/brightness", "365\n");
                for i in &[0, 1, 2, 3, 6] {
                    send_input_key(&format!("/dev/input/event{}", i), 143); // KEY_WAKEUP
                    send_input_key(&format!("/dev/input/event{}", i), 172); // KEY_HOMEPAGE
                }
            };

            let configure_usb_gadget = |_enable_adb: bool| {
                let _ = std::fs::write("/sys/class/android_usb/android0/enable", "0\n");
                unsafe { libc::usleep(50_000); }
                let _ = std::fs::write("/sys/class/android_usb/android0/bDeviceClass", "0\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/idVendor", "04e8\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/idProduct", "6860\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/iManufacturer", "SAMSUNG\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/iProduct", "SAMSUNG_Android\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/iSerial", "2c4bceaa\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/f_ffs/aliases", "adb\n");
                let _ = std::fs::write("/sys/class/android_usb/f_ffs/aliases", "adb\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/functions", "ffs\n");
                let _ = std::fs::write("/sys/class/sec/switch/usb_sel", "PDA\n");
                let _ = std::fs::write("/sys/devices/virtual/sec/switch/usb_sel", "PDA\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/enable", "1\n");
                let _ = std::process::Command::new("/system/bin/setprop").args(&["sys.usb.controller", "msm_hsusb"]).status();
                let _ = std::process::Command::new("/system/bin/setprop").args(&["sys.usb.state", "adb"]).status();
                sys::log_kmsg("WATCHDOG: Configured USB gadget (enable=0->1, 04e8:6860, functions=adb)");
            };

            // USB gadget will be cleanly activated with adb once ep1 exists or at T=25s

            let mut tick: u32 = 0;
            let mut apex_icu_bootstrap_done = false;
            let mut apex_icu_apexd_done = false;
            let mut apex_libc_bootstrap_done = false;
            let mut apex_libc_apexd_done = false;
            let mut apex_adbd_mounted = false;
            let mut usb_enabled = false;
            let mut usb_reconfigured = false;
            let mut wake_15_done = false;
            let mut wake_35_done = false;
            let mut logcat_started = false;
            let mut fb_console = fb::Framebuffer::open().ok();
            while true {
                unsafe { libc::usleep(250_000); }
                tick += 1;
                if tick % 4 == 0 {
                    elapsed += 1;
                    let _ = std::fs::write("/sys/class/leds/lcd-backlight/brightness", "365\n");
                    let _ = std::fs::write("/sys/class/graphics/fb0/blank", "0\n");
                    if !boot_finished && elapsed < 30 {
                        if let Some(ref mut fb) = fb_console {
                            render_live_boot_console(fb, elapsed, max_timeout);
                        } else {
                            fb_console = fb::Framebuffer::open().ok();
                            if let Some(ref mut fb) = fb_console {
                                render_live_boot_console(fb, elapsed, max_timeout);
                            }
                        }
                    } else if fb_console.is_some() {
                        fb_console = None;
                        sys::log_kmsg("WATCHDOG: Yielded framebuffer to SurfaceFlinger/BootAnimation");
                    }
                }

                // Keep USB controller awake and out of LPM
                let _ = std::fs::write("/sys/devices/soc/78db000.usb/power/control", "on\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/pm_qos", "high\n");

                if tick == 20 || tick == 40 {
                    let _ = std::process::Command::new("/system/bin/chcon").args(&["u:object_r:surfaceflinger_exec:s0", "/system/bin/surfaceflinger"]).status();
                    let _ = std::process::Command::new("/system/bin/chcon").args(&["u:object_r:hal_wifi_default_exec:s0", "/vendor/bin/hw/android.hardware.wifi@1.0-service"]).status();
                }

                // Ensure /dev/ttyGS0 node exists if kernel created driver
                if tty_fd < 0 {
                    let mut found_dev: Option<(u32, u32)> = None;
                    if let Ok(dev_str) = std::fs::read_to_string("/sys/class/tty/ttyGS0/dev") {
                        let parts: Vec<&str> = dev_str.trim().split(':').collect();
                        if parts.len() == 2 {
                            if let (Ok(maj), Ok(min)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                                found_dev = Some((maj, min));
                            }
                        }
                    } else if let Ok(devices_str) = std::fs::read_to_string("/proc/devices") {
                        for line in devices_str.lines() {
                            if line.contains("g_serial") {
                                if let Some(maj_str) = line.split_whitespace().next() {
                                    if let Ok(maj) = maj_str.parse::<u32>() {
                                        found_dev = Some((maj, 0));
                                        break;
                                    }
                                }
                            }
                        }
                    }

                    if let Some((maj, min)) = found_dev {
                        let c_path = CString::new("/dev/ttyGS0").unwrap();
                        unsafe { libc::mknod(c_path.as_ptr(), libc::S_IFCHR | 0o666, makedev(maj, min)); }
                        let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_NOCTTY) };
                        if fd >= 0 {
                            tty_fd = fd;
                            sys::log_kmsg(&format!("WATCHDOG: Opened ACM streaming channel on /dev/ttyGS0 (major={}, minor={})", maj, min));
                        }
                    } else if tick % 80 == 0 {
                        sys::log_kmsg("WATCHDOG: ttyGS0 not yet available in sysfs or proc");
                    }
                }

                // Mount patched libicu_jni.so & libc.so over bootstrap APEX once available
                if !apex_icu_bootstrap_done {
                    let source = "/data/libicu_jni.so";
                    let target = "/apex/com.android.i18n/lib64/libicu_jni.so";
                    if std::path::Path::new(source).exists() && std::path::Path::new(target).exists() {
                        let c_src = CString::new(source).unwrap();
                        let c_tgt = CString::new(target).unwrap();
                        let _ = unsafe { libc::mount(c_src.as_ptr(), c_tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
                        apex_icu_bootstrap_done = true;
                        sys::log_kmsg("WATCHDOG: Bind-mounted /data/libicu_jni.so over bootstrap APEX");
                    }
                }

                if !apex_libc_bootstrap_done {
                    let source = "/data/libc.so";
                    let targets = [
                        "/apex/com.android.runtime/lib64/bionic/libc.so",
                        "/apex/com.android.runtime@1/lib64/bionic/libc.so",
                        "/system/lib64/libc.so",
                    ];
                    let mut count = 0;
                    for target in &targets {
                        if std::path::Path::new(source).exists() && std::path::Path::new(target).exists() {
                            let c_src = CString::new(source).unwrap();
                            let c_tgt = CString::new(*target).unwrap();
                            let ret = unsafe { libc::mount(c_src.as_ptr(), c_tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
                            if ret == 0 {
                                count += 1;
                                sys::log_kmsg(&format!("WATCHDOG: Bind-mounted /data/libc.so over bootstrap APEX {}", target));
                            }
                        }
                    }
                    if count > 0 {
                        apex_libc_bootstrap_done = true;
                    }
                }

                // Mount patched libicu_jni.so & libc.so over activated APEX once apexd finishes (T >= 28s)
                if (!apex_icu_apexd_done || !apex_libc_apexd_done) && elapsed >= 28 {
                    let icu_src = "/data/libicu_jni.so";
                    let libc_src = "/data/libc.so";
                    let handle = std::thread::spawn(move || {
                        let init_ns_path = CString::new("/proc/1/ns/mnt").unwrap();
                        let ns_fd = unsafe { libc::open(init_ns_path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
                        if ns_fd >= 0 {
                            unsafe { libc::setns(ns_fd, 0); libc::close(ns_fd); }
                        }
                        if std::path::Path::new(icu_src).exists() {
                            let icu_targets = [
                                "/apex/com.android.i18n/lib64/libicu_jni.so",
                                "/apex/com.android.i18n@1/lib64/libicu_jni.so",
                                "/apex/com.android.i18n@360000000/lib64/libicu_jni.so",
                            ];
                            for target in &icu_targets {
                                if std::path::Path::new(target).exists() {
                                    let c_src = CString::new(icu_src).unwrap();
                                    let c_tgt = CString::new(*target).unwrap();
                                    let ret = unsafe { libc::mount(c_src.as_ptr(), c_tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
                                    sys::log_kmsg(&format!("WATCHDOG: Bind-mounted /data/libicu_jni.so over {} in init ns (ret={})", target, ret));
                                }
                            }
                        }
                        if std::path::Path::new(libc_src).exists() {
                            let libc_targets = [
                                "/apex/com.android.runtime/lib64/bionic/libc.so",
                                "/apex/com.android.runtime@1/lib64/bionic/libc.so",
                                "/system/lib64/libc.so",
                            ];
                            for target in &libc_targets {
                                if std::path::Path::new(target).exists() {
                                    let c_src = CString::new(libc_src).unwrap();
                                    let c_tgt = CString::new(*target).unwrap();
                                    let ret = unsafe { libc::mount(c_src.as_ptr(), c_tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) };
                                    sys::log_kmsg(&format!("WATCHDOG: Bind-mounted /data/libc.so over {} in init ns (ret={})", target, ret));
                                }
                            }
                        }
                    });
                    let _ = handle.join();
                    apex_icu_apexd_done = true;
                    apex_libc_apexd_done = true;
                }

                // Mount patched adbd over APEX once mounted (isolated in dedicated thread to preserve main mount ns)
                if !apex_adbd_mounted {
                    let done_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let done_clone = done_flag.clone();
                    let handle = std::thread::spawn(move || {
                        let init_ns_path = CString::new("/proc/1/ns/mnt").unwrap();
                        let ns_fd = unsafe { libc::open(init_ns_path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
                        if ns_fd >= 0 {
                            unsafe { libc::setns(ns_fd, 0); libc::close(ns_fd); }
                        }

                        let source = "/data/adbd";
                        for target in &["/apex/com.android.adbd/bin/adbd", "/apex/com.android.adbd@360499999/bin/adbd"] {
                            if std::path::Path::new(target).exists() && std::path::Path::new(source).exists() {
                                let c_src = CString::new(source).unwrap();
                                let c_tgt = CString::new(*target).unwrap();
                                let ret = unsafe {
                                    libc::mount(
                                        c_src.as_ptr(),
                                        c_tgt.as_ptr(),
                                        std::ptr::null(),
                                        libc::MS_BIND,
                                        std::ptr::null(),
                                    )
                                };
                                if ret == 0 {
                                    done_clone.store(true, std::sync::atomic::Ordering::SeqCst);
                                    sys::log_kmsg(&format!("WATCHDOG: Bind-mounted /data/adbd over {}", target));
                                    if let Ok(entries) = std::fs::read_dir("/proc") {
                                        for entry in entries.flatten() {
                                            let path = entry.path();
                                            if let Ok(cmdline) = std::fs::read_to_string(path.join("cmdline")) {
                                                if cmdline.contains("/apex/com.android.adbd/bin/adbd") {
                                                    if let Ok(pid) = entry.file_name().to_string_lossy().parse::<libc::pid_t>() {
                                                        unsafe { libc::kill(pid, libc::SIGKILL); }
                                                        sys::log_kmsg(&format!("WATCHDOG: Killed old adbd (pid {}) to force restart with patch", pid));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    break;
                                }
                            }
                        }
                    });
                    let _ = handle.join();
                    if done_flag.load(std::sync::atomic::Ordering::SeqCst) {
                        apex_adbd_mounted = true;
                    }
                }

                // Ensure /dev/socket/zygote_secondary exists
                if std::path::Path::new("/dev/socket/zygote").exists() {
                    let secondary = std::path::Path::new("/dev/socket/zygote_secondary");
                    if !secondary.exists() {
                        let _ = std::os::unix::fs::symlink("/dev/socket/zygote", secondary);
                        sys::log_kmsg("WATCHDOG: Linked /dev/socket/zygote_secondary -> /dev/socket/zygote");
                    }
                    let usap_sec = std::path::Path::new("/dev/socket/usap_pool_secondary");
                    if !usap_sec.exists() {
                        let _ = std::os::unix::fs::symlink("/dev/socket/usap_pool_primary", usap_sec);
                        sys::log_kmsg("WATCHDOG: Linked /dev/socket/usap_pool_secondary -> /dev/socket/usap_pool_primary");
                    }
                }

                // USB Gadget Activation:
                // Poll for /dev/usb-ffs/adb/ep1 which confirms adbd has written descriptors to ep0!
                if !usb_enabled && (std::path::Path::new("/dev/usb-ffs/adb/ep1").exists() || elapsed >= 25) {
                    usb_enabled = true;
                    configure_usb_gadget(true);
                    sys::log_kmsg("WATCHDOG: adbd FunctionFS ready! Pulled up USB gadget (04e8:6860 adb, enable=1)");
                } else if usb_enabled && elapsed >= 35 && tick % 40 == 0 {
                    let cur_state = std::fs::read_to_string("/sys/class/android_usb/android0/state").unwrap_or_default();
                    if cur_state.trim() != "CONFIGURED" {
                        let _ = std::fs::write("/sys/class/sec/switch/usb_sel", "PDA\n");
                        let _ = std::fs::write("/sys/devices/virtual/sec/switch/usb_sel", "PDA\n");
                        let _ = std::fs::write("/sys/class/android_usb/android0/enable", "1\n");
                        sys::log_kmsg(&format!("WATCHDOG: USB state='{}' at T={}s, asserted enable=1 & usb_sel=PDA", cur_state.trim(), elapsed));
                    }
                }

                // Background logcat recording once logd is active
                if !logcat_started && std::path::Path::new("/dev/socket/logd").exists() && std::path::Path::new("/system/bin/logcat").exists() {
                    logcat_started = true;
                    std::thread::spawn(|| {
                        let _ = std::process::Command::new("/system/bin/logcat")
                            .args(&["-b", "all", "-f", "/data/boot_logcat.txt", "-r", "16384", "-n", "2", "-v", "threadtime"])
                            .spawn();
                        sys::log_kmsg("WATCHDOG: Spawned background logcat -> /data/boot_logcat.txt");
                    });
                }

                // Do not kill bootanim prematurely - let it render until surfaceflinger/systemserver signal exit
                if boot_finished {
                    let _ = std::process::Command::new("/system/bin/setprop").args(&["service.bootanim.exit", "1"]).status();
                }

                // Screen wake: trigger physical display cycle + Home button wake pulse at T=15s and T=35s
                if !wake_15_done && elapsed >= 15 {
                    wake_15_done = true;
                    wake_display_hardware();
                    sys::log_kmsg("WATCHDOG: Injected hardware wake event at T=15s");
                }
                if !wake_35_done && elapsed >= 35 {
                    wake_35_done = true;
                    wake_display_hardware();
                    sys::log_kmsg("WATCHDOG: Injected hardware wake event at T=35s");
                }
                if elapsed >= 45 && tick % 40 == 0 {
                    wake_display_hardware();
                }

                // Flush kernel dmesg
                let n = unsafe { libc::klogctl(3, buf.as_mut_ptr() as *mut libc::c_char, buf.len() as libc::c_int) };
                if n > 0 {
                    let total = n as usize;
                    if tick % 20 == 0 {
                        write_kmsg_atomic(&buf, total);
                    }
                    if tty_fd >= 0 {
                        if total < last_stream_offset {
                            last_stream_offset = 0;
                        }
                        if total > last_stream_offset {
                            let chunk = &buf[last_stream_offset..total];
                            unsafe {
                                libc::write(tty_fd, chunk.as_ptr() as *const libc::c_void, chunk.len());
                            }
                            last_stream_offset = total;
                        }
                    }

                    // Fast Zygote crash/restart detection:
                    // Only trigger if boot is well underway (elapsed > 100) and excessive restarts occurred (>= 8 exits)
                    if tick % 20 == 0 {
                        let log_str = String::from_utf8_lossy(&buf[..total]);
                        let zygote_exit_count = log_str.matches("init: Service 'zygote' (pid").count();
                        if !boot_finished && elapsed > 100 && zygote_exit_count >= 8 {
                            sys::log_kmsg("==================================================");
                            sys::log_kmsg(&format!("WATCHDOG: Zygote restart loop detected ({} exits)! Fast rebooting to TWRP!", zygote_exit_count));
                            sys::log_kmsg("==================================================");
                            break;
                        }
                    }
                }

                // Check if userspace boot completed
                if !boot_finished && std::path::Path::new("/data/boot_completed").exists() {
                    boot_finished = true;
                    wake_display_hardware();
                    sys::log_kmsg("WATCHDOG: Android 16 boot_completed detected! Watchdog disarmed (keeping screen & USB alive).");
                }

                if !boot_finished && elapsed >= max_timeout {
                    break;
                }
            }

            if !boot_finished {
                sys::log_kmsg("==================================================");
                sys::log_kmsg(&format!("WATCHDOG: Reboot triggered (elapsed={}s)! Auto-rebooting to TWRP recovery!", elapsed));
                sys::log_kmsg("==================================================");

                let n = unsafe { libc::klogctl(3, buf.as_mut_ptr() as *mut libc::c_char, buf.len() as libc::c_int) };
                if n > 0 {
                    write_kmsg_atomic(&buf, n as usize);
                }
                libc::sync();

                // Reboot to TWRP recovery via syscall restart2
                let cmd = CString::new("recovery").unwrap();
                unsafe {
                    libc::syscall(
                        libc::SYS_reboot,
                        0xfee1deadu64 as libc::c_long,
                        672274793 as libc::c_long,
                        0xA1B2C3D4u64 as libc::c_long, // LINUX_REBOOT_CMD_RESTART2
                        cmd.as_ptr(),
                    );
                    libc::reboot(libc::RB_AUTOBOOT);
                    libc::_exit(0);
                }
            }

            // If boot finished, continue saving logs & streaming
            let mut post_tick = 0u32;
            loop {
                libc::sleep(1);
                post_tick += 1;
                let _ = std::fs::write("/sys/class/leds/lcd-backlight/brightness", "365\n");
                let _ = std::fs::write("/sys/class/graphics/fb0/blank", "0\n");
                let _ = std::fs::write("/sys/class/sec/switch/usb_sel", "PDA\n");
                let _ = std::fs::write("/sys/devices/virtual/sec/switch/usb_sel", "PDA\n");
                if post_tick % 5 == 0 {
                    wake_display_hardware();
                    let cur_state = std::fs::read_to_string("/sys/class/android_usb/android0/state").unwrap_or_default();
                    if cur_state.trim() != "CONFIGURED" && std::path::Path::new("/dev/usb-ffs/adb/ep1").exists() {
                        configure_usb_gadget(true);
                        sys::log_kmsg("WATCHDOG POST-BOOT: Reconfigured USB gadget for ADB");
                    }
                }
                let n = unsafe { libc::klogctl(3, buf.as_mut_ptr() as *mut libc::c_char, buf.len() as libc::c_int) };
                if n > 0 {
                    let total = n as usize;
                    if post_tick % 5 == 0 {
                        write_kmsg_atomic(&buf, total);
                    }
                    if tty_fd >= 0 && total > last_stream_offset {
                        let chunk = &buf[last_stream_offset..total];
                        unsafe {
                            libc::write(tty_fd, chunk.as_ptr() as *const libc::c_void, chunk.len());
                        }
                        last_stream_offset = total;
                    }
                }
            }
        }

        // Configure Android USB gadget for ADB (04e8:6860 Samsung standard adb)
        let _ = std::fs::write("/sys/devices/soc/78db000.usb/power/control", "on\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/pm_qos", "high\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/enable", "0\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/bDeviceClass", "0\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/bDeviceSubClass", "0\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/bDeviceProtocol", "0\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/idVendor", "04e8\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/idProduct", "6860\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/iManufacturer", "SAMSUNG\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/iProduct", "SAMSUNG_Android\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/iSerial", "2c4bceaa\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/f_ffs/aliases", "adb\n");
        let _ = std::fs::write("/sys/class/android_usb/f_ffs/aliases", "adb\n");
        let _ = std::fs::write("/sys/class/android_usb/android0/functions", "ffs\n");
        let _ = std::fs::write("/sys/class/sec/switch/usb_sel", "PDA\n");
        let _ = std::fs::write("/sys/devices/virtual/sec/switch/usb_sel", "PDA\n");
        let _ = std::fs::write("/sys/class/sec/switch/uart_sel", "AP\n");
        let _ = std::fs::write("/sys/class/sec/switch/uart_en", "0\n");
        let _ = std::fs::create_dir_all("/dev/usb-ffs/adb");
        mount_with_opts("adb", "/dev/usb-ffs/adb", "functionfs", 0, "uid=2000,gid=2000,rmode=0775,fmode=0660");
        let _ = std::fs::write("/sys/class/android_usb/android0/enable", "0\n");
        sys::log_kmsg("Prepared FunctionFS & USB gadget parameters (04e8:6860 adb, enable=0, awaiting adbd)");

        let init_c = CString::new("/system/bin/init").unwrap();
        let init_exists = libc::access(init_c.as_ptr(), libc::F_OK) == 0;
        sys::log_kmsg(&format!("Checking /system/bin/init existence after switch_root: {}", init_exists));

        // Connect stdio to /dev/kmsg so all stdout/stderr from selinux_setup & init go to dmesg
        let kmsg_c = CString::new("/dev/kmsg").unwrap();
        let kfd = libc::open(kmsg_c.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        if kfd >= 0 {
            libc::dup2(kfd, 1);
            libc::dup2(kfd, 2);
            libc::close(kfd);
        }
        let null_c = CString::new("/dev/null").unwrap();
        let nfd = libc::open(null_c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC);
        if nfd >= 0 {
            libc::dup2(nfd, 0);
            libc::close(nfd);
        }

        stage("exec_android_init");
        let _ = std::fs::write("/data/early_watchdog_disable", "1");
        let arg0 = CString::new("/system/bin/init").unwrap();
        let arg1 = CString::new("selinux_setup").unwrap();
        let argv = [arg0.as_ptr(), arg1.as_ptr(), std::ptr::null()];
        
        let env_path = CString::new("PATH=/sbin:/system/bin:/system/xbin:/vendor/bin").unwrap();
        let env_debug = CString::new("INIT_FORCE_DEBUGGABLE=true").unwrap();
        let env_root = CString::new("ANDROID_ROOT=/system").unwrap();
        let env_data = CString::new("ANDROID_DATA=/data").unwrap();
        let env_first_stage = CString::new("FIRST_STAGE_STARTED_AT=0").unwrap();
        let envp = [
            env_path.as_ptr(),
            env_debug.as_ptr(),
            env_root.as_ptr(),
            env_data.as_ptr(),
            env_first_stage.as_ptr(),
            std::ptr::null(),
        ];

        libc::execve(init_c.as_ptr(), argv.as_ptr(), envp.as_ptr());
        
        let err = std::io::Error::last_os_error();
        sys::log_kmsg(&format!("execve failed: {}", err));
        
        status_lines.push(format!("[!] execve failed: {}", err));
        if err.raw_os_error() == Some(libc::ENOEXEC) {
            status_lines.push("[!] ENOEXEC: Kernel cannot run 64-bit ELF!".to_string());
            status_lines.push("[!] Android 16 requires 64-bit ARMv8 kernel.".to_string());
        }
        status_lines.push("[*] Starting Rescue ADB Daemon...".to_string());
        draw_status(&status_lines);

        // Fallback: Start ADB daemon so device is responsive
        sys::init_adb();
    }

    // Keep PID 1 alive
    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
