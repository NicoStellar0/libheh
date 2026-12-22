//! Everything a Hall-effect keyboard does, apart from talking to its chips:
//! samples go in with [`Keyboard::frame`], reports come out of
//! [`Keyboard::next_report`], [`Lights`] makes the pictures and [`storage`]
//! looks after the flash. The firmware of the HEH87 and the demo in the browser
//! run this same code.
#![no_std]
#![forbid(unsafe_code)]

mod board;
mod calibrate;
mod config;
mod effects;
pub mod heh87;
pub mod install;
mod keyboard;
mod lights;
pub mod recovery;
mod report;
pub mod storage;
mod update;

pub use board::{Board, ADVANCED, CURVES, FX_MAX, FX_SLOTS, LAYERS, MACROS, PROFILES};
pub use config::{Code, Config, Fx, Profile, Rgb};
pub use heh_core::{MOUSE_REPORT, PAD_REPORT};
pub use keyboard::Keyboard;
pub use lights::{Lights, View};
pub use report::{
    Report, BOOT_REPORT, KEY_REPORT, KEY_REPORT_DESCRIPTOR, MEDIA_REPORT_DESCRIPTOR, MOUSE_REPORT_DESCRIPTOR,
};

/// Compiles the examples in the firmware guide.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/FIRMWARE.md")]
struct FirmwareGuide;
