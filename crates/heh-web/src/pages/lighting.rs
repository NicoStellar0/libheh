use super::{games::Games, paint::Paint};
use crate::{
    config::REPOSITORY,
    state::use_app,
    ui::{Keyboard, Range, Segmented, Toggle},
};
use heh_fx::{compile, BUILTIN, COMMUNITY};
use heh_protocol::*;
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Effects,
    Paint,
    Editor,
    Games,
}

#[component]
pub fn Lighting() -> impl IntoView {
    let app = use_app();
    let zones = Memo::new(move |_| app.session().zones());
    let wanted = RwSignal::new(Zone::PerKey);
    // Fall back to what the board has, for example when it only has underglow.
    let zone = Signal::derive(move || {
        let z = zones.get();
        if z.contains(&wanted.get()) {
            wanted.get()
        } else {
            z.first().copied().unwrap_or(Zone::PerKey)
        }
    });
    let tab = RwSignal::new(Tab::Effects);
    let games = move || app.has(Features::LED_STREAM) && app.session().caps.per_key_leds > 0;
    let colour = RwSignal::new([255, 90, 0]);
    let painting = Memo::new(move |_| (tab.get() == Tab::Paint).then(|| zone.get()));
    Effect::new(move |_| app.painting.set(painting.get()));
    on_cleanup(move || {
        app.fx_preview.set(None);
        app.painting.set(None);
    });
    let stroke = Callback::new(move |k: u8| {
        let led = untrack(|| app.session().board.visible(&app.layout.get()).find(|s| s.key == k).map(|s| s.led));
        app.paint_leds(Zone::PerKey, led.into_iter().collect(), colour.get_untracked());
    });
    let open = move |t: Tab| {
        app.fx_preview.set(None);
        tab.set(t);
    };
    let tab_button = move |t: Tab, name: &'static str| {
        view! {
            <button type="button" role="tab" aria-selected=move || (tab.get() == t).to_string() on:click=move |_| open(t)>
                {name}
            </button>
        }
    };
    view! {
        <Show when=move || { zones.get().len() > 1 && tab.get() != Tab::Games }>
            <div class="tools">
                <Segmented
                    label="Lights"
                    options=Signal::derive(|| vec![(0, "Per-key".to_string()), (1, "Underglow".to_string())])
                    value=Signal::derive(move || zone.get() as u8)
                    set=Callback::new(move |z| {
                        app.fx_preview.set(None);
                        wanted.set(Zone::from_u8(z).unwrap_or(Zone::PerKey));
                    })
                />
            </div>
        </Show>
        {move || match painting.get() {
            Some(Zone::PerKey) => view! { <Keyboard light=true on_key=stroke on_drag=stroke /> }.into_any(),
            _ => view! { <Keyboard light=true /> }.into_any(),
        }}
        <section class="panel">
            <div class="tabs" role="tablist">
                {tab_button(Tab::Effects, "Effects")}
                <Show when=move || app.has(Features::PAINT)>{tab_button(Tab::Paint, "Paint")}</Show>
                <Show when=move || app.has(Features::CUSTOM_FX)>{tab_button(Tab::Editor, "Write your own")}</Show>
                <Show when=games>{tab_button(Tab::Games, "Games")}</Show>
            </div>
            {move || match tab.get() {
                Tab::Effects => view! { <Effects zone /> }.into_any(),
                Tab::Paint => view! { <Paint zone colour /> }.into_any(),
                Tab::Editor => view! { <Editor zone /> }.into_any(),
                Tab::Games => view! { <Games /> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Effects(zone: Signal<Zone>) -> impl IntoView {
    let app = use_app();
    let light = move || app.lighting.get()[zone.get() as usize];
    let send = Callback::new(move |()| app.send_lighting(zone.get_untracked()));
    let choose = move |id: u8| app.show_effect(zone.get_untracked(), id);
    let button = move |id: u8, name: String| {
        view! {
            <button type="button" class="code" aria-pressed=move || (light().effect == id).to_string() on:click=move |_| choose(id)>
                {name}
            </button>
        }
    };
    let list = move |reactive: bool| {
        BUILTIN
            .iter()
            .enumerate()
            .take(app.session().caps.effects as usize)
            .filter(|(_, e)| e.reactive == reactive)
            .map(|(i, e)| button(i as u8, e.name.into()))
            .collect_view()
    };
    let own = move || {
        app.fx
            .get()
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.is_empty())
            .map(|(i, _)| button(CUSTOM_EFFECT + i as u8, format!("Own effect {}", i + 1)))
            .chain(app.has(Features::PAINT).then(|| button(PAINTED, "Painted".into())))
            .collect::<Vec<_>>()
    };
    let level = move |get: fn(&Lighting) -> u8| Signal::derive(move || (get(&light()) as f64 / 2.55).round());
    let to_byte = |v: f64| (v * 2.55).round() as u8;
    view! {
        <div class="two">
            <div>
                <h3>"Always moving"</h3>
                <div class="codes">{move || list(false)}</div>
                <Show when=move || zone.get() == Zone::PerKey>
                    <h3>"Reacts to your typing"</h3>
                    <div class="codes">{move || list(true)}</div>
                </Show>
                {move || {
                    let own = own();
                    (!own.is_empty()).then(|| view! { <h3>"Yours"</h3><div class="codes">{own}</div> })
                }}
            </div>
            <div>
                <Toggle
                    label="Lights on"
                    on=Signal::derive(move || light().on)
                    set=Callback::new(move |on| {
                        app.edit_lighting(zone.get_untracked(), |l| l.on = on);
                        send.run(());
                    })
                />
                <Range
                    label="Brightness"
                    value=level(|l| l.brightness)
                    max=Signal::derive(|| 100.0)
                    step=1.0
                    unit="%"
                    on_input=Callback::new(move |v| app.edit_lighting(zone.get_untracked(), |l| l.brightness = to_byte(v)))
                    on_change=send
                />
                <Range
                    label="Speed"
                    value=level(|l| l.speed)
                    max=Signal::derive(|| 100.0)
                    step=1.0
                    unit="%"
                    on_input=Callback::new(move |v| app.edit_lighting(zone.get_untracked(), |l| l.speed = to_byte(v)))
                    on_change=send
                />
                <div class="pair">
                    <Colour
                        label="First colour"
                        value=Signal::derive(move || light().c1)
                        set=Callback::new(move |c| {
                            app.edit_lighting(zone.get_untracked(), |l| l.c1 = c);
                            send.run(());
                        })
                    />
                    <Colour
                        label="Second colour"
                        value=Signal::derive(move || light().c2)
                        set=Callback::new(move |c| {
                            app.edit_lighting(zone.get_untracked(), |l| l.c2 = c);
                            send.run(());
                        })
                    />
                </div>
                <p class="hint">"Rainbow effects choose their own colours."</p>
            </div>
        </div>
    }
}

fn to_hex(c: Hsv) -> String {
    let rgb = heh_fx::hsv(c.h as f32 / 256.0, c.s as f32 / 255.0, c.v as f32 / 255.0);
    let [r, g, b] = rgb.map(|v| (v * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn from_hex(hex: &str) -> Option<Hsv> {
    let n = u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes().map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    Some(Hsv {
        h: ((h / 6.0 * 256.0).round() as u32 % 256) as u8,
        s: if max == 0.0 { 0 } else { (d / max * 255.0).round() as u8 },
        v: (max * 255.0).round() as u8,
    })
}

#[component]
fn Colour(#[prop(into)] label: String, #[prop(into)] value: Signal<Hsv>, set: Callback<Hsv>) -> impl IntoView {
    view! {
        <label class="colour">
            <input
                type="color"
                prop:value=move || to_hex(value.get())
                on:change=move |e| if let Some(c) = from_hex(&event_target_value(&e)) { set.run(c) }
            />
            {label}
        </label>
    }
}

const STORE: &str = "heh-effect-source";
const STARTER: &str = "# Runs once per LED, many times a second.\n# The last line is the colour.\nlet ring = wave(dist(x, y, cx, cy) * 3 - t * 0.5);\nmix(c2, c1, ring) * (0.3 + 0.7 * ring) + rgb(1, 1, 1) * press";

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

#[component]
fn Editor(zone: Signal<Zone>) -> impl IntoView {
    let app = use_app();
    let saved = storage().and_then(|s| s.get_item(STORE).ok().flatten());
    let source = RwSignal::new(saved.unwrap_or_else(|| STARTER.into()));
    let result = Memo::new(move |_| {
        let code = source.with(|s| compile(s))?;
        let max = app.session().caps.fx_max_len as usize;
        if code.len() > max {
            return Err(heh_fx::CompileError {
                line: 1,
                column: 1,
                message: format!("the effect needs {} bytes, this keyboard takes {max}", code.len()),
            });
        }
        Ok(code)
    });
    Effect::new(move |_| {
        source.with(|s| storage().map(|st| st.set_item(STORE, s)));
        if let Ok(code) = result.get() {
            app.fx_preview.set(Some((zone.get(), code)));
        }
    });
    let slots = move || {
        (0..app.session().caps.fx_slots)
            .map(|i| {
                view! {
                    <button
                        type="button"
                        disabled=move || result.get().is_err()
                        on:click=move |_| if let Ok(code) = result.get_untracked() { app.upload_fx(zone.get_untracked(), i, code) }
                    >
                        {format!("Store as effect {}", i + 1)}
                    </button>
                }
            })
            .collect_view()
    };
    view! {
        <div class="two">
            <div>
                <textarea
                    class="source"
                    spellcheck="false"
                    rows="14"
                    aria-label="Effect source"
                    aria-invalid=move || result.get().is_err().to_string()
                    prop:value=source
                    on:input=move |e| source.set(event_target_value(&e))
                ></textarea>
                {move || match result.get() {
                    Ok(code) => {
                        view! { <p class="hint">{format!("Showing on the board above. {} of {} bytes.", code.len(), app.session().caps.fx_max_len)}</p> }
                            .into_any()
                    }
                    Err(e) => view! { <p class="warning" role="alert">{e.to_string()}</p> }.into_any(),
                }}
                <div class="tools">{slots}</div>
            </div>
            <div>
                <h3>"Start from another effect"</h3>
                <select
                    aria-label="Start from another effect"
                    on:change=move |e| {
                        let i: usize = event_target_value(&e).parse().unwrap_or(usize::MAX);
                        if let Some(e) = COMMUNITY.iter().chain(BUILTIN).nth(i) {
                            source.set(e.source.into());
                        }
                    }
                >
                    <option value="">"Choose one"</option>
                    <optgroup label="From the community">
                        {COMMUNITY.iter().enumerate().map(|(i, e)| view! { <option value=i>{e.name}</option> }).collect_view()}
                    </optgroup>
                    <optgroup label="Built in">
                        {BUILTIN
                            .iter()
                            .enumerate()
                            .map(|(i, e)| view! { <option value=i + COMMUNITY.len()>{e.name}</option> })
                            .collect_view()}
                    </optgroup>
                </select>
                <h3>"What you can use"</h3>
                <dl class="reference">
                    <dt>"x  y  cx  cy"</dt><dd>"Position of the LED and centre of the board. The board is 1 wide."</dd>
                    <dt>"t"</dt><dd>"Seconds, following the speed setting."</dd>
                    <dt>"press  age  heat"</dt><dd>"How far the key is down, seconds since its last press, recent use."</dd>
                    <dt>"c1  c2  hsv()  rgb()"</dt><dd>"Colours. All values go from 0 to 1."</dd>
                    <dt>"ripple(speed, width)  near(radius, seconds)"</dt><dd>"Brightness around recent key presses."</dd>
                    <dt>"wave  tri  noise  hash  mix  smoothstep"</dt><dd>"Shapes and randomness."</dd>
                </dl>
                <p>
                    <a href=format!("{REPOSITORY}/blob/HEAD/webdriver/docs/EFFECTS.md") target="_blank" rel="noopener">
                        "Full language guide, and how to publish your effect"
                    </a>
                </p>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_picker() {
        for hex in ["#ff0000", "#00ff00", "#0000ff", "#ffffff", "#000000", "#ffff00"] {
            let back = to_hex(from_hex(hex).unwrap());
            // The keyboard stores 256 hues, so a channel may be off by a step.
            let channels = |h: &str| [1, 3, 5].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap());
            for (a, b) in channels(&back).into_iter().zip(channels(hex)) {
                assert!(a.abs_diff(b) <= 3, "{hex} became {back}");
            }
        }
        for h in 0..=255 {
            let c = Hsv { h, s: 255, v: 255 };
            let back = from_hex(&to_hex(c)).unwrap();
            assert!(back.h.abs_diff(h) <= 1 && back.s == 255, "{c:?} {back:?}");
        }
        assert_eq!(from_hex("red"), None);
    }
}
