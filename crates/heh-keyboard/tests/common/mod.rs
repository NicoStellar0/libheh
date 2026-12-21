#![allow(dead_code)]
use heh_keyboard::install::{Program, IMAGE_ROOM};
use heh_keyboard::storage::{Fault, Flash, PAGE, SECTOR, USED};
use heh_keyboard::{heh87, Keyboard};
use heh_protocol::*;

pub const KEYS: usize = heh87::KEYS;
pub type Heh87 = Keyboard<KEYS, { heh87::GLOW }>;

/// As the firmware does it: eight scans per millisecond.
pub fn keyboard() -> Heh87 {
    Keyboard::new(heh87::board(Mcu::Stm32F7, [1, 0, 0], 8, IMAGE_ROOM))
}

/// A supply that fails after so many flash operations.
#[derive(Clone, Copy)]
pub struct Power(pub Option<u32>);
impl Power {
    /// Whether this operation is the one that gets interrupted.
    fn cut(&mut self) -> Result<bool, Fault> {
        match &mut self.0 {
            None => Ok(false),
            Some(0) => Err(Fault),
            Some(n) => {
                *n -= 1;
                Ok(*n == 0)
            }
        }
    }
}

/// Behaves like NOR flash: programming clears bits, only erasing sets them.
#[derive(Clone)]
pub struct Chip {
    pub bytes: Vec<u8>,
    pub power: Power,
    pub operations: u32,
}

impl Chip {
    pub fn new() -> Self {
        Self { bytes: vec![0xFF; USED as usize], power: Power(None), operations: 0 }
    }
}

impl Flash for Chip {
    fn read(&mut self, at: u32, out: &mut [u8]) -> Result<(), Fault> {
        if self.power.0 == Some(0) {
            return Err(Fault);
        }
        out.copy_from_slice(&self.bytes[at as usize..][..out.len()]);
        Ok(())
    }
    fn erase(&mut self, at: u32) -> Result<(), Fault> {
        assert_eq!(at % SECTOR, 0);
        self.operations += 1;
        let cut = self.power.cut()?;
        let n = if cut { SECTOR / 2 } else { SECTOR };
        self.bytes[at as usize..][..n as usize].fill(0xFF);
        if cut {
            Err(Fault)
        } else {
            Ok(())
        }
    }
    fn program(&mut self, at: u32, data: &[u8]) -> Result<(), Fault> {
        assert!(at as usize % PAGE + data.len() <= PAGE, "crosses a page");
        self.operations += 1;
        let cut = self.power.cut()?;
        let n = if cut { data.len() / 2 } else { data.len() };
        for (old, new) in self.bytes[at as usize..].iter_mut().zip(&data[..n]) {
            *old &= new;
        }
        if cut {
            Err(Fault)
        } else {
            Ok(())
        }
    }
}

/// Program memory of the controller.
#[derive(Clone)]
pub struct Internal {
    pub bytes: Vec<u8>,
    pub power: Power,
}

impl Program for Internal {
    fn erase(&mut self) -> Result<(), Fault> {
        let cut = self.power.cut()?;
        let n = if cut { self.bytes.len() / 2 } else { self.bytes.len() };
        self.bytes[..n].fill(0xFF);
        if cut {
            Err(Fault)
        } else {
            Ok(())
        }
    }
    fn program(&mut self, at: u32, data: &[u8; PAGE]) -> Result<(), Fault> {
        let cut = self.power.cut()?;
        let n = if cut { PAGE / 2 } else { PAGE };
        for (old, new) in self.bytes[at as usize..].iter_mut().zip(&data[..n]) {
            assert_eq!(*old, 0xFF, "programmed twice");
            *old = *new;
        }
        if cut {
            Err(Fault)
        } else {
            Ok(())
        }
    }
    fn read(&self, at: u32, out: &mut [u8]) {
        out.copy_from_slice(&self.bytes[at as usize..][..out.len()]);
    }
}
