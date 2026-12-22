//! Firmware of the HEH87. All it adds to `heh-keyboard` is the hardware:
//!
//! | Priority | Runs | Does |
//! | --- | --- | --- |
//! | highest | `DMA2_STREAM4` | [`scan`]: 8000 times per second, samples to reports |
//! | | `OTG_HS`, `UART4` | [`usb`] |
//! | | `UART5` | [`lights`] |
//! | lowest | `main` | settings and updates to flash, watchdog |
#![no_std]
#![no_main]

mod keyboard;
mod lights;
mod scan;
mod usb;

use core::panic::PanicInfo;
use core::sync::atomic::Ordering::Relaxed;
use cortex_m::peripheral::{DCB, NVIC, SCB};
use cortex_m::{asm, Peripherals};
use embassy_executor::InterruptExecutor;
use heh87_board::pac::{interrupt, iwdg, Interrupt, DBGMCU, IWDG, RCC};
use heh87_board::{clock, flash::W25q, note};
use heh_keyboard::{heh87, install, storage};
use heh_protocol::{Features, Mcu};
use keyboard::Lock;

const VERSION: [u8; 3] = [
    number(env!("CARGO_PKG_VERSION_MAJOR")),
    number(env!("CARGO_PKG_VERSION_MINOR")),
    number(env!("CARGO_PKG_VERSION_PATCH")),
];

const fn number(text: &str) -> u8 {
    let (text, mut n, mut i) = (text.as_bytes(), 0, 0);
    while i < text.len() {
        n = n * 10 + (text[i] - b'0');
        i += 1;
    }
    n
}

/// Interrupts of serial ports that the board does not have.
static USB: InterruptExecutor = InterruptExecutor::new();
static LIGHTS: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
unsafe fn UART4() {
    USB.on_interrupt()
}

#[interrupt]
unsafe fn UART5() {
    LIGHTS.on_interrupt()
}

/// Restarts the keyboard unless [`feed`] is called within about 8 seconds,
/// which leaves time for the slowest flash chip.
fn start_watchdog() {
    RCC.apb2enr().modify(|w| w.set_syscfgen(true));
    DBGMCU.apb1fzr().modify(|w| w.set_iwdg(true));
    IWDG.kr().write(|w| w.set_key(iwdg::vals::Key::START));
    IWDG.kr().write(|w| w.set_key(iwdg::vals::Key::ENABLE));
    IWDG.pr().write(|w| w.set_pr(iwdg::vals::Pr::DIVIDE_BY64));
    IWDG.rlr().write(|w| w.set_rl(0xFFF));
    feed();
}

fn feed() {
    IWDG.kr().write(|w| w.set_key(iwdg::vals::Key::RESET));
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // SAFETY: nothing else runs yet.
    let mut core = unsafe { Peripherals::steal() };
    start_watchdog();
    clock::full_speed();
    core.SCB.enable_icache();
    core.SCB.enable_dcache(&mut core.CPUID);
    core.DCB.enable_trace();
    core.DWT.enable_cycle_counter();

    let board = heh87::board(Mcu::Stm32F7, VERSION, scan::FRAMES_PER_MS, install::IMAGE_ROOM);
    let mut flash = W25q::new(clock::CORE_HZ);
    let keyboard = keyboard::build(board);
    storage::load(&mut flash, keyboard);
    // The boot loader has a mode for that, see `heh_keyboard::recovery`.
    keyboard.capabilities.features.0 |= Features::BOOTLOADER.0;
    keyboard::put(keyboard);

    // SAFETY: before any of them is enabled.
    unsafe {
        // The upper four bits count.
        for (irq, priority) in
            [(Interrupt::DMA2_STREAM4, 1), (Interrupt::OTG_HS, 4), (Interrupt::UART4, 5), (Interrupt::UART5, 10)]
        {
            core.NVIC.set_priority(irq, priority << 4);
        }
    }
    scan::start();
    // SAFETY: everything it needs is there.
    unsafe { NVIC::unmask(Interrupt::DMA2_STREAM4) };
    if let Ok(task) = usb::run() {
        USB.start(Interrupt::UART4).spawn(task);
    }
    if let Ok(task) = lights::run(board) {
        LIGHTS.start(Interrupt::UART5).spawn(task);
    }

    let (mut confirmed, mut fresh) = (false, true);
    let mut scans = 0;
    loop {
        let busy = storage::work(&mut flash, &Lock);
        if !confirmed && usb::proven() {
            confirmed = install::confirm(&mut flash).is_ok();
        }
        let now = scan::SCANS.load(Relaxed);
        if now != scans {
            scans = now;
            feed();
        }
        if fresh && now > scan::FRAMES_PER_MS * note::SECOND_PRESS_MS {
            // From here on RESET is a normal restart again.
            note::write(note::NOTHING);
            fresh = false;
        }
        if !busy {
            // Not asleep: whether the DMA still reaches its memory then is
            // something to try on the first board.
            asm::delay(clock::CORE_HZ / 2000);
        }
    }
}

/// Stop for a debugger, otherwise start again. A firmware that keeps failing
/// is replaced by the boot loader.
fn fail() -> ! {
    if DCB::is_debugger_attached() {
        asm::bkpt();
    }
    SCB::sys_reset()
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    fail()
}

#[cortex_m_rt::exception]
unsafe fn HardFault(_: &cortex_m_rt::ExceptionFrame) -> ! {
    fail()
}

#[cortex_m_rt::exception]
unsafe fn DefaultHandler(_: i16) {
    fail()
}
