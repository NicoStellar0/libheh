//! A colour of its own for every LED.

use crate::state::use_app;
use heh_protocol::*;
use leptos::prelude::*;

const COLOURS: [(&str, [u8; 3]); 9] = [
    ("Red", [255, 0, 0]),
    ("Orange", [255, 90, 0]),
    ("Yellow", [255, 200, 0]),
    ("Green", [0, 255, 40]),
    ("Cyan", [0, 220, 255]),
    ("Blue", [0, 40, 255]),
    ("Violet", [150, 0, 255]),
    ("White", [255, 255, 255]),
    ("Off", [0, 0, 0]),
];

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn from_hex(hex: &str) -> Option<[u8; 3]> {
    let [_, rgb @ ..] = u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()?.to_be_bytes();
    Some(rgb)
}

#[component]
pub fn Paint(zone: Signal<Zone>, colour: RwSignal<[u8; 3]>) -> impl IntoView {
    let app = use_app();
    // LEDs under keys that send one of these usages, all without `wanted`.
    let fill = move |wanted: Option<fn(u16) -> bool>| {
        let leds = untrack(|| match (zone.get(), wanted) {
            (Zone::Underglow, _) => (0..app.session().caps.underglow_leds).collect(),
            (Zone::PerKey, wanted) => {
                let base = app.profile.with(|p| p.keymap.first().cloned().unwrap_or_default());
                let sends = |k: u8| base.get(k as usize).copied().unwrap_or(0);
                let session = app.session();
                let layout = app.layout.get();
                let mut leds: Vec<u8> = session
                    .board
                    .visible(&layout)
                    .filter(|s| s.led != NONE && wanted.is_none_or(|w| w(sends(s.key))))
                    .map(|s| s.led)
                    .collect();
                leds.sort_unstable();
                leds.dedup();
                leds
            }
        });
        app.paint_leds(zone.get_untracked(), leds, colour.get_untracked());
    };
    let groups: [(&str, fn(u16) -> bool); 6] = [
        ("W A S D", |u| matches!(u, 0x1A | 0x04 | 0x16 | 0x07)),
        ("Letters", |u| matches!(u, 0x04..=0x1D)),
        ("Numbers", |u| matches!(u, 0x1E..=0x27)),
        ("F1 to F12", |u| matches!(u, 0x3A..=0x45)),
        ("Shift, Ctrl, Alt, Win", |u| matches!(u, 0xE0..=0xE7)),
        ("Arrows", |u| matches!(u, 0x4F..=0x52)),
    ];
    let lamps = move || {
        let session = app.session();
        let (w, h) = session.board.size();
        let lamp = |(i, (x, y)): (usize, &(u16, u16))| {
            let at = format!("left:{}%;top:{}%", *x as f32 / w as f32 * 100.0, *y as f32 / h as f32 * 100.0);
            let shown = move || app.paint.with(|p| p[1].get(i).copied().unwrap_or_default());
            view! {
                <button
                    type="button"
                    aria-label=format!("Light {}", i + 1)
                    style=move || format!("{at};--led:{}", hex(shown()))
                    on:click=move |_| app.paint_leds(Zone::Underglow, vec![i as u8], colour.get_untracked())
                ></button>
            }
        };
        let lamps = session.board.underglow.iter().enumerate().map(lamp).collect_view();
        view! { <div class="lamps" style=format!("aspect-ratio:{w}/{h}")>{lamps}</div> }
    };
    view! {
        <div class="two">
            <div>
                <h3>"Colour"</h3>
                <div class="codes">
                    {COLOURS
                        .into_iter()
                        .map(|(name, c)| {
                            view! {
                                <button
                                    type="button"
                                    class="swatch"
                                    style=format!("--led:{}", hex(c))
                                    aria-pressed=move || (colour.get() == c).to_string()
                                    on:click=move |_| colour.set(c)
                                >
                                    {name}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <div class="pair">
                    <label class="colour">
                        <input
                            type="color"
                            prop:value=move || hex(colour.get())
                            on:input=move |e| if let Some(c) = from_hex(&event_target_value(&e)) { colour.set(c) }
                        />
                        "Any other colour"
                    </label>
                </div>
                <p class="hint">"Brightness and the switch for the lights are under Effects."</p>
            </div>
            <div>
                <Show
                    when=move || zone.get() == Zone::PerKey
                    fallback=move || {
                        view! {
                            <h3>"Click a light to colour it"</h3>
                            {lamps}
                            <button type="button" on:click=move |_| fill(None)>"Colour all lights"</button>
                        }
                    }
                >
                    <h3>"Click or drag across the keys above, or colour several at once"</h3>
                    <div class="codes">
                        <button type="button" on:click=move |_| fill(None)>"All keys"</button>
                        {groups
                            .into_iter()
                            .map(|(name, w)| view! { <button type="button" on:click=move |_| fill(Some(w))>{name}</button> })
                            .collect_view()}
                    </div>
                </Show>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_picker() {
        for (_, c) in COLOURS {
            assert_eq!(from_hex(&hex(c)), Some(c));
        }
        assert_eq!(from_hex("red"), None);
    }
}
