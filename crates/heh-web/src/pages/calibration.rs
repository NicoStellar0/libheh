use super::{actuation::mm3, influence::Neighbours};
use crate::{
    state::{use_app, App},
    ui::{keyboard::key_text, Keyboard, Scope},
};
use gloo_timers::future::TimeoutFuture;
use heh_core::{resolution_um, MIN_SPAN};
use heh_protocol::{Calibration as Cal, CalibrationPhase as Phase};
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

pub fn median(mut v: Vec<u16>) -> u16 {
    v.sort_unstable();
    v.get(v.len() / 2).copied().unwrap_or(0)
}

pub fn visible(app: App) -> Vec<u8> {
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
                                "Every sensor and magnet is a little different. Calibration measures each key at rest and at the bottom, so that 1.00 mm is 1.00 mm on all of them. Choose your switches on the page Switches first. Do it once after building, and again after changing them."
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
