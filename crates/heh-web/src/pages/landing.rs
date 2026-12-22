use crate::{
    config::REPOSITORY,
    link,
    pages::{stick_table, PadView},
    state::{use_app, LinkState, Page},
    switches,
    ui::{Keyboard, Scope, Toggle},
    Mark,
};
use heh_fx::BUILTIN;
use heh_protocol::{PadInput, PadOptions};
use leptos::prelude::*;

#[component]
pub fn Landing() -> impl IntoView {
    let app = use_app();
    let supported = link::hid().is_some();
    let demo = move || app.start_demo(Page::Keys);
    let light = RwSignal::new(false);
    let focus = RwSignal::new(None::<u8>);
    Effect::new(move |_| {
        if let Some(k) = app.analog.with(|a| a.iter().position(|a| a.travel_um > 200)) {
            if focus.get_untracked() != Some(k as u8) {
                focus.set(Some(k as u8));
            }
        }
    });
    // Something to look at before the first key press.
    Effect::new(move |_| {
        if focus.get_untracked().is_none() && !app.analog.with(|a| a.is_empty()) {
            focus.set(Some(16));
        }
    });
    let stick = Signal::derive(move || {
        app.profile.with(|p| p.keymap.first().map(|base| stick_table(base)).unwrap_or_default())
    });
    let docs = |file: &str| format!("{REPOSITORY}/blob/HEAD/webdriver/docs/{file}");
    view! {
        <div class="landing">
            <header>
                <span class="name"><Mark />"HEH web driver"</span>
                <div class="links-row">
                    <a href=docs("FIRMWARE.md") target="_blank" rel="noopener">"For firmware"</a>
                    <a href=REPOSITORY target="_blank" rel="noopener">"Source code"</a>
                </div>
            </header>
            <section class="hero">
                <h1>"Set up your Hall\u{2011}effect keyboard in the browser"</h1>
                <div>
                    <p>"Every key measured in thousandths of a millimetre. No installation, no account."</p>
                    <div class="tools">
                        <button
                            type="button"
                            class="primary"
                            disabled=move || !supported || app.link.get() == LinkState::Connecting
                            on:click=move |_| app.connect()
                        >
                            {move || if app.link.get() == LinkState::Connecting { "Connecting" } else { "Connect keyboard" }}
                        </button>
                        <button type="button" on:click=move |_| demo()>"Open the demo"</button>
                    </div>
                    <Show when=move || !supported>
                        <p class="hint">"Connecting needs WebHID: use Chrome, Edge or another Chromium browser. The demo works everywhere."</p>
                    </Show>
                </div>
            </section>
            <section class="sample">
                <Keyboard light=light />
                <div class="tools">
                    <p class="hint">"Type something. This keyboard is simulated down to its magnets, and it listens to yours."</p>
                    <Toggle label="Lights" on=light set=Callback::new(move |on| light.set(on)) />
                </div>
            </section>
            <section class="depth">
                <div>
                    <h2>"Depth you can trust"</h2>
                    <p>
                        "A magnet's pull rises steeply near the bottom, so a raw reading says little about distance. The driver knows the curve of your switch and measures every key at rest and at the bottom."
                    </p>
                    <p>"It also tells you how much your sensors really resolve, instead of just offering finer sliders. Hold a key to see its travel."</p>
                </div>
                <Scope key=focus />
            </section>
            <section class="depth">
                <PadView table=stick options=PadOptions::default() chosen=PadInput::None />
                <div>
                    <h2>"Walk slowly, with W A S D"</h2>
                    <p>
                        "A keyboard that knows depth can be a game controller too. Every key can be a direction, a trigger or a button, with a curve from its travel to the stick."
                    </p>
                    <p>"Try it with W A S D on the keyboard above. It works in games made for an Xbox controller, while the other keys go on typing."</p>
                </div>
            </section>
            <section class="offers">
                <h2>"What you can set"</h2>
                <dl>
                    <div><dt>"Actuation"</dt><dd>"A depth for every key, rapid trigger with separate press and release distances, and continuous mode."</dd></div>
                    <div><dt>"Opposing keys"</dt><dd>"Snap Tap, Rappy Snappy and four more ways to resolve A and D held together, and the same for groups of up to six keys."</dd></div>
                    <div><dt>"One key, several jobs"</dt><dd>"Dynamic keystrokes with four stages, tap or hold, toggles, a key on release, and recorded macros that can repeat."</dd></div>
                    <div><dt>"Ready-made"</dt><dd>"Presets for strafing, crouching, arrows and F keys. Each shows on a timeline what the computer will see."</dd></div>
                    <div><dt>"Layers"</dt><dd>"Remap everything on every layer, by clicking or by typing the new key. Media, mouse and shortcuts of your own included."</dd></div>
                    <div><dt>"Calibration"</dt><dd>{format!("One press of every key, and the curves of {} switches. If yours is missing, ask for it from the page.", switches::all().len())}</dd></div>
                    <div><dt>"Proof"</dt><dd>"A test page that shows what arrives at the computer, and a check of how much neighbouring magnets disturb each other."</dd></div>
                    <div><dt>"Light"</dt><dd>{format!("{} effects for per-key LEDs and underglow, colours painted key by key, a small language to write your own, plus Snake and Minesweeper on the keys.", BUILTIN.len())}</dd></div>
                    <div><dt>"Indicators"</dt><dd>"Keys that light up for Caps Lock, a locked Win key or a running macro, and those of a layer while you hold its key."</dd></div>
                    <div><dt>"Sharing"</dt><dd>"Named profiles, and a link that carries all settings of one. Nothing is uploaded: the link itself holds them."</dd></div>
                    <div><dt>"Speed"</dt><dd>"1, 2, 4 or 8 kHz polling and n-key rollover, as far as the chip in it allows."</dd></div>
                    <div><dt>"Layouts"</dt><dd>"ANSI, ISO, split keys and spacebars, with or without Win keys, read from the keyboard itself."</dd></div>
                </dl>
            </section>
            <section class="makers">
                <div>
                    <h2>"For your own keyboard"</h2>
                    <p>
                        "The driver has no list of supported boards. A keyboard describes itself over USB: its shape, layouts, LEDs and abilities. The page then shows what is there and nothing else."
                    </p>
                    <p>
                        "The firmware side is a small Rust library without operating system or allocation, so it fits STM32, AT32, RP2040, RP2350 and similar controllers. You supply the drivers for its converter, flash and USB."
                    </p>
                </div>
                <ul class="links">
                    <li><a href=docs("FIRMWARE.md") target="_blank" rel="noopener">"Add it to your firmware"</a></li>
                    <li><a href=docs("PROTOCOL.md") target="_blank" rel="noopener">"Read the protocol"</a></li>
                    <li><a href=docs("EFFECTS.md") target="_blank" rel="noopener">"Write a light effect"</a></li>
                    <li>
                        <a href=format!("{REPOSITORY}/blob/HEAD/webdriver/CONTRIBUTING.md") target="_blank" rel="noopener">
                            {format!("Add a switch to the {} listed so far", switches::all().len())}
                        </a>
                    </li>
                </ul>
            </section>
            <footer>"Open source under the MIT or Apache 2.0 licence. Your settings stay in your keyboard."</footer>
        </div>
    }
}
