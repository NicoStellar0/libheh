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
        let delta = x as i64 - self.state as i64;
        let six_sigma = (noise_x10.max(10) as u64 * 6 / 10) << 8;
        let ratio = (delta.unsigned_abs() * 256 / six_sigma).min(256) as u32;
        let weight = (ratio * ratio / 256).max(base).min(256);
        self.state = (self.state as i64 + delta * weight as i64 / 256) as u32;
        ((self.state + 128) >> 8).min(65535) as u16
    }
}
