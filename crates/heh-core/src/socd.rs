use crate::HYSTERESIS_UM;
use heh_protocol::SocdMode;

/// Resolves two opposing keys. Index 0 is the primary key, 1 its partner.
#[derive(Clone, Copy, Debug, Default)]
pub struct Socd {
    held: [bool; 2],
    first: usize,
    last: usize,
    deeper: usize,
}

impl Socd {
    /// `held`: state of each key on its own. Returns what may be reported.
    pub fn update(&mut self, held: [bool; 2], travel: [u16; 2], mode: SocdMode, both_um: u16) -> [bool; 2] {
        let deepest = (travel[1] > travel[0]) as usize;
        match (held[0] && !self.held[0], held[1] && !self.held[1]) {
            // Same scan: the key that got further was earlier.
            (true, true) => (self.first, self.last) = (deepest, 1 - deepest),
            (true, false) => self.last = 0,
            (false, true) => self.last = 1,
            _ => {}
        }
        if held[0] != held[1] {
            self.first = held[1] as usize;
            self.deeper = self.first;
        }
        self.held = held;
        if !(held[0] && held[1]) || (both_um != 0 && travel[0].min(travel[1]) >= both_um) {
            return held;
        }
        // Noise must not flip two equally deep keys back and forth.
        if travel[1 - self.deeper] > travel[self.deeper].saturating_add(HYSTERESIS_UM) {
            self.deeper = 1 - self.deeper;
        }
        let winner = match mode {
            SocdMode::LastInput => self.last,
            SocdMode::FirstInput => self.first,
            SocdMode::PrimaryWins => 0,
            SocdMode::PartnerWins => 1,
            SocdMode::Deeper => self.deeper,
            SocdMode::Neutral => return [false; 2],
        };
        [winner == 0, winner == 1]
    }
}
