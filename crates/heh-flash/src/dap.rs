//! Probes that follow ARM's open standard CMSIS-DAP, version 2: the Raspberry Pi
//! Debug Probe, a Pico with its firmware, and many others.
//! <https://arm-software.github.io/CMSIS-DAP/latest/>

use crate::{bytes, upto_border, words, Error, Probe, Result, Usb};

const INFO: u8 = 0x00;
const CONNECT: u8 = 0x02;
const DISCONNECT: u8 = 0x03;
const TRANSFER_CONFIGURE: u8 = 0x04;
const TRANSFER: u8 = 0x05;
const TRANSFER_BLOCK: u8 = 0x06;
const SWJ_CLOCK: u8 = 0x11;
const SWJ_SEQUENCE: u8 = 0x12;
const SWD_CONFIGURE: u8 = 0x13;

const PACKET_SIZE: u8 = 0xFF;
const SWD: u8 = 1;
/// Slow enough for loose wires.
const CLOCK_HZ: u32 = 2_000_000;

// Registers, as the probe wants them: bit 0 for the access port, bit 1 to read.
const READ: u8 = 2;
const ID: u8 = 0x0;
const ABORT: u8 = 0x0;
const CONTROL: u8 = 0x4;
const SELECT: u8 = 0x8;
const ACCESS: u8 = 0x1;
const ADDRESS: u8 = 0x5;
const DATA: u8 = 0xD;

const CLEAR_ERRORS: u32 = 0x1E;
const POWER_UP: u32 = 0x5000_0000;
const POWERED: u32 = 0xA000_0000;
/// Words, with an address that counts up.
const WORDS: u32 = 0x2300_0052;

const OK: u8 = 1;

pub struct Dap<U> {
    usb: U,
    packet: usize,
    /// Where the next access goes without setting the address.
    at: Option<u32>,
}

impl<U: Usb> Dap<U> {
    pub async fn open(usb: U) -> Result<Self> {
        let mut dap = Self { usb, packet: 64, at: None };
        let size = dap.greet().await?;
        if let [2, low, high, ..] = size[..] {
            dap.packet = (u16::from_le_bytes([low, high]) as usize).clamp(64, 1024);
        }
        if dap.ask(&[CONNECT, SWD]).await?.first() != Some(&SWD) {
            return Err(Error::Probe(CONNECT));
        }
        let mut clock = vec![SWJ_CLOCK];
        clock.extend(CLOCK_HZ.to_le_bytes());
        dap.order(&clock).await?;
        // 8 idle cycles, 200 tries while the chip asks to wait.
        dap.order(&[TRANSFER_CONFIGURE, 8, 200, 0, 0, 0]).await?;
        dap.order(&[SWD_CONFIGURE, 0]).await?;
        // At least 50 ones, the word that switches from JTAG to SWD, the ones
        // again, and a pause.
        let mut wake = vec![SWJ_SEQUENCE, 17 * 8];
        wake.extend([0xFF; 7]);
        wake.extend([0x9E, 0xE7]);
        wake.extend([0xFF; 7]);
        wake.push(0);
        dap.order(&wake).await?;
        if dap.transfer(ID | READ, None).await.is_err() {
            let _ = dap.ask(&[DISCONNECT]).await;
            return Err(Error::NoChip(None));
        }
        dap.transfer(ABORT, Some(CLEAR_ERRORS)).await?;
        dap.transfer(SELECT, Some(0)).await?;
        dap.transfer(CONTROL, Some(POWER_UP)).await?;
        for _ in 0..50 {
            if dap.transfer(CONTROL | READ, None).await? & POWERED == POWERED {
                dap.transfer(ACCESS, Some(WORDS)).await?;
                return Ok(dap);
            }
            dap.usb.pause(2).await;
        }
        Err(Error::Lost)
    }

    /// Another program may have left answers that nobody took.
    async fn greet(&self) -> Result<Vec<u8>> {
        self.usb.send(&[INFO, PACKET_SIZE]).await?;
        for _ in 0..8 {
            let reply = self.usb.receive(self.packet).await?;
            if reply.starts_with(&[INFO, 2]) {
                return Ok(reply[1..].to_vec());
            }
        }
        Err(Error::Probe(INFO))
    }

    /// The answer without the command in front.
    async fn ask(&self, request: &[u8]) -> Result<Vec<u8>> {
        self.usb.send(request).await?;
        let mut reply = self.usb.receive(self.packet).await?;
        if reply.first() != Some(&request[0]) {
            return Err(Error::Probe(request[0]));
        }
        reply.remove(0);
        Ok(reply)
    }

    async fn order(&self, request: &[u8]) -> Result<()> {
        match self.ask(request).await?.first() {
            Some(0) => Ok(()),
            _ => Err(Error::Probe(request[0])),
        }
    }

    async fn transfer(&mut self, register: u8, value: Option<u32>) -> Result<u32> {
        let mut request = vec![TRANSFER, 0, 1, register];
        request.extend(value.into_iter().flat_map(u32::to_le_bytes));
        let reply = self.ask(&request).await?;
        match (reply.get(..2), words(reply.get(2..).unwrap_or_default()).first(), value) {
            (Some([1, OK]), _, Some(_)) => Ok(0),
            (Some([1, OK]), Some(read), None) => Ok(*read),
            _ => Err(self.failed().await),
        }
    }

    /// After an error the chip ignores everything until it is cleared.
    async fn failed(&mut self) -> Error {
        self.at = None;
        let mut clear = vec![TRANSFER, 0, 1, ABORT];
        clear.extend(CLEAR_ERRORS.to_le_bytes());
        match self.ask(&clear).await {
            Err(e @ Error::Usb(_)) => e,
            _ => Error::Lost,
        }
    }

    async fn go(&mut self, at: u32) -> Result<()> {
        if self.at != Some(at) || at.is_multiple_of(1024) {
            self.transfer(ADDRESS, Some(at)).await?;
            self.at = Some(at);
        }
        Ok(())
    }

    /// The bytes after the count and the verdict.
    async fn block(&mut self, request: &[u8], count: usize) -> Result<Vec<u8>> {
        let mut reply = self.ask(request).await?;
        let [low, high] = (count as u16).to_le_bytes();
        if reply.get(..3) != Some(&[low, high, OK]) {
            return Err(self.failed().await);
        }
        Ok(reply.split_off(3))
    }
}

impl<U: Usb> Probe for Dap<U> {
    async fn read(&mut self, at: u32, count: usize) -> Result<Vec<u32>> {
        let mut out = Vec::with_capacity(count);
        while out.len() < count {
            let from = at + out.len() as u32 * 4;
            let mut n = upto_border(from, count - out.len()).min((self.packet - 4) / 4);
            // Only the largest answer may end where a USB packet does. Otherwise
            // nobody can tell that it has ended.
            if 4 + n * 4 < self.packet && (4 + n * 4).is_multiple_of(64) {
                n -= 1;
            }
            self.go(from).await?;
            let [low, high] = (n as u16).to_le_bytes();
            let got = words(&self.block(&[TRANSFER_BLOCK, 0, low, high, DATA | READ], n).await?);
            if got.len() != n {
                return Err(Error::Probe(TRANSFER_BLOCK));
            }
            out.extend(got);
            self.at = Some(from + n as u32 * 4);
        }
        Ok(out)
    }

    async fn write(&mut self, at: u32, data: &[u32]) -> Result<()> {
        let mut done = 0;
        while done < data.len() {
            let to = at + done as u32 * 4;
            let n = upto_border(to, data.len() - done).min((self.packet - 5) / 4);
            self.go(to).await?;
            let [low, high] = (n as u16).to_le_bytes();
            let mut request = vec![TRANSFER_BLOCK, 0, low, high, DATA];
            request.extend(bytes(&data[done..done + n]));
            self.block(&request, n).await?;
            done += n;
            self.at = Some(to + n as u32 * 4);
        }
        Ok(())
    }

    async fn pause(&self, ms: u32) {
        self.usb.pause(ms).await;
    }

    async fn leave(&mut self) -> Result<()> {
        self.transfer(CONTROL, Some(0)).await?;
        self.order(&[DISCONNECT]).await
    }
}
