//! A virtual HEH87. It implements the same [`Device`] trait as a firmware and
//! runs the same key engine, fed by simulated magnets, noise and heat.

pub mod heh87;
mod sim;

pub use sim::{VirtualBoard, SIM_MAGNET};

/// Compiles the examples in the firmware guide.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/FIRMWARE.md")]
struct FirmwareGuide;
