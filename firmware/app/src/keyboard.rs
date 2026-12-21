//! The one keyboard, shared by everything that runs.

use core::cell::RefCell;
use critical_section::Mutex;
use heh87_board::pac;
use heh_keyboard::heh87::{GLOW, KEYS};
use heh_keyboard::storage::Shared;
use heh_keyboard::Board;

pub type Keyboard = heh_keyboard::Keyboard<KEYS, GLOW>;

static KEYBOARD: Mutex<RefCell<Option<&'static mut Keyboard>>> = Mutex::new(RefCell::new(None));

/// Takes the keyboard for as long as the closure runs. No interrupt gets
/// through meanwhile, the scan included.
#[derive(Clone, Copy)]
pub struct Lock;

impl Shared<KEYS, GLOW> for Lock {
    fn with<R>(&self, f: impl FnOnce(&mut Keyboard) -> R) -> R {
        critical_section::with(|cs| {
            let mut guard = KEYBOARD.borrow_ref_mut(cs);
            // `put` comes before anything that could ask.
            f(guard.as_mut().expect("a keyboard"))
        })
    }
}

/// Build the keyboard in the fastest memory, which has just enough room.
pub fn build(board: Board<KEYS, GLOW>) -> &'static mut Keyboard {
    #[link_section = ".dtcm.keyboard"]
    static mut PLACE: core::mem::MaybeUninit<Keyboard> = core::mem::MaybeUninit::uninit();
    static ONCE: static_cell::ConstStaticCell<()> = static_cell::ConstStaticCell::new(());
    ONCE.take();
    // SAFETY: `ONCE` lets only one caller through.
    unsafe { (*core::ptr::addr_of_mut!(PLACE)).write(Keyboard::new(board)) }
}

pub fn put(keyboard: &'static mut Keyboard) {
    critical_section::with(|cs| KEYBOARD.replace(cs, Some(keyboard)));
}

pub fn restart() -> ! {
    // Dark first: the LEDs would keep their last colours.
    for zone in crate::lights::SUPPLIES {
        heh87_board::pins::set(pac::GPIOE, zone, false);
    }
    cortex_m::peripheral::SCB::sys_reset()
}
