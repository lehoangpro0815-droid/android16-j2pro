use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar, draw_home_indicator};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActiveApp {
    None,
    Calculator,
    Settings,
    Files,
    Terminal,
    Power,
    Flashlight,
    Camera,
}

#[derive(Clone, Copy)]
pub struct HomeScreen;

#[derive(Clone, Copy)]
enum IconType {
    Phone,
    Photos,
    Camera,
    Clock,
    Weather,
    Files,
    Notes,
    Flashlight,
    Calculator,
    Terminal,
    Settings,
    Music,
    Power,
    Lock,
    Safari,
    AppStore,
}

struct AppItem {
    id: ActiveApp,
    name: &'static str,
    icon: IconType,
    bg_color: u32,
    col: usize,
    row: usize,
}

impl HomeScreen {
    pub fn new() -> Self {
        HomeScreen
    }

    pub fn update(&mut self, input: &InputManager, screen_w: usize, _screen_h: usize) -> Option<ActiveApp> {
        if input.is_tap {
            let tx = input.tap_x;
            let ty = input.tap_y;

            // 1. Check main 4x4 app grid
            let (icon_size, col_xs, row_ys) = Self::grid_geometry(screen_w);
            let items = Self::get_grid_items();

            for item in &items {
                let ix = col_xs[item.col];
                let iy = row_ys[item.row];
                if tx >= ix && tx <= ix + (icon_size as i32) && ty >= iy && ty <= iy + (icon_size as i32) + 26 {
                    sys::vibrate(30);
                    return Some(item.id);
                }
            }

            // 2. Check search pill tap
            let pill_y = 746;
            if ty >= pill_y && ty <= pill_y + 32 && tx >= (screen_w as i32 / 2 - 60) && tx <= (screen_w as i32 / 2 + 60) {
                sys::vibrate(25);
                return Some(ActiveApp::Terminal);
            }

            // 3. Check Dock icons (4 icons)
            let (dock_xs, dock_y, dock_icon_size) = Self::dock_geometry(screen_w);
            let dock_apps = [ActiveApp::Camera, ActiveApp::Flashlight, ActiveApp::Calculator, ActiveApp::Settings];
            for (i, &app) in dock_apps.iter().enumerate() {
                let dx = dock_xs[i];
                if tx >= dx && tx <= dx + (dock_icon_size as i32) && ty >= dock_y && ty <= dock_y + (dock_icon_size as i32) {
                    sys::vibrate(30);
                    return Some(app);
                }
            }
        }

        None
    }

    pub fn get_icon_rect(&self, app: ActiveApp, screen_w: usize) -> ((usize, usize, usize, usize), u32) {
        let (dock_xs, dock_y, dock_icon_size) = Self::dock_geometry(screen_w);
        let dock_apps = [
            (ActiveApp::Camera, 0xFFE5E5EA),
            (ActiveApp::Flashlight, 0xFFFFD60A),
            (ActiveApp::Calculator, 0xFF1C1C1E),
            (ActiveApp::Settings, 0xFF8E8E93),
        ];
        for (i, &(dapp, col)) in dock_apps.iter().enumerate() {
            if dapp == app {
                return ((dock_xs[i] as usize, dock_y as usize, dock_icon_size, dock_icon_size), col);
            }
        }

        let (icon_size, col_xs, row_ys) = Self::grid_geometry(screen_w);
        let items = Self::get_grid_items();
        for item in &items {
            if item.id == app {
                return ((col_xs[item.col] as usize, row_ys[item.row] as usize, icon_size, icon_size), item.bg_color);
            }
        }

        ((screen_w / 2 - 31, 400, 62, 62), 0xFF0A84FF)
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64) {
        self.draw_with_scale(fb, uptime_secs, 1.0, 1.0);
    }

    pub fn draw_with_scale(&self, fb: &mut Framebuffer, uptime_secs: u64, scale: f32, alpha: f32) {
        let w = fb.width;
        let h = fb.height;
        let cx = (w / 2) as f32;
        let cy = (h / 2) as f32;

        // 1. Wallpaper Gradient
        fb.draw_ios_wallpaper();

        // 2. Status Bar with current time
        if alpha > 0.3 {
            draw_status_bar(fb, uptime_secs, true);
        }

        let alpha_u = (((alpha.clamp(0.0, 1.0) * 255.0) as u32)).max(1);

        // 3. 4x4 SpringBoard Grid
        let (icon_size, col_xs, row_ys) = Self::grid_geometry(w);
        let items = Self::get_grid_items();
        let s_icon_size = (((icon_size as f32) * scale).round() as usize).max(4);

        for item in &items {
            let base_x = col_xs[item.col] as f32;
            let base_y = row_ys[item.row] as f32;

            let scaled_x = (cx + (base_x - cx) * scale).round() as usize;
            let scaled_y = (cy + (base_y - cy) * scale).round() as usize;

            let item_col = (item.bg_color & 0x00FFFFFF) | (alpha_u << 24);
            fb.draw_squircle(scaled_x, scaled_y, s_icon_size, s_icon_size, ((14.0 * scale) as usize).max(2), item_col);

            let icx = (scaled_x + s_icon_size / 2) as i32;
            let icy = (scaled_y + s_icon_size / 2) as i32;
            if scale > 0.4 {
                Self::draw_icon_glyph(fb, item.icon, icx, icy);
            }

            if scale > 0.85 && alpha > 0.5 {
                let label_y = scaled_y + s_icon_size + 6;
                let label_col = (0x00FFFFFF) | (alpha_u << 24);
                fb.draw_sf_text_centered(scaled_x + s_icon_size / 2, label_y, item.name, 1, label_col, true);
            }
        }

        // 4. iOS Search Pill: [ 🔍  Поиск  ]
        let pill_w = (((96.0 * scale) as usize)).max(30);
        let pill_h = (((28.0 * scale) as usize)).max(12);
        let pill_x = (w.saturating_sub(pill_w)) / 2;
        let base_py = 746.0;
        let pill_y = (cy + (base_py - cy) * scale).round() as usize;
        let pill_tint = (0x00FFFFFF) | (((0x48 as f32 * alpha) as u32) << 24);
        fb.draw_frosted_glass_pill(pill_x, pill_y, pill_w, pill_h, ((14.0 * scale) as usize).max(2), pill_tint, 0x30FFFFFF);
        if scale > 0.85 && alpha > 0.5 {
            let mg_x = (pill_x + 18) as i32;
            let mg_y = (pill_y + 13) as i32;
            fb.draw_circle(mg_x, mg_y, 4, 0xCCFFFFFF);
            fb.draw_circle(mg_x, mg_y, 2, 0xFF1C1C1E);
            fb.draw_sf_text(pill_x + 30, pill_y + 10, "Поиск", 1, (0x00FFFFFF) | (alpha_u << 24), true);
        }

        // 5. Floating Frosted Glass Dock
        let dock_w = (((w - 36) as f32 * scale) as usize).max(40);
        let dock_h = ((92.0 * scale) as usize).max(20);
        let dock_x = (w.saturating_sub(dock_w)) / 2;
        let base_dy = 790.0;
        let dock_y = (cy + (base_dy - cy) * scale).round() as usize;
        let dock_tint = (0x00FFFFFF) | (((0x38 as f32 * alpha) as u32) << 24);
        fb.draw_frosted_glass_pill(dock_x, dock_y, dock_w, dock_h, ((28.0 * scale) as usize).max(4), dock_tint, 0x40FFFFFF);

        // 6. Dock Icons
        let (dock_xs, base_dy_int, dock_icon_size) = Self::dock_geometry(w);
        let dock_items = [
            (IconType::Camera, 0xFFE5E5EA),
            (IconType::Flashlight, 0xFFFFD60A),
            (IconType::Calculator, 0xFF1C1C1E),
            (IconType::Settings, 0xFF8E8E93),
        ];
        let s_dock_size = (((dock_icon_size as f32) * scale).round() as usize).max(4);

        for (i, &(itype, bg_col)) in dock_items.iter().enumerate() {
            let base_dx = dock_xs[i] as f32;
            let base_dy_f = base_dy_int as f32;
            let scaled_dx = (cx + (base_dx - cx) * scale).round() as usize;
            let scaled_dy = (cy + (base_dy_f - cy) * scale).round() as usize;

            let col = (bg_col & 0x00FFFFFF) | (alpha_u << 24);
            fb.draw_squircle(scaled_dx, scaled_dy, s_dock_size, s_dock_size, ((14.0 * scale) as usize).max(2), col);
            let dcx = (scaled_dx + s_dock_size / 2) as i32;
            let dcy = (scaled_dy + s_dock_size / 2) as i32;
            if scale > 0.4 {
                Self::draw_icon_glyph(fb, itype, dcx, dcy);
            }
        }

        // 7. Home Indicator
        draw_home_indicator(fb, true);
    }

        fn grid_geometry(screen_w: usize) -> (usize, [i32; 4], [i32; 4]) {
        let icon_size = 62;
        let margin_x = 34;
        let spacing_x = (screen_w - 2 * margin_x - 4 * icon_size) / 3;
        let col_xs = [
            margin_x as i32,
            (margin_x + icon_size + spacing_x) as i32,
            (margin_x + (icon_size + spacing_x) * 2) as i32,
            (margin_x + (icon_size + spacing_x) * 3) as i32,
        ];
        let row_ys = [72, 194, 316, 438];
        (icon_size, col_xs, row_ys)
    }

    fn dock_geometry(screen_w: usize) -> ([i32; 4], i32, usize) {
        let icon_size = 60;
        let dock_w = screen_w - 36;
        let spacing = (dock_w - 4 * icon_size) / 5;
        let dock_x = 18;
        let dock_y = 806;
        let dock_xs = [
            (dock_x + spacing) as i32,
            (dock_x + spacing * 2 + icon_size) as i32,
            (dock_x + spacing * 3 + icon_size * 2) as i32,
            (dock_x + spacing * 4 + icon_size * 3) as i32,
        ];
        (dock_xs, dock_y as i32, icon_size)
    }

    fn get_grid_items() -> [AppItem; 16] {
        [
            // Row 0
            AppItem { id: ActiveApp::Terminal, name: "Телефон", icon: IconType::Phone, bg_color: 0xFF34C759, col: 0, row: 0 },
            AppItem { id: ActiveApp::Files, name: "Фото", icon: IconType::Photos, bg_color: 0xFFFFFFFF, col: 1, row: 0 },
            AppItem { id: ActiveApp::Camera, name: "Камера", icon: IconType::Camera, bg_color: 0xFFE5E5EA, col: 2, row: 0 },
            AppItem { id: ActiveApp::Calculator, name: "Часы", icon: IconType::Clock, bg_color: 0xFF000000, col: 3, row: 0 },

            // Row 1
            AppItem { id: ActiveApp::Terminal, name: "Погода", icon: IconType::Weather, bg_color: 0xFF2D8CFF, col: 0, row: 1 },
            AppItem { id: ActiveApp::Files, name: "Файлы", icon: IconType::Files, bg_color: 0xFFFFFFFF, col: 1, row: 1 },
            AppItem { id: ActiveApp::Terminal, name: "Заметки", icon: IconType::Notes, bg_color: 0xFFFFFFFF, col: 2, row: 1 },
            AppItem { id: ActiveApp::Flashlight, name: "Фонарик", icon: IconType::Flashlight, bg_color: 0xFFFFD60A, col: 3, row: 1 },

            // Row 2
            AppItem { id: ActiveApp::Calculator, name: "Калькулятор", icon: IconType::Calculator, bg_color: 0xFF1C1C1E, col: 0, row: 2 },
            AppItem { id: ActiveApp::Terminal, name: "Терминал", icon: IconType::Terminal, bg_color: 0xFF1C1C1E, col: 1, row: 2 },
            AppItem { id: ActiveApp::Settings, name: "Настройки", icon: IconType::Settings, bg_color: 0xFF8E8E93, col: 2, row: 2 },
            AppItem { id: ActiveApp::Terminal, name: "Музыка", icon: IconType::Music, bg_color: 0xFFFA2D55, col: 3, row: 2 },

            // Row 3
            AppItem { id: ActiveApp::Power, name: "Питание", icon: IconType::Power, bg_color: 0xFFFF3B30, col: 0, row: 3 },
            AppItem { id: ActiveApp::None, name: "Экран", icon: IconType::Lock, bg_color: 0xFFBF5AF2, col: 1, row: 3 },
            AppItem { id: ActiveApp::Terminal, name: "Safari", icon: IconType::Safari, bg_color: 0xFFFFFFFF, col: 2, row: 3 },
            AppItem { id: ActiveApp::Terminal, name: "App Store", icon: IconType::AppStore, bg_color: 0xFF0A84FF, col: 3, row: 3 },
        ]
    }

    fn draw_icon_glyph(fb: &mut Framebuffer, icon: IconType, cx: i32, cy: i32) {
        match icon {
            IconType::Phone => {
                // Curved telephone handset (white)
                let c = 0xFFFFFFFF;
                fb.draw_squircle((cx - 8) as usize, (cy - 12) as usize, 16, 7, 3, c);
                fb.draw_squircle((cx - 10) as usize, (cy - 10) as usize, 6, 20, 2, c);
                fb.draw_squircle((cx - 8) as usize, (cy + 5) as usize, 16, 7, 3, c);
            },
            IconType::Photos => {
                // 6 colorful flower petals
                let colors = [0xFFFF3B30, 0xFFFF9500, 0xFFFFCC00, 0xFF34C759, 0xFF007AFF, 0xFFAF52DE];
                let angles = [0.0, 1.047, 2.094, 3.141, 4.188, 5.236];
                for i in 0..6 {
                    let a = angles[i] as f32;
                    let px = cx + (a.cos() * 8.0) as i32;
                    let py = cy + (a.sin() * 8.0) as i32;
                    fb.draw_circle(px, py, 5, colors[i]);
                }
                fb.draw_circle(cx, cy, 3, 0xFFFFFFFF);
            },
            IconType::Camera => {
                // Camera body
                fb.draw_squircle((cx - 14) as usize, (cy - 9) as usize, 28, 18, 4, 0xFF3A3A3C);
                fb.draw_rect_alpha((cx - 7) as usize, (cy - 12) as usize, 7, 3, 0xFF3A3A3C);
                fb.draw_circle(cx + 2, cy, 6, 0xFFE5E5EA);
                fb.draw_circle(cx + 2, cy, 4, 0xFF1C1C1E);
                fb.draw_circle(cx + 3, cy - 1, 1, 0xFF64D2FF);
            },
            IconType::Clock => {
                // White dial
                fb.draw_circle(cx, cy, 22, 0xFFFFFFFF);
                fb.draw_circle(cx, cy, 2, 0xFFFF3B30); // center red dot
                // Hour hand (pointing to 10)
                for i in 0..9 {
                    fb.draw_pixel_alpha((cx - 3 - i * 6 / 9) as usize, (cy - 3 - i * 8 / 9) as usize, 0xFF000000);
                }
                // Minute hand (pointing to 2)
                for i in 0..14 {
                    fb.draw_pixel_alpha((cx + 2 + i * 8 / 14) as usize, (cy - 2 - i * 11 / 14) as usize, 0xFF000000);
                }
                // Second hand (orange/red pointing to 6)
                for i in 0..15 {
                    fb.draw_pixel_alpha(cx as usize, (cy + i) as usize, 0xFFFF3B30);
                }
            },
            IconType::Weather => {
                // Yellow sun + white fluffy cloud
                fb.draw_circle(cx - 3, cy - 5, 8, 0xFFFFD60A);
                // White cloud
                fb.draw_circle(cx + 4, cy + 3, 7, 0xFFFFFFFF);
                fb.draw_circle(cx - 5, cy + 5, 6, 0xFFFFFFFF);
                fb.draw_circle(cx + 10, cy + 6, 5, 0xFFFFFFFF);
                fb.draw_rect_alpha((cx - 6) as usize, (cy + 4) as usize, 17, 7, 0xFFFFFFFF);
            },
            IconType::Files => {
                // Blue iOS folder
                let blue = 0xFF0A84FF;
                fb.draw_squircle((cx - 15) as usize, (cy - 8) as usize, 12, 6, 2, blue);
                fb.draw_squircle((cx - 15) as usize, (cy - 6) as usize, 30, 18, 4, blue);
                // Inside white paper sheet
                fb.draw_squircle((cx - 11) as usize, (cy - 3) as usize, 22, 12, 2, 0xFFFFFFFF);
            },
            IconType::Notes => {
                // Yellow notepad top band + ruled lines
                fb.draw_squircle((cx - 15) as usize, (cy - 15) as usize, 30, 30, 4, 0xFFFFF8E7);
                fb.draw_rect_alpha((cx - 15) as usize, (cy - 15) as usize, 30, 8, 0xFFFFCC00);
                // Ruled lines
                for y in 0..3 {
                    let ly = cy - 1 + y * 6;
                    fb.draw_rect_alpha((cx - 11) as usize, ly as usize, 22, 1, 0xFFD1D1D6);
                }
            },
            IconType::Flashlight => {
                // Flashlight torch
                let c = 0xFF000000;
                for i in 0..5 {
                    let row_y = (cy - 12 + i) as usize;
                    let half_w = 4 + i;
                    fb.draw_rect_alpha((cx - half_w) as usize, row_y, (half_w * 2) as usize, 1, c);
                }
                fb.draw_squircle((cx - 4) as usize, (cy - 7) as usize, 8, 16, 2, c);
                fb.draw_rect_alpha((cx - 1) as usize, (cy - 2) as usize, 2, 4, 0xFFFFD60A);
            },
            IconType::Calculator => {
                // 4 mini circular math buttons inside
                let r = 5;
                let bg_btn = 0xFF505054;
                let bg_op = 0xFFFF9F0A;
                fb.draw_circle(cx - 7, cy - 7, r, bg_btn); // +/-
                fb.draw_circle(cx + 7, cy - 7, r, bg_op);  // ÷
                fb.draw_circle(cx - 7, cy + 7, r, bg_btn); // 7
                fb.draw_circle(cx + 7, cy + 7, r, bg_op);  // =
                // Symbols
                fb.draw_rect_alpha((cx + 4) as usize, (cy - 8) as usize, 6, 2, 0xFFFFFFFF);
                fb.draw_rect_alpha((cx + 4) as usize, (cy + 6) as usize, 6, 2, 0xFFFFFFFF);
                fb.draw_rect_alpha((cx + 4) as usize, (cy + 9) as usize, 6, 2, 0xFFFFFFFF);
            },
            IconType::Terminal => {
                // Prompt >_ in green
                let c = 0xFF34C759;
                for i in 0..5 {
                    fb.draw_pixel_alpha((cx - 8 + i) as usize, (cy - 6 + i) as usize, c);
                    fb.draw_pixel_alpha((cx - 8 + i) as usize, (cy + 4 - i) as usize, c);
                }
                fb.draw_rect_alpha((cx - 1) as usize, (cy + 4) as usize, 7, 2, c);
            },
            IconType::Settings => {
                // Authentic metallic gear with center hole
                let gear_c = 0xFF3A3A3C;
                fb.draw_circle(cx, cy, 14, gear_c);
                // 8 teeth
                for a in 0..8 {
                    let rad = (a as f32) * 0.785;
                    let tx = cx + (rad.cos() * 15.0) as i32;
                    let ty = cy + (rad.sin() * 15.0) as i32;
                    fb.draw_circle(tx, ty, 3, gear_c);
                }
                // Center hole
                fb.draw_circle(cx, cy, 5, 0xFF8E8E93);
            },
            IconType::Music => {
                // Double eighth note
                let c = 0xFFFFFFFF;
                fb.draw_circle(cx - 6, cy + 6, 4, c);
                fb.draw_circle(cx + 6, cy + 2, 4, c);
                fb.draw_rect_alpha((cx - 4) as usize, (cy - 10) as usize, 3, 16, c);
                fb.draw_rect_alpha((cx + 8) as usize, (cy - 14) as usize, 3, 16, c);
                fb.draw_rect_alpha((cx - 4) as usize, (cy - 14) as usize, 15, 4, c);
            },
            IconType::Power => {
                // Power circle arc + vertical line
                let c = 0xFFFFFFFF;
                fb.draw_circle(cx, cy + 1, 11, c);
                fb.draw_circle(cx, cy + 1, 8, 0xFFFF3B30);
                fb.draw_rect_alpha((cx - 3) as usize, (cy - 11) as usize, 6, 8, 0xFFFF3B30);
                fb.draw_rect_alpha((cx - 1) as usize, (cy - 9) as usize, 3, 10, c);
            },
            IconType::Lock => {
                // Purple Lock icon
                let c = 0xFFFFFFFF;
                fb.draw_squircle((cx - 8) as usize, (cy - 2) as usize, 16, 13, 3, c);
                fb.draw_circle(cx, cy + 4, 2, 0xFFBF5AF2);
                fb.draw_rect_alpha((cx - 1) as usize, (cy + 5) as usize, 2, 4, 0xFFBF5AF2);
                // Shackle
                for sy in 0..6 {
                    fb.draw_pixel_alpha((cx - 5) as usize, (cy - 8 + sy) as usize, c);
                    fb.draw_pixel_alpha((cx + 4) as usize, (cy - 8 + sy) as usize, c);
                }
                fb.draw_rect_alpha((cx - 5) as usize, (cy - 8) as usize, 10, 2, c);
            },
            IconType::Safari => {
                // Compass dial + red/white needle
                fb.draw_circle(cx, cy, 18, 0xFF007AFF);
                fb.draw_circle(cx, cy, 16, 0xFFFFFFFF);
                // Needle
                for i in 0..10 {
                    let rx = cx + i * 8 / 10;
                    let ry = cy - i * 8 / 10;
                    fb.draw_circle(rx, ry, 2, 0xFFFF3B30);
                    let wx = cx - i * 8 / 10;
                    let wy = cy + i * 8 / 10;
                    fb.draw_circle(wx, wy, 2, 0xFF8E8E93);
                }
                fb.draw_circle(cx, cy, 2, 0xFFFFFFFF);
            },
            IconType::AppStore => {
                // Pencil & ruler 'A'
                let c = 0xFFFFFFFF;
                for i in 0..14 {
                    fb.draw_pixel_alpha((cx - 7 + i / 2) as usize, (cy + 7 - i) as usize, c);
                    fb.draw_pixel_alpha((cx + 7 - i / 2) as usize, (cy + 7 - i) as usize, c);
                }
                fb.draw_rect_alpha((cx - 8) as usize, (cy + 1) as usize, 17, 2, c);
            },
        }
    }
}
