//! A virtual HEH87: the firmware's own logic from `heh-keyboard`, fed by
//! simulated magnets, noise and heat.

mod sim;

pub use heh_keyboard::heh87;
pub use sim::{VirtualBoard, SIM_MAGNET};
