use crate::board::{Board, FX_MAX};
use crate::config::Fx;
use crate::effects::EFFECTS;
use heh_fx::{speed_scale, to_rgb8, Frame, Led, Press, Program};
use heh_protocol::{Hsv, Lighting, CUSTOM_EFFECT, MAX_LAYOUT_GROUPS, NONE, PAINTED};

const PRESSES: usize = 8;
/// Longer than any effect looks back.
const LONG_AGO: f32 = 1000.0;

/// What the lights need to know about the keyboard. Copied in one go by
/// [`crate::Keyboard::look`], so that drawing holds up nobody.
pub struct View<const KEYS: usize, const GLOW: usize> {
    pub(crate) on: bool,
    pub(crate) streaming: bool,
    pub(crate) layout: [u8; MAX_LAYOUT_GROUPS],
    pub(crate) lighting: [Lighting; 2],
    /// Travel of every key, 0..=255.
    pub(crate) depth: [u8; KEYS],
    pub(crate) held: [bool; KEYS],
    /// Pressed at some point since the last picture, however short.
    pub(crate) tapped: [bool; KEYS],
    /// Painted or streamed.
    pub(crate) key_colours: [[u8; 3]; KEYS],
    pub(crate) glow_colours: [[u8; 3]; GLOW],
    pub(crate) own: [Fx; 2],
    /// Keys that indicate something, in their colour.
    pub(crate) marks: [Option<[u8; 3]>; KEYS],
    /// Leave all other keys dark.
    pub(crate) marks_only: bool,
}

/// Indicators stay readable at low brightness.
const MARK_BRIGHTNESS: u8 = 80;

impl<const KEYS: usize, const GLOW: usize> Default for View<KEYS, GLOW> {
    fn default() -> Self {
        Self {
            on: false,
            streaming: false,
            layout: [NONE; MAX_LAYOUT_GROUPS],
            lighting: [Lighting::default(); 2],
            depth: [0; KEYS],
            held: [false; KEYS],
            tapped: [false; KEYS],
            key_colours: [[0; 3]; KEYS],
            glow_colours: [[0; 3]; GLOW],
            own: [Fx { len: 0, code: [0; FX_MAX] }; 2],
            marks: [None; KEYS],
            marks_only: false,
        }
    }
}

/// Draws both zones.
pub struct Lights<const KEYS: usize, const GLOW: usize> {
    board: Board<KEYS, GLOW>,
    /// One LED per key: `None` where the layout has no key.
    places: [Option<(f32, f32)>; KEYS],
    placed_for: [u8; MAX_LAYOUT_GROUPS],
    centre: (f32, f32),
    scale: f32,
    count: f32,
    was_held: [bool; KEYS],
    age: [f32; KEYS],
    heat: [f32; KEYS],
    presses: [Press; PRESSES],
    recent: usize,
    phase: [f32; 2],
}

impl<const KEYS: usize, const GLOW: usize> Lights<KEYS, GLOW> {
    pub fn new(board: Board<KEYS, GLOW>) -> Self {
        let size = |f: &dyn Fn(&heh_protocol::KeyShape) -> u16| board.shapes.iter().map(f).max().unwrap_or(16).max(16);
        let (w, h) = (size(&|s| s.x + s.w as u16), size(&|s| s.y + s.h as u16));
        let scale = 1.0 / w as f32;
        Self {
            board,
            places: [None; KEYS],
            // No layout looks like this, so the first picture places the keys.
            placed_for: [NONE - 1; MAX_LAYOUT_GROUPS],
            centre: (0.5, h as f32 * scale / 2.0),
            scale,
            count: 0.0,
            was_held: [false; KEYS],
            age: [LONG_AGO; KEYS],
            heat: [0.0; KEYS],
            presses: [Press::default(); PRESSES],
            recent: 0,
            phase: [0.0; 2],
        }
    }

    fn place(&mut self, layout: &[u8; MAX_LAYOUT_GROUPS]) {
        self.places = [None; KEYS];
        for s in self.board.shapes.iter().filter(|s| s.led != NONE && s.visible(layout)) {
            let (x, y) = (s.x as f32 + s.w as f32 / 2.0, s.y as f32 + s.h as f32 / 2.0);
            self.places[s.key as usize] = Some((x * self.scale, y * self.scale));
        }
        self.count = self.places.iter().flatten().count() as f32;
        self.placed_for = *layout;
    }

    fn follow(&mut self, dt: f32, view: &View<KEYS, GLOW>) {
        let recent = &mut self.presses[..self.recent];
        recent.iter_mut().for_each(|p| p.age += dt);
        // Oldest first, so the ones to forget are at the start.
        let old = recent.iter().filter(|p| p.age >= 4.0).count();
        recent.copy_within(old.., 0);
        self.recent -= old;
        for k in 0..KEYS {
            self.age[k] = (self.age[k] + dt).min(LONG_AGO);
            self.heat[k] = (self.heat[k] - dt * 0.03).max(0.0);
            let pressed = view.held[k] || view.tapped[k];
            if pressed && !self.was_held[k] {
                self.age[k] = 0.0;
                self.heat[k] = (self.heat[k] + 0.12).min(1.0);
                if let Some((x, y)) = self.places[k] {
                    if self.recent == PRESSES {
                        self.presses.copy_within(1.., 0);
                        self.recent -= 1;
                    }
                    self.presses[self.recent] = Press { x, y, age: 0.0 };
                    self.recent += 1;
                }
            }
            self.was_held[k] = view.held[k];
        }
    }

    /// Colours of all LEDs `dt` seconds after the last picture. Pass the result
    /// through [`heh_fx::limit_current`] before it reaches the LEDs. Returns
    /// whether any LED is meant to be lit, so that their supply can be cut.
    pub fn draw(
        &mut self,
        dt: f32,
        view: &View<KEYS, GLOW>,
        keys: &mut [[u8; 3]; KEYS],
        glow: &mut [[u8; 3]; GLOW],
    ) -> [bool; 2] {
        if self.placed_for != view.layout {
            self.place(&view.layout);
        }
        self.follow(dt, view);
        for (phase, light) in self.phase.iter_mut().zip(&view.lighting) {
            // Fractions of f32 get coarse after hours; wrap where the seam is rare.
            *phase = (*phase + dt * speed_scale(light.speed)) % 4096.0;
        }
        *keys = [[0; 3]; KEYS];
        *glow = [[0; 3]; GLOW];
        if !view.on {
            return [false; 2];
        }
        if view.streaming {
            (*keys, *glow) = (view.key_colours, view.glow_colours);
            return [true; 2];
        }
        let [per_key, underglow] = &view.lighting;
        let mut lit = [per_key.on && per_key.brightness != 0, underglow.on && underglow.brightness != 0];
        if lit[0] {
            let frame = self.frame(0, self.count, per_key);
            let led = |k: usize| {
                let (x, y) = self.places[k]?;
                let press = view.depth[k] as f32 / 255.0;
                Some(Led { x, y, index: k as f32, press, age: self.age[k], heat: self.heat[k] })
            };
            paint(per_key, &view.own[0], &frame, led, &view.key_colours, keys);
        }
        if lit[1] {
            let frame = self.frame(1, GLOW as f32, underglow);
            let led = |i: usize| {
                let (x, y) = self.board.underglow[i];
                let (x, y) = (x as f32 * self.scale, y as f32 * self.scale);
                Some(Led { x, y, index: i as f32, age: LONG_AGO, ..Default::default() })
            };
            paint(underglow, &view.own[1], &frame, led, &view.glow_colours, glow);
        }
        if view.marks_only {
            *keys = [[0; 3]; KEYS];
        }
        for ((led, mark), _) in keys.iter_mut().zip(&view.marks).zip(&self.places).filter(|(_, p)| p.is_some()) {
            if let Some(colour) = mark {
                *led = to_rgb8(colour.map(|v| v as f32 / 255.0), per_key.brightness.max(MARK_BRIGHTNESS));
                lit[0] = true;
            }
        }
        lit
    }

    fn frame(&self, zone: usize, count: f32, light: &Lighting) -> Frame<'_> {
        Frame {
            t: self.phase[zone],
            count,
            center: self.centre,
            c1: rgb(light.c1),
            c2: rgb(light.c2),
            presses: &self.presses[..self.recent],
        }
    }
}

fn paint(
    light: &Lighting,
    own: &Fx,
    frame: &Frame,
    led: impl Fn(usize) -> Option<Led>,
    painted: &[[u8; 3]],
    out: &mut [[u8; 3]],
) {
    let code = match EFFECTS.get(light.effect as usize) {
        Some(code) => *code,
        None if light.effect >= CUSTOM_EFFECT => own.code(),
        None => &[],
    };
    let program = Program::load(code).ok();
    for (i, out) in out.iter_mut().enumerate() {
        let Some(led) = led(i) else { continue };
        let colour = match (&program, light.effect) {
            (_, PAINTED) => painted[i].map(|v| v as f32 / 255.0),
            (Some(program), _) => program.eval(frame, &led),
            _ => continue,
        };
        *out = to_rgb8(colour, light.brightness);
    }
}

fn rgb(c: Hsv) -> [f32; 3] {
    heh_fx::hsv(c.h as f32 / 256.0, c.s as f32 / 255.0, c.v as f32 / 255.0)
}
