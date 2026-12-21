//! Reference renderer. The browser draws its preview with it; firmware does the
//! same steps with `heh-fx` directly.

use crate::Board;
use heh_fx::{compile, limit_current, speed_scale, to_rgb8, Frame, Led, Press, Program, BUILTIN};
use heh_protocol::{Analog, Hsv, Lighting, Zone, CUSTOM_EFFECT, NONE, PAINTED};

/// Press history that reactive effects look at.
#[derive(Clone, Debug, Default)]
pub struct Presses {
    was: Vec<bool>,
    age: Vec<f32>,
    heat: Vec<f32>,
    recent: Vec<Press>,
}

impl Presses {
    pub fn update(&mut self, dt: f32, keys: &[Analog], position: impl Fn(u8) -> Option<(f32, f32)>) {
        self.was.resize(keys.len(), false);
        self.age.resize(keys.len(), 1000.0);
        self.heat.resize(keys.len(), 0.0);
        self.recent.iter_mut().for_each(|p| p.age += dt);
        self.recent.retain(|p| p.age < 4.0);
        for (k, a) in keys.iter().enumerate() {
            self.age[k] = (self.age[k] + dt).min(1000.0);
            self.heat[k] = (self.heat[k] - dt * 0.03).max(0.0);
            if a.pressed && !self.was[k] {
                self.age[k] = 0.0;
                self.heat[k] = (self.heat[k] + 0.12).min(1.0);
                if let Some((x, y)) = position(k as u8) {
                    if self.recent.len() == 8 {
                        self.recent.remove(0);
                    }
                    self.recent.push(Press { x, y, age: 0.0 });
                }
            }
            self.was[k] = a.pressed;
        }
    }
}

/// State of one zone.
#[derive(Clone, Debug, Default)]
pub struct Renderer {
    phase: f32,
    code: Vec<u8>,
    loaded: Option<(u8, Vec<u8>)>,
}

/// SK6812/WS2812 class LEDs draw up to about 12 mA per channel.
const MA_PER_CHANNEL: u32 = 12;

impl Renderer {
    /// `custom` is the bytecode for effects `>= CUSTOM_EFFECT`.
    fn select(&mut self, effect: u8, custom: &[u8]) {
        let key = (effect, if effect >= CUSTOM_EFFECT { custom.to_vec() } else { Vec::new() });
        if self.loaded.as_ref() == Some(&key) {
            return;
        }
        self.code = match BUILTIN.get(effect as usize) {
            Some(e) => compile(e.source).unwrap_or_default(),
            None => key.1.clone(),
        };
        self.loaded = Some(key);
    }

    /// Colours indexed by LED number. `custom` is the bytecode of an own effect,
    /// or the painted colours, three bytes per LED. `travel_um` is the full travel per key.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        dt: f32,
        zone: Zone,
        light: &Lighting,
        custom: &[u8],
        board: &Board,
        layout: &[u8],
        keys: &[Analog],
        travel_um: &dyn Fn(usize) -> u16,
        presses: &Presses,
        budget_ma: u32,
    ) -> Vec<[u8; 3]> {
        self.select(light.effect, custom);
        // f32 time gets coarse after hours; wrap where the seam is rare.
        self.phase = (self.phase + dt * speed_scale(light.speed)) % 4096.0;
        let (w, h) = board.size();
        let scale = 1.0 / w as f32;
        let leds: Vec<(usize, Led)> = match zone {
            Zone::PerKey => board
                .visible(layout)
                .filter(|s| s.led != NONE)
                .map(|s| {
                    let k = s.key as usize;
                    let full = travel_um(k).max(1) as f32;
                    let (x, y) = center(s.x, s.y, s.w, s.h, scale);
                    let led = Led {
                        x,
                        y,
                        index: s.led as f32,
                        press: keys.get(k).map_or(0.0, |a| (a.travel_um as f32 / full).min(1.0)),
                        age: presses.age.get(k).copied().unwrap_or(1000.0),
                        heat: presses.heat.get(k).copied().unwrap_or(0.0),
                    };
                    (s.led as usize, led)
                })
                .collect(),
            Zone::Underglow => board
                .underglow
                .iter()
                .enumerate()
                .map(|(i, (x, y))| {
                    let led = Led {
                        x: *x as f32 * scale,
                        y: *y as f32 * scale,
                        index: i as f32,
                        age: 1000.0,
                        ..Default::default()
                    };
                    (i, led)
                })
                .collect(),
        };
        let mut out = vec![[0u8; 3]; leds.iter().map(|(i, _)| i + 1).max().unwrap_or(0)];
        if !light.on {
            return out;
        }
        if light.effect == PAINTED {
            for (i, _) in &leds {
                let c = custom.as_chunks::<3>().0.get(*i).copied().unwrap_or_default();
                out[*i] = to_rgb8(c.map(|v| v as f32 / 255.0), light.brightness);
            }
            limit_current(out.as_flattened_mut(), MA_PER_CHANNEL, budget_ma);
            return out;
        }
        let Ok(program) = Program::load(&self.code) else { return out };
        let frame = Frame {
            t: self.phase,
            count: leds.len() as f32,
            center: (0.5, h as f32 * scale / 2.0),
            c1: rgb(light.c1),
            c2: rgb(light.c2),
            presses: &presses.recent,
        };
        for (i, led) in &leds {
            out[*i] = to_rgb8(program.eval(&frame, led), light.brightness);
        }
        limit_current(out.as_flattened_mut(), MA_PER_CHANNEL, budget_ma);
        out
    }
}

pub(crate) fn center(x: u16, y: u16, w: u8, h: u8, scale: f32) -> (f32, f32) {
    ((x as f32 + w as f32 / 2.0) * scale, (y as f32 + h as f32 / 2.0) * scale)
}

fn rgb(c: Hsv) -> [f32; 3] {
    heh_fx::hsv(c.h as f32 / 256.0, c.s as f32 / 255.0, c.v as f32 / 255.0)
}

impl Board {
    /// Centre of a key in lighting coordinates.
    pub fn position(&self, layout: &[u8], key: u8) -> Option<(f32, f32)> {
        let scale = 1.0 / self.size().0 as f32;
        self.visible(layout).find(|s| s.key == key).map(|s| center(s.x, s.y, s.w, s.h, scale))
    }
}
