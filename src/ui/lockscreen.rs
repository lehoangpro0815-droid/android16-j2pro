use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar_custom, draw_home_indicator};

#[derive(Clone, Copy)]
pub struct LockScreen {
    pub unlocked: bool,
    pub rear_torch_on: bool,
    pub front_torch_on: bool,
    pub launch_camera: bool,
    offset_y: i32,
}

impl LockScreen {
    pub fn new() -> Self {
        LockScreen {
            unlocked: false,
            rear_torch_on: sys::get_rear_flash(),
            front_torch_on: sys::get_front_flash(),
            launch_camera: false,
            offset_y: 0,
        }
    }

    pub fn update(&mut self, input: &InputManager, screen_w: usize, screen_h: usize) -> bool {
        let btn_y = (screen_h as i32) - 100;
        let btn1_cx = 64;
        let btn2_cx = (screen_w as i32) - 64;

        if input.is_tap {
            let tx = input.tap_x;
            let ty = input.tap_y;

            // Flashlight button (bottom left)
            let dist1 = (tx - btn1_cx) * (tx - btn1_cx) + (ty - btn_y) * (ty - btn_y);
            if dist1 <= 30 * 30 {
                self.rear_torch_on = !self.rear_torch_on;
                self.front_torch_on = self.rear_torch_on;
                sys::set_rear_flash(self.rear_torch_on);
                sys::set_front_flash(self.front_torch_on);
                sys::vibrate(40);
                return false;
            }

            // Camera button (bottom right)
            let dist2 = (tx - btn2_cx) * (tx - btn2_cx) + (ty - btn_y) * (ty - btn_y);
            if dist2 <= 30 * 30 {
                sys::vibrate(40);
                self.unlocked = true;
                self.launch_camera = true;
                return true;
            }
        }

        // Swipe-up gesture physics
        if input.is_touching {
            if input.touch_start_y > (screen_h as i32) - 260 {
                self.offset_y = (input.touch_start_y - input.touch_y).max(0);
            }
        } else {
            if self.offset_y > 160 {
                sys::vibrate(35);
                self.unlocked = true;
                return true;
            }
            self.offset_y = (self.offset_y - 25).max(0);
        }

        if input.home_pressed {
            sys::vibrate(35);
            self.unlocked = true;
            return true;
        }

        false
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64, frame_count: u64) {
        self.draw_with_alpha(fb, uptime_secs, frame_count, 0, 1.0);
    }

    pub fn draw_with_alpha(&self, fb: &mut Framebuffer, uptime_secs: u64, frame_count: u64, dy_extra: i32, alpha: f32) {
        let w = fb.width;
        let h = fb.height;
        let dy = -(self.offset_y as isize) - (dy_extra as isize);
        let alpha = alpha.clamp(0.0, 1.0);
        let a_u = (alpha * 255.0) as u32;

        // 1. iOS Wallpaper Gradient (only if full alpha)
        if alpha >= 0.99 {
            fb.draw_ios_wallpaper();
        }

        // 2. Status Bar (no time on lockscreen, only icons)
        if alpha > 0.1 {
            draw_status_bar_custom(fb, uptime_secs, true, false);
        }

        // 3. Top Padlock
        let lock_cx = (w / 2) as i32;
        let lock_y = (50 + dy) as i32;
        if lock_y >= 0 && lock_y < (h as i32) {
            fb.draw_squircle((lock_cx - 9) as usize, (lock_y + 8) as usize, 18, 14, 3, ((a_u << 24) | 0x00FFFFFF));
            fb.draw_circle((lock_cx) as i32, lock_y + 13, 2, 0xFF1C1C1E);
            fb.draw_rect((lock_cx - 1) as usize, (lock_y + 14) as usize, 2, 4, 0xFF1C1C1E);
            for sy in 0..8 {
                fb.draw_pixel_alpha((lock_cx - 6) as usize, (lock_y + sy) as usize, ((a_u << 24) | 0x00FFFFFF));
                fb.draw_pixel_alpha((lock_cx - 5) as usize, (lock_y + sy) as usize, ((a_u << 24) | 0x00FFFFFF));
                fb.draw_pixel_alpha((lock_cx + 5) as usize, (lock_y + sy) as usize, ((a_u << 24) | 0x00FFFFFF));
                fb.draw_pixel_alpha((lock_cx + 6) as usize, (lock_y + sy) as usize, ((a_u << 24) | 0x00FFFFFF));
            }
            fb.draw_rect_alpha((lock_cx - 6) as usize, lock_y as usize, 13, 2, ((a_u << 24) | 0x00FFFFFF));
        }

        // 4. Uppercase Date Header (above the clock!)
        let date_y = 76 + dy;
        if date_y >= 0 && date_y < (h as isize) {
            let date_str = "ВТОРНИК, 8 СЕНТЯБРЯ";
            fb.draw_sf_text_centered(w / 2, date_y as usize, date_str, 1, ((((0xDD as f32 * alpha) as u32) << 24) | 0x00FFFFFF), true);
        }

        // 5. Giant SF iOS Clock
        let clock_y = 96 + dy;
        if clock_y >= 0 && clock_y < (h as isize) {
            let hours = (uptime_secs / 3600 + 12) % 24;
            let mins = (uptime_secs / 60) % 60;
            let clock_str = format!("{:02}:{:02}", hours, mins);
            fb.draw_ios_clock(w / 2, clock_y as usize, &clock_str, 3, ((a_u << 24) | 0x00FFFFFF), true);
        }

        // 6. Frosted Glass Music / System Notification Card
        let card_w = w - 40;
        let card_h = 76;
        let card_x = 20;
        let card_y_isize = 196 + dy;
        if card_y_isize >= 0 && card_y_isize < (h as isize) {
            let card_y = card_y_isize as usize;
            fb.draw_frosted_glass_pill(card_x, card_y, card_w, card_h, 20, ((((0x40 as f32 * alpha) as u32) << 24) | 0x00FFFFFF), ((((0x30 as f32 * alpha) as u32) << 24) | 0x00FFFFFF));

            let icon_x = card_x + 14;
            let icon_y = card_y + 13;
            fb.draw_squircle(icon_x, icon_y, 50, 50, 12, 0xFFFA2D55);
            fb.draw_circle((icon_x + 20) as i32, (icon_y + 36) as i32, 5, ((a_u << 24) | 0x00FFFFFF));
            fb.draw_circle((icon_x + 36) as i32, (icon_y + 30) as i32, 5, ((a_u << 24) | 0x00FFFFFF));
            fb.draw_rect(icon_x + 23, icon_y + 14, 3, 22, ((a_u << 24) | 0x00FFFFFF));
            fb.draw_rect(icon_x + 39, icon_y + 10, 3, 20, ((a_u << 24) | 0x00FFFFFF));
            fb.draw_rect(icon_x + 23, icon_y + 10, 19, 5, ((a_u << 24) | 0x00FFFFFF));

            fb.draw_sf_text(card_x + 76, card_y + 15, "Rikka OS 1.0", 1, ((a_u << 24) | 0x00FFFFFF), true);
            fb.draw_sf_text(card_x + 76, card_y + 32, "Pure Rust PID 1 Running", 1, ((((0xEE as f32 * alpha) as u32) << 24) | 0x00FFFFFF), true);
            fb.draw_sf_text(card_x + 76, card_y + 49, "Galaxy J2 Pro • 540x960 60Hz", 1, 0x99EBEBF5, false);
        }

        // 7. Bottom Action Buttons: Flashlight (Left) & Camera (Right)
        let btn_cy = (h as i32) - 100 + (dy as i32);
        let btn1_cx = 64;
        let btn2_cx = (w as i32) - 64;
        let btn_r = 25;

        // Left Flashlight Button
        let fl_bg = if self.rear_torch_on { ((((0xE0 as f32 * alpha) as u32) << 24) | 0x00FFFFFF) } else { ((((0x40 as f32 * alpha) as u32) << 24) | 0x00FFFFFF) };
        let fl_fg = if self.rear_torch_on { 0xFF000000 } else { ((a_u << 24) | 0x00FFFFFF) };
        fb.draw_circle_alpha(btn1_cx, btn_cy, btn_r, fl_bg);
        // Vector Flashlight Torch
        Self::draw_vector_flashlight(fb, btn1_cx, btn_cy, fl_fg);

        // Right Camera Button
        fb.draw_circle_alpha(btn2_cx, btn_cy, btn_r, ((((0x40 as f32 * alpha) as u32) << 24) | 0x00FFFFFF));
        Self::draw_vector_camera(fb, btn2_cx, btn_cy, ((a_u << 24) | 0x00FFFFFF));

        // 8. Swipe up prompt
        let pulse = (((frame_count % 60) as f32 / 60.0) * 3.14159).sin();
        let alpha = (140.0 + 100.0 * pulse) as u32;
        let swipe_col = (alpha << 24) | 0x00FFFFFF;
        fb.draw_sf_text_centered(w / 2, ((h as i32) - 34 + (dy as i32)) as usize, "Смахните вверх для разблокировки", 1, swipe_col, true);

        // 9. Home Bar
        draw_home_indicator(fb, true);
    }

    fn draw_vector_flashlight(fb: &mut Framebuffer, cx: i32, cy: i32, color: u32) {
        // Flashlight head (trapezoid flare)
        for i in 0..5 {
            let row_y = (cy - 12 + i) as usize;
            let half_w = 4 + i;
            let start_x = (cx - half_w) as usize;
            let width = (half_w * 2) as usize;
            fb.draw_rect_alpha(start_x, row_y, width, 1, color);
        }
        // Body tube
        fb.draw_squircle((cx - 4) as usize, (cy - 7) as usize, 8, 16, 2, color);
        // Switch button
        let switch_col = if (color >> 24) > 0 && (color & 0xFF) == 0 { 0xFFFFFFFF } else { 0xFF8E8E93 };
        fb.draw_rect_alpha((cx - 1) as usize, (cy - 2) as usize, 2, 4, switch_col);
    }

    fn draw_vector_camera(fb: &mut Framebuffer, cx: i32, cy: i32, color: u32) {
        // Camera body
        fb.draw_squircle((cx - 12) as usize, (cy - 7) as usize, 24, 16, 4, color);
        // Flash / viewfinder bump on top
        fb.draw_rect_alpha((cx - 6) as usize, (cy - 10) as usize, 6, 3, color);
        // Center lens outer ring
        let lens_bg = 0xFF1C1C1E;
        fb.draw_circle(cx + 2, cy + 1, 5, lens_bg);
        fb.draw_circle(cx + 2, cy + 1, 3, color);
        fb.draw_circle(cx + 2, cy + 1, 1, lens_bg);
    }
}
