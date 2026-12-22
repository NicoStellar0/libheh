//! A word in memory that lasts through a restart, as long as there is power.
//! The firmware and the boot loader leave messages for each other there.

/// Asks the boot loader to stay in recovery mode.
pub const RECOVER: u32 = 0x4845_4852;
/// The firmware has only just been started. If RESET is pressed now, that is the
/// second press of two.
pub const STARTED: u32 = 0x4845_4853;
pub const NOTHING: u32 = 0;
/// How long the firmware waits before it replaces [`STARTED`].
pub const SECOND_PRESS_MS: u32 = 500;

/// Inside the DTCM, which has no cache. Neither program uses it otherwise.
const PLACE: *mut u32 = 0x2000_FFF0 as *mut u32;

pub fn write(note: u32) {
    // SAFETY: memory that the linker scripts leave alone.
    unsafe { PLACE.write_volatile(note) }
    cortex_m::asm::dsb();
}

/// After power on this can be anything.
pub fn read() -> u32 {
    // SAFETY: as above, and every value is a `u32`.
    unsafe { PLACE.read_volatile() }
}
