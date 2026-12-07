use crate::fb::Framebuffer;
use crate::sys;


pub fn draw_status_bar(fb: &mut Framebuffer, uptime_secs: u64, is_dark_bg: bool) {
    draw_status_bar_custom(fb, uptime_secs, is_dark_bg, true);
}

pub fn draw_status_bar_custom(fb: &mut Framebuffer, uptime_secs: u64, is_dark_bg: bool, show_time: bool) {

    let screen_w = fb.width;
    let col_fg = if is_dark_bg { 0xFFFFFFFF } else { 0xFF000000 };
    let col_dim = if is_dark_bg { 0x80FFFFFF } else { 0x80000000 };
    let col_green = 0xFF34C759;
    let col_red = 0xFFFF3B30;

    // Optional left time (HH:MM)
    if show_time {
        let hours = (uptime_secs / 3600 + 12) % 24;
        let mins = (uptime_secs / 60) % 60;
        let time_str = format!("{:02}:{:02}", hours, mins);
        fb.draw_sf_text(24, 12, &time_str, 2, col_fg, true);
    }

    // Right icons: Cellular (4 bars), Wi-Fi, and Battery Capsule
    // 1. Cellular Signal: 4 vertical pillars (X: screen_w - 92)
    let cell_x = screen_w - 92;
    let cell_y = 14;
    let bar_heights = [4, 7, 10, 13];
    for (i, &bh) in bar_heights.iter().enumerate() {
        let bx = cell_x + i * 4;
        let by = cell_y + (13 - bh);
        fb.draw_squircle(bx, by, 3, bh as usize, 1, col_fg);
    }

    // 2. Wi-Fi: 3-tier wave arcs (X: screen_w - 72)
    let wifi_x = (screen_w - 72) as i32;
    let wifi_y = 14 as i32;
    // Outer arc
    for dx in -7..=7 {
        let dy = (7 * 7 - dx * dx) as f32;
        let arc_y = wifi_y + 4 - ((dy.sqrt() * 0.4) as i32);
        fb.draw_pixel_alpha((wifi_x + 7 + dx) as usize, arc_y as usize, col_fg);
        fb.draw_pixel_alpha((wifi_x + 7 + dx) as usize, (arc_y + 1) as usize, col_fg);
    }
    // Mid arc
    for dx in -4..=4 {
        let dy = (4 * 4 - dx * dx) as f32;
        let arc_y = wifi_y + 8 - ((dy.sqrt() * 0.4) as i32);
        fb.draw_pixel_alpha((wifi_x + 7 + dx) as usize, arc_y as usize, col_fg);
        fb.draw_pixel_alpha((wifi_x + 7 + dx) as usize, (arc_y + 1) as usize, col_fg);
    }
    // Dot
    fb.draw_circle_alpha(wifi_x + 7, wifi_y + 12, 2, col_fg);

    // 3. Battery Capsule & Level (X: screen_w - 46)
    let bat = sys::get_battery_capacity();
    let charging = sys::get_battery_charging();

    let bat_x = screen_w - 46;
    let bat_y = 13;
    let bat_w = 26;
    let bat_h = 13;

    // Battery outline (rounded capsule)
    fb.draw_squircle(bat_x, bat_y, bat_w, bat_h, 4, col_dim);
    fb.draw_squircle(bat_x + 1, bat_y + 1, bat_w - 2, bat_h - 2, 3, 0xFF000000);

    // Terminal nub
    fb.draw_squircle(bat_x + bat_w, bat_y + 4, 2, 5, 1, col_dim);

    // Battery fill inside
    let inner_w_max = bat_w - 4;
    let fill_w = ((inner_w_max * (bat as usize)) / 100).max(1);
    let fill_col = if charging {
        col_green
    } else if bat <= 20 {
        col_red
    } else {
        col_fg
    };

    fb.draw_squircle(bat_x + 2, bat_y + 2, fill_w, bat_h - 4, 2, fill_col);

    // If charging, draw small lightning bolt
    if charging {
        let lx = bat_x + bat_w / 2 - 2;
        let ly = bat_y + 2;
        fb.draw_pixel_alpha(lx + 2, ly + 1, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 1, ly + 2, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 2, ly + 2, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx, ly + 4, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 1, ly + 4, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 2, ly + 4, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 3, ly + 4, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 1, ly + 5, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 2, ly + 5, 0xFFFFFFFF);
        fb.draw_pixel_alpha(lx + 1, ly + 7, 0xFFFFFFFF);
    }
}

pub fn draw_home_indicator(fb: &mut Framebuffer, is_dark_bg: bool) {
    let bar_w = 144;
    let bar_h = 5;
    let bar_x = (fb.width - bar_w) / 2;
    let bar_y = fb.height - 12;

    let col_bar = if is_dark_bg { 0xC0FFFFFF } else { 0xB0000000 };
    fb.draw_squircle(bar_x, bar_y, bar_w, bar_h, 3, col_bar);
}


pub fn draw_home_bar(fb: &mut Framebuffer) {
    draw_home_indicator(fb, true);
}
