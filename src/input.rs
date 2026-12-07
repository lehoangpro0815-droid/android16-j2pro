use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;

pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;

pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_MT_POSITION_X: u16 = 0x35;
pub const ABS_MT_POSITION_Y: u16 = 0x36;
pub const ABS_MT_TRACKING_ID: u16 = 0x39;

pub const KEY_BACK: u16 = 158;
pub const KEY_HOME: u16 = 102;
pub const KEY_POWER: u16 = 116;
pub const KEY_VOLUMEDOWN: u16 = 114;
pub const KEY_VOLUMEUP: u16 = 115;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct InputEvent {
    pub time_sec: libc::c_long,
    pub time_usec: libc::c_long,
    pub type_: u16,
    pub code: u16,
    pub value: i32,
}

pub struct InputManager {
    files: Vec<File>,
    pub power_pressed: bool,
    pub vol_down_pressed: bool,
    pub vol_up_pressed: bool,
    pub back_pressed: bool,
    pub home_pressed: bool,

    // Real touch states
    pub is_touching: bool,
    pub touch_down: bool,
    pub touch_up: bool,
    pub is_tap: bool,
    pub tap_x: i32,
    pub tap_y: i32,
    pub touch_x: i32,
    pub touch_y: i32,
    pub touch_start_x: i32,
    pub touch_start_y: i32,
    pub swipe_delta_y: i32,

    // Latch to prevent click cascading across screen transitions
    pub suppress_until_release: bool,
    prev_touching: bool,
}

impl InputManager {
    pub fn open() -> Self {
        let mut files = Vec::new();
        for i in 0..16 {
            let path = format!("/dev/input/event{}", i);
            if let Ok(file) = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&path)
            {
                files.push(file);
            }
        }

        InputManager {
            files,
            power_pressed: false,
            vol_down_pressed: false,
            vol_up_pressed: false,
            back_pressed: false,
            home_pressed: false,
            is_touching: false,
            touch_down: false,
            touch_up: false,
            is_tap: false,
            tap_x: 0,
            tap_y: 0,
            touch_x: 0,
            touch_y: 0,
            touch_start_x: 0,
            touch_start_y: 0,
            swipe_delta_y: 0,
            suppress_until_release: false,
            prev_touching: false,
        }
    }

    pub fn consume_touch(&mut self) {
        self.suppress_until_release = true;
        self.touch_down = false;
        self.touch_up = false;
        self.is_tap = false;
    }

    pub fn poll(&mut self, screen_w: usize, screen_h: usize) {
        self.touch_down = false;
        self.touch_up = false;
        self.is_tap = false;
        self.back_pressed = false;
        self.home_pressed = false;

        let mut event = InputEvent::default();
        let event_size = std::mem::size_of::<InputEvent>();
        let fds: Vec<libc::c_int> = self.files.iter().map(|f| f.as_raw_fd()).collect();

        for fd in fds {
            loop {
                let n = unsafe {
                    libc::read(
                        fd,
                        &mut event as *mut _ as *mut libc::c_void,
                        event_size,
                    )
                };

                if n != event_size as isize {
                    break;
                }

                self.handle_event(event, screen_w, screen_h);
            }
        }

        // Reset suppression when user completely lifts finger
        if !self.is_touching {
            self.suppress_until_release = false;
        }

        // Detect touch transitions
        if self.is_touching && !self.prev_touching {
            if !self.suppress_until_release {
                self.touch_down = true;
                self.touch_start_x = self.touch_x;
                self.touch_start_y = self.touch_y;
                self.swipe_delta_y = 0;
            }
        } else if !self.is_touching && self.prev_touching {
            if !self.suppress_until_release {
                self.touch_up = true;
                let dx = (self.touch_x - self.touch_start_x).abs();
                let dy = (self.touch_y - self.touch_start_y).abs();
                // A tap is defined as touching down and releasing within 35 pixels
                if dx < 35 && dy < 35 {
                    self.is_tap = true;
                    self.tap_x = self.touch_start_x;
                    self.tap_y = self.touch_start_y;
                }
            }
        }

        if self.is_touching && !self.suppress_until_release {
            self.swipe_delta_y = self.touch_start_y - self.touch_y;
        }

        self.prev_touching = self.is_touching;
    }

    fn handle_event(&mut self, event: InputEvent, screen_w: usize, screen_h: usize) {
        match event.type_ {
            EV_KEY => {
                let pressed = event.value != 0;
                match event.code {
                    KEY_POWER => self.power_pressed = pressed,
                    KEY_VOLUMEDOWN => self.vol_down_pressed = pressed,
                    KEY_VOLUMEUP => self.vol_up_pressed = pressed,
                    KEY_BACK => self.back_pressed = pressed,
                    KEY_HOME => self.home_pressed = pressed,
                    _ => {}
                }
            }
            EV_ABS => match event.code {
                ABS_MT_TRACKING_ID => {
                    if event.value < 0 {
                        self.is_touching = false;
                    } else {
                        self.is_touching = true;
                    }
                }
                ABS_MT_POSITION_X | ABS_X => {
                    self.touch_x = event.value.clamp(0, screen_w as i32);
                }
                ABS_MT_POSITION_Y | ABS_Y => {
                    self.touch_y = event.value.clamp(0, screen_h as i32);
                }
                _ => {}
            },
            _ => {}
        }
    }
}
