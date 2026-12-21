//! The W25Q128 on the QUADSPI pins. One data line for commands, two for
//! reading: that needs no setup inside the chip, and 13 MB/s are plenty.

use crate::pac::{gpio::vals::Ospeedr, GPIOB, GPIOD, GPIOE, QUADSPI, RCC};
use crate::pins::alternate;
use cortex_m::asm::delay;
use heh_keyboard::storage::{Fault, Flash};

const ENABLE_WRITE: u8 = 0x06;
const STATUS: u8 = 0x05;
const PROGRAM: u8 = 0x02;
const ERASE_4K: u8 = 0x20;
const READ_DUAL: u8 = 0x3B;
const WAKE_UP: u8 = 0xAB;
const ENABLE_RESET: u8 = 0x66;
const RESET: u8 = 0x99;

const POLL_US: u32 = 50;
/// The data sheet allows an erase 400 ms.
const PATIENCE_US: u32 = 600_000;

enum Data<'a> {
    None,
    Out(&'a [u8]),
    In(&'a mut [u8]),
}

pub struct W25q {
    cycles_per_us: u32,
    /// The last wait was in vain. The next ones do not repeat it, or a board
    /// with a broken chip would take minutes to start.
    dead: bool,
}

impl W25q {
    /// Takes over the QUADSPI and its pins, with a 54 MHz bus clock.
    pub fn new(core_hz: u32) -> Self {
        RCC.ahb1enr().modify(|w| {
            w.set_gpioben(true);
            w.set_gpioden(true);
            w.set_gpioeen(true);
        });
        RCC.ahb3enr().modify(|w| w.set_quadspien(true));
        RCC.ahb3rstr().modify(|w| w.set_quadspirst(true));
        RCC.ahb3rstr().modify(|w| w.set_quadspirst(false));
        let fast = Ospeedr::VERY_HIGH_SPEED;
        alternate(GPIOB, 2, 9, fast);
        alternate(GPIOB, 6, 10, fast);
        alternate(GPIOD, 11, 9, fast);
        alternate(GPIOD, 12, 9, fast);
        alternate(GPIOE, 2, 9, fast);
        alternate(GPIOD, 13, 9, fast);
        QUADSPI.dcr().write(|w| {
            w.set_fsize(23); // 2^24 bytes
            w.set_csht(3); // at least 50 ns between commands
        });
        QUADSPI.cr().write(|w| {
            w.set_prescaler((core_hz / 54_000_000 - 1) as u8);
            w.set_en(true);
        });
        let mut chip = Self { cycles_per_us: core_hz / 1_000_000, dead: false };
        // The controller may have restarted in the middle of an erase.
        let _ = chip.wait();
        for command in [WAKE_UP, ENABLE_RESET, RESET] {
            chip.run(command, None, Data::None);
            delay(50 * chip.cycles_per_us);
        }
        chip
    }

    fn run(&mut self, command: u8, address: Option<u32>, data: Data) {
        let (q, dr) = (QUADSPI, QUADSPI.dr().as_ptr() as *mut u8);
        while q.sr().read().busy() {}
        q.fcr().write(|w| w.set_ctcf(true));
        let len = match &data {
            Data::None => 0,
            Data::Out(d) => d.len(),
            Data::In(d) => d.len(),
        };
        if len > 0 {
            q.dlr().write(|w| w.set_dl(len as u32 - 1));
        }
        let dual = command == READ_DUAL;
        q.ccr().write(|w| {
            w.set_instruction(command);
            w.set_imode(1);
            if address.is_some() {
                w.set_admode(1);
                w.set_adsize(2);
            }
            w.set_dcyc(if dual { 8 } else { 0 });
            w.set_dmode(if len == 0 { 0 } else { 1 + dual as u8 });
            w.set_fmode(matches!(data, Data::In(_)) as u8);
        });
        if let Some(at) = address {
            q.ar().write(|w| w.set_address(at));
        }
        match data {
            Data::None => {}
            Data::Out(bytes) => {
                for b in bytes {
                    while !q.sr().read().ftf() {}
                    // SAFETY: the FIFO takes single bytes, and has room for one.
                    unsafe { dr.write_volatile(*b) };
                }
            }
            Data::In(bytes) => {
                for b in bytes {
                    while q.sr().read().flevel() == 0 {}
                    // SAFETY: the FIFO gives single bytes, and has one.
                    *b = unsafe { dr.read_volatile() };
                }
            }
        }
        while !q.sr().read().tcf() {}
        q.fcr().write(|w| w.set_ctcf(true));
    }

    fn status(&mut self) -> u8 {
        let mut s = [0];
        self.run(STATUS, None, Data::In(&mut s));
        s[0]
    }

    fn wait(&mut self) -> Result<(), Fault> {
        let tries = if self.dead { 1 } else { PATIENCE_US / POLL_US };
        for _ in 0..tries {
            self.dead = self.status() & 1 != 0;
            if !self.dead {
                return Ok(());
            }
            delay(POLL_US * self.cycles_per_us);
        }
        Err(Fault)
    }

    fn change(&mut self, command: u8, at: u32, data: Data) -> Result<(), Fault> {
        self.wait()?;
        self.run(ENABLE_WRITE, None, Data::None);
        // Also notices a chip that is missing: it answers nothing sensible.
        if self.status() & 3 != 2 {
            return Err(Fault);
        }
        self.run(command, Some(at), data);
        self.wait()
    }
}

impl Flash for W25q {
    fn read(&mut self, at: u32, out: &mut [u8]) -> Result<(), Fault> {
        self.wait()?;
        if !out.is_empty() {
            self.run(READ_DUAL, Some(at), Data::In(out));
        }
        Ok(())
    }

    fn erase(&mut self, at: u32) -> Result<(), Fault> {
        self.change(ERASE_4K, at, Data::None)
    }

    fn program(&mut self, at: u32, data: &[u8]) -> Result<(), Fault> {
        if data.is_empty() {
            return Ok(());
        }
        self.change(PROGRAM, at, Data::Out(data))
    }
}
