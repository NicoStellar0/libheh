//! Keys that show a state of the keyboard or the computer.

use super::paint::{from_hex, hex};
use crate::{
    keys,
    state::use_app,
    ui::{keyboard::key_text, Keyboard, Toggle},
};
use heh_protocol::*;
use leptos::prelude::*;

/// In the order of the page.
const KINDS: [(IndicatorKind, &str, &str); 7] = [
    (IndicatorKind::CapsLock, "Caps Lock", ""),
    (IndicatorKind::NumLock, "Num Lock", ""),
    (IndicatorKind::ScrollLock, "Scroll Lock", ""),
    (IndicatorKind::WinLock, "Win keys locked", "Switched in the settings or with the key \"Win lock\"."),
    (IndicatorKind::Macro, "Macro running", "Most useful for macros that repeat."),
    (IndicatorKind::Compose, "Compose", "On systems with a compose key."),
    (IndicatorKind::Kana, "Kana", "While typing Japanese."),
];

#[component]
pub fn Indicators() -> impl IntoView {
    let app = use_app();
    let chosen = RwSignal::new(IndicatorKind::CapsLock);
    let get = move |kind: IndicatorKind| app.indicators.with(|i| i.get(kind as usize).copied()).unwrap_or_default();
    let layer = Signal::derive(move || get(IndicatorKind::Layer));

    // The board shows only what this page is about.
    Effect::new(move |_| {
        let session = app.session();
        let mut frame = vec![[0; 3]; session.caps.per_key_leds as usize];
        let mut light = |key: u8, colour: [u8; 3]| {
            for s in session.board.shapes.iter().filter(|s| s.key == key) {
                if let Some(led) = frame.get_mut(s.led as usize) {
                    *led = colour;
                }
            }
        };
        if chosen.get() == IndicatorKind::Layer {
            let (i, l) = (layer.get(), app.layer.get().max(1) as usize);
            let codes = app.profile.with(|p| p.keymap.get(l).cloned().unwrap_or_default());
            for (k, _) in codes.iter().enumerate().filter(|(_, c)| i.on && **c > keycode::TRANSPARENT) {
                light(k as u8, i.colour);
            }
        } else {
            // The first ones win, as on the keyboard.
            for (kind, ..) in KINDS.iter().rev() {
                let i = get(*kind);
                i.keys.iter().filter(|_| i.on).for_each(|k| light(*k, i.colour));
            }
        }
        app.game_frame.set(Some(frame));
    });
    on_cleanup(move || app.game_frame.set(None));

    let click = Callback::new(move |k: u8| {
        let kind = chosen.get_untracked();
        if kind == IndicatorKind::Layer {
            return;
        }
        let mut i = untrack(|| get(kind));
        if let Some(place) = i.keys.iter().position(|x| *x == k) {
            i.keys[place] = NONE;
        } else if let Some(place) = i.keys.iter().position(|x| *x == NONE) {
            (i.keys[place], i.on) = (k, true);
        } else {
            return app.fail(format!("At most {INDICATOR_KEYS} keys. Click one of them to take it off."));
        }
        app.set_indicator(kind, i);
    });
    let colour = move |kind: IndicatorKind, name: &'static str| {
        view! {
            <label class="colour">
                <input
                    type="color"
                    aria-label=format!("Colour for {name}")
                    prop:value=move || hex(get(kind).colour)
                    on:change=move |e| {
                        if let Some(colour) = from_hex(&event_target_value(&e)) {
                            app.set_indicator(kind, Indicator { colour, ..untrack(|| get(kind)) });
                        }
                    }
                />
            </label>
        }
    };
    let mounted = move |k: u8| app.layout.with(|l| app.session().board.visible(l).any(|s| s.key == k));
    let row = move |(kind, name, help): (IndicatorKind, &'static str, &'static str)| {
        let held = move || {
            let base = app.profile.with(|p| p.keymap.first().cloned().unwrap_or_default());
            let names: Vec<_> = get(kind)
                .keys
                .iter()
                .filter(|k| mounted(**k))
                .map(|k| match keys::name(base.get(*k as usize).copied().unwrap_or(0)) {
                    n if n.is_empty() => format!("Key {}", k + 1),
                    n => n,
                })
                .collect();
            if names.is_empty() {
                "No key".into()
            } else {
                names.join(", ")
            }
        };
        view! {
            <li class:chosen=move || chosen.get() == kind>
                <input
                    type="checkbox"
                    role="switch"
                    aria-label=name
                    prop:checked=move || get(kind).on
                    on:change=move |e| app.set_indicator(kind, Indicator { on: event_target_checked(&e), ..untrack(|| get(kind)) })
                />
                <button
                    type="button"
                    class="entry"
                    title=help
                    aria-pressed=move || (chosen.get() == kind).to_string()
                    on:click=move |_| chosen.set(kind)
                >
                    <b>{name}</b>
                    <span>{held}</span>
                </button>
                {colour(kind, name)}
            </li>
        }
    };
    let has_layers = move || app.session().caps.layers > 1;
    view! {
        <div class="no-glow"><Keyboard
            light=Signal::stored(true)
            on_key=click
            mark=key_text(move |k| {
                let on = chosen.get() != IndicatorKind::Layer && get(chosen.get()).keys.contains(&k);
                if on { "partner".into() } else { String::new() }
            })
        /></div>
        <section class="panel two">
            <div>
                <h2>"States"</h2>
                <p class="hint">
                    {move || {
                        KINDS
                            .iter()
                            .find(|k| k.0 == chosen.get())
                            .map(|(_, name, help)| {
                                format!("Click up to {INDICATOR_KEYS} keys on the board to light up for {name}. {help}")
                            })
                    }}
                </p>
                <ul class="indicators">{KINDS.iter().map(|k| row(*k)).collect_view()}</ul>
            </div>
            <Show when=has_layers>
                <div>
                    <h2>"Other layers"</h2>
                    <Toggle
                        label="Show what a layer offers"
                        help="While you hold a layer key, only the keys that do something there are lit."
                        on=Signal::derive(move || layer.get().on)
                        set=Callback::new(move |on| {
                            chosen.set(IndicatorKind::Layer);
                            app.set_indicator(IndicatorKind::Layer, Indicator { on, ..layer.get_untracked() });
                        })
                    />
                    <div class="tools">
                        {colour(IndicatorKind::Layer, "other layers")}
                        <button
                            type="button"
                            aria-pressed=move || (chosen.get() == IndicatorKind::Layer).to_string()
                            on:click=move |_| {
                                chosen.update(|c| {
                                    *c = if *c == IndicatorKind::Layer { IndicatorKind::CapsLock } else { IndicatorKind::Layer }
                                })
                            }
                        >
                            "Show it on the board"
                        </button>
                    </div>
                    <p class="hint">
                        "Indicators shine on top of every effect, and also when the lights are switched off."
                    </p>
                </div>
            </Show>
        </section>
    }
}
