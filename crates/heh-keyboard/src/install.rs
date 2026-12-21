//! What the boot loader does with an image that [`crate::storage`] has left.
//!
//! ```text
//! copy the old firmware aside -> copy the new one -> start it, up to 5 times
//!     -> it reports that it works: done
//!     -> it never does: put the old one back
//! ```
//!
//! Each step leaves a mark in flash once it is complete, and only clears bits,
//! so losing power at any moment only repeats a step.

use crate::storage::{flash_crc, Fault, Flash, PAGE, SECTOR};
use heh_protocol::update::{crc32, crc32_update};
use heh_protocol::{ImageHeader, Reader, Wire};

/// Header of the new image and the marks.
pub const STAGE: u32 = 0x2_0000;
pub const IMAGE: u32 = STAGE + SECTOR;
/// Space for the firmware in the controller, and so for an image.
pub const IMAGE_ROOM: u32 = 448 * 1024;
const BACKUP: u32 = 0xA_0000;
const BACKUP_DATA: u32 = BACKUP + SECTOR;
pub const BACKUP_END: u32 = BACKUP_DATA + IMAGE_ROOM;
const BACKUP_MAGIC: [u8; 4] = *b"HEHB";

const ATTEMPTS: u32 = 5;
const MARKS: u32 = STAGE + 64;

/// The place the firmware runs from.
pub trait Program {
    fn erase(&mut self) -> Result<(), Fault>;
    /// Pages of [`PAGE`] bytes, in order.
    fn program(&mut self, at: u32, data: &[u8; PAGE]) -> Result<(), Fault>;
    fn read(&self, at: u32, out: &mut [u8]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Mark {
    BackedUp = 0,
    Installed = 1,
    Works = 2,
    /// Given up, or never usable.
    Dropped = 3,
    /// This one and the ones after it.
    Tried = 4,
}

const COUNT: usize = Mark::Tried as usize + ATTEMPTS as usize;

/// A waiting image and how far it has got.
#[derive(Clone, Copy, Debug)]
pub struct Marks {
    image: ImageHeader,
    done: [bool; COUNT],
}

impl Marks {
    /// `None` if no complete image has been left.
    pub fn read(flash: &mut impl Flash) -> Option<Self> {
        let mut h = [0; ImageHeader::SIZE + 4];
        flash.read(STAGE, &mut h).ok()?;
        let (header, crc) = h.split_at(ImageHeader::SIZE);
        if crc32(header).to_le_bytes() != *crc {
            return None;
        }
        let image = ImageHeader::read(&mut Reader::new(header)).filter(|i| i.len <= IMAGE_ROOM)?;
        let mut bytes = [0; COUNT * 4];
        flash.read(MARKS, &mut bytes).ok()?;
        let mut done = [false; COUNT];
        // Half a mark, from a power cut, counts as one.
        done.iter_mut().zip(bytes.chunks(4)).for_each(|(d, b)| *d = b != [0xFF; 4]);
        Some(Self { image, done })
    }

    fn has(&self, mark: Mark) -> bool {
        self.done[mark as usize]
    }
}

fn mark(flash: &mut impl Flash, number: u32) -> Result<(), Fault> {
    flash.program(MARKS + number * 4, &[0; 4])
}

fn program_crc(program: &impl Program, len: u32) -> u32 {
    let (mut crc, mut buf, mut done) = (!0, [0; PAGE], 0);
    while done < len {
        let buf = &mut buf[..(len - done).min(PAGE as u32) as usize];
        program.read(done, buf);
        crc = crc32_update(crc, buf);
        done += buf.len() as u32;
    }
    !crc
}

fn copy(flash: &mut impl Flash, program: &mut impl Program, from: u32, len: u32, crc: u32) -> Result<(), Fault> {
    program.erase()?;
    let mut done = 0;
    while done < len {
        let mut page = [0xFF; PAGE];
        let n = (len - done).min(PAGE as u32) as usize;
        flash.read(from + done, &mut page[..n])?;
        program.program(done, &page)?;
        done += PAGE as u32;
    }
    if program_crc(program, len) == crc {
        Ok(())
    } else {
        Err(Fault)
    }
}

fn back_up(flash: &mut impl Flash, program: &impl Program) -> Result<(), Fault> {
    flash.erase(BACKUP)?;
    for at in (0..IMAGE_ROOM).step_by(PAGE) {
        if at % SECTOR == 0 {
            flash.erase(BACKUP_DATA + at)?;
        }
        let mut page = [0; PAGE];
        program.read(at, &mut page);
        if page != [0xFF; PAGE] {
            flash.program(BACKUP_DATA + at, &page)?;
        }
    }
    let crc = program_crc(program, IMAGE_ROOM);
    if !flash_crc(flash, !0, BACKUP_DATA, IMAGE_ROOM)? != crc {
        return Err(Fault);
    }
    let mut header = [0; 8];
    header[..4].copy_from_slice(&BACKUP_MAGIC);
    header[4..].copy_from_slice(&crc.to_le_bytes());
    flash.program(BACKUP, &header)
}

fn restore(flash: &mut impl Flash, program: &mut impl Program) -> Result<(), Fault> {
    let mut header = [0; 8];
    flash.read(BACKUP, &mut header)?;
    let crc = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    if header[..4] != BACKUP_MAGIC || !flash_crc(flash, !0, BACKUP_DATA, IMAGE_ROOM)? != crc {
        return Err(Fault);
    }
    copy(flash, program, BACKUP_DATA, IMAGE_ROOM, crc)
}

/// Bring the program memory into the state it should be started in. Call it on
/// every boot, before starting the firmware. An error means that the flash chip
/// or the program memory has a fault; the firmware may still be fine.
pub fn prepare(flash: &mut impl Flash, program: &mut impl Program) -> Result<(), Fault> {
    let Some(marks) = Marks::read(flash) else { return Ok(()) };
    if marks.has(Mark::Works) || marks.has(Mark::Dropped) {
        return Ok(());
    }
    if !marks.has(Mark::Installed) {
        if !marks.has(Mark::BackedUp) {
            // Nothing has been touched yet, so a damaged image is just ignored.
            if !flash_crc(flash, !0, IMAGE, marks.image.len)? != marks.image.crc {
                return mark(flash, Mark::Dropped as u32);
            }
            back_up(flash, program)?;
            mark(flash, Mark::BackedUp as u32)?;
        }
        let mut result = Err(Fault);
        for _ in 0..3 {
            result = copy(flash, program, IMAGE, marks.image.len, marks.image.crc);
            if result.is_ok() {
                break;
            }
        }
        if result.is_err() {
            restore(flash, program)?;
            return mark(flash, Mark::Dropped as u32);
        }
        mark(flash, Mark::Installed as u32)?;
    }
    let tried = &marks.done[Mark::Tried as usize..];
    match tried.iter().position(|t| !t) {
        Some(next) => mark(flash, Mark::Tried as u32 + next as u32),
        None => {
            restore(flash, program)?;
            mark(flash, Mark::Dropped as u32)
        }
    }
}

/// The firmware calls this once it has proved that it works. Without a new
/// image it does nothing.
pub fn confirm(flash: &mut impl Flash) -> Result<(), Fault> {
    match Marks::read(flash) {
        Some(m) if m.has(Mark::Installed) && !m.has(Mark::Works) => mark(flash, Mark::Works as u32),
        _ => Ok(()),
    }
}
