//! Firmware updates over the configuration interface.
//!
//! The running firmware stores the new image somewhere spare (a second half of
//! flash, an external chip), checks it, and restarts. A small boot loader then
//! copies it into place. A small boot loader can also receive the image itself
//! with the same commands. Either way a broken transfer changes nothing.
//!
//! An image file is an [`ImageHeader`] followed by the binary.

use crate::packet::{Status, MAX_PAYLOAD};
use crate::types::Name;
use crate::wire::{Reader, Wire, Writer};

/// Image bytes per `UpdateWrite`.
pub const CHUNK: usize = MAX_PAYLOAD - 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageHeader {
    /// Must equal the name in the board's descriptor (first 20 bytes).
    pub board: Name,
    pub version: [u8; 3],
    pub len: u32,
    /// CRC-32 (as in zip) of the image.
    pub crc: u32,
}

impl ImageHeader {
    const MAGIC: [u8; 4] = *b"HEHF";
}

impl Wire for ImageHeader {
    const SIZE: usize = 4 + Name::SIZE + 4 + 4 + 4;
    fn write(&self, w: &mut Writer) {
        w.bytes(&Self::MAGIC);
        self.board.write(w);
        w.bytes(&self.version);
        w.u8(0);
        w.u32(self.len);
        w.u32(self.crc);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        if r.bytes(4)? != Self::MAGIC {
            return None;
        }
        let board = Name::read(r)?;
        let version = r.bytes(3)?.try_into().ok()?;
        r.u8()?;
        Some(Self { board, version, len: r.u32()?, crc: r.u32()? })
    }
}

/// Start with `!0` and invert the result.
pub fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    data.iter().fold(crc, |mut crc, b| {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { 0xEDB8_8320 } else { 0 };
        }
        crc
    })
}

pub fn crc32(data: &[u8]) -> u32 {
    !crc32_update(!0, data)
}

/// Keeps track of a transfer. The firmware only writes what it is told to.
#[derive(Clone, Copy, Debug)]
pub struct Receiver {
    image: ImageHeader,
    received: u32,
    crc: u32,
}

impl Receiver {
    /// `board` is the name in the descriptor, `room` the space for an image.
    pub fn new(image: ImageHeader, board: &str, room: u32) -> Result<Self, Status> {
        if image.board != Name::new(board) || image.len == 0 {
            return Err(Status::Invalid);
        }
        if image.len > room {
            return Err(Status::OutOfRange);
        }
        Ok(Self { image, received: 0, crc: !0 })
    }

    pub fn image(&self) -> &ImageHeader {
        &self.image
    }

    /// Returns whether `data` has to be written at `offset`. Chunks arrive in
    /// order; one that is repeated because a reply got lost is `Ok(false)`.
    /// Call [`Self::written`] after storing it.
    pub fn accept(&self, offset: u32, data: &[u8]) -> Result<bool, Status> {
        let end = offset.checked_add(data.len() as u32).ok_or(Status::OutOfRange)?;
        if data.is_empty() || end > self.image.len {
            return Err(Status::OutOfRange);
        }
        if end <= self.received {
            return Ok(false);
        }
        if offset == self.received {
            Ok(true)
        } else {
            Err(Status::Invalid)
        }
    }

    pub fn written(&mut self, data: &[u8]) {
        self.crc = crc32_update(self.crc, data);
        self.received += data.len() as u32;
    }

    /// Whether everything has arrived undamaged. Read the image back from flash
    /// and compare [`ImageHeader::crc`] as well before restarting.
    pub fn complete(&self) -> Result<(), Status> {
        if self.received != self.image.len {
            Err(Status::Invalid)
        } else if !self.crc != self.image.crc {
            Err(Status::BadCrc)
        } else {
            Ok(())
        }
    }
}
