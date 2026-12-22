//! From "these keys are pressed" to "these keycodes are down": layers, tap or
//! hold, dynamic keystrokes, toggles, release keys and macros.

use crate::HYSTERESIS_UM;
use heh_protocol::keycode::{self, Keycode, LayerOp};
use heh_protocol::{AdvancedKey, AdvancedKind, MacroStep, MACRO_STEPS};

/// How long a tapped key stays down. Long enough for every host and game loop
/// that polls the keyboard instead of listening.
pub const TAP_MS: u32 = 8;
/// Pause between macro steps, so that each one gets a report of its own.
pub const STEP_MS: u32 = 2;
/// Tap or hold keys made with a keycode instead of an advanced entry.
pub const TERM_MS: u16 = 200;

const TAPS: usize = 16;

/// The active profile, however the firmware stores it.
pub trait Bindings {
    fn layers(&self) -> u8;
    fn keycode(&self, layer: u8, key: u8) -> u16;
    fn advanced(&self) -> &[AdvancedKey];
    fn macro_step(&self, number: u8, step: usize) -> MacroStep;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A keyboard usage (`0x04..=0xE7`), media or mouse code changed.
    Down(u16),
    Up(u16),
    /// One of [`keycode::system`], to be carried out by the firmware.
    System(u16),
}

/// What a key is doing. Decided when it goes down, so that changing the layer
/// or the settings meanwhile cannot leave a keycode stuck.
#[derive(Clone, Copy, Debug, Default)]
enum State {
    #[default]
    Up,
    Code(u16),
    /// Tap or hold, not known yet.
    Undecided {
        tap: u16,
        hold: u16,
        since: u32,
        term: u16,
        hold_on_other: bool,
    },
    Toggle {
        code: u16,
        since: u32,
        term: u16,
        was_on: bool,
    },
    /// The finger is gone, the code stays down.
    Latched(u16),
    Dynamic {
        codes: [u16; 4],
        actions: [u8; 4],
        bottom_um: u16,
        held: u8,
        at_bottom: bool,
    },
    Release {
        own: u16,
        then: u16,
        hold_ms: u16,
    },
}

#[derive(Clone, Copy, Debug)]
struct Playing {
    number: u8,
    step: usize,
    /// Times played to the end.
    rounds: u16,
    key_held: bool,
    /// Triggered once more while playing.
    again: bool,
    next: u32,
    /// Codes this macro has pressed and not released yet.
    held: [u16; MACRO_STEPS],
}

/// Keycode output of a keyboard with up to 256 positions.
#[derive(Clone, Debug)]
pub struct Output<const KEYS: usize> {
    /// Ignore both Win keys.
    pub win_lock: bool,
    keys: [State; KEYS],
    /// Some of them may be [`State::Undecided`].
    undecided: bool,
    /// How many sources hold a usage, media or mouse code.
    count: [u8; 0x130],
    taps: [(u16, u32); TAPS],
    playing: Option<Playing>,
    base: u8,
    toggled: u16,
    one_shot: u16,
    held_layers: [u8; 16],
    now: u32,
}

impl State {
    /// Whether time or depth can change it while the key stays down.
    fn waits(&self) -> bool {
        matches!(self, State::Undecided { .. } | State::Dynamic { .. })
    }
}

impl<const KEYS: usize> Default for Output<KEYS> {
    fn default() -> Self {
        Self {
            win_lock: false,
            keys: [State::Up; KEYS],
            undecided: false,
            count: [0; 0x130],
            taps: [(0, 0); TAPS],
            playing: None,
            base: 0,
            toggled: 0,
            one_shot: 0,
            held_layers: [0; 16],
            now: 0,
        }
    }
}

impl<const KEYS: usize> Output<KEYS> {
    /// Highest active layer, for a layer indicator.
    pub fn layer(&self) -> u8 {
        (0..16).rev().find(|l| self.active(*l)).unwrap_or(0)
    }

    /// Whether a macro is running.
    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Whether a keyboard usage, media or mouse code is down. Build reports from this
    /// after [`Self::update`].
    pub fn is_down(&self, code: u16) -> bool {
        self.count.get(code as usize).is_some_and(|n| *n > 0)
    }

    /// Let go of everything and return to the first layer. Call it when the
    /// profile or the USB connection changes.
    pub fn release_all(&mut self, send: &mut impl FnMut(Event)) {
        for (code, _) in self.count.iter().enumerate().filter(|(_, n)| **n > 0) {
            send(Event::Up(code as u16));
        }
        *self = Self { win_lock: self.win_lock, now: self.now, ..Self::default() };
    }

    /// Call once per scan with the state of every key (after SOCD), its travel
    /// and a millisecond clock, which may wrap around.
    pub fn update(
        &mut self,
        now_ms: u32,
        pressed: &[bool; KEYS],
        travel_um: impl Fn(usize) -> u16,
        bindings: &impl Bindings,
        send: &mut impl FnMut(Event),
    ) {
        self.now = now_ms;
        for i in 0..TAPS {
            let (code, until) = self.taps[i];
            if code != 0 && self.reached(until) {
                self.end_tap(i, send);
            }
        }
        self.play(bindings, send);

        // Most of the time there is nothing to do. This is where a scan spends
        // its time, so look once at every key instead of three times.
        let (mut released, mut started, mut waiting) = (false, false, false);
        for (pressed, state) in pressed.iter().zip(&self.keys) {
            let up = matches!(state, State::Up | State::Latched(_));
            released |= !pressed & !up;
            started |= pressed & up;
            waiting |= state.waits();
        }
        // Releases first: a tap that ends in the same scan as another key
        // starts is still a tap.
        for k in 0..if released { KEYS } else { 0 } {
            if !pressed[k] && !matches!(self.keys[k], State::Up | State::Latched(_)) {
                self.key_up(k, send);
            }
        }
        for k in 0..if started { KEYS } else { 0 } {
            if pressed[k] && matches!(self.keys[k], State::Up | State::Latched(_)) {
                self.decide_others(send);
                self.key_down(k, bindings, send);
                waiting |= self.keys[k].waits();
            }
        }
        for k in 0..if waiting { KEYS } else { 0 } {
            match self.keys[k] {
                State::Undecided { hold, since, term, .. } if self.now.wrapping_sub(since) >= term as u32 => {
                    self.keys[k] = State::Code(hold);
                    self.set(hold, true, send);
                }
                State::Dynamic { bottom_um, at_bottom, .. } => {
                    let z = travel_um(k);
                    let deep = z >= if at_bottom { bottom_um.saturating_sub(HYSTERESIS_UM) } else { bottom_um };
                    if deep != at_bottom {
                        self.stage(k, if deep { 1 } else { 2 }, send);
                    }
                }
                _ => {}
            }
        }
    }

    fn reached(&self, at: u32) -> bool {
        self.now.wrapping_sub(at) < u32::MAX / 2
    }

    fn active(&self, layer: u8) -> bool {
        let bit = 1u16 << (layer & 15);
        layer == self.base || (self.toggled | self.one_shot) & bit != 0 || self.held_layers[layer as usize & 15] > 0
    }

    /// Another key goes down while some are undecided. Settling them now keeps
    /// the order in which they were typed.
    fn decide_others(&mut self, send: &mut impl FnMut(Event)) {
        if !core::mem::take(&mut self.undecided) {
            return;
        }
        for k in 0..KEYS {
            if let State::Undecided { tap, hold, hold_on_other, .. } = self.keys[k] {
                let code = if hold_on_other { hold } else { tap };
                self.keys[k] = State::Code(code);
                self.set(code, true, send);
            }
        }
    }

    fn key_down(&mut self, k: usize, bindings: &impl Bindings, send: &mut impl FnMut(Event)) {
        if let State::Latched(code) = self.keys[k] {
            self.keys[k] = State::Toggle { code, since: self.now, term: 0, was_on: true };
            return;
        }
        let key = k as u8;
        let (mut code, mut kind) = (keycode::NO, AdvancedKind::Empty);
        for layer in (0..bindings.layers().min(16)).rev().filter(|l| *l == 0 || self.active(*l)) {
            code = bindings.keycode(layer, key);
            let entry = bindings
                .advanced()
                .iter()
                .find(|a| (a.layer, a.key) == (layer, key) && !a.kind.limits_keys() && a.kind != AdvancedKind::Empty);
            if let Some(a) = entry {
                kind = a.kind;
                break;
            }
            if code != keycode::TRANSPARENT {
                break;
            }
        }
        if code == keycode::GRAVE_ESC {
            let other = [0xE1, 0xE5, 0xE3, 0xE7].iter().any(|m| self.is_down(*m));
            code = if other { 0x35 } else { 0x29 };
        }
        // Modifiers do not use up a "next key only" layer.
        if !matches!(Keycode::from(code), Keycode::Layer(LayerOp::OneShot, _) | Keycode::Key(0xE0..=0xE7)) {
            self.one_shot = 0;
        }
        let since = self.now;
        self.keys[k] = match kind {
            AdvancedKind::Empty | AdvancedKind::Socd { .. } | AdvancedKind::Group { .. } => match Keycode::from(code) {
                Keycode::ModTap { usage, .. } | Keycode::LayerTap { usage, .. } if usage != 0 => State::Undecided {
                    tap: usage as u16,
                    hold: code & 0xFF00,
                    since,
                    term: TERM_MS,
                    hold_on_other: true,
                },
                _ => {
                    self.set(code, true, send);
                    State::Code(code)
                }
            },
            AdvancedKind::ModTap { tap, hold, term_ms, hold_on_other } => {
                State::Undecided { tap, hold, since, term: term_ms, hold_on_other }
            }
            AdvancedKind::Toggle { code, term_ms } => {
                self.set(code, true, send);
                State::Toggle { code, since, term: term_ms, was_on: false }
            }
            AdvancedKind::Dks { codes, actions, bottom_um } => {
                State::Dynamic { codes, actions, bottom_um, held: 0, at_bottom: false }
            }
            AdvancedKind::OnRelease { code: then, hold_ms } => {
                // Pressed again: a release key still running has to stop now.
                for i in 0..TAPS {
                    if self.taps[i].0 == then && then != 0 {
                        self.end_tap(i, send);
                    }
                }
                self.set(code, true, send);
                State::Release { own: code, then, hold_ms }
            }
        };
        self.undecided |= matches!(self.keys[k], State::Undecided { .. });
        self.stage(k, 0, send);
    }

    fn key_up(&mut self, k: usize, send: &mut impl FnMut(Event)) {
        if matches!(self.keys[k], State::Dynamic { at_bottom: true, .. }) {
            self.stage(k, 2, send);
        }
        self.stage(k, 3, send);
        let state = core::mem::take(&mut self.keys[k]);
        match state {
            State::Up | State::Latched(_) => {}
            State::Code(code) => self.set(code, false, send),
            State::Undecided { tap, .. } => self.tap(tap, TAP_MS, send),
            State::Toggle { code, since, term, was_on } => {
                if !was_on && self.now.wrapping_sub(since) < term as u32 {
                    self.keys[k] = State::Latched(code);
                } else {
                    self.set(code, false, send);
                }
            }
            State::Dynamic { codes, held, .. } => {
                for (i, code) in codes.into_iter().enumerate() {
                    if held & 1 << i != 0 {
                        self.set(code, false, send);
                    }
                }
            }
            State::Release { own, then, hold_ms } => {
                self.set(own, false, send);
                self.tap(then, hold_ms.max(1) as u32, send);
            }
        }
    }

    /// One of the four points of a dynamic keystroke has been passed.
    fn stage(&mut self, k: usize, stage: u8, send: &mut impl FnMut(Event)) {
        let State::Dynamic { codes, actions, bottom_um, mut held, mut at_bottom } = self.keys[k] else { return };
        for i in 0..4 {
            let bit = 1 << i;
            match (actions[i] >> (stage * 2) & 3, held & bit != 0) {
                // Holding from the release on would never end.
                (1, false) => self.tap(codes[i], TAP_MS, send),
                (2, false) if stage == 3 => self.tap(codes[i], TAP_MS, send),
                (2, false) => {
                    held |= bit;
                    self.set(codes[i], true, send);
                }
                (1 | 3, true) => {
                    held &= !bit;
                    self.set(codes[i], false, send);
                }
                _ => {}
            }
        }
        at_bottom = match stage {
            1 => true,
            2 => false,
            _ => at_bottom,
        };
        self.keys[k] = State::Dynamic { codes, actions, bottom_um, held, at_bottom };
    }

    fn tap(&mut self, code: u16, ms: u32, send: &mut impl FnMut(Event)) {
        if code == keycode::NO {
            return;
        }
        // The same code again, or no room: end the older tap first.
        let same = self.taps.iter().position(|t| t.0 == code);
        let slot = same.or_else(|| self.taps.iter().position(|t| t.0 == 0)).unwrap_or(0);
        self.end_tap(slot, send);
        self.set(code, true, send);
        self.taps[slot] = (code, self.now.wrapping_add(ms));
    }

    fn end_tap(&mut self, slot: usize, send: &mut impl FnMut(Event)) {
        let (code, _) = core::mem::take(&mut self.taps[slot]);
        self.set(code, false, send);
    }

    fn play(&mut self, bindings: &impl Bindings, send: &mut impl FnMut(Event)) {
        let Some(mut p) = self.playing else { return };
        let at = |step| if step < MACRO_STEPS { bindings.macro_step(p.number, step) } else { MacroStep::End };
        let mut step = at(p.step);
        // Played at least once, however short the press was.
        let stop = match (0..MACRO_STEPS).map(at).find(|s| matches!(s, MacroStep::Repeat(_) | MacroStep::End)) {
            Some(MacroStep::Repeat(0)) => p.rounds > 0 && !p.key_held,
            Some(MacroStep::Repeat(1)) => p.again,
            _ => false,
        };
        if stop {
            step = MacroStep::End;
        } else if !self.reached(p.next) {
            return;
        }
        let mut wait = STEP_MS;
        match step {
            MacroStep::End => {
                for code in p.held.into_iter().filter(|c| *c != 0) {
                    self.set(code, false, send);
                }
                self.playing = None;
                return;
            }
            MacroStep::Tap(code) => {
                self.tap(code, TAP_MS, send);
                wait = TAP_MS + STEP_MS;
            }
            MacroStep::Press(code) => {
                p.held[p.step] = code;
                self.set(code, true, send);
            }
            // A macro can only release what it has pressed itself.
            MacroStep::Release(code) => {
                if let Some(h) = p.held.iter_mut().find(|h| **h == code && code != 0) {
                    *h = 0;
                    self.set(code, false, send);
                }
            }
            MacroStep::DelayMs(ms) => wait = ms as u32,
            MacroStep::Repeat(times) => {
                for code in core::mem::replace(&mut p.held, [0; MACRO_STEPS]).into_iter().filter(|c| *c != 0) {
                    self.set(code, false, send);
                }
                p.rounds = p.rounds.saturating_add(1);
                let done = match times {
                    0 => !p.key_held,
                    1 => false,
                    n => p.rounds >= n,
                };
                if done {
                    self.playing = None;
                    return;
                }
                p.step = 0;
                p.next = self.now.wrapping_add(STEP_MS);
                self.playing = Some(p);
                return;
            }
        }
        p.step += 1;
        p.next = self.now.wrapping_add(wait);
        self.playing = Some(p);
    }

    /// Start or stop what a keycode stands for.
    fn set(&mut self, code: u16, down: bool, send: &mut impl FnMut(Event)) {
        match Keycode::from(code) {
            Keycode::Key(_) | Keycode::Media(_) | Keycode::Mouse(_) => self.hold(code, down, send),
            Keycode::ModTap { mods, .. } => self.hold_mods(mods, down, send),
            Keycode::Shortcut { mods, usage } => {
                // The modifiers surround the key.
                if down {
                    self.hold_mods(mods, true, send);
                }
                self.hold(usage as u16, down, send);
                if !down {
                    self.hold_mods(mods, false, send);
                }
            }
            Keycode::LayerTap { layer, .. } | Keycode::Layer(LayerOp::Momentary, layer) => self.hold_layer(layer, down),
            Keycode::Layer(LayerOp::OneShot, layer) => {
                self.hold_layer(layer, down);
                if down {
                    self.one_shot = 1 << layer;
                }
            }
            Keycode::Layer(op, layer) if down => match op {
                LayerOp::Toggle => self.toggled ^= 1 << layer,
                LayerOp::To => self.toggled = if layer == 0 { 0 } else { 1 << layer },
                _ => self.base = layer,
            },
            // One macro at a time; pressing it again does not restart it.
            Keycode::Macro(number) => match &mut self.playing {
                Some(p) if p.number == number => {
                    p.key_held = down;
                    p.again |= down;
                }
                None if down => {
                    self.playing = Some(Playing {
                        number,
                        step: 0,
                        rounds: 0,
                        key_held: true,
                        again: false,
                        next: self.now,
                        held: [0; MACRO_STEPS],
                    });
                }
                _ => {}
            },
            Keycode::System(code) if down => send(Event::System(code)),
            _ => {}
        }
    }

    fn hold_mods(&mut self, mods: u8, down: bool, send: &mut impl FnMut(Event)) {
        let right = if mods & 16 != 0 { 4 } else { 0 };
        for bit in (0..4).filter(|b| mods & 1 << b != 0) {
            self.hold(0xE0 + right + bit, down, send);
        }
    }

    fn hold_layer(&mut self, layer: u8, down: bool) {
        let n = &mut self.held_layers[layer as usize & 15];
        *n = if down { n.saturating_add(1) } else { n.saturating_sub(1) };
    }

    /// Several sources may hold the same code. Only the first press and the
    /// last release are visible outside.
    fn hold(&mut self, code: u16, down: bool, send: &mut impl FnMut(Event)) {
        if down && self.win_lock && matches!(code, 0xE3 | 0xE7) {
            return;
        }
        let Some(n) = self.count.get_mut(code as usize) else { return };
        match (*n, down) {
            (0, true) => send(Event::Down(code)),
            (1, false) => send(Event::Up(code)),
            _ => {}
        }
        *n = if down { n.saturating_add(1) } else { n.saturating_sub(1) };
    }
}
