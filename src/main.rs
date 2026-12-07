mod font;
mod fb;
mod input;
mod sys;
mod ui;

use std::thread;
use std::time::{Duration, Instant};
use fb::Framebuffer;
use input::InputManager;
use ui::lockscreen::LockScreen;
use ui::homescreen::{HomeScreen, ActiveApp};
use ui::apps::calculator::CalculatorApp;
use ui::apps::settings::SettingsApp;
use ui::apps::files::FilesApp;
use ui::apps::terminal::TerminalApp;
use ui::apps::power::PowerApp;
use ui::apps::flashlight::FlashlightApp;
use ui::apps::camera::CameraApp;

enum OsState {
    Lock(LockScreen),
    Unlocking {
        lock: LockScreen,
        home: HomeScreen,
        frame: u32,
        total_frames: u32,
        target_app: Option<ActiveApp>,
    },
    Home(HomeScreen),
    AppOpening {
        home: HomeScreen,
        target: ActiveApp,
        icon_rect: (usize, usize, usize, usize),
        color: u32,
        frame: u32,
        total_frames: u32,
    },
    AppClosing {
        home: HomeScreen,
        closing_app: ActiveApp,
        icon_rect: (usize, usize, usize, usize),
        color: u32,
        frame: u32,
        total_frames: u32,
    },
    Calculator(CalculatorApp),
    Settings(SettingsApp),
    Files(FilesApp),
    Terminal(TerminalApp),
    Power(PowerApp),
    Flashlight(FlashlightApp),
    Camera(CameraApp),
}

fn main() {
    // 1. Setup early stdio and static device nodes before any other operations
    sys::init_early_stdio();

    // 2. Mount virtual filesystems (proc, sys, tmp, system)
    sys::init_mounts();

    // 2b. Start rear flash hardware watchdog thread to keep SM5703 alive
    sys::init_rear_flash_watchdog();

    // 3. Give a clear haptic pulse so the user feels Rikka OS running!
    sys::haptic_boot_pattern();

    // 4. Custom Panic Hook: Never exit, log to kmsg, display on screen
    std::panic::set_hook(Box::new(|info| {
        sys::log_kmsg(&format!("CRITICAL PANIC: {}", info));
        if let Ok(mut fb) = Framebuffer::open() {
            fb.clear(0x00B00020);
            fb.draw_text(24, 60, "Rikka OS • Panic", 3, 0x00FFFFFF);
            let panic_msg = format!("{}", info);
            fb.draw_text(24, 120, &panic_msg, 1, 0x00FFFFFF);
            fb.draw_text(24, 200, "PID 1 halting to prevent kernel panic.", 1, 0x00CCCCCC);
            fb.swap_buffers();
        }
        loop {
            thread::sleep(Duration::from_secs(1));
        }
    }));

    sys::log_kmsg("=========================================");
    sys::log_kmsg("🌸 Rikka OS (iOS-like Embedded) Starting 🌸");
    sys::log_kmsg("Target: Samsung Galaxy J2 Pro (SM-J250F)");
    sys::log_kmsg("Running as PID 1");
    sys::log_kmsg("=========================================");

    // 5. Initialize Framebuffer (with retry loop)
    let mut fb = match Framebuffer::open() {
        Ok(fb) => {
            sys::log_kmsg(&format!(
                "Framebuffer initialized: {}x{} @ {} bpp (stride: {})",
                fb.width, fb.height, fb.bpp, fb.stride
            ));
            fb
        }
        Err(err) => {
            sys::log_kmsg(&format!("CRITICAL: Failed to open framebuffer: {}", err));
            loop {
                thread::sleep(Duration::from_secs(1));
            }
        }
    };

    // 6. Initialize Touchscreen and Button Inputs
    let mut input = InputManager::open();
    sys::log_kmsg("Input manager initialized");

    let screen_w = fb.width;
    let screen_h = fb.height;

    let start_time = Instant::now();
    let mut frame_count: u64 = 0;

    // Start with the Lock Screen
    let mut state = OsState::Lock(LockScreen::new());

    // Main 60 FPS Event Loop
    loop {
        let loop_start = Instant::now();
        frame_count += 1;
        let uptime_secs = start_time.elapsed().as_secs();

        // 1. Poll user inputs
        input.poll(screen_w, screen_h);

        // Global shortcut: VolDown + Power reboots to TWRP
        if input.vol_down_pressed && input.power_pressed {
            sys::reboot_to_recovery();
        }

        // 2. State Machine Update & Transition
        match &mut state {
            OsState::Lock(lock) => {
                if lock.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let target = if lock.launch_camera { Some(ActiveApp::Camera) } else { None };
                    state = OsState::Unlocking {
                        lock: *lock,
                        home: HomeScreen::new(),
                        frame: 0,
                        total_frames: 16,
                        target_app: target,
                    };
                }
            }
            OsState::Unlocking { lock: _, home, frame, total_frames, target_app } => {
                *frame += 1;
                if *frame >= *total_frames {
                    if let Some(target) = *target_app {
                        let (rect, col) = home.get_icon_rect(target, screen_w);
                        state = OsState::AppOpening {
                            home: *home,
                            target,
                            icon_rect: rect,
                            color: col,
                            frame: 0,
                            total_frames: 14,
                        };
                    } else {
                        state = OsState::Home(*home);
                    }
                }
            }
            OsState::Home(home) => {
                if let Some(app) = home.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    if app == ActiveApp::None {
                        state = OsState::Lock(LockScreen::new());
                    } else {
                        let (rect, col) = home.get_icon_rect(app, screen_w);
                        state = OsState::AppOpening {
                            home: *home,
                            target: app,
                            icon_rect: rect,
                            color: col,
                            frame: 0,
                            total_frames: 14,
                        };
                    }
                }
            }
            OsState::AppOpening { target, frame, total_frames, .. } => {
                *frame += 1;
                if *frame >= *total_frames {
                    state = match *target {
                        ActiveApp::Calculator => OsState::Calculator(CalculatorApp::new()),
                        ActiveApp::Settings => OsState::Settings(SettingsApp::new()),
                        ActiveApp::Files => OsState::Files(FilesApp::new()),
                        ActiveApp::Terminal => OsState::Terminal(TerminalApp::new()),
                        ActiveApp::Power => OsState::Power(PowerApp::new()),
                        ActiveApp::Flashlight => OsState::Flashlight(FlashlightApp::new()),
                        ActiveApp::Camera => OsState::Camera(CameraApp::new()),
                        ActiveApp::None => OsState::Lock(LockScreen::new()),
                    };
                }
            }
            OsState::AppClosing { home, frame, total_frames, .. } => {
                *frame += 1;
                if *frame >= *total_frames {
                    state = OsState::Home(*home);
                }
            }
            OsState::Calculator(calc) => {
                if calc.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let home = HomeScreen::new();
                    let (rect, col) = home.get_icon_rect(ActiveApp::Calculator, screen_w);
                    state = OsState::AppClosing {
                        home,
                        closing_app: ActiveApp::Calculator,
                        icon_rect: rect,
                        color: col,
                        frame: 0,
                        total_frames: 14,
                    };
                }
            }
            OsState::Settings(settings) => {
                if settings.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let home = HomeScreen::new();
                    let (rect, col) = home.get_icon_rect(ActiveApp::Settings, screen_w);
                    state = OsState::AppClosing {
                        home,
                        closing_app: ActiveApp::Settings,
                        icon_rect: rect,
                        color: col,
                        frame: 0,
                        total_frames: 14,
                    };
                }
            }
            OsState::Files(files) => {
                if files.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let home = HomeScreen::new();
                    let (rect, col) = home.get_icon_rect(ActiveApp::Files, screen_w);
                    state = OsState::AppClosing {
                        home,
                        closing_app: ActiveApp::Files,
                        icon_rect: rect,
                        color: col,
                        frame: 0,
                        total_frames: 14,
                    };
                }
            }
            OsState::Terminal(term) => {
                if term.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let home = HomeScreen::new();
                    let (rect, col) = home.get_icon_rect(ActiveApp::Terminal, screen_w);
                    state = OsState::AppClosing {
                        home,
                        closing_app: ActiveApp::Terminal,
                        icon_rect: rect,
                        color: col,
                        frame: 0,
                        total_frames: 14,
                    };
                }
            }
            OsState::Power(power) => {
                if power.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let home = HomeScreen::new();
                    let (rect, col) = home.get_icon_rect(ActiveApp::Power, screen_w);
                    state = OsState::AppClosing {
                        home,
                        closing_app: ActiveApp::Power,
                        icon_rect: rect,
                        color: col,
                        frame: 0,
                        total_frames: 14,
                    };
                }
            }
            OsState::Flashlight(fl) => {
                if fl.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let home = HomeScreen::new();
                    let (rect, col) = home.get_icon_rect(ActiveApp::Flashlight, screen_w);
                    state = OsState::AppClosing {
                        home,
                        closing_app: ActiveApp::Flashlight,
                        icon_rect: rect,
                        color: col,
                        frame: 0,
                        total_frames: 14,
                    };
                }
            }
            OsState::Camera(cam) => {
                if cam.update(&input, screen_w, screen_h) {
                    input.consume_touch();
                    let home = HomeScreen::new();
                    let (rect, col) = home.get_icon_rect(ActiveApp::Camera, screen_w);
                    state = OsState::AppClosing {
                        home,
                        closing_app: ActiveApp::Camera,
                        icon_rect: rect,
                        color: col,
                        frame: 0,
                        total_frames: 14,
                    };
                }
            }
        }

        // 3. Render Active State
        match &mut state {
            OsState::Lock(lock) => lock.draw(&mut fb, uptime_secs, frame_count),
            OsState::Unlocking { lock, home, frame, total_frames, .. } => {
                let p = (*frame as f32) / (*total_frames as f32);
                let t = 1.0 - (1.0 - p) * (1.0 - p) * (1.0 - p); // ease-out cubic
                home.draw_with_scale(&mut fb, uptime_secs, 0.90 + 0.10 * t, t);
                lock.draw_with_alpha(&mut fb, uptime_secs, frame_count, (t * 260.0) as i32, 1.0 - t);
            }
            OsState::Home(home) => home.draw(&mut fb, uptime_secs),
            OsState::AppOpening { home, icon_rect, color, frame, total_frames, .. } => {
                let p = (*frame as f32) / (*total_frames as f32);
                let t = 1.0 - (1.0 - p) * (1.0 - p) * (1.0 - p);
                home.draw_with_scale(&mut fb, uptime_secs, 1.0 - 0.08 * t, 1.0 - 0.3 * t);
                let (ix, iy, iw, ih) = *icon_rect;
                let x = (ix as f32 * (1.0 - t)).round() as usize;
                let y = (iy as f32 * (1.0 - t)).round() as usize;
                let w = (iw as f32 + (screen_w.saturating_sub(iw) as f32) * t).round() as usize;
                let h = (ih as f32 + (screen_h.saturating_sub(ih) as f32) * t).round() as usize;
                let r = (((14.0 * (1.0 - t) + 38.0 * (1.0 - t)) as usize)).min(w / 2).min(h / 2);
                fb.draw_squircle(x, y, w, h, r, *color);
            }
            OsState::AppClosing { home, icon_rect, color, frame, total_frames, .. } => {
                let p = (*frame as f32) / (*total_frames as f32);
                let t = 1.0 - (1.0 - p) * (1.0 - p) * (1.0 - p);
                let inv_t = 1.0 - t;
                home.draw_with_scale(&mut fb, uptime_secs, 0.92 + 0.08 * t, 0.6 + 0.4 * t);
                let (ix, iy, iw, ih) = *icon_rect;
                let x = (ix as f32 * t).round() as usize;
                let y = (iy as f32 * t).round() as usize;
                let w = (screen_w as f32 - (screen_w.saturating_sub(iw) as f32) * t).round() as usize;
                let h = (screen_h as f32 - (screen_h.saturating_sub(ih) as f32) * t).round() as usize;
                let r = (((14.0 * t + 36.0 * inv_t) as usize)).min(w / 2).min(h / 2);
                let card_a = ((inv_t * 255.0) as u32).max(1);
                let win_col = (*color & 0x00FFFFFF) | (card_a << 24);
                fb.draw_squircle(x, y, w, h, r, win_col);
            }
            OsState::Calculator(calc) => calc.draw(&mut fb, uptime_secs),
            OsState::Settings(settings) => settings.draw(&mut fb, uptime_secs),
            OsState::Files(files) => files.draw(&mut fb, uptime_secs),
            OsState::Terminal(term) => term.draw(&mut fb, uptime_secs),
            OsState::Power(power) => power.draw(&mut fb, uptime_secs),
            OsState::Flashlight(fl) => fl.draw(&mut fb, uptime_secs),
            OsState::Camera(cam) => cam.draw(&mut fb),
        }

        // 4. Double buffer swap (non-blocking FBIOPUT_VSCREENINFO)
        fb.swap_buffers();

        // 5. Maintain smooth 60 FPS (~16ms)
        let elapsed = loop_start.elapsed();
        if elapsed < Duration::from_millis(16) {
            thread::sleep(Duration::from_millis(16) - elapsed);
        }
    }
}
