use crate::HYSTERESIS_UM;
use heh_protocol::Actuation;

/// Actuation point and rapid trigger state of one key.
#[derive(Clone, Copy, Debug, Default)]
pub struct Trigger {
    pressed: bool,
    /// Rapid trigger is tracking the direction of travel.
    tracking: bool,
    /// Deepest point while pressed, shallowest while released.
    extreme: u16,
}

impl Trigger {
    pub fn pressed(&self) -> bool {
        self.pressed
    }

    /// Pressed, or rapid trigger is following the key.
    pub fn busy(&self) -> bool {
        self.pressed || self.tracking
    }

    pub fn update(&mut self, z: u16, act: &Actuation) -> bool {
        let point = act.point_um.max(1);
        let reset = point.saturating_sub(HYSTERESIS_UM);

        if !act.rapid_trigger {
            self.tracking = false;
            self.pressed = if self.pressed { z != 0 && z >= reset } else { z >= point };
            return self.pressed;
        }

        if !self.tracking {
            if z >= point {
                *self = Self { pressed: true, tracking: true, extreme: z };
            } else if z < reset {
                self.pressed = false;
            }
            return self.pressed;
        }

        if z == 0 || (!act.continuous && z < reset) {
            *self = Self::default();
        } else if self.pressed {
            self.extreme = self.extreme.max(z);
            if self.extreme - z >= act.release_um.max(1) {
                (self.pressed, self.extreme) = (false, z);
            }
        } else {
            self.extreme = self.extreme.min(z);
            if z - self.extreme >= act.press_um.max(1) {
                (self.pressed, self.extreme) = (true, z);
            }
        }
        self.pressed
    }
}
