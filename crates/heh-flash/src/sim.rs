//! A pretend probe on a pretend STM32F723. It holds to the rules of the real
//! ones: flash has to be unlocked and erased, addresses wrap at 1 KB, and after
//! an error nothing works until it is cleared.

use crate::{bytes, words, Result, Usb, COPY, FLASH};
use std::cell::RefCell;

const RAM: u32 = 0x2001_0000;
const RAM_WORDS: usize = 192 * 256;
const SECTOR_KB: [usize; 8] = [16, 16, 16, 16, 64, 128, 128, 128];

pub struct Chip {
    pub flash: Vec<u8>,
    ram: Vec<u32>,
    pub id: u32,
    pub options: u32,
    /// This word of the flash takes no writes, as with a bad contact.
    pub stuck: Option<u32>,
    keys: u8,
    control: u32,
    status: u32,
    busy: u32,
    catch: u32,
    debug: bool,
    pub halted: bool,
    was_reset: bool,
    registers: [u32; 17],
    value: u32,
    /// How often it started its own firmware.
    pub starts: u32,
}

impl Default for Chip {
    fn default() -> Self {
        Self {
            flash: vec![0xFF; 512 * 1024],
            ram: vec![0xDEAD_BEEF; RAM_WORDS],
            id: 0x1000_0452,
            options: 0xFFFF_AAFD,
            stuck: None,
            keys: 0,
            control: 1 << 31,
            status: 0,
            busy: 0,
            catch: 0,
            debug: false,
            halted: false,
            was_reset: false,
            registers: [0; 17],
            value: 0,
            starts: 0,
        }
    }
}

impl Chip {
    fn read(&mut self, at: u32) -> Option<u32> {
        Some(match at {
            FLASH..0x0808_0000 => {
                let i = (at - FLASH) as usize;
                words(&self.flash[i..i + 4])[0]
            }
            RAM..0x2004_0000 => self.ram[(at - RAM) as usize / 4],
            0xE004_2000 => self.id,
            0x4002_3C0C => {
                self.busy = self.busy.saturating_sub(1);
                self.status | ((self.busy > 0) as u32) << 16
            }
            0x4002_3C10 => self.control,
            0x4002_3C14 => self.options,
            0xE000_EDF0 => {
                let reset = std::mem::take(&mut self.was_reset);
                (reset as u32) << 25 | (self.halted as u32) << 17 | 1 << 16 | self.debug as u32
            }
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32) -> Option<()> {
        match at {
            FLASH..0x0808_0000 => self.program(at, value),
            RAM..0x2004_0000 => self.ram[(at - RAM) as usize / 4] = value,
            0x4002_3C04 => {
                self.keys = match (self.keys, value) {
                    (0, 0x4567_0123) => 1,
                    (1, 0xCDEF_89AB) => 2,
                    _ => 3,
                };
                if self.keys == 2 {
                    self.control &= !(1 << 31);
                }
            }
            0x4002_3C0C => self.status &= !value,
            0x4002_3C10 if self.control >> 31 == 0 => self.control(value),
            0x4002_3C10 => {}
            0xE000_EDF0 if value >> 16 == 0xA05F => {
                self.debug = value & 1 != 0;
                if self.debug && value & 2 != 0 {
                    self.halted = true;
                } else if self.halted {
                    self.halted = false;
                    if self.debug {
                        self.run();
                    }
                }
            }
            0xE000_EDF4 if self.halted => self.registers[value as usize & 0x7F] = self.value,
            0xE000_EDF8 => self.value = value,
            0xE000_EDFC => self.catch = value & 1,
            0xE000_ED0C if value == 0x05FA_0004 => {
                (self.keys, self.control, self.status, self.busy) = (0, 1 << 31, 0, 0);
                self.was_reset = true;
                self.halted = self.debug && self.catch != 0;
                self.starts += !self.halted as u32;
            }
            _ => return None,
        }
        Some(())
    }

    fn control(&mut self, value: u32) {
        self.control = value & !(1 << 16);
        if value & (1 << 16 | 2) == 1 << 16 | 2 {
            let sector = (value >> 3 & 15) as usize;
            let from: usize = SECTOR_KB[..sector].iter().sum::<usize>() * 1024;
            self.flash[from..from + SECTOR_KB[sector] * 1024].fill(0xFF);
            self.busy = 4;
        }
        if value >> 31 != 0 {
            self.keys = 0;
        }
    }

    fn program(&mut self, at: u32, value: u32) {
        if self.control & 1 == 0 || self.control >> 31 != 0 || self.busy > 0 {
            self.status |= 1 << 7;
        } else if self.control >> 8 & 3 != 2 {
            self.status |= 1 << 6;
        } else if self.stuck != Some(at) {
            let i = (at - FLASH) as usize;
            // Bits only go from one to zero.
            self.flash[i..i + 4].iter_mut().zip(value.to_le_bytes()).for_each(|(f, v)| *f &= v);
        }
    }

    /// The only program it knows is [`COPY`].
    fn run(&mut self) {
        let start = (self.registers[15] - RAM) as usize / 4;
        let thumb = self.registers[16] == 1 << 24;
        if self.ram[start..].starts_with(&COPY) && thumb && self.registers[3] == 0x4002_3C0C {
            let [from, to, count, ..] = self.registers;
            for i in 0..count {
                let word = self.ram[(from - RAM) as usize / 4 + i as usize];
                self.program(to + i * 4, word);
                if self.status & 0xF2 != 0 {
                    break;
                }
            }
            self.halted = true;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// With the size of its packets.
    Dap(usize),
    /// With the versions of its hardware and firmware.
    StLink(u16, u8),
}

pub struct FakeProbe {
    pub kind: Kind,
    pub chip: Chip,
    /// The wires to the chip.
    pub connected: bool,
    pub replies: Vec<Vec<u8>>,
    pub awake: bool,
    powered: bool,
    error: bool,
    width: u32,
    address: u32,
    /// What an ST-Link expects next.
    data: Option<(u32, usize)>,
    verdict: u8,
    port_open: bool,
    /// Access number after which the wires fall off.
    pub falls_off: Option<u32>,
}

impl FakeProbe {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            chip: Chip::default(),
            connected: true,
            replies: Vec::new(),
            awake: false,
            powered: false,
            error: false,
            width: 0,
            address: 0,
            data: None,
            verdict: 0x80,
            port_open: false,
            falls_off: None,
        }
    }

    pub fn send(&mut self, data: &[u8]) {
        let reply = match self.kind {
            Kind::Dap(size) => {
                assert!(data.len() <= size, "packet of {}", data.len());
                assert!(data.len() < 64 || data.len() % 64 != 0, "the end of this transfer cannot be seen");
                Some(self.dap(data))
            }
            Kind::StLink(..) => self.stlink(data),
        };
        self.replies.extend(reply);
    }

    pub fn receive(&mut self, most: usize) -> Option<Vec<u8>> {
        if self.replies.is_empty() {
            return None;
        }
        let mut first = self.replies.remove(0);
        if first.len() > most {
            let rest = first.split_off(most);
            self.replies.insert(0, rest);
        }
        Some(first)
    }

    fn gone(&mut self) -> bool {
        if let Some(left) = &mut self.falls_off {
            *left = left.saturating_sub(1);
            self.connected &= *left > 0;
        }
        !self.connected
    }

    /// One register, as in the standard: the verdict and what was read.
    pub fn register(&mut self, request: u8, value: u32) -> (u8, u32) {
        const FAULT: u8 = 4;
        if self.gone() || !self.awake {
            return (7, 0);
        }
        match request {
            0x2 => return (1, 0x5BA0_2477),
            0x0 => self.error &= value & 0x1E != 0x1E,
            _ if self.error => return (FAULT, 0),
            0x4 => self.powered = value >> 28 == 5,
            0x6 => return (1, if self.powered { 0xF000_0000 } else { 0 }),
            0x8 => assert_eq!(value, 0, "only bank 0 of port 0 exists"),
            _ if !self.powered => return (FAULT, 0),
            0x1 => self.width = value & 0x37,
            0x5 => self.address = value,
            0xD | 0xF => {
                assert_eq!(self.width, 0x12, "words, counting up");
                let done = if request == 0xF {
                    self.chip.read(self.address)
                } else {
                    self.chip.write(self.address, value).map(|_| 0)
                };
                self.address = self.address & !1023 | (self.address + 4) & 1023;
                self.error = done.is_none();
                return (if self.error { FAULT } else { 1 }, done.unwrap_or(0));
            }
            _ => return (FAULT, 0),
        }
        (1, 0)
    }

    fn dap(&mut self, data: &[u8]) -> Vec<u8> {
        let Kind::Dap(size) = self.kind else { unreachable!() };
        let word = |at: usize| words(&data[at..at + 4])[0];
        let mut reply = vec![data[0]];
        match data[0] {
            0x00 if data[1] == 0xFF => reply.extend([2, size as u8, (size >> 8) as u8]),
            0x02 => reply.push(data[1]),
            0x03 | 0x04 | 0x11 | 0x13 => reply.push(0),
            0x12 => {
                let bytes = &data[2..];
                assert_eq!(bytes.len() * 8, data[1] as usize);
                self.awake = bytes.windows(2).any(|w| w == [0x9E, 0xE7]) && bytes.last() == Some(&0);
                reply.push(0);
            }
            0x05 => {
                let read = data[3] & 2 != 0;
                let (verdict, got) = self.register(data[3], if read { 0 } else { word(4) });
                reply.extend([(verdict == 1) as u8, verdict]);
                if read && verdict == 1 {
                    reply.extend(got.to_le_bytes());
                }
            }
            0x06 => {
                let count = u16::from_le_bytes([data[2], data[3]]);
                let read = data[4] & 2 != 0;
                assert_eq!(data.len(), 5 + if read { 0 } else { count as usize * 4 });
                let (mut done, mut last, mut out) = (0u16, 1, Vec::new());
                for i in 0..count as usize {
                    let (verdict, got) = self.register(data[4], if read { 0 } else { word(5 + i * 4) });
                    last = verdict;
                    if verdict != 1 {
                        break;
                    }
                    done += 1;
                    if read {
                        out.extend(got.to_le_bytes());
                    }
                }
                reply.extend(done.to_le_bytes());
                reply.push(last);
                reply.extend(out);
                let ends = reply.len() == size || !reply.len().is_multiple_of(64);
                assert!(ends || last != 1, "the end of this transfer cannot be seen");
            }
            _ => reply = vec![0xFF],
        }
        assert!(reply.len() <= size);
        reply
    }

    fn stlink(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        let Kind::StLink(hardware, firmware) = self.kind else { unreachable!() };
        if let Some((at, count)) = self.data.take() {
            assert_eq!(data.len(), count);
            self.verdict = 0x80;
            for (i, w) in words(data).into_iter().enumerate() {
                if self.gone() || self.chip.write(at + i as u32 * 4, w).is_none() {
                    self.verdict = 0x11;
                    break;
                }
            }
            return None;
        }
        assert_eq!(data.len(), 16);
        let verdict = |v: u8, len: usize| {
            let mut full = vec![0; len];
            full[0] = v;
            Some(full)
        };
        let ready = self.awake && (self.port_open || hardware < 3 && firmware < 28);
        match (data[0], data[1]) {
            (0xF5, _) => Some(vec![1, 0]),
            (0xF1, _) => {
                let v = hardware << 12 | if hardware < 3 { (firmware as u16) << 6 } else { 0 };
                let mut full = v.to_be_bytes().to_vec();
                full.extend([0x83, 0x04, 0x48, 0x37]);
                Some(full)
            }
            (0xFB, _) if hardware >= 3 => Some([vec![3, 0, firmware], vec![0; 9]].concat()),
            // Half of the reference of 1.2 V, then half of the supply.
            (0xF7, _) => Some(bytes(&[1500, if self.connected { 2062 } else { 0 }])),
            (0xF2, 0x21) => {
                (self.awake, self.port_open) = (false, false);
                None
            }
            (0xF2, 0x30) => {
                assert_eq!(data[2], 0xA3);
                self.awake = self.connected;
                verdict(if self.connected { 0x80 } else { 0x09 }, 2)
            }
            (0xF2, 0x43) if hardware < 3 => verdict(0x80, 2),
            (0xF2, 0x62) if hardware >= 3 => {
                let mut list = vec![0x80, 3300, 4, 24000, 8000, 3300, 1000];
                list.resize(13, 0);
                Some(bytes(&list))
            }
            (0xF2, 0x61) if hardware >= 3 => {
                assert_eq!(words(&data[4..8]), [1000], "the fastest up to 2 MHz");
                verdict(0x80, 8)
            }
            (0xF2, 0x4B) if firmware >= 28 || hardware >= 3 => {
                self.port_open = self.awake;
                verdict(0x80, 2)
            }
            (0xF2, 0x3E) => verdict(self.verdict, 12),
            (0xF2, command @ (0x07 | 0x08)) => {
                assert!(ready, "not connected");
                let at = words(&data[2..6])[0];
                let count = u16::from_le_bytes([data[6], data[7]]) as usize;
                assert!(at as usize % 1024 + count <= 1024, "wraps");
                if command == 0x08 {
                    self.data = Some((at, count));
                    return None;
                }
                self.verdict = 0x80;
                let mut out = Vec::new();
                for i in 0..count as u32 / 4 {
                    let got = if self.gone() { None } else { self.chip.read(at + i * 4) };
                    if got.is_none() {
                        self.verdict = 0x11;
                    }
                    out.extend(got.unwrap_or(0).to_le_bytes());
                }
                Some(out)
            }
            _ => verdict(0x42, 2),
        }
    }
}

impl Usb for &RefCell<FakeProbe> {
    async fn send(&self, data: &[u8]) -> Result<()> {
        self.borrow_mut().send(data);
        Ok(())
    }

    async fn receive(&self, most: usize) -> Result<Vec<u8>> {
        self.borrow_mut().receive(most).ok_or(crate::Error::Usb("Nothing to say.".into()))
    }

    async fn pause(&self, _: u32) {}
}
