//! ST's own probes, also as part of its Nucleo and Discovery boards. The protocol
//! is not documented by ST; the commands here are the ones that OpenOCD and
//! probe-rs use.

use crate::{bytes, upto_border, words, Error, Probe, Result, Usb};

const GET_VERSION: u8 = 0xF1;
const DEBUG: u8 = 0xF2;
const DFU: u8 = 0xF3;
const SWIM: u8 = 0xF4;
const GET_MODE: u8 = 0xF5;
const GET_VOLTAGE: u8 = 0xF7;
const GET_VERSION_3: u8 = 0xFB;

// After DEBUG.
const READ_WORDS: u8 = 0x07;
const WRITE_WORDS: u8 = 0x08;
const EXIT: u8 = 0x21;
const ENTER: u8 = 0x30;
const STATUS: u8 = 0x3E;
const SET_SPEED: u8 = 0x43;
const OPEN_PORT: u8 = 0x4B;
const SET_SPEED_3: u8 = 0x61;
const GET_SPEEDS_3: u8 = 0x62;

const SWD: u8 = 0xA3;
const OK: u8 = 0x80;
const WAIT: [u8; 2] = [0x10, 0x14];
/// Older firmware lacks commands or has bugs in them.
const OLDEST: u8 = 26;
/// From here on, an access port has to be opened before its use.
const PORTS: u8 = 28;
const SPEED_KHZ: u32 = 2000;

pub struct StLink<U> {
    usb: U,
}

impl<U: Usb> StLink<U> {
    pub async fn open(usb: U) -> Result<Self> {
        let link = Self { usb };
        // It may still be where another program left it.
        match link.ask(&[GET_MODE], 2).await?[0] {
            0 => link.command(&[DFU, 0x07]).await?,
            2 => link.command(&[DEBUG, EXIT]).await?,
            3 => link.command(&[SWIM, 0x01]).await?,
            _ => {}
        }
        let version = link.ask(&[GET_VERSION], 6).await?;
        let version = u16::from_be_bytes([version[0], version[1]]);
        let (hardware, mut firmware) = (version >> 12, (version >> 6) as u8 & 0x3F);
        if hardware >= 3 {
            firmware = link.ask(&[GET_VERSION_3], 12).await?[2];
        } else if firmware < OLDEST {
            return Err(Error::OldStLink(firmware));
        }
        if link.order(&[DEBUG, ENTER, SWD, 0], 2).await.is_err() {
            let volts = link.voltage().await;
            let _ = link.command(&[DEBUG, EXIT]).await;
            return Err(Error::NoChip(volts));
        }
        if hardware >= 3 {
            let list = words(&link.order(&[DEBUG, GET_SPEEDS_3, 0], 52).await?);
            let offered = &list[3..3 + (list[2] as usize).min(10)];
            let best = offered.iter().filter(|s| **s <= SPEED_KHZ).max().or(offered.iter().min());
            if let Some(best) = best {
                let mut set = vec![DEBUG, SET_SPEED_3, 0, 0];
                set.extend(best.to_le_bytes());
                link.order(&set, 8).await?;
            }
        } else {
            // 1 stands for 1.8 MHz.
            link.order(&[DEBUG, SET_SPEED, 1], 2).await?;
        }
        if hardware >= 3 || firmware >= PORTS {
            link.order(&[DEBUG, OPEN_PORT, 0], 2).await?;
        }
        Ok(link)
    }

    /// Commands always have 16 bytes.
    async fn command(&self, command: &[u8]) -> Result<()> {
        let mut full = [0; 16];
        full[..command.len()].copy_from_slice(command);
        self.usb.send(&full).await
    }

    async fn ask(&self, command: &[u8], count: usize) -> Result<Vec<u8>> {
        self.command(command).await?;
        self.answer(command[0], count).await
    }

    async fn answer(&self, command: u8, count: usize) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        while out.len() < count {
            let part = self.usb.receive(count - out.len()).await?;
            if part.is_empty() {
                return Err(Error::Probe(command));
            }
            out.extend(part);
        }
        Ok(out)
    }

    /// For commands whose answer starts with a verdict.
    async fn order(&self, command: &[u8], count: usize) -> Result<Vec<u8>> {
        for wait in 0..8 {
            let answer = self.ask(command, count).await?;
            match answer[0] {
                OK => return Ok(answer),
                s if WAIT.contains(&s) => self.usb.pause(1 << wait).await,
                _ => return Err(Error::Probe(command[1])),
            }
        }
        Err(Error::Lost)
    }

    /// Of the keyboard, in thousandths of a volt.
    async fn voltage(&self) -> Option<u32> {
        let [half, full] = words(&self.ask(&[GET_VOLTAGE], 8).await.ok()?)[..] else { return None };
        (half > 0).then(|| (full as u64 * 2400 / half as u64) as u32)
    }

    fn access(command: u8, at: u32, words: usize) -> Vec<u8> {
        let mut full = vec![DEBUG, command];
        full.extend(at.to_le_bytes());
        full.extend((words as u16 * 4).to_le_bytes());
        full.push(0);
        full
    }

    async fn verdict(&self) -> Result<bool> {
        match self.ask(&[DEBUG, STATUS], 12).await?[0] {
            OK => Ok(true),
            s if WAIT.contains(&s) => Ok(false),
            _ => Err(Error::Lost),
        }
    }
}

impl<U: Usb> Probe for StLink<U> {
    async fn read(&mut self, at: u32, count: usize) -> Result<Vec<u32>> {
        let mut out = Vec::with_capacity(count);
        let mut wait = 0;
        while out.len() < count {
            let from = at + out.len() as u32 * 4;
            let n = upto_border(from, count - out.len());
            let got = self.ask(&Self::access(READ_WORDS, from, n), n * 4).await?;
            if self.verdict().await? {
                out.extend(words(&got));
                wait = 0;
            } else if wait == 8 {
                return Err(Error::Lost);
            } else {
                self.usb.pause(1 << wait).await;
                wait += 1;
            }
        }
        Ok(out)
    }

    async fn write(&mut self, at: u32, data: &[u32]) -> Result<()> {
        let (mut done, mut wait) = (0, 0);
        while done < data.len() {
            let to = at + done as u32 * 4;
            let n = upto_border(to, data.len() - done);
            self.command(&Self::access(WRITE_WORDS, to, n)).await?;
            self.usb.send(&bytes(&data[done..done + n])).await?;
            if self.verdict().await? {
                done += n;
                wait = 0;
            } else if wait == 8 {
                return Err(Error::Lost);
            } else {
                self.usb.pause(1 << wait).await;
                wait += 1;
            }
        }
        Ok(())
    }

    async fn pause(&self, ms: u32) {
        self.usb.pause(ms).await;
    }

    async fn leave(&mut self) -> Result<()> {
        self.command(&[DEBUG, EXIT]).await
    }
}
