//! 16-bit keycodes.
//!
//! ```text
//! 0x0000          none
//! 0x0001          transparent (use the layer below)
//! 0x0004..=0x00E7 HID keyboard usage
//! 0x0100..=0x01FF media, see `media`
//! 0x0300 | op<<4 | layer   layer keys, see `LayerOp`
//! 0x0400 | n      macro
//! 0x0500..        keyboard control, see `system`
//! 0x2000 | mods<<8 | usage   mod-tap  (mods: ctrl 1, shift 2, alt 4, gui 8, right-hand 16)
//! 0x4000 | layer<<8 | usage  layer-tap
//! ```

pub const NO: u16 = 0;
pub const TRANSPARENT: u16 = 1;

pub mod media {
    pub const MUTE: u16 = 0x0100;
    pub const VOL_UP: u16 = 0x0101;
    pub const VOL_DOWN: u16 = 0x0102;
    pub const PLAY: u16 = 0x0103;
    pub const NEXT: u16 = 0x0104;
    pub const PREV: u16 = 0x0105;
    pub const STOP: u16 = 0x0106;
    pub const BRIGHT_UP: u16 = 0x0107;
    pub const BRIGHT_DOWN: u16 = 0x0108;
    pub const CALC: u16 = 0x0109;
    pub const BROWSER: u16 = 0x010A;
    pub const MAIL: u16 = 0x010B;

    /// HID consumer-page usage for the firmware to send.
    pub fn usage(code: u16) -> Option<u16> {
        Some(match code {
            MUTE => 0xE2,
            VOL_UP => 0xE9,
            VOL_DOWN => 0xEA,
            PLAY => 0xCD,
            NEXT => 0xB5,
            PREV => 0xB6,
            STOP => 0xB7,
            BRIGHT_UP => 0x6F,
            BRIGHT_DOWN => 0x70,
            CALC => 0x192,
            BROWSER => 0x196,
            MAIL => 0x18A,
            _ => return None,
        })
    }
}

pub mod system {
    pub const BOOTLOADER: u16 = 0x0500;
    pub const REBOOT: u16 = 0x0501;
    pub const WIN_LOCK: u16 = 0x0502;
    pub const PROFILE_NEXT: u16 = 0x0503;
    /// `PROFILE + n` selects profile n.
    pub const PROFILE: u16 = 0x0510;
    pub const LED_TOGGLE: u16 = 0x0520;
    pub const LED_NEXT: u16 = 0x0521;
    pub const LED_PREV: u16 = 0x0522;
    pub const LED_BRIGHTER: u16 = 0x0523;
    pub const LED_DIMMER: u16 = 0x0524;
    pub const LED_FASTER: u16 = 0x0525;
    pub const LED_SLOWER: u16 = 0x0526;
    pub const LED_HUE: u16 = 0x0527;
    pub const GLOW_TOGGLE: u16 = 0x0528;
    pub const GLOW_NEXT: u16 = 0x0529;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LayerOp {
    /// Active while held.
    Momentary = 0,
    Toggle = 1,
    /// Switch to the layer and stay there.
    To = 2,
    Default = 3,
    /// Active for the next key only.
    OneShot = 4,
}

pub const fn layer(op: LayerOp, layer: u8) -> u16 {
    0x0300 | (op as u16) << 4 | (layer & 0xF) as u16
}
pub const fn macro_key(n: u8) -> u16 {
    0x0400 | n as u16
}
pub const fn mod_tap(mods: u8, usage: u8) -> u16 {
    0x2000 | ((mods & 0x1F) as u16) << 8 | usage as u16
}
pub const fn layer_tap(layer: u8, usage: u8) -> u16 {
    0x4000 | ((layer & 0xF) as u16) << 8 | usage as u16
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keycode {
    None,
    Transparent,
    Key(u8),
    Media(u16),
    Layer(LayerOp, u8),
    Macro(u8),
    System(u16),
    ModTap { mods: u8, usage: u8 },
    LayerTap { layer: u8, usage: u8 },
    Unknown(u16),
}

impl From<u16> for Keycode {
    fn from(c: u16) -> Self {
        let lo = c as u8;
        match c {
            0 => Keycode::None,
            1 => Keycode::Transparent,
            0x0004..=0x00E7 => Keycode::Key(lo),
            0x0100..=0x01FF => Keycode::Media(c),
            0x0300..=0x034F => {
                let op = match lo >> 4 {
                    0 => LayerOp::Momentary,
                    1 => LayerOp::Toggle,
                    2 => LayerOp::To,
                    3 => LayerOp::Default,
                    _ => LayerOp::OneShot,
                };
                Keycode::Layer(op, lo & 0xF)
            }
            0x0400..=0x04FF => Keycode::Macro(lo),
            0x0500..=0x05FF => Keycode::System(c),
            0x2000..=0x3FFF => Keycode::ModTap { mods: (c >> 8) as u8 & 0x1F, usage: lo },
            0x4000..=0x4FFF => Keycode::LayerTap { layer: (c >> 8) as u8 & 0xF, usage: lo },
            _ => Keycode::Unknown(c),
        }
    }
}
