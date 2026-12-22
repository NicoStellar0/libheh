pub mod keyboard;
pub mod picture;
pub mod scope;
pub mod thumb;
pub mod widgets;

pub use keyboard::Keyboard;
pub use scope::Scope;
pub use widgets::{CodeSelect, Range, Segmented, Toggle};

/// Micrometres as millimetres.
pub fn mm(um: u16) -> String {
    format!("{:.2}", um as f32 / 1000.0)
}
