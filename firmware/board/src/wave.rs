//! Pulse widths for the three LED chains, which TIM1 plays at 800 kHz.

use heh_keyboard::heh87::{GLOW, KEYS};

/// Timer counts at 216 MHz: 1.25 us per bit, 0.3 us high for a 0 and 0.6 us
/// for a 1, in the middle of what the SK6812MINI-E accepts.
pub const PERIOD: u16 = 270;
const ZERO: u16 = 65;
const ONE: u16 = 135;

/// Keys 1 to 49 hang on the first chain, the others on the second.
const LEFT: usize = 49;
const BITS: usize = LEFT * 24;
/// Silence that makes the LEDs show what they got, 310 us.
const LATCH: usize = 248;
pub const SLOTS: usize = BITS + LATCH;

/// Aligned to cache lines, of which it fills whole ones.
#[repr(C, align(32))]
pub struct Wave(pub [[u16; 3]; SLOTS]);

impl Wave {
    pub const EMPTY: Self = Self([[0; 3]; SLOTS]);

    /// A zone without power gets no pulses at all, or it would draw its
    /// supply from the data line.
    pub fn draw(&mut self, keys: &[[u8; 3]; KEYS], glow: &[[u8; 3]; GLOW], powered: [bool; 2]) {
        let (left, right) = keys.split_at(LEFT);
        let chains = [(left, powered[0]), (right, powered[0]), (&glow[..], powered[1])];
        for (i, bits) in self.0[..BITS].as_chunks_mut::<24>().0.iter_mut().enumerate() {
            let colours = chains.map(|(leds, on)| {
                leds.get(i).filter(|_| on).map(|[r, g, b]| {
                    // Green first, highest bit first.
                    (*g as u32) << 16 | (*r as u32) << 8 | *b as u32
                })
            });
            for (n, slot) in bits.iter_mut().enumerate() {
                *slot = colours.map(|c| match c {
                    None => 0,
                    Some(c) if c >> (23 - n) & 1 != 0 => ONE,
                    Some(_) => ZERO,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the LEDs of one chain understand.
    fn read(wave: &Wave, chain: usize) -> Vec<[u8; 3]> {
        let mut bits = Vec::new();
        for slot in &wave.0 {
            match slot[chain] {
                0 => break,
                w => bits.push(w > PERIOD / 3),
            }
        }
        assert_eq!(bits.len() % 24, 0);
        let byte = |b: &[bool]| b.iter().fold(0, |v, b| v << 1 | *b as u8);
        bits.chunks(24).map(|l| [byte(&l[8..16]), byte(&l[..8]), byte(&l[16..])]).collect()
    }

    #[test]
    fn leds_get_their_colours() {
        let keys = std::array::from_fn(|i| [i as u8, 200 - i as u8, i as u8 ^ 0x55]);
        let glow = std::array::from_fn(|i| [255 - i as u8, 1, i as u8]);
        let mut wave = Wave::EMPTY;
        wave.draw(&keys, &glow, [true; 2]);
        assert_eq!(read(&wave, 0), keys[..49]);
        assert_eq!(read(&wave, 1), keys[49..]);
        assert_eq!(read(&wave, 2), glow);
        wave.draw(&keys, &glow, [false, true]);
        assert_eq!([0, 1, 2].map(|c| read(&wave, c).len()), [0, 0, 20]);
        assert!(wave.0[BITS..].iter().all(|s| *s == [0; 3]), "the pause stays silent");
    }

    #[test]
    fn fills_whole_cache_lines() {
        assert_eq!(size_of::<Wave>(), SLOTS * 6);
    }
}
