//! Runs before the firmware: installs a waiting update, puts the old firmware
//! back if the new one never came up, and starts it. What it does and in which
//! order is in `heh_keyboard::install`, together with its tests.
//!
//! Instead of starting the firmware it waits for a new one over USB, if
//!
//! - there is none, or
//! - Esc is held down while the keyboard is plugged in, or
//! - RESET is pressed twice, or
//! - the firmware asks for it.
#![no_std]
#![no_main]

mod recovery;

use cortex_m::{asm, Peripherals};
use heh87_board::pac::flash::vals::Psize;
use heh87_board::pac::{FLASH, RCC};
use heh87_board::{clock, flash::W25q, note, peek, APP, APP_SECTORS};
use heh_keyboard::install::{prepare, Program, IMAGE_ROOM};
use heh_keyboard::recovery::held;
use heh_keyboard::storage::{Fault, PAGE};
use recovery::recover;
use stm32_metapac as _;

const RAM: core::ops::RangeInclusive<u32> = 0x2000_0000..=0x2004_0000;

/// The flash inside the controller, from [`APP`] on.
struct Internal;

impl Internal {
    fn unlock() {
        // The wrong moment for these locks the flash until the next reset.
        if FLASH.cr().read().lock() {
            FLASH.keyr().write_value(0x4567_0123);
            FLASH.keyr().write_value(0xCDEF_89AB);
        }
        Self::finish().ok();
    }

    /// Wait, and collect what went wrong since the last call.
    fn finish() -> Result<(), Fault> {
        asm::dsb();
        while FLASH.sr().read().bsy() {}
        let s = FLASH.sr().read();
        // The flags are cleared by writing them back.
        FLASH.sr().write_value(s);
        if s.operr() || s.wrperr() || s.pgaerr() || s.pgperr() || s.erserr() {
            return Err(Fault);
        }
        Ok(())
    }
}

impl Program for Internal {
    fn erase(&mut self) -> Result<(), Fault> {
        Self::unlock();
        for sector in APP_SECTORS {
            FLASH.cr().write(|w| {
                w.set_ser(true);
                w.set_snb(sector);
                w.set_psize(Psize::PSIZE32);
            });
            FLASH.cr().modify(|w| w.set_strt(true));
            Self::finish()?;
        }
        FLASH.cr().write(|w| w.set_psize(Psize::PSIZE32));
        Ok(())
    }

    fn program(&mut self, at: u32, data: &[u8; PAGE]) -> Result<(), Fault> {
        if at + PAGE as u32 > IMAGE_ROOM {
            return Err(Fault);
        }
        FLASH.cr().write(|w| {
            w.set_pg(true);
            w.set_psize(Psize::PSIZE32);
        });
        for (i, word) in data.as_chunks::<4>().0.iter().enumerate() {
            let to = (APP + at) as *mut u32;
            // SAFETY: inside the sectors of the firmware, which is not running,
            // and in words, as PSIZE promises.
            unsafe { to.add(i).write_volatile(u32::from_le_bytes(*word)) };
            asm::dsb();
            while FLASH.sr().read().bsy() {}
        }
        let result = Self::finish();
        FLASH.cr().write(|w| w.set_psize(Psize::PSIZE32));
        result
    }

    fn read(&self, at: u32, out: &mut [u8]) {
        for (i, b) in out.iter_mut().enumerate() {
            // SAFETY: flash can always be read. The data cache is off, so this
            // is what is really there.
            *b = unsafe { ((APP + at) as *const u8).add(i).read_volatile() };
        }
    }
}

/// Why the controller has started.
#[derive(Clone, Copy, PartialEq)]
enum Start {
    Power,
    /// The button RESET.
    Button,
    /// The firmware, or its watchdog.
    Itself,
}

fn start() -> Start {
    let flags = RCC.csr().read();
    // They add up until somebody clears them.
    RCC.csr().modify(|w| w.set_rmvf(true));
    if flags.porrstf() || flags.borrstf() {
        Start::Power
    } else if flags.sftrstf() || flags.wdgrstf() || flags.wwdgrstf() || flags.lpwrrstf() {
        Start::Itself
    } else {
        Start::Button
    }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // SAFETY: nothing else runs here.
    let mut core = unsafe { Peripherals::steal() };
    let (start, message) = (start(), note::read());
    note::write(note::NOTHING);
    core.SCB.enable_icache();
    clock::loader();
    let mut flash = W25q::new(clock::LOADER_HZ);
    let _ = prepare(&mut flash, &mut Internal);
    FLASH.cr().modify(|w| w.set_lock(true));

    let mut vectors = [0; 8];
    Internal.read(0, &mut vectors);
    let [stack, reset] =
        [0, 4].map(|i| u32::from_le_bytes([vectors[i], vectors[i + 1], vectors[i + 2], vectors[i + 3]]));
    let nothing = !RAM.contains(&stack) || !(APP..APP + IMAGE_ROOM).contains(&reset);
    let asked = match start {
        // What is in memory then means nothing.
        Start::Power => false,
        Start::Button => message == note::STARTED,
        Start::Itself => message == note::RECOVER,
    };
    // Not after every restart: Esc may be held down for its own sake.
    let esc = start != Start::Itself && held(&peek::keys(clock::LOADER_HZ));
    if nothing || asked || esc {
        recover(core, esc && !nothing);
    }

    note::write(note::STARTED);
    clock::reset();
    core.SCB.disable_icache();
    // SAFETY: the firmware sets up everything it needs by itself. No interrupt
    // is enabled.
    unsafe {
        core.SCB.vtor.write(APP);
        asm::bootload(APP as *const u32)
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    cortex_m::peripheral::SCB::sys_reset()
}
