use super::{actuation::mm3, settings::download};
use crate::{
    is_field, keys,
    state::{now, use_app},
    ui::{keyboard::layer_legend, Keyboard, Scope},
};
use leptos::{ev, prelude::*};
use std::fmt::Write;
use wasm_bindgen::JsCast;

const KEPT: usize = 60;
/// Nobody presses a key again this fast on purpose.
const BOUNCE_MS: f64 = 12.0;
const RECORD_MAX_MS: f64 = 60_000.0;

/// One keycode from going down to coming up, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub code: u16,
    pub at: f64,
    pub held: Option<f64>,
    /// Since the same code came up the last time.
    pub pause: Option<f64>,
}

/// Newest last.
pub fn note(list: &mut Vec<Press>, code: u16, at: f64, down: bool) {
    let last = list.iter_mut().rev().find(|p| p.code == code);
    match (down, last) {
        (true, Some(p)) if p.held.is_none() => {}
        (true, last) => {
            let pause = last.and_then(|p| Some(at - p.at - p.held?));
            list.push(Press { code, at, held: None, pause });
            if list.len() > KEPT {
                list.remove(0);
            }
        }
        (false, Some(p)) if p.held.is_none() => p.held = Some(at - p.at),
        (false, _) => {}
    }
}

#[component]
pub fn Tester() -> impl IntoView {
    let app = use_app();
    let focus = RwSignal::new(None::<u8>);
    app.presses.set(Vec::new());

    // With a real keyboard the browser is the judge of what arrives. The demo
    // reports by itself, see `App::poll`.
    let listen = move |e: &ev::KeyboardEvent, down: bool| {
        if e.repeat() || is_field(e.target()) {
            return;
        }
        // The page itself must stay usable by keyboard.
        let on_button = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlButtonElement>().ok()).is_some();
        let needed = match e.code().as_str() {
            "Tab" | "Escape" => true,
            "Enter" | "Space" => on_button,
            _ => e.ctrl_key() || e.meta_key(),
        };
        if !needed {
            e.prevent_default();
        }
        if !app.is_demo() {
            if let Some(code) = keys::usage_of(&e.code()) {
                app.presses.update(|p| note(p, code as u16, e.time_stamp(), down));
            }
        }
    };
    let down = window_event_listener(ev::keydown, move |e| listen(&e, true));
    let up = window_event_listener(ev::keyup, move |e| listen(&e, false));
    on_cleanup(move || {
        down.remove();
        up.remove();
    });

    Effect::new(move |_| {
        if let Some(k) = app.analog.with(|a| a.iter().position(|a| a.pressed)) {
            // Stay on the key that is being recorded.
            if focus.get_untracked() != Some(k as u8) && !app.recording.with_untracked(|r| r.is_some()) {
                focus.set(Some(k as u8));
            }
        }
    });

    // The recording: time, raw value, travel and state of one key.
    Effect::new(move |_| {
        let Some(a) = app.analog.with(|a| focus.get_untracked().and_then(|k| a.get(k as usize).copied())) else {
            return;
        };
        app.recording.update_untracked(|r| {
            let Some((start, csv)) = r else { return };
            let t = now() - *start;
            if t < RECORD_MAX_MS {
                let _ = writeln!(csv, "{t:.1},{},{},{}", a.raw, mm3(a.travel_um), a.pressed as u8);
            }
        });
    });
    on_cleanup(move || app.recording.set(None));
    let record = move |_| match app.recording.get_untracked() {
        None => app.recording.set(Some((now(), "ms,raw,travel_mm,pressed\n".into()))),
        Some((_, csv)) => {
            app.recording.set(None);
            let name = focus.get_untracked().map_or(0, |k| k + 1);
            if download(&format!("key-{name}.csv"), &csv).is_err() {
                app.fail("The browser refused to save the file.");
            }
        }
    };

    let rows = move || {
        app.presses
            .get()
            .into_iter()
            .rev()
            .take(12)
            .map(|p| {
                let bounce = p.pause.is_some_and(|ms| ms < BOUNCE_MS);
                view! {
                    <tr class:bounce=bounce>
                        <th scope="row">{keys::long_name(p.code)}</th>
                        <td>{p.held.map_or("Held".to_string(), |ms| format!("{ms:.0} ms"))}</td>
                        <td>{p.pause.filter(|ms| *ms < 5000.0).map(|ms| format!("{ms:.0} ms"))}</td>
                    </tr>
                }
            })
            .collect_view()
    };
    let bounced = move || app.presses.with(|p| p.iter().any(|p| p.pause.is_some_and(|ms| ms < BOUNCE_MS)));
    view! {
        <Keyboard gauge=true />
        <section class="panel two">
            <div>
                <h2>"What arrives at the computer"</h2>
                <p class="hint">
                    {move || {
                        if app.is_demo() {
                            "Taken from the simulated keyboard after layers, holds and macros."
                        } else {
                            "Taken from the browser. The system keeps some keys, such as Win, to itself."
                        }
                    }}
                </p>
                <Show
                    when=move || app.presses.with(|p| !p.is_empty())
                    fallback=|| view! { <p class="empty">"Press any key."</p> }
                >
                    <table class="presses">
                        <thead>
                            <tr>
                                <th scope="col">"Key"</th>
                                <th scope="col">"Held for"</th>
                                <th scope="col">"Pause before"</th>
                            </tr>
                        </thead>
                        <tbody>{rows}</tbody>
                    </table>
                    <button type="button" class="quiet" on:click=move |_| app.presses.set(Vec::new())>"Clear"</button>
                </Show>
                <Show when=bounced>
                    <p class="warning">
                        "A key came back within a few milliseconds. If you did not mean to, give it longer rapid trigger distances."
                    </p>
                </Show>
            </div>
            <div>
                <h2>
                    {move || focus.get().map_or("Press a key to look at it".to_string(), |k| format!("Key {}", layer_legend(app, k)))}
                </h2>
                <Scope key=focus />
                <button type="button" disabled=move || focus.get().is_none() on:click=record>
                    {move || if app.recording.with(|r| r.is_some()) { "Stop and save the file" } else { "Record this key" }}
                </button>
                <p class="hint">"Writes signal, travel and state into a table, up to one minute. Useful to attach to a bug report."</p>
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_are_measured() {
        let mut p = Vec::new();
        note(&mut p, 4, 100.0, true);
        note(&mut p, 5, 120.0, true);
        note(&mut p, 4, 130.0, true); // auto repeat
        note(&mut p, 4, 180.0, false);
        note(&mut p, 4, 185.0, true);
        note(&mut p, 9, 190.0, false); // was down before the page opened
        assert_eq!(
            p,
            [
                Press { code: 4, at: 100.0, held: Some(80.0), pause: None },
                Press { code: 5, at: 120.0, held: None, pause: None },
                Press { code: 4, at: 185.0, held: None, pause: Some(5.0) },
            ]
        );
        for i in 0..200 {
            note(&mut p, 6, 1000.0 + i as f64, i % 2 == 0);
        }
        assert_eq!(p.len(), KEPT);
    }
}
