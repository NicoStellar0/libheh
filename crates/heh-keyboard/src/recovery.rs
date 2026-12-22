//! What a boot loader is over USB while it waits for firmware: enough of the
//! protocol for the page to recognise the board and to send an image. The image
//! takes the same way as an update does, see [`crate::install`].
//!
//! [`held`] decides whether somebody asks for that by holding Esc.

use crate::storage::{self, Flash};
use crate::update::Update;
use core::cell::RefCell;
use heh_protocol::*;

const DESCRIPTOR: usize = 64;

pub struct Recovery {
    name: &'static str,
    firmware: [u8; 3],
    mcu: Mcu,
    image_room: u32,
    descriptor: [u8; DESCRIPTOR],
    descriptor_len: u16,
    update: Update,
}

/// Access while something else answers the computer.
pub trait Shared {
    fn with<R>(&self, f: impl FnOnce(&mut Recovery) -> R) -> R;
}

impl Shared for RefCell<Recovery> {
    fn with<R>(&self, f: impl FnOnce(&mut Recovery) -> R) -> R {
        f(&mut self.borrow_mut())
    }
}

impl Recovery {
    /// `firmware` is the version of the boot loader.
    pub fn new(name: &'static str, vendor: &'static str, mcu: Mcu, firmware: [u8; 3], image_room: u32) -> Self {
        let mut descriptor = [0; DESCRIPTOR];
        let descriptor_len = Descriptor { name, vendor, shapes: &[], underglow: &[], groups: &[] }
            .encode(&mut descriptor)
            .expect("short names") as u16;
        Self { name, firmware, mcu, image_room, descriptor, descriptor_len, update: Update::default() }
    }
}

/// Like [`storage::work`], for new firmware only.
pub fn work(flash: &mut impl Flash, recovery: &impl Shared) -> bool {
    storage::receive(flash, |f| recovery.with(|r| f(&mut r.update)))
}

const NO: Status = Status::Unsupported;

impl Device for Recovery {
    fn hello(&self) -> Hello {
        Hello { protocol: PROTOCOL_VERSION, firmware: self.firmware, mcu: self.mcu }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            features: Features(Features::UPDATE.0 | Features::RECOVERY.0),
            polling: PollingRates(1),
            keys: 0,
            layers: 0,
            profiles: 0,
            advanced_slots: 0,
            macros: 0,
            curves: 0,
            per_key_leds: 0,
            underglow_leds: 0,
            effects: 0,
            fx_slots: 0,
            fx_max_len: 0,
            adc_bits: 0,
            scan_hz: 0,
            descriptor_len: self.descriptor_len,
        }
    }

    fn read_blob(&self, blob: Blob, _: u8, offset: usize, out: &mut [u8]) -> Result<usize, Status> {
        if blob != Blob::Descriptor {
            return Err(NO);
        }
        let rest = self.descriptor[..self.descriptor_len as usize].get(offset..).ok_or(Status::OutOfRange)?;
        let n = rest.len().min(out.len());
        out[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }

    fn update_begin(&mut self, image: ImageHeader) -> Result<(), Status> {
        self.update.begin(Receiver::new(image, self.name, self.image_room)?);
        Ok(())
    }

    fn update_write(&mut self, offset: u32, data: &[u8]) -> Result<(), Status> {
        self.update.write(offset, data)
    }

    fn update_finish(&mut self) -> Result<(), Status> {
        self.update.finish()
    }

    // Everything else belongs to a keyboard.

    fn settings(&self) -> Settings {
        Settings::default()
    }
    fn set_settings(&mut self, _: Settings) -> Result<(), Status> {
        Err(NO)
    }
    fn lighting(&self, _: Zone) -> Result<Lighting, Status> {
        Err(NO)
    }
    fn set_lighting(&mut self, _: Zone, _: Lighting) -> Result<(), Status> {
        Err(NO)
    }
    fn layout(&self) -> [u8; MAX_LAYOUT_GROUPS] {
        [0; MAX_LAYOUT_GROUPS]
    }
    fn set_layout(&mut self, _: u8, _: u8) -> Result<(), Status> {
        Err(NO)
    }
    fn write_blob(&mut self, _: Blob, _: u8, _: usize, _: &[u8]) -> Result<(), Status> {
        Err(NO)
    }
    fn commit_fx(&mut self, _: u8, _: u16, _: u16) -> Result<(), Status> {
        Err(NO)
    }
    fn start_calibration(&mut self, _: CalibrationPhase) -> Result<(), Status> {
        Err(NO)
    }
    fn calibration_status(&self) -> CalibrationStatus {
        CalibrationStatus { phase: CalibrationPhase::Idle, done: 0, total: 0 }
    }
    fn analog(&self, _: u8) -> Option<Analog> {
        None
    }
    fn stream(&mut self, _: bool) -> Result<(), Status> {
        Err(NO)
    }
    fn stream_frame(&mut self, _: Zone, _: u8, _: &[u8]) -> Result<(), Status> {
        Err(NO)
    }
    fn dirty(&self) -> bool {
        false
    }
    fn save(&mut self) -> Result<(), Status> {
        Err(NO)
    }
    fn revert(&mut self) -> Result<(), Status> {
        Err(NO)
    }
    fn factory_reset(&mut self) -> Result<(), Status> {
        Err(NO)
    }
}

/// A magnet at rest gives the sensor 80 to 160 Gs, one that is held down 480 Gs
/// and more. This is about 300 Gs, in 16-bit counts of a sensor that shows
/// 880 Gs either way.
const HELD: u16 = 10_000;

/// Whether the first key is held down and most others are not, going by the raw
/// values alone: a boot loader knows no calibration, and the one in flash may be
/// what is broken. Something heavy on the whole keyboard does not count.
///
/// A broken sensor can look the same. Whoever asks should give up when the key
/// is never let go.
pub fn held<const N: usize>(raw: &[u16; N]) -> bool {
    let mut down = raw.iter().map(|v| v.abs_diff(1 << 15) > HELD);
    down.next() == Some(true) && down.filter(|d| *d).count() <= N / 4
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 12-bit values, left-aligned.
    fn keyboard(first: u16, others: u16) -> [u16; 97] {
        let mut raw = [others << 4; 97];
        raw[0] = first << 4;
        raw
    }

    #[test]
    fn esc_is_told_from_everything_else() {
        assert!(held(&keyboard(3400, 2300)));
        assert!(held(&keyboard(700, 1800)), "the other pole");
        assert!(held(&keyboard(4095, 2300)), "a magnet beyond the range");
        assert!(held(&keyboard(3400, 2048)), "a magnet on an empty board");
        assert!(!held(&keyboard(2300, 2300)), "nobody holds anything");
        assert!(!held(&keyboard(2048, 2048)), "no switches yet");
        assert!(!held(&keyboard(3400, 3400)), "a book on the keyboard");
        assert!(!held(&keyboard(2048, 0)));
        let mut two = keyboard(2300, 2300);
        two[1] = 3400 << 4;
        assert!(!held(&two), "another key");
    }
}
