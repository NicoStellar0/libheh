//! Still pictures of the lighting effects on the keyboard that is connected,
//! drawn by the code that lights it. They move while the pointer is on them.

use super::keyboard::on_screen;
use crate::state::{use_app, App};
use heh_client::{Presses, Renderer};
use heh_protocol::*;
use leptos::{html::Canvas, prelude::*};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use wasm_bindgen::JsCast;

/// Pixels of the picture, twice its size on the page.
const WIDTH: f32 = 248.0;

/// How many moments to choose the still picture from, and seconds between.
const STEPS: u32 = 7;
const STEP: f32 = 0.2;

struct Scene {
    renderer: Renderer,
    presses: Presses,
    keys: Vec<Analog>,
    /// Keys that are pressed in turn, for effects that react to typing.
    played: Vec<u8>,
    time: f32,
}

impl Scene {
    fn new(app: App) -> Self {
        let session = app.session();
        let layout = app.layout.get();
        let (w, h) = session.board.size();
        let near = |x: f32, y: f32| {
            let away = |s: &KeyShape| {
                let (dx, dy) =
                    (s.x as f32 + s.w as f32 / 2.0 - x * w as f32, s.y as f32 + s.h as f32 / 2.0 - y * h as f32);
                (dx * dx + dy * dy) as u32
            };
            session.board.visible(&layout).min_by_key(|s| away(s)).map(|s| s.key)
        };
        let played =
            [(0.2, 0.55), (0.62, 0.45), (0.9, 0.3), (0.38, 0.75), (0.1, 0.25), (0.5, 0.6), (0.75, 0.75), (0.3, 0.35)]
                .into_iter()
                .filter_map(|(x, y)| near(x, y));
        let mut scene = Self {
            renderer: Renderer::default(),
            presses: Presses::default(),
            keys: vec![Analog::default(); session.caps.keys as usize],
            played: played.collect(),
            time: 0.0,
        };
        // Some typing in the past, for the heat map: more in the middle.
        for round in 0..9u32 {
            for down in [true, false] {
                for (k, key) in scene.keys.iter_mut().enumerate() {
                    key.pressed = down && (k as u32).wrapping_mul(2_654_435_761) >> 28 > round + 4;
                }
                scene.presses.update(0.01, &scene.keys, |_| None);
            }
        }
        for _ in 0..52 {
            scene.advance(app, 1.0 / 30.0);
        }
        scene
    }

    fn advance(&mut self, app: App, dt: f32) {
        self.time += dt;
        for key in &mut self.keys {
            *key = Analog::default();
        }
        for (i, k) in self.played.iter().enumerate() {
            let at = (self.time - 0.35 - i as f32 * 0.2).rem_euclid(1.6);
            let depth = (1.0 - (at - 0.2).abs() / 0.2).max(0.0) * 1.6;
            if let Some(key) = self.keys.get_mut(*k as usize) {
                key.travel_um = (depth.min(1.0) * 4000.0) as u16;
                key.pressed = depth > 0.4;
            }
        }
        let (layout, keys, presses) = (app.layout.get_untracked(), &self.keys, &mut self.presses);
        app.session.with_untracked(|s| {
            if let Some(s) = s {
                presses.update(dt, keys, |k| s.board.position(&layout, k));
            }
        });
    }

    /// Returns how bright the whole picture is, from 0 to 1.
    fn draw(&mut self, app: App, canvas: &web_sys::HtmlCanvasElement, zone: Zone, effect: u8, dt: f32) -> f32 {
        let Some(session) = app.session.get_untracked() else { return 1.0 };
        let Some(pen) = canvas.get_context("2d").ok().flatten() else { return 1.0 };
        let Ok(pen) = pen.dyn_into::<web_sys::CanvasRenderingContext2d>() else { return 1.0 };
        let layout = app.layout.get_untracked();
        let light =
            Lighting { on: true, effect, brightness: 255, speed: 128, ..app.lighting.get_untracked()[zone as usize] };
        let code = match effect {
            PAINTED => app.paint.with_untracked(|p| p[zone as usize].as_flattened().to_vec()),
            CUSTOM_EFFECT.. => {
                app.fx.with_untracked(|f| f.get((effect - CUSTOM_EFFECT) as usize).cloned().unwrap_or_default())
            }
            _ => Vec::new(),
        };
        let colours = self.renderer.render(
            dt,
            zone,
            &light,
            &code,
            &session.board,
            &layout,
            &self.keys,
            &|_| 4000,
            &self.presses,
            u32::MAX,
        );
        let (w, h) = session.board.size();
        let edge = 14.0;
        let scale = (WIDTH - 2.0 * edge) / w as f32;
        let (width, height) = (WIDTH, h as f32 * scale + 2.0 * edge);
        if canvas.height() != height as u32 {
            canvas.set_width(width as u32);
            canvas.set_height(height as u32);
        }
        pen.clear_rect(0.0, 0.0, width as f64, height as f64);
        let place = |v: u16| (v as f32 * scale + edge) as f64;
        match zone {
            Zone::PerKey => {
                for s in session.board.visible(&layout) {
                    pen.set_fill_style_str(&on_screen(colours.get(s.led as usize).copied().unwrap_or_default()));
                    let size = |v: u8| (v as f32 * scale - 2.0) as f64;
                    pen.fill_rect(place(s.x) + 1.0, place(s.y) + 1.0, size(s.w), size(s.h));
                }
            }
            Zone::Underglow => {
                for ((x, y), c) in session.board.underglow.iter().zip(&colours) {
                    pen.set_fill_style_str(&on_screen(*c));
                    pen.begin_path();
                    let _ = pen.arc(place(*x as _), place(*y as _), 11.0, 0.0, std::f64::consts::TAU);
                    pen.fill();
                }
            }
        }
        let sum: u32 = colours.as_flattened().iter().map(|v| *v as u32).sum();
        sum as f32 / (colours.len().max(1) * 255) as f32
    }
}

fn wants_stillness() -> bool {
    window().match_media("(prefers-reduced-motion: reduce)").ok().flatten().is_some_and(|m| m.matches())
}

#[component]
pub fn EffectButton(#[prop(into)] zone: Signal<Zone>, effect: u8, name: String) -> impl IntoView {
    let app = use_app();
    let canvas = NodeRef::<Canvas>::new();
    let scene = StoredValue::new_local(None::<Scene>);
    let moving = Arc::new(AtomicBool::new(false));
    // Colours and layout change what it looks like, brightness does not.
    let look = Memo::new(move |_| {
        let l = app.lighting.get()[zone.get() as usize];
        (l.c1, l.c2, zone.get())
    });
    Effect::new(move |_| {
        let (_, _, zone) = look.get();
        let mut new = Scene::new(app);
        match effect {
            PAINTED => app.paint.track(),
            CUSTOM_EFFECT.. => app.fx.track(),
            _ => (),
        }
        if let Some(c) = canvas.get() {
            // Blinking effects have dark moments that would show nothing.
            let mut best = (new.draw(app, &c, zone, effect, 1.7), 0);
            for step in 1..STEPS {
                new.advance(app, STEP);
                let bright = new.draw(app, &c, zone, effect, STEP);
                if bright > best.0 * 1.5 {
                    best = (bright, step);
                }
            }
            new = Scene::new(app);
            (0..best.1).for_each(|_| new.advance(app, STEP));
            new.draw(app, &c, zone, effect, 1.7 + best.1 as f32 * STEP);
        }
        scene.set_value(Some(new));
    });
    let start = {
        let moving = moving.clone();
        move || {
            if !moving.swap(true, Ordering::Relaxed) && !wants_stillness() {
                next(app, canvas, scene, zone, effect, moving.clone());
            }
        }
    };
    let stop = {
        let moving = moving.clone();
        move |_| moving.store(false, Ordering::Relaxed)
    };
    on_cleanup(move || moving.store(false, Ordering::Relaxed));
    let chosen = move || app.lighting.get()[zone.get() as usize].effect == effect;
    view! {
        <button
            type="button"
            class="effect"
            aria-pressed=move || chosen().to_string()
            on:click=move |_| app.show_effect(zone.get_untracked(), effect)
            on:pointerenter=move |_| start()
            on:pointerleave=stop
        >
            <canvas node_ref=canvas aria-hidden="true"></canvas>
            <span>{name}</span>
        </button>
    }
}

fn next(
    app: App,
    canvas: NodeRef<Canvas>,
    scene: StoredValue<Option<Scene>, LocalStorage>,
    zone: Signal<Zone>,
    effect: u8,
    moving: Arc<AtomicBool>,
) {
    let last = crate::state::now();
    request_animation_frame(move || {
        if !moving.load(Ordering::Relaxed) {
            return;
        }
        let dt = ((crate::state::now() - last) / 1000.0).clamp(0.0, 0.05) as f32;
        scene.try_update_value(|s| {
            if let (Some(s), Some(c)) = (s, canvas.get_untracked()) {
                s.advance(app, dt);
                s.draw(app, &c, zone.get_untracked(), effect, dt);
            }
        });
        next(app, canvas, scene, zone, effect, moving);
    });
}
