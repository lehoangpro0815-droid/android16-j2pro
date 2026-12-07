use std::ffi::CString;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

static REAR_FLASH_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn init_early_stdio() {
    unsafe {
        libc::mkdir(b"/dev\0".as_ptr() as *const _, 0o755);

        let makedev = |maj: u32, min: u32| -> libc::dev_t {
            ((maj as libc::dev_t) << 8) | (min as libc::dev_t)
        };

        libc::mknod(b"/dev/null\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(1, 3));
        libc::mknod(b"/dev/zero\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(1, 5));
        libc::mknod(b"/dev/console\0".as_ptr() as *const _, libc::S_IFCHR | 0o600, makedev(5, 1));
        libc::mknod(b"/dev/kmsg\0".as_ptr() as *const _, libc::S_IFCHR | 0o600, makedev(1, 11));
        libc::mknod(b"/dev/fb0\0".as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(29, 0));

        // Graphics and input
        libc::mkdir(b"/dev/graphics\0".as_ptr() as *const _, 0o755);
        libc::mknod(b"/dev/graphics/fb0\0".as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(29, 0));

        libc::mkdir(b"/dev/input\0".as_ptr() as *const _, 0o755);
        for i in 0..10 {
            let path = format!("/dev/input/event{}\0", i);
            libc::mknod(path.as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(13, 64 + i));
        }

        // ION memory & Adreno GPU
        libc::mknod(b"/dev/ion\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(10, 95));
        libc::mknod(b"/dev/kgsl-3d0\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(241, 0));

        // Qualcomm camera subdevices
        libc::mknod(b"/dev/media0\0".as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(250, 0));
        libc::mknod(b"/dev/video0\0".as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(81, 2));
        libc::mknod(b"/dev/video32\0".as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(81, 0));
        libc::mknod(b"/dev/video33\0".as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(81, 1));
        for i in 0..15 {
            let path = format!("/dev/v4l-subdev{}\0", i);
            libc::mknod(path.as_ptr() as *const _, libc::S_IFCHR | 0o660, makedev(81, 3 + i));
        }

        // Pmsg and Binder
        libc::mknod(b"/dev/pmsg0\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(252, 0));
        libc::mknod(b"/dev/binder\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(10, 58));
        libc::mknod(b"/dev/hwbinder\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(10, 57));
        libc::mknod(b"/dev/vndbinder\0".as_ptr() as *const _, libc::S_IFCHR | 0o666, makedev(10, 56));

        libc::mkdir(b"/dev/socket\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/dev/block\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/block/bootdevice\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/block/bootdevice/by-name\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/block/by-name\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/data\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/misc\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/misc/camera\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/vendor\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/vendor/camera\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/photos\0".as_ptr() as *const _, 0o777);

        let kmsg_fd = libc::open(b"/dev/kmsg\0".as_ptr() as *const _, libc::O_WRONLY);
        let null_fd = libc::open(b"/dev/null\0".as_ptr() as *const _, libc::O_RDWR);

        let out_fd = if kmsg_fd >= 0 { kmsg_fd } else { null_fd };
        let in_fd = null_fd;

        if in_fd >= 0 {
            libc::dup2(in_fd, 0);
        }
        if out_fd >= 0 {
            libc::dup2(out_fd, 1);
            libc::dup2(out_fd, 2);
        }
    }
}

pub fn init_mounts() {
    unsafe {
        libc::mkdir(b"/proc\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/sys\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/tmp\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/etc\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/system\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/vendor\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/firmware\0".as_ptr() as *const _, 0o771);
        libc::mkdir(b"/firmware-modem\0".as_ptr() as *const _, 0o771);
        libc::mkdir(b"/dsp\0".as_ptr() as *const _, 0o771);
        libc::mkdir(b"/persist\0".as_ptr() as *const _, 0o771);
        libc::mkdir(b"/data\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/misc\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/misc/camera\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/vendor\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/vendor/camera\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/photos\0".as_ptr() as *const _, 0o777);
    }

    mount_fs("proc", "/proc", "proc", 0);
    mount_fs("sysfs", "/sys", "sysfs", 0);
    mount_fs("tmpfs", "/tmp", "tmpfs", 0);

    // Wait for kernel to asynchronously probe and register eMMC block devices (up to 4s)
    log_kmsg("Waiting for eMMC block devices to probe...");
    for _ in 0..40 {
        if std::path::Path::new("/sys/class/block/mmcblk0").exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }

    // Auto-create all block and character devices from sysfs FIRST
    populate_block_devices();
    populate_v4l_devices();

    // Mount firmware partitions (apnhlos -> /firmware, modem -> /firmware-modem, dsp -> /dsp, persist -> /persist)
    mount_fs("/dev/block/bootdevice/by-name/apnhlos", "/firmware", "vfat", libc::MS_RDONLY);
    if !std::path::Path::new("/firmware/image").exists() {
        mount_fs("/dev/block/mmcblk0p43", "/firmware", "vfat", libc::MS_RDONLY);
    }

    mount_fs("/dev/block/bootdevice/by-name/modem", "/firmware-modem", "vfat", libc::MS_RDONLY);
    if !std::path::Path::new("/firmware-modem/image").exists() {
        mount_fs("/dev/block/mmcblk0p42", "/firmware-modem", "vfat", libc::MS_RDONLY);
    }

    mount_fs("/dev/block/bootdevice/by-name/dsp", "/dsp", "ext4", libc::MS_RDONLY);
    if !std::path::Path::new("/dsp/fastrpc_shell_0").exists() {
        mount_fs("/dev/block/mmcblk0p41", "/dsp", "ext4", libc::MS_RDONLY);
    }

    mount_fs("/dev/block/bootdevice/by-name/persist", "/persist", "ext4", 0);
    if !std::path::Path::new("/persist/data").exists() {
        mount_fs("/dev/block/mmcblk0p30", "/persist", "ext4", 0);
    }

    // Mount LineageOS /system partition with retry loop (up to 4s)
    let mut system_mounted = false;
    for _ in 0..25 {
        let ret = unsafe {
            let c_dev = CString::new("/dev/block/bootdevice/by-name/system").unwrap();
            let c_tgt = CString::new("/system").unwrap();
            let c_fs = CString::new("ext4").unwrap();
            let mut r = libc::mount(
                c_dev.as_ptr(),
                c_tgt.as_ptr(),
                c_fs.as_ptr(),
                libc::MS_RDONLY,
                std::ptr::null(),
            );
            if r != 0 {
                let c_dev_raw = CString::new("/dev/block/mmcblk0p45").unwrap();
                r = libc::mount(
                    c_dev_raw.as_ptr(),
                    c_tgt.as_ptr(),
                    c_fs.as_ptr(),
                    libc::MS_RDONLY,
                    std::ptr::null(),
                );
            }
            r
        };
        if ret == 0 {
            system_mounted = true;
            break;
        }
        populate_block_devices();
        thread::sleep(Duration::from_millis(150));
    }

    if system_mounted {
        log_kmsg("Mounted LineageOS /system partition (ext4 read-only)");
        unsafe {
            let c_vsrc = CString::new("/system/vendor").unwrap();
            let c_vtgt = CString::new("/vendor").unwrap();
            libc::mount(
                c_vsrc.as_ptr(),
                c_vtgt.as_ptr(),
                std::ptr::null(),
                libc::MS_BIND,
                std::ptr::null(),
            );

            // Tell kernel firmware_class directly where to find all firmware files
            let _ = std::fs::write("/sys/module/firmware_class/parameters/path", "/system/vendor/firmware\n");

            // Bind-mount /system/vendor/firmware to /etc/firmware and /lib/firmware
            libc::mkdir(b"/lib\0".as_ptr() as *const _, 0o755);
            libc::mkdir(b"/lib/firmware\0".as_ptr() as *const _, 0o755);
            libc::mkdir(b"/etc/firmware\0".as_ptr() as *const _, 0o755);

            let c_fsrc = CString::new("/system/vendor/firmware").unwrap();
            let c_etcfw = CString::new("/etc/firmware").unwrap();
            let c_libfw = CString::new("/lib/firmware").unwrap();
            libc::mount(c_fsrc.as_ptr(), c_etcfw.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null());
            libc::mount(c_fsrc.as_ptr(), c_libfw.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null());

            // Symlink image paths so modem and venus firmware load from /firmware/image
            libc::symlink(b"/firmware/image\0".as_ptr() as *const _, b"/lib/firmware/image\0".as_ptr() as *const _);
            libc::symlink(b"/firmware/image\0".as_ptr() as *const _, b"/etc/firmware/image\0".as_ptr() as *const _);

            // Bind-mount patched camera HAL over /system/vendor/lib/hw/camera.msm8937.so
            if std::path::Path::new("/lib/camera.msm8937.patched.so").exists() {
                let src = CString::new("/lib/camera.msm8937.patched.so").unwrap();
                let tgt = CString::new("/system/vendor/lib/hw/camera.msm8937.so").unwrap();
                libc::mount(src.as_ptr(), tgt.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null());
                log_kmsg("Bind-mounted patched camera HAL over /system/vendor/lib/hw/camera.msm8937.so");
            }
        }
        init_adb();
        start_camera_services();
    } else {
        log_kmsg("CRITICAL: LineageOS /system partition not mounted or not found");
        // Fallback: still start ADB so host can investigate
        init_adb();
    }
}

pub fn init_adb() {
    unsafe {
        libc::mkdir(b"/dev/usb-ffs\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/usb-ffs/adb\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/sbin\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/socket\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/misc\0".as_ptr() as *const _, 0o777);
        libc::mkdir(b"/data/misc/adb\0".as_ptr() as *const _, 0o700);

        libc::unlink(b"/bin/sh\0".as_ptr() as *const _);
        libc::unlink(b"/sbin/sh\0".as_ptr() as *const _);
        libc::symlink(b"/system/bin/sh\0".as_ptr() as *const _, b"/bin/sh\0".as_ptr() as *const _);
        libc::symlink(b"/system/bin/sh\0".as_ptr() as *const _, b"/sbin/sh\0".as_ptr() as *const _);
        libc::symlink(b"/bin/adbd\0".as_ptr() as *const _, b"/sbin/adbd\0".as_ptr() as *const _);
    }
    mount_fs("adb", "/dev/usb-ffs/adb", "functionfs", 0);

    // Read serial number from /proc/cmdline (e.g. androidboot.serialno=2c4bceaa)
    let serial = std::fs::read_to_string("/proc/cmdline")
        .ok()
        .and_then(|cmdline| {
            cmdline.split_whitespace().find_map(|arg| {
                if arg.starts_with("androidboot.serialno=") {
                    Some(arg["androidboot.serialno=".len()..].to_string())
                } else {
                    None
                }
            })
        })
        .unwrap_or_else(|| "2c4bceaa".to_string());

    // Configure Samsung Android USB gadget
    let _ = std::fs::write("/sys/class/android_usb/android0/enable", "0\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/bDeviceClass", "0\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/bDeviceSubClass", "0\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/bDeviceProtocol", "0\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/idVendor", "18d1\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/idProduct", "6860\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/iManufacturer", "SAMSUNG\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/iProduct", "SAMSUNG_Android\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/iSerial", format!("{}\n", serial));
    let _ = std::fs::write("/sys/class/android_usb/android0/f_ffs/aliases", "adb\n");
    let _ = std::fs::write("/sys/class/android_usb/android0/functions", "mtp,adb\n");

    // Write properties so adbd knows it's unauthenticated / eng build
    let prop_content = "ro.secure=0\nro.debuggable=1\nro.adb.secure=0\npersist.sys.usb.config=adb\n";
    let _ = std::fs::write("/default.prop", prop_content);
    let _ = std::fs::write("/prop.default", prop_content);

    // Create adbd auth control socket
    let sock_fd = unsafe {
        let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0);
        if fd >= 0 {
            let mut addr: libc::sockaddr_un = std::mem::zeroed();
            addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
            let path_bytes = b"/dev/socket/adbd\0";
            std::ptr::copy_nonoverlapping(path_bytes.as_ptr() as *const _, addr.sun_path.as_mut_ptr(), path_bytes.len());
            libc::unlink(b"/dev/socket/adbd\0".as_ptr() as *const _);
            libc::bind(fd, &addr as *const _ as *const _, std::mem::size_of_val(&addr) as libc::socklen_t);
            libc::listen(fd, 4);
            libc::chmod(b"/dev/socket/adbd\0".as_ptr() as *const _, 0o660);
        }
        fd
    };

    thread::spawn(move || {
        loop {
            let pid = unsafe { libc::fork() };
            if pid == 0 {
                let path = b"/sbin/adbd\0".as_ptr() as *const _;
                let arg0 = b"/sbin/adbd\0".as_ptr() as *const _;
                let arg1 = b"--root_seclabel=u:r:su:s0\0".as_ptr() as *const _;
                let arg2 = b"--device_banner=rikka\0".as_ptr() as *const _;
                let argv = [arg0, arg1, arg2, std::ptr::null()];
                let sock_env = if sock_fd >= 0 {
                    format!("ANDROID_SOCKET_adbd={}\0", sock_fd)
                } else {
                    "\0".to_string()
                };
                let envp = [
                    b"PATH=/sbin:/system/bin:/bin:/system/vendor/bin\0".as_ptr() as *const _,
                    b"LD_LIBRARY_PATH=/sbin:/system/lib\0".as_ptr() as *const _,
                    b"ANDROID_ROOT=/system\0".as_ptr() as *const _,
                    b"ANDROID_DATA=/data\0".as_ptr() as *const _,
                    if sock_fd >= 0 { sock_env.as_ptr() as *const libc::c_char } else { b"FOO=1\0".as_ptr() as *const _ },
                    std::ptr::null(),
                ];
                unsafe {
                    libc::execve(path, argv.as_ptr(), envp.as_ptr());
                    libc::_exit(1);
                }
            } else if pid > 0 {
                log_kmsg(&format!("Started Rikka OS ADB daemon (PID {})", pid));
                // Wait for adbd to write descriptors to FunctionFS ep0 (which creates ep1)
                for _ in 0..25 {
                    if std::path::Path::new("/dev/usb-ffs/adb/ep1").exists() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                let _ = std::fs::write("/sys/class/android_usb/android0/enable", "1\n");
                let _ = std::fs::write("/sys/class/android_usb/android0/state", "CONFIGURED\n");
                log_kmsg("USB android0 gadget enabled with mtp,adb!");
                let mut status = 0;
                unsafe { libc::waitpid(pid, &mut status, 0); }
                thread::sleep(Duration::from_millis(500));
            } else {
                thread::sleep(Duration::from_secs(1));
            }
        }
    });
}

pub fn start_camera_services() {
    // 1. Qualcomm mm-qcamera-daemon supervisor loop (keeps ISP algorithms active)
    thread::spawn(|| {
        loop {
            let pid = unsafe { libc::fork() };
            if pid == 0 {
                let path = b"/system/vendor/bin/mm-qcamera-daemon\0".as_ptr() as *const _;
                let argv = [path, std::ptr::null()];
                let envp = [
                    b"LD_LIBRARY_PATH=/vendor/lib:/system/vendor/lib:/system/lib\0".as_ptr() as *const _,
                    b"PATH=/system/bin:/system/vendor/bin\0".as_ptr() as *const _,
                    std::ptr::null(),
                ];
                unsafe {
                    libc::execve(path, argv.as_ptr(), envp.as_ptr());
                    libc::_exit(1);
                }
            } else if pid > 0 {
                log_kmsg(&format!("Started Qualcomm mm-qcamera-daemon (PID {})", pid));
                let mut status = 0;
                unsafe {
                    libc::waitpid(pid, &mut status, 0);
                }
                log_kmsg("mm-qcamera-daemon exited, restarting in 500ms...");
                thread::sleep(Duration::from_millis(500));
            } else {
                thread::sleep(Duration::from_secs(1));
            }
        }
    });

    // 2. Rikka OS Camera Bridge daemon (bridges HAL streams into /tmp/cam_frame.shm)
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(1000));
        loop {
            let pid = unsafe { libc::fork() };
            if pid == 0 {
                let path = if std::path::Path::new("/bin/cam_bridge").exists() {
                    b"/bin/cam_bridge\0".as_ptr() as *const _
                } else {
                    b"/system/bin/cam_bridge\0".as_ptr() as *const _
                };
                let argv = [path, std::ptr::null()];
                let envp = [
                    b"LD_LIBRARY_PATH=/system/vendor/lib:/system/lib\0".as_ptr() as *const _,
                    b"PATH=/bin:/system/bin:/system/vendor/bin\0".as_ptr() as *const _,
                    std::ptr::null(),
                ];
                unsafe {
                    libc::execve(path, argv.as_ptr(), envp.as_ptr());
                    libc::_exit(1);
                }
            } else if pid > 0 {
                log_kmsg(&format!("Started Rikka OS Camera Bridge (PID {})", pid));
                let mut status = 0;
                unsafe {
                    libc::waitpid(pid, &mut status, 0);
                }
                log_kmsg("Camera bridge exited, restarting in 1s...");
                thread::sleep(Duration::from_secs(1));
            } else {
                thread::sleep(Duration::from_secs(1));
            }
        }
    });
}

pub fn populate_v4l_devices() {
    if let Ok(entries) = std::fs::read_dir("/sys/class/video4linux") {
        for entry in entries.flatten() {
            let dev_name = entry.file_name();
            let dev_str = dev_name.to_string_lossy();
            let dev_path = format!("/sys/class/video4linux/{}/dev", dev_str);
            if let Ok(content) = std::fs::read_to_string(&dev_path) {
                let parts: Vec<&str> = content.trim().split(':').collect();
                if parts.len() == 2 {
                    if let (Ok(maj), Ok(min)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                        let node_path = format!("/dev/{}\0", dev_str);
                        let makedev = ((maj as libc::dev_t) << 8) | (min as libc::dev_t);
                        unsafe {
                            libc::mknod(
                                node_path.as_ptr() as *const _,
                                libc::S_IFCHR | 0o660,
                                makedev,
                            );
                        }
                    }
                }
            }
        }
    }

    if let Ok(entries) = std::fs::read_dir("/sys/bus/media/devices") {
        for entry in entries.flatten() {
            let dev_name = entry.file_name();
            let dev_str = dev_name.to_string_lossy();
            let dev_path = format!("/sys/bus/media/devices/{}/dev", dev_str);
            if let Ok(content) = std::fs::read_to_string(&dev_path) {
                let parts: Vec<&str> = content.trim().split(':').collect();
                if parts.len() == 2 {
                    if let (Ok(maj), Ok(min)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                        let node_path = format!("/dev/{}\0", dev_str);
                        let makedev = ((maj as libc::dev_t) << 8) | (min as libc::dev_t);
                        unsafe {
                            libc::mknod(
                                node_path.as_ptr() as *const _,
                                libc::S_IFCHR | 0o660,
                                makedev,
                            );
                        }
                    }
                }
            }
        }
    }
}

pub fn populate_block_devices() {
    unsafe {
        libc::mkdir(b"/dev/block\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/block/bootdevice\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/block/bootdevice/by-name\0".as_ptr() as *const _, 0o755);
        libc::mkdir(b"/dev/block/by-name\0".as_ptr() as *const _, 0o755);
    }
    if let Ok(entries) = std::fs::read_dir("/sys/class/block") {
        for entry in entries.flatten() {
            let dev_name = entry.file_name();
            let dev_str = dev_name.to_string_lossy();
            let dev_path = format!("/sys/class/block/{}/dev", dev_str);
            if let Ok(content) = std::fs::read_to_string(&dev_path) {
                let parts: Vec<&str> = content.trim().split(':').collect();
                if parts.len() == 2 {
                    if let (Ok(maj), Ok(min)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                        let node_path = format!("/dev/block/{}\0", dev_str);
                        let makedev = ((maj as libc::dev_t) << 8) | (min as libc::dev_t);
                        unsafe {
                            libc::mknod(
                                node_path.as_ptr() as *const _,
                                libc::S_IFBLK | 0o660,
                                makedev,
                            );
                        }

                        // Parse uevent to create by-name symlinks
                        let uevent_path = format!("/sys/class/block/{}/uevent", dev_str);
                        if let Ok(uevent_content) = std::fs::read_to_string(&uevent_path) {
                            for line in uevent_content.lines() {
                                if let Some(partname) = line.strip_prefix("PARTNAME=") {
                                    let partname = partname.trim();
                                    if !partname.is_empty() {
                                        let target = format!("/dev/block/{}\0", dev_str);
                                        let byname1 = format!("/dev/block/bootdevice/by-name/{}\0", partname);
                                        let byname2 = format!("/dev/block/by-name/{}\0", partname);
                                        unsafe {
                                            libc::symlink(target.as_ptr() as *const _, byname1.as_ptr() as *const _);
                                            libc::symlink(target.as_ptr() as *const _, byname2.as_ptr() as *const _);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn mount_fs(source: &str, target: &str, fstype: &str, flags: libc::c_ulong) {
    let c_source = CString::new(source).unwrap();
    let c_target = CString::new(target).unwrap();
    let c_fstype = CString::new(fstype).unwrap();

    unsafe {
        libc::mount(
            c_source.as_ptr(),
            c_target.as_ptr(),
            c_fstype.as_ptr(),
            flags,
            std::ptr::null(),
        );
    }
}

pub fn vibrate(ms: u32) {
    let paths = [
        "/sys/class/timed_output/vibrator/enable",
        "/sys/devices/virtual/timed_output/vibrator/enable",
    ];
    for p in &paths {
        if let Ok(mut f) = OpenOptions::new().write(true).open(p) {
            let _ = writeln!(f, "{}", ms);
            break;
        }
    }
}

pub fn haptic_boot_pattern() {
    vibrate(120);
    thread::sleep(Duration::from_millis(150));
    vibrate(120);
}

pub fn log_kmsg(msg: &str) {
    if let Ok(mut f) = OpenOptions::new().write(true).open("/dev/kmsg") {
        let _ = writeln!(f, "<6>Rikka OS: {}", msg);
    }
    println!("[Rikka OS] {}", msg);
}

pub struct MemInfo {
    pub total_mb: u64,
    pub free_mb: u64,
}

pub fn get_meminfo() -> MemInfo {
    let mut info: libc::sysinfo = unsafe { std::mem::zeroed() };
    let res = unsafe { libc::sysinfo(&mut info) };
    if res == 0 {
        let total = (info.totalram as u64 * info.mem_unit as u64) / (1024 * 1024);
        let free = (info.freeram as u64 * info.mem_unit as u64) / (1024 * 1024);
        MemInfo { total_mb: total, free_mb: free }
    } else {
        MemInfo { total_mb: 1536, free_mb: 1200 }
    }
}

pub fn get_battery_capacity() -> u32 {
    let path = "/sys/class/power_supply/battery/capacity";
    if let Ok(mut f) = OpenOptions::new().read(true).open(path) {
        let mut content = String::new();
        if f.read_to_string(&mut content).is_ok() {
            if let Ok(cap) = content.trim().parse::<u32>() {
                return cap;
            }
        }
    }
    100
}

pub fn get_battery_charging() -> bool {
    let path = "/sys/class/power_supply/battery/status";
    if let Ok(mut f) = OpenOptions::new().read(true).open(path) {
        let mut content = String::new();
        if f.read_to_string(&mut content).is_ok() {
            return content.trim() == "Charging";
        }
    }
    false
}

pub fn get_brightness() -> u32 {
    let path = "/sys/class/leds/lcd-backlight/brightness";
    if let Ok(mut f) = OpenOptions::new().read(true).open(path) {
        let mut content = String::new();
        if f.read_to_string(&mut content).is_ok() {
            if let Ok(val) = content.trim().parse::<u32>() {
                return val;
            }
        }
    }
    255
}

pub fn set_brightness(val: u32) {
    let path = "/sys/class/leds/lcd-backlight/brightness";
    if let Ok(mut f) = OpenOptions::new().write(true).open(path) {
        let clamped = val.clamp(10, 365);
        let _ = writeln!(f, "{}", clamped);
    }
}

pub fn reboot_to_recovery() {
    log_kmsg("Rebooting to recovery / TWRP...");
    vibrate(200);
    // Write recovery boot command to misc partition if available
    for misc_dev in &["/dev/block/bootdevice/by-name/misc", "/dev/block/by-name/misc", "/dev/block/mmcblk0p24"] {
        if let Ok(mut f) = OpenOptions::new().write(true).open(misc_dev) {
            let mut bootloader_msg = [0u8; 1088];
            let cmd = b"boot-recovery";
            bootloader_msg[0..cmd.len()].copy_from_slice(cmd);
            let rec = b"recovery\n";
            bootloader_msg[64..64 + rec.len()].copy_from_slice(rec);
            let _ = f.write_all(&bootloader_msg);
            let _ = f.sync_all();
            log_kmsg("Wrote boot-recovery command to misc partition");
            break;
        }
    }
    unsafe {
        libc::sync();
        libc::syscall(libc::SYS_reboot, 0xfee1deadu32 as libc::c_int, 672274793i32, 0xa1b2c3d4u32 as libc::c_int, b"recovery\0".as_ptr());
        libc::reboot(libc::RB_AUTOBOOT);
    }
}

pub fn init_rear_flash_watchdog() {
    thread::spawn(|| {
        loop {
            if REAR_FLASH_ACTIVE.load(Ordering::Relaxed) {
                // Heartbeat to reset SM5703 PMIC hardware timer (1000ms timeout)
                let _ = OpenOptions::new().write(true).open("/sys/class/camera/flash/rear_flash")
                    .map(|mut f| writeln!(f, "1"));
            }
            thread::sleep(Duration::from_millis(350));
        }
    });
}

pub fn set_rear_flash(enable: bool) {
    REAR_FLASH_ACTIVE.store(enable, Ordering::Relaxed);
    let val = if enable { "1" } else { "0" };
    let _ = OpenOptions::new().write(true).open("/sys/class/camera/flash/rear_flash")
        .map(|mut f| writeln!(f, "{}", val));
}

pub fn get_rear_flash() -> bool {
    REAR_FLASH_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_front_flash(enable: bool) {
    let val = if enable { "1" } else { "0" };
    let _ = OpenOptions::new().write(true).open("/sys/class/camera/flash/front_flash")
        .map(|mut f| writeln!(f, "{}", val));
}

pub fn get_front_flash() -> bool {
    if let Ok(mut f) = OpenOptions::new().read(true).open("/sys/class/camera/flash/front_flash") {
        let mut s = String::new();
        if f.read_to_string(&mut s).is_ok() {
            return s.contains("1");
        }
    }
    false
}

pub fn set_both_flashes(enable: bool) {
    set_rear_flash(enable);
    set_front_flash(enable);
}

#[allow(dead_code)]
pub fn set_torch(enable: bool) {
    set_rear_flash(enable);
}

#[allow(dead_code)]
pub fn get_torch() -> bool {
    get_rear_flash()
}

pub fn power_off() {
    log_kmsg("Powering off...");
    vibrate(300);
    unsafe {
        libc::sync();
        libc::reboot(libc::RB_POWER_OFF);
    }
}
