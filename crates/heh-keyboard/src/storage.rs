//! Settings and new firmware in a serial NOR flash such as the W25Q128.
//!
//! Settings have two slots that take turns, so the old ones stay intact until
//! the new ones are complete. Every record says what it is, which is why a
//! newer firmware with larger tables still reads them.

use crate::config::{record, PARTS};
use crate::install::{Marks, BACKUP_END, IMAGE, IMAGE_ROOM, STAGE};
use crate::update::{Stage, Update};
use crate::Keyboard;
use heh_protocol::update::{crc32, crc32_update};
use heh_protocol::{ImageHeader, Status, Wire, Writer};

pub const SECTOR: u32 = 4096;
pub const PAGE: usize = 256;
/// Space taken from the start of the chip.
pub const USED: u32 = BACKUP_END;

const SLOT: u32 = 0x1_0000;
const SLOTS: [u32; 2] = [0, SLOT];
const MAGIC: [u8; 4] = *b"HEHC";
/// Magic, number, length, CRC-32 of number, length and content.
const HEADER: usize = 16;
/// Kind, index, `u16` offset and length in front of every piece.
const PIECE: usize = 5;
const PIECE_MAX: usize = 240;

/// The chip did not do what it was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault;

pub trait Flash {
    fn read(&mut self, at: u32, out: &mut [u8]) -> Result<(), Fault>;
    /// Set [`SECTOR`] bytes to 0xFF.
    fn erase(&mut self, at: u32) -> Result<(), Fault>;
    /// Clear bits. Never crosses the end of a page.
    fn program(&mut self, at: u32, data: &[u8]) -> Result<(), Fault>;
}

/// Access to the keyboard while something else scans it. Keep it short: nothing
/// is scanned meanwhile.
pub trait Shared<const KEYS: usize, const GLOW: usize> {
    fn with<R>(&self, f: impl FnOnce(&mut Keyboard<KEYS, GLOW>) -> R) -> R;
}

impl<const KEYS: usize, const GLOW: usize> Shared<KEYS, GLOW> for core::cell::RefCell<Keyboard<KEYS, GLOW>> {
    fn with<R>(&self, f: impl FnOnce(&mut Keyboard<KEYS, GLOW>) -> R) -> R {
        f(&mut self.borrow_mut())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Idle,
    Waiting,
    Failed,
}

struct Slot {
    at: u32,
    number: u32,
    len: u32,
}

fn word(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// CRC-32 of part of the flash, continuing from `crc`.
pub(crate) fn flash_crc(flash: &mut impl Flash, mut crc: u32, at: u32, len: u32) -> Result<u32, Fault> {
    let mut buf = [0; PAGE];
    let mut done = 0;
    while done < len {
        let buf = &mut buf[..(len - done).min(PAGE as u32) as usize];
        flash.read(at + done, buf)?;
        crc = crc32_update(crc, buf);
        done += buf.len() as u32;
    }
    Ok(crc)
}

/// Both slots, the newest first, without damaged ones.
fn slots(flash: &mut impl Flash) -> [Option<Slot>; 2] {
    let mut found = SLOTS.map(|at| {
        let mut h = [0; HEADER];
        flash.read(at, &mut h).ok()?;
        let (number, len) = (word(&h[4..]), word(&h[8..]));
        if h[..4] != MAGIC || len > SLOT - HEADER as u32 {
            return None;
        }
        let crc = flash_crc(flash, crc32_update(!0, &h[4..12]), at + HEADER as u32, len).ok()?;
        (!crc == word(&h[12..])).then_some(Slot { at, number, len })
    });
    let newer = |a: &Slot, b: &Slot| (b.number.wrapping_sub(a.number) as i32) > 0;
    if match &found {
        [Some(a), Some(b)] => newer(a, b),
        [None, Some(_)] => true,
        _ => false,
    } {
        found.swap(0, 1);
    }
    found
}

/// Restore what was saved last and start the keyboard. Returns whether there
/// was anything.
pub fn load<const KEYS: usize, const GLOW: usize>(flash: &mut impl Flash, keyboard: &mut Keyboard<KEYS, GLOW>) -> bool {
    let [newest, _] = slots(flash);
    if let Some(slot) = &newest {
        let (mut at, end) = (slot.at + HEADER as u32, slot.at + HEADER as u32 + slot.len);
        while at + PIECE as u32 <= end {
            let (mut head, mut data) = ([0; PIECE], [0; PIECE_MAX]);
            if flash.read(at, &mut head).is_err() {
                break;
            }
            let len = head[4] as usize;
            at += PIECE as u32;
            if len > PIECE_MAX || at + len as u32 > end || flash.read(at, &mut data[..len]).is_err() {
                break;
            }
            // A piece that this firmware does not know, or that no longer fits,
            // keeps its default.
            let offset = u16::from_le_bytes([head[2], head[3]]) as usize;
            let _ = keyboard.config.write(head[0], head[1], offset, &data[..len]);
            at += len as u32;
        }
    }
    keyboard.start();
    newest.is_some()
}

/// Collects bytes into pages, erasing sectors ahead of itself.
struct Pages<'a, F> {
    flash: &'a mut F,
    at: u32,
    end: u32,
    erased: u32,
    buf: [u8; PAGE],
    n: usize,
    crc: u32,
}

impl<F: Flash> Pages<'_, F> {
    fn push(&mut self, mut data: &[u8]) -> Result<(), Fault> {
        self.crc = crc32_update(self.crc, data);
        while !data.is_empty() {
            let room = PAGE - self.at as usize % PAGE - self.n;
            let (now, later) = data.split_at(data.len().min(room));
            self.buf[self.n..self.n + now.len()].copy_from_slice(now);
            self.n += now.len();
            if now.len() == room {
                self.flush()?;
            }
            data = later;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Fault> {
        let next = self.at + self.n as u32;
        if next > self.end {
            return Err(Fault);
        }
        while self.erased < next {
            self.flash.erase(self.erased)?;
            self.erased += SECTOR;
        }
        if self.n > 0 {
            self.flash.program(self.at, &self.buf[..self.n])?;
        }
        (self.at, self.n) = (next, 0);
        Ok(())
    }
}

fn save<const KEYS: usize, const GLOW: usize>(
    flash: &mut impl Flash,
    keyboard: &impl Shared<KEYS, GLOW>,
) -> Result<(), Fault> {
    let [newest, _] = slots(flash);
    let (at, number) = newest.map_or((SLOTS[0], 1), |s| (SLOTS[(s.at == SLOTS[0]) as usize], s.number.wrapping_add(1)));
    let start = at + HEADER as u32;
    let mut pages = Pages { flash, at: start, end: at + SLOT, erased: at, buf: [0; PAGE], n: 0, crc: !0 };
    for part in PARTS {
        let whole = PIECE_MAX / record(part) * record(part);
        for index in 0..=255u8 {
            let mut offset = 0;
            loop {
                let mut piece = [0; PIECE + PIECE_MAX];
                let data = &mut piece[PIECE..PIECE + whole];
                let Ok(n) = keyboard.with(|k| k.saved.read(part, index, offset, data)) else { break };
                // An own effect that is gone has to be saved as well: length 0.
                if n > 0 || offset == 0 {
                    let [lo, hi] = (offset as u16).to_le_bytes();
                    piece[..PIECE].copy_from_slice(&[part, index, lo, hi, n as u8]);
                    pages.push(&piece[..PIECE + n])?;
                }
                offset += n;
                if n < whole {
                    break;
                }
            }
        }
    }
    pages.flush()?;
    let (len, written) = (pages.at - start, pages.crc);
    if flash_crc(flash, !0, start, len)? != written {
        return Err(Fault);
    }
    let mut header = [0; HEADER];
    header[..4].copy_from_slice(&MAGIC);
    header[4..8].copy_from_slice(&number.to_le_bytes());
    header[8..12].copy_from_slice(&len.to_le_bytes());
    let crc = !flash_crc(flash, crc32_update(!0, &header[4..12]), start, len)?;
    header[12..].copy_from_slice(&crc.to_le_bytes());
    // Only this makes the slot valid.
    flash.program(at, &header)?;
    match slots(flash) {
        [Some(s), _] if s.number == number => Ok(()),
        _ => Err(Fault),
    }
}

/// Read the image back and leave it for the boot loader.
fn stage(flash: &mut impl Flash, image: &ImageHeader) -> Result<(), Status> {
    let crc = flash_crc(flash, !0, IMAGE, image.len).map_err(|_| Status::FlashError)?;
    if !crc != image.crc {
        return Err(Status::BadCrc);
    }
    let mut header = [0; ImageHeader::SIZE + 4];
    image.write(&mut Writer::new(&mut header[..ImageHeader::SIZE]));
    let crc = crc32(&header[..ImageHeader::SIZE]);
    header[ImageHeader::SIZE..].copy_from_slice(&crc.to_le_bytes());
    flash.program(STAGE, &header).map_err(|_| Status::FlashError)?;
    Marks::read(flash).map(drop).ok_or(Status::FlashError)
}

/// Do whatever is waiting for the flash. Call it over and over at the lowest
/// priority; it blocks while the chip is busy. Returns whether there was work.
pub fn work<const KEYS: usize, const GLOW: usize>(flash: &mut impl Flash, keyboard: &impl Shared<KEYS, GLOW>) -> bool {
    if keyboard.with(|k| k.save_job == Job::Waiting) {
        let result = save(flash, keyboard);
        keyboard.with(|k| k.save_job = if result.is_ok() { Job::Idle } else { Job::Failed });
        return true;
    }
    receive(flash, |f| keyboard.with(|k| f(&mut k.update)))
}

/// The part of [`work`] that takes care of new firmware.
pub(crate) fn receive(flash: &mut impl Flash, with: impl Fn(&mut dyn FnMut(&mut Update))) -> bool {
    let mut page = [0; PAGE];
    let (mut number, mut at, mut n, mut image) = (0, 0, 0, None);
    with(&mut |u| {
        image = u.receiver().filter(|_| u.to_check()).map(|r| *r.image());
        (number, at, n) = (u.number, u.stored, u.next(&mut page));
    });
    let finish = |stage: Option<Stage>| {
        with(&mut |u| {
            // Unless another transfer has begun meanwhile.
            if u.number == number {
                match stage {
                    None => u.stored += n as u32,
                    Some(stage) => u.stage = stage,
                }
            }
        })
    };
    if n > 0 {
        let mut store = || {
            if at + n as u32 > IMAGE_ROOM {
                return Err(Fault);
            }
            if at == 0 {
                // Whatever was waiting there is no longer complete.
                flash.erase(STAGE)?;
            }
            if at % SECTOR == 0 {
                flash.erase(IMAGE + at)?;
            }
            flash.program(IMAGE + at, &page[..n])
        };
        let result = store();
        finish(result.err().map(|_| Stage::Failed(Status::FlashError)));
        return true;
    }
    if let Some(image) = image {
        finish(Some(match stage(flash, &image) {
            Ok(()) => Stage::Ready,
            Err(why) => Stage::Failed(why),
        }));
        return true;
    }
    false
}
