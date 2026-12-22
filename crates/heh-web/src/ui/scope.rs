use super::mm;
use crate::state::{now, use_app};
use leptos::prelude::*;
use std::collections::VecDeque;

const SECONDS: f64 = 4.0;
const W: f64 = 600.0;
const H: f64 = 180.0;
/// Room above and below, so that a line at either end is drawn whole.
const EDGE: f64 = 8.0;

#[derive(Clone, Copy, PartialEq)]
struct Sample {
    at: f64,
    um: u16,
    pressed: bool,
}

/// Travel of one key over the last seconds: grey while released, green while
/// pressed, with the actuation point as a line.
#[component]
pub fn Scope(#[prop(into)] key: Signal<Option<u8>>) -> impl IntoView {
    let app = use_app();
    let samples = RwSignal::new(VecDeque::<Sample>::new());
    Effect::new(move |old: Option<Option<u8>>| {
        let k = key.get();
        if old.is_some_and(|o| o != k) {
            samples.update(|s| s.clear());
        }
        k
    });
    let tick = move || {
        let Some(k) = key.get_untracked() else { return };
        let Some(a) = app.analog.with_untracked(|a| a.get(k as usize).copied()) else { return };
        let at = now();
        samples.update(|s| {
            s.push_back(Sample { at, um: a.travel_um, pressed: a.pressed });
            while s.front().is_some_and(|f| at - f.at > SECONDS * 1000.0) {
                s.pop_front();
            }
        });
    };
    let timer = set_interval_with_handle(tick, std::time::Duration::from_millis(16)).ok();
    on_cleanup(move || {
        if let Some(t) = timer {
            t.clear();
        }
    });

    let full = move || key.get().map_or(4000, |k| app.travel(k as usize)).max(1) as f64;
    let y = move |um: f64| um / full() * H;
    let point = move || {
        let k = key.get()? as usize;
        app.profile.with(|p| p.actuation.get(k).map(|a| a.point_um))
    };
    // One line per uninterrupted stretch of the same state.
    let lines = move || {
        let mut out: Vec<(bool, String)> = Vec::new();
        samples.with(|s| {
            let end = s.back().map_or(0.0, |b| b.at);
            for p in s {
                let xy = format!("{:.1},{:.1} ", W - (end - p.at) / (SECONDS * 1000.0) * W, y(p.um as f64));
                if out.last().is_none_or(|(pressed, _)| *pressed != p.pressed) {
                    if let Some((_, line)) = out.last_mut() {
                        line.push_str(&xy);
                    }
                    out.push((p.pressed, String::new()));
                }
                if let Some((_, line)) = out.last_mut() {
                    line.push_str(&xy);
                }
            }
        });
        out.into_iter()
            .map(|(down, points)| view! { <polyline points=points class=if down { "down" } else { "up" } /> })
            .collect_view()
    };
    let live = move || {
        let a = app.analog.with(|a| key.get().and_then(|k| a.get(k as usize).copied())).unwrap_or_default();
        format!("{} mm", mm(a.travel_um))
    };
    view! {
        <figure class="scope">
            <svg viewBox=format!("0 {} {W} {}", -EDGE, H + 2.0 * EDGE) preserveAspectRatio="none" role="img" aria-label="Key travel over time">
                {move || {
                    point()
                        .map(|um| {
                            let at = y(um as f64);
                            view! { <line x1="0" x2=W y1=at y2=at class="point" /> }
                        })
                }}
                {lines}
            </svg>
            <figcaption>
                <b>{live}</b>
                {move || point().map(|um| format!("Dashed line: actuation at {} mm", mm(um)))}
            </figcaption>
        </figure>
    }
}
