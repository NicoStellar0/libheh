//! What the firmware and the boot loader both need to know about the HEH87.
//! `wiring` and `wave` touch no hardware, so their tests run on a computer.
#![cfg_attr(not(test), no_std)]

pub mod clock;
pub mod flash;
pub mod note;
pub mod peek;
pub mod pins;
pub mod wave;
pub mod wiring;

pub use stm32_metapac as pac;

/// Where the firmware starts. The 64 KB before it belong to the boot loader.
pub const APP: u32 = 0x0801_0000;
/// Flash sectors that hold the firmware.
pub const APP_SECTORS: core::ops::RangeInclusive<u8> = 4..=7;
