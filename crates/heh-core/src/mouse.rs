//! Keys as a mouse.

use heh_protocol::keycode::mouse;

/// Buttons, x, y, wheel, sideways wheel.
pub const MOUSE_REPORT: usize = 5;

/// Pointer speed in pixels per second: at first, and after [`RAMP_MS`].
const SLOW: u32 = 250;
const FAST: u32 = 1600;
const RAMP_MS: u32 = 700;
/// Pause between two notches of the wheel.
const NOTCH_MS: u32 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MouseReport {
    pub buttons: u8,
    pub x: i8,
    pub y: i8,
    pub wheel: i8,
    pub pan: i8,
}

impl MouseReport {
    pub fn bytes(&self) -> [u8; MOUSE_REPORT] {
        [self.buttons, self.x as u8, self.y as u8, self.wheel as u8, self.pan as u8]
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Mouse {
    /// One bit per code from [`mouse::BUTTON`] on.
    down: u16,
    moving_ms: u32,
    notch_ms: u32,
    /// Not sent yet: movement in thousandths of a pixel, and notches.
    moved: [i32; 2],
    turned: [i32; 2],
    sent: u8,
}

impl Mouse {
    pub fn set(&mut self, code: u16, down: bool) {
        let Some(n) = code.checked_sub(mouse::BUTTON).filter(|n| *n < 16) else { return };
        self.down = if down { self.down | 1 << n } else { self.down & !(1 << n) };
        if down && (mouse::WHEEL_UP..=mouse::WHEEL_RIGHT).contains(&code) {
            // The first notch comes at once.
            self.notch_ms = 0;
        }
    }

    /// Of two opposite keys neither counts.
    fn axis(&self, minus: u16, plus: u16) -> i32 {
        let is = |code: u16| (self.down >> (code - mouse::BUTTON) & 1) as i32;
        is(plus) - is(minus)
    }

    /// Call once per millisecond.
    pub fn tick(&mut self) {
        if self.down == 0 {
            self.moving_ms = 0;
            return;
        }
        let direction = [self.axis(mouse::LEFT, mouse::RIGHT), self.axis(mouse::UP, mouse::DOWN)];
        if direction == [0; 2] {
            self.moving_ms = 0;
        } else {
            let speed = SLOW + (FAST - SLOW) * self.moving_ms.min(RAMP_MS) / RAMP_MS;
            // As fast diagonally as straight ahead.
            let speed = if direction.contains(&0) { speed } else { speed * 181 / 256 };
            self.moving_ms = self.moving_ms.saturating_add(1);
            for (moved, d) in self.moved.iter_mut().zip(direction) {
                // A computer that is asleep collects nothing.
                *moved = (*moved + d * speed as i32).clamp(-127_000, 127_000);
            }
        }
        let turn = [self.axis(mouse::WHEEL_DOWN, mouse::WHEEL_UP), self.axis(mouse::WHEEL_LEFT, mouse::WHEEL_RIGHT)];
        if turn != [0; 2] {
            if self.notch_ms == 0 {
                self.turned.iter_mut().zip(turn).for_each(|(t, d)| *t = (*t + d).clamp(-127, 127));
                self.notch_ms = NOTCH_MS;
            }
            self.notch_ms -= 1;
        }
    }

    fn buttons(&self) -> u8 {
        self.down as u8 & 0x1F
    }

    pub fn due(&self) -> bool {
        self.buttons() != self.sent || self.turned != [0; 2] || self.moved.iter().any(|m| m.abs() >= 1000)
    }

    pub fn next_report(&mut self) -> Option<MouseReport> {
        if !self.due() {
            return None;
        }
        let whole = self.moved.map(|m| m / 1000);
        self.moved.iter_mut().zip(whole).for_each(|(m, w)| *m -= w * 1000);
        let [wheel, pan] = core::mem::take(&mut self.turned);
        self.sent = self.buttons();
        Some(MouseReport {
            buttons: self.sent,
            x: whole[0] as i8,
            y: whole[1] as i8,
            wheel: wheel as i8,
            pan: pan as i8,
        })
    }
}
