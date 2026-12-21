use crate::HYSTERESIS_UM;
use heh_protocol::{GroupMode, GROUP_KEYS};

/// Up to six keys that limit each other. Unused places are never held.
#[derive(Clone, Copy, Debug, Default)]
pub struct Group {
    /// Held keys, oldest first.
    order: [u8; GROUP_KEYS],
    count: usize,
    deepest: u8,
    turn: u8,
    since: u32,
}

impl Group {
    /// `held`: state of each key on its own. Returns what may be reported.
    pub fn update(
        &mut self,
        now_ms: u32,
        held: [bool; GROUP_KEYS],
        travel: [u16; GROUP_KEYS],
        mode: GroupMode,
        turn_ms: u16,
    ) -> [bool; GROUP_KEYS] {
        let mut n = 0;
        for i in 0..self.count {
            if held[self.order[i] as usize] {
                self.order[n] = self.order[i];
                n += 1;
            }
        }
        self.count = n;
        for (k, down) in held.iter().enumerate() {
            if *down && !self.order[..self.count].contains(&(k as u8)) {
                self.order[self.count] = k as u8;
                self.count += 1;
            }
        }
        let order = &self.order[..self.count];
        let (Some(first), Some(last)) = (order.first(), order.last()) else { return [false; GROUP_KEYS] };
        let mut second = *last;
        let one = match mode {
            GroupMode::Last => *last,
            GroupMode::First => *first,
            GroupMode::Listed => order.iter().copied().min().unwrap_or(*first),
            GroupMode::LastTwo => {
                second = order[self.count.saturating_sub(2)];
                *last
            }
            GroupMode::Deepest => {
                if !order.contains(&self.deepest) {
                    self.deepest = *first;
                }
                for k in order {
                    // Noise must not flip two equally deep keys back and forth.
                    if travel[*k as usize] > travel[self.deepest as usize].saturating_add(HYSTERESIS_UM) {
                        self.deepest = *k;
                    }
                }
                self.deepest
            }
            GroupMode::Turns => {
                let at = order.iter().position(|k| *k == self.turn);
                let over = now_ms.wrapping_sub(self.since) >= turn_ms.max(1) as u32;
                if at.is_none() || (self.count > 1 && over) {
                    self.turn = order[at.map_or(self.count - 1, |i| (i + 1) % self.count)];
                    self.since = now_ms;
                }
                self.turn
            }
        };
        if mode != GroupMode::LastTwo {
            second = one;
        }
        core::array::from_fn(|k| k as u8 == one || k as u8 == second)
    }
}
