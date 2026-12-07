use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar, draw_home_indicator};

pub struct FlashlightApp {
    rear_on: bool,
    front_on: bool,
    strobe_mode: bool,
    screen_light_mode: bool,
    strobe_tick: u64,
    prev_brightness: u32,
}

impl FlashlightApp {
    pub fn new() -> Self {
        FlashlightApp {
            rear_on: sys::get_rear_flash(),
            front_on: sys::get_front_flash(),
            strobe_mode: false,
            screen_light_mode: false,
            strobe_tick: 0,
            prev_brightness: sys::get_brightness(),
        }
    }

    pub fn update(&mut self, input: &InputManager, screen_w: usize, screen_h: usize) -> bool {
        if input.touch_up && input.touch_start_y > (screen_h as i32) - 60 {
            self.turn_off_strobe_and_screen();
            return true;
        }
        if input.back_pressed || input.home_pressed {
            self.turn_off_strobe_and_screen();
            sys::vibrate(30);
            return true;
        }

        if self.strobe_mode {
            self.strobe_tick += 1;
            let flash_state = (self.strobe_tick % 6) < 3;
            sys::set_rear_flash(flash_state);
            sys::set_front_flash(!flash_state);
        }

        if self.screen_light_mode {
            if input.is_tap {
                self.screen_light_mode = false;
                sys::set_brightness(self.prev_brightness);
                sys::vibrate(35);
            }
            return false;
        }

        if input.is_tap {
            let tx = input.tap_x;
            let ty = input.tap_y;

            let card_w = (screen_w as i32) - 32;
            let cx = 16;

            // Row 1: Rear Flashlight (y = 240..316)
            let c1_y = 240;
            if tx >= cx && tx <= cx + card_w && ty >= c1_y && ty <= c1_y + 76 {
                self.strobe_mode = false;
                self.rear_on = !self.rear_on;
                sys::set_rear_flash(self.rear_on);
                sys::vibrate(35);
                return false;
            }

            // Row 2: Front Selfie Flash (y = 328..404)
            let c2_y = 328;
            if tx >= cx && tx <= cx + card_w && ty >= c2_y && ty <= c2_y + 76 {
                self.strobe_mode = false;
                self.front_on = !self.front_on;
                sys::set_front_flash(self.front_on);
                sys::vibrate(35);
                return false;
            }

            // Row 3: Dual 360 Torch (y = 416..492)
            let c3_y = 416;
            if tx >= cx && tx <= cx + card_w && ty >= c3_y && ty <= c3_y + 76 {
                self.strobe_mode = false;
                let both = !(self.rear_on && self.front_on);
                self.rear_on = both;
                self.front_on = both;
                sys::set_both_flashes(both);
                sys::vibrate(50);
                return false;
            }

            // Row 4: Strobe SOS (y = 504..580)
            let c4_y = 504;
            if tx >= cx && tx <= cx + card_w && ty >= c4_y && ty <= c4_y + 76 {
                self.strobe_mode = !self.strobe_mode;
                if !self.strobe_mode {
                    self.rear_on = false;
                    self.front_on = false;
                    sys::set_both_flashes(false);
                }
                sys::vibrate(60);
                return false;
            }

            // Row 5: Screen AMOLED Torch (y = 592..668)
            let c5_y = 592;
            if tx >= cx && tx <= cx + card_w && ty >= c5_y && ty <= c5_y + 76 {
                self.turn_off_strobe_and_screen();
                self.prev_brightness = sys::get_brightness();
                self.screen_light_mode = true;
                sys::set_brightness(365);
                sys::vibrate(40);
                return false;
            }
        }

        false
    }

    fn turn_off_strobe_and_screen(&mut self) {
        if self.strobe_mode {
            self.strobe_mode = false;
            self.rear_on = false;
            self.front_on = false;
            sys::set_both_flashes(false);
        }
        if self.screen_light_mode {
            self.screen_light_mode = false;
            sys::set_brightness(self.prev_brightness);
        }
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64) {
        if self.screen_light_mode {
            fb.clear(0x00FFFFFF);
            return;
        }

        fb.clear(0x00000000);
        draw_status_bar(fb, uptime_secs, true);

        let w = fb.width;
        let card_w = w - 32;
        let card_x = 16;

        // Title
        fb.draw_sf_text(20, 52, "Фонарик", 3, 0xFFFFFFFF, false);

        // Center Indicator Bulb
        let bulb_cx = (w / 2) as i32;
        let bulb_cy = 150;
        let any_on = self.rear_on || self.front_on || self.strobe_mode;
        let bulb_col = if self.strobe_mode {
            0xFFFF3B30
        } else if self.rear_on && self.front_on {
            0xFFFFFFFF
        } else if self.rear_on {
            0xFFFFD60A
        } else if self.front_on {
            0xFFFF9F0A
        } else {
            0xFF2C2C2E
        };

        if any_on {
            fb.draw_circle_alpha(bulb_cx, bulb_cy, 52, (bulb_col & 0x00FFFFFF) | 0x30000000);
        }
        fb.draw_circle(bulb_cx, bulb_cy, 38, bulb_col);
        Self::draw_bulb_glyph(fb, bulb_cx, bulb_cy, if any_on { 0xFF000000 } else { 0xFF8E8E93 });

        let status_text = if self.strobe_mode {
            "РЕЖИМ SOS (СТРОБОСКОП)"
        } else if self.rear_on && self.front_on {
            "ДВОЙНОЙ 360° СВЕТ"
        } else if self.rear_on {
            "ОСНОВНОЙ ФОНАРИК"
        } else if self.front_on {
            "ФРОНТАЛЬНАЯ ВСПЫШКА"
        } else {
            "ВЫКЛЮЧЕНО"
        };
        fb.draw_sf_text_centered(w / 2, 206, status_text, 1, 0xFF8E8E93, false);

        // Card 1: Rear Flash
        let c1_y = 240;
        fb.draw_squircle(card_x, c1_y, card_w, 76, 16, 0xFF1C1C1E);
        fb.draw_squircle(card_x + 14, c1_y + 14, 48, 48, 12, 0xFFFFD60A);
        Self::draw_torch_vector(fb, (card_x + 38) as i32, (c1_y + 38) as i32, 0xFF000000);
        fb.draw_sf_text(card_x + 72, c1_y + 18, "Основной светодиод", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(card_x + 72, c1_y + 40, "Samsung SM5703 Flash Controller", 1, 0xFF8E8E93, false);
        Self::draw_ios_switch(fb, card_x + card_w - 58, c1_y + 24, self.rear_on);

        // Card 2: Front Selfie Flash
        let c2_y = 328;
        fb.draw_squircle(card_x, c2_y, card_w, 76, 16, 0xFF1C1C1E);
        fb.draw_squircle(card_x + 14, c2_y + 14, 48, 48, 12, 0xFFFF9F0A);
        Self::draw_torch_vector(fb, (card_x + 38) as i32, (c2_y + 38) as i32, 0xFF000000);
        fb.draw_sf_text(card_x + 72, c2_y + 18, "Фронтальная вспышка", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(card_x + 72, c2_y + 40, "Селфи LED подсветка дисплея", 1, 0xFF8E8E93, false);
        Self::draw_ios_switch(fb, card_x + card_w - 58, c2_y + 24, self.front_on);

        // Card 3: Dual Torch
        let c3_y = 416;
        let dual_on = self.rear_on && self.front_on;
        fb.draw_squircle(card_x, c3_y, card_w, 76, 16, 0xFF1C1C1E);
        fb.draw_squircle(card_x + 14, c3_y + 14, 48, 48, 12, 0xFF34C759);
        Self::draw_torch_vector(fb, (card_x + 38) as i32, (c3_y + 38) as i32, 0xFFFFFFFF);
        fb.draw_sf_text(card_x + 72, c3_y + 18, "Двойной фонарик (360°)", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(card_x + 72, c3_y + 40, "Одновременная работа 2-х LED", 1, 0xFF8E8E93, false);
        Self::draw_ios_switch(fb, card_x + card_w - 58, c3_y + 24, dual_on);

        // Card 4: Strobe SOS
        let c4_y = 504;
        fb.draw_squircle(card_x, c4_y, card_w, 76, 16, 0xFF1C1C1E);
        fb.draw_squircle(card_x + 14, c4_y + 14, 48, 48, 12, 0xFFFF3B30);
        Self::draw_sos_vector(fb, (card_x + 38) as i32, (c4_y + 38) as i32, 0xFFFFFFFF);
        fb.draw_sf_text(card_x + 72, c4_y + 18, "Стробоскоп SOS", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(card_x + 72, c4_y + 40, "Аварийное мерцание светодиодов", 1, 0xFF8E8E93, false);
        Self::draw_ios_switch(fb, card_x + card_w - 58, c4_y + 24, self.strobe_mode);

        // Card 5: Screen AMOLED Light
        let c5_y = 592;
        fb.draw_squircle(card_x, c5_y, card_w, 76, 16, 0xFF1C1C1E);
        fb.draw_squircle(card_x + 14, c5_y + 14, 48, 48, 12, 0xFF0A84FF);
        Self::draw_screen_vector(fb, (card_x + 38) as i32, (c5_y + 38) as i32, 0xFFFFFFFF);
        fb.draw_sf_text(card_x + 72, c5_y + 18, "AMOLED подсветка экрана", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(card_x + 72, c5_y + 40, "Белый свет максимальной яркости", 1, 0xFF8E8E93, false);
        Self::draw_ios_switch(fb, card_x + card_w - 58, c5_y + 24, self.screen_light_mode);

        draw_home_indicator(fb, true);
    }

    fn draw_ios_switch(fb: &mut Framebuffer, x: usize, y: usize, is_on: bool) {
        let sw_w = 46;
        let sw_h = 26;
        let bg_color = if is_on { 0xFF34C759 } else { 0xFF39393D };
        fb.draw_squircle(x, y, sw_w, sw_h, 13, bg_color);

        let thumb_cx = if is_on { (x + sw_w - 13) as i32 } else { (x + 13) as i32 };
        fb.draw_circle(thumb_cx, (y + 13) as i32, 10, 0xFFFFFFFF);
    }

    fn draw_bulb_glyph(fb: &mut Framebuffer, cx: i32, cy: i32, color: u32) {
        fb.draw_circle(cx, cy - 4, 12, color);
        fb.draw_rect_alpha((cx - 6) as usize, cy as usize, 12, 10, color);
    }

    fn draw_torch_vector(fb: &mut Framebuffer, cx: i32, cy: i32, color: u32) {
        for i in 0..4 {
            let row_y = (cy - 10 + i) as usize;
            let half_w = 3 + i;
            fb.draw_rect_alpha((cx - half_w) as usize, row_y, (half_w * 2) as usize, 1, color);
        }
        fb.draw_squircle((cx - 4) as usize, (cy - 6) as usize, 8, 14, 2, color);
    }

    fn draw_sos_vector(fb: &mut Framebuffer, cx: i32, cy: i32, color: u32) {
        fb.draw_circle(cx, cy, 10, color);
        fb.draw_circle(cx, cy, 7, 0xFFFF3B30);
        fb.draw_circle(cx, cy, 3, color);
    }

    fn draw_screen_vector(fb: &mut Framebuffer, cx: i32, cy: i32, color: u32) {
        fb.draw_squircle((cx - 10) as usize, (cy - 12) as usize, 20, 24, 3, color);
        fb.draw_squircle((cx - 8) as usize, (cy - 10) as usize, 16, 18, 2, 0xFF0A84FF);
    }
}
