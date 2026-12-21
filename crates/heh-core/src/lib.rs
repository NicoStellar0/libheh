//! From ADC sample to key state, in integer maths and without allocation, so it
//! runs on any MCU. The browser demo runs this same code.
//!
//! ```text
//! sample -> Filter -> normalise(calibration) -> Curve -> dead zones -> trigger -> Socd
//! ```
#![no_std]
#![forbid(unsafe_code)]

mod curve;
mod filter;
mod socd;
mod trigger;

pub use curve::{resolution_um, travel_um, Magnet};
pub use filter::Filter;
pub use socd::Socd;
pub use trigger::Trigger;

use heh_protocol::{Actuation, Calibration, Curve, Settings};

/// Release/press separation outside rapid trigger. Without it a key resting
/// exactly on its actuation point would chatter.
pub const HYSTERESIS_UM: u16 = 50;

/// Position between rest (0) and bottom (65535). Works for either magnet pole.
pub fn normalise(value: u16, rest: u16, bottom: u16) -> u16 {
    let (v, span) = if bottom >= rest {
        (value.saturating_sub(rest), bottom - rest)
    } else {
        (rest.saturating_sub(value), rest - bottom)
    };
    if span == 0 {
        return 0;
    }
    (v.min(span) as u32 * 65535 / span as u32) as u16
}

/// Everything the firmware keeps per key.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyEngine {
    filter: Filter,
    trigger: Trigger,
    hint: u8,
    drift: i32,
    travel: u16,
}

/// Drift is tracked in 1/16384 of a 16-bit count, which doubles as the time
/// constant: 16384 scans, one second at 16 kHz.
const DRIFT_SHIFT: i32 = 14;

impl KeyEngine {
    pub fn travel_um(&self) -> u16 {
        self.travel
    }
    pub fn pressed(&self) -> bool {
        self.trigger.pressed()
    }

    /// Feed one sample (left-aligned to 16 bits). Returns whether the key is pressed.
    pub fn update(&mut self, sample: u16, cal: &Calibration, curve: &Curve, act: &Actuation, set: &Settings) -> bool {
        let value = self.filter.update(sample, set.filter, cal.noise_x10);
        if !cal.rest_ok || cal.span() < MIN_SPAN {
            // Never type from an uncalibrated or broken sensor.
            self.travel = 0;
            self.trigger = Trigger::default();
            return false;
        }

        if !set.temp_comp {
            self.drift = 0;
        }
        let shift = |v: u16| (v as i32 + (self.drift >> DRIFT_SHIFT)).clamp(0, 65535) as u16;
        let norm = normalise(value, shift(cal.rest), shift(cal.bottom));
        let mut z = travel_um(curve, norm, &mut self.hint);

        if z <= set.top_deadzone_um {
            z = 0;
        } else if z >= curve.travel_um.saturating_sub(set.bottom_deadzone_um) {
            z = curve.travel_um;
        }
        self.travel = z;
        let pressed = self.trigger.update(z, act);

        if set.temp_comp && z == 0 && !pressed {
            // Heat moves the rest point slowly; follow it only while the key is
            // clearly released, and never by more than 1/32 of the span.
            let limit = (cal.span() as i32 / 32) << DRIFT_SHIFT;
            let error = value as i32 - shift(cal.rest) as i32;
            self.drift = (self.drift + error).clamp(-limit, limit);
        }
        pressed
    }
}

/// Smallest usable signal swing, about 1.5 % of full scale.
pub const MIN_SPAN: u16 = 1000;
