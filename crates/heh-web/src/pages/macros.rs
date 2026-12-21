use crate::{
    is_field, keys,
    state::{now, use_app},
    ui::{CodeSelect, Segmented},
};
use heh_protocol::{keycode, MacroStep, MACRO_STEPS};
use leptos::{ev, prelude::*};

#[component]
pub fn Macros() -> impl IntoView {
    let app = use_app();
    let which = RwSignal::new(0u8);
    let recording = RwSignal::new(None::<Vec<MacroStep>>);
    let last = StoredValue::new(0.0);

    let steps = Memo::new(move |_| {
        if let Some(r) = recording.get() {
            return r;
        }
        app.profile.with(|p| {
            let all = p.macros.get(which.get() as usize);
            all.map(|m| m.iter().copied().take_while(|s| *s != MacroStep::End).collect()).unwrap_or_default()
        })
    });
    let store = move |s: Vec<MacroStep>| app.set_macro(which.get_untracked(), s);
    let edit = move |f: &dyn Fn(&mut Vec<MacroStep>)| {
        let mut s = steps.get_untracked();
        f(&mut s);
        store(s);
    };
    let record = move |e: &ev::KeyboardEvent, make: fn(u16) -> MacroStep| {
        if recording.with_untracked(|r| r.is_none()) || e.repeat() || is_field(e.target()) {
            return;
        }
        let Some(usage) = keys::usage_of(&e.code()) else { return };
        e.prevent_default();
        let t = now();
        recording.update(|r| {
            let Some(r) = r else { return };
            let waited = (t - last.get_value()) as u16;
            if !r.is_empty() && waited > 0 && r.len() < MACRO_STEPS {
                r.push(MacroStep::DelayMs(waited));
            }
            if r.len() < MACRO_STEPS {
                r.push(make(usage as u16));
            }
        });
        last.set_value(t);
    };
    let down = window_event_listener(ev::keydown, move |e| record(&e, MacroStep::Press));
    let up = window_event_listener(ev::keyup, move |e| record(&e, MacroStep::Release));
    on_cleanup(move || {
        down.remove();
        up.remove();
    });
    let toggle_recording = move |e: ev::MouseEvent| {
        match recording.get_untracked() {
            None => recording.set(Some(Vec::new())),
            Some(mut s) => {
                close_open_keys(&mut s);
                recording.set(None);
                store(s);
            }
        }
        use wasm_bindgen::JsCast;
        if let Some(b) = e.current_target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = b.blur();
        }
    };
    let used = move |n: u8| app.profile.with(|p| p.macros.get(n as usize).is_some_and(|m| m[0] != MacroStep::End));
    let options = move || {
        (0..app.session().caps.macros)
            .map(|n| (n, if used(n) { format!("{} ●", n + 1) } else { format!("{}", n + 1) }))
            .collect::<Vec<_>>()
    };
    let count = Memo::new(move |_| steps.with(|s| s.len()));
    let rows = move || {
        (0..count.get())
            .map(|i| {
                let step = move || steps.with(|s| s.get(i).copied().unwrap_or(MacroStep::End));
                let kind = move || match step() {
                    MacroStep::Tap(_) | MacroStep::End => 0u8,
                    MacroStep::Press(_) => 1,
                    MacroStep::Release(_) => 2,
                    MacroStep::DelayMs(_) => 3,
                };
                let value = move || match step() {
                    MacroStep::Tap(v) | MacroStep::Press(v) | MacroStep::Release(v) | MacroStep::DelayMs(v) => v,
                    MacroStep::End => 0,
                };
                let build = |kind: u8, v: u16| match kind {
                    0 => MacroStep::Tap(v),
                    1 => MacroStep::Press(v),
                    2 => MacroStep::Release(v),
                    _ => MacroStep::DelayMs(v),
                };
                let delay = Memo::new(move |_| kind() == 3);
                view! {
                    <li>
                        <select
                            aria-label="Action"
                            on:change=move |e| {
                                let k: u8 = event_target_value(&e).parse().unwrap_or(0);
                                let was_delay = delay.get_untracked();
                                let v = if (k == 3) == was_delay { untrack(value) } else if k == 3 { 50 } else { 4 };
                                edit(&|s| s[i] = build(k, v));
                            }
                        >
                            {["Tap", "Press", "Release", "Wait"]
                                .into_iter()
                                .enumerate()
                                .map(|(k, name)| view! { <option value=k selected=move || kind() == k as u8>{name}</option> })
                                .collect_view()}
                        </select>
                        {move || {
                            if delay.get() {
                                view! {
                                    <label class="ms">
                                        <input
                                            type="number"
                                            min="1"
                                            max="60000"
                                            aria-label="Milliseconds"
                                            prop:value=move || value().to_string()
                                            on:change=move |e| {
                                                if let Ok(v) = event_target_value(&e).parse::<u16>() {
                                                    edit(&|s| s[i] = MacroStep::DelayMs(v.max(1)));
                                                }
                                            }
                                        />
                                        "ms"
                                    </label>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <CodeSelect
                                        label="Key"
                                        value=Signal::derive(value)
                                        set=Callback::new(move |c| edit(&|s| s[i] = build(untrack(kind), c)))
                                    />
                                }
                                    .into_any()
                            }
                        }}
                        <button type="button" class="quiet" on:click=move |_| edit(&|s| { s.remove(i); })>"Remove"</button>
                    </li>
                }
            })
            .collect_view()
    };
    view! {
        <section class="panel">
            <div class="tools">
                <Segmented
                    label="Macro"
                    options=Signal::derive(options)
                    value=which
                    set=Callback::new(move |n| {
                        recording.set(None);
                        which.set(n);
                    })
                />
            </div>
            <div class="tools">
                <h2>{move || format!("Macro {}", which.get() + 1)}</h2>
                <button type="button" aria-pressed=move || recording.get().is_some().to_string() on:click=toggle_recording>
                    {move || if recording.get().is_some() { "Stop recording" } else { "Record" }}
                </button>
                <button
                    type="button"
                    disabled=move || { count.get() >= MACRO_STEPS || recording.get().is_some() }
                    on:click=move |_| edit(&|s| s.push(MacroStep::Tap(0x04)))
                >
                    "Add step"
                </button>
                <p class="hint">
                    {move || if recording.get().is_some() { "Type now. Pauses are recorded too.".to_string() } else { format!("{} of {MACRO_STEPS} steps", count.get()) }}
                </p>
            </div>
            <ol class="steps" inert=move || recording.get().is_some()>{rows}</ol>
            <p class="hint">
                {move || format!("To use it, assign \"{}\" to a key on the Keys page.", keys::name(keycode::macro_key(which.get())))}
            </p>
        </section>
    }
}

/// Release whatever is still held at the end, dropping steps if there is no
/// room, so that a recording can never leave a key stuck down.
fn close_open_keys(steps: &mut Vec<MacroStep>) {
    loop {
        let mut held: Vec<u16> = Vec::new();
        for s in steps.iter() {
            match s {
                MacroStep::Press(c) if !held.contains(c) => held.push(*c),
                MacroStep::Release(c) => held.retain(|h| h != c),
                _ => {}
            }
        }
        if steps.len() + held.len() <= MACRO_STEPS {
            steps.extend(held.into_iter().map(MacroStep::Release));
            return;
        }
        steps.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recordings_never_leave_keys_down() {
        let mut s = vec![MacroStep::Press(4), MacroStep::Release(4), MacroStep::Press(5)];
        close_open_keys(&mut s);
        assert_eq!(s.last(), Some(&MacroStep::Release(5)));
        assert_eq!(s.len(), 4);

        let mut full: Vec<MacroStep> = (0..MACRO_STEPS as u16).map(MacroStep::Press).collect();
        close_open_keys(&mut full);
        assert_eq!(full.len(), MACRO_STEPS);
        assert_eq!(full.iter().filter(|s| matches!(s, MacroStep::Release(_))).count(), MACRO_STEPS / 2);
    }
}
