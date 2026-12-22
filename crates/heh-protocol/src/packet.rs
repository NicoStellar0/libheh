//! 64-byte packet framing.
//!
//! ```text
//! byte 0      command
//! byte 1      sequence number, echoed in the reply
//! byte 2      request: 0 / reply: status, bit 7 = unsaved changes in RAM
//! byte 3      payload length (0..=59)
//! byte 4..63  payload
//! byte 63     CRC-8 (poly 0x07, init 0x00) of bytes 0..63
//! ```

pub const PACKET: usize = 64;
pub const HEADER: usize = 4;
pub const MAX_PAYLOAD: usize = PACKET - HEADER - 1;
/// `ReadBlob` reply data / `WriteBlob` request data after its 4-byte header.
pub const MAX_READ: usize = MAX_PAYLOAD;
pub const MAX_WRITE: usize = MAX_PAYLOAD - 4;

const DIRTY: u8 = 0x80;

macro_rules! wire_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident = $n:expr),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum $name { $($(#[$vm])* $v = $n),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),+];
            pub fn from_u8(v: u8) -> Option<Self> {
                match v { $($n => Some($name::$v),)+ _ => None }
            }
        }
    };
}
pub(crate) use wire_enum;

wire_enum!(Command {
    Hello = 0x01,
    Capabilities = 0x02,
    ReadBlob = 0x03,
    WriteBlob = 0x04,
    BlobCrc = 0x05,
    GetSettings = 0x06,
    SetSettings = 0x07,
    GetLighting = 0x08,
    SetLighting = 0x09,
    GetLayout = 0x0A,
    SetLayout = 0x0B,
    /// Commit RAM to flash.
    Save = 0x10,
    /// Drop unsaved changes and reload from flash.
    Revert = 0x11,
    FactoryReset = 0x12,
    Reboot = 0x13,
    Bootloader = 0x14,
    CalibrationStart = 0x20,
    CalibrationStatus = 0x21,
    Analog = 0x22,
    StreamBegin = 0x30,
    StreamFrame = 0x31,
    StreamEnd = 0x32,
    FxCommit = 0x33,
    /// Announce new firmware, see [`crate::update`].
    UpdateBegin = 0x40,
    UpdateWrite = 0x41,
    /// Check the whole image and restart with it.
    UpdateFinish = 0x42,
});

wire_enum!(Status {
    Ok = 0,
    UnknownCommand = 1,
    BadLength = 2,
    BadCrc = 3,
    OutOfRange = 4,
    Unsupported = 5,
    Invalid = 6,
    Busy = 7,
    FlashError = 8,
});

wire_enum!(
/// Byte regions reachable through `ReadBlob` / `WriteBlob`.
Blob {
    /// Read only. See [`crate::types::Descriptor`].
    Descriptor = 0,
    /// `index = profile << 4 | layer`, one `u16` keycode per key.
    Keymap = 1,
    /// `index = profile`, one `Actuation` per key.
    Actuation = 2,
    /// `index = profile`, one `AdvancedKey` per slot.
    Advanced = 3,
    /// `index = profile << 4 | macro`.
    Macro = 4,
    /// One `Calibration` per key.
    Calibration = 5,
    /// `index = curve slot`.
    Curve = 6,
    /// `index = slot`. Inactive until `FxCommit` succeeds.
    Fx = 7,
    /// `index = zone`, three bytes (red, green, blue) per LED.
    Paint = 8,
    /// One `Name` per profile.
    Names = 9,
    /// `index = profile`, one [`crate::PadInput`] per key.
    Pad = 10,
    /// `index = profile`, one [`crate::PadOptions`].
    PadOptions = 11,
    /// One [`crate::Indicator`] per [`crate::IndicatorKind`].
    Indicators = 12,
});

/// Required payload for `FactoryReset` and `Bootloader`, so that a corrupted or
/// stray packet can never trigger them.
pub const CONFIRM: [u8; 4] = *b"SURE";

pub fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |mut crc, b| {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x07 } else { crc << 1 };
        }
        crc
    })
}

/// CRC-16/CCITT-FALSE, used to verify whole blobs after writing.
pub fn crc16(data: &[u8]) -> u16 {
    crc16_update(0xFFFF, data)
}

pub fn crc16_update(crc: u16, data: &[u8]) -> u16 {
    data.iter().fold(crc, |mut crc, b| {
        crc ^= (*b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
        crc
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    Length,
    Crc,
    Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet(pub [u8; PACKET]);

impl Packet {
    /// Panics in debug builds if `payload` exceeds [`MAX_PAYLOAD`]; truncates otherwise.
    pub fn new(command: u8, seq: u8, status: u8, payload: &[u8]) -> Self {
        debug_assert!(payload.len() <= MAX_PAYLOAD);
        let n = payload.len().min(MAX_PAYLOAD);
        let mut b = [0u8; PACKET];
        b[0] = command;
        b[1] = seq;
        b[2] = status;
        b[3] = n as u8;
        b[HEADER..HEADER + n].copy_from_slice(&payload[..n]);
        b[PACKET - 1] = crc8(&b[..PACKET - 1]);
        Self(b)
    }
    pub fn request(command: Command, seq: u8, payload: &[u8]) -> Self {
        Self::new(command as u8, seq, 0, payload)
    }
    pub fn reply(command: u8, seq: u8, status: Status, dirty: bool, payload: &[u8]) -> Self {
        Self::new(command, seq, status as u8 | if dirty { DIRTY } else { 0 }, payload)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, FrameError> {
        let b: [u8; PACKET] = bytes.try_into().map_err(|_| FrameError::Length)?;
        if crc8(&b[..PACKET - 1]) != b[PACKET - 1] {
            return Err(FrameError::Crc);
        }
        if b[3] as usize > MAX_PAYLOAD {
            return Err(FrameError::Length);
        }
        Ok(Self(b))
    }
    pub fn command(&self) -> u8 {
        self.0[0]
    }
    pub fn seq(&self) -> u8 {
        self.0[1]
    }
    pub fn status(&self) -> Result<Status, FrameError> {
        Status::from_u8(self.0[2] & !DIRTY).ok_or(FrameError::Status)
    }
    pub fn dirty(&self) -> bool {
        self.0[2] & DIRTY != 0
    }
    pub fn payload(&self) -> &[u8] {
        &self.0[HEADER..HEADER + (self.0[3] as usize).min(MAX_PAYLOAD)]
    }
}
