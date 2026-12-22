//! The simulated keyboard on stdin/stdout, 64 bytes per report, for testing
//! other hosts against it. Time passes one millisecond per report.
//!
//! With the argument `bare` it has neither LEDs nor any optional feature, and
//! with `recovery` it starts as a boot loader that waits for firmware.

use heh_keyboard::install::IMAGE_ROOM;
use heh_keyboard::recovery::{work, Recovery};
use heh_keyboard::storage::{Fault, Flash, SECTOR, USED};
use heh_protocol::{handle, Action, Features, Mcu, PollingRates, PACKET};
use heh_sim::VirtualBoard;
use std::cell::RefCell;
use std::io::{stdin, stdout, Read, Write};

struct Chip(Vec<u8>);

impl Flash for Chip {
    fn read(&mut self, at: u32, out: &mut [u8]) -> Result<(), Fault> {
        out.copy_from_slice(&self.0[at as usize..][..out.len()]);
        Ok(())
    }
    fn erase(&mut self, at: u32) -> Result<(), Fault> {
        self.0[at as usize..][..SECTOR as usize].fill(0xFF);
        Ok(())
    }
    fn program(&mut self, at: u32, data: &[u8]) -> Result<(), Fault> {
        self.0[at as usize..].iter_mut().zip(data).for_each(|(old, new)| *old &= new);
        Ok(())
    }
}

fn main() -> std::io::Result<()> {
    let (mut input, mut output) = (stdin().lock(), stdout().lock());
    let mut board = VirtualBoard::new();
    let kind = std::env::args().nth(1);
    if kind.as_deref() == Some("bare") {
        let c = &mut board.capabilities;
        (c.features, c.polling) = (Features(0), PollingRates(1));
        (c.per_key_leds, c.underglow_leds, c.effects, c.fx_slots) = (0, 0, 0, 0);
        (c.advanced_slots, c.macros, c.profiles) = (0, 0, 1);
    }
    let mut report = [0; PACKET];
    if kind.as_deref() == Some("recovery") {
        let mut chip = Chip(vec![0xFF; USED as usize]);
        let loader = RefCell::new(Recovery::new("HEH87", "HEH", Mcu::Stm32F7, [0, 1, 0], IMAGE_ROOM));
        let mut leaving = false;
        // The page may ask again if the last answer got lost. Once it says
        // Hello, it is talking to the keyboard.
        loop {
            input.read_exact(&mut report)?;
            if leaving && report[0] == 1 {
                break;
            }
            let reply = handle(&mut *loader.borrow_mut(), &report);
            output.write_all(&reply.packet.0)?;
            output.flush()?;
            leaving |= matches!(reply.action, Action::Install | Action::Reboot);
            while work(&mut chip, &loader) {}
        }
        output.write_all(&handle(&mut board, &report).packet.0)?;
        output.flush()?;
    }
    while input.read_exact(&mut report).is_ok() {
        output.write_all(&handle(&mut board, &report).packet.0)?;
        output.flush()?;
        board.tick(1);
    }
    Ok(())
}
