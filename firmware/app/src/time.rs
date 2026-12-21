//! Time for embassy. One tick is one frame, so nothing needs a timer of its own.

use core::cell::{Cell, RefCell};
use core::task::Waker;
use critical_section::Mutex;
use embassy_time_driver::Driver;
use embassy_time_queue_utils::Queue;

struct Frames {
    now: Mutex<Cell<u64>>,
    next: Mutex<Cell<u64>>,
    queue: Mutex<RefCell<Queue>>,
}

embassy_time_driver::time_driver_impl!(static FRAMES: Frames = Frames {
    now: Mutex::new(Cell::new(0)),
    next: Mutex::new(Cell::new(u64::MAX)),
    queue: Mutex::new(RefCell::new(Queue::new())),
});

impl Driver for Frames {
    fn now(&self) -> u64 {
        critical_section::with(|cs| self.now.borrow(cs).get())
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        critical_section::with(|cs| {
            if self.queue.borrow_ref_mut(cs).schedule_wake(at, waker) {
                self.next.borrow(cs).set(at.min(self.next.borrow(cs).get()));
            }
        });
    }
}

/// A frame has passed.
pub fn tick() {
    critical_section::with(|cs| {
        let now = FRAMES.now.borrow(cs).get() + 1;
        FRAMES.now.borrow(cs).set(now);
        if now >= FRAMES.next.borrow(cs).get() {
            FRAMES.next.borrow(cs).set(FRAMES.queue.borrow_ref_mut(cs).next_expiration(now));
        }
    });
}
