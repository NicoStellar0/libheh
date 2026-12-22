//! Puts the first firmware on a controller that has none, through a debug probe
//! on its SWD pins. Knows two kinds of probes, [`Dap`] and [`StLink`], and one
//! family of controllers, [`Stm32f7`].
//!
//! It asks for nothing but a [`Usb`] pipe, so it works in a browser over WebUSB
//! just as well as in a test.

mod chip;
mod dap;
#[cfg(feature = "sim")]
pub mod sim;
mod stlink;

pub use chip::{Part, Step, Stm32f7, COPY, FLASH};
pub use dap::Dap;
pub use stlink::StLink;

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The probe is gone or does not answer.
    Usb(String),
    /// The probe answered something unexpected to this command.
    Probe(u8),
    /// The firmware of the ST-Link is older than the commands used here.
    OldStLink(u8),
    /// Nobody answers on the SWD pins. The probe may know the supply voltage.
    NoChip(Option<u32>),
    /// The chip stopped answering, or refused an access.
    Lost,
    /// The answer of another chip.
    OtherChip(u16),
    /// Protected against reading or writing.
    Locked,
    /// The files do not fit.
    TooLarge,
    /// Erasing or writing failed at this address.
    Write(u32),
    /// Something else than what was written is at this address.
    Verify(u32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usb(why) => write!(f, "The probe does not answer. Unplug it, plug it back in and try again. {why}"),
            Error::Probe(c) => write!(f, "The probe refused a command (0x{c:02X}). Unplug it, plug it back in and try again."),
            Error::OldStLink(v) => write!(
                f,
                "The ST-Link has old firmware (J{v}). Update it with STM32CubeProgrammer, under \"Firmware upgrade\"."
            ),
            Error::NoChip(Some(mv)) if *mv < 2500 => write!(
                f,
                "The probe measures only {}.{} V on the keyboard. Plug in its USB cable too, and check the 3V3 and GND wires.",
                mv / 1000,
                mv % 1000 / 100
            ),
            Error::NoChip(_) => write!(
                f,
                "The probe works, but no controller answers. Check SWDIO, SWCLK and GND, and that the keyboard has power."
            ),
            Error::Lost => write!(f, "The controller stopped answering. Check the wires, keep them short and try again."),
            Error::OtherChip(id) => write!(f, "This is another controller (0x{id:03X}) than the STM32F723 that belongs here. Nothing was changed."),
            Error::Locked => write!(f, "The controller is protected against reading or writing. Remove that with STM32CubeProgrammer first. It erases everything."),
            Error::TooLarge => write!(f, "The firmware does not fit into the controller. Nothing was changed."),
            Error::Write(at) => write!(f, "Writing failed at 0x{at:08X}. Try again, with short wires."),
            Error::Verify(at) => write!(f, "The controller holds something else than what was sent, at 0x{at:08X}. Try again, with short wires."),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The two bulk endpoints of a probe.
#[allow(async_fn_in_trait)]
pub trait Usb {
    async fn send(&self, data: &[u8]) -> Result<()>;
    /// One transfer of at most this many bytes. Has to give up after a second.
    async fn receive(&self, most: usize) -> Result<Vec<u8>>;
    async fn pause(&self, ms: u32);
}

/// Whole words in the memory of the controller. Everything else is made of them.
#[allow(async_fn_in_trait)]
pub trait Probe {
    async fn read(&mut self, at: u32, count: usize) -> Result<Vec<u32>>;
    async fn write(&mut self, at: u32, words: &[u32]) -> Result<()>;
    async fn pause(&self, ms: u32);
    /// Let go of the pins.
    async fn leave(&mut self) -> Result<()>;
}

/// Neither kind of probe may cross a border of 1 KB within one access.
fn upto_border(at: u32, words: usize) -> usize {
    words.min((1024 - at as usize % 1024) / 4)
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}
