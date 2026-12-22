//! Keys as an Xbox controller: depth becomes stick position and trigger pull.

use heh_protocol::{PadInput, PadOptions};

pub const PAD_REPORT: usize = 20;

/// Largest value inside this module. Fine enough that every micrometre of
/// travel moves the stick.
const FULL: u32 = 65535;

/// State of all buttons and axes. Collect the keys with [`Pad::add`], then ask
/// for the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    buttons: u16,
    /// Deepest key of every analog input, in the order of [`PadInput`].
    depth: [u16; 10],
}

impl Pad {
    /// A key with a place on the controller. `depth` is 0 at rest and 65535 at
    /// the bottom.
    pub fn add(&mut self, input: PadInput, pressed: bool, depth: u16) {
        if input.is_analog() {
            let d = &mut self.depth[input as usize - PadInput::LeftStickUp as usize];
            *d = depth.max(*d);
        } else if pressed {
            self.buttons |= bit(input);
        }
    }

    pub fn is_pressed(&self, input: PadInput) -> bool {
        self.buttons & bit(input) != 0
    }

    /// Left and right trigger, 0..=255.
    pub fn triggers(&self, options: &PadOptions) -> [u8; 2] {
        [self.depth[8], self.depth[9]].map(|d| (curve(options, d as u32) / 257) as u8)
    }

    /// Right and up are positive: left x, left y, right x, right y.
    pub fn sticks(&self, options: &PadOptions) -> [i16; 4] {
        let [up, down, left, right, up2, down2, left2, right2, ..] = self.depth;
        let (a, b) = (stick(options, [left, right], [down, up]), stick(options, [left2, right2], [down2, up2]));
        [a.0, a.1, b.0, b.1]
    }

    /// As the driver for Xbox 360 controllers reads it.
    pub fn report(&self, options: &PadOptions) -> [u8; PAD_REPORT] {
        let mut out = [0; PAD_REPORT];
        out[1] = PAD_REPORT as u8;
        out[2..4].copy_from_slice(&self.buttons.to_le_bytes());
        out[4..6].copy_from_slice(&self.triggers(options));
        for (to, v) in out[6..].as_chunks_mut::<2>().0.iter_mut().zip(self.sticks(options)) {
            *to = v.to_le_bytes();
        }
        out
    }
}

fn bit(input: PadInput) -> u16 {
    use PadInput::*;
    1 << match input {
        Up => 0,
        Down => 1,
        Left => 2,
        Right => 3,
        Start => 4,
        Back => 5,
        LeftStick => 6,
        RightStick => 7,
        LeftBumper => 8,
        RightBumper => 9,
        Home => 10,
        A => 12,
        B => 13,
        X => 14,
        Y => 15,
        _ => return 0,
    }
}

fn curve(options: &PadOptions, depth: u32) -> u32 {
    let points = options.curve.map(|p| p.map(|v| v as u32 * 257));
    if depth <= points[0][0] {
        return 0;
    }
    for p in points.windows(2) {
        let ([x1, y1], [x2, y2]) = (p[0], p[1]);
        if depth < x2 {
            let (part, whole) = (depth - x1, x2 - x1);
            // Both products stay below 2^32.
            return if y2 >= y1 { y1 + (y2 - y1) * part / whole } else { y1 - (y1 - y2) * part / whole };
        }
    }
    FULL
}

/// The deepest key decides how far the stick is out, the keys together decide
/// the direction.
fn stick(options: &PadOptions, x: [u16; 2], y: [u16; 2]) -> (i16, i16) {
    let axis = |[minus, plus]: [u16; 2]| {
        let (minus, plus) = (minus as i32, plus as i32);
        match options.deeper_wins {
            true if plus > minus => plus,
            true if minus > plus => -minus,
            _ => plus - minus,
        }
    };
    let (x, y) = (axis(x), axis(y));
    let deepest = x.unsigned_abs().max(y.unsigned_abs());
    if deepest == 0 {
        return (0, 0);
    }
    let out = curve(options, deepest) as i64;
    let length = if options.square {
        deepest as i64
    } else {
        ((x as i64 * x as i64 + y as i64 * y as i64) as u64).isqrt() as i64
    };
    let scale = |v: i32| (v as i64 * out / length * i16::MAX as i64 / FULL as i64).clamp(-32767, 32767) as i16;
    (scale(x), scale(y))
}
