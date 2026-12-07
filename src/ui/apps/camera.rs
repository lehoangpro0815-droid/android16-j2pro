use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::draw_home_bar;

#[derive(Clone, Copy, PartialEq)]
pub enum CameraLens {
    Rear,  // sr846 8MP
    Front, // s5k5e3yx 5MP
}

#[derive(Clone, Copy, PartialEq)]
pub enum CameraFlashMode {
    Off,
    On,
    Torch,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CamShmHeader {
    pub magic: u32,
    pub seq: u32,
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub camera_id: u32,
    pub frame_size: u32,
    pub active_idx: u32,
    pub status: u32,
}

pub struct CameraBridgeClient {
    shm_fd: Option<i32>,
    shm_ptr: *const u8,
    shm_size: usize,
}

impl CameraBridgeClient {
    pub fn new() -> Self {
        CameraBridgeClient {
            shm_fd: None,
            shm_ptr: std::ptr::null(),
            shm_size: 921636, // 36 + 2 * 460800
        }
    }

    fn try_connect(&mut self) -> bool {
        if !self.shm_ptr.is_null() {
            return true;
        }
        let c_path = std::ffi::CString::new("/tmp/cam_frame.shm").unwrap();
        let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDONLY) };
        if fd < 0 {
            return false;
        }
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                self.shm_size,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if ptr == libc::MAP_FAILED || ptr.is_null() {
            unsafe { libc::close(fd); }
            return false;
        }
        self.shm_fd = Some(fd);
        self.shm_ptr = ptr as *const u8;
        true
    }

    pub fn get_frame(&mut self) -> Option<(u32, u32, &'static [u8])> {
        if !self.try_connect() {
            return None;
        }
        unsafe {
            let header = &*(self.shm_ptr as *const CamShmHeader);
            if header.magic != 0x52494B41 || header.status != 1 || header.seq == 0 {
                return None;
            }
            let active = (header.active_idx & 1) as usize;
            let offset = 36 + active * 460800;
            let slice = std::slice::from_raw_parts(self.shm_ptr.add(offset), 460800);
            Some((header.seq, header.camera_id, slice))
        }
    }
}

impl Drop for CameraBridgeClient {
    fn drop(&mut self) {
        if !self.shm_ptr.is_null() && self.shm_ptr != libc::MAP_FAILED as *const u8 {
            unsafe {
                libc::munmap(self.shm_ptr as *mut libc::c_void, self.shm_size);
            }
        }
        if let Some(fd) = self.shm_fd {
            unsafe {
                libc::close(fd);
            }
        }
    }
}

pub fn save_bmp(nv21: &[u8], is_front: bool, path: &str) -> std::io::Result<()> {
    if nv21.len() < 460800 {
        return Ok(());
    }
    let w: u32 = 480;
    let h: u32 = 640;
    let row_padding = (4 - ((w * 3) % 4)) % 4;
    let image_size = (w * 3 + row_padding) * h;
    let file_size = 54 + image_size;

    let mut buf = Vec::with_capacity(file_size as usize);
    // BMP Header (14 bytes)
    buf.extend_from_slice(b"BM");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(&[0, 0, 0, 0]);
    buf.extend_from_slice(&54u32.to_le_bytes());

    // DIB Header (40 bytes)
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(w as i32).to_le_bytes());
    buf.extend_from_slice(&(h as i32).to_le_bytes()); // bottom-to-top
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&24u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&image_size.to_le_bytes());
    buf.extend_from_slice(&2835u32.to_le_bytes());
    buf.extend_from_slice(&2835u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    let y_plane = &nv21[0..307200];
    let uv_plane = &nv21[307200..460800];

    for ry in (0..h).rev() {
        for rx in 0..w {
            let (sx, sy) = if is_front {
                (ry as usize, rx as usize)
            } else {
                (ry as usize, 479 - rx as usize)
            };
            let y_val = y_plane[sy * 640 + sx] as i32;
            let uv_idx = (sy / 2) * 640 + (sx & !1);
            let v_val = uv_plane[uv_idx] as i32 - 128;
            let u_val = uv_plane[uv_idx + 1] as i32 - 128;

            let r = (y_val + ((359 * v_val) >> 8)).clamp(0, 255) as u8;
            let g = (y_val - ((88 * u_val + 183 * v_val) >> 8)).clamp(0, 255) as u8;
            let b = (y_val + ((454 * u_val) >> 8)).clamp(0, 255) as u8;

            buf.push(b);
            buf.push(g);
            buf.push(r);
        }
        for _ in 0..row_padding {
            buf.push(0);
        }
    }
    std::fs::create_dir_all("/data/photos")?;
    std::fs::write(path, buf)?;
    Ok(())
}

pub struct CameraApp {
    lens: CameraLens,
    flash_mode: CameraFlashMode,
    shutter_flash_frames: u32,
    photos_taken: u32,
    bridge: CameraBridgeClient,
    last_frame: Vec<u8>,
    status_msg: String,
    status_frames: u32,
}

impl CameraApp {
    pub fn new() -> Self {
        // Signal bridge to activate rear camera (0)
        let _ = std::fs::write("/tmp/cam_cmd", b"0\n");

        CameraApp {
            lens: CameraLens::Rear,
            flash_mode: CameraFlashMode::Off,
            shutter_flash_frames: 0,
            photos_taken: 0,
            bridge: CameraBridgeClient::new(),
            last_frame: Vec::new(),
            status_msg: String::new(),
            status_frames: 0,
        }
    }

    pub fn toggle_flash(&mut self) {
        self.flash_mode = match self.flash_mode {
            CameraFlashMode::Off => CameraFlashMode::On,
            CameraFlashMode::On => {
                if self.lens == CameraLens::Rear {
                    sys::set_rear_flash(true);
                } else {
                    sys::set_front_flash(true);
                }
                CameraFlashMode::Torch
            }
            CameraFlashMode::Torch => {
                sys::set_both_flashes(false);
                CameraFlashMode::Off
            }
        };
    }

    pub fn update(&mut self, input: &InputManager, screen_w: usize, screen_h: usize) -> bool {
        // Hardware Home key exits
        if input.home_pressed {
            if self.flash_mode == CameraFlashMode::Torch {
                sys::set_both_flashes(false);
            }
            sys::vibrate(30);
            return true;
        }

        if self.shutter_flash_frames > 0 {
            self.shutter_flash_frames -= 1;
        }
        if self.status_frames > 0 {
            self.status_frames -= 1;
        }

        if input.is_tap {
            let tx = input.tap_x;
            let ty = input.tap_y;

            // Back button (< Back) at (10, 30) to (95, 75)
            if tx >= 10 && tx <= 95 && ty >= 30 && ty <= 75 {
                if self.flash_mode == CameraFlashMode::Torch {
                    sys::set_both_flashes(false);
                }
                sys::vibrate(30);
                return true;
            }

            // Top Flash button (right side: w - 80..w - 10, 30..75)
            if tx >= (screen_w as i32) - 80 && tx <= (screen_w as i32) - 10 && ty >= 30 && ty <= 75 {
                self.toggle_flash();
                sys::vibrate(35);
                return false;
            }

            // Bottom-left Flash button (cx = 60, cy = h - 90, r = 30)
            let fcx = 60;
            let fcy = (screen_h as i32) - 90;
            let f_dist2 = (tx - fcx) * (tx - fcx) + (ty - fcy) * (ty - fcy);
            if f_dist2 <= 30 * 30 {
                self.toggle_flash();
                sys::vibrate(35);
                return false;
            }

            // Shutter button at center bottom (cx = w/2, cy = h - 90, r = 40)
            let scx = (screen_w as i32) / 2;
            let scy = (screen_h as i32) - 90;
            let s_dist2 = (tx - scx) * (tx - scx) + (ty - scy) * (ty - scy);
            if s_dist2 <= 40 * 40 {
                self.shutter_flash_frames = 3;
                self.photos_taken += 1;
                sys::vibrate(80);

                // Hardware Flash burst
                if self.flash_mode != CameraFlashMode::Off {
                    if self.lens == CameraLens::Rear {
                        sys::set_rear_flash(true);
                        std::thread::sleep(std::time::Duration::from_millis(60));
                        sys::set_rear_flash(false);
                    } else {
                        sys::set_front_flash(true);
                        std::thread::sleep(std::time::Duration::from_millis(60));
                        sys::set_front_flash(false);
                    }
                }

                // Save real BMP photo to /data/photos/
                if !self.last_frame.is_empty() {
                    let path = format!("/data/photos/IMG_{:04}.bmp", self.photos_taken);
                    let is_front = self.lens == CameraLens::Front;
                    if let Ok(_) = save_bmp(&self.last_frame, is_front, &path) {
                        self.status_msg = format!("SAVED IMG_{:04}.bmp", self.photos_taken);
                        self.status_frames = 60;
                    }
                } else {
                    self.status_msg = format!("PHOTO #{:04} CAPTURED", self.photos_taken);
                    self.status_frames = 60;
                }
                return false;
            }

            // Lens Switch button at bottom right (cx = w - 60, cy = h - 90, r = 30)
            let lcx = (screen_w as i32) - 60;
            let lcy = (screen_h as i32) - 90;
            let l_dist2 = (tx - lcx) * (tx - lcx) + (ty - lcy) * (ty - lcy);
            if l_dist2 <= 30 * 30 {
                self.lens = match self.lens {
                    CameraLens::Rear => {
                        let _ = std::fs::write("/tmp/cam_cmd", b"1\n");
                        CameraLens::Front
                    }
                    CameraLens::Front => {
                        let _ = std::fs::write("/tmp/cam_cmd", b"0\n");
                        CameraLens::Rear
                    }
                };

                if self.flash_mode == CameraFlashMode::Torch {
                    if self.lens == CameraLens::Rear {
                        sys::set_front_flash(false);
                        sys::set_rear_flash(true);
                    } else {
                        sys::set_rear_flash(false);
                        sys::set_front_flash(true);
                    }
                }
                sys::vibrate(40);
                return false;
            }
        }

        false
    }

    pub fn draw(&mut self, fb: &mut Framebuffer) {
        let w = fb.width;
        let h = fb.height;

        // If shutter flash active, show white screen flash
        if self.shutter_flash_frames > 0 {
            fb.clear(0x00FFFFFF);
            return;
        }

        // Deep camera black
        fb.clear(0x00000000);

        // Fetch latest live camera frame from bridge
        if let Some((_seq, _cam_id, frame_slice)) = self.bridge.get_frame() {
            self.last_frame.clear();
            self.last_frame.extend_from_slice(frame_slice);
        } else if self.last_frame.is_empty() {
            // Fallback check /tmp/cam_frame.raw
            if let Ok(raw_bytes) = std::fs::read("/tmp/cam_frame.raw") {
                if raw_bytes.len() >= 460800 {
                    self.last_frame = raw_bytes;
                }
            }
        }

        // Top control bar (y = 0..80)
        fb.draw_text(16, 42, "< Back", 2, 0x00FFFFFF);

        let title = match self.lens {
            CameraLens::Rear => "PHOTO 8MP (SR846)",
            CameraLens::Front => "SELFIE 5MP (S5K5E3YX)",
        };
        let tw = title.len() * 9 * 1;
        fb.draw_text((w - tw) / 2, 46, title, 1, 0x00FFD60A);

        let flash_str = match self.flash_mode {
            CameraFlashMode::Off => "FL: OFF",
            CameraFlashMode::Torch => "FL: TORCH",
            CameraFlashMode::On => "FL: ON",
        };
        let fw = flash_str.len() * 9 * 1;
        let flash_col = if self.flash_mode == CameraFlashMode::Torch { 0x00FFD60A } else { 0x008E8E93 };
        fb.draw_text(w - fw - 16, 46, flash_str, 1, flash_col);

        // Viewfinder Viewport (y = 80..780, h = 680)
        let vf_x = 10;
        let vf_y = 80;
        let vf_w = w - 20; // 520
        let vf_h = 680;

        // Viewfinder background
        fb.draw_rect(vf_x, vf_y, vf_w, vf_h, 0x00111113);

        // Draw live viewfinder stream if frame available!
        if !self.last_frame.is_empty() {
            let is_front = self.lens == CameraLens::Front;
            let img_x = vf_x + (vf_w - 480) / 2; // 30
            let img_y = vf_y + (vf_h - 640) / 2; // 100
            fb.draw_nv21_frame(&self.last_frame, is_front, img_x, img_y);
        } else {
            // Placeholder while daemon starts
            let cx = (w / 2) as i32;
            let cy = (vf_y + vf_h / 2) as i32;
            fb.draw_circle(cx, cy, 36, 0x001C1C1E);
            fb.draw_circle(cx, cy, 32, 0x000A84FF);
            fb.draw_circle(cx, cy, 14, 0x00000000);

            let msg = "CONNECTING CAMERA SENSOR...";
            let mw = msg.len() * 9 * 1;
            fb.draw_text((w - mw) / 2, (cy + 50) as usize, msg, 1, 0x00FFD60A);

            let sub = "SuperPix SR846 / Samsung S5K5E30";
            let sw = sub.len() * 9 * 1;
            fb.draw_text((w - sw) / 2, (cy + 75) as usize, sub, 1, 0x008E8E93);
        }

        // Viewfinder framing crosshairs / grid lines
        let third_x1 = vf_x + vf_w / 3;
        let third_x2 = vf_x + (vf_w * 2) / 3;
        let third_y1 = vf_y + vf_h / 3;
        let third_y2 = vf_y + (vf_h * 2) / 3;

        fb.draw_rect(third_x1, vf_y, 1, vf_h, 0x00333338);
        fb.draw_rect(third_x2, vf_y, 1, vf_h, 0x00333338);
        fb.draw_rect(vf_x, third_y1, vf_w, 1, 0x00333338);
        fb.draw_rect(vf_x, third_y2, vf_w, 1, 0x00333338);

        // Corner viewfinder reticles (Yellow)
        let ret_len = 24;
        let ret_col = 0x00FFD60A;
        // Top-left
        fb.draw_rect(vf_x + 10, vf_y + 10, ret_len, 2, ret_col);
        fb.draw_rect(vf_x + 10, vf_y + 10, 2, ret_len, ret_col);
        // Top-right
        fb.draw_rect(vf_x + vf_w - 10 - ret_len, vf_y + 10, ret_len, 2, ret_col);
        fb.draw_rect(vf_x + vf_w - 12, vf_y + 10, 2, ret_len, ret_col);
        // Bottom-left
        fb.draw_rect(vf_x + 10, vf_y + vf_h - 12, ret_len, 2, ret_col);
        fb.draw_rect(vf_x + 10, vf_y + vf_h - 10 - ret_len, 2, ret_len, ret_col);
        // Bottom-right
        fb.draw_rect(vf_x + vf_w - 10 - ret_len, vf_y + vf_h - 12, ret_len, 2, ret_col);
        fb.draw_rect(vf_x + vf_w - 12, vf_y + vf_h - 10 - ret_len, 2, ret_len, ret_col);

        // Center focus reticle
        let ccx = (w / 2) as i32;
        let ccy = (vf_y + vf_h / 2) as i32;
        fb.draw_circle(ccx, ccy, 18, 0x00FFD60A);
        fb.draw_circle(ccx, ccy, 17, 0x00000000);

        // Live camera diagnostic badge
        let badge = match self.lens {
            CameraLens::Rear => "REAR: 640x480 NV21 @ 30FPS (LIVE)",
            CameraLens::Front => "FRONT: 640x480 NV21 @ 30FPS (LIVE)",
        };
        let bw = badge.len() * 9 * 1;
        fb.draw_rect((w - bw) / 2 - 8, vf_y + 12, bw + 16, 20, 0x00000000);
        fb.draw_text((w - bw) / 2, vf_y + 16, badge, 1, 0x0030D158);

        // Status notification toast
        if self.status_frames > 0 && !self.status_msg.is_empty() {
            let smw = self.status_msg.len() * 9 * 1;
            let toast_y = vf_y + vf_h - 45;
            fb.draw_rect((w - smw) / 2 - 12, toast_y - 4, smw + 24, 26, 0x001C1C1E);
            fb.draw_text((w - smw) / 2, toast_y, &self.status_msg, 1, 0x00FFD60A);
        }

        // Mode Selector: [ ВИДЕО   ФОТО   ПОРТРЕТ ]
        let mode_y = 752;
        fb.draw_sf_text_centered(w / 2, mode_y, "ФОТО", 1, 0xFFFFD60A, false);
        fb.draw_sf_text((w / 2).saturating_sub(90), mode_y, "ВИДЕО", 1, 0x80FFFFFF, false);
        fb.draw_sf_text(w / 2 + 40, mode_y, "ПОРТРЕТ", 1, 0x80FFFFFF, false);

        // Bottom Control Bar (y = 780..960)
        let bar_y = 780;
        fb.draw_rect(0, bar_y, w, h - bar_y, 0x00000000);

        // Center Shutter Button (1:1 Apple Camera Shutter)
        let scx = (w / 2) as i32;
        let scy = (h as i32) - 90;
        fb.draw_circle(scx, scy, 38, 0xFFFFFFFF); // Outer white ring
        fb.draw_circle(scx, scy, 34, 0xFF000000); // Dark gap
        fb.draw_circle(scx, scy, 30, 0xFFFFFFFF); // Solid white center button

        // Right Lens Switch Button (Circular button with dual-arrow flip glyph)
        let lcx = (w as i32) - 60;
        let lcy = (h as i32) - 90;
        fb.draw_circle(lcx, lcy, 26, 0xFF1C1C1E);
        // Dual rotating arrows vector
        for a in 0..10 {
            let rad = (a as f32) * 0.25;
            let ax1 = lcx + (rad.cos() * 11.0) as i32;
            let ay1 = lcy + (rad.sin() * 11.0) as i32;
            fb.draw_pixel_alpha(ax1 as usize, ay1 as usize, 0xFFFFFFFF);
            let ax2 = lcx - (rad.cos() * 11.0) as i32;
            let ay2 = lcy - (rad.sin() * 11.0) as i32;
            fb.draw_pixel_alpha(ax2 as usize, ay2 as usize, 0xFFFFFFFF);
        }
        // Arrow heads
        fb.draw_pixel_alpha((lcx + 11) as usize, (lcy - 2) as usize, 0xFFFFFFFF);
        fb.draw_pixel_alpha((lcx + 11) as usize, (lcy + 2) as usize, 0xFFFFFFFF);
        fb.draw_pixel_alpha((lcx - 11) as usize, (lcy - 2) as usize, 0xFFFFFFFF);
        fb.draw_pixel_alpha((lcx - 11) as usize, (lcy + 2) as usize, 0xFFFFFFFF);

        // Left Photo Gallery Thumbnail Button
        let fcx = 60;
        let fcy = (h as i32) - 90;
        fb.draw_squircle((fcx - 24) as usize, (fcy - 24) as usize, 48, 48, 12, 0xFF1C1C1E);
        fb.draw_circle(fcx, fcy, 12, 0xFF3A3A3C);
        fb.draw_circle(fcx, fcy, 6, 0xFF8E8E93);

        draw_home_bar(fb);
    }
}
