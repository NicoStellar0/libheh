//! Runs before the firmware: installs a waiting update, puts the old firmware
//! back if the new one never came up, and starts it. What it does and in which
//! order is in `heh_keyboard::install`, together with its tests.
#![no_std]
#![no_main]

use cortex_m::{asm, Peripherals};
use heh87_board::pac::flash::vals::Psize;
use heh87_board::pac::FLASH;
use heh87_board::{clock, flash::W25q, APP, APP_SECTORS};
use heh_keyboard::install::{prepare, Program, IMAGE_ROOM};
use heh_keyboard::storage::{Fault, PAGE};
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

#[cortex_m_rt::entry]
fn main() -> ! {
    // SAFETY: nothing else runs here.
    let mut core = unsafe { Peripherals::steal() };
    core.SCB.enable_icache();
    clock::loader();
    let mut flash = W25q::new(clock::LOADER_HZ);
    let _ = prepare(&mut flash, &mut Internal);
    FLASH.cr().modify(|w| w.set_lock(true));

    let mut start = [0; 8];
    Internal.read(0, &mut start);
    let [stack, reset] = [0, 4].map(|i| u32::from_le_bytes([start[i], start[i + 1], start[i + 2], start[i + 3]]));
    if !RAM.contains(&stack) || !(APP..APP + IMAGE_ROOM).contains(&reset) {
        // Nothing to start. It takes a programmer to change that.
        loop {
            asm::wfi();
        }
    }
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
