use std::fs::{File, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::ptr;
use std::thread;
use std::time::Duration;
use crate::font::{get_glyph, get_clock_glyph, FONT_WIDTH, FONT_HEIGHT, CLOCK_WIDTH, CLOCK_HEIGHT, text_width, clock_text_width};

const FBIOGET_VSCREENINFO: libc::c_int = 0x4600;
const FBIOPUT_VSCREENINFO: libc::c_int = 0x4601;
const FBIOGET_FSCREENINFO: libc::c_int = 0x4602;
const FBIOBLANK: libc::c_int = 0x4611;
const FB_BLANK_UNBLANK: libc::c_int = 0;

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
pub struct FbBitfield {
    pub offset: u32,
    pub length: u32,
    pub msb_right: u32,
}

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
pub struct FbVarScreeninfo {
    pub xres: u32,
    pub yres: u32,
    pub xres_virtual: u32,
    pub yres_virtual: u32,
    pub xoffset: u32,
    pub yoffset: u32,
    pub bits_per_pixel: u32,
    pub grayscale: u32,
    pub red: FbBitfield,
    pub green: FbBitfield,
    pub blue: FbBitfield,
    pub transp: FbBitfield,
    pub nonstd: u32,
    pub activate: u32,
    pub height: u32,
    pub width: u32,
    pub accel_flags: u32,
    pub pixclock: u32,
    pub left_margin: u32,
    pub right_margin: u32,
    pub upper_margin: u32,
    pub lower_margin: u32,
    pub hsync_len: u32,
    pub vsync_len: u32,
    pub sync: u32,
    pub vmode: u32,
    pub rotate: u32,
    pub colorspace: u32,
    pub reserved: [u32; 4],
}

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
pub struct FbFixScreeninfo {
    pub id: [u8; 16],
    pub smem_start: libc::c_ulong,
    pub smem_len: u32,
    pub type_: u32,
    pub type_aux: u32,
    pub visual: u32,
    pub xpanstep: u16,
    pub ypanstep: u16,
    pub ywrapstep: u16,
    pub line_length: u32,
    pub mmio_start: libc::c_ulong,
    pub mmio_len: u32,
    pub accel: u32,
    pub capabilities: u16,
    pub reserved: [u16; 2],
}

pub struct Framebuffer {
    pub width: usize,
    pub height: usize,
    pub bpp: usize,
    pub stride: usize,
    pub smem_len: usize,
    pub var_info: FbVarScreeninfo,
    pub current_buffer: usize,
    fb_mem: *mut u8,
    back_buffer: Vec<u32>,
    file: File,
}

impl Framebuffer {
    pub fn open() -> Result<Self, String> {
        let paths = ["/dev/graphics/fb0", "/dev/fb0"];
        let mut file_opt = None;

        for _attempt in 0..2 {
            for path in &paths {
                if let Ok(f) = OpenOptions::new().read(true).write(true).open(path) {
                    file_opt = Some((f, *path));
                    break;
                }
            }
            if file_opt.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }

        let (file, _used_path) = match file_opt {
            Some(pair) => pair,
            None => return Err("Could not open /dev/fb0 or /dev/graphics/fb0".to_string()),
        };

        let fd = file.as_raw_fd();
        let mut var_info: FbVarScreeninfo = Default::default();
        let mut fix_info: FbFixScreeninfo = Default::default();

        unsafe {
            libc::ioctl(fd, FBIOBLANK as _, FB_BLANK_UNBLANK);

            if libc::ioctl(fd, FBIOGET_VSCREENINFO as _, &mut var_info) < 0 {
                return Err("ioctl FBIOGET_VSCREENINFO failed".to_string());
            }
            if libc::ioctl(fd, FBIOGET_FSCREENINFO as _, &mut fix_info) < 0 {
                return Err("ioctl FBIOGET_FSCREENINFO failed".to_string());
            }

            // Ensure yres_virtual is at least 2x yres for smooth double buffering
            if var_info.yres_virtual < var_info.yres * 2 {
                var_info.yres_virtual = var_info.yres * 2;
                let _ = libc::ioctl(fd, FBIOPUT_VSCREENINFO as _, &mut var_info);
            }
        }

        let width = var_info.xres as usize;
        let height = var_info.yres as usize;
        let bpp = var_info.bits_per_pixel as usize;
        let line_length = fix_info.line_length as usize;
        let stride = if bpp > 0 { line_length / (bpp / 8) } else { width };
        let smem_len = fix_info.smem_len as usize;

        let fb_mem = unsafe {
            libc::mmap(
                ptr::null_mut(),
                smem_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };

        if fb_mem == libc::MAP_FAILED {
            return Err("mmap framebuffer memory failed".to_string());
        }

        let back_buffer = vec![0u32; width * height];

        Ok(Framebuffer {
            width,
            height,
            bpp,
            stride,
            smem_len,
            var_info,
            current_buffer: 0,
            fb_mem: fb_mem as *mut u8,
            back_buffer,
            file,
        })
    }
    #[allow(dead_code)]
    pub fn new_mock(width: usize, height: usize) -> Self {
        let dummy_file = OpenOptions::new().read(true).open("/dev/null").unwrap();
        Framebuffer {
            width,
            height,
            bpp: 32,
            stride: width,
            smem_len: 0,
            var_info: Default::default(),
            current_buffer: 0,
            fb_mem: ptr::null_mut(),
            back_buffer: vec![0; width * height],
            file: dummy_file,
        }
    }

    #[allow(dead_code)]
    pub fn get_buffer(&self) -> &[u32] {
        &self.back_buffer
    }

    pub fn clear(&mut self, color: u32) {
        self.back_buffer.fill(color);
    }

    #[inline(always)]
    pub fn draw_pixel(&mut self, x: usize, y: usize, color: u32) {
        if x < self.width && y < self.height {
            self.back_buffer[y * self.width + x] = color;
        }
    }

    pub fn draw_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);

        for cy in y..y_end {
            let row_offset = cy * self.width;
            for cx in x..x_end {
                self.back_buffer[row_offset + cx] = color;
            }
        }
    }

    pub fn draw_circle(&mut self, cx: i32, cy: i32, radius: i32, color: u32) {
        let r2 = radius * radius;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy <= r2 {
                    let px = cx + dx;
                    let py = cy + dy;
                    if px >= 0 && (px as usize) < self.width && py >= 0 && (py as usize) < self.height {
                        self.back_buffer[(py as usize) * self.width + (px as usize)] = color;
                    }
                }
            }
        }
    }

    pub fn draw_rounded_rect(&mut self, x: usize, y: usize, w: usize, h: usize, r: usize, color: u32) {
        if w == 0 || h == 0 {
            return;
        }
        let r = r.min(w / 2).min(h / 2);
        
        self.draw_rect(x + r, y, w - 2 * r, h, color);
        self.draw_rect(x, y + r, r, h - 2 * r, color);
        self.draw_rect(x + w - r, y + r, r, h - 2 * r, color);

        let r_i32 = r as i32;
        let r2 = r_i32 * r_i32;
        let corners = [
            (x as i32 + r_i32, y as i32 + r_i32),
            ((x + w) as i32 - r_i32 - 1, y as i32 + r_i32),
            (x as i32 + r_i32, (y + h) as i32 - r_i32 - 1),
            ((x + w) as i32 - r_i32 - 1, (y + h) as i32 - r_i32 - 1),
        ];

        for &(ccx, ccy) in &corners {
            for dy in -r_i32..=r_i32 {
                for dx in -r_i32..=r_i32 {
                    if dx * dx + dy * dy <= r2 {
                        let px = ccx + dx;
                        let py = ccy + dy;
                        if px >= 0 && (px as usize) < self.width && py >= 0 && (py as usize) < self.height {
                            self.back_buffer[(py as usize) * self.width + (px as usize)] = color;
                        }
                    }
                }
            }
        }
    }

    pub fn draw_text(&mut self, start_x: usize, start_y: usize, text: &str, scale: usize, color: u32) {
        let mut cur_x = start_x;
        let cur_y = start_y;
        let scale = scale.max(1);

        for ch in text.chars() {
            if ch == '\n' {
                cur_x = start_x;
                continue;
            }
            let glyph = get_glyph(ch);
            for row in 0..FONT_HEIGHT {
                let bits = glyph[row];
                for col in 0..FONT_WIDTH {
                    if (bits & (1 << (7 - col))) != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                self.draw_pixel(cur_x + col * scale + sx, cur_y + row * scale + sy, color);
                            }
                        }
                    }
                }
            }
            cur_x += (FONT_WIDTH + 1) * scale;
        }
    }

    #[allow(dead_code)]
    pub fn draw_progress_bar(&mut self, x: usize, y: usize, w: usize, h: usize, progress: f32, bg_color: u32, fg_color: u32) {
        let r = h / 2;
        self.draw_rounded_rect(x, y, w, h, r, bg_color);

        let progress = progress.clamp(0.0, 1.0);
        let filled_w = ((w as f32) * progress) as usize;
        if filled_w > h {
            self.draw_rounded_rect(x, y, filled_w, h, r, fg_color);
        } else if filled_w > 0 {
            self.draw_rect(x + r, y, filled_w, h, fg_color);
        }
    }

    pub fn swap_buffers(&mut self) {
        let dst_ptr = self.fb_mem as *mut u32;
        if dst_ptr.is_null() {
            return;
        }

        let buffer_offset = self.current_buffer * (self.stride * self.height);

        unsafe {
            if self.stride == self.width {
                ptr::copy_nonoverlapping(
                    self.back_buffer.as_ptr(),
                    dst_ptr.add(buffer_offset),
                    self.width * self.height,
                );
            } else {
                for y in 0..self.height {
                    let src = self.back_buffer.as_ptr().add(y * self.width);
                    let dst = dst_ptr.add(buffer_offset + y * self.stride);
                    ptr::copy_nonoverlapping(src, dst, self.width);
                }
            }

            // Flip buffer via FBIOPUT_VSCREENINFO and FBIOPAN_DISPLAY
            self.var_info.yoffset = (self.current_buffer * self.height) as u32;
            libc::ioctl(self.file.as_raw_fd(), FBIOPUT_VSCREENINFO as _, &mut self.var_info);
            libc::ioctl(self.file.as_raw_fd(), 0x4606 as _, &mut self.var_info);
            let _ = std::fs::write("/sys/class/graphics/fb0/blank", "0\n");
            let _ = std::fs::write("/sys/class/leds/lcd-backlight/brightness", "365\n");
        }

        // Toggle between buffer 0 and buffer 1
        if self.var_info.yres_virtual >= (self.height as u32) * 2 {
            self.current_buffer = 1 - self.current_buffer;
        }
    }

    /// Fast NV21 YUV420sp -> RGB conversion and rotation directly onto the back buffer
    pub fn draw_nv21_frame(&mut self, nv21: &[u8], is_front: bool, dst_x: usize, dst_y: usize) {
        if nv21.len() < 460800 {
            return;
        }
        let src_w = 640;
        let dst_w = 480;
        let dst_h = 640;

        let y_plane = &nv21[0..307200];
        let uv_plane = &nv21[307200..460800];

        for ry in 0..dst_h {
            let screen_y = dst_y + ry;
            if screen_y >= self.height {
                break;
            }
            let row_start = screen_y * self.width;

            for rx in 0..dst_w {
                let screen_x = dst_x + rx;
                if screen_x >= self.width {
                    break;
                }

                let (sx, sy) = if is_front {
                    // Front selfie: 270 deg + horizontal mirror (natural mirror reflection)
                    (ry, rx)
                } else {
                    // Rear camera: 90 deg clockwise rotation
                    (ry, 479 - rx)
                };

                let y_val = unsafe { *y_plane.get_unchecked(sy * src_w + sx) } as i32;
                let uv_idx = (sy / 2) * src_w + (sx & !1);
                let v_val = unsafe { *uv_plane.get_unchecked(uv_idx) } as i32 - 128;
                let u_val = unsafe { *uv_plane.get_unchecked(uv_idx + 1) } as i32 - 128;

                let r = (y_val + ((359 * v_val) >> 8)).clamp(0, 255) as u32;
                let g = (y_val - ((88 * u_val + 183 * v_val) >> 8)).clamp(0, 255) as u32;
                let b = (y_val + ((454 * u_val) >> 8)).clamp(0, 255) as u32;

                self.back_buffer[row_start + screen_x] = (r << 16) | (g << 8) | b;
            }
        }
    }

    #[inline(always)]
    pub fn blend_colors(bg: u32, fg: u32) -> u32 {
        let a = (fg >> 24) & 0xFF;
        if a == 255 {
            return fg & 0x00FFFFFF;
        }
        if a == 0 {
            return bg;
        }
        let inv_a = 255 - a;
        let fg_r = (fg >> 16) & 0xFF;
        let fg_g = (fg >> 8) & 0xFF;
        let fg_b = fg & 0xFF;

        let bg_r = (bg >> 16) & 0xFF;
        let bg_g = (bg >> 8) & 0xFF;
        let bg_b = bg & 0xFF;

        let r = (fg_r * a + bg_r * inv_a) >> 8;
        let g = (fg_g * a + bg_g * inv_a) >> 8;
        let b = (fg_b * a + bg_b * inv_a) >> 8;

        (r << 16) | (g << 8) | b
    }

    #[inline(always)]
    pub fn draw_pixel_alpha(&mut self, x: usize, y: usize, color: u32) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            let a = (color >> 24) & 0xFF;
            if a == 255 {
                self.back_buffer[idx] = color & 0x00FFFFFF;
            } else if a > 0 {
                self.back_buffer[idx] = Self::blend_colors(self.back_buffer[idx], color);
            }
        }
    }

    pub fn draw_rect_alpha(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        let a = (color >> 24) & 0xFF;
        if a == 0 { return; }
        if a == 255 {
            self.draw_rect(x, y, w, h, color & 0x00FFFFFF);
            return;
        }
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);

        for cy in y..y_end {
            let row_offset = cy * self.width;
            for cx in x..x_end {
                self.back_buffer[row_offset + cx] = Self::blend_colors(self.back_buffer[row_offset + cx], color);
            }
        }
    }

    pub fn draw_circle_alpha(&mut self, cx: i32, cy: i32, radius: i32, color: u32) {
        let r2 = radius * radius;
        let r_inner2 = (radius - 1) * (radius - 1);
        let base_a = ((color >> 24) & 0xFF) as f32;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    let px = cx + dx;
                    let py = cy + dy;
                    if px >= 0 && (px as usize) < self.width && py >= 0 && (py as usize) < self.height {
                        let c = if d2 > r_inner2 {
                            let d = (d2 as f32).sqrt();
                            let edge_frac = (radius as f32 - d).clamp(0.0, 1.0);
                            let edge_a = (base_a * edge_frac) as u32;
                            (color & 0x00FFFFFF) | (edge_a << 24)
                        } else {
                            color
                        };
                        self.draw_pixel_alpha(px as usize, py as usize, c);
                    }
                }
            }
        }
    }

    pub fn draw_vertical_gradient(&mut self, x: usize, y: usize, w: usize, h: usize, top_color: u32, bot_color: u32) {
        if h == 0 || w == 0 { return; }
        let tr = ((top_color >> 16) & 0xFF) as i32;
        let tg = ((top_color >> 8) & 0xFF) as i32;
        let tb = (top_color & 0xFF) as i32;

        let br = ((bot_color >> 16) & 0xFF) as i32;
        let bg = ((bot_color >> 8) & 0xFF) as i32;
        let bb = (bot_color & 0xFF) as i32;

        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);

        for cy in y..y_end {
            let t = (cy - y) as f32 / (h as f32);
            let r = (tr as f32 + (br - tr) as f32 * t) as u32;
            let g = (tg as f32 + (bg - tg) as f32 * t) as u32;
            let b = (tb as f32 + (bb - tb) as f32 * t) as u32;
            let row_color = (r << 16) | (g << 8) | b;
            let row_offset = cy * self.width;
            for cx in x..x_end {
                self.back_buffer[row_offset + cx] = row_color;
            }
        }
    }

    pub fn draw_squircle(&mut self, x: usize, y: usize, w: usize, h: usize, r: usize, color: u32) {
        if w == 0 || h == 0 { return; }
        let r = r.min(w / 2).min(h / 2).max(1);
        let rf = r as f32;
        let w_i = w as i32;
        let h_i = h as i32;
        let r_i = r as i32;
        let base_a = ((color >> 24) & 0xFF) as f32;

        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);

        for cy in y..y_end {
            let py = (cy - y) as i32;
            let dy = if py < r_i {
                (r_i - py) as f32 / rf
            } else if py >= h_i - r_i {
                (py - (h_i - 1 - r_i)) as f32 / rf
            } else {
                0.0
            };

            let row_offset = cy * self.width;
            for cx in x..x_end {
                let px = (cx - x) as i32;
                let dx = if px < r_i {
                    (r_i - px) as f32 / rf
                } else if px >= w_i - r_i {
                    (px - (w_i - 1 - r_i)) as f32 / rf
                } else {
                    0.0
                };

                if dx == 0.0 && dy == 0.0 {
                    self.back_buffer[row_offset + cx] = Self::blend_colors(self.back_buffer[row_offset + cx], color);
                } else {
                    let d4 = dx * dx * dx * dx + dy * dy * dy * dy;
                    if d4 <= 1.0 {
                        let pixel_color = if d4 > 0.85 {
                            let edge_frac = (1.0 - d4) / 0.15;
                            let a = (base_a * edge_frac.clamp(0.0, 1.0)) as u32;
                            (color & 0x00FFFFFF) | (a << 24)
                        } else {
                            color
                        };
                        self.back_buffer[row_offset + cx] = Self::blend_colors(self.back_buffer[row_offset + cx], pixel_color);
                    }
                }
            }
        }
    }

    pub fn draw_frosted_glass_pill(&mut self, x: usize, y: usize, w: usize, h: usize, r: usize, tint: u32, border_color: u32) {
        self.draw_squircle(x, y, w, h, r, tint);
        if w > 2 && h > 2 {
            let top_highlight = (((border_color >> 24) & 0xFF) as u32).saturating_add(30).min(255);
            let border_top = (border_color & 0x00FFFFFF) | (top_highlight << 24);
            let start_x = (x + r).min(self.width);
            let end_x = (x + w).saturating_sub(r).min(self.width);
            for cx in start_x..end_x {
                self.draw_pixel_alpha(cx, y, border_top);
                self.draw_pixel_alpha(cx, y + h - 1, border_color);
            }
        }
    }

    pub fn draw_sf_text(&mut self, start_x: usize, start_y: usize, text: &str, scale: usize, color: u32, shadow: bool) {
        if shadow {
            self.draw_text_internal(start_x, start_y + 1, text, scale, 0x80000000);
        }
        self.draw_text_internal(start_x, start_y, text, scale, color);
    }

    pub fn draw_sf_text_centered(&mut self, center_x: usize, start_y: usize, text: &str, scale: usize, color: u32, shadow: bool) {
        let w = text_width(text, scale);
        let start_x = if center_x >= w / 2 { center_x - w / 2 } else { 0 };
        self.draw_sf_text(start_x, start_y, text, scale, color, shadow);
    }

    fn draw_text_internal(&mut self, start_x: usize, start_y: usize, text: &str, scale: usize, color: u32) {
        let mut cur_x = start_x;
        let cur_y = start_y;
        let scale = scale.max(1);

        for ch in text.chars() {
            if ch == '\n' {
                cur_x = start_x;
                continue;
            }
            let glyph = get_glyph(ch);
            for row in 0..FONT_HEIGHT {
                let bits = glyph[row];
                for col in 0..FONT_WIDTH {
                    if (bits & (1 << (7 - col))) != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                self.draw_pixel_alpha(cur_x + col * scale + sx, cur_y + row * scale + sy, color);
                            }
                        }
                    }
                }
            }
            cur_x += (FONT_WIDTH + 1) * scale;
        }
    }

    pub fn draw_ios_clock(&mut self, center_x: usize, y: usize, text: &str, scale: usize, color: u32, shadow: bool) {
        let total_w = clock_text_width(text, scale);
        let mut cur_x = if center_x >= total_w / 2 { center_x - total_w / 2 } else { 0 };

        if shadow {
            let mut sx = cur_x;
            for ch in text.chars() {
                if ch == ':' {
                    let glyph = get_clock_glyph(10);
                    self.render_clock_glyph(sx, y + 2, glyph, scale, 0x60000000);
                    sx += (CLOCK_WIDTH / 2 + 2) * scale;
                } else if ch >= '0' && ch <= '9' {
                    let d = (ch as u8 - b'0') as usize;
                    let glyph = get_clock_glyph(d);
                    self.render_clock_glyph(sx, y + 2, glyph, scale, 0x60000000);
                    sx += (CLOCK_WIDTH + 2) * scale;
                }
            }
        }

        for ch in text.chars() {
            if ch == ':' {
                let glyph = get_clock_glyph(10);
                self.render_clock_glyph(cur_x, y, glyph, scale, color);
                cur_x += (CLOCK_WIDTH / 2 + 2) * scale;
            } else if ch >= '0' && ch <= '9' {
                let d = (ch as u8 - b'0') as usize;
                let glyph = get_clock_glyph(d);
                self.render_clock_glyph(cur_x, y, glyph, scale, color);
                cur_x += (CLOCK_WIDTH + 2) * scale;
            }
        }
    }

    fn render_clock_glyph(&mut self, start_x: usize, start_y: usize, glyph: &[u16; 24], scale: usize, color: u32) {
        for row in 0..CLOCK_HEIGHT {
            let row_bits = glyph[row];
            for col in 0..CLOCK_WIDTH {
                if (row_bits & (1 << (15 - col))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            self.draw_pixel_alpha(start_x + col * scale + sx, start_y + row * scale + sy, color);
                        }
                    }
                }
            }
        }
    }

    pub fn draw_ios_wallpaper(&mut self) {
        let half_h = self.height / 2;
        self.draw_vertical_gradient(0, 0, self.width, half_h, 0x0c101c, 0x1e183a);
        self.draw_vertical_gradient(0, half_h, self.width, self.height - half_h, 0x1e183a, 0x321338);
    }

}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        if !self.fb_mem.is_null() && self.fb_mem != libc::MAP_FAILED as *mut u8 {
            unsafe {
                libc::munmap(self.fb_mem as *mut libc::c_void, self.smem_len);
            }
        }
    }
}
