use crate::{
    state::use_app,
    ui::{
        keyboard::key_text,
        mm,
        picture::{Choice, TriggerPicture},
        Keyboard, Range, Scope,
    },
};
use heh_core::resolution_um;
use heh_protocol::{Actuation as Act, Features};
use leptos::prelude::*;

const GAMING: [u16; 4] = [0x1A, 0x04, 0x16, 0x07];

#[component]
pub fn Actuation() -> impl IntoView {
    let app = use_app();
    let toggle = Callback::new(move |k: u8| {
        app.selection.update(|s| match s.binary_search(&k) {
            Ok(i) => {
                s.remove(i);
            }
            Err(i) => s.insert(i, k),
        })
    });
    let add = Callback::new(move |k: u8| {
        app.selection.update(|s| {
            if let Err(i) = s.binary_search(&k) {
                s.insert(i, k);
            }
        })
    });
    let visible = move || -> Vec<u8> {
        let mut v: Vec<u8> = app.session().board.visible(&app.layout.get()).map(|s| s.key).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let select_codes = move |codes: &[u16]| {
        let base = app.profile.with(|p| p.keymap.first().cloned().unwrap_or_default());
        app.selection.set(visible().into_iter().filter(|k| codes.contains(&base[*k as usize])).collect());
    };
    let first = Signal::derive(move || app.selection.with(|s| s.first().copied()));
    let act = Memo::new(move |_| {
        let k = first.get()? as usize;
        app.profile.with(|p| p.actuation.get(k).copied())
    });
    let mixed = move || {
        app.selection
            .with(|s| app.profile.with(|p| s.iter().any(|k| p.actuation.get(*k as usize).copied() != act.get())))
    };
    // The bottom of the shortest switch among the chosen keys.
    let max = Signal::derive(move || {
        let shortest = app.selection.with(|s| s.iter().map(|k| app.travel(*k as usize)).min());
        shortest.unwrap_or_else(|| app.max_travel()) as f64 / 1000.0
    });
    let field = move |get: fn(&Act) -> u16| Signal::derive(move || act.get().map_or(0.0, |a| get(&a) as f64 / 1000.0));
    let um = |v: f64| (v * 1000.0).round() as u16;
    let send = Callback::new(move |()| app.send_actuation());

    // Sensor noise at the chosen depth, for the noisiest selected key.
    let precision = move || {
        let at = act.get()?.point_um;
        app.selection.with(|s| {
            s.iter()
                .filter_map(|k| {
                    let c = app.calibration.with(|c| c.get(*k as usize).copied())?;
                    app.curves.with(|v| v.get(c.curve as usize).map(|v| resolution_um(v, c.span(), c.noise_x10, at)))
                })
                .max()
        })
    };
    let too_fine = move || {
        let a = act.get()?;
        let floor = precision()?.saturating_mul(4);
        (a.rapid_trigger && a.press_um.min(a.release_um) < floor).then_some(floor)
    };
    let way = move |name, help, rapid: bool, continuous: bool| {
        let chosen = move || {
            act.get().is_some_and(|a| (a.rapid_trigger, a.rapid_trigger && a.continuous) == (rapid, continuous))
        };
        let choose = Callback::new(move |()| {
            app.edit_actuation(|a| (a.rapid_trigger, a.continuous) = (rapid, continuous));
            app.send_actuation();
        });
        view! {
            <Choice name help chosen=Signal::derive(chosen) choose><TriggerPicture rapid continuous /></Choice>
        }
    };
    let rapid = move || act.get().is_some_and(|a| a.rapid_trigger);
    view! {
        <div class="tools">
            <button type="button" on:click=move |_| app.selection.set(visible())>"Select all"</button>
            <button type="button" on:click=move |_| select_codes(&GAMING)>"W A S D"</button>
            <button type="button" on:click=move |_| select_codes(&(0x04..=0x1D).collect::<Vec<_>>())>"Letters"</button>
            <button
                type="button"
                class="quiet"
                disabled=move || app.selection.with(|s| s.is_empty())
                on:click=move |_| app.selection.set(Vec::new())
            >
                "Clear"
            </button>
            <p class="hint">"Click keys, or drag across them."</p>
        </div>
        <Keyboard
            gauge=true
            note=key_text(move |k| {
                app.profile
                    .with(|p| {
                        p.actuation
                            .get(k as usize)
                            .map(|a| if a.rapid_trigger { format!("{} RT", mm(a.point_um)) } else { mm(a.point_um) })
                            .unwrap_or_default()
                    })
            })
            mark=key_text(move |k| {
                if app.selection.with(|s| s.binary_search(&k).is_ok()) { "picked".into() } else { String::new() }
            })
            on_key=toggle
            on_drag=add
        />
        <Show
            when=move || act.get().is_some()
            fallback=|| view! { <p class="empty">"Select one or more keys above to set how deep they trigger."</p> }
        >
            <section class="panel two">
                <div>
                    <h2>
                        {move || {
                            let n = app.selection.with(|s| s.len());
                            if n == 1 { "1 key".to_string() } else { format!("{n} keys") }
                        }}
                    </h2>
                    <Show when=mixed>
                        <p class="hint">"These keys differ. Moving a control sets all of them."</p>
                    </Show>
                    <Range
                        label="Actuation point"
                        value=field(|a| a.point_um)
                        min=0.1
                        max=max
                        step=0.01
                        digits=2
                        unit="mm"
                        on_input=Callback::new(move |v| app.edit_actuation(|a| a.point_um = um(v)))
                        on_change=send
                    />
                    <Show when=move || app.has(Features::RAPID_TRIGGER)>
                        <h3>"When it counts"</h3>
                        <div class="presets triple" role="radiogroup" aria-label="When it counts">
                            {way("Fixed point", "Down past the point, and up past it again.", false, false)}
                            {way("Rapid trigger", "Below the point, every change of direction counts.", true, false)}
                            <Show when=move || app.has(Features::CONTINUOUS_RT)>
                                {way("Continuous", "The same up to the top, once the point was reached.", true, true)}
                            </Show>
                        </div>
                        <Range
                            label="Press after moving down"
                            value=field(|a| a.press_um)
                            min=0.01
                            max=Signal::derive(|| 2.0)
                            step=0.01
                            digits=2
                            unit="mm"
                            disabled=Signal::derive(move || !rapid())
                            on_input=Callback::new(move |v| app.edit_actuation(|a| a.press_um = um(v)))
                            on_change=send
                        />
                        <Range
                            label="Release after moving up"
                            value=field(|a| a.release_um)
                            min=0.01
                            max=Signal::derive(|| 2.0)
                            step=0.01
                            digits=2
                            unit="mm"
                            disabled=Signal::derive(move || !rapid())
                            on_input=Callback::new(move |v| app.edit_actuation(|a| a.release_um = um(v)))
                            on_change=send
                        />
                    </Show>
                </div>
                <div>
                    <Scope key=first />
                    <p class="hint">
                        {move || precision().map(|p| format!("Measured sensor noise at this depth: {} mm.", mm3(p)))}
                    </p>
                    {move || {
                        too_fine()
                            .map(|f| {
                                view! {
                                    <p class="warning">
                                        {format!("Rapid trigger is set finer than this sensor can hold steady. Use {} mm or more to avoid false presses.", mm3(f))}
                                    </p>
                                }
                            })
                    }}
                </div>
            </section>
        </Show>
    }
}

pub fn mm3(um: u16) -> String {
    format!("{:.3}", um as f32 / 1000.0)
}
