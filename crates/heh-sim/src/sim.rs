use crate::heh87;
use heh_core::{Bindings, Event, Group, KeyEngine, Magnet, Output, Socd, MIN_SPAN};
use heh_protocol::*;

pub const SIM_MAGNET: Magnet = Magnet { radius_mm: 1.45, length_mm: 3.0, gap_mm: 1.3 };
const SWITCH_TRAVEL_UM: u16 = 4000;

const KEYS: usize = heh87::KEYS;
const LAYERS: usize = 4;
const PROFILES: usize = 4;
const ADVANCED: usize = 32;
const MACROS: usize = 16;
const CURVES: usize = 4;
const FX_SLOTS: usize = 4;
const FX_MAX: usize = 512;
/// Space for a new image, as in the 512 KB of an STM32F723.
const IMAGE_MAX: u32 = 512 * 1024;
const UNDERGLOW: usize = 20;
const REST_MS: u32 = 1500;
/// How much of its swing a magnet adds to the sensor 1u away. A made-up but
/// plausible value; it falls with the cube of the distance.
const CROSSTALK: f64 = 0.0012;
/// Unread events are dropped beyond this many.
const EVENTS_MAX: usize = 256;

#[derive(Clone, PartialEq)]
struct Profile {
    keymap: Vec<Vec<u16>>,
    actuation: Vec<Actuation>,
    advanced: Vec<AdvancedKey>,
    macros: Vec<Vec<MacroStep>>,
}

impl Bindings for Profile {
    fn layers(&self) -> u8 {
        LAYERS as u8
    }
    fn keycode(&self, layer: u8, key: u8) -> u16 {
        self.keymap[layer as usize][key as usize]
    }
    fn advanced(&self) -> &[AdvancedKey] {
        &self.advanced
    }
    fn macro_step(&self, number: u8, step: usize) -> MacroStep {
        self.macros.get(number as usize).and_then(|m| m.get(step)).copied().unwrap_or_default()
    }
}

/// Everything that `Save` writes to flash.
#[derive(Clone, PartialEq)]
struct Config {
    settings: Settings,
    lighting: [Lighting; 2],
    layout: [u8; MAX_LAYOUT_GROUPS],
    profiles: Vec<Profile>,
    calibration: Vec<Calibration>,
    curves: Vec<Curve>,
    fx: Vec<Vec<u8>>,
    paint: [Vec<Rgb>; 2],
    names: Vec<Name>,
}

impl Config {
    fn factory(calibration: Vec<Calibration>) -> Self {
        let profile = Profile {
            keymap: heh87::keymap(LAYERS),
            actuation: vec![Actuation::default(); KEYS],
            advanced: vec![AdvancedKey::default(); ADVANCED],
            macros: vec![vec![MacroStep::End; MACRO_STEPS]; MACROS],
        };
        let glow = Lighting { effect: 4, ..Default::default() };
        Self {
            settings: Settings { polling: PollingRate::Hz8000, ..Default::default() },
            lighting: [Lighting { effect: 4, ..Default::default() }, glow],
            layout: [0; MAX_LAYOUT_GROUPS],
            profiles: vec![profile; PROFILES],
            calibration,
            curves: vec![SIM_MAGNET.curve(0, SWITCH_TRAVEL_UM); CURVES],
            fx: vec![Vec::new(); FX_SLOTS],
            paint: [vec![Rgb([255; 3]); KEYS], vec![Rgb([255; 3]); UNDERGLOW]],
            names: vec![Name::default(); PROFILES],
        }
    }
}

/// How one simulated sensor differs from the ideal one.
#[derive(Clone, Copy)]
struct Sensor {
    rest: f64,
    span: f64,
    noise: f64,
}

struct Calibrating {
    phase: CalibrationPhase,
    elapsed: u32,
    /// Rest: running count, mean and squared deviation (Welford).
    stats: Vec<(f64, f64, f64)>,
    /// Bottom: short average and the furthest value it reached.
    average: Vec<f64>,
    peak: Vec<f64>,
    /// Values to fall back to for keys that were never pressed.
    before: Vec<Calibration>,
}

pub struct VirtualBoard {
    config: Config,
    flash: Config,
    descriptor: Vec<u8>,
    sensors: Vec<Sensor>,
    engines: Vec<KeyEngine>,
    raw: Vec<u16>,
    /// Finger target and actual position, in um.
    target: Vec<f64>,
    position: Vec<f64>,
    reported: Vec<bool>,
    socd: Vec<Socd>,
    groups: Vec<Group>,
    /// Sensors close enough to feel a key's magnet, with their share of it.
    neighbours: Vec<Vec<(usize, f64)>>,
    output: Output<KEYS>,
    /// Profile the output works with.
    typing_in: u8,
    clock_ms: u32,
    events: Vec<(u32, Event)>,
    fx_upload: Vec<Vec<u8>>,
    calibrating: Calibrating,
    streaming: bool,
    firmware: [u8; 3],
    update: Option<(Receiver, Vec<u8>)>,
    /// What the board claims to have. Tests take things away from it.
    pub capabilities: Capabilities,
    /// Last streamed frame per zone.
    pub frames: [Vec<[u8; 3]>; 2],
    /// Signal offset caused by heat, in 16-bit counts.
    pub heat_drift: f64,
    rng: u32,
}

impl Default for VirtualBoard {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualBoard {
    pub fn new() -> Self {
        let mut rng = 0x2545_F491;
        let sensors: Vec<Sensor> = (0..KEYS)
            .map(|_| Sensor {
                rest: 32768.0 + (random(&mut rng) - 0.5) * 1600.0,
                // Half a 12-bit range, +-8 % between keys.
                span: 26000.0 * (0.92 + random(&mut rng) * 0.16),
                noise: 6.0 + random(&mut rng) * 4.0,
            })
            .collect();
        let calibration = sensors
            .iter()
            .map(|s| Calibration {
                rest: s.rest as u16,
                bottom: (s.rest + s.span) as u16,
                noise_x10: (s.noise * 10.0) as u16,
                curve: 0,
                rest_ok: true,
                bottom_ok: true,
            })
            .collect();
        let mut descriptor = vec![0; 4096];
        let n = Descriptor {
            name: "HEH87",
            vendor: "HEH",
            shapes: &heh87::shapes(),
            underglow: &heh87::underglow(),
            groups: heh87::GROUPS,
        }
        .encode(&mut descriptor)
        .expect("descriptor fits");
        descriptor.truncate(n);
        let config = Config::factory(calibration);
        Self {
            capabilities: Capabilities {
                features: Features(0x7_FFFF),
                polling: PollingRates(0xF),
                keys: KEYS as u8,
                layers: LAYERS as u8,
                profiles: PROFILES as u8,
                advanced_slots: ADVANCED as u8,
                macros: MACROS as u8,
                curves: CURVES as u8,
                per_key_leds: KEYS as u8,
                underglow_leds: UNDERGLOW as u8,
                effects: heh_fx::BUILTIN.len() as u8,
                fx_slots: FX_SLOTS as u8,
                fx_max_len: FX_MAX as u16,
                adc_bits: 12,
                scan_hz: 16_000,
                descriptor_len: descriptor.len() as u16,
            },
            flash: config.clone(),
            config,
            descriptor,
            raw: sensors.iter().map(|s| s.rest as u16).collect(),
            sensors,
            engines: vec![KeyEngine::default(); KEYS],
            target: vec![0.0; KEYS],
            position: vec![0.0; KEYS],
            reported: vec![false; KEYS],
            socd: vec![Socd::default(); ADVANCED],
            groups: vec![Group::default(); ADVANCED],
            neighbours: neighbours(),
            output: Output::default(),
            typing_in: 0,
            clock_ms: 0,
            events: Vec::new(),
            fx_upload: vec![vec![0; FX_MAX]; FX_SLOTS],
            calibrating: Calibrating {
                phase: CalibrationPhase::Idle,
                elapsed: 0,
                stats: vec![(0.0, 0.0, 0.0); KEYS],
                average: vec![0.0; KEYS],
                peak: vec![0.0; KEYS],
                before: Vec::new(),
            },
            streaming: false,
            firmware: [0, 1, 0],
            update: None,
            frames: [vec![[0; 3]; KEYS], vec![[0; 3]; UNDERGLOW]],
            heat_drift: 0.0,
            rng,
        }
    }

    /// Move a finger: 0.0 releases, 1.0 bottoms out.
    pub fn press(&mut self, key: u8, depth: f32) {
        if let Some(t) = self.target.get_mut(key as usize) {
            *t = depth.clamp(0.0, 1.0) as f64 * SWITCH_TRAVEL_UM as f64;
        }
    }

    pub fn release_all(&mut self) {
        self.target.fill(0.0);
    }

    /// What the keyboard has sent to the computer since the last call, with the
    /// board's own clock in milliseconds.
    pub fn take_events(&mut self) -> Vec<(u32, Event)> {
        std::mem::take(&mut self.events)
    }

    /// Whether the computer sees this keycode as held.
    pub fn is_down(&self, code: u16) -> bool {
        self.output.is_down(code)
    }

    pub fn active_layer(&self) -> u8 {
        self.output.layer()
    }

    pub fn streaming(&self) -> bool {
        self.streaming
    }

    /// Advance by whole milliseconds, scanning the matrix once per millisecond.
    pub fn tick(&mut self, ms: u32) {
        let mounted = self.visible_keys();
        for _ in 0..ms.min(250) {
            self.scan(&mounted);
        }
    }

    fn scan(&mut self, mounted: &[u8]) {
        const SPEED_UM_PER_MS: f64 = 45.0;
        self.clock_ms = self.clock_ms.wrapping_add(1);
        let profile = &self.config.profiles[self.config.settings.profile as usize];
        let mut near = [0.0; KEYS];
        for k in 0..KEYS {
            let step = (self.target[k] - self.position[k]).clamp(-SPEED_UM_PER_MS, SPEED_UM_PER_MS);
            self.position[k] += step;
            if self.position[k] > 0.0 {
                let down = self.position[k] / SWITCH_TRAVEL_UM as f64;
                self.neighbours[k].iter().for_each(|(other, share)| near[*other] += down * share);
            }
        }
        for k in 0..KEYS {
            let s = &self.sensors[k];
            let travel = SWITCH_TRAVEL_UM as f64 / 1000.0;
            let at = |z: f64| SIM_MAGNET.field(SIM_MAGNET.gap_mm + travel - z);
            let n = (at(self.position[k] / 1000.0) - at(0.0)) / (at(travel) - at(0.0)) + near[k];
            let noise = (0..6).map(|_| random(&mut self.rng)).sum::<f64>() - 3.0;
            let v = s.rest + self.heat_drift + n * s.span + noise * s.noise * std::f64::consts::SQRT_2;
            self.raw[k] = v.clamp(0.0, 65535.0) as u16;

            let cal = &self.config.calibration[k];
            let curve = &self.config.curves[(cal.curve as usize).min(CURVES - 1)];
            self.reported[k] =
                self.engines[k].update(self.raw[k], cal, curve, &profile.actuation[k], &self.config.settings);
        }
        for (slot, state) in profile.advanced.iter().zip(&mut self.socd) {
            if let AdvancedKind::Socd { partner, mode, both_um } = slot.kind {
                let pair = [slot.key as usize, partner as usize];
                let held = pair.map(|k| self.engines[k].pressed());
                let out = state.update(held, pair.map(|k| self.engines[k].travel_um()), mode, both_um);
                self.reported[pair[0]] = out[0];
                self.reported[pair[1]] = out[1];
            }
        }
        for (slot, state) in profile.advanced.iter().zip(&mut self.groups) {
            if let AdvancedKind::Group { others, mode, turn_ms } = slot.kind {
                let mut keys = [slot.key; GROUP_KEYS];
                keys[1..].copy_from_slice(&others);
                let engine = |k: u8| self.engines.get(k as usize);
                let held = keys.map(|k| engine(k).is_some_and(|e| e.pressed()));
                let depth = keys.map(|k| engine(k).map_or(0, |e| e.travel_um()));
                let out = state.update(self.clock_ms, held, depth, mode, turn_ms);
                for (k, on) in keys.into_iter().zip(out).filter(|(k, _)| *k != NONE) {
                    self.reported[k as usize] &= on;
                }
            }
        }
        // A position without a switch must never type.
        for (k, on) in self.reported.iter_mut().enumerate() {
            *on &= mounted.binary_search(&(k as u8)).is_ok();
        }
        self.calibrate();
        if self.calibrating.phase != CalibrationPhase::Idle {
            // Nothing is typed during calibration.
            self.reported.fill(false);
        }
        self.type_out();
    }

    fn type_out(&mut self) {
        let settings = self.config.settings;
        let (now, mut fresh) = (self.clock_ms, Vec::new());
        let mut send = |e| fresh.push(e);
        if self.typing_in != settings.profile {
            self.output.release_all(&mut send);
            self.typing_in = settings.profile;
        }
        self.output.win_lock = settings.win_lock;
        let pressed: &[bool; KEYS] = self.reported.as_slice().try_into().expect("one state per key");
        let engines = &self.engines;
        let profile = &self.config.profiles[settings.profile as usize];
        self.output.update(now, pressed, |k| engines[k].travel_um(), profile, &mut send);
        for e in fresh {
            if let Event::System(code) = e {
                self.carry_out(code);
            }
            if self.events.len() < EVENTS_MAX {
                self.events.push((now, e));
            }
        }
    }

    fn carry_out(&mut self, code: u16) {
        use heh_protocol::keycode::system::*;
        let s = &mut self.config.settings;
        let [keys, glow] = &mut self.config.lighting;
        let effects = heh_fx::BUILTIN.len() as u8;
        let next = |e: u8| if e + 1 < effects { e + 1 } else { 0 };
        match code {
            WIN_LOCK => s.win_lock = !s.win_lock,
            PROFILE_NEXT => s.profile = (s.profile + 1) % PROFILES as u8,
            PROFILE..=0x051F if ((code - PROFILE) as usize) < PROFILES => s.profile = (code - PROFILE) as u8,
            LED_TOGGLE => keys.on = !keys.on,
            LED_NEXT => keys.effect = next(keys.effect),
            LED_PREV => keys.effect = keys.effect.min(effects).checked_sub(1).unwrap_or(effects - 1),
            LED_BRIGHTER => keys.brightness = keys.brightness.saturating_add(16),
            LED_DIMMER => keys.brightness = keys.brightness.saturating_sub(16),
            LED_FASTER => keys.speed = keys.speed.saturating_add(16),
            LED_SLOWER => keys.speed = keys.speed.saturating_sub(16),
            LED_HUE => keys.c1.h = keys.c1.h.wrapping_add(12),
            GLOW_TOGGLE => glow.on = !glow.on,
            GLOW_NEXT => glow.effect = next(glow.effect),
            // There is nothing to restart here.
            _ => {}
        }
    }

    fn calibrate(&mut self) {
        let c = &mut self.calibrating;
        c.elapsed += 1;
        match c.phase {
            CalibrationPhase::Idle => {}
            CalibrationPhase::Rest => {
                for (raw, (n, mean, m2)) in self.raw.iter().zip(&mut c.stats) {
                    let x = *raw as f64;
                    *n += 1.0;
                    let d = x - *mean;
                    *mean += d / *n;
                    *m2 += d * (x - *mean);
                }
                if c.elapsed >= REST_MS {
                    for (cal, (n, mean, m2)) in self.config.calibration.iter_mut().zip(&c.stats) {
                        let shift = mean.round() as i32 - cal.rest as i32;
                        cal.rest = mean.round() as u16;
                        cal.bottom = (cal.bottom as i32 + shift).clamp(0, 65535) as u16;
                        cal.noise_x10 = ((m2 / n).sqrt() * 10.0).round() as u16;
                        cal.rest_ok = true;
                    }
                    self.engines.fill(KeyEngine::default());
                    c.phase = CalibrationPhase::Idle;
                }
            }
            CalibrationPhase::Bottom => {
                for k in 0..KEYS {
                    let cal = &mut self.config.calibration[k];
                    c.average[k] += (self.raw[k] as f64 - c.average[k]) / 8.0;
                    let away = (c.average[k] - cal.rest as f64).abs();
                    if away > (c.peak[k] - cal.rest as f64).abs() {
                        c.peak[k] = c.average[k];
                    }
                    let peak = (c.peak[k] - cal.rest as f64).abs();
                    // Taken once the key has clearly come back up.
                    if peak > MIN_SPAN as f64 && away < peak * 0.5 {
                        cal.bottom = c.peak[k].round() as u16;
                        cal.bottom_ok = true;
                    }
                }
            }
        }
    }

    fn visible_keys(&self) -> Vec<u8> {
        let mut keys: Vec<u8> =
            heh87::shapes().iter().filter(|s| s.visible(&self.config.layout)).map(|s| s.key).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    fn profile(&self, index: u8) -> Result<&Profile, Status> {
        self.config.profiles.get(index as usize).ok_or(Status::OutOfRange)
    }
}

fn neighbours() -> Vec<Vec<(usize, f64)>> {
    let shapes = heh87::shapes();
    let centre = |k: usize| {
        let s = shapes.iter().find(|s| s.key as usize == k)?;
        Some(((s.x as f64 + s.w as f64 / 2.0) / 16.0, (s.y as f64 + s.h as f64 / 2.0) / 16.0))
    };
    let at: Vec<_> = (0..KEYS).map(centre).collect();
    let share = |a: usize, b: usize| {
        let ((ax, ay), (bx, by)) = (at[a]?, at[b]?);
        let d = (ax - bx).hypot(ay - by);
        // Closer than that are alternatives of one another, never both there.
        (a != b && (0.7..2.0).contains(&d)).then(|| (b, CROSSTALK / d.powi(3)))
    };
    (0..KEYS).map(|a| (0..KEYS).filter_map(|b| share(a, b)).collect()).collect()
}

fn random(state: &mut u32) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state as f64 / u32::MAX as f64
}

#[derive(Clone, Copy, PartialEq)]
struct Rgb([u8; 3]);
impl Wire for Rgb {
    const SIZE: usize = 3;
    fn write(&self, w: &mut Writer) {
        w.bytes(&self.0);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        r.bytes(3)?.try_into().ok().map(Rgb)
    }
}

/// A keycode as a record, to share the table helpers.
#[derive(Clone, Copy)]
struct Code(u16);
impl Wire for Code {
    const SIZE: usize = 2;
    fn write(&self, w: &mut Writer) {
        w.u16(self.0);
    }
    fn read(r: &mut Reader) -> Option<Self> {
        r.u16().map(Code)
    }
}

fn encode<T: Wire>(items: &[T]) -> Vec<u8> {
    let mut buf = vec![0; items.len() * T::SIZE];
    let mut w = Writer::new(&mut buf);
    items.iter().for_each(|i| i.write(&mut w));
    buf
}

/// Patch a table and return it decoded, or an error without side effects.
fn patched<T: Wire>(items: &[T], offset: usize, data: &[u8]) -> Result<Vec<T>, Status> {
    let mut buf = encode(items);
    buf.get_mut(offset..offset + data.len()).ok_or(Status::OutOfRange)?.copy_from_slice(data);
    let mut r = Reader::new(&buf);
    (0..items.len()).map(|_| T::read(&mut r)).collect::<Option<_>>().ok_or(Status::Invalid)
}

fn valid_advanced(a: &AdvancedKey) -> bool {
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

impl Device for VirtualBoard {
    fn hello(&self) -> Hello {
        Hello { protocol: PROTOCOL_VERSION, firmware: self.firmware, mcu: Mcu::Simulated }
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    fn settings(&self) -> Settings {
        self.config.settings
    }

    fn set_settings(&mut self, s: Settings) -> Result<(), Status> {
        if s.profile as usize >= PROFILES {
            return Err(Status::OutOfRange);
        }
        self.config.settings = s;
        Ok(())
    }

    fn lighting(&self, zone: Zone) -> Result<Lighting, Status> {
        Ok(self.config.lighting[zone as usize])
    }

    fn set_lighting(&mut self, zone: Zone, l: Lighting) -> Result<(), Status> {
        let known = (l.effect as usize) < heh_fx::BUILTIN.len()
            || l.effect == PAINTED
            || (CUSTOM_EFFECT..CUSTOM_EFFECT + FX_SLOTS as u8).contains(&l.effect);
        if !known {
            return Err(Status::OutOfRange);
        }
        self.config.lighting[zone as usize] = l;
        Ok(())
    }

    fn layout(&self) -> [u8; MAX_LAYOUT_GROUPS] {
        self.config.layout
    }

    fn set_layout(&mut self, group: u8, choice: u8) -> Result<(), Status> {
        let g = heh87::GROUPS.get(group as usize).ok_or(Status::OutOfRange)?;
        if choice as usize >= g.choices.len() {
            return Err(Status::OutOfRange);
        }
        self.config.layout[group as usize] = choice;
        Ok(())
    }

    fn read_blob(&self, blob: Blob, index: u8, offset: usize, out: &mut [u8]) -> Result<usize, Status> {
        let (hi, lo) = (index >> 4, (index & 0xF) as usize);
        let bytes = match blob {
            Blob::Descriptor => self.descriptor.clone(),
            Blob::Keymap => {
                let layer = self.profile(hi)?.keymap.get(lo).ok_or(Status::OutOfRange)?;
                encode(&layer.iter().map(|c| Code(*c)).collect::<Vec<_>>())
            }
            Blob::Actuation => encode(&self.profile(index)?.actuation),
            Blob::Advanced => encode(&self.profile(index)?.advanced),
            Blob::Macro => encode(self.profile(hi)?.macros.get(lo).ok_or(Status::OutOfRange)?),
            Blob::Calibration => encode(&self.config.calibration),
            Blob::Curve => {
                encode(std::slice::from_ref(self.config.curves.get(index as usize).ok_or(Status::OutOfRange)?))
            }
            Blob::Fx => self.config.fx.get(index as usize).ok_or(Status::OutOfRange)?.clone(),
            Blob::Paint => encode(self.config.paint.get(index as usize).ok_or(Status::OutOfRange)?),
            Blob::Names => encode(&self.config.names),
        };
        let rest = bytes.get(offset..).ok_or(Status::OutOfRange)?;
        let n = rest.len().min(out.len());
        out[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }

    fn write_blob(&mut self, blob: Blob, index: u8, offset: usize, data: &[u8]) -> Result<(), Status> {
        let (hi, lo) = (index >> 4, (index & 0xF) as usize);
        self.profile(match blob {
            Blob::Keymap | Blob::Macro => hi,
            Blob::Actuation | Blob::Advanced => index,
            _ => 0,
        })?;
        match blob {
            Blob::Descriptor => return Err(Status::Unsupported),
            Blob::Keymap => {
                let layer = self.config.profiles[hi as usize].keymap.get_mut(lo).ok_or(Status::OutOfRange)?;
                let codes: Vec<Code> = layer.iter().map(|c| Code(*c)).collect();
                *layer = patched(&codes, offset, data)?.iter().map(|c| c.0).collect();
            }
            Blob::Actuation => {
                let table = &mut self.config.profiles[index as usize].actuation;
                *table = patched(table, offset, data)?;
            }
            Blob::Advanced => {
                let table = &mut self.config.profiles[index as usize].advanced;
                let new = patched(table, offset, data)?;
                if !new.iter().all(valid_advanced) {
                    return Err(Status::Invalid);
                }
                *table = new;
            }
            Blob::Macro => {
                let steps = self.config.profiles[hi as usize].macros.get_mut(lo).ok_or(Status::OutOfRange)?;
                *steps = patched(steps, offset, data)?;
            }
            Blob::Calibration => {
                let new: Vec<Calibration> = patched(&self.config.calibration, offset, data)?;
                if new.iter().any(|c| c.curve as usize >= CURVES) {
                    return Err(Status::Invalid);
                }
                self.config.calibration = new;
            }
            Blob::Curve => {
                let slot = self.config.curves.get_mut(index as usize).ok_or(Status::OutOfRange)?;
                *slot = patched(std::slice::from_ref(slot), offset, data)?[0];
            }
            Blob::Paint => {
                let zone = self.config.paint.get_mut(index as usize).ok_or(Status::OutOfRange)?;
                *zone = patched(zone, offset, data)?;
            }
            Blob::Names => self.config.names = patched(&self.config.names, offset, data)?,
            Blob::Fx => {
                let buf = self.fx_upload.get_mut(index as usize).ok_or(Status::OutOfRange)?;
                buf.get_mut(offset..offset + data.len()).ok_or(Status::OutOfRange)?.copy_from_slice(data);
            }
        }
        Ok(())
    }

    fn commit_fx(&mut self, slot: u8, len: u16, crc: u16) -> Result<(), Status> {
        let code = self.fx_upload.get(slot as usize).and_then(|b| b.get(..len as usize)).ok_or(Status::OutOfRange)?;
        if crc16(code) != crc {
            return Err(Status::BadCrc);
        }
        if len != 0 {
            heh_fx::Program::load(code).map_err(|_| Status::Invalid)?;
        }
        self.config.fx[slot as usize] = code.to_vec();
        Ok(())
    }

    fn update_begin(&mut self, image: ImageHeader) -> Result<(), Status> {
        self.update = Some((Receiver::new(image, "HEH87", IMAGE_MAX)?, Vec::new()));
        Ok(())
    }

    fn update_write(&mut self, offset: u32, data: &[u8]) -> Result<(), Status> {
        let (receiver, stored) = self.update.as_mut().ok_or(Status::Invalid)?;
        if receiver.accept(offset, data)? {
            stored.extend_from_slice(data);
            receiver.written(data);
        }
        Ok(())
    }

    fn update_finish(&mut self) -> Result<(), Status> {
        let (receiver, stored) = self.update.as_ref().ok_or(Status::Invalid)?;
        receiver.complete()?;
        if heh_protocol::update::crc32(stored) != receiver.image().crc {
            return Err(Status::BadCrc);
        }
        // The real one restarts now. This one only pretends to be newer.
        self.firmware = receiver.image().version;
        Ok(())
    }

    fn start_calibration(&mut self, phase: CalibrationPhase) -> Result<(), Status> {
        let c = &mut self.calibrating;
        if c.phase == CalibrationPhase::Bottom {
            for (cal, old) in self.config.calibration.iter_mut().zip(&c.before) {
                if !cal.bottom_ok {
                    (cal.bottom, cal.bottom_ok) = (old.bottom, old.bottom_ok);
                }
            }
        }
        c.phase = phase;
        c.elapsed = 0;
        c.stats.fill((0.0, 0.0, 0.0));
        if phase == CalibrationPhase::Bottom {
            c.before = self.config.calibration.clone();
            for (k, cal) in self.config.calibration.iter_mut().enumerate() {
                cal.bottom_ok = false;
                c.average[k] = cal.rest as f64;
                c.peak[k] = cal.rest as f64;
            }
        }
        Ok(())
    }

    fn calibration_status(&self) -> CalibrationStatus {
        let phase = self.calibrating.phase;
        let (done, total) = match phase {
            CalibrationPhase::Idle => (0, 0),
            CalibrationPhase::Rest => ((self.calibrating.elapsed * 100 / REST_MS).min(100) as u8, 100),
            CalibrationPhase::Bottom => {
                let keys = self.visible_keys();
                let done = keys.iter().filter(|k| self.config.calibration[**k as usize].bottom_ok).count();
                (done as u8, keys.len() as u8)
            }
        };
        CalibrationStatus { phase, done, total }
    }

    fn analog(&self, key: u8) -> Option<Analog> {
        let k = key as usize;
        Some(Analog { raw: *self.raw.get(k)?, travel_um: self.engines[k].travel_um(), pressed: self.reported[k] })
    }

    fn stream(&mut self, on: bool) -> Result<(), Status> {
        self.streaming = on;
        self.frames.iter_mut().for_each(|f| f.fill([0; 3]));
        Ok(())
    }

    fn stream_frame(&mut self, zone: Zone, first: u8, rgb: &[u8]) -> Result<(), Status> {
        if !self.streaming {
            return Err(Status::Invalid);
        }
        let first = first as usize;
        let leds = self.frames[zone as usize].get_mut(first..first + rgb.len() / 3).ok_or(Status::OutOfRange)?;
        for (led, c) in leds.iter_mut().zip(rgb.as_chunks::<3>().0) {
            led.copy_from_slice(c);
        }
        Ok(())
    }

    fn dirty(&self) -> bool {
        self.config != self.flash
    }

    fn save(&mut self) -> Result<(), Status> {
        // A curve arrives in three packets, so it is judged once complete.
        if !self.config.curves.iter().all(Curve::is_valid) {
            return Err(Status::Invalid);
        }
        self.flash = self.config.clone();
        Ok(())
    }

    fn revert(&mut self) -> Result<(), Status> {
        self.config = self.flash.clone();
        Ok(())
    }

    fn factory_reset(&mut self) -> Result<(), Status> {
        // Calibration belongs to the hardware, not to the user's preferences.
        self.config = Config::factory(self.config.calibration.clone());
        self.flash = self.config.clone();
        Ok(())
    }
}
