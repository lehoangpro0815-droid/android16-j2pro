use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar, draw_home_indicator};

pub struct CalculatorApp {
    display: String,
    accumulator: f64,
    pending_op: Option<char>,
    clear_on_next: bool,
    active_op: Option<char>,
}

impl CalculatorApp {
    pub fn new() -> Self {
        CalculatorApp {
            display: "0".to_string(),
            accumulator: 0.0,
            pending_op: None,
            clear_on_next: false,
            active_op: None,
        }
    }

    pub fn update(&mut self, input: &InputManager, _screen_w: usize, screen_h: usize) -> bool {
        if input.touch_up && input.touch_start_y > (screen_h as i32) - 60 {
            return true;
        }
        if input.back_pressed {
            return true;
        }

        if input.is_tap {
            let tx = input.tap_x;
            let ty = input.tap_y;

            let grid_y_start = 360;
            let btn_size = 106;
            let spacing_x = 16;
            let spacing_y = 16;
            let start_x = 34;

            let layout = [
                ["AC", "+/-", "%", "/"],
                ["7", "8", "9", "*"],
                ["4", "5", "6", "-"],
                ["1", "2", "3", "+"],
                ["0", "0", ".", "="],
            ];

            for (row, r_btns) in layout.iter().enumerate() {
                let by = grid_y_start + (row as i32) * (btn_size + spacing_y);
                for (col, btn_text) in r_btns.iter().enumerate() {
                    let bx = start_x + (col as i32) * (btn_size + spacing_x);
                    let actual_w = if row == 4 && col == 0 { btn_size * 2 + spacing_x } else { btn_size };

                    if row == 4 && col == 1 {
                        continue;
                    }

                    if tx >= bx && tx <= bx + actual_w && ty >= by && ty <= by + btn_size {
                        sys::vibrate(25);
                        self.handle_button(btn_text);
                        return false;
                    }
                }
            }
        }

        false
    }

    fn handle_button(&mut self, label: &str) {
        match label {
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                if self.display == "0" || self.clear_on_next {
                    self.display = label.to_string();
                    self.clear_on_next = false;
                } else if self.display.len() < 9 {
                    self.display.push_str(label);
                }
                self.active_op = None;
            }
            "." => {
                if !self.display.contains('.') {
                    self.display.push('.');
                }
                self.clear_on_next = false;
                self.active_op = None;
            }
            "AC" => {
                self.display = "0".to_string();
                self.accumulator = 0.0;
                self.pending_op = None;
                self.active_op = None;
                self.clear_on_next = false;
            }
            "+/-" => {
                if let Ok(val) = self.display.parse::<f64>() {
                    self.display = format_num(-val);
                }
            }
            "%" => {
                if let Ok(val) = self.display.parse::<f64>() {
                    self.display = format_num(val / 100.0);
                }
            }
            "+" | "-" | "*" | "/" => {
                let cur = self.display.parse::<f64>().unwrap_or(0.0);
                let op = label.chars().next().unwrap();
                if let Some(prev_op) = self.pending_op {
                    if !self.clear_on_next {
                        self.accumulator = calculate(self.accumulator, cur, prev_op);
                        self.display = format_num(self.accumulator);
                    }
                } else {
                    self.accumulator = cur;
                }
                self.pending_op = Some(op);
                self.active_op = Some(op);
                self.clear_on_next = true;
            }
            "=" => {
                if let Some(op) = self.pending_op {
                    let cur = self.display.parse::<f64>().unwrap_or(0.0);
                    let res = calculate(self.accumulator, cur, op);
                    self.display = format_num(res);
                    self.accumulator = res;
                    self.pending_op = None;
                    self.active_op = None;
                    self.clear_on_next = true;
                }
            }
            _ => {}
        }
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64) {
        // 1. Pure AMOLED Black
        fb.clear(0x00000000);

        // 2. Status Bar with time
        draw_status_bar(fb, uptime_secs, true);

        // 3. Right-aligned huge digit display
        let screen_w = fb.width;
        let scale = if self.display.len() > 7 { 4 } else if self.display.len() > 5 { 5 } else { 6 };
        let char_w = 9 * scale;
        let total_w = self.display.len() * char_w;
        let text_x = screen_w.saturating_sub(38 + total_w);
        fb.draw_sf_text(text_x, 260, &self.display, scale, 0xFFFFFFFF, false);

        // 4. Circular Button Grid
        let grid_y_start = 360;
        let btn_size = 106;
        let spacing_x = 16;
        let spacing_y = 16;
        let start_x = 34;

        let has_input = self.display != "0" && !self.clear_on_next;
        let clear_label = if has_input { "C" } else { "AC" };

        let layout = [
            [clear_label, "+/-", "%", "/"],
            ["7", "8", "9", "*"],
            ["4", "5", "6", "-"],
            ["1", "2", "3", "+"],
            ["0", "0", ".", "="],
        ];

        for (row, r_btns) in layout.iter().enumerate() {
            let by = grid_y_start + (row as i32) * (btn_size + spacing_y);
            for (col, &btn_text) in r_btns.iter().enumerate() {
                if row == 4 && col == 1 {
                    continue; // wide 0 button spans col 0 & 1
                }
                let bx = start_x + (col as i32) * (btn_size + spacing_x);
                let actual_w = if row == 4 && col == 0 { btn_size * 2 + spacing_x } else { btn_size };

                let is_op = btn_text == "/" || btn_text == "*" || btn_text == "-" || btn_text == "+" || btn_text == "=";
                let is_active_op = is_op && self.active_op.map_or(false, |op| {
                    match op {
                        '/' => btn_text == "/",
                        '*' => btn_text == "*",
                        '-' => btn_text == "-",
                        '+' => btn_text == "+",
                        _ => false,
                    }
                });

                let (bg_col, fg_col) = if is_active_op {
                    (0xFFFFFFFF, 0xFFFF9F0A) // Active operator: white bg, orange fg!
                } else if is_op {
                    (0xFFFF9F0A, 0xFFFFFFFF) // Orange
                } else if row == 0 {
                    (0xFFA5A5A5, 0xFF000000) // Light Gray
                } else {
                    (0xFF333333, 0xFFFFFFFF) // Dark Gray
                };

                let r = (btn_size / 2) as usize;
                fb.draw_squircle(bx as usize, by as usize, actual_w as usize, btn_size as usize, r, bg_col);

                // Button symbol rendering
                let cx = bx + (actual_w / 2);
                let cy = by + (btn_size / 2);

                if row == 4 && col == 0 {
                    // Left-align '0' to line up with '1' above
                    let zero_x = (bx + (btn_size / 2) - 10) as usize;
                    let zero_y = (cy - 12) as usize;
                    fb.draw_sf_text(zero_x, zero_y, "0", 3, fg_col, false);
                } else {
                    Self::draw_btn_symbol(fb, btn_text, cx, cy, fg_col);
                }
            }
        }

        // 5. Home Indicator
        draw_home_indicator(fb, true);
    }

    fn draw_btn_symbol(fb: &mut Framebuffer, label: &str, cx: i32, cy: i32, color: u32) {
        match label {
            "/" => {
                // Real division symbol: ÷ (horizontal bar + dot top + dot bottom)
                fb.draw_rect_alpha((cx - 12) as usize, (cy - 1) as usize, 24, 3, color);
                fb.draw_circle(cx, cy - 8, 3, color);
                fb.draw_circle(cx, cy + 8, 3, color);
            },
            "*" => {
                // Real multiplication symbol: ×
                for i in -9..=9 {
                    fb.draw_pixel_alpha((cx + i) as usize, (cy + i) as usize, color);
                    fb.draw_pixel_alpha((cx + i + 1) as usize, (cy + i) as usize, color);
                    fb.draw_pixel_alpha((cx + i) as usize, (cy - i) as usize, color);
                    fb.draw_pixel_alpha((cx + i + 1) as usize, (cy - i) as usize, color);
                }
            },
            "-" => {
                // Real minus symbol: −
                fb.draw_rect_alpha((cx - 12) as usize, (cy - 1) as usize, 24, 3, color);
            },
            "+" => {
                // Real plus symbol: +
                fb.draw_rect_alpha((cx - 12) as usize, (cy - 1) as usize, 24, 3, color);
                fb.draw_rect_alpha((cx - 1) as usize, (cy - 12) as usize, 3, 24, color);
            },
            "=" => {
                // Real equals symbol: =
                fb.draw_rect_alpha((cx - 12) as usize, (cy - 6) as usize, 24, 3, color);
                fb.draw_rect_alpha((cx - 12) as usize, (cy + 4) as usize, 24, 3, color);
            },
            _ => {
                let scale = if label.len() > 1 { 2 } else { 3 };
                let char_w = 9 * scale;
                let text_w = label.len() * char_w;
                let sx = (cx - (text_w as i32) / 2) as usize;
                let sy = (cy - (scale as i32 * 4)) as usize;
                fb.draw_sf_text(sx, sy, label, scale, color, false);
            }
        }
    }
}

fn calculate(a: f64, b: f64, op: char) -> f64 {
    match op {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        '/' => if b != 0.0 { a / b } else { 0.0 },
        _ => b,
    }
}

fn format_num(val: f64) -> String {
    if val.fract() == 0.0 && val.abs() < 1e9 {
        format!("{:.0}", val)
    } else {
        let s = format!("{:.4}", val);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
