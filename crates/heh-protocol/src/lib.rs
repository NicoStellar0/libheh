//! Wire protocol between a Hall-effect keyboard and the web driver.
//!
//! `no_std`, no allocation and no MCU-specific code: a firmware implements
//! [`Device`] and hands every 64-byte HID report to [`handle`]. The browser
//! demo runs the very same dispatcher against a simulated keyboard.
//!
//! All integers are little endian. All distances are micrometres.
#![no_std]
#![forbid(unsafe_code)]

pub mod device;
pub mod keycode;
pub mod packet;
pub mod types;
pub mod update;
pub mod wire;

pub use device::{handle, Action, Device, Reply};
pub use packet::*;
pub use types::*;
pub use update::{ImageHeader, Receiver};
pub use wire::{Reader, Wire, Writer};

/// Bumped on incompatible changes only. New blobs and flags do not bump it.
pub const PROTOCOL_VERSION: u16 = 1;

/// HID collection the browser looks for. Any VID/PID exposing it is accepted.
pub const USAGE_PAGE: u16 = 0xFF48;
pub const USAGE: u16 = 0x0001;

/// HID report descriptor for the configuration interface (64 bytes in/out, no
/// report id). Copy it as is into the firmware.
pub const REPORT_DESCRIPTOR: [u8; 25] = [
    0x06, 0x48, 0xFF, // Usage Page (vendor 0xFF48)
    0x09, 0x01, // Usage (1)
    0xA1, 0x01, // Collection (Application)
    0x15, 0x00, //   Logical minimum 0
    0x26, 0xFF, 0x00, //   Logical maximum 255
    0x75, 0x08, //   Report size 8
    0x95, 0x40, //   Report count 64
    0x09, 0x01, //   Usage (1)
    0x81, 0x02, //   Input (data, var, abs)
    0x09, 0x01, //   Usage (1)
    0x91, 0x02, //   Output (data, var, abs)
    0xC0, // End collection
];
