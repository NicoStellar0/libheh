use crate::board::*;
use heh_core::Bindings;
use heh_protocol::*;

/// A keycode as a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code(pub u16);
impl Wire for Code {
    const SIZE: usize = 2;
    fn write(&self, w: &mut Writer) {
        w.u16(self.0);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        r.u16().map(Code)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);
impl Wire for Rgb {
    const SIZE: usize = 3;
    fn write(&self, w: &mut Writer) {
        w.bytes(&self.0);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        r.bytes(3)?.try_into().ok().map(Rgb)
    }
}

#[derive(Clone, Copy)]
pub struct Profile<const KEYS: usize> {
    pub keymap: [[Code; KEYS]; LAYERS],
    pub actuation: [Actuation; KEYS],
    advanced: [AdvancedKey; ADVANCED],
    /// None of the slots from here on is in use. Spares every scan the look.
    advanced_end: u8,
    pub macros: [[MacroStep; MACRO_STEPS]; MACROS],
    pub pad: [PadInput; KEYS],
    pub pad_options: PadOptions,
}

impl<const KEYS: usize> Bindings for Profile<KEYS> {
    fn layers(&self) -> u8 {
        LAYERS as u8
    }
    fn keycode(&self, layer: u8, key: u8) -> u16 {
        self.keymap[layer as usize][key as usize].0
    }
    fn advanced(&self) -> &[AdvancedKey] {
        self.advanced.get(..self.advanced_end as usize).unwrap_or(&self.advanced)
    }
    fn macro_step(&self, number: u8, step: usize) -> MacroStep {
        self.macros.get(number as usize).and_then(|m| m.get(step)).copied().unwrap_or_default()
    }
}

/// An uploaded lighting program.
#[derive(Clone, Copy)]
pub struct Fx {
    pub len: u16,
    pub code: [u8; FX_MAX],
}

impl Fx {
    pub fn code(&self) -> &[u8] {
        &self.code[..(self.len as usize).min(FX_MAX)]
    }
}

/// Everything that `Save` writes to flash.
#[derive(Clone, Copy)]
pub struct Config<const KEYS: usize, const GLOW: usize> {
    pub settings: Settings,
    pub lighting: [Lighting; 2],
    pub layout: [u8; MAX_LAYOUT_GROUPS],
    pub profiles: [Profile<KEYS>; PROFILES],
    pub calibration: [Calibration; KEYS],
    pub curves: [Curve; CURVES],
    pub fx: [Fx; FX_SLOTS],
    pub key_paint: [Rgb; KEYS],
    pub glow_paint: [Rgb; GLOW],
    pub names: [Name; PROFILES],
    pub indicators: [Indicator; IndicatorKind::ALL.len()],
}

/// The parts of a [`Config`] in flash: the blobs of the protocol, and these.
/// The numbers are part of the format.
pub(crate) const SETTINGS: u8 = 0xF0;
pub(crate) const LIGHTING: u8 = 0xF1;
pub(crate) const LAYOUT: u8 = 0xF2;
pub(crate) const PARTS: [u8; 15] = [
    SETTINGS,
    LIGHTING,
    LAYOUT,
    Blob::Keymap as u8,
    Blob::Actuation as u8,
    Blob::Advanced as u8,
    Blob::Macro as u8,
    Blob::Calibration as u8,
    Blob::Curve as u8,
    Blob::Fx as u8,
    Blob::Paint as u8,
    Blob::Names as u8,
    Blob::Pad as u8,
    Blob::PadOptions as u8,
    Blob::Indicators as u8,
];

/// Bytes that belong together and are checked together.
pub(crate) fn record(part: u8) -> usize {
    match part {
        SETTINGS => Settings::SIZE,
        LIGHTING => Lighting::SIZE,
        LAYOUT => MAX_LAYOUT_GROUPS,
        _ => match Blob::from_u8(part) {
            Some(Blob::Keymap) => Code::SIZE,
            Some(Blob::Actuation) => Actuation::SIZE,
            Some(Blob::Advanced) => AdvancedKey::SIZE,
            Some(Blob::Macro) => MacroStep::SIZE,
            Some(Blob::Calibration) => Calibration::SIZE,
            Some(Blob::Curve) => Curve::SIZE,
            Some(Blob::Paint) => Rgb::SIZE,
            Some(Blob::Names) => Name::SIZE,
            Some(Blob::Pad) => PadInput::SIZE,
            Some(Blob::PadOptions) => PadOptions::SIZE,
            Some(Blob::Indicators) => Indicator::SIZE,
            Some(Blob::Fx | Blob::Descriptor) | None => 1,
        },
    }
}

/// Large enough for one record of any table.
const RECORD: usize = Curve::SIZE;

/// Copy part of a table in its encoded form.
pub(crate) fn read<T: Wire>(table: &[T], offset: usize, out: &mut [u8]) -> Result<usize, Status> {
    let total = table.len() * T::SIZE;
    if offset > total {
        return Err(Status::OutOfRange);
    }
    let len = out.len().min(total - offset);
    let mut done = 0;
    while done < len {
        let at = offset + done;
        let mut buf = [0; RECORD];
        table[at / T::SIZE].write(&mut Writer::new(&mut buf[..T::SIZE]));
        let from = at % T::SIZE;
        let n = (T::SIZE - from).min(len - done);
        out[done..done + n].copy_from_slice(&buf[from..from + n]);
        done += n;
    }
    Ok(len)
}

/// Change part of a table, all or nothing. Returns whether anything differs.
fn write<T: Wire + Copy>(
    table: &mut [T],
    offset: usize,
    data: &[u8],
    valid: impl Fn(&T) -> bool,
) -> Result<bool, Status> {
    let end = offset + data.len();
    if end > table.len() * T::SIZE {
        return Err(Status::OutOfRange);
    }
    if data.is_empty() {
        return Ok(false);
    }
    let mut changed = false;
    for store in [false, true] {
        let first = offset / T::SIZE;
        for (i, slot) in table[first..=(end - 1) / T::SIZE].iter_mut().enumerate() {
            let mut buf = [0; RECORD];
            let buf = &mut buf[..T::SIZE];
            slot.write(&mut Writer::new(buf));
            let start = (first + i) * T::SIZE;
            let (from, to) = (offset.max(start), end.min(start + T::SIZE));
            let (old, new) = (&mut buf[from - start..to - start], &data[from - offset..to - offset]);
            changed |= old != new;
            old.copy_from_slice(new);
            let record = T::read(&mut Reader::new(buf)).filter(&valid).ok_or(Status::Invalid)?;
            if store {
                *slot = record;
            }
        }
        if !changed {
            break;
        }
    }
    Ok(changed)
}

impl<const KEYS: usize, const GLOW: usize> Config<KEYS, GLOW> {
    pub fn factory(board: &Board<KEYS, GLOW>) -> Self {
        let profile = Profile {
            keymap: *board.keymap,
            actuation: [Actuation::default(); KEYS],
            advanced: [AdvancedKey::default(); ADVANCED],
            advanced_end: 0,
            macros: [[MacroStep::End; MACRO_STEPS]; MACROS],
            pad: [PadInput::None; KEYS],
            pad_options: PadOptions::default(),
        };
        let polling = PollingRate::ALL.iter().rev().find(|p| board.polling.has(p.flag())).copied();
        Self {
            settings: Settings { polling: polling.unwrap_or(PollingRate::Hz1000), ..Default::default() },
            lighting: [Lighting { effect: 4, ..Default::default() }; 2],
            layout: [0; MAX_LAYOUT_GROUPS],
            profiles: [profile; PROFILES],
            calibration: [Calibration::default(); KEYS],
            curves: [board.magnet.curve(0, board.travel_um); CURVES],
            fx: [Fx { len: 0, code: [0; FX_MAX] }; FX_SLOTS],
            key_paint: [Rgb([255; 3]); KEYS],
            glow_paint: [Rgb([255; 3]); GLOW],
            names: [Name::default(); PROFILES],
            indicators: core::array::from_fn(|i| factory_indicator(IndicatorKind::ALL[i], &board.keymap[0])),
        }
    }

    fn profile(&self, index: u8) -> Result<&Profile<KEYS>, Status> {
        self.profiles.get(index as usize).ok_or(Status::OutOfRange)
    }

    /// Bytes of one part from `offset`, as many as there are and fit.
    pub(crate) fn read(&self, part: u8, index: u8, offset: usize, out: &mut [u8]) -> Result<usize, Status> {
        const NONE: Status = Status::OutOfRange;
        let (hi, lo) = (index >> 4, (index & 0xF) as usize);
        match part {
            SETTINGS if index == 0 => return read(&[self.settings], offset, out),
            LIGHTING => {
                return read(core::slice::from_ref(self.lighting.get(index as usize).ok_or(NONE)?), offset, out)
            }
            LAYOUT if index == 0 => {
                let rest = self.layout.get(offset..).ok_or(NONE)?;
                let n = rest.len().min(out.len());
                out[..n].copy_from_slice(&rest[..n]);
                return Ok(n);
            }
            _ => {}
        }
        match Blob::from_u8(part).ok_or(NONE)? {
            Blob::Descriptor => Err(Status::Unsupported),
            Blob::Keymap => read(self.profile(hi)?.keymap.get(lo).ok_or(NONE)?, offset, out),
            Blob::Actuation => read(&self.profile(index)?.actuation, offset, out),
            Blob::Advanced => read(&self.profile(index)?.advanced, offset, out),
            Blob::Macro => read(self.profile(hi)?.macros.get(lo).ok_or(NONE)?, offset, out),
            Blob::Calibration if index == 0 => read(&self.calibration, offset, out),
            Blob::Curve => read(core::slice::from_ref(self.curves.get(index as usize).ok_or(NONE)?), offset, out),
            Blob::Fx => {
                let rest = self.fx.get(index as usize).and_then(|f| f.code().get(offset..)).ok_or(NONE)?;
                let n = rest.len().min(out.len());
                out[..n].copy_from_slice(&rest[..n]);
                Ok(n)
            }
            Blob::Paint if index == 0 => read(&self.key_paint, offset, out),
            Blob::Paint if index == 1 => read(&self.glow_paint, offset, out),
            Blob::Names if index == 0 => read(&self.names, offset, out),
            Blob::Pad => read(&self.profile(index)?.pad, offset, out),
            Blob::PadOptions => read(core::slice::from_ref(&self.profile(index)?.pad_options), offset, out),
            Blob::Indicators if index == 0 => read(&self.indicators, offset, out),
            _ => Err(NONE),
        }
    }

    /// The opposite of [`Self::read`]. Returns whether anything has changed.
    pub(crate) fn write(&mut self, part: u8, index: u8, offset: usize, data: &[u8]) -> Result<bool, Status> {
        const NONE: Status = Status::OutOfRange;
        let any = |_: &Curve| true;
        let (hi, lo) = (index >> 4, (index & 0xF) as usize);
        let one = index as usize;
        match part {
            SETTINGS if index == 0 => {
                let s = core::slice::from_mut(&mut self.settings);
                return write(s, offset, data, |s| (s.profile as usize) < PROFILES);
            }
            LIGHTING => {
                let l = core::slice::from_mut(self.lighting.get_mut(one).ok_or(NONE)?);
                return write(l, offset, data, valid_lighting);
            }
            LAYOUT if index == 0 => {
                let old = self.layout.get_mut(offset..offset + data.len()).ok_or(NONE)?;
                let changed = *old != *data;
                old.copy_from_slice(data);
                return Ok(changed);
            }
            _ => {}
        }
        let blob = Blob::from_u8(part).ok_or(NONE)?;
        let profile = match blob {
            Blob::Keymap | Blob::Macro => hi as usize,
            Blob::Actuation | Blob::Advanced | Blob::Pad | Blob::PadOptions => one,
            _ => 0,
        };
        let profile = self.profiles.get_mut(profile).ok_or(NONE)?;
        match blob {
            Blob::Descriptor => Err(Status::Unsupported),
            Blob::Keymap => write(profile.keymap.get_mut(lo).ok_or(NONE)?, offset, data, |_| true),
            Blob::Actuation => write(&mut profile.actuation, offset, data, |_| true),
            Blob::Advanced => {
                let result = write(&mut profile.advanced, offset, data, valid_advanced::<KEYS>);
                let last = profile.advanced.iter().rposition(|a| a.kind != AdvancedKind::Empty);
                profile.advanced_end = last.map_or(0, |n| n as u8 + 1);
                result
            }
            Blob::Macro => write(profile.macros.get_mut(lo).ok_or(NONE)?, offset, data, |_| true),
            Blob::Calibration if index == 0 => {
                write(&mut self.calibration, offset, data, |c| (c.curve as usize) < CURVES)
            }
            Blob::Curve => write(core::slice::from_mut(self.curves.get_mut(one).ok_or(NONE)?), offset, data, any),
            Blob::Fx => {
                let fx = self.fx.get_mut(one).ok_or(NONE)?;
                let end = offset + data.len();
                fx.code.get_mut(offset..end).ok_or(NONE)?.copy_from_slice(data);
                fx.len = end as u16;
                Ok(true)
            }
            Blob::Paint if index == 0 => write(&mut self.key_paint, offset, data, |_| true),
            Blob::Paint if index == 1 => write(&mut self.glow_paint, offset, data, |_| true),
            Blob::Names if index == 0 => write(&mut self.names, offset, data, |_| true),
            Blob::Pad => write(&mut profile.pad, offset, data, |_| true),
            Blob::PadOptions => {
                write(core::slice::from_mut(&mut profile.pad_options), offset, data, PadOptions::is_valid)
            }
            Blob::Indicators if index == 0 => write(&mut self.indicators, offset, data, |i| {
                i.keys.iter().all(|k| *k == heh_protocol::NONE || (*k as usize) < KEYS)
            }),
            _ => Err(NONE),
        }
    }

    /// A curve arrives in several pieces, so it is judged once complete.
    pub(crate) fn curves_ok(&self) -> bool {
        self.curves.iter().all(Curve::is_valid)
    }
}

/// Locks shine on the keys that switch them.
fn factory_indicator(kind: IndicatorKind, keymap: &[Code]) -> Indicator {
    let (usage, colour) = match kind {
        IndicatorKind::NumLock => (0x53, [255, 255, 255]),
        IndicatorKind::CapsLock => (0x39, [255, 255, 255]),
        IndicatorKind::ScrollLock => (0x47, [255, 255, 255]),
        IndicatorKind::Compose | IndicatorKind::Kana => (0, [0, 200, 255]),
        IndicatorKind::WinLock => (0xE3, [255, 60, 0]),
        IndicatorKind::Macro => (0, [255, 0, 0]),
        IndicatorKind::Layer => (0, [0, 160, 255]),
    };
    let mut keys = [NONE; INDICATOR_KEYS];
    let found = keymap.iter().enumerate().filter(|(_, c)| usage != 0 && c.0 == usage);
    keys.iter_mut().zip(found).for_each(|(to, (k, _))| *to = k as u8);
    Indicator { on: true, colour, keys }
}

pub(crate) fn valid_lighting(l: &Lighting) -> bool {
    let own = CUSTOM_EFFECT..CUSTOM_EFFECT + FX_SLOTS as u8;
    (l.effect as usize) < crate::effects::EFFECTS.len() || l.effect == PAINTED || own.contains(&l.effect)
}

fn valid_advanced<const KEYS: usize>(a: &AdvancedKey) -> bool {
    let key = |k: u8| (k as usize) < KEYS;
    match a.kind {
        AdvancedKind::Empty => true,
        AdvancedKind::Socd { partner, .. } => key(a.key) && key(partner) && a.key != partner,
        AdvancedKind::Group { others, .. } => {
            let twice = |i: usize| others[i] != NONE && (others[i] == a.key || others[..i].contains(&others[i]));
            key(a.key) && others.iter().all(|k| *k == NONE || key(*k)) && !(0..others.len()).any(twice)
        }
        AdvancedKind::OnRelease { hold_ms, .. } => key(a.key) && (a.layer as usize) < LAYERS && hold_ms <= 1000,
        _ => key(a.key) && (a.layer as usize) < LAYERS,
    }
}
