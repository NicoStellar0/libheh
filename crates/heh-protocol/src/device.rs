//! Firmware side: implement [`Device`], call [`handle`] for every report.

use crate::packet::*;
use crate::types::*;
use crate::update::ImageHeader;
use crate::wire::{Reader, Wire, Writer};

/// Work the firmware must do *after* the reply has been sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Reboot,
    Bootloader,
    /// Restart with the image that [`Device::update_finish`] has accepted.
    Install,
}

pub struct Reply {
    pub packet: Packet,
    pub action: Action,
}

type Res<T = ()> = Result<T, Status>;

/// Implementations must validate `index` and `offset` and return
/// [`Status::OutOfRange`]; ranges come straight from USB. Setters change RAM
/// only, flash is touched exclusively by [`Device::save`].
pub trait Device {
    fn hello(&self) -> Hello;
    fn capabilities(&self) -> Capabilities;
    fn settings(&self) -> Settings;
    fn set_settings(&mut self, s: Settings) -> Res;
    fn lighting(&self, zone: Zone) -> Res<Lighting>;
    fn set_lighting(&mut self, zone: Zone, l: Lighting) -> Res;
    /// Active choice of every layout group.
    fn layout(&self) -> [u8; MAX_LAYOUT_GROUPS];
    fn set_layout(&mut self, group: u8, choice: u8) -> Res;

    /// Fill `out` from `offset`, returning how many bytes were available.
    fn read_blob(&self, blob: Blob, index: u8, offset: usize, out: &mut [u8]) -> Res<usize>;
    /// All or nothing: reject the write if any byte is out of range or invalid.
    fn write_blob(&mut self, blob: Blob, index: u8, offset: usize, data: &[u8]) -> Res;
    /// Verify and activate the first `len` bytes of a lighting program.
    fn commit_fx(&mut self, slot: u8, len: u16, crc: u16) -> Res;

    fn start_calibration(&mut self, phase: CalibrationPhase) -> Res;
    fn calibration_status(&self) -> CalibrationStatus;
    fn analog(&self, key: u8) -> Option<Analog>;

    fn stream(&mut self, on: bool) -> Res;
    /// `rgb` is a multiple of three bytes long.
    fn stream_frame(&mut self, zone: Zone, first: u8, rgb: &[u8]) -> Res;

    /// The next three are only needed with [`Features::UPDATE`]. See
    /// [`crate::update`] for a [`Receiver`](crate::Receiver) that does the
    /// bookkeeping.
    fn update_begin(&mut self, _image: ImageHeader) -> Res {
        Err(Status::Unsupported)
    }
    fn update_write(&mut self, _offset: u32, _data: &[u8]) -> Res {
        Err(Status::Unsupported)
    }
    fn update_finish(&mut self) -> Res {
        Err(Status::Unsupported)
    }

    fn dirty(&self) -> bool;
    fn save(&mut self) -> Res;
    fn revert(&mut self) -> Res;
    fn factory_reset(&mut self) -> Res;
}

/// Answer one report. Never panics, whatever the host sends.
pub fn handle<D: Device>(dev: &mut D, report: &[u8]) -> Reply {
    let mut out = [0u8; MAX_PAYLOAD];
    let (cmd, seq) = (report.first().copied().unwrap_or(0), report.get(1).copied().unwrap_or(0));
    let mut action = Action::None;
    let result = match Packet::parse(report) {
        Err(FrameError::Crc) => Err(Status::BadCrc),
        Err(_) => Err(Status::BadLength),
        Ok(p) => dispatch(dev, &p, &mut out, &mut action),
    };
    let (status, len) = match result {
        Ok(n) => (Status::Ok, n),
        Err(s) => (s, 0),
    };
    Reply { packet: Packet::reply(cmd, seq, status, dev.dirty(), &out[..len]), action }
}

fn put<T: Wire>(v: &T, out: &mut [u8]) -> Res<usize> {
    let mut w = Writer::new(out);
    v.write(&mut w);
    w.finish().ok_or(Status::BadLength)
}

fn dispatch<D: Device>(dev: &mut D, p: &Packet, out: &mut [u8], action: &mut Action) -> Res<usize> {
    const SHORT: Status = Status::BadLength;
    let r = &mut Reader::new(p.payload());
    let command = Command::from_u8(p.command()).ok_or(Status::UnknownCommand)?;
    let zone = |v: u8| Zone::from_u8(v).ok_or(Status::OutOfRange);
    let blob = |v: u8| Blob::from_u8(v).ok_or(Status::OutOfRange);

    match command {
        Command::Hello => return put(&dev.hello(), out),
        Command::Capabilities => return put(&dev.capabilities(), out),
        Command::ReadBlob => {
            let (b, index, offset) = (blob(r.u8().ok_or(SHORT)?)?, r.u8().ok_or(SHORT)?, r.u16().ok_or(SHORT)?);
            let want = (r.u8().ok_or(SHORT)? as usize).min(out.len());
            return dev.read_blob(b, index, offset as usize, &mut out[..want]).map(|n| n.min(want));
        }
        Command::WriteBlob => {
            let (b, index, offset) = (blob(r.u8().ok_or(SHORT)?)?, r.u8().ok_or(SHORT)?, r.u16().ok_or(SHORT)?);
            let n = r.remaining();
            dev.write_blob(b, index, offset as usize, r.bytes(n).ok_or(SHORT)?)?;
        }
        Command::BlobCrc => {
            let (b, index) = (blob(r.u8().ok_or(SHORT)?)?, r.u8().ok_or(SHORT)?);
            let len = r.u16().ok_or(SHORT)? as usize;
            let (mut crc, mut done, mut buf) = (0xFFFF, 0, [0u8; 32]);
            while done < len {
                let want = (len - done).min(buf.len());
                let n = dev.read_blob(b, index, done, &mut buf[..want])?.min(want);
                if n == 0 {
                    return Err(Status::OutOfRange);
                }
                crc = crc16_update(crc, &buf[..n]);
                done += n;
            }
            out[..2].copy_from_slice(&crc.to_le_bytes());
            return Ok(2);
        }
        Command::GetSettings => return put(&dev.settings(), out),
        Command::SetSettings => dev.set_settings(Settings::read(r).ok_or(Status::Invalid)?)?,
        Command::GetLighting => return put(&dev.lighting(zone(r.u8().ok_or(SHORT)?)?)?, out),
        Command::SetLighting => {
            let z = zone(r.u8().ok_or(SHORT)?)?;
            dev.set_lighting(z, Lighting::read(r).ok_or(Status::Invalid)?)?;
        }
        Command::GetLayout => {
            let l = dev.layout();
            out[..l.len()].copy_from_slice(&l);
            return Ok(l.len());
        }
        Command::SetLayout => dev.set_layout(r.u8().ok_or(SHORT)?, r.u8().ok_or(SHORT)?)?,
        Command::Save => dev.save()?,
        Command::Revert => dev.revert()?,
        Command::FactoryReset => {
            confirmed(p)?;
            dev.factory_reset()?;
        }
        Command::Reboot => *action = Action::Reboot,
        Command::Bootloader => {
            confirmed(p)?;
            if !dev.capabilities().features.has(Features::BOOTLOADER) {
                return Err(Status::Unsupported);
            }
            *action = Action::Bootloader;
        }
        Command::CalibrationStart => {
            dev.start_calibration(CalibrationPhase::from_u8(r.u8().ok_or(SHORT)?).ok_or(Status::Invalid)?)?
        }
        Command::CalibrationStatus => return put(&dev.calibration_status(), out),
        Command::Analog => {
            let first = r.u8().ok_or(SHORT)?;
            let mut w = Writer::new(out);
            let mut n = 0;
            for i in 0..(MAX_PAYLOAD / Analog::SIZE) as u8 {
                let Some(a) = first.checked_add(i).and_then(|k| dev.analog(k)) else { break };
                a.write(&mut w);
                n += Analog::SIZE;
            }
            return Ok(n);
        }
        Command::StreamBegin => dev.stream(true)?,
        Command::StreamEnd => dev.stream(false)?,
        Command::StreamFrame => {
            let (z, first) = (zone(r.u8().ok_or(SHORT)?)?, r.u8().ok_or(SHORT)?);
            let n = r.remaining();
            if n % 3 != 0 {
                return Err(SHORT);
            }
            dev.stream_frame(z, first, r.bytes(n).ok_or(SHORT)?)?;
        }
        Command::FxCommit => {
            let (slot, len, crc) = (r.u8().ok_or(SHORT)?, r.u16().ok_or(SHORT)?, r.u16().ok_or(SHORT)?);
            dev.commit_fx(slot, len, crc)?;
        }
        Command::UpdateBegin => dev.update_begin(ImageHeader::read(r).ok_or(Status::Invalid)?)?,
        Command::UpdateWrite => {
            let offset = r.u32().ok_or(SHORT)?;
            let n = r.remaining();
            dev.update_write(offset, r.bytes(n).ok_or(SHORT)?)?;
        }
        Command::UpdateFinish => {
            confirmed(p)?;
            dev.update_finish()?;
            *action = Action::Install;
        }
    }
    Ok(0)
}

fn confirmed(p: &Packet) -> Res {
    if p.payload() == CONFIRM {
        Ok(())
    } else {
        Err(Status::Invalid)
    }
}
