//! Host side of the protocol: one request in flight, sequence numbers, retries,
//! chunked tables and end-to-end checks. Works over any [`Transport`].

mod render;
mod turns;

pub use render::{Presses, Renderer};
pub use turns::Turns;

use heh_protocol::{update::CHUNK, *};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No answer in time.
    Timeout,
    /// The device is gone.
    Disconnected(String),
    /// The device refused the request.
    Refused(Command, Status),
    /// The answer made no sense.
    BadReply(Command),
    /// Data read back differs from what was written.
    Verify,
    /// The firmware speaks a different protocol version.
    Version(u16),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Timeout => write!(f, "The keyboard did not answer. Unplug it, plug it back in and reconnect."),
            Error::Disconnected(why) => write!(f, "The keyboard was disconnected. {why}"),
            Error::Refused(c, s) => write!(f, "The keyboard refused the change ({c:?}: {s:?})."),
            Error::BadReply(c) => write!(f, "The keyboard sent an answer that makes no sense ({c:?})."),
            Error::Verify => write!(f, "The keyboard stored something else than what was sent. Try again."),
            Error::Version(v) => write!(
                f,
                "This firmware uses protocol {v}, this page needs {PROTOCOL_VERSION}. Update the firmware or this page."
            ),
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

#[allow(async_fn_in_trait)]
pub trait Transport {
    /// Send a request and wait for the reply carrying the same sequence number.
    async fn transact(&self, request: &Packet) -> Result<Packet>;
    /// Wait about 20 ms.
    async fn pause(&self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub choices: Vec<String>,
}

/// Owned form of [`Descriptor`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Board {
    pub name: String,
    pub vendor: String,
    pub shapes: Vec<KeyShape>,
    pub underglow: Vec<(u16, u16)>,
    pub groups: Vec<Group>,
}

impl Board {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let r = &mut Reader::new(bytes);
        if r.u8()? != Descriptor::VERSION {
            return None;
        }
        let (name, vendor) = (r.str()?.to_owned(), r.str()?.to_owned());
        let shapes = (0..r.u8()?).map(|_| KeyShape::read(r)).collect::<Option<_>>()?;
        let underglow = (0..r.u8()?).map(|_| Some((r.u16()?, r.u16()?))).collect::<Option<_>>()?;
        let groups = (0..r.u8()?)
            .map(|_| {
                let name = r.str()?.to_owned();
                let choices = (0..r.u8()?).map(|_| r.str().map(str::to_owned)).collect::<Option<_>>()?;
                Some(Group { name, choices })
            })
            .collect::<Option<_>>()?;
        Some(Self { name, vendor, shapes, underglow, groups })
    }

    pub fn visible<'a>(&'a self, layout: &'a [u8]) -> impl Iterator<Item = &'a KeyShape> {
        self.shapes.iter().filter(move |s| s.visible(layout))
    }

    /// Width and height in 1/16 key units.
    pub fn size(&self) -> (u16, u16) {
        self.shapes.iter().fold((16, 16), |(w, h), s| (w.max(s.x + s.w as u16), h.max(s.y + s.h as u16)))
    }
}

/// Settings that belong to one profile.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Profile {
    pub keymap: Vec<Vec<u16>>,
    pub actuation: Vec<Actuation>,
    pub advanced: Vec<AdvancedKey>,
    pub macros: Vec<Vec<MacroStep>>,
    /// What each key does on the controller, and how that behaves. Empty on a
    /// keyboard without `Features::CONTROLLER`, and left alone when writing.
    pub pad: Vec<PadInput>,
    pub pad_options: Option<PadOptions>,
}

struct Code(u16);
impl Wire for Code {
    const SIZE: usize = 2;
    fn write(&self, w: &mut Writer) {
        w.u16(self.0);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        r.u16().map(Code)
    }
}

fn encode<T: Wire>(items: &[T]) -> Vec<u8> {
    let mut buf = vec![0; items.len() * T::SIZE];
    let mut w = Writer::new(&mut buf);
    items.iter().for_each(|i| i.write(&mut w));
    buf
}

fn decode<T: Wire>(bytes: &[u8]) -> Option<Vec<T>> {
    let r = &mut Reader::new(bytes);
    (0..bytes.len() / T::SIZE).map(|_| T::read(r)).collect()
}

const ATTEMPTS: usize = 3;
/// How often to ask again while the keyboard is busy with its flash. Together
/// with the pauses this is about ten seconds, far more than any chip needs.
const PATIENCE: usize = 500;

pub struct Client<T> {
    transport: T,
    /// One request at a time.
    turns: Turns,
    /// The last sequence number.
    seq: std::cell::Cell<u8>,
    dirty: std::cell::Cell<bool>,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T) -> Self {
        Self { transport, turns: Turns::default(), seq: 0.into(), dirty: false.into() }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Whether the keyboard holds changes that are not in flash yet, as of the last reply.
    pub fn dirty(&self) -> bool {
        self.dirty.get()
    }

    /// Every request sets absolute state, so repeating one after a lost reply is harmless.
    async fn call(&self, command: Command, payload: &[u8]) -> Result<Packet> {
        let _turn = self.turns.take().await;
        let mut last = Error::Timeout;
        let (mut attempts, mut waits) = (0, 0);
        while attempts < ATTEMPTS && waits < PATIENCE {
            let seq = self.seq.get().wrapping_add(1);
            self.seq.set(seq);
            let request = Packet::request(command, seq, payload);
            match self.transport.transact(&request).await {
                Ok(reply) => match reply.status() {
                    Ok(Status::Ok) if reply.command() == command as u8 => {
                        self.dirty.set(reply.dirty());
                        return Ok(reply);
                    }
                    Ok(Status::Busy) => {
                        last = Error::Refused(command, Status::Busy);
                        waits += 1;
                        self.transport.pause().await;
                        continue;
                    }
                    Ok(Status::BadCrc) => last = Error::Refused(command, Status::BadCrc),
                    Ok(Status::Ok) | Err(_) => last = Error::BadReply(command),
                    Ok(s) => return Err(Error::Refused(command, s)),
                },
                Err(Error::Timeout) => last = Error::Timeout,
                Err(e) => return Err(e),
            }
            attempts += 1;
        }
        Err(last)
    }

    async fn get<R: Wire>(&self, command: Command, payload: &[u8]) -> Result<R> {
        let reply = self.call(command, payload).await?;
        R::read(&mut Reader::new(reply.payload())).ok_or(Error::BadReply(command))
    }

    async fn set<V: Wire>(&self, command: Command, prefix: &[u8], value: &V) -> Result<()> {
        let mut payload = prefix.to_vec();
        payload.extend(encode(std::slice::from_ref(value)));
        self.call(command, &payload).await.map(drop)
    }

    pub async fn hello(&self) -> Result<Hello> {
        let hello: Hello = self.get(Command::Hello, &[]).await?;
        if hello.protocol != PROTOCOL_VERSION {
            return Err(Error::Version(hello.protocol));
        }
        Ok(hello)
    }

    pub async fn capabilities(&self) -> Result<Capabilities> {
        self.get(Command::Capabilities, &[]).await
    }

    /// Read exactly `len` bytes.
    pub async fn read_blob(&self, blob: Blob, index: u8, len: usize) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(len);
        while data.len() < len {
            let [lo, hi] = (data.len() as u16).to_le_bytes();
            let want = (len - data.len()).min(MAX_READ) as u8;
            let reply = self.call(Command::ReadBlob, &[blob as u8, index, lo, hi, want]).await?;
            if reply.payload().is_empty() || reply.payload().len() > want as usize {
                return Err(Error::BadReply(Command::ReadBlob));
            }
            data.extend_from_slice(reply.payload());
        }
        Ok(data)
    }

    async fn write_blob(&self, blob: Blob, index: u8, offset: usize, data: &[u8], record: usize) -> Result<()> {
        // Never split a record across packets, so the firmware sees whole ones.
        let step = if record <= MAX_WRITE { MAX_WRITE / record * record } else { MAX_WRITE };
        for (i, chunk) in data.chunks(step).enumerate() {
            let [lo, hi] = ((offset + i * step) as u16).to_le_bytes();
            let mut payload = vec![blob as u8, index, lo, hi];
            payload.extend_from_slice(chunk);
            self.call(Command::WriteBlob, &payload).await?;
        }
        Ok(())
    }

    async fn read_table<R: Wire>(&self, blob: Blob, index: u8, count: usize) -> Result<Vec<R>> {
        let bytes = self.read_blob(blob, index, count * R::SIZE).await?;
        decode(&bytes).ok_or(Error::BadReply(Command::ReadBlob))
    }

    async fn write_table<R: Wire>(&self, blob: Blob, index: u8, first: usize, items: &[R]) -> Result<()> {
        self.write_blob(blob, index, first * R::SIZE, &encode(items), R::SIZE).await
    }

    /// Write a whole table and compare checksums.
    async fn replace_table<R: Wire>(&self, blob: Blob, index: u8, items: &[R]) -> Result<()> {
        let bytes = encode(items);
        self.write_blob(blob, index, 0, &bytes, R::SIZE).await?;
        self.verify(blob, index, &bytes).await
    }

    async fn verify(&self, blob: Blob, index: u8, expected: &[u8]) -> Result<()> {
        let [lo, hi] = (expected.len() as u16).to_le_bytes();
        let reply = self.call(Command::BlobCrc, &[blob as u8, index, lo, hi]).await?;
        if reply.payload() == crc16(expected).to_le_bytes() {
            Ok(())
        } else {
            Err(Error::Verify)
        }
    }

    pub async fn board(&self, caps: &Capabilities) -> Result<Board> {
        let bytes = self.read_blob(Blob::Descriptor, 0, caps.descriptor_len as usize).await?;
        let board = Board::parse(&bytes).ok_or(Error::BadReply(Command::ReadBlob))?;
        let sane = board.shapes.iter().all(|s| s.key < caps.keys && s.w > 0 && s.h > 0);
        if sane {
            Ok(board)
        } else {
            Err(Error::BadReply(Command::ReadBlob))
        }
    }

    pub async fn profile(&self, caps: &Capabilities, p: u8) -> Result<Profile> {
        let keys = caps.keys as usize;
        let mut keymap = Vec::new();
        for layer in 0..caps.layers {
            let codes: Vec<Code> = self.read_table(Blob::Keymap, p << 4 | layer, keys).await?;
            keymap.push(codes.into_iter().map(|c| c.0).collect());
        }
        let mut macros = Vec::new();
        for m in 0..caps.macros {
            macros.push(self.read_table(Blob::Macro, p << 4 | m, MACRO_STEPS).await?);
        }
        let (mut pad, mut pad_options) = (Vec::new(), None);
        if caps.features.has(Features::CONTROLLER) {
            pad = self.read_table(Blob::Pad, p, keys).await?;
            pad_options = self.read_table(Blob::PadOptions, p, 1).await?.pop();
        }
        Ok(Profile {
            pad,
            pad_options,
            keymap,
            macros,
            actuation: self.read_table(Blob::Actuation, p, keys).await?,
            advanced: self.read_table(Blob::Advanced, p, caps.advanced_slots as usize).await?,
        })
    }

    /// Replace a whole profile (import), verifying every table.
    pub async fn write_profile(&self, p: u8, profile: &Profile) -> Result<()> {
        for (l, codes) in profile.keymap.iter().enumerate() {
            let codes: Vec<Code> = codes.iter().map(|c| Code(*c)).collect();
            self.replace_table(Blob::Keymap, p << 4 | l as u8, &codes).await?;
        }
        for (m, steps) in profile.macros.iter().enumerate() {
            self.replace_table(Blob::Macro, p << 4 | m as u8, steps).await?;
        }
        self.replace_table(Blob::Actuation, p, &profile.actuation).await?;
        self.replace_table(Blob::Advanced, p, &profile.advanced).await?;
        if let Some(options) = profile.pad_options {
            self.replace_table(Blob::Pad, p, &profile.pad).await?;
            self.set_pad_options(p, options).await?;
        }
        Ok(())
    }

    pub async fn set_pad(&self, profile: u8, key: u8, input: PadInput) -> Result<()> {
        self.write_table(Blob::Pad, profile, key as usize, &[input]).await
    }
    pub async fn set_pad_options(&self, profile: u8, options: PadOptions) -> Result<()> {
        self.write_table(Blob::PadOptions, profile, 0, &[options]).await
    }
    pub async fn indicators(&self) -> Result<Vec<Indicator>> {
        self.read_table(Blob::Indicators, 0, IndicatorKind::ALL.len()).await
    }
    pub async fn set_indicator(&self, kind: IndicatorKind, value: Indicator) -> Result<()> {
        self.write_table(Blob::Indicators, 0, kind as usize, &[value]).await
    }

    pub async fn set_keycode(&self, profile: u8, layer: u8, key: u8, code: u16) -> Result<()> {
        self.write_table(Blob::Keymap, profile << 4 | layer, key as usize, &[Code(code)]).await
    }

    /// Write the given keys, merging neighbours into as few packets as possible.
    pub async fn set_actuation(&self, profile: u8, table: &[Actuation], keys: &[u8]) -> Result<()> {
        for (first, last) in runs(keys) {
            let Some(items) = table.get(first as usize..=last as usize) else { continue };
            self.write_table(Blob::Actuation, profile, first as usize, items).await?;
        }
        Ok(())
    }

    pub async fn set_advanced(&self, profile: u8, slot: u8, value: AdvancedKey) -> Result<()> {
        self.write_table(Blob::Advanced, profile, slot as usize, &[value]).await
    }

    pub async fn set_macro(&self, profile: u8, n: u8, steps: &[MacroStep]) -> Result<()> {
        self.replace_table(Blob::Macro, profile << 4 | n, steps).await
    }

    pub async fn calibration(&self, caps: &Capabilities) -> Result<Vec<Calibration>> {
        self.read_table(Blob::Calibration, 0, caps.keys as usize).await
    }

    pub async fn set_calibration(&self, table: &[Calibration]) -> Result<()> {
        self.replace_table(Blob::Calibration, 0, table).await
    }

    pub async fn curve(&self, slot: u8) -> Result<Curve> {
        let bytes = self.read_blob(Blob::Curve, slot, Curve::SIZE).await?;
        Curve::read(&mut Reader::new(&bytes)).ok_or(Error::BadReply(Command::ReadBlob))
    }

    pub async fn set_curve(&self, slot: u8, curve: &Curve) -> Result<()> {
        self.replace_table(Blob::Curve, slot, std::slice::from_ref(curve)).await
    }

    pub async fn settings(&self) -> Result<Settings> {
        self.get(Command::GetSettings, &[]).await
    }

    pub async fn set_settings(&self, s: &Settings) -> Result<()> {
        self.set(Command::SetSettings, &[], s).await
    }

    pub async fn lighting(&self, zone: Zone) -> Result<Lighting> {
        self.get(Command::GetLighting, &[zone as u8]).await
    }

    pub async fn set_lighting(&self, zone: Zone, l: &Lighting) -> Result<()> {
        self.set(Command::SetLighting, &[zone as u8], l).await
    }

    /// Read a stored lighting program. Its length is found by reading to the end.
    pub async fn fx(&self, slot: u8, max: usize) -> Result<Vec<u8>> {
        let mut code: Vec<u8> = Vec::new();
        while code.len() < max {
            let [lo, hi] = (code.len() as u16).to_le_bytes();
            let reply = self.call(Command::ReadBlob, &[Blob::Fx as u8, slot, lo, hi, MAX_READ as u8]).await?;
            code.extend_from_slice(reply.payload());
            if reply.payload().len() < MAX_READ {
                break;
            }
        }
        Ok(code)
    }

    pub async fn upload_fx(&self, slot: u8, code: &[u8]) -> Result<()> {
        self.write_blob(Blob::Fx, slot, 0, code, 1).await?;
        let (len, crc) = ((code.len() as u16).to_le_bytes(), crc16(code).to_le_bytes());
        self.call(Command::FxCommit, &[slot, len[0], len[1], crc[0], crc[1]]).await.map(drop)
    }

    pub async fn paint(&self, zone: Zone, leds: u8) -> Result<Vec<[u8; 3]>> {
        let bytes = self.read_blob(Blob::Paint, zone as u8, leds as usize * 3).await?;
        Ok(bytes.chunks(3).map(|c| [c[0], c[1], c[2]]).collect())
    }

    /// Store the colours of the given LEDs (sorted) out of a whole table.
    pub async fn set_paint(&self, zone: Zone, table: &[[u8; 3]], leds: &[u8]) -> Result<()> {
        for (first, last) in runs(leds) {
            let Some(part) = table.get(first as usize..=last as usize) else { continue };
            self.write_blob(Blob::Paint, zone as u8, first as usize * 3, part.as_flattened(), 3).await?;
        }
        Ok(())
    }

    pub async fn names(&self, caps: &Capabilities) -> Result<Vec<Name>> {
        self.read_table(Blob::Names, 0, caps.profiles as usize).await
    }

    pub async fn set_name(&self, profile: u8, name: Name) -> Result<()> {
        self.write_table(Blob::Names, 0, profile as usize, &[name]).await
    }

    /// Send new firmware. `progress` is called with the bytes sent so far. The
    /// keyboard checks everything and restarts once this returns.
    pub async fn install(&self, header: &ImageHeader, image: &[u8], mut progress: impl FnMut(usize)) -> Result<()> {
        self.set(Command::UpdateBegin, &[], header).await?;
        for (i, chunk) in image.chunks(CHUNK).enumerate() {
            let mut payload = ((i * CHUNK) as u32).to_le_bytes().to_vec();
            payload.extend_from_slice(chunk);
            self.call(Command::UpdateWrite, &payload).await?;
            progress(i * CHUNK + chunk.len());
        }
        self.call(Command::UpdateFinish, &CONFIRM).await.map(drop)
    }

    pub async fn layout(&self) -> Result<Vec<u8>> {
        Ok(self.call(Command::GetLayout, &[]).await?.payload().to_vec())
    }

    pub async fn set_layout(&self, group: u8, choice: u8) -> Result<()> {
        self.call(Command::SetLayout, &[group, choice]).await.map(drop)
    }

    pub async fn start_calibration(&self, phase: CalibrationPhase) -> Result<()> {
        self.call(Command::CalibrationStart, &[phase as u8]).await.map(drop)
    }

    pub async fn calibration_status(&self) -> Result<CalibrationStatus> {
        self.get(Command::CalibrationStatus, &[]).await
    }

    pub async fn analog(&self, keys: u8) -> Result<Vec<Analog>> {
        let mut all: Vec<Analog> = Vec::with_capacity(keys as usize);
        while all.len() < keys as usize {
            let reply = self.call(Command::Analog, &[all.len() as u8]).await?;
            let part: Vec<Analog> = decode(reply.payload()).ok_or(Error::BadReply(Command::Analog))?;
            if part.is_empty() {
                return Err(Error::BadReply(Command::Analog));
            }
            all.extend(part);
        }
        all.truncate(keys as usize);
        Ok(all)
    }

    pub async fn stream(&self, on: bool) -> Result<()> {
        self.call(if on { Command::StreamBegin } else { Command::StreamEnd }, &[]).await.map(drop)
    }

    /// Send a frame, skipping parts equal to `previous`.
    pub async fn stream_frame(&self, zone: Zone, frame: &[[u8; 3]], previous: &[[u8; 3]]) -> Result<()> {
        const LEDS: usize = (MAX_PAYLOAD - 2) / 3;
        for (i, part) in frame.chunks(LEDS).enumerate() {
            let first = i * LEDS;
            if previous.get(first..first + part.len()) == Some(part) {
                continue;
            }
            let mut payload = vec![zone as u8, first as u8];
            payload.extend(part.iter().flatten());
            self.call(Command::StreamFrame, &payload).await?;
        }
        Ok(())
    }

    pub async fn save(&self) -> Result<()> {
        self.call(Command::Save, &[]).await.map(drop)
    }
    pub async fn revert(&self) -> Result<()> {
        self.call(Command::Revert, &[]).await.map(drop)
    }
    pub async fn factory_reset(&self) -> Result<()> {
        self.call(Command::FactoryReset, &CONFIRM).await.map(drop)
    }
    pub async fn reboot(&self) -> Result<()> {
        self.call(Command::Reboot, &[]).await.map(drop)
    }
    pub async fn bootloader(&self) -> Result<()> {
        self.call(Command::Bootloader, &CONFIRM).await.map(drop)
    }
}

/// Inclusive runs of consecutive numbers in a sorted list.
fn runs(keys: &[u8]) -> Vec<(u8, u8)> {
    let mut out: Vec<(u8, u8)> = Vec::new();
    for &k in keys {
        match out.last_mut() {
            Some((_, last)) if *last as u16 + 1 == k as u16 => *last = k,
            _ => out.push((k, k)),
        }
    }
    out
}
