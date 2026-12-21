//! Which sample belongs to which key.
//!
//! All 12 multiplexers share their address lines. Every step puts one address
//! on them, and the three ADCs convert 14 channels each: first two that do not
//! go through a multiplexer, which gives the new address time to settle, then
//! their four multiplexers three times over. Eight steps make a frame.

use heh_keyboard::heh87::{DIRECT, KEYS, SENSORS};

pub const STEPS: usize = 8;
pub const RANKS: usize = 14;
/// Samples of one ADC in a frame.
pub const SAMPLES: usize = STEPS * RANKS;
const EARLY: usize = 2;
const REPEATS: usize = 3;

/// ADC channels in the order of conversion.
pub const CHANNELS: [[u8; RANKS]; 3] = [
    // Nothing of its own, so the first two are thrown away. PA4 to PA7.
    [4, 4, 4, 5, 6, 7, 4, 5, 6, 7, 4, 5, 6, 7],
    // Key 97 on PA3. PB0, PB1, PC4, PC5.
    [3, 3, 8, 9, 14, 15, 8, 9, 14, 15, 8, 9, 14, 15],
    // Thermistors on PA0 and PA1. PC0 to PC3.
    [0, 1, 10, 11, 12, 13, 10, 11, 12, 13, 10, 11, 12, 13],
];

/// Values for the set/reset register of port E: A0 to A2 on PE7 to PE9.
pub const ADDRESSES: [u32; STEPS] = {
    let mut out = [0; STEPS];
    let mut a = 0;
    while a < STEPS {
        let (high, low) = ((a as u32) << 7, (!a as u32 & 7) << 7);
        out[a] = high | low << 16;
        a += 1;
    }
    out
};

/// ADC and first sample of every key.
const PLACES: [(u8, u8); KEYS] = {
    let mut out = [(0, 0); KEYS];
    let mut k = 0;
    while k < KEYS {
        let (mux, address) = SENSORS[k];
        out[k] = match mux {
            DIRECT => (1, 0),
            _ => (mux / 4, address * RANKS as u8 + EARLY as u8 + mux % 4),
        };
        k += 1;
    }
    out
};

pub type Frame = [[u16; SAMPLES]; 3];

/// Every key, averaged and left-aligned to 16 bits.
pub fn keys(frame: &Frame, out: &mut [u16; KEYS]) {
    for (k, (value, (adc, first))) in out.iter_mut().zip(&PLACES).enumerate() {
        let samples = &frame[*adc as usize];
        *value = if SENSORS[k].0 == DIRECT {
            // Two samples in every step, 16 in all.
            (0..STEPS).map(|s| samples[s * RANKS] + samples[s * RANKS + 1]).sum()
        } else {
            let sum: u32 = (0..REPEATS).map(|r| samples[*first as usize + r * 4] as u32).sum();
            (sum * 16 / REPEATS as u32) as u16
        };
    }
}

/// Both thermistors, as 12-bit values.
pub fn thermistors(frame: &Frame) -> [u16; 2] {
    [0, 1].map(|n| (0..STEPS).map(|s| frame[2][s * RANKS + n]).sum::<u16>() / STEPS as u16)
}

/// Current the LEDs may draw, from the warmer thermistor. They are 10 kOhm NTC
/// (B about 3950) below 10 kOhm: 25 C is half scale, 70 C is 612, 85 C is 401.
/// A cable that is not connected reads as cold, a short as hot.
pub fn led_budget_ma(thermistors: [u16; 2]) -> u32 {
    const FULL_MA: u32 = 600;
    const WARM: u32 = 612;
    const HOT: u32 = 401;
    let t = thermistors[0].min(thermistors[1]) as u32;
    t.clamp(HOT, WARM).saturating_sub(HOT) * FULL_MA / (WARM - HOT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Converts like the hardware does: `volts` tells the value of an ADC
    /// channel while an address is on the multiplexers.
    fn scan(volts: impl Fn(usize, u8, usize) -> u16) -> Frame {
        let mut frame = [[0; SAMPLES]; 3];
        for (adc, samples) in frame.iter_mut().enumerate() {
            for (n, s) in samples.iter_mut().enumerate() {
                *s = volts(adc, CHANNELS[adc][n % RANKS], n / RANKS);
            }
        }
        frame
    }

    /// Pins from the specification: multiplexer 0 to 11 to ADC and channel.
    const PINS: [(usize, u8); 12] =
        [(0, 4), (0, 5), (0, 6), (0, 7), (1, 8), (1, 9), (1, 14), (1, 15), (2, 10), (2, 11), (2, 12), (2, 13)];

    #[test]
    fn every_key_gets_its_own_sensor() {
        for (key, (mux, address)) in SENSORS.iter().enumerate() {
            let (adc, channel) = if *mux == DIRECT { (1, 3) } else { PINS[*mux as usize] };
            let frame = scan(|a, c, step| {
                let on = *mux == DIRECT || step == *address as usize;
                ((a, c) == (adc, channel) && on) as u16 * 3000
            });
            let mut out = [0; KEYS];
            keys(&frame, &mut out);
            for (k, v) in out.iter().enumerate() {
                assert_eq!(*v, if k == key { 48_000 } else { 0 }, "key {k} while {key} is on");
            }
        }
    }

    #[test]
    fn full_scale_fits() {
        let mut out = [0; KEYS];
        keys(&[[4095; SAMPLES]; 3], &mut out);
        assert!(out.iter().all(|v| *v == 65_520));
        assert_eq!(thermistors(&[[4095; SAMPLES]; 3]), [4095; 2]);
    }

    #[test]
    fn addresses_set_and_clear_the_right_pins() {
        for (a, value) in ADDRESSES.iter().enumerate() {
            for old in [0u32, 0xFFFF] {
                let new = (old & !(value >> 16)) | (value & 0xFFFF);
                assert_eq!(new >> 7 & 7, a as u32);
                assert_eq!(new & !(7 << 7), old & !(7 << 7), "other pins stay");
            }
        }
    }

    #[test]
    fn heat_dims_the_leds() {
        assert_eq!(led_budget_ma([2048, 4095]), 600);
        assert_eq!(led_budget_ma([2048, 401]), 0);
        assert_eq!(led_budget_ma([0, 2048]), 0);
        assert!((250..350).contains(&led_budget_ma([500, 2048])));
        let frame = scan(|a, c, _| if (a, c) == (2, 1) { 500 } else { 2000 });
        assert_eq!(thermistors(&frame), [2000, 500]);
    }
}
