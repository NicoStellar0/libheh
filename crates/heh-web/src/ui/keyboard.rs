//! The drawn keyboard, and the loop that paints light and travel onto it.

use crate::{
    keys,
    state::{now, use_app, App},
};
use heh_client::{Presses, Renderer};
use heh_protocol::*;
use leptos::prelude::*;
use std::{cell::RefCell, rc::Rc, sync::Arc};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

pub type KeyText = Arc<dyn Fn(u8) -> String + Send + Sync>;

/// Wrap a closure for the `legend`, `note` and `mark` properties.
pub fn key_text(f: impl Fn(u8) -> String + Send + Sync + 'static) -> KeyText {
    Arc::new(f)
}

/// Legend of a key on the layer being edited.
pub fn layer_legend(app: App, key: u8) -> String {
    let layer = app.layer.get() as usize;
    app.profile.with(|p| {
        let code = p.keymap.get(layer).and_then(|l| l.get(key as usize)).copied().unwrap_or(0);
        keys::name(code)
    })
}

/// Colour of a cap by what the key does, as on a two-tone set of keycaps.
fn cap_tone(code: u16) -> &'static str {
    match code {
        // Letters, digits, punctuation, space and F5 to F8.
        0x04..=0x27 | 0x2C..=0x38 | 0x3E..=0x41 | 0x64 => "",
        // Enter and Esc.
        0x28 | 0x29 => "mod accent",
        _ => "mod",
    }
}

/// Without `on_key`, touching a key of the simulated board presses it.
#[component]
pub fn Keyboard(
    #[prop(optional, into)] legend: Option<KeyText>,
    /// Second line on the cap.
    #[prop(optional, into)]
    note: Option<KeyText>,
    /// Extra CSS class.
    #[prop(optional, into)]
    mark: Option<KeyText>,
    #[prop(optional, into)] on_key: Option<Callback<u8>>,
    /// Called for keys the pointer is dragged across.
    #[prop(optional, into)]
    on_drag: Option<Callback<u8>>,
    /// Fill caps with their current travel.
    #[prop(optional)]
    gauge: bool,
    /// Show the LEDs. Pages about something else leave them out.
    #[prop(optional, into)]
    light: Signal<bool>,
) -> impl IntoView {
    let app = use_app();
    let legend = legend.unwrap_or_else(|| key_text(move |k| layer_legend(app, k)));

    let keys = move || {
        let session = app.session();
        let layout = app.layout.get();
        let (w, h) = session.board.size();
        let (w, h) = (w as f32, h as f32);
        session
            .board
            .visible(&layout)
            .copied()
            .map(|s| {
                let iso = s.flags & KeyShape::ISO_ENTER != 0;
                // The box of an ISO enter includes the notch on its upper left.
                let (x, kw) = if iso { (s.x as f32 - 4.0, s.w as f32 + 4.0) } else { (s.x as f32, s.w as f32) };
                let style = format!(
                    "left:{}%;top:{}%;width:{}%;height:{}%",
                    x / w * 100.0,
                    s.y as f32 / h * 100.0,
                    kw / w * 100.0,
                    s.h as f32 / h * 100.0
                );
                let k = s.key;
                let (legend, note, mark) = (legend.clone(), note.clone(), mark.clone());
                let text = Memo::new(move |_| legend(k));
                let note = note.map(|n| Memo::new(move |_| n(k)));
                let tone = Memo::new(move |_| {
                    app.profile
                        .with(|p| cap_tone(p.keymap.first().and_then(|l| l.get(k as usize)).copied().unwrap_or(0)))
                });
                let class = move || {
                    let extra = mark.as_ref().map(|m| m(k)).unwrap_or_default();
                    let iso = if iso { "iso" } else { "" };
                    let stepped = if s.flags & KeyShape::STEPPED != 0 { "stepped" } else { "" };
                    format!("key {} {iso} {stepped} {extra}", tone.get())
                };
                view! {
                    <button
                        type="button"
                        id=format!("key-{k}")
                        class=class
                        style=style
                        data-key=k
                        aria-label=move || format!("{} {}", text.get(), note.map(|n| n.get()).unwrap_or_default())
                        on:click=move |_| if let Some(f) = on_key { f.run(k) }
                        on:pointerdown=move |e| {
                            // Touch would otherwise capture the pointer and hide drags.
                            if let Some(t) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                let _ = t.release_pointer_capture(e.pointer_id());
                            }
                            if on_key.is_none() { app.sim_press(k, 1.0) }
                        }
                        on:pointerup=move |_| app.sim_press(k, 0.0)
                        on:pointerleave=move |e| {
                            if on_key.is_none() { app.sim_press(k, 0.0) }
                            // A drag begins on this key, which no enter event reports.
                            if e.buttons() & 1 != 0 {
                                if let Some(f) = on_drag { f.run(k) }
                            }
                        }
                        on:pointerenter=move |e| {
                            if e.buttons() & 1 != 0 {
                                if let Some(f) = on_drag { f.run(k) }
                            }
                        }
                    >
                        <span class="cap">
                            <span class="legend">{text}</span>
                            {note.map(|n| view! { <span class="note">{n}</span> })}
                        </span>
                    </button>
                }
            })
            .collect_view()
    };
    let glows = move || {
        let session = app.session();
        let (w, h) = session.board.size();
        let n = if light.get() { session.caps.underglow_leds as usize } else { 0 };
        session
            .board
            .underglow
            .iter()
            .take(n)
            .enumerate()
            .map(|(i, (x, y))| {
                let style = format!("left:{}%;top:{}%", *x as f32 / w as f32 * 100.0, *y as f32 / h as f32 * 100.0);
                view! { <i id=format!("glow-{i}") style=style></i> }
            })
            .collect_view()
    };
    let ratio = move || {
        let (w, h) = app.session().board.size();
        format!("aspect-ratio:{w}/{h}")
    };
    view! {
        <div class="board" class:lit=move || light.get() && app.session().caps.per_key_leds != 0 class:gauge=gauge>
            <div class="glows" aria-hidden="true">{glows}</div>
            <div class="plate">
                <div class="keys" style=ratio role="group" aria-label="Keyboard">{keys}</div>
            </div>
        </div>
    }
}

#[derive(Default)]
struct Painter {
    last: f64,
    presses: Presses,
    zones: [Renderer; 2],
}

/// A screen shows low LED duty cycles far darker than an eye sees them.
pub fn on_screen(c: [u8; 3]) -> String {
    let [r, g, b] = c.map(|v| ((v as f32 / 255.0).powf(0.6) * 255.0) as u8);
    format!("rgb({r} {g} {b})")
}

impl Painter {
    fn frame(&mut self, app: App) {
        let t = now();
        let dt = ((t - self.last) / 1000.0).clamp(0.0, 0.1) as f32;
        self.last = t;
        let Some(session) = app.session.get_untracked() else { return };
        let layout = app.layout.get_untracked();
        let analog = app.analog.get_untracked();
        let lighting = app.lighting.get_untracked();
        let preview = app.fx_preview.get_untracked();
        let board = &session.board;
        let travel: Vec<u16> = untrack(|| (0..analog.len()).map(|k| app.travel(k)).collect());
        self.presses.update(dt, &analog, |k| board.position(&layout, k));

        let document = document();
        let element = |id: String| document.get_element_by_id(&id).and_then(|e| e.dyn_into::<HtmlElement>().ok());
        let game = app.game_frame.get_untracked();

        for zone in session.zones() {
            let mut light = lighting[zone as usize];
            let mut code = Vec::new();
            if app.painting.get_untracked() == Some(zone) {
                (light.on, light.effect) = (true, PAINTED);
            }
            if let Some((z, c)) = &preview {
                if *z == zone {
                    (light.on, light.effect, code) = (true, 0xFF, c.clone());
                }
            } else if light.effect == PAINTED {
                code = app.paint.with_untracked(|p| p[zone as usize].as_flattened().to_vec());
            } else if light.effect >= CUSTOM_EFFECT {
                let slot = (light.effect - CUSTOM_EFFECT) as usize;
                code = app.fx.with_untracked(|f| f.get(slot).cloned().unwrap_or_default());
            }
            let full = |k: usize| travel.get(k).copied().unwrap_or(4000);
            let colours = self.zones[zone as usize].render(
                dt,
                zone,
                &light,
                &code,
                board,
                &layout,
                &analog,
                &full,
                &self.presses,
                u32::MAX,
            );
            match (zone, &game) {
                (Zone::PerKey, game) => {
                    let colours = game.as_ref().unwrap_or(&colours);
                    for s in board.visible(&layout) {
                        if let Some(e) = element(format!("key-{}", s.key)) {
                            let c = colours.get(s.led as usize).copied().unwrap_or_default();
                            let _ = e.style().set_property("--led", &on_screen(c));
                        }
                    }
                }
                (Zone::Underglow, _) => {
                    for (i, c) in colours.iter().enumerate() {
                        if let Some(e) = element(format!("glow-{i}")) {
                            let _ = e.style().set_property("--led", &on_screen(*c));
                        }
                    }
                }
            }
        }
        for s in board.visible(&layout) {
            let Some(a) = analog.get(s.key as usize) else { continue };
            if let Some(e) = element(format!("key-{}", s.key)) {
                let z = a.travel_um as f32 / travel[s.key as usize].max(1) as f32;
                let _ = e.style().set_property("--z", &format!("{z:.3}"));
                let _ = e.class_list().toggle_with_force("down", a.pressed);
            }
        }
    }
}

pub fn start_painting(app: App) {
    fn next(app: App, painter: Rc<RefCell<Painter>>) {
        request_animation_frame(move || {
            painter.borrow_mut().frame(app);
            next(app, painter);
        });
    }
    next(app, Default::default());
}
