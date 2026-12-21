//! Lighting effects as tiny programs evaluated once per LED per frame.
//!
//! Uploaded programs cannot hang or crash a keyboard: the bytecode has no
//! jumps, so run time is bounded by its length, and [`Program::load`] proves
//! that the stack and locals stay in range before anything runs.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

#[cfg(feature = "compiler")]
extern crate alloc;

mod builtin;
#[cfg(feature = "compiler")]
mod compiler;
mod vm;

pub use builtin::{Effect, BUILTIN, COMMUNITY};
#[cfg(feature = "compiler")]
pub use compiler::{compile, CompileError};
pub use vm::{hsv, Frame, Led, LoadError, Op, Press, Program};

/// Time multiplier for the 0..=255 speed setting. Accumulate `dt * speed_scale`
/// rather than multiplying absolute time, so moving the slider never jumps.
pub fn speed_scale(speed: u8) -> f32 {
    let s = speed as f32 / 128.0;
    s * s + 0.03
}

/// Colours with brightness applied, as sent to the LEDs.
pub fn to_rgb8(c: [f32; 3], brightness: u8) -> [u8; 3] {
    c.map(|v| (v * brightness as f32 + 0.5) as u8)
}

/// Current of one frame in mA for `ma_per_channel` at full scale.
pub fn current_ma(rgb: &[u8], ma_per_channel: u32) -> u32 {
    rgb.iter().map(|v| *v as u32).sum::<u32>() * ma_per_channel / 255
}

/// Dim a frame evenly so that it stays within the power budget. 117 LEDs at
/// full white want over 4 A, far beyond what a USB port gives.
pub fn limit_current(rgb: &mut [u8], ma_per_channel: u32, budget_ma: u32) {
    let need = current_ma(rgb, ma_per_channel);
    if need > budget_ma {
        for v in rgb {
            *v = (*v as u32 * budget_ma / need) as u8;
        }
    }
}
