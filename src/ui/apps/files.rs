use std::fs;
use crate::fb::Framebuffer;
use crate::input::InputManager;
use crate::sys;
use crate::ui::status_bar::{draw_status_bar, draw_home_bar};

pub struct FilesApp {
    current_path: String,
    entries: Vec<(String, bool, u64)>, // (name, is_dir, size)
    scroll_y: i32,
    file_preview: Option<(String, String)>, // (filename, content)
}

impl FilesApp {
    pub fn new() -> Self {
        let mut app = FilesApp {
            current_path: "/".to_string(),
            entries: Vec::new(),
            scroll_y: 0,
            file_preview: None,
        };
        app.load_dir("/");
        app
    }

    fn load_dir(&mut self, path: &str) {
        self.current_path = path.to_string();
        self.entries.clear();
        self.scroll_y = 0;
        self.file_preview = None;

        if path != "/" {
            self.entries.push(("..".to_string(), true, 0));
        }

        if let Ok(read_dir) = fs::read_dir(path) {
            let mut list = Vec::new();
            for entry in read_dir.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                list.push((name, is_dir, size));
            }
            list.sort_by(|a, b| match (b.1, a.1) {
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ => a.0.cmp(&b.0),
            });
            self.entries.extend(list);
        }
    }

    pub fn update(&mut self, input: &InputManager, _screen_w: usize, screen_h: usize) -> bool {
        if input.touch_up && input.touch_start_y > (screen_h as i32) - 60 {
            return true;
        }
        if input.back_pressed {
            if self.file_preview.is_some() {
                self.file_preview = None;
                return false;
            }
            if self.current_path != "/" {
                self.go_up();
                return false;
            }
            return true;
        }

        // Close preview on tap
        if input.touch_down && self.file_preview.is_some() {
            self.file_preview = None;
            return false;
        }

        // Drag to scroll
        if input.is_touching {
            let dy = input.touch_y - input.touch_start_y;
            if dy.abs() > 20 {
                self.scroll_y = (self.scroll_y + dy / 4).clamp(-1500, 0);
            }
        }

        // Tap item
        if input.touch_up && input.swipe_delta_y.abs() < 15 {
            let item_y_start = 120 + self.scroll_y;
            let item_h = 52;
            let ty = input.touch_y;

            for (i, (name, is_dir, _size)) in self.entries.iter().enumerate() {
                let iy = item_y_start + (i as i32 * item_h);
                if ty >= iy && ty <= iy + item_h {
                    sys::vibrate(25);
                    if *is_dir {
                        if name == ".." {
                            self.go_up();
                        } else {
                            let new_path = if self.current_path == "/" {
                                format!("/{}", name)
                            } else {
                                format!("{}/{}", self.current_path, name)
                            };
                            self.load_dir(&new_path);
                        }
                    } else {
                        // Open file preview
                        let full_path = if self.current_path == "/" {
                            format!("/{}", name)
                        } else {
                            format!("{}/{}", self.current_path, name)
                        };
                        if let Ok(mut content) = fs::read_to_string(&full_path) {
                            content.truncate(1000);
                            self.file_preview = Some((name.clone(), content));
                        } else {
                            self.file_preview = Some((name.clone(), "(Binary file or inaccessible)".to_string()));
                        }
                    }
                    break;
                }
            }
        }

        false
    }

    fn go_up(&mut self) {
        if let Some(pos) = self.current_path.rfind('/') {
            let new_path = if pos == 0 { "/".to_string() } else { self.current_path[..pos].to_string() };
            self.load_dir(&new_path);
        }
    }

    pub fn draw(&self, fb: &mut Framebuffer, uptime_secs: u64) {
        fb.clear(0x00000000);
        draw_status_bar(fb, uptime_secs, true);

        let w = fb.width;

        // Title & Current Path
        fb.draw_text(24, 50, "Files", 3, 0x00FFFFFF);
        let path_label = format!("Path: {}", self.current_path);
        fb.draw_text(24, 85, &path_label, 1, 0x000A84FF);

        // File List
        let item_y_start = 120 + self.scroll_y;
        let item_h = 52;

        for (i, (name, is_dir, size)) in self.entries.iter().enumerate() {
            let iy = item_y_start + (i as i32 * item_h);
            if iy < 100 || iy > (fb.height as i32) - 40 {
                continue;
            }

            fb.draw_rounded_rect(20, iy as usize, w - 40, (item_h - 6) as usize, 12, 0x001C1C1E);

            if *is_dir {
                // Folder icon (iOS Blue)
                let fx = 32;
                let fy = (iy + 12) as usize;
                fb.draw_squircle(fx, fy, 28, 22, 4, 0xFF0A84FF);
                fb.draw_rect_alpha(fx, fy, 12, 4, 0xFF0A84FF);
                fb.draw_sf_text(70, (iy + 14) as usize, name, 2, 0xFFFFFFFF, false);
            } else {
                // Document file icon (iOS Light Gray)
                let fx = 34;
                let fy = (iy + 10) as usize;
                fb.draw_squircle(fx, fy, 22, 26, 3, 0xFFFFFFFF);
                fb.draw_rect_alpha(fx + 4, fy + 6, 14, 2, 0xFF8E8E93);
                fb.draw_rect_alpha(fx + 4, fy + 11, 14, 2, 0xFF8E8E93);
                fb.draw_rect_alpha(fx + 4, fy + 16, 10, 2, 0xFF8E8E93);
                fb.draw_sf_text(70, (iy + 14) as usize, name, 2, 0xFFE5E5EA, false);
                let size_str = format!("{} B", size);
                let sw = size_str.len() * 9;
                fb.draw_sf_text((w - 36).saturating_sub(sw), (iy + 16) as usize, &size_str, 1, 0xFF8E8E93, false);
            }
        }

        // File Preview Modal
        if let Some((fname, content)) = &self.file_preview {
            let modal_y = 150;
            let modal_h = 600;
            fb.draw_rounded_rect(24, modal_y, w - 48, modal_h, 20, 0x002C2C2E);
            fb.draw_text(40, modal_y + 20, fname, 2, 0x000A84FF);
            fb.draw_text(w - 70, modal_y + 20, "[X]", 2, 0x00FF453A);

            let mut cur_y = modal_y + 60;
            for line in content.lines().take(22) {
                let trimmed = if line.len() > 50 { &line[..50] } else { line };
                fb.draw_text(40, cur_y, trimmed, 1, 0x00FFFFFF);
                cur_y += 18;
            }
        }

        draw_home_bar(fb);
    }
}
