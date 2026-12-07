use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar, draw_home_indicator};

pub struct SettingsApp {
    pub brightness: u32,
    pub airplane_mode: bool,
    pub wifi_enabled: bool,
    pub bluetooth_enabled: bool,
    pub haptic_test_count: u32,
    scroll_y: i32,
}

impl SettingsApp {
    pub fn new() -> Self {
        let cur = sys::get_brightness();
        SettingsApp {
            brightness: cur,
            airplane_mode: false,
            wifi_enabled: true,
            bluetooth_enabled: true,
            haptic_test_count: 0,
            scroll_y: 0,
        }
    }

    pub fn update(&mut self, input: &InputManager, screen_w: usize, screen_h: usize) -> bool {
        if input.touch_up && input.touch_start_y > (screen_h as i32) - 60 {
            return true;
        }
        if input.back_pressed {
            return true;
        }

        if input.is_tap {
            let tx = input.tap_x;
            let ty = input.tap_y;

            // 1. Airplane mode switch (Row 1 of network card: y around 196..240)
            if ty >= 196 && ty <= 240 && tx >= (screen_w as i32 - 80) {
                self.airplane_mode = !self.airplane_mode;
                sys::vibrate(25);
            }
            // 2. Wi-Fi switch (Row 2: y around 240..284)
            else if ty >= 240 && ty <= 284 && tx >= (screen_w as i32 - 80) {
                self.wifi_enabled = !self.wifi_enabled;
                sys::vibrate(25);
            }
            // 3. Bluetooth switch (Row 3: y around 284..328)
            else if ty >= 284 && ty <= 328 && tx >= (screen_w as i32 - 80) {
                self.bluetooth_enabled = !self.bluetooth_enabled;
                sys::vibrate(25);
            }
            // 4. Brightness Slider Controls (y around 380..430)
            // Left (decrease)
            else if ty >= 370 && ty <= 430 && tx >= 24 && tx <= 120 {
                self.brightness = self.brightness.saturating_sub(40).max(20);
                sys::set_brightness(self.brightness);
                sys::vibrate(20);
            }
            // Right (increase)
            else if ty >= 370 && ty <= 430 && tx >= (screen_w as i32 - 120) && tx <= (screen_w as i32 - 24) {
                self.brightness = (self.brightness + 40).min(365);
                sys::set_brightness(self.brightness);
                sys::vibrate(20);
            }
            // 5. Haptics test button (y around 480..530)
            else if ty >= 480 && ty <= 530 && tx >= 20 && tx <= (screen_w as i32 - 20) {
                self.haptic_test_count += 1;
                sys::vibrate(100);
            }
            // 6. Reboot to TWRP recovery (y around 820..880)
            else if ty >= 820 && ty <= 880 && tx >= 20 && tx <= (screen_w as i32 - 20) {
                sys::reboot_to_recovery();
            }
        }

        false
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64) {
        // Pure AMOLED black background
        fb.clear(0x00000000);
        draw_status_bar(fb, uptime_secs, true);

        let w = fb.width;
        let card_w = w - 32;
        let card_x = 16;

        // Large SF Title
        fb.draw_sf_text(20, 52, "Настройки", 3, 0xFFFFFFFF, false);

        // 1. Apple ID Profile Card
        let id_y = 100;
        let id_h = 72;
        fb.draw_squircle(card_x, id_y, card_w, id_h, 16, 0xFF1C1C1E);
        // Profile Avatar Monogram Circle
        fb.draw_circle((card_x + 36) as i32, (id_y + 36) as i32, 24, 0xFF8E8E93);
        fb.draw_sf_text(card_x + 26, id_y + 24, "RL", 2, 0xFFFFFFFF, false);
        // Profile Details
        fb.draw_sf_text(card_x + 72, id_y + 18, "Rikka Developer", 1, 0xFFFFFFFF, false);
        fb.draw_sf_text(card_x + 72, id_y + 36, "Apple ID, iCloud+, Подписки", 1, 0xFF8E8E93, false);
        // Right Chevron
        Self::draw_chevron(fb, (card_x + card_w - 24) as i32, (id_y + 32) as i32);

        // 2. Connectivity Inset Grouped Card (Airplane, Wi-Fi, Bluetooth)
        let conn_y = 190;
        let conn_h = 132;
        fb.draw_squircle(card_x, conn_y, card_w, conn_h, 16, 0xFF1C1C1E);

        // Row 1: Airplane Mode
        Self::draw_mini_squircle(fb, card_x + 14, conn_y + 8, 28, 0xFFFF9500);
        // Airplane glyph
        Self::draw_plane_glyph(fb, (card_x + 28) as i32, (conn_y + 22) as i32);
        fb.draw_sf_text(card_x + 54, conn_y + 14, "Авиарежим", 1, 0xFFFFFFFF, false);
        Self::draw_switch(fb, card_x + card_w - 58, conn_y + 8, self.airplane_mode);

        // Divider
        fb.draw_rect_alpha(card_x + 54, conn_y + 44, card_w - 54, 1, 0xFF38383A);

        // Row 2: Wi-Fi
        Self::draw_mini_squircle(fb, card_x + 14, conn_y + 52, 28, 0xFF007AFF);
        fb.draw_sf_text(card_x + 54, conn_y + 58, "Wi-Fi", 1, 0xFFFFFFFF, false);
        Self::draw_switch(fb, card_x + card_w - 58, conn_y + 52, self.wifi_enabled);

        // Divider
        fb.draw_rect_alpha(card_x + 54, conn_y + 88, card_w - 54, 1, 0xFF38383A);

        // Row 3: Bluetooth
        Self::draw_mini_squircle(fb, card_x + 14, conn_y + 96, 28, 0xFF007AFF);
        fb.draw_sf_text(card_x + 54, conn_y + 102, "Bluetooth", 1, 0xFFFFFFFF, false);
        Self::draw_switch(fb, card_x + card_w - 58, conn_y + 96, self.bluetooth_enabled);

        // 3. Display & Brightness Card
        let disp_y = 340;
        let disp_h = 110;
        fb.draw_squircle(card_x, disp_y, card_w, disp_h, 16, 0xFF1C1C1E);
        Self::draw_mini_squircle(fb, card_x + 14, disp_y + 10, 28, 0xFF0A84FF);
        // Sun vector
        fb.draw_circle((card_x + 28) as i32, (disp_y + 24) as i32, 5, 0xFFFFFFFF);
        fb.draw_sf_text(card_x + 54, disp_y + 16, "Экран и яркость", 1, 0xFFFFFFFF, false);

        let bright_pct = (self.brightness * 100) / 365;
        let b_str = format!("{}%", bright_pct);
        let b_w = b_str.len() * 9;
        fb.draw_sf_text(card_x + card_w - 24 - b_w, disp_y + 16, &b_str, 1, 0xFF8E8E93, false);

        // iOS Brightness Slider Bar
        let slider_x = card_x + 16;
        let slider_y = disp_y + 48;
        let slider_w = card_w - 32;
        let slider_h = 44;
        fb.draw_squircle(slider_x, slider_y, slider_w, slider_h, 12, 0xFF2C2C2E);

        // Filled active brightness portion
        let fill_w = ((slider_w * (bright_pct as usize)) / 100).max(12);
        fb.draw_squircle(slider_x, slider_y, fill_w, slider_h, 12, 0xFFFFFFFF);

        // Sun icons on slider ends
        fb.draw_circle((slider_x + 22) as i32, (slider_y + 22) as i32, 4, 0xFF8E8E93);
        fb.draw_circle((slider_x + slider_w - 22) as i32, (slider_y + 22) as i32, 7, 0xFF8E8E93);

        // 4. Linear Haptics Test Card
        let haptic_y = 470;
        let haptic_h = 64;
        fb.draw_squircle(card_x, haptic_y, card_w, haptic_h, 16, 0xFF1C1C1E);
        Self::draw_mini_squircle(fb, card_x + 14, haptic_y + 18, 28, 0xFFFA2D55);
        fb.draw_sf_text(card_x + 54, haptic_y + 18, "Звуки и тактильные сигналы", 1, 0xFFFFFFFF, false);
        let count_str = format!("Тест вибро: {}", self.haptic_test_count);
        fb.draw_sf_text(card_x + 54, haptic_y + 36, &count_str, 1, 0xFF0A84FF, false);
        Self::draw_chevron(fb, (card_x + card_w - 24) as i32, (haptic_y + 28) as i32);

        // 5. Device Specs Card
        let spec_y = 554;
        let spec_h = 240;
        fb.draw_squircle(card_x, spec_y, card_w, spec_h, 16, 0xFF1C1C1E);

        let specs = [
            ("Имя устройства", "Samsung Galaxy J2 Pro"),
            ("Модель", "SM-J250F (j2y18lte)"),
            ("Процессор", "Qualcomm Snapdragon 425"),
            ("Дисплей", "540x960 60Hz Super AMOLED"),
            ("Архитектура", "ARMv7 (4x Cortex-A53)"),
            ("ОС", "Rikka OS (Rust PID 1)"),
            ("Графика", "Direct Framebuffer 60 FPS"),
        ];

        for (i, &(k, v)) in specs.iter().enumerate() {
            let ry = spec_y + 12 + i * 32;
            fb.draw_sf_text(card_x + 16, ry, k, 1, 0xFF8E8E93, false);
            let val_w = v.len() * 9;
            let vx = (card_x + card_w - 16).saturating_sub(val_w);
            fb.draw_sf_text(vx.max(card_x + 160), ry, v, 1, 0xFFFFFFFF, false);
            if i < specs.len() - 1 {
                fb.draw_rect_alpha(card_x + 16, ry + 22, card_w - 16, 1, 0xFF2C2C2E);
            }
        }

        // 6. Recovery Reboot Button (Red Inset Grouped Action)
        let btn_y = 818;
        let btn_h = 52;
        fb.draw_squircle(card_x, btn_y, card_w, btn_h, 14, 0xFF1C1C1E);
        fb.draw_sf_text_centered(w / 2, btn_y + 18, "Перезагрузка в TWRP Recovery", 1, 0xFFFF3B30, false);

        // Home Indicator
        draw_home_indicator(fb, true);
    }

    fn draw_mini_squircle(fb: &mut Framebuffer, x: usize, y: usize, size: usize, color: u32) {
        fb.draw_squircle(x, y, size, size, 7, color);
    }

    fn draw_switch(fb: &mut Framebuffer, x: usize, y: usize, is_on: bool) {
        let sw_w = 46;
        let sw_h = 26;
        let bg_color = if is_on { 0xFF34C759 } else { 0xFF39393D }; // Apple green or dark grey
        fb.draw_squircle(x, y, sw_w, sw_h, 13, bg_color);

        let thumb_r = 10;
        let thumb_cx = if is_on {
            (x + sw_w - 13) as i32
        } else {
            (x + 13) as i32
        };
        fb.draw_circle(thumb_cx, (y + 13) as i32, thumb_r, 0xFFFFFFFF);
    }

    fn draw_chevron(fb: &mut Framebuffer, cx: i32, cy: i32) {
        let col = 0xFF545458;
        for i in 0..5 {
            fb.draw_pixel_alpha((cx + i) as usize, (cy - 4 + i) as usize, col);
            fb.draw_pixel_alpha((cx + i + 1) as usize, (cy - 4 + i) as usize, col);
            fb.draw_pixel_alpha((cx + i) as usize, (cy + 4 - i) as usize, col);
            fb.draw_pixel_alpha((cx + i + 1) as usize, (cy + 4 - i) as usize, col);
        }
    }

    fn draw_plane_glyph(fb: &mut Framebuffer, cx: i32, cy: i32) {
        let c = 0xFFFFFFFF;
        fb.draw_rect_alpha((cx - 1) as usize, (cy - 6) as usize, 3, 12, c);
        fb.draw_rect_alpha((cx - 7) as usize, (cy - 2) as usize, 15, 3, c);
        fb.draw_rect_alpha((cx - 4) as usize, (cy + 4) as usize, 9, 2, c);
    }
}
