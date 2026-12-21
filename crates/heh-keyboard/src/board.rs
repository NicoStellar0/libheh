use crate::config::Code;
use heh_core::Magnet;
use heh_protocol::{KeyShape, LayoutGroup, Mcu, PollingRates};

pub const LAYERS: usize = 4;
pub const PROFILES: usize = 4;
pub const ADVANCED: usize = 32;
pub const MACROS: usize = 16;
pub const CURVES: usize = 4;
pub const FX_SLOTS: usize = 4;
pub const FX_MAX: usize = 512;

/// What is fixed when a keyboard is built.
#[derive(Clone, Copy)]
pub struct Board<const KEYS: usize, const GLOW: usize> {
    pub name: &'static str,
    pub vendor: &'static str,
    pub firmware: [u8; 3],
    pub mcu: Mcu,
    pub shapes: &'static [KeyShape],
    pub underglow: &'static [(u16, u16); GLOW],
    pub groups: &'static [LayoutGroup<'static>],
    pub keymap: &'static [[Code; KEYS]; LAYERS],
    /// Switch assumed until the user picks one.
    pub magnet: Magnet,
    pub travel_um: u16,
    /// Signal swing assumed for a key nobody has pressed yet, in 16-bit counts.
    /// Better too small than too large: the real one is learned while typing.
    pub assumed_span: u16,
    pub adc_bits: u8,
    /// Complete scans per millisecond.
    pub frames_per_ms: u32,
    pub polling: PollingRates,
    /// Space for a new firmware image.
    pub image_room: u32,
}
