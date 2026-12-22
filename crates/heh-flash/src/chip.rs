//! The flash of the STM32F72x and F73x, with 512 KB in eight sectors. See ST's
//! reference manual RM0431, chapter 3, and ARM's for the ARMv7-M, chapter C1.

use crate::{bytes, words, Error, Probe, Result};

pub const FLASH: u32 = 0x0800_0000;
/// The first address behind each sector.
const SECTORS: [u32; 8] = [0x4000, 0x8000, 0xC000, 0x1_0000, 0x2_0000, 0x4_0000, 0x6_0000, 0x8_0000];

const CHIP_ID: u32 = 0xE004_2000;
const F72X_F73X: u32 = 0x452;

const KEY: u32 = 0x4002_3C04;
const STATUS: u32 = 0x4002_3C0C;
const CONTROL: u32 = 0x4002_3C10;
const OPTIONS: u32 = 0x4002_3C14;
const BUSY: u32 = 1 << 16;
const ERRORS: u32 = 0xF2;
const PROGRAM: u32 = 1;
const ERASE: u32 = 2;
const BY_WORDS: u32 = 2 << 8;
const START: u32 = 1 << 16;
const LOCK: u32 = 1 << 31;

const HALTING: u32 = 0xE000_EDF0;
const REGISTER: u32 = 0xE000_EDF4;
const REGISTER_VALUE: u32 = 0xE000_EDF8;
const CATCH: u32 = 0xE000_EDFC;
const RESET: u32 = 0xE000_ED0C;
const RUN: u32 = 0xA05F_0001;
const HALT: u32 = 0xA05F_0003;
const LET_GO: u32 = 0xA05F_0000;
const REGISTER_READY: u32 = 1 << 16;
const HALTED: u32 = 1 << 17;
const RESETTING: u32 = 1 << 25;
const PC: u32 = 15;
const FLAGS: u32 = 16;

/// Runs in the RAM of the controller, because a probe alone would need an
/// answer for every word. r0: from, r1: to, r2: words, r3: STATUS.
///
/// ```text
/// next: ldr  r4, [r0], #4
///       str  r4, [r1], #4
///       dsb
/// busy: ldr  r4, [r3]
///       lsls r5, r4, #15
///       bmi  busy
///       ands r4, #0xF2       @ any error
///       bne  stop
///       subs r2, #1
///       bne  next
/// stop: bkpt
/// ```
///
/// The rest fills the last word.
pub const COPY: [u32; 8] =
    [0x4B04_F850, 0x4B04_F841, 0x8F4F_F3BF, 0x03E5_681C, 0xF014_D4FC, 0xD101_04F2, 0xD1F1_1E52, 0xBF00_BE00];
const CODE: u32 = 0x2001_0000;
const BUFFER: u32 = 0x2001_1000;
const BUFFER_WORDS: usize = 4096;

/// What goes where. Addresses are the start of a sector.
#[derive(Clone, Debug)]
pub struct Part {
    pub at: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Erase,
    Write,
    Check,
}

pub struct Stm32f7<P> {
    probe: P,
}

impl<P: Probe> Stm32f7<P> {
    /// Stops the controller before its firmware does anything.
    pub async fn open(probe: P) -> Result<Self> {
        let mut chip = Self { probe };
        match chip.prepare().await {
            Ok(()) => Ok(chip),
            Err(e) => {
                chip.close().await;
                Err(e)
            }
        }
    }

    async fn prepare(&mut self) -> Result<()> {
        let id = self.get(CHIP_ID).await? & 0xFFF;
        if id != F72X_F73X {
            return Err(Error::OtherChip(id as u16));
        }
        self.set(HALTING, HALT).await?;
        self.set(CATCH, 1).await?;
        // The reset may swallow the answer.
        let _ = self.set(RESET, 0x05FA_0004).await;
        self.probe.pause(20).await;
        self.halted(500).await?;
        let options = self.get(OPTIONS).await?;
        if options >> 8 & 0xFF != 0xAA || options >> 16 & 0xFF != 0xFF {
            return Err(Error::Locked);
        }
        Ok(())
    }

    async fn get(&mut self, at: u32) -> Result<u32> {
        Ok(self.probe.read(at, 1).await?[0])
    }

    async fn set(&mut self, at: u32, value: u32) -> Result<()> {
        self.probe.write(at, &[value]).await
    }

    async fn halted(&mut self, patience_ms: u32) -> Result<()> {
        for _ in 0..patience_ms.div_ceil(5) {
            // Right after a reset an access may still fail.
            if let Ok(state) = self.get(HALTING).await {
                if state & HALTED != 0 && state & RESETTING == 0 {
                    return Ok(());
                }
            }
            self.probe.pause(5).await;
        }
        Err(Error::Lost)
    }

    async fn register(&mut self, number: u32, value: u32) -> Result<()> {
        self.set(REGISTER_VALUE, value).await?;
        self.set(REGISTER, 1 << 16 | number).await?;
        for _ in 0..20 {
            if self.get(HALTING).await? & REGISTER_READY != 0 {
                return Ok(());
            }
        }
        Err(Error::Lost)
    }

    /// Write the parts and check them. Sectors without a part stay as they are.
    /// Tells how much of a step is done, from 0 to 1.
    pub async fn write(&mut self, parts: &[Part], mut progress: impl FnMut(Step, f64)) -> Result<()> {
        let mut sectors = Vec::new();
        for part in parts {
            let end = (part.at - FLASH) as usize + part.data.len();
            let begins = part.at == FLASH || SECTORS[..7].contains(&(part.at - FLASH));
            if end > SECTORS[7] as usize || !begins || part.data.is_empty() {
                return Err(Error::TooLarge);
            }
            let from = part.at - FLASH;
            for (i, behind) in SECTORS.iter().enumerate() {
                let begin = if i == 0 { 0 } else { SECTORS[i - 1] };
                if *behind > from && (begin as usize) < end {
                    if sectors.contains(&i) {
                        return Err(Error::TooLarge);
                    }
                    sectors.push(i);
                }
            }
        }
        if self.get(CONTROL).await? & LOCK != 0 {
            self.set(KEY, 0x4567_0123).await?;
            self.set(KEY, 0xCDEF_89AB).await?;
        }
        let result = self.erase_and_write(parts, &sectors, &mut progress).await;
        self.set(CONTROL, LOCK).await?;
        result?;
        self.check(parts, &mut progress).await
    }

    async fn erase_and_write(
        &mut self,
        parts: &[Part],
        sectors: &[usize],
        progress: &mut impl FnMut(Step, f64),
    ) -> Result<()> {
        self.set(STATUS, ERRORS).await?;
        for (done, sector) in sectors.iter().enumerate() {
            progress(Step::Erase, done as f64 / sectors.len() as f64);
            let begin = FLASH + if *sector == 0 { 0 } else { SECTORS[sector - 1] };
            let order = ERASE | (*sector as u32) << 3 | BY_WORDS;
            self.set(CONTROL, order).await?;
            self.set(CONTROL, order | START).await?;
            // The data sheet allows 4 s for the largest.
            let mut patience = 1000;
            let status = loop {
                let status = self.get(STATUS).await?;
                patience -= 1;
                if status & BUSY == 0 || patience == 0 {
                    break status;
                }
                self.probe.pause(5).await;
            };
            if status & (BUSY | ERRORS) != 0 {
                return Err(Error::Write(begin));
            }
        }

        self.set(CONTROL, PROGRAM | BY_WORDS).await?;
        self.probe.write(CODE, &COPY).await?;
        let total: usize = parts.iter().map(|p| p.data.len()).sum();
        let mut done = 0;
        for part in parts {
            let data = padded(&part.data);
            for (i, chunk) in data.chunks(BUFFER_WORDS).enumerate() {
                progress(Step::Write, done as f64 / total as f64);
                let to = part.at + (i * BUFFER_WORDS * 4) as u32;
                self.probe.write(BUFFER, chunk).await?;
                for (number, value) in
                    [(0, BUFFER), (1, to), (2, chunk.len() as u32), (3, STATUS), (PC, CODE), (FLAGS, 1 << 24)]
                {
                    self.register(number, value).await?;
                }
                self.set(HALTING, RUN).await?;
                self.halted(2000).await?;
                if self.get(STATUS).await? & (BUSY | ERRORS) != 0 {
                    return Err(Error::Write(to));
                }
                done += chunk.len() * 4;
            }
        }
        Ok(())
    }

    async fn check(&mut self, parts: &[Part], progress: &mut impl FnMut(Step, f64)) -> Result<()> {
        let total: usize = parts.iter().map(|p| p.data.len()).sum();
        let mut done = 0;
        for part in parts {
            for (i, chunk) in part.data.chunks(4096).enumerate() {
                progress(Step::Check, done as f64 / total as f64);
                let from = part.at + i as u32 * 4096;
                let got = bytes(&self.probe.read(from, chunk.len().div_ceil(4)).await?);
                if let Some(wrong) = chunk.iter().zip(&got).position(|(a, b)| a != b) {
                    return Err(Error::Verify(from + wrong as u32));
                }
                done += chunk.len();
            }
        }
        progress(Step::Check, 1.0);
        Ok(())
    }

    /// Let the controller run from the start, and the pins go.
    pub async fn close(&mut self) {
        // Nothing here can be helped if it fails.
        let _ = self.set(CATCH, 0).await;
        let _ = self.set(HALTING, LET_GO).await;
        let _ = self.set(RESET, 0x05FA_0004).await;
        self.probe.pause(20).await;
        let _ = self.probe.leave().await;
    }
}

/// Whole words. Erased flash is all ones.
fn padded(data: &[u8]) -> Vec<u32> {
    let mut data = data.to_vec();
    data.resize(data.len().next_multiple_of(4), 0xFF);
    words(&data)
}
