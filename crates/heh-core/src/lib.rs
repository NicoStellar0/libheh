//! From ADC sample to key state, in integer maths and without allocation, so it
//! runs on any MCU. The browser demo runs this same code.
//!
//! ```text
//! sample -> Filter -> normalise(calibration) -> Curve -> dead zones -> trigger -> Socd -> Group -> Output, Mouse, Pad
//! ```
#![no_std]
#![forbid(unsafe_code)]

mod controller;
mod curve;
mod filter;
mod group;
mod mouse;
mod output;
mod socd;
mod trigger;

pub use controller::{Pad, PAD_REPORT};
pub use curve::{resolution_um, travel_um, Magnet};
pub use filter::Filter;
pub use group::Group;
pub use mouse::{Mouse, MouseReport, MOUSE_REPORT};
pub use output::{Bindings, Event, Output, STEP_MS, TAP_MS, TERM_MS};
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
    /// How far below the calibrated bottom the key has been held, in counts.
    deeper: u16,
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

    /// Cheap check for the many keys that nobody touches. If it says yes, the
    /// sample changes nothing and [`Self::update`] can wait; call that at least
    /// every few milliseconds all the same, so that noise and heat are followed.
    /// `quiet` comes from [`quiet_counts`].
    pub fn resting(&mut self, sample: u16, cal: &Calibration, quiet: u16) -> bool {
        let rest = (cal.rest as i32 + (self.drift >> DRIFT_SHIFT)).clamp(0, 65535) as u16;
        let still = !self.trigger.busy() && sample.abs_diff(rest) < quiet;
        if still {
            self.travel = 0;
        }
        still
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
        let drift = self.drift >> DRIFT_SHIFT;
        let shift = |v: u16| (v as i32 + drift).clamp(0, 65535) as u16;
        let bottom = self.bottom(value, shift(cal.bottom), cal, set.auto_calibrate);
        let norm = normalise(value, shift(cal.rest), bottom);
        let mut z = travel_um(curve, norm, &mut self.hint);

        if z <= set.top_deadzone_um {
            z = 0;
        } else if z >= curve.travel_um.saturating_sub(set.bottom_deadzone_um) {
            z = curve.travel_um;
        }
        self.travel = z;
        // A point below the bottom, set for a longer switch, means the bottom.
        let act = Actuation { point_um: act.point_um.min(curve.travel_um), ..*act };
        let pressed = self.trigger.update(z, &act);

        if set.temp_comp && z == 0 && !pressed {
            // Heat moves the rest point slowly; follow it only while the key is
            // clearly released, and never by more than 1/32 of the span.
            let limit = (cal.span() as i32 / 32) << DRIFT_SHIFT;
            let error = value as i32 - shift(cal.rest) as i32;
            self.drift = (self.drift + error).clamp(-limit, limit);
        }
        pressed
    }

    /// The calibrated bottom, moved further out if the key has been held below
    /// it. One count per scan, so a stray sample changes nothing, and the
    /// total is limited to 1/8 of the span. Kept in RAM only.
    fn bottom(&mut self, value: u16, bottom: u16, cal: &Calibration, learn: bool) -> u16 {
        if !learn {
            self.deeper = 0;
            return bottom;
        }
        let inverted = cal.bottom < cal.rest;
        let past = if inverted { bottom.saturating_sub(value) } else { value.saturating_sub(bottom) };
        // Three standard deviations are noise, not depth.
        let noise = (cal.noise_x10 as u32 * 3 / 10) as u16;
        if past > self.deeper.saturating_add(noise) {
            self.deeper = (self.deeper + 1).min(cal.span() / 8);
        }
        let deeper = self.deeper;
        if inverted {
            bottom.saturating_sub(deeper)
        } else {
            bottom.saturating_add(deeper)
        }
    }
}

/// How far from its rest value a sample may be before the key counts as moved:
/// the upper dead zone in counts, or the noise if that is more. 0 = always
/// update. Work it out again when one of the arguments changes.
pub fn quiet_counts(cal: &Calibration, curve: &Curve, set: &Settings) -> u16 {
    let span = cal.span();
    if !cal.rest_ok || span < MIN_SPAN {
        return 0;
    }
    let (mut inside, mut hint) = (0u16, 0);
    for bit in (0..16).rev() {
        let next = inside | 1 << bit;
        if travel_um(curve, next, &mut hint) <= set.top_deadzone_um {
            inside = next;
        }
    }
    let zone = (inside as u32 * span as u32 / 65535) as u16;
    let noise = (cal.noise_x10 as u32 * 3 / 10).min(span as u32 / 64) as u16;
    zone.max(noise)
}

/// Smallest usable signal swing, about 1.5 % of full scale.
pub const MIN_SPAN: u16 = 1000;
