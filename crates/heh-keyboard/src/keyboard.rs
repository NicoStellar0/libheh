use crate::board::*;
use crate::calibrate::{learn, Calibrating};
use crate::config::{self, Code, Config};
use crate::effects::EFFECTS;
use crate::lights::View;
use crate::report::{Queue, Report};
use crate::storage::Job;
use crate::update::Update;
use core::cell::Cell;
use heh_core::{quiet_counts, Bindings, Event, Group, KeyEngine, Mouse, MouseReport, Output, Pad, Socd, PAD_REPORT};
use heh_protocol::*;

/// The page is gone if it has not asked for anything for this long. Browsers
/// slow down pages in the background, so this is longer than it seems to need.
const SILENCE_MS: u32 = 10_000;
/// Changes made with keys are saved after this pause.
const AUTOSAVE_MS: u32 = 3000;
/// Time for the page to hear that saving has worked, before a restart.
const RESTART_MS: u32 = 500;
const DESCRIPTOR: usize = 2048;

pub struct Keyboard<const KEYS: usize, const GLOW: usize> {
    pub(crate) board: Board<KEYS, GLOW>,
    /// What the board claims to have.
    pub capabilities: Capabilities,
    pub(crate) config: Config<KEYS, GLOW>,
    /// What is in flash, or on its way there.
    pub(crate) saved: Config<KEYS, GLOW>,
    changed: bool,
    pub(crate) save_job: Job,
    /// When to save changes made with keys.
    autosave: Option<u32>,
    descriptor: [u8; DESCRIPTOR],

    engines: [KeyEngine; KEYS],
    raw: [u16; KEYS],
    /// See [`quiet_counts`]. Refreshed one key at a time after a change.
    quiet: [u16; KEYS],
    refresh: usize,
    mounted: [bool; KEYS],
    reported: [bool; KEYS],
    /// Pressed since the lights looked last.
    tapped: [bool; KEYS],
    socd: [Socd; ADVANCED],
    groups: [Group; ADVANCED],
    output: Output<KEYS>,
    /// Profile the output works with.
    typing_in: u8,
    typed: Report,
    reports: Queue,
    mouse: Mouse,
    pad: Pad,
    /// What the last controller report was made from, and that report.
    pad_seen: (Pad, PadOptions),
    pad_sent: [u8; PAD_REPORT],
    /// Whether the computer sees a controller. `None` if that cannot change.
    pad_exposed: Option<bool>,
    /// When to check whether it still should.
    pad_check: Option<u32>,
    /// Num, Caps and Scroll Lock, Compose and Kana.
    host_leds: u8,
    calibrating: Calibrating<KEYS>,
    /// Nobody asked for the calibration that is running, so it is not an edit.
    unasked: bool,

    frame: u32,
    clock_ms: u32,
    /// When a key last moved.
    active_ms: u32,
    /// When the page last asked for something.
    heard_ms: Cell<u32>,
    asleep: bool,
    action: Action,

    streaming: bool,
    key_frame: [[u8; 3]; KEYS],
    glow_frame: [[u8; 3]; GLOW],
    fx_upload: [u8; FX_MAX],
    pub(crate) update: Update,
}

impl<const KEYS: usize, const GLOW: usize> Keyboard<KEYS, GLOW> {
    /// About 60 KB, so mind where it is put together.
    pub fn new(board: Board<KEYS, GLOW>) -> Self {
        let mut descriptor = [0; DESCRIPTOR];
        let length = Descriptor {
            name: board.name,
            vendor: board.vendor,
            shapes: board.shapes,
            underglow: board.underglow,
            groups: board.groups,
        }
        .encode(&mut descriptor)
        .expect("the descriptor fits");
        let config = Config::factory(&board);
        let mut keyboard = Self {
            capabilities: Capabilities {
                features: Features(0x7F_FFFF & !Features::BOOTLOADER.0),
                polling: board.polling,
                keys: KEYS as u8,
                layers: LAYERS as u8,
                profiles: PROFILES as u8,
                advanced_slots: ADVANCED as u8,
                macros: MACROS as u8,
                curves: CURVES as u8,
                per_key_leds: KEYS as u8,
                underglow_leds: GLOW as u8,
                effects: EFFECTS.len() as u8,
                fx_slots: FX_SLOTS as u8,
                fx_max_len: FX_MAX as u16,
                adc_bits: board.adc_bits,
                scan_hz: board.frames_per_ms * 1000,
                descriptor_len: length as u16,
            },
            board,
            config,
            saved: config,
            changed: false,
            save_job: Job::Idle,
            autosave: None,
            descriptor,
            engines: [KeyEngine::default(); KEYS],
            raw: [0; KEYS],
            quiet: [0; KEYS],
            refresh: 0,
            mounted: [false; KEYS],
            reported: [false; KEYS],
            tapped: [false; KEYS],
            socd: [Socd::default(); ADVANCED],
            groups: [Group::default(); ADVANCED],
            output: Output::default(),
            typing_in: 0,
            typed: Report::default(),
            reports: Queue::default(),
            mouse: Mouse::default(),
            pad: Pad::default(),
            pad_seen: Default::default(),
            pad_sent: Pad::default().report(&PadOptions::default()),
            pad_exposed: None,
            pad_check: None,
            host_leds: 0,
            calibrating: Calibrating::new(),
            unasked: false,
            frame: 0,
            clock_ms: 0,
            active_ms: 0,
            heard_ms: Cell::new(0),
            asleep: false,
            action: Action::None,
            streaming: false,
            key_frame: [[0; 3]; KEYS],
            glow_frame: [[0; 3]; GLOW],
            fx_upload: [0; FX_MAX],
            update: Update::default(),
        };
        keyboard.applied();
        keyboard
    }

    /// Call once after everything in flash has been restored. A keyboard that
    /// has never been calibrated measures its rest values now.
    pub fn start(&mut self) {
        if !self.config.curves_ok() {
            self.config.curves = Config::factory(&self.board).curves;
        }
        self.saved = self.config;
        self.changed = false;
        self.applied();
        if self.config.calibration.iter().any(|c| !c.rest_ok) {
            self.calibrating.start(CalibrationPhase::Rest, &mut self.config.calibration);
            self.unasked = true;
        }
    }

    /// One scan of all keys, left-aligned to 16 bits. `events` also hears what
    /// goes into the reports.
    pub fn frame(&mut self, raw: &[u16; KEYS], mut events: impl FnMut(Event)) {
        let per_ms = self.board.frames_per_ms.max(1);
        self.raw = *raw;
        self.frame = self.frame.wrapping_add(1);
        let turn = (self.frame % per_ms) as usize;
        if turn == 0 {
            self.clock_ms = self.clock_ms.wrapping_add(1);
            self.every_ms();
        }
        if self.refresh < KEYS {
            let cal = &self.config.calibration[self.refresh];
            let curve = &self.config.curves[(cal.curve as usize).min(CURVES - 1)];
            self.quiet[self.refresh] = quiet_counts(cal, curve, &self.config.settings);
            self.refresh += 1;
        }

        let settings = &self.config.settings;
        let profile = &self.config.profiles[(settings.profile as usize).min(PROFILES - 1)];
        for (k, value) in raw.iter().enumerate() {
            let (engine, cal) = (&mut self.engines[k], &self.config.calibration[k]);
            // Keys nobody touches get their turn once per millisecond.
            let due = k % per_ms as usize == turn;
            if !due && engine.resting(*value, cal, self.quiet[k]) {
                self.reported[k] = false;
                continue;
            }
            let curve = &self.config.curves[(cal.curve as usize).min(CURVES - 1)];
            self.reported[k] = engine.update(*value, cal, curve, &profile.actuation[k], settings);
        }
        for (slot, state) in profile.advanced().iter().zip(&mut self.socd) {
            if let AdvancedKind::Socd { partner, mode, both_um } = slot.kind {
                let pair = [slot.key as usize, partner as usize];
                let held = pair.map(|k| self.engines[k].pressed());
                let out = state.update(held, pair.map(|k| self.engines[k].travel_um()), mode, both_um);
                (self.reported[pair[0]], self.reported[pair[1]]) = (out[0], out[1]);
            }
        }
        for (slot, state) in profile.advanced().iter().zip(&mut self.groups) {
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
        self.reported.iter_mut().zip(&self.mounted).for_each(|(on, mounted)| *on &= mounted);

        let calibration = &mut self.config.calibration;
        if self.calibrating.phase() == CalibrationPhase::Idle {
            for k in (turn..KEYS).step_by(per_ms as usize).filter(|k| self.mounted[*k]) {
                if learn(raw[k], &mut calibration[k]) {
                    self.quiet[k] = 0;
                    self.refresh = self.refresh.min(k);
                }
            }
        } else {
            // Nothing is typed during calibration.
            self.reported.fill(false);
            self.active_ms = self.clock_ms;
            let phase = self.calibrating.phase();
            if self.calibrating.frame(raw, calibration, per_ms, self.board.assumed_span) {
                self.changed |= !self.unasked;
                self.recalculate();
            }
            if phase == CalibrationPhase::Rest && self.calibrating.phase() == CalibrationPhase::Idle {
                self.engines.fill(KeyEngine::default());
            }
        }
        self.type_out(&mut events);
    }

    fn type_out(&mut self, events: &mut impl FnMut(Event)) {
        let settings = self.config.settings;
        // More than one key can control the keyboard in the same frame, but
        // hardly more than this many.
        let mut system = [0u16; 4];
        let index = (settings.profile as usize).min(PROFILES - 1);
        let profile = &self.config.profiles[index];
        let pad = &profile.pad_options;
        let silent = pad.on && pad.typing == PadTyping::Nothing;
        let (typed, mouse) = (&mut self.typed, &mut self.mouse);
        let mut send = |e: Event| {
            if silent && matches!(e, Event::Down(_)) {
                return;
            }
            typed.apply(e);
            match e {
                Event::Down(code) => mouse.set(code, true),
                Event::Up(code) => mouse.set(code, false),
                Event::System(_) => {}
            }
            if let Event::System(code) = e {
                if let Some(free) = system.iter_mut().find(|c| **c == 0) {
                    *free = code;
                }
            }
            events(e);
        };
        if self.typing_in != settings.profile {
            self.output.release_all(&mut send);
            self.typing_in = settings.profile;
        }
        self.output.win_lock = settings.win_lock;
        let engines = &self.engines;
        let mut typing = &self.reported;
        let mut some;
        self.pad = Pad::default();
        if pad.on && self.calibrating.phase() == CalibrationPhase::Idle {
            some = self.reported;
            for (k, input) in profile.pad.iter().enumerate().filter(|(k, i)| **i != PadInput::None && self.mounted[*k])
            {
                let full = self.config.curves[(self.config.calibration[k].curve as usize).min(CURVES - 1)].travel_um;
                // A key that lost against another one does not move the stick.
                let lost = engines[k].pressed() && !self.reported[k];
                let travel = if lost { 0 } else { engines[k].travel_um() };
                let depth = (travel as u32 * 65535 / full.max(1) as u32).min(65535) as u16;
                self.pad.add(*input, self.reported[k], depth);
                some[k] &= pad.typing == PadTyping::All;
            }
            typing = &some;
        }
        self.output.update(self.clock_ms, typing, |k| engines[k].travel_um(), profile, &mut send);

        let report = if settings.nkro { self.typed } else { self.typed.at_most_six(self.reports.last()) };
        if report != *self.reports.last() {
            self.reports.push(report);
        }
        for (tapped, on) in self.tapped.iter_mut().zip(&self.reported) {
            *tapped |= on;
        }
        for code in system.into_iter().filter(|c| *c != 0) {
            self.carry_out(code);
        }
    }

    fn every_ms(&mut self) {
        let now = self.clock_ms;
        self.mouse.tick();
        if self.reported.contains(&true) {
            self.active_ms = now;
        }
        let silent = now.wrapping_sub(self.heard_ms.get()) > SILENCE_MS;
        if silent {
            // Whoever asked for these is gone. A keyboard has to type.
            self.streaming = false;
            if self.calibrating.phase() == CalibrationPhase::Bottom {
                self.calibrating.start(CalibrationPhase::Idle, &mut self.config.calibration);
                self.recalculate();
            }
        }
        if self.autosave.is_some_and(|at| now.wrapping_sub(at) < u32::MAX / 2) && self.save_job != Job::Waiting {
            self.autosave = None;
            self.begin_save();
        }
        if self.pad_check.is_some_and(|at| now.wrapping_sub(at) < u32::MAX / 2) && self.save_job != Job::Waiting {
            self.pad_check = None;
            let changed = self.pad_exposed.is_some_and(|exposed| exposed != self.wants_controller());
            if changed && self.save_job == Job::Idle {
                self.action = Action::Reboot;
            }
        }
    }

    /// Whether the computer should see a controller, going by what is in flash:
    /// if one is on in some profile, or a key can switch it on.
    pub fn wants_controller(&self) -> bool {
        let switch = Code(keycode::system::CONTROLLER);
        self.saved.profiles.iter().any(|p| p.pad_options.on || p.keymap.iter().any(|l| l.contains(&switch)))
    }

    /// Call at the start if the computer has to be told about a controller
    /// before it can be used. The keyboard then asks for a restart when that
    /// changes, because a computer only looks once.
    pub fn exposes_controller(&mut self, on: bool) {
        self.pad_exposed = Some(on);
    }

    /// The LEDs that the computer wants to see, one bit each, as they come.
    pub fn host_leds(&mut self, bits: u8) {
        self.host_leds = bits;
    }

    fn carry_out(&mut self, code: u16) {
        use heh_protocol::keycode::system::*;
        // Do not save something half done on the page along with it.
        let mine = !self.changed || self.autosave.is_some();
        let s = &mut self.config.settings;
        let pad = &mut self.config.profiles[(s.profile as usize).min(PROFILES - 1)].pad_options;
        let [keys, glow] = &mut self.config.lighting;
        let effects = EFFECTS.len() as u8;
        let next = |e: u8| if e + 1 < effects { e + 1 } else { 0 };
        match code {
            BOOTLOADER => self.action = Action::Bootloader,
            REBOOT => self.action = Action::Reboot,
            WIN_LOCK => s.win_lock = !s.win_lock,
            PROFILE_NEXT => s.profile = (s.profile + 1) % PROFILES as u8,
            PROFILE..=0x051F if ((code - PROFILE) as usize) < PROFILES => s.profile = (code - PROFILE) as u8,
            LED_TOGGLE => keys.on = !keys.on,
            LED_NEXT => keys.effect = next(keys.effect.min(effects)),
            LED_PREV => keys.effect = keys.effect.min(effects).checked_sub(1).unwrap_or(effects - 1),
            LED_BRIGHTER => keys.brightness = keys.brightness.saturating_add(16),
            LED_DIMMER => keys.brightness = keys.brightness.saturating_sub(16),
            LED_FASTER => keys.speed = keys.speed.saturating_add(16),
            LED_SLOWER => keys.speed = keys.speed.saturating_sub(16),
            LED_HUE => keys.c1.h = keys.c1.h.wrapping_add(12),
            CONTROLLER => pad.on = !pad.on,
            GLOW_TOGGLE => glow.on = !glow.on,
            GLOW_NEXT => glow.effect = next(glow.effect.min(effects)),
            _ => return,
        }
        if matches!(code, BOOTLOADER | REBOOT) {
            return;
        }
        self.changed = true;
        if mine {
            self.autosave = Some(self.clock_ms.wrapping_add(AUTOSAVE_MS));
        }
    }

    /// Something that the page has changed.
    fn edited(&mut self, changed: bool) {
        self.heard();
        if changed {
            self.changed = true;
            self.autosave = None;
        }
    }

    fn heard(&self) {
        self.heard_ms.set(self.clock_ms);
    }

    fn recalculate(&mut self) {
        self.quiet = [0; KEYS];
        self.refresh = 0;
    }

    /// The configuration has been replaced or its layout has changed.
    fn applied(&mut self) {
        self.recalculate();
        self.mounted = [false; KEYS];
        for shape in self.board.shapes.iter().filter(|s| s.visible(&self.config.layout)) {
            self.mounted[shape.key as usize] = true;
        }
    }

    fn begin_save(&mut self) {
        self.saved = self.config;
        self.changed = false;
        self.save_job = Job::Waiting;
        self.pad_check = Some(self.clock_ms.wrapping_add(RESTART_MS));
    }

    /// Whether a report should go out now, at the polling rate that is set.
    /// Ask after every frame.
    pub fn report_due(&self) -> bool {
        !self.reports.is_empty() && self.may_report()
    }

    fn may_report(&self) -> bool {
        let per_report = (self.board.frames_per_ms * 1000 / self.config.settings.polling.hz()).max(1);
        self.frame % per_report == 0
    }

    /// The same for [`Self::next_mouse`].
    pub fn mouse_due(&self) -> bool {
        self.mouse.due() && self.may_report()
    }

    pub fn next_mouse(&mut self) -> Option<MouseReport> {
        self.mouse.next_report()
    }

    fn pad_options(&self) -> PadOptions {
        self.config.profiles[(self.config.settings.profile as usize).min(PROFILES - 1)].pad_options
    }

    /// The same for [`Self::next_pad`].
    pub fn pad_due(&self) -> bool {
        self.may_report() && self.pad_seen != (self.pad, self.pad_options())
    }

    /// The controller as the driver for Xbox 360 controllers reads it, if it
    /// has changed.
    pub fn next_pad(&mut self) -> Option<[u8; PAD_REPORT]> {
        self.pad_seen = (self.pad, self.pad_options());
        let report = self.pad.report(&self.pad_seen.1);
        (core::mem::replace(&mut self.pad_sent, report) != report).then_some(report)
    }

    pub fn next_report(&mut self) -> Option<Report> {
        self.reports.pop()
    }

    /// The computer has forgotten all keys, or has never seen one.
    pub fn reconnected(&mut self) {
        self.output.release_all(&mut |_| {});
        self.typed = Report::default();
        self.reports = Queue::default();
        self.mouse = Mouse::default();
        self.pad_sent = Pad::default().report(&PadOptions::default());
        self.pad_seen = Default::default();
        self.host_leds = 0;
    }

    /// The computer is asleep: no lights. Keys still make reports, and those
    /// are a reason to wake it.
    pub fn sleep(&mut self, on: bool) {
        self.asleep = on;
    }

    /// Something a key asked for that only the hardware can do.
    pub fn take_action(&mut self) -> Action {
        core::mem::replace(&mut self.action, Action::None)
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

    fn indicates(&self, kind: IndicatorKind) -> bool {
        match kind {
            IndicatorKind::WinLock => self.config.settings.win_lock,
            IndicatorKind::Macro => self.output.is_playing(),
            IndicatorKind::Layer => self.active_layer() != 0,
            _ => self.host_leds & 1 << kind as u8 != 0,
        }
    }

    fn mark(&self, view: &mut View<KEYS, GLOW>) {
        (view.marks, view.marks_only) = ([None; KEYS], false);
        // The layer first: the others show on top of it.
        for kind in IndicatorKind::ALL.iter().rev().filter(|k| self.indicates(**k)) {
            let indicator = &self.config.indicators[*kind as usize];
            if !indicator.on {
                continue;
            }
            if *kind == IndicatorKind::Layer {
                let layer = (self.active_layer() as usize).min(LAYERS - 1);
                let profile = &self.config.profiles[(self.config.settings.profile as usize).min(PROFILES - 1)];
                for (mark, code) in view.marks.iter_mut().zip(&profile.keymap[layer]) {
                    *mark = (code.0 > keycode::TRANSPARENT).then_some(indicator.colour);
                }
                for a in profile.advanced().iter().filter(|a| a.layer as usize == layer && !a.kind.limits_keys()) {
                    if let (Some(mark), true) = (view.marks.get_mut(a.key as usize), a.kind != AdvancedKind::Empty) {
                        *mark = Some(indicator.colour);
                    }
                }
                view.marks_only = true;
            } else {
                for k in indicator.keys {
                    if let Some(mark) = view.marks.get_mut(k as usize) {
                        *mark = Some(indicator.colour);
                    }
                }
            }
        }
    }

    /// Copy what [`crate::Lights`] needs for a picture.
    pub fn look(&mut self, view: &mut View<KEYS, GLOW>) {
        let c = &self.config;
        let idle = self.clock_ms.wrapping_sub(self.active_ms) / 60_000;
        let timeout = c.settings.led_timeout_min as u32;
        view.on = !self.asleep && (timeout == 0 || idle < timeout || self.streaming);
        view.streaming = self.streaming;
        view.layout = c.layout;
        view.lighting = c.lighting;
        for k in 0..KEYS {
            let cal = &c.calibration[k];
            let full = c.curves[(cal.curve as usize).min(CURVES - 1)].travel_um.max(1) as u32;
            view.depth[k] = (self.engines[k].travel_um() as u32 * 255 / full).min(255) as u8;
        }
        self.mark(view);
        (view.held, view.tapped) = (self.reported, self.tapped);
        self.tapped = [false; KEYS];
        if self.streaming {
            (view.key_colours, view.glow_colours) = (self.key_frame, self.glow_frame);
        } else {
            view.key_colours = c.key_paint.map(|c| c.0);
            view.glow_colours = c.glow_paint.map(|c| c.0);
        }
        for (own, light) in view.own.iter_mut().zip(&c.lighting) {
            if let Some(fx) = light.effect.checked_sub(CUSTOM_EFFECT).and_then(|slot| c.fx.get(slot as usize)) {
                *own = *fx;
            }
        }
    }
}

impl<const KEYS: usize, const GLOW: usize> Device for Keyboard<KEYS, GLOW> {
    fn hello(&self) -> Hello {
        self.heard();
        Hello { protocol: PROTOCOL_VERSION, firmware: self.board.firmware, mcu: self.board.mcu }
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    fn settings(&self) -> Settings {
        self.config.settings
    }

    fn set_settings(&mut self, s: Settings) -> Result<(), Status> {
        if s.profile as usize >= PROFILES || !self.board.polling.has(s.polling.flag()) {
            return Err(Status::OutOfRange);
        }
        self.edited(s != self.config.settings);
        self.config.settings = s;
        self.recalculate();
        Ok(())
    }

    fn lighting(&self, zone: Zone) -> Result<Lighting, Status> {
        Ok(self.config.lighting[zone as usize])
    }

    fn set_lighting(&mut self, zone: Zone, l: Lighting) -> Result<(), Status> {
        if !config::valid_lighting(&l) {
            return Err(Status::OutOfRange);
        }
        self.edited(l != self.config.lighting[zone as usize]);
        self.config.lighting[zone as usize] = l;
        Ok(())
    }

    fn layout(&self) -> [u8; MAX_LAYOUT_GROUPS] {
        self.config.layout
    }

    fn set_layout(&mut self, group: u8, choice: u8) -> Result<(), Status> {
        let g = self.board.groups.get(group as usize).ok_or(Status::OutOfRange)?;
        if choice as usize >= g.choices.len() {
            return Err(Status::OutOfRange);
        }
        self.edited(self.config.layout[group as usize] != choice);
        self.config.layout[group as usize] = choice;
        self.applied();
        Ok(())
    }

    fn read_blob(&self, blob: Blob, index: u8, offset: usize, out: &mut [u8]) -> Result<usize, Status> {
        self.heard();
        if blob != Blob::Descriptor {
            return self.config.read(blob as u8, index, offset, out);
        }
        let all = &self.descriptor[..self.capabilities.descriptor_len as usize];
        let rest = all.get(offset..).ok_or(Status::OutOfRange)?;
        let n = rest.len().min(out.len());
        out[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }

    fn write_blob(&mut self, blob: Blob, index: u8, offset: usize, data: &[u8]) -> Result<(), Status> {
        if blob == Blob::Fx {
            // Takes effect with `commit_fx`, which also notices a mix of slots.
            self.heard();
            if index as usize >= FX_SLOTS {
                return Err(Status::OutOfRange);
            }
            self.fx_upload.get_mut(offset..offset + data.len()).ok_or(Status::OutOfRange)?.copy_from_slice(data);
            return Ok(());
        }
        let changed = self.config.write(blob as u8, index, offset, data)?;
        self.edited(changed);
        if matches!(blob, Blob::Calibration | Blob::Curve) {
            self.recalculate();
        }
        Ok(())
    }

    fn commit_fx(&mut self, slot: u8, len: u16, crc: u16) -> Result<(), Status> {
        let fx = self.config.fx.get_mut(slot as usize).ok_or(Status::OutOfRange)?;
        let code = self.fx_upload.get(..len as usize).ok_or(Status::OutOfRange)?;
        if crc16(code) != crc {
            return Err(Status::BadCrc);
        }
        if len != 0 {
            heh_fx::Program::load(code).map_err(|_| Status::Invalid)?;
        }
        let changed = fx.code() != code;
        fx.code[..code.len()].copy_from_slice(code);
        fx.len = len;
        self.edited(changed);
        Ok(())
    }

    fn start_calibration(&mut self, phase: CalibrationPhase) -> Result<(), Status> {
        self.heard();
        self.calibrating.start(phase, &mut self.config.calibration);
        self.unasked = false;
        self.recalculate();
        Ok(())
    }

    fn calibration_status(&self) -> CalibrationStatus {
        self.heard();
        self.calibrating.status(&self.config.calibration, &self.mounted, self.board.frames_per_ms.max(1))
    }

    fn analog(&self, key: u8) -> Option<Analog> {
        self.heard();
        let k = key as usize;
        Some(Analog { raw: *self.raw.get(k)?, travel_um: self.engines[k].travel_um(), pressed: self.reported[k] })
    }

    fn stream(&mut self, on: bool) -> Result<(), Status> {
        self.heard();
        self.streaming = on;
        self.key_frame = [[0; 3]; KEYS];
        self.glow_frame = [[0; 3]; GLOW];
        Ok(())
    }

    fn stream_frame(&mut self, zone: Zone, first: u8, rgb: &[u8]) -> Result<(), Status> {
        self.heard();
        if !self.streaming {
            return Err(Status::Invalid);
        }
        let zone: &mut [[u8; 3]] = match zone {
            Zone::PerKey => &mut self.key_frame,
            Zone::Underglow => &mut self.glow_frame,
        };
        let first = first as usize;
        let leds = zone.get_mut(first..first + rgb.len() / 3).ok_or(Status::OutOfRange)?;
        leds.iter_mut().zip(rgb.as_chunks::<3>().0).for_each(|(led, c)| *led = *c);
        Ok(())
    }

    fn update_begin(&mut self, image: ImageHeader) -> Result<(), Status> {
        self.heard();
        self.update.begin(Receiver::new(image, self.board.name, self.board.image_room)?);
        Ok(())
    }

    fn update_write(&mut self, offset: u32, data: &[u8]) -> Result<(), Status> {
        self.heard();
        self.update.write(offset, data)
    }

    fn update_finish(&mut self) -> Result<(), Status> {
        self.heard();
        self.update.finish()
    }

    fn dirty(&self) -> bool {
        self.changed || self.save_job == Job::Failed
    }

    /// The flash needs a moment, so the answer is `Busy` until it is done.
    fn save(&mut self) -> Result<(), Status> {
        self.heard();
        self.autosave = None;
        match self.save_job {
            Job::Waiting => return Err(Status::Busy),
            Job::Failed => {
                // Reported once. The next attempt starts over.
                self.save_job = Job::Idle;
                self.changed = true;
                return Err(Status::FlashError);
            }
            Job::Idle => {}
        }
        if !self.changed {
            return Ok(());
        }
        if !self.config.curves_ok() {
            return Err(Status::Invalid);
        }
        self.begin_save();
        Err(Status::Busy)
    }

    fn revert(&mut self) -> Result<(), Status> {
        self.heard();
        self.config = self.saved;
        self.changed = false;
        self.autosave = None;
        self.applied();
        Ok(())
    }

    fn factory_reset(&mut self) -> Result<(), Status> {
        self.heard();
        if self.save_job == Job::Waiting {
            return Err(Status::Busy);
        }
        // Calibration belongs to the hardware, not to the user's preferences.
        let calibration = self.config.calibration;
        self.config = Config { calibration, ..Config::factory(&self.board) };
        self.applied();
        self.autosave = None;
        self.begin_save();
        Ok(())
    }
}
