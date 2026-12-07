use std::fs;
use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar, draw_home_bar};

pub struct TerminalApp {
    log_lines: Vec<String>,
    scroll_y: i32,
}

impl TerminalApp {
    pub fn new() -> Self {
        let mut lines = Vec::new();
        lines.push("[Rikka OS Terminal • Linux 3.18 Native]".to_string());
        lines.push("---------------------------------------".to_string());

        if let Ok(ver) = fs::read_to_string("/proc/version") {
            lines.push(format!("KERNEL: {}", ver.trim()));
        }
        if let Ok(uptime) = fs::read_to_string("/proc/uptime") {
            lines.push(format!("UPTIME: {} sec", uptime.trim()));
        }
        let mem = sys::get_meminfo();
        lines.push(format!("MEMORY: {} MB free / {} MB total", mem.free_mb, mem.total_mb));
        lines.push("SYSTEM STATUS: OK (60 FPS Native Render)".to_string());
        lines.push("INIT PID: 1 (Rikka OS Executable)".to_string());
        lines.push("DISPLAY: 540x960 @ 60Hz AMOLED (stride: 544)".to_string());
        lines.push("TOUCHSCREEN: sec_touchscreen (540x960 Direct)".to_string());
        lines.push("---------------------------------------".to_string());

        if let Ok(cpu) = fs::read_to_string("/proc/cpuinfo") {
            for l in cpu.lines().take(15) {
                lines.push(l.to_string());
            }
        }

        TerminalApp {
            log_lines: lines,
            scroll_y: 0,
        }
    }

    pub fn update(&mut self, input: &InputManager, _screen_w: usize, screen_h: usize) -> bool {
        if input.touch_up && input.touch_start_y > (screen_h as i32) - 60 {
            return true;
        }
        if input.back_pressed {
            return true;
        }

        if input.is_touching {
            let dy = input.touch_y - input.touch_start_y;
            if dy.abs() > 15 {
                self.scroll_y = (self.scroll_y + dy / 3).clamp(-1200, 0);
            }
        }

        false
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64) {
        fb.clear(0x000A0A0E); // Terminal dark blue-black
        draw_status_bar(fb, uptime_secs, true);

        // Header
        fb.draw_text(24, 50, "Console", 3, 0x0030D158);

        let mut y = 95 + self.scroll_y;
        for line in &self.log_lines {
            if y >= 80 && y <= (fb.height as i32) - 40 {
                let trimmed = if line.len() > 56 { &line[..56] } else { line };
                let col = if line.starts_with("KERNEL") || line.starts_with("INIT") {
                    0x000A84FF
                } else if line.starts_with("MEMORY") || line.starts_with("UPTIME") {
                    0x00FF9F0A
                } else if line.starts_with("SYSTEM") {
                    0x0030D158
                } else {
                    0x00CCCCCC
                };
                fb.draw_text(24, y as usize, trimmed, 1, col);
            }
            y += 18;
        }

        draw_home_bar(fb);
    }
}
