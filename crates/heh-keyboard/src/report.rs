//! What the computer gets to see.

use heh_core::Event;
use heh_protocol::keycode::media;

/// Modifiers, a reserved byte and six keys, as BIOS menus expect them, followed
/// by one bit per key. A computer that reads the descriptor uses the bits, one
/// that does not reads the first eight bytes. So one interface serves both.
pub const KEY_REPORT: usize = BOOT_REPORT + 28;
pub const BOOT_REPORT: usize = 8;

pub const KEY_REPORT_DESCRIPTOR: [u8; 49] = [
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x06, // Usage (Keyboard)
    0xA1, 0x01, // Collection (Application)
    0x05, 0x07, //   Usage Page (Keyboard)
    0x19, 0xE0, //   Usage Minimum (Left Ctrl)
    0x29, 0xE7, //   Usage Maximum (Right GUI)
    0x15, 0x00, //   Logical Minimum (0)
    0x25, 0x01, //   Logical Maximum (1)
    0x75, 0x01, //   Report Size (1)
    0x95, 0x08, //   Report Count (8)
    0x81, 0x02, //   Input (Data, Variable)
    0x95, 0x38, //   Report Count (56), the reserved byte and the six keys
    0x81, 0x03, //   Input (Constant)
    0x19, 0x00, //   Usage Minimum (0)
    0x29, 0xDF, //   Usage Maximum (0xDF)
    0x95, 0xE0, //   Report Count (224)
    0x81, 0x02, //   Input (Data, Variable)
    0x05, 0x08, //   Usage Page (LEDs)
    0x19, 0x01, //   Usage Minimum (Num Lock)
    0x29, 0x05, //   Usage Maximum (Kana)
    0x95, 0x05, //   Report Count (5)
    0x91, 0x02, //   Output (Data, Variable)
    0x95, 0x03, //   Report Count (3)
    0x91, 0x03, //   Output (Constant)
    0xC0, // End Collection
];

/// One 16-bit consumer usage, 0 for none.
pub const MEDIA_REPORT_DESCRIPTOR: [u8; 21] = [
    0x05, 0x0C, // Usage Page (Consumer)
    0x09, 0x01, // Usage (Consumer Control)
    0xA1, 0x01, // Collection (Application)
    0x19, 0x00, //   Usage Minimum (0)
    0x2A, 0xFF, 0x03, //   Usage Maximum (0x3FF)
    0x26, 0xFF, 0x03, //   Logical Maximum (0x3FF)
    0x75, 0x10, //   Report Size (16)
    0x95, 0x01, //   Report Count (1)
    0x81, 0x00, //   Input (Data, Array)
    0xC0, // End Collection
];

/// See [`heh_core::MouseReport`].
pub const MOUSE_REPORT_DESCRIPTOR: [u8; 59] = [
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x02, // Usage (Mouse)
    0xA1, 0x01, // Collection (Application)
    0x09, 0x01, //   Usage (Pointer)
    0xA1, 0x00, //   Collection (Physical)
    0x05, 0x09, //     Usage Page (Button)
    0x19, 0x01, //     Usage Minimum (1)
    0x29, 0x05, //     Usage Maximum (5)
    0x15, 0x00, //     Logical Minimum (0)
    0x25, 0x01, //     Logical Maximum (1)
    0x75, 0x01, //     Report Size (1)
    0x95, 0x05, //     Report Count (5)
    0x81, 0x02, //     Input (Data, Variable)
    0x95, 0x03, //     Report Count (3)
    0x81, 0x03, //     Input (Constant)
    0x05, 0x01, //     Usage Page (Generic Desktop)
    0x09, 0x30, //     Usage (X)
    0x09, 0x31, //     Usage (Y)
    0x09, 0x38, //     Usage (Wheel)
    0x15, 0x81, //     Logical Minimum (-127)
    0x25, 0x7F, //     Logical Maximum (127)
    0x75, 0x08, //     Report Size (8)
    0x95, 0x03, //     Report Count (3)
    0x81, 0x06, //     Input (Data, Variable, Relative)
    0x05, 0x0C, //     Usage Page (Consumer)
    0x0A, 0x38, 0x02, // Usage (AC Pan)
    0x95, 0x01, //     Report Count (1)
    0x81, 0x06, //     Input (Data, Variable, Relative)
    0xC0, //         End Collection
    0xC0, //       End Collection
];

/// Every key that is down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// One bit per usage. The last word holds the modifiers.
    keys: [u32; 8],
    pub media: u16,
}

impl Report {
    pub fn apply(&mut self, event: Event) {
        let mut set = |code: u16, down: bool| {
            if let Some(usage) = media::usage(code) {
                match down {
                    true => self.media = usage,
                    false if self.media == usage => self.media = 0,
                    false => {}
                }
            } else if let Some(word) = self.keys.get_mut(code as usize / 32) {
                let bit = 1 << (code % 32);
                *word = if down { *word | bit } else { *word & !bit };
            }
        };
        match event {
            Event::Down(code) => set(code, true),
            Event::Up(code) => set(code, false),
            Event::System(_) => {}
        }
    }

    pub fn is_down(&self, usage: u8) -> bool {
        self.keys[usage as usize / 32] & 1 << (usage % 32) != 0
    }

    /// Keys without the modifiers.
    fn count(&self) -> u32 {
        self.keys[..7].iter().map(|w| w.count_ones()).sum()
    }

    /// Without n-key rollover a seventh key changes nothing until another one
    /// is released. Modifiers always work.
    pub(crate) fn at_most_six(mut self, before: &Report) -> Report {
        if self.count() > 6 {
            self.keys[..7].copy_from_slice(&before.keys[..7]);
        }
        self
    }

    /// The first [`BOOT_REPORT`] bytes are a report for the boot protocol.
    pub fn bytes(&self) -> [u8; KEY_REPORT] {
        let mut out = [0; KEY_REPORT];
        out[0] = self.keys[7] as u8;
        if self.count() > 6 {
            // "Too many keys", as the boot protocol wants it.
            out[2..8].fill(1);
        } else {
            let down = (4..0xE0u8).filter(|u| self.is_down(*u));
            out[2..8].iter_mut().zip(down).for_each(|(b, usage)| *b = usage);
        }
        for (bytes, word) in out[BOOT_REPORT..].as_chunks_mut::<4>().0.iter_mut().zip(&self.keys) {
            *bytes = word.to_le_bytes();
        }
        out
    }

    /// Whether going from `before` straight to `after` would hide something
    /// that happened in between.
    fn hides(&self, before: &Report, after: &Report) -> bool {
        let keys = (0..8).any(|i| (before.keys[i] ^ self.keys[i]) & (self.keys[i] ^ after.keys[i]) != 0);
        keys || (before.media != self.media && self.media != after.media)
    }
}

const WAITING: usize = 8;

/// Reports on their way out. Usually none or one. If the computer collects them
/// more slowly than keys move, changes are put together, but never so that a
/// press and its release cancel out.
#[derive(Default)]
pub(crate) struct Queue {
    sent: Report,
    waiting: [Report; WAITING],
    count: usize,
}

impl Queue {
    pub fn last(&self) -> &Report {
        self.before(self.count)
    }

    fn before(&self, i: usize) -> &Report {
        if i == 0 {
            &self.sent
        } else {
            &self.waiting[i - 1]
        }
    }

    pub fn push(&mut self, new: Report) {
        if new == *self.last() {
            return;
        }
        if let Some(tail) = self.count.checked_sub(1) {
            if self.count == WAITING || !self.waiting[tail].hides(self.before(tail), &new) {
                self.count = tail;
                if new == *self.last() {
                    return;
                }
            }
        }
        self.waiting[self.count] = new;
        self.count += 1;
    }

    pub fn pop(&mut self) -> Option<Report> {
        self.count = self.count.checked_sub(1)?;
        self.sent = self.waiting[0];
        self.waiting.copy_within(1.., 0);
        Some(self.sent)
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}
