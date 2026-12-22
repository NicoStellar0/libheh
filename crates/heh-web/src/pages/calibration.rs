use super::{actuation::mm3, influence::Neighbours};
use crate::{
    config::{REPOSITORY, SWITCH_REQUEST_EMAIL},
    state::{use_app, App},
    switches::{self, Switch},
    ui::{keyboard::key_text, Keyboard, Scope},
};
use gloo_timers::future::TimeoutFuture;
use heh_core::{resolution_um, MIN_SPAN};
use heh_protocol::{Calibration as Cal, CalibrationPhase as Phase, Features};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Overview,
    Rest,
    Bottom,
}

/// What is wrong with a key, if anything.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fault {
    Missing,
    Weak,
    Clipped,
    Noisy,
}

impl Fault {
    fn text(self) -> &'static str {
        match self {
            Fault::Missing => "Not calibrated yet.",
            Fault::Weak => "Hardly any signal. Is the switch seated, and does it have a magnet?",
            Fault::Clipped => "The magnet drives the sensor past its range near the bottom. Depth is unreliable there.",
            Fault::Noisy => "Far noisier than the other keys. Check the sensor's solder joints and capacitor.",
        }
    }
}

fn fault(c: &Cal, typical_noise: u16) -> Option<Fault> {
    if !c.rest_ok || !c.bottom_ok {
        Some(Fault::Missing)
    } else if c.span() < MIN_SPAN {
        Some(Fault::Weak)
    } else if c.bottom < 650 || c.bottom > 64_885 {
        // Within one percent of either rail.
        Some(Fault::Clipped)
    } else if c.noise_x10 > typical_noise.saturating_mul(4).max(400) {
        Some(Fault::Noisy)
    } else {
        None
    }
}

fn median(mut v: Vec<u16>) -> u16 {
    v.sort_unstable();
    v.get(v.len() / 2).copied().unwrap_or(0)
}

fn visible(app: App) -> Vec<u8> {
    let mut v: Vec<u8> = app.session().board.visible(&app.layout.get()).map(|s| s.key).collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[component]
pub fn Calibration() -> impl IntoView {
    let app = use_app();
    let step = RwSignal::new(Step::Overview);
    let progress = RwSignal::new((0u8, 0u8));
    let focus = RwSignal::new(None::<u8>);

    let typical = Memo::new(move |_| {
        let keys = visible(app);
        app.calibration.with(|c| median(keys.iter().filter_map(|k| c.get(*k as usize)).map(|c| c.noise_x10).collect()))
    });
    let fault_of = move |k: u8| app.calibration.with(|c| c.get(k as usize).and_then(|c| fault(c, typical.get())));

    // Leaving the page half way must not leave the keyboard silent.
    on_cleanup(move || {
        if step.try_get_untracked().is_some_and(|s| s != Step::Overview) {
            app.send(|c| async move { c.start_calibration(Phase::Idle).await });
        }
    });

    let begin = move || {
        let Some(client) = app.client() else { return };
        let caps = app.session().caps;
        step.set(Step::Rest);
        progress.set((0, 100));
        spawn_local(async move {
            let run = async {
                client.start_calibration(Phase::Rest).await?;
                loop {
                    TimeoutFuture::new(60).await;
                    if step.try_get_untracked() != Some(Step::Rest) {
                        return Ok(());
                    }
                    let s = client.calibration_status().await?;
                    if s.phase == Phase::Idle {
                        break;
                    }
                    progress.set((s.done, s.total));
                }
                client.start_calibration(Phase::Bottom).await?;
                step.set(Step::Bottom);
                loop {
                    let s = client.calibration_status().await?;
                    let table = client.calibration(&caps).await?;
                    if step.try_get_untracked() != Some(Step::Bottom) {
                        return Ok(());
                    }
                    progress.set((s.done, s.total));
                    app.calibration.set(table);
                    if s.done >= s.total {
                        break;
                    }
                    TimeoutFuture::new(60).await;
                }
                client.start_calibration(Phase::Idle).await?;
                app.calibration.set(client.calibration(&caps).await?);
                step.set(Step::Overview);
                app.dirty.set(client.dirty());
                app.say("All keys calibrated. Save to keep it.");
                Ok::<_, heh_client::Error>(())
            };
            if let Err(e) = run.await {
                step.try_set(Step::Overview);
                app.fail(e.to_string());
            }
        });
    };
    let stop = move || {
        step.set(Step::Overview);
        let caps = app.session().caps;
        app.send(move |c| async move {
            c.start_calibration(Phase::Idle).await?;
            app.calibration.set(c.calibration(&caps).await?);
            Ok(())
        });
    };

    let mark = key_text(move |k| {
        let ok = app.calibration.with(|c| c.get(k as usize).is_some_and(|c| c.bottom_ok));
        match step.get() {
            Step::Bottom if ok => "done".into(),
            Step::Bottom => "todo".into(),
            _ if focus.get() == Some(k) => "picked".into(),
            Step::Overview if fault_of(k).is_some() => "fault".into(),
            _ => String::new(),
        }
    });
    let faults = move || visible(app).into_iter().filter_map(|k| fault_of(k).map(|f| (k, f))).collect::<Vec<_>>();
    let summary = move || {
        let keys = visible(app);
        let (mut spans, mut noise) = (Vec::new(), Vec::new());
        app.calibration.with(|c| {
            for c in keys.iter().filter_map(|k| c.get(*k as usize)) {
                spans.push(c.span());
                noise.push(app.curves.with(|v| {
                    v.get(c.curve as usize)
                        .map_or(u16::MAX, |v| resolution_um(v, c.span(), c.noise_x10, v.travel_um / 3))
                }));
            }
        });
        let worst = noise.iter().max().copied().unwrap_or(0);
        view! {
            <dl class="facts">
                <dt>"Usual signal swing"</dt>
                <dd>{format!("{:.0} % of the converter's range", median(spans) as f32 / 655.35)}</dd>
                <dt>"Usual noise, one third down"</dt>
                <dd>{format!("{} mm", mm3(median(noise)))}</dd>
                <dt>"Noisiest key"</dt>
                <dd>{format!("{} mm", mm3(worst))}</dd>
            </dl>
        }
    };
    // Follow whatever key was pressed last.
    Effect::new(move |_| {
        if step.get() == Step::Overview {
            if let Some(k) = app.analog.with(|a| a.iter().position(|a| a.travel_um > 600)) {
                if focus.get_untracked() != Some(k as u8) {
                    focus.set(Some(k as u8));
                }
            }
        }
    });

    view! {
        <Keyboard gauge=true mark=mark />
        <section class="panel two">
            <div>
                {move || match step.get() {
                    Step::Overview => {
                        view! {
                            <h2>"Calibrate"</h2>
                            <p>
                                "Every sensor and magnet is a little different. Calibration measures each key at rest and at the bottom, so that 1.00 mm is 1.00 mm on all of them. Do it once after building, and again after changing switches."
                            </p>
                            <button type="button" class="primary" on:click=move |_| begin()>"Start calibration"</button>
                            {summary}
                            {move || {
                                let list = faults();
                                (!list.is_empty())
                                    .then(|| {
                                        view! {
                                            <h3>"Needs attention"</h3>
                                            <ul class="faults">
                                                {list
                                                    .into_iter()
                                                    .take(12)
                                                    .map(|(k, f)| {
                                                        let name = crate::ui::keyboard::layer_legend(app, k);
                                                        view! { <li><b>{name}</b> {f.text()}</li> }
                                                    })
                                                    .collect_view()}
                                            </ul>
                                        }
                                    })
                            }}
                        }
                            .into_any()
                    }
                    Step::Rest => {
                        view! {
                            <h2>"Hands off the keyboard"</h2>
                            <p>"Measuring all keys at rest."</p>
                            <progress max="100" value=move || progress.get().0></progress>
                        }
                            .into_any()
                    }
                    Step::Bottom => {
                        view! {
                            <h2>{move || format!("Press every key to the bottom: {} of {}", progress.get().0, progress.get().1)}</h2>
                            <p>"Push each key all the way down and let it come back up. It changes its colour once it is measured. Nothing is typed meanwhile."</p>
                            <progress max=move || progress.get().1 value=move || progress.get().0></progress>
                            <div class="tools">
                                <button type="button" on:click=move |_| stop()>"Stop here"</button>
                                <Show when=move || app.is_demo()>
                                    <button type="button" on:click=move |_| press_all(app)>"Press all keys for me"</button>
                                </Show>
                            </div>
                            <p class="hint">"If you stop early, the remaining keys keep their earlier values."</p>
                        }
                            .into_any()
                    }
                }}
            </div>
            <div>
                <h2>
                    {move || focus.get().map_or("Press a key to look at it".to_string(), |k| format!("Key {}", crate::ui::keyboard::layer_legend(app, k)))}
                </h2>
                <Scope key=focus />
                <dl class="facts">
                    {move || {
                        let k = focus.get()? as usize;
                        let c = app.calibration.with(|c| c.get(k).copied())?;
                        let raw = app.analog.with(|a| a.get(k).copied())?.raw;
                        Some(
                            view! {
                                <dt>"Signal now"</dt><dd>{raw}</dd>
                                <dt>"At rest"</dt><dd>{c.rest}</dd>
                                <dt>"At the bottom"</dt><dd>{c.bottom}</dd>
                            },
                        )
                    }}
                </dl>
            </div>
        </section>
        <Show when=move || step.get() == Step::Overview>
            <Neighbours />
        </Show>
        <Show when=move || app.has(Features::CURVES)>
            <SwitchPicker />
        </Show>
    }
}

fn press_all(app: App) {
    spawn_local(async move {
        for k in visible_untracked(app) {
            app.sim_press(k, 1.0);
            TimeoutFuture::new(12).await;
        }
        TimeoutFuture::new(250).await;
        app.sim_release_all();
    });
}

fn visible_untracked(app: App) -> Vec<u8> {
    untrack(|| visible(app))
}

/// Tells the keyboard which magnet it is dealing with.
#[component]
fn SwitchPicker() -> impl IntoView {
    let app = use_app();
    let list = StoredValue::new(switches::all());
    let search = RwSignal::new(String::new());
    let requesting = RwSignal::new(false);
    let current = move || app.curves.with(|c| c.first().map_or(0, |c| c.switch_id));
    let matches = move || {
        let wanted = search.get().to_lowercase();
        let mut found = list.get_value();
        found.retain(|s| {
            wanted.split_whitespace().all(|w| format!("{} {}", s.maker, s.name).to_lowercase().contains(w))
        });
        found
    };
    let choose = move |s: &Switch| {
        app.set_curve(0, s.curve());
        // All keys share the first curve.
        let mut table = app.calibration.get_untracked();
        if table.iter().any(|c| c.curve != 0) {
            table.iter_mut().for_each(|c| c.curve = 0);
            app.set_calibration(table);
        }
        app.say(format!("Using the {} {}", s.maker, s.name));
    };
    let rows = move || {
        let found = matches();
        if found.is_empty() {
            return view! { <p class="empty">"No switch by that name yet. Request it below."</p> }.into_any();
        }
        found
            .into_iter()
            .map(|s| {
                let id = s.id;
                let curve = match s.pcb_mm {
                    Some(t) => format!("Curve from the maker's flux on a {t:.1} mm PCB."),
                    None if s.has_flux() => "Curve from the maker's flux.".into(),
                    None => "Typical curve.".into(),
                };
                let detail = format!("{:.1} mm travel. {curve}", s.travel_mm);
                let source = s.source.clone();
                let title = format!("{} {}", s.maker, s.name);
                view! {
                    <div class="switch" class:picked=move || current() == id>
                        <button type="button" class="entry" aria-pressed=move || (current() == id).to_string() on:click=move |_| choose(&s)>
                            <b>{title}</b>
                            <span>{detail}</span>
                        </button>
                        <a href=source target="_blank" rel="noopener">"Source"</a>
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <section class="panel">
            <h2>"Your switches"</h2>
            <p>
                "A magnet's field does not grow evenly on the way down. Knowing the switch lets the keyboard turn the signal into true millimetres."
            </p>
            <input
                type="search"
                placeholder="Search by maker or name"
                aria-label="Search switches"
                prop:value=search
                on:input=move |e| search.set(event_target_value(&e))
            />
            <div class="switches">{rows}</div>
            <button type="button" aria-expanded=move || requesting.get().to_string() on:click=move |_| requesting.update(|r| *r = !*r)>
                "My switch is not listed"
            </button>
            <Show when=move || requesting.get()>
                <SwitchRequest />
            </Show>
        </section>
    }
}

fn encode(s: &str) -> String {
    js_sys::encode_uri_component(s).into()
}

/// Opens a ready-made GitHub issue or mail. Nothing is sent by itself.
#[component]
fn SwitchRequest() -> impl IntoView {
    let app = use_app();
    let name = RwSignal::new(String::new());
    let travel = RwSignal::new(String::new());
    let link = RwSignal::new(String::new());
    let ready = move || name.with(|n| !n.trim().is_empty());
    let title = move || format!("Switch request: {}", name.get().trim());
    let body = move || {
        // Medians of the visible keys say a lot about the magnet and nothing about the person.
        let keys = visible(app);
        let pick = |f: fn(&Cal) -> u16| {
            app.calibration.with(|c| median(keys.iter().filter_map(|k| c.get(*k as usize)).map(f).collect()))
        };
        let measured = if app.is_demo() {
            "No measurements, requested from the demo.".to_string()
        } else {
            format!(
                "Measured on {} ({}, {} bit): rest {}, bottom {}, noise {:.1}",
                app.session().board.name,
                app.session().hello.mcu.name(),
                app.session().caps.adc_bits,
                pick(|c| c.rest),
                pick(|c| c.bottom),
                pick(|c| c.noise_x10) as f32 / 10.0
            )
        };
        format!(
            "Switch: {}\nTotal travel: {} mm\nSpecifications: {}\n\n{measured}\n",
            name.get().trim(),
            travel.get().trim(),
            link.get().trim()
        )
    };
    let field = move |label: &'static str, value: RwSignal<String>, hint: &'static str| {
        view! {
            <label class="field">
                {label}
                <input type="text" placeholder=hint prop:value=value on:input=move |e| value.set(event_target_value(&e)) />
            </label>
        }
    };
    view! {
        <div class="request">
            {field("Maker and name", name, "Gateron Magnetic Jade")}
            {field("Total travel in mm", travel, "3.5")}
            {field("Link to its specifications", link, "https://")}
            <p class="hint">"This opens a filled-in request for you to check and send. Your calibration averages are included."</p>
            <div class="tools">
                <a
                    class="button primary"
                    aria-disabled=move || (!ready()).to_string()
                    target="_blank"
                    rel="noopener"
                    href=move || {
                        ready().then(|| format!("{REPOSITORY}/issues/new?labels=switch&title={}&body={}", encode(&title()), encode(&body())))
                    }
                >
                    "Request on GitHub"
                </a>
                {(!SWITCH_REQUEST_EMAIL.is_empty())
                    .then(|| {
                        view! {
                            <a
                                class="button"
                                aria-disabled=move || (!ready()).to_string()
                                href=move || {
                                    ready()
                                        .then(|| format!("mailto:{SWITCH_REQUEST_EMAIL}?subject={}&body={}", encode(&title()), encode(&body())))
                                }
                            >
                                "Request by mail"
                            </a>
                        }
                    })}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faults_are_told_apart() {
        let good = Cal { rest: 32_000, bottom: 58_000, noise_x10: 80, curve: 0, rest_ok: true, bottom_ok: true };
        assert_eq!(fault(&good, 80), None);
        assert_eq!(fault(&Cal { bottom_ok: false, ..good }, 80), Some(Fault::Missing));
        assert_eq!(fault(&Cal { bottom: 32_500, ..good }, 80), Some(Fault::Weak));
        assert_eq!(fault(&Cal { bottom: 65_500, ..good }, 80), Some(Fault::Clipped));
        assert_eq!(fault(&Cal { bottom: 100, ..good }, 80), Some(Fault::Clipped));
        assert_eq!(fault(&Cal { noise_x10: 900, ..good }, 80), Some(Fault::Noisy));
    }
}
