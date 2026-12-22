//! Updates, and firmware for a keyboard without any.

use super::update::{beside, open, version, Choose, Firmware as File, Recovery, Update};
use crate::{
    config::FIRST_FLASH,
    link, probe,
    state::{use_app, LinkState},
    ui::Segmented,
};
use heh_flash::{Part, Step, FLASH};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

/// The boot loader is at the start of the flash, the firmware behind it.
const FIRMWARE: u32 = FLASH + 0x1_0000;

#[component]
pub fn Firmware() -> impl IntoView {
    let app = use_app();
    let demo = app.link.get_untracked() == LinkState::Demo;
    let known = app.session.with_untracked(|s| s.as_ref().is_some_and(|s| s.board.name == FIRST_FLASH));
    if app.in_recovery() {
        return view! { <section class="panel"><Recovery /></section> }.into_any();
    }
    let both = demo || known;
    let first = RwSignal::new(demo);
    let tab = move |name: &'static str, this: bool| {
        view! {
            <button type="button" role="tab" aria-selected=move || (first.get() == this).to_string() on:click=move |_| first.set(this)>
                {name}
            </button>
        }
    };
    view! {
        {both
            .then(|| {
                view! { <div class="tabs" role="tablist">{tab("Update", false)}{tab("New or broken keyboard", true)}</div> }
            })}
        <section class="panel">
            <Show when=move || first.get() && both fallback=|| view! { <Update /> }>
                <EasyWay />
                <details class="more">
                    <summary>"It is not in the list: flash it with a debug probe"</summary>
                    <FirstFlash />
                </details>
            </Show>
        </section>
    }
    .into_any()
}

/// The boot loader takes firmware over the normal cable.
#[component]
fn EasyWay() -> impl IntoView {
    let app = use_app();
    view! {
        <p>
            "No firmware, or one that does not work? The boot loader in the keyboard can still get a new one through the normal USB cable. Your settings and the calibration stay."
        </p>
        <p class="hint">"We have tried this with a simulated keyboard only, not with a real one yet."</p>
        <ol class="guide">
            <li>
                <h3>"Unplug the keyboard"</h3>
            </li>
            <li>
                <h3>"Hold Esc and plug it in again"</h3>
                <p>"Press Esc right down, plug the cable in, and let go after two seconds. The keyboard is now in recovery mode: it stays dark and types nothing."</p>
                <p class="hint">
                    "No switches yet? Press the button RESET on the back twice, quickly. A keyboard without firmware needs neither: it waits by itself."
                </p>
            </li>
            <li>
                <h3>"Choose it"</h3>
                <p>{format!("The list of the browser calls it \u{201c}{FIRST_FLASH} recovery\u{201d}. Then install the firmware with one click.")}</p>
                <div class="tools">
                    <button type="button" class="primary" disabled=link::hid().is_none() on:click=move |_| app.connect()>
                        "Choose the keyboard"
                    </button>
                </div>
                <Show when=|| link::hid().is_none()>
                    <p class="warning">"This browser has no WebHID. Use Chrome, Edge or another Chromium browser."</p>
                </Show>
            </li>
        </ol>
    }
}

/// Pins of the header, and of both kinds of probes where a wire goes.
const PINS: [(&str, &str, &str); 6] = [
    ("3V3", "", ""),
    ("SWDIO", "SD, yellow", "SWDIO"),
    ("GND", "GND, black", "GND"),
    ("SWCLK", "SC, orange", "SWCLK"),
    ("NRST", "", ""),
    ("SWO", "", ""),
];

#[component]
fn Wiring(#[prop(into)] st: Signal<bool>) -> impl IntoView {
    let pins = PINS
        .iter()
        .enumerate()
        .map(|(i, (name, pico, link))| {
            let y = 24 + i * 30;
            let (pico, link) = (*pico, *link);
            let used = !pico.is_empty();
            let end = move || if st.get() { link } else { pico };
            let colour = move || match (st.get(), i) {
                (false, 1) => "wire yellow",
                (false, 3) => "wire orange",
                (_, 2) => "wire black",
                _ => "wire",
            };
            view! {
                <g class:off=!used>
                    <text class="end" x="106" y=y>{*name}</text>
                    <text class="number" x="18" y=y>{i + 1}</text>
                    {if i == 0 {
                        view! { <rect class="pin" x="123" y=y - 7 width="14" height="14" /> }.into_any()
                    } else {
                        view! { <circle class="pin" cx="130" cy=y r="7" /> }.into_any()
                    }}
                    {used
                        .then(|| {
                            view! {
                                <path class=colour d=format!("M130 {y}H290") />
                                <circle class="pin" cx="290" cy=y r="4" />
                                <text x="312" y=y>{end}</text>
                            }
                        })}
                </g>
            }
        })
        .collect_view();
    view! {
        <figure class="wiring">
            <svg viewBox="0 0 420 200" role="img" aria-label="Pin 2 SWDIO, pin 3 GND and pin 4 SWCLK go to the pins of the same name on the probe">
                <rect class="part-box" x="112" y="6" width="36" height="186" rx="4" />
                <rect class="part-box" x="276" y="36" width="140" height="96" rx="6" />
                {pins}
            </svg>
            <figcaption class="hint">"Header J2 on the back of the board. Pin 1 has the square pad."</figcaption>
        </figure>
    }
}

fn label(step: Step) -> &'static str {
    match step {
        Step::Erase => "Erasing the controller",
        Step::Write => "Writing firmware",
        Step::Check => "Checking what was written",
    }
}

#[component]
fn FirstFlash() -> impl IntoView {
    let app = use_app();
    let st = RwSignal::new(false);
    // `None` while it loads.
    let loader = RwSignal::new(None::<Option<Vec<u8>>>);
    let firmware = RwSignal::new(None::<File>);
    let outcome = RwSignal::new(None::<Result<(), String>>);
    spawn_local(async move {
        let file = beside(&format!("{FIRST_FLASH}.heh")).await.and_then(|f| open(&f, FIRST_FLASH).ok());
        firmware.try_set(file);
        // A server may answer with a page instead. A boot loader starts with
        // the end of the RAM.
        let found = beside(&format!("{FIRST_FLASH}-loader.bin")).await;
        loader.try_set(Some(found.filter(|f| f.get(3) == Some(&0x20))));
    });
    let missing = move || loader.with(|l| *l == Some(None));
    let ready = move || loader.with(|l| matches!(l, Some(Some(_)))) && firmware.with(|f| f.is_some());
    let start = move |_| {
        let (Some(Some(loader)), Some((_, image))) = (loader.get_untracked(), firmware.get_untracked()) else { return };
        outcome.set(None);
        spawn_local(async move {
            let Some(device) = probe::choose().await else { return };
            let parts = [Part { at: FLASH, data: loader }, Part { at: FIRMWARE, data: image }];
            app.updating.set(Some(("Connecting to the controller", 0.0)));
            let result = probe::flash(device, &parts, |step, done| app.updating.set(Some((label(step), done)))).await;
            app.updating.set(None);
            outcome.try_set(Some(result));
        });
    };
    let which = move || {
        firmware.with(|f| f.as_ref().map(|(h, _)| format!("Version {} and the boot loader.", version(h.version))))
    };
    view! {
        <p>
            {format!("A {FIRST_FLASH} whose controller is completely empty has no boot loader either, and USB cannot reach it. Both go in through a debug probe, a small USB adapter. That is needed only once, and whoever makes the board should have done it.")}
        </p>
        <p class="hint">
            "We have tried this with simulated probes only, not with a real one yet."
        </p>
        <ol class="guide">
            <li>
                <h3>"Take a probe"</h3>
                <Segmented
                    label="Probe"
                    options=Signal::stored(vec![(0, "Raspberry Pi Debug Probe".to_string()), (1, "ST-Link".to_string())])
                    value=Signal::derive(move || st.get() as u8)
                    set=Callback::new(move |v| st.set(v == 1))
                />
                <p class="hint">
                    {move || {
                        if st.get() {
                            "V2, V2-1 or V3, also the part of a Nucleo board. A genuine ST-Link needs a fourth wire, from pin 1 to its voltage input (VCC, VAPP or T_VCC). Leave the 3.3 V output of a small USB stick unconnected."
                        } else {
                            "Use its socket D. A Raspberry Pi Pico with the debugprobe firmware works too, and so do other probes with CMSIS-DAP version 2."
                        }
                    }}
                </p>
            </li>
            <li>
                <h3>"Connect three wires"</h3>
                <p>"Unplug the keyboard first."</p>
                <Wiring st=st />
            </li>
            <li>
                <h3>"Plug in both USB cables"</h3>
                <p>"The keyboard gets its power from its own cable, not from the probe."</p>
            </li>
            <li>
                <h3>"Flash"</h3>
                <p>{which}</p>
                <Show when=missing>
                    <p class="warning">
                        "This copy of the page has no firmware next to it. "
                        <code>"firmware/pack.sh"</code>
                        " in the source code makes it."
                    </p>
                </Show>
                <Show when=|| !probe::supported()>
                    <p class="warning">"This browser has no WebUSB. Use Chrome, Edge or another Chromium browser."</p>
                </Show>
                <div class="tools">
                    <button type="button" class="primary" disabled=move || !ready() || !probe::supported() on:click=start>
                        "Choose the probe and flash"
                    </button>
                    <Choose
                        label="Use another file"
                        board=Signal::stored(FIRST_FLASH.to_string())
                        set=Callback::new(move |f| firmware.set(Some(f)))
                    />
                </div>
                <div role="status">
                    {move || {
                        outcome
                            .get()
                            .map(|o| match o {
                                Ok(()) => {
                                    view! {
                                        <p class="success">
                                            "Written and checked. Unplug both cables, take the wires off and plug the keyboard in again. Then choose Connect keyboard, and calibrate it."
                                        </p>
                                    }
                                        .into_any()
                                }
                                Err(e) => view! { <p class="warning">{e}</p> }.into_any(),
                            })
                    }}
                </div>
                <p class="hint">
                    "If it fails, nothing is lost: do it again. Settings are in another chip and stay."
                </p>
            </li>
        </ol>
    }
}
