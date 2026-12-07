use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar, draw_home_indicator};

pub struct PowerApp {
    slider_x: i32,
    is_sliding: bool,
}

impl PowerApp {
    pub fn new() -> Self {
        PowerApp {
            slider_x: 0,
            is_sliding: false,
        }
    }

    pub fn update(&mut self, input: &InputManager, screen_w: usize, _screen_h: usize) -> bool {
        if input.back_pressed || input.home_pressed {
            return true;
        }

        let slider_track_x = 34;
        let slider_track_y = 160;
        let slider_track_w = (screen_w as i32) - 68;
        let thumb_w = 64;

        // Slide to power off gesture
        if input.is_touching {
            let tx = input.touch_x;
            let ty = input.touch_y;
            if ty >= slider_track_y && ty <= slider_track_y + 70 {
                if tx >= slider_track_x && tx <= slider_track_x + slider_track_w {
                    self.is_sliding = true;
                    self.slider_x = (tx - slider_track_x - thumb_w / 2).clamp(0, slider_track_w - thumb_w);
                    if self.slider_x >= slider_track_w - thumb_w - 10 {
                        sys::vibrate(100);
                        sys::power_off();
                    }
                }
            }
        } else {
            self.is_sliding = false;
            self.slider_x = (self.slider_x - 15).max(0);
        }

        if input.is_tap {
            let tx = input.tap_x;
            let ty = input.tap_y;
            let card_w = (screen_w as i32) - 68;
            let bx = 34;

            // Reboot to TWRP: (bx..bx+card_w, 340..410)
            if tx >= bx && tx <= bx + card_w && ty >= 340 && ty <= 410 {
                sys::vibrate(50);
                sys::reboot_to_recovery();
            }
            // Reboot System: (bx..bx+card_w, 426..496)
            else if tx >= bx && tx <= bx + card_w && ty >= 426 && ty <= 496 {
                sys::vibrate(100);
                unsafe {
                    libc::sync();
                    libc::reboot(libc::RB_AUTOBOOT);
                }
            }
            // Cancel button: (bx..bx+card_w, 760..830)
            else if tx >= bx && tx <= bx + card_w && ty >= 760 && ty <= 830 {
                sys::vibrate(20);
                return true;
            }
        }

        false
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64) {
        fb.clear(0x00000000);
        draw_status_bar(fb, uptime_secs, true);

        let w = fb.width;
        let card_w = w - 68;
        let bx = 34;

        // Header Title
        fb.draw_sf_text(20, 52, "Выключение", 3, 0xFFFFFFFF, false);

        // 1. Authentic iOS Power Slider Pill: [ (O) Сдвиньте для выключения >>> ]
        let track_y = 160;
        let track_h = 70;
        fb.draw_squircle(bx, track_y, card_w, track_h, 35, 0xFF1C1C1E);

        // Slide text inside track
        let slide_text = "сдвиньте для выключения";
        fb.draw_sf_text_centered(w / 2 + 20, track_y + 26, slide_text, 1, 0x80FFFFFF, false);

        // Moving Thumb Circle
        let thumb_x = (bx as i32 + self.slider_x) as usize;
        let thumb_y = track_y + 4;
        let thumb_size = 62;
        fb.draw_squircle(thumb_x, thumb_y, thumb_size, thumb_size, 31, 0xFFFFFFFF);
        // Red Power Symbol inside thumb
        let tcx = (thumb_x + thumb_size / 2) as i32;
        let tcy = (thumb_y + thumb_size / 2) as i32;
        fb.draw_circle(tcx, tcy + 1, 10, 0xFFFF3B30);
        fb.draw_circle(tcx, tcy + 1, 7, 0xFFFFFFFF);
        fb.draw_rect_alpha((tcx - 2) as usize, (tcy - 9) as usize, 4, 7, 0xFFFFFFFF);
        fb.draw_rect_alpha((tcx - 1) as usize, (tcy - 8) as usize, 2, 9, 0xFFFF3B30);

        // 2. Action Cards Group
        let c1_y = 340;
        let c_h = 68;
        fb.draw_squircle(bx, c1_y, card_w, c_h, 18, 0xFF1C1C1E);
        fb.draw_squircle(bx + 12, c1_y + 12, 44, 44, 11, 0xFFFF3B30);
        fb.draw_sf_text(bx + 68, c1_y + 16, "Перезагрузка в TWRP", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(bx + 68, c1_y + 36, "Восстановление и прошивка", 1, 0xFF8E8E93, false);

        let c2_y = 424;
        fb.draw_squircle(bx, c2_y, card_w, c_h, 18, 0xFF1C1C1E);
        fb.draw_squircle(bx + 12, c2_y + 12, 44, 44, 11, 0xFFFF9500);
        fb.draw_sf_text(bx + 68, c2_y + 16, "Перезагрузить устройство", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(bx + 68, c2_y + 36, "Полный перезапуск ядра Linux", 1, 0xFF8E8E93, false);

        // 3. Cancel Button at bottom
        let cancel_y = 760;
        let cancel_h = 60;
        fb.draw_squircle(bx, cancel_y, card_w, cancel_h, 30, 0xFF2C2C2E);
        fb.draw_sf_text_centered(w / 2, cancel_y + 22, "Отменить", 1, 0xFFFFFFFF, false);

        draw_home_indicator(fb, true);
    }
}
