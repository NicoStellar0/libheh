//! Waits for firmware over USB. The page sees a device that can do nothing else,
//! see `heh_keyboard::recovery`.

use core::cell::RefCell;
use cortex_m::peripheral::{syst::SystClkSource, NVIC, SCB};
use cortex_m::{asm, Peripherals};
use critical_section::Mutex;
use embassy_executor::InterruptExecutor;
use embassy_futures::join::join;
use embassy_usb::class::hid::device::{self as hid, HidReaderWriter};
use embassy_usb::Builder;
use heh87_board::pac::{interrupt, Interrupt};
use heh87_board::{clock, flash::W25q, peek};
use heh87_usb::{plain, time, RECOVERY};
use heh_keyboard::install::IMAGE_ROOM;
use heh_keyboard::recovery::{held, work, Recovery, Shared};
use heh_protocol::{handle, Mcu, PACKET, REPORT_DESCRIPTOR};
use static_cell::{ConstStaticCell, StaticCell};

const TICKS_PER_S: u32 = 8000;
/// Nobody holds Esc down for this long. More likely the sensor is broken, and
/// the keyboard should not be useless because of that.
const TOO_LONG_S: u64 = 10;

/// An interrupt of a serial port that the board does not have.
static USB: InterruptExecutor = InterruptExecutor::new();
static STATE: Mutex<RefCell<Option<Recovery>>> = Mutex::new(RefCell::new(None));

struct Lock;

impl Shared for Lock {
    fn with<R>(&self, f: impl FnOnce(&mut Recovery) -> R) -> R {
        critical_section::with(|cs| {
            let mut state = STATE.borrow_ref_mut(cs);
            // `recover` puts it there before anything else starts.
            f(state.as_mut().expect("the state"))
        })
    }
}

const fn number(text: &str) -> u8 {
    let (text, mut n, mut i) = (text.as_bytes(), 0, 0);
    while i < text.len() {
        n = n * 10 + (text[i] - b'0');
        i += 1;
    }
    n
}

const VERSION: [u8; 3] = [
    number(env!("CARGO_PKG_VERSION_MAJOR")),
    number(env!("CARGO_PKG_VERSION_MINOR")),
    number(env!("CARGO_PKG_VERSION_PATCH")),
];

#[interrupt]
unsafe fn UART4() {
    USB.on_interrupt()
}

#[interrupt]
fn OTG_HS() {
    heh87_usb::on_interrupt()
}

#[cortex_m_rt::exception]
fn SysTick() {
    time::tick()
}

/// Never comes back: a new firmware is installed after a restart. With `esc` it
/// also gives up if that key stays down.
pub fn recover(mut core: Peripherals, esc: bool) -> ! {
    // USB needs the crystal.
    clock::reset();
    clock::full_speed();
    let mut flash = W25q::new(clock::CORE_HZ);
    critical_section::with(|cs| {
        STATE.replace(cs, Some(Recovery::new("HEH87", "HEH", Mcu::Stm32F7, VERSION, IMAGE_ROOM)))
    });
    core.SYST.set_clock_source(SystClkSource::Core);
    core.SYST.set_reload(clock::CORE_HZ / TICKS_PER_S - 1);
    core.SYST.clear_current();
    core.SYST.enable_interrupt();
    core.SYST.enable_counter();
    // SAFETY: before any of them is enabled. The upper four bits count.
    unsafe {
        core.NVIC.set_priority(Interrupt::OTG_HS, 4 << 4);
        core.NVIC.set_priority(Interrupt::UART4, 5 << 4);
    }
    if let Ok(task) = run() {
        USB.start(Interrupt::UART4).spawn(task);
    }
    let mut waiting = esc;
    loop {
        if work(&mut flash, &Lock) {
            continue;
        }
        if waiting {
            waiting = held(&peek::keys(clock::CORE_HZ));
            if waiting && embassy_time::Instant::now().as_secs() >= TOO_LONG_S {
                SCB::sys_reset();
            }
        }
        asm::delay(clock::CORE_HZ / 2000);
    }
}

#[embassy_executor::task]
async fn run() {
    static CONFIG: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);
    static BOS: ConstStaticCell<[u8; 32]> = ConstStaticCell::new([0; 32]);
    static CONTROL: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);
    static HID: StaticCell<hid::State<'static>> = StaticCell::new();

    let config = heh87_usb::config(RECOVERY, "HEH87 recovery");
    let mut builder = Builder::new(heh87_usb::port(), config, CONFIG.take(), BOS.take(), &mut [], CONTROL.take());
    let page = plain(&REPORT_DESCRIPTOR, PACKET as u16, 1);
    let page = HidReaderWriter::new(&mut builder, HID.init(hid::State::new()), page);
    let mut usb = builder.build();
    // SAFETY: the driver is ready for it.
    unsafe { NVIC::unmask(Interrupt::OTG_HS) };
    let answer = async {
        heh87_usb::page(page, |request| Lock.with(|r| handle(r, request))).await;
        SCB::sys_reset()
    };
    join(usb.run(), answer).await;
}
