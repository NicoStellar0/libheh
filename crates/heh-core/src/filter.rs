use heh_protocol::FilterStrength;

/// Smooths a still key and gets out of the way of a moving one: the weight of a
/// new sample grows with the square of its distance from the average, reaching
/// 100 % at six standard deviations. Real strokes therefore pass undelayed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter {
    /// 16.8 fixed point.
    state: u32,
    primed: bool,
}

impl Filter {
    pub fn update(&mut self, sample: u16, strength: FilterStrength, noise_x10: u16) -> u16 {
        let x = (sample as u32) << 8;
        let base: u32 = match strength {
            FilterStrength::Off => 256,
            FilterStrength::Low => 96,
            FilterStrength::Medium => 40,
            FilterStrength::High => 16,
        };
        if !self.primed || base == 256 {
            self.primed = true;
            self.state = x;
            return sample;
        }
        // Magnitudes instead of signed 64-bit maths: this runs for every key in
        // every scan, and nothing below exceeds 32 bits.
        let away = x.abs_diff(self.state);
        let six_sigma = (noise_x10.max(10) as u32 * 6 / 10) << 8;
        if away >= six_sigma {
            self.state = x;
            return sample;
        }
        let ratio = away * 256 / six_sigma;
        let step = away * (ratio * ratio / 256).max(base) / 256;
        self.state = if x > self.state { self.state + step } else { self.state - step };
        ((self.state + 128) >> 8).min(65535) as u16
    }
}
