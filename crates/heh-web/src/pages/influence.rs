//! How much pressing one key moves the reading of its neighbours.

use super::actuation::mm3;
use crate::{
    state::{use_app, App},
    ui::keyboard::layer_legend,
};
use gloo_timers::future::TimeoutFuture;
use heh_core::{normalise, travel_um};
use heh_protocol::{Analog, Calibration, Curve};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

/// Readings to average before a result counts.
const ENOUGH: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hit {
    pressed: u8,
    moved: u8,
    um: u16,
}

/// Compares every key at rest with itself while exactly one other key is down.
#[derive(Clone, Default)]
struct Influence {
    /// Running mean at rest, and how many readings it holds.
    rest: Vec<f32>,
    rest_n: u32,
    pressed: Option<u8>,
    sum: Vec<f32>,
    n: u32,
    /// Largest influence on each key.
    worst: Vec<Option<Hit>>,
    tried: Vec<u8>,
}

impl Influence {
    fn feed(&mut self, now: &[Analog], keys: &[u8], cal: &[Calibration], curves: &[Curve]) {
        if self.rest.len() != now.len() {
            *self = Self {
                rest: vec![0.0; now.len()],
                sum: vec![0.0; now.len()],
                worst: vec![None; now.len()],
                ..Self::default()
            };
        }
        let full = |k: u8| cal.get(k as usize).and_then(|c| curves.get(c.curve as usize)).map_or(4000, |c| c.travel_um);
        let mut moving = keys.iter().copied().filter(|k| now.get(*k as usize).is_some_and(|a| a.travel_um > 0));
        match (moving.next(), moving.next()) {
            (None, _) => {
                self.finish(keys, cal, curves);
                self.rest_n = (self.rest_n + 1).min(50);
                for (r, a) in self.rest.iter_mut().zip(now) {
                    *r += (a.raw as f32 - *r) / self.rest_n as f32;
                }
            }
            // On the way down the others are not at their extreme yet.
            (Some(k), None) if self.rest_n >= ENOUGH && now[k as usize].travel_um > full(k) / 10 * 9 => {
                if self.pressed != Some(k) {
                    self.finish(keys, cal, curves);
                    self.pressed = Some(k);
                }
                self.n += 1;
                for (s, a) in self.sum.iter_mut().zip(now) {
                    *s += a.raw as f32;
                }
            }
            (Some(_), None) => {}
            // Two at once say nothing about either.
            (Some(_), Some(_)) => (self.pressed, self.n) = (None, 0),
        }
        if self.pressed.is_none() {
            self.sum.fill(0.0);
            self.n = 0;
        }
    }

    fn finish(&mut self, keys: &[u8], cal: &[Calibration], curves: &[Curve]) {
        let (Some(pressed), n) = (self.pressed.take(), std::mem::take(&mut self.n)) else { return };
        if n < ENOUGH {
            return;
        }
        if !self.tried.contains(&pressed) {
            self.tried.push(pressed);
        }
        for k in keys.iter().copied().filter(|k| *k != pressed) {
            let i = k as usize;
            let Some((c, curve)) = cal.get(i).and_then(|c| Some((c, curves.get(c.curve as usize)?))) else { continue };
            let moved = self.sum[i] / n as f32 - self.rest[i];
            // Noise left after averaging, three standard deviations.
            if moved.abs() < c.noise_x10 as f32 * 0.3 / (n.min(self.rest_n) as f32).sqrt() {
                continue;
            }
            let value = (c.rest as f32 + moved).clamp(0.0, 65535.0) as u16;
            let um = travel_um(curve, normalise(value, c.rest, c.bottom), &mut 0);
            if um > self.worst[i].map_or(0, |h| h.um) {
                self.worst[i] = Some(Hit { pressed, moved: k, um });
            }
        }
    }

    /// Strongest first.
    fn hits(&self) -> Vec<Hit> {
        let mut v: Vec<Hit> = self.worst.iter().flatten().copied().collect();
        v.sort_by_key(|h| std::cmp::Reverse(h.um));
        v
    }
}

fn visible(app: App) -> Vec<u8> {
    let mut v: Vec<u8> = app.session().board.visible(&app.layout.get()).map(|s| s.key).collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[component]
pub fn Neighbours() -> impl IntoView {
    let app = use_app();
    let on = RwSignal::new(false);
    let found = RwSignal::new(Influence::default());
    Effect::new(move |_| {
        if !on.get() {
            return;
        }
        let analog = app.analog.get();
        let keys = untrack(|| visible(app));
        app.calibration.with_untracked(|cal| {
            app.curves.with_untracked(|curves| found.update(|f| f.feed(&analog, &keys, cal, curves)))
        });
    });
    let results = move || {
        let f = found.get();
        if f.tried.is_empty() {
            return view! { <p class="empty">"No key measured yet."</p> }.into_any();
        }
        let hits = f.hits();
        let most = hits.first().map_or(0, |h| h.um);
        let zone = app.settings.get().top_deadzone_um;
        let name = |k: u8| layer_legend(app, k);
        let verdict = if most == 0 {
            "No influence found.".to_string()
        } else if most <= zone {
            format!(
                "The strongest is {} mm. The keyboard ignores the first {} mm, so it has no effect.",
                mm3(most),
                mm3(zone)
            )
        } else {
            format!(
                "The strongest is {} mm, but the keyboard only ignores the first {} mm. Raise \"Ignore the first\" in Settings above it.",
                mm3(most),
                mm3(zone)
            )
        };
        view! {
            <p>{format!("{} keys measured. {verdict}", f.tried.len())}</p>
            <ul class="faults">
                {hits
                    .into_iter()
                    .take(6)
                    .map(|h| {
                        view! {
                            <li>
                                <b>{name(h.moved)}</b>
                                {format!(" moves by {} mm when {} is pressed", mm3(h.um), name(h.pressed))}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        }
        .into_any()
    };
    view! {
        <section class="panel">
            <h2>"Influence between keys"</h2>
            <p>
                "Each sensor also feels the magnets next to it a little. This shows how much, so you know how shallow your settings can go."
            </p>
            <div class="tools">
                <button
                    type="button"
                    aria-pressed=move || on.get().to_string()
                    on:click=move |_| {
                        if !on.get_untracked() {
                            found.set(Influence::default());
                        }
                        on.update(|o| *o = !*o);
                    }
                >
                    {move || if on.get() { "Stop measuring" } else { "Measure" }}
                </button>
                <Show when=move || on.get() && app.is_demo()>
                    <button type="button" on:click=move |_| press_some(app, on, found)>"Press some keys for me"</button>
                </Show>
            </div>
            <Show when=move || on.get()>
                <p>"Hold keys at the bottom for a moment, one at a time."</p>
            </Show>
            <Show when=move || on.get() || found.with(|f| !f.tried.is_empty())>{results}</Show>
        </section>
    }
}

fn press_some(app: App, on: RwSignal<bool>, found: RwSignal<Influence>) {
    let keys: Vec<u8> = untrack(|| visible(app)).into_iter().step_by(9).collect();
    spawn_local(async move {
        for k in keys {
            app.sim_press(k, 1.0);
            // A slow computer gets fewer readings, so count them, not the time.
            wait(found, |f| f.pressed == Some(k) && f.n >= 2 * ENOUGH).await;
            app.sim_press(k, 0.0);
            wait(found, |f| f.pressed.is_none()).await;
            TimeoutFuture::new(200).await;
            if on.try_get_untracked() != Some(true) {
                break;
            }
        }
    });
}

/// Until `done`, for up to three seconds.
async fn wait(found: RwSignal<Influence>, done: impl Fn(&Influence) -> bool) {
    for _ in 0..60 {
        TimeoutFuture::new(50).await;
        // Nothing to wait for if the page is gone.
        if found.try_with_untracked(&done).unwrap_or(true) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heh_core::Magnet;

    #[test]
    fn neighbours_are_measured_one_key_at_a_time() {
        let curve = Magnet { radius_mm: 1.45, length_mm: 3.0, gap_mm: 1.3 }.curve(0, 4000);
        let cal = Calibration { rest: 30_000, bottom: 56_000, noise_x10: 80, curve: 0, rest_ok: true, bottom_ok: true };
        let cal = [cal; 4];
        let keys = [0, 1, 2]; // 3 is not mounted
        let key = |raw, travel_um| Analog { raw, travel_um, pressed: travel_um > 0 };
        let still = key(30_000, 0);
        let mut f = Influence::default();
        let feed = |f: &mut Influence, now: [Analog; 4], n| {
            (0..n).for_each(|_| f.feed(&now, &keys, &cal, core::slice::from_ref(&curve)))
        };
        feed(&mut f, [still; 4], 20);
        feed(&mut f, [key(56_000, 4000), key(30_040, 0), key(30_001, 0), key(40_000, 900)], 10);
        assert!(f.hits().is_empty(), "judged once the key is up");
        feed(&mut f, [still; 4], 1);
        let hits = f.hits();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!((hits[0].pressed, hits[0].moved), (0, 1));
        assert!((5..60).contains(&hits[0].um), "{hits:?}");

        // Two keys together are ignored, and so is a short tap.
        feed(&mut f, [key(56_000, 4000), key(56_000, 4000), key(31_000, 0), still], 20);
        feed(&mut f, [still; 4], 1);
        feed(&mut f, [still, key(56_000, 4000), key(31_000, 0), still], 3);
        feed(&mut f, [still; 4], 1);
        assert_eq!(f.hits(), hits);
        assert_eq!(f.tried, [0]);
    }
}
