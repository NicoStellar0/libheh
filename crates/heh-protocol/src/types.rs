//! Records exchanged over the wire.

use crate::packet::wire_enum;
use crate::wire::{Reader, Wire, Writer};

pub const MAX_LAYOUT_GROUPS: usize = 8;
pub const CURVE_POINTS: usize = 65;
pub const MACRO_STEPS: usize = 32;
/// `KeyShape::group` / `KeyShape::led` value for "none".
pub const NONE: u8 = 0xFF;

/// Tiny flag-set helper, so the crate needs no dependencies.
macro_rules! flags {
    ($(#[$m:meta])* $name:ident: $t:ty { $($(#[$fm:meta])* $f:ident = $b:expr),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
        pub struct $name(pub $t);
        impl $name {
            $($(#[$fm])* pub const $f: $name = $name(1 << $b);)+
            pub const fn has(self, o: $name) -> bool { self.0 & o.0 == o.0 }
            pub const fn with(self, o: $name) -> $name { $name(self.0 | o.0) }
            pub fn set(&mut self, o: $name, on: bool) {
                if on { self.0 |= o.0 } else { self.0 &= !o.0 }
            }
        }
    };
}

wire_enum!(
/// Informational only: the web driver never changes behaviour based on it.
Mcu {
    Other = 0,
    Stm32F4 = 1,
    Stm32F7 = 2,
    Stm32H7 = 3,
    Stm32G4 = 4,
    At32F405 = 5,
    At32F402 = 6,
    Rp2040 = 7,
    Rp2350 = 8,
    Gd32 = 9,
    Ch32 = 10,
    Nrf52 = 11,
    Esp32S3 = 12,
    Hpm5300 = 13,
    Simulated = 255,
});

impl Mcu {
    pub fn name(self) -> &'static str {
        match self {
            Mcu::Other => "Unknown MCU",
            Mcu::Stm32F4 => "STM32F4",
            Mcu::Stm32F7 => "STM32F7",
            Mcu::Stm32H7 => "STM32H7",
            Mcu::Stm32G4 => "STM32G4",
            Mcu::At32F405 => "AT32F405",
            Mcu::At32F402 => "AT32F402",
            Mcu::Rp2040 => "RP2040",
            Mcu::Rp2350 => "RP2350",
            Mcu::Gd32 => "GD32",
            Mcu::Ch32 => "CH32",
            Mcu::Nrf52 => "nRF52",
            Mcu::Esp32S3 => "ESP32-S3",
            Mcu::Hpm5300 => "HPM5300",
            Mcu::Simulated => "Simulated",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    pub protocol: u16,
    pub firmware: [u8; 3],
    pub mcu: Mcu,
}

impl Hello {
    const MAGIC: [u8; 4] = *b"HEH1";
}

impl Wire for Hello {
    const SIZE: usize = 10;
    fn write(&self, w: &mut Writer) {
        w.bytes(&Self::MAGIC);
        w.u16(self.protocol);
        w.bytes(&self.firmware);
        w.u8(self.mcu as u8);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        if r.bytes(4)? != Self::MAGIC {
            return None;
        }
        Some(Self {
            protocol: r.u16()?,
            firmware: r.bytes(3)?.try_into().ok()?,
            mcu: Mcu::from_u8(r.u8()?).unwrap_or(Mcu::Other),
        })
    }
}

flags!(
/// What the firmware can do. The web driver hides everything not listed here.
Features: u32 {
    RAPID_TRIGGER = 0,
    CONTINUOUS_RT = 1,
    SOCD = 2,
    DKS = 3,
    MOD_TAP = 4,
    TOGGLE = 5,
    MACROS = 6,
    NKRO = 7,
    /// Thermal drift compensation.
    TEMP_COMP = 8,
    /// Uploadable lighting programs.
    CUSTOM_FX = 9,
    /// Frames streamed from the browser (games).
    LED_STREAM = 10,
    BOOTLOADER = 11,
    /// Per-switch magnet curves.
    CURVES = 12,
    /// [`AdvancedKind::OnRelease`].
    ON_RELEASE = 13,
    /// [`AdvancedKind::Group`].
    GROUPS = 14,
    /// [`MacroStep::Repeat`].
    MACRO_REPEAT = 15,
    /// A colour of its own for every LED, see [`PAINTED`].
    PAINT = 16,
    /// Profile names.
    NAMES = 17,
    /// New firmware over this protocol, see [`crate::update`].
    UPDATE = 18,
    /// Keys that act as an Xbox controller, see [`PadInput`].
    CONTROLLER = 19,
    /// Keys that light up for Caps Lock and other states, see [`Indicator`].
    INDICATORS = 20,
    /// [`crate::keycode::mouse`].
    MOUSE = 21,
    /// [`crate::keycode::GRAVE_ESC`], [`crate::keycode::shortcut`] and all of
    /// [`crate::keycode::media`].
    MORE_KEYS = 22,
    /// This is the boot loader, waiting for firmware. There is no keyboard
    /// behind it: only `UPDATE`, the descriptor and a restart work.
    RECOVERY = 23,
});

flags!(PollingRates: u8 {
    HZ_1000 = 0,
    HZ_2000 = 1,
    HZ_4000 = 2,
    HZ_8000 = 3,
});

wire_enum!(PollingRate { Hz1000 = 0, Hz2000 = 1, Hz4000 = 2, Hz8000 = 3 });

impl PollingRate {
    pub fn hz(self) -> u32 {
        1000 << (self as u8)
    }
    pub fn flag(self) -> PollingRates {
        PollingRates(1 << (self as u8))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub features: Features,
    pub polling: PollingRates,
    /// Sensor positions, including those of layout alternates.
    pub keys: u8,
    pub layers: u8,
    pub profiles: u8,
    pub advanced_slots: u8,
    pub macros: u8,
    pub curves: u8,
    /// 0 = the board has no per-key LEDs.
    pub per_key_leds: u8,
    /// 0 = the board has no underglow.
    pub underglow_leds: u8,
    /// Built-in effects with an id below this are supported.
    pub effects: u8,
    pub fx_slots: u8,
    pub fx_max_len: u16,
    pub adc_bits: u8,
    pub scan_hz: u32,
    pub descriptor_len: u16,
}

impl Wire for Capabilities {
    const SIZE: usize = 24;
    fn write(&self, w: &mut Writer) {
        w.u32(self.features.0);
        w.u8(self.polling.0);
        for v in [
            self.keys,
            self.layers,
            self.profiles,
            self.advanced_slots,
            self.macros,
            self.curves,
            self.per_key_leds,
            self.underglow_leds,
            self.effects,
            self.fx_slots,
        ] {
            w.u8(v);
        }
        w.u16(self.fx_max_len);
        w.u8(self.adc_bits);
        w.u32(self.scan_hz);
        w.u16(self.descriptor_len);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Self {
            features: Features(r.u32()?),
            polling: PollingRates(r.u8()?),
            keys: r.u8()?,
            layers: r.u8()?,
            profiles: r.u8()?,
            advanced_slots: r.u8()?,
            macros: r.u8()?,
            curves: r.u8()?,
            per_key_leds: r.u8()?,
            underglow_leds: r.u8()?,
            effects: r.u8()?,
            fx_slots: r.u8()?,
            fx_max_len: r.u16()?,
            adc_bits: r.u8()?,
            scan_hz: r.u32()?,
            descriptor_len: r.u16()?,
        })
    }
}

wire_enum!(FilterStrength { Off = 0, Low = 1, Medium = 2, High = 3 });

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub polling: PollingRate,
    pub nkro: bool,
    pub profile: u8,
    pub filter: FilterStrength,
    pub temp_comp: bool,
    /// Keep learning deeper bottom-out points while typing.
    pub auto_calibrate: bool,
    pub win_lock: bool,
    /// Lights off after this many idle minutes. 0 = never.
    pub led_timeout_min: u8,
    /// Travel ignored right after rest.
    pub top_deadzone_um: u16,
    /// Travel ignored right before bottom-out.
    pub bottom_deadzone_um: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            polling: PollingRate::Hz1000,
            nkro: true,
            profile: 0,
            filter: FilterStrength::Low,
            temp_comp: true,
            auto_calibrate: true,
            win_lock: false,
            led_timeout_min: 10,
            top_deadzone_um: 100,
            bottom_deadzone_um: 100,
        }
    }
}

impl Wire for Settings {
    const SIZE: usize = 12;
    fn write(&self, w: &mut Writer) {
        w.u8(self.polling as u8);
        w.bool(self.nkro);
        w.u8(self.profile);
        w.u8(self.filter as u8);
        w.bool(self.temp_comp);
        w.bool(self.auto_calibrate);
        w.bool(self.win_lock);
        w.u8(self.led_timeout_min);
        w.u16(self.top_deadzone_um);
        w.u16(self.bottom_deadzone_um);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Self {
            polling: PollingRate::from_u8(r.u8()?)?,
            nkro: r.bool()?,
            profile: r.u8()?,
            filter: FilterStrength::from_u8(r.u8()?)?,
            temp_comp: r.bool()?,
            auto_calibrate: r.bool()?,
            win_lock: r.bool()?,
            led_timeout_min: r.u8()?,
            top_deadzone_um: r.u16()?,
            bottom_deadzone_um: r.u16()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Actuation {
    pub point_um: u16,
    pub press_um: u16,
    pub release_um: u16,
    pub rapid_trigger: bool,
    /// Keep rapid trigger active above the actuation point until full release.
    pub continuous: bool,
}

impl Default for Actuation {
    fn default() -> Self {
        Self { point_um: 1500, press_um: 300, release_um: 300, rapid_trigger: false, continuous: false }
    }
}

impl Wire for Actuation {
    const SIZE: usize = 8;
    fn write(&self, w: &mut Writer) {
        w.u16(self.point_um);
        w.u16(self.press_um);
        w.u16(self.release_um);
        w.u8(self.rapid_trigger as u8 | (self.continuous as u8) << 1);
        w.u8(0);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let (point_um, press_um, release_um, f, _) = (r.u16()?, r.u16()?, r.u16()?, r.u8()?, r.u8()?);
        Some(Self { point_um, press_um, release_um, rapid_trigger: f & 1 != 0, continuous: f & 2 != 0 })
    }
}

wire_enum!(
/// What happens while both keys of a pair are held.
SocdMode {
    /// The most recent press wins ("Snap Tap").
    LastInput = 0,
    /// The first press wins until released.
    FirstInput = 1,
    /// The key this slot is bound to always wins.
    PrimaryWins = 2,
    PartnerWins = 3,
    /// Both cancel out.
    Neutral = 4,
    /// The deeper key wins ("Rappy Snappy").
    Deeper = 5,
});

wire_enum!(
/// Which keys of a group may be down while several are held.
GroupMode {
    /// Only the most recent press.
    Last = 0,
    /// Only the oldest press.
    First = 1,
    /// Only the one listed first.
    Listed = 2,
    /// Only the deepest.
    Deepest = 3,
    /// The two most recent.
    LastTwo = 4,
    /// One after the other, over and over.
    Turns = 5,
});

/// Keys in a group, including the one the slot is bound to.
pub const GROUP_KEYS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AdvancedKind {
    #[default]
    Empty,
    Socd {
        partner: u8,
        mode: SocdMode,
        /// Past this depth on both keys, both register. 0 = off.
        both_um: u16,
    },
    /// Up to four keycodes with an action at each of the four stages of a stroke.
    /// `actions[i]`: 2 bits per stage (press, bottom, leave bottom, release);
    /// 0 = none / keep, 1 = tap, 2 = hold from here, 3 = release here.
    Dks { codes: [u16; 4], actions: [u8; 4], bottom_um: u16 },
    ModTap {
        tap: u16,
        hold: u16,
        term_ms: u16,
        /// Another key pressed before `term_ms` makes it a hold, otherwise a tap.
        hold_on_other: bool,
    },
    /// A tap latches the code until the next tap, holding works as usual.
    Toggle { code: u16, term_ms: u16 },
    /// The key itself while held, then another one for a moment after letting go.
    OnRelease { code: u16, hold_ms: u16 },
    /// Up to six keys that limit each other. The key of the slot comes first,
    /// unused places are [`NONE`].
    Group {
        others: [u8; GROUP_KEYS - 1],
        mode: GroupMode,
        /// How long each key stays down in [`GroupMode::Turns`].
        turn_ms: u16,
    },
}

impl AdvancedKind {
    /// Decides which physical keys count, before any keycode is looked up, and
    /// so applies on every layer.
    pub fn limits_keys(&self) -> bool {
        matches!(self, AdvancedKind::Socd { .. } | AdvancedKind::Group { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct AdvancedKey {
    pub layer: u8,
    pub key: u8,
    pub kind: AdvancedKind,
}

impl Wire for AdvancedKey {
    const SIZE: usize = 24;
    fn write(&self, w: &mut Writer) {
        let mut body = [0u8; 20];
        let mut b = Writer::new(&mut body);
        let tag = match self.kind {
            AdvancedKind::Empty => 0,
            AdvancedKind::Socd { partner, mode, both_um } => {
                b.u8(partner);
                b.u8(mode as u8);
                b.u16(both_um);
                1
            }
            AdvancedKind::Dks { codes, actions, bottom_um } => {
                codes.iter().for_each(|c| b.u16(*c));
                b.bytes(&actions);
                b.u16(bottom_um);
                2
            }
            AdvancedKind::ModTap { tap, hold, term_ms, hold_on_other } => {
                b.u16(tap);
                b.u16(hold);
                b.u16(term_ms);
                b.bool(hold_on_other);
                3
            }
            AdvancedKind::Toggle { code, term_ms } => {
                b.u16(code);
                b.u16(term_ms);
                4
            }
            AdvancedKind::OnRelease { code, hold_ms } => {
                b.u16(code);
                b.u16(hold_ms);
                5
            }
            AdvancedKind::Group { others, mode, turn_ms } => {
                b.bytes(&others);
                b.u8(mode as u8);
                b.u16(turn_ms);
                6
            }
        };
        w.bytes(&[tag, self.layer, self.key, 0]);
        w.bytes(&body);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let (tag, layer, key, _) = (r.u8()?, r.u8()?, r.u8()?, r.u8()?);
        let b = &mut Reader::new(r.bytes(20)?);
        let kind = match tag {
            0 => AdvancedKind::Empty,
            1 => AdvancedKind::Socd { partner: b.u8()?, mode: SocdMode::from_u8(b.u8()?)?, both_um: b.u16()? },
            2 => AdvancedKind::Dks {
                codes: [b.u16()?, b.u16()?, b.u16()?, b.u16()?],
                actions: b.bytes(4)?.try_into().ok()?,
                bottom_um: b.u16()?,
            },
            3 => AdvancedKind::ModTap { tap: b.u16()?, hold: b.u16()?, term_ms: b.u16()?, hold_on_other: b.bool()? },
            4 => AdvancedKind::Toggle { code: b.u16()?, term_ms: b.u16()? },
            5 => AdvancedKind::OnRelease { code: b.u16()?, hold_ms: b.u16()? },
            6 => AdvancedKind::Group {
                others: b.bytes(GROUP_KEYS - 1)?.try_into().ok()?,
                mode: GroupMode::from_u8(b.u8()?)?,
                turn_ms: b.u16()?,
            },
            _ => return None,
        };
        Some(Self { layer, key, kind })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MacroStep {
    #[default]
    End,
    Tap(u16),
    Press(u16),
    Release(u16),
    DelayMs(u16),
    /// Start again from the first step. 0: while the key is held, 1: until the
    /// macro is triggered again, otherwise: until it has played this many times.
    Repeat(u16),
}

impl Wire for MacroStep {
    const SIZE: usize = 4;
    fn write(&self, w: &mut Writer) {
        let (k, v) = match *self {
            MacroStep::End => (0, 0),
            MacroStep::Tap(v) => (1, v),
            MacroStep::Press(v) => (2, v),
            MacroStep::Release(v) => (3, v),
            MacroStep::DelayMs(v) => (4, v),
            MacroStep::Repeat(v) => (5, v),
        };
        w.u8(k);
        w.u8(0);
        w.u16(v);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let (k, _, v) = (r.u8()?, r.u8()?, r.u16()?);
        Some(match k {
            0 => MacroStep::End,
            1 => MacroStep::Tap(v),
            2 => MacroStep::Press(v),
            3 => MacroStep::Release(v),
            4 => MacroStep::DelayMs(v),
            5 => MacroStep::Repeat(v),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Calibration {
    /// Signal at rest and fully pressed. `bottom < rest` is valid: it only
    /// means that the magnet faces the sensor with the other pole.
    ///
    /// ADC values are always left-aligned to 16 bits (`raw << (16 - adc_bits)`),
    /// so averaging and oversampling gain real precision and nothing else has
    /// to know the converter's width.
    pub rest: u16,
    pub bottom: u16,
    /// Standard deviation at rest, in tenths of a 16-bit count.
    pub noise_x10: u16,
    /// Curve slot this key uses.
    pub curve: u8,
    pub rest_ok: bool,
    pub bottom_ok: bool,
}

impl Calibration {
    pub fn span(&self) -> u16 {
        self.rest.abs_diff(self.bottom)
    }
}

impl Wire for Calibration {
    const SIZE: usize = 8;
    fn write(&self, w: &mut Writer) {
        w.u16(self.rest);
        w.u16(self.bottom);
        w.u16(self.noise_x10);
        w.u8(self.curve);
        w.u8(self.rest_ok as u8 | (self.bottom_ok as u8) << 1);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let (rest, bottom, noise_x10, curve, f) = (r.u16()?, r.u16()?, r.u16()?, r.u8()?, r.u8()?);
        Some(Self { rest, bottom, noise_x10, curve, rest_ok: f & 1 != 0, bottom_ok: f & 2 != 0 })
    }
}

/// Sensor response of a switch model. `points[i]` is the normalised signal
/// (0 = rest, 65535 = bottom) at `i / 64` of the total travel, so it must start
/// at 0, end at 65535 and never decrease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Curve {
    /// Id in the public switch list. 0 = custom.
    pub switch_id: u16,
    pub travel_um: u16,
    pub points: [u16; CURVE_POINTS],
}

impl Curve {
    pub fn is_valid(&self) -> bool {
        self.travel_um >= 500
            && self.points[0] == 0
            && self.points[CURVE_POINTS - 1] == u16::MAX
            && self.points.windows(2).all(|w| w[0] <= w[1])
    }
}

impl Wire for Curve {
    const SIZE: usize = 4 + CURVE_POINTS * 2;
    fn write(&self, w: &mut Writer) {
        w.u16(self.switch_id);
        w.u16(self.travel_um);
        self.points.iter().for_each(|p| w.u16(*p));
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let (switch_id, travel_um) = (r.u16()?, r.u16()?);
        let mut points = [0; CURVE_POINTS];
        for p in &mut points {
            *p = r.u16()?;
        }
        Some(Self { switch_id, travel_um, points })
    }
}

wire_enum!(CalibrationPhase {
    Idle = 0,
    /// Hands off: samples rest value and noise of every key.
    Rest = 1,
    /// Waiting for every key to be pressed to the bottom.
    Bottom = 2,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalibrationStatus {
    pub phase: CalibrationPhase,
    pub done: u8,
    pub total: u8,
}

impl Wire for CalibrationStatus {
    const SIZE: usize = 3;
    fn write(&self, w: &mut Writer) {
        w.bytes(&[self.phase as u8, self.done, self.total]);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Self { phase: CalibrationPhase::from_u8(r.u8()?)?, done: r.u8()?, total: r.u8()? })
    }
}

/// Live state of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Analog {
    /// Left-aligned to 16 bits, like [`Calibration::rest`].
    pub raw: u16,
    pub travel_um: u16,
    pub pressed: bool,
}

impl Wire for Analog {
    const SIZE: usize = 4;
    fn write(&self, w: &mut Writer) {
        w.u16(self.raw);
        w.u16(self.travel_um.min(0x7FFF) | (self.pressed as u16) << 15);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let (raw, t) = (r.u16()?, r.u16()?);
        Some(Self { raw, travel_um: t & 0x7FFF, pressed: t & 0x8000 != 0 })
    }
}

wire_enum!(Zone { PerKey = 0, Underglow = 1 });

/// Effect ids from here on select the uploaded program `id - CUSTOM_EFFECT`.
pub const CUSTOM_EFFECT: u8 = 0xF0;
/// Effect id that shows [`crate::Blob::Paint`].
pub const PAINTED: u8 = 0xEF;

wire_enum!(
/// What a key does on the controller.
PadInput {
    None = 0,
    A = 1,
    B = 2,
    X = 3,
    Y = 4,
    Up = 5,
    Down = 6,
    Left = 7,
    Right = 8,
    Start = 9,
    Back = 10,
    Home = 11,
    /// Pressing a stick down.
    LeftStick = 12,
    RightStick = 13,
    LeftBumper = 14,
    RightBumper = 15,
    // From here on the depth of the key counts.
    LeftStickUp = 16,
    LeftStickDown = 17,
    LeftStickLeft = 18,
    LeftStickRight = 19,
    RightStickUp = 20,
    RightStickDown = 21,
    RightStickLeft = 22,
    RightStickRight = 23,
    LeftTrigger = 24,
    RightTrigger = 25,
});

impl PadInput {
    pub fn is_analog(self) -> bool {
        self as u8 >= PadInput::LeftStickUp as u8
    }
}

impl Wire for PadInput {
    const SIZE: usize = 1;
    fn write(&self, w: &mut Writer) {
        w.u8(*self as u8);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        Self::from_u8(r.u8()?)
    }
}

wire_enum!(
/// Which keys still type while the controller is on.
PadTyping {
    /// Those without a place on the controller.
    Others = 0,
    All = 1,
    Nothing = 2,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadOptions {
    pub on: bool,
    pub typing: PadTyping,
    /// Of two opposite directions the deeper one counts, not the difference.
    pub deeper_wins: bool,
    /// Diagonals reach into the corners, beyond what a round stick can do.
    pub square: bool,
    /// Travel (255 = bottom) to output (255 = full), by travel. Nothing comes
    /// out before the first point, and full output after the last.
    pub curve: [[u8; 2]; 4],
}

impl PadOptions {
    pub fn is_valid(&self) -> bool {
        self.curve.windows(2).all(|p| p[0][0] < p[1][0])
    }
}

impl Default for PadOptions {
    fn default() -> Self {
        Self {
            on: false,
            typing: PadTyping::Others,
            deeper_wins: true,
            square: false,
            curve: [[10, 30], [90, 100], [170, 180], [240, 255]],
        }
    }
}

impl Wire for PadOptions {
    const SIZE: usize = 12;
    fn write(&self, w: &mut Writer) {
        w.bool(self.on);
        w.u8(self.typing as u8);
        w.u8(self.deeper_wins as u8 | (self.square as u8) << 1);
        w.u8(0);
        w.bytes(self.curve.as_flattened());
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let (on, typing, f, _) = (r.bool()?, PadTyping::from_u8(r.u8()?)?, r.u8()?, r.u8()?);
        let mut curve = [[0; 2]; 4];
        curve.as_flattened_mut().copy_from_slice(r.bytes(8)?);
        Some(Self { on, typing, deeper_wins: f & 1 != 0, square: f & 2 != 0, curve })
    }
}

wire_enum!(
/// States that can light up keys. The first five are the LEDs of a HID
/// keyboard, in the order of their bits.
IndicatorKind {
    NumLock = 0,
    CapsLock = 1,
    ScrollLock = 2,
    Compose = 3,
    Kana = 4,
    WinLock = 5,
    Macro = 6,
    /// Another layer than the first is active. Lights the keys that do
    /// something else there, and darkens the rest.
    Layer = 7,
});

pub const INDICATOR_KEYS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indicator {
    pub on: bool,
    /// Red, green, blue.
    pub colour: [u8; 3],
    /// Unused places are [`NONE`].
    pub keys: [u8; INDICATOR_KEYS],
}

impl Default for Indicator {
    fn default() -> Self {
        Self { on: false, colour: [255; 3], keys: [NONE; INDICATOR_KEYS] }
    }
}

impl Wire for Indicator {
    const SIZE: usize = 8;
    fn write(&self, w: &mut Writer) {
        w.bool(self.on);
        w.bytes(&self.colour);
        w.bytes(&self.keys);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Self { on: r.bool()?, colour: r.bytes(3)?.try_into().ok()?, keys: r.bytes(4)?.try_into().ok()? })
    }
}

/// Profile name: UTF-8, padded with zeros.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Name(pub [u8; Name::SIZE]);

impl Name {
    /// Cuts off what does not fit, never in the middle of a character.
    pub fn new(text: &str) -> Self {
        let mut n = text.len().min(Self::SIZE);
        while !text.is_char_boundary(n) {
            n -= 1;
        }
        let mut name = [0; Self::SIZE];
        name[..n].copy_from_slice(&text.as_bytes()[..n]);
        Self(name)
    }
    pub fn as_str(&self) -> &str {
        let n = self.0.iter().position(|b| *b == 0).unwrap_or(Self::SIZE);
        core::str::from_utf8(&self.0[..n]).unwrap_or("")
    }
}

impl Wire for Name {
    const SIZE: usize = 20;
    fn write(&self, w: &mut Writer) {
        w.bytes(&self.0);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let name = Self(r.bytes(Self::SIZE)?.try_into().ok()?);
        core::str::from_utf8(&name.0).ok()?;
        Some(name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Hsv {
    pub h: u8,
    pub s: u8,
    pub v: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lighting {
    pub on: bool,
    pub effect: u8,
    pub brightness: u8,
    pub speed: u8,
    pub c1: Hsv,
    pub c2: Hsv,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            on: true,
            effect: 0,
            brightness: 160,
            speed: 110,
            c1: Hsv { h: 155, s: 255, v: 255 },
            c2: Hsv { h: 0, s: 255, v: 255 },
        }
    }
}

impl Wire for Lighting {
    const SIZE: usize = 10;
    fn write(&self, w: &mut Writer) {
        w.bool(self.on);
        w.bytes(&[self.effect, self.brightness, self.speed]);
        w.bytes(&[self.c1.h, self.c1.s, self.c1.v, self.c2.h, self.c2.s, self.c2.v]);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        let on = r.bool()?;
        let b = r.bytes(9)?;
        Some(Self {
            on,
            effect: b[0],
            brightness: b[1],
            speed: b[2],
            c1: Hsv { h: b[3], s: b[4], v: b[5] },
            c2: Hsv { h: b[6], s: b[7], v: b[8] },
        })
    }
}

/// One drawable cap. A sensor can own several shapes: a 7u spacebar position
/// may turn into a 1u key when another layout is chosen. Unit: 1/16 of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyShape {
    pub key: u8,
    /// LED under the cap, or [`NONE`].
    pub led: u8,
    /// Top-left corner.
    pub x: u16,
    pub y: u16,
    pub w: u8,
    pub h: u8,
    /// Layout group this shape depends on, or [`NONE`] if always present.
    pub group: u8,
    /// Bit `n` set: present when choice `n` of the group is active.
    pub choices: u8,
    /// [`Self::ISO_ENTER`], [`Self::STEPPED`].
    pub flags: u8,
}

impl KeyShape {
    /// 1.25u x 2u with a 0.25u notch to the left of its upper half.
    pub const ISO_ENTER: u8 = 1;
    /// Stepped caps lock: only the left 1.25u is raised.
    pub const STEPPED: u8 = 2;

    pub fn visible(&self, layout: &[u8]) -> bool {
        self.group == NONE || layout.get(self.group as usize).is_some_and(|c| *c < 8 && self.choices & (1 << c) != 0)
    }
}

impl Wire for KeyShape {
    const SIZE: usize = 11;
    fn write(&self, w: &mut Writer) {
        w.bytes(&[self.key, self.led]);
        w.u16(self.x);
        w.u16(self.y);
        w.bytes(&[self.w, self.h, self.group, self.choices, self.flags]);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Self {
            key: r.u8()?,
            led: r.u8()?,
            x: r.u16()?,
            y: r.u16()?,
            w: r.u8()?,
            h: r.u8()?,
            group: r.u8()?,
            choices: r.u8()?,
            flags: r.u8()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutGroup<'a> {
    pub name: &'a str,
    pub choices: &'a [&'a str],
}

/// Everything needed to draw a board the web driver has never seen. Firmware
/// keeps the encoded form in flash and serves it as [`crate::Blob::Descriptor`].
///
/// ```text
/// u8 version = 1 | str name | str vendor
/// u8 shape count  | KeyShape[]
/// u8 underglow    | (u16 x, u16 y)[]
/// u8 group count  | (str name, u8 choice count, str[] choices)[]
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Descriptor<'a> {
    pub name: &'a str,
    pub vendor: &'a str,
    pub shapes: &'a [KeyShape],
    pub underglow: &'a [(u16, u16)],
    pub groups: &'a [LayoutGroup<'a>],
}

impl Descriptor<'_> {
    pub const VERSION: u8 = 1;

    /// Returns the encoded length, or `None` if `out` is too small.
    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        if self.shapes.len() > 255 || self.underglow.len() > 255 || self.groups.len() > MAX_LAYOUT_GROUPS {
            return None;
        }
        let mut w = Writer::new(out);
        w.u8(Self::VERSION);
        w.str(self.name);
        w.str(self.vendor);
        w.u8(self.shapes.len() as u8);
        self.shapes.iter().for_each(|s| s.write(&mut w));
        w.u8(self.underglow.len() as u8);
        for (x, y) in self.underglow {
            w.u16(*x);
            w.u16(*y);
        }
        w.u8(self.groups.len() as u8);
        for g in self.groups {
            w.str(g.name);
            w.u8(g.choices.len() as u8);
            g.choices.iter().for_each(|c| w.str(c));
        }
        w.finish()
    }
}
