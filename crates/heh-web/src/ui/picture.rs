//! Small pictures of what an option does. Grey is always the finger, green is
//! what the computer gets to see.

use heh_core::{Filter, Trigger};
use heh_protocol::{Actuation, FilterStrength};
use leptos::prelude::*;

/// One key over time.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Lane {
    pub name: String,
    /// Depth from 0 to 1 at even distances, if a finger is on it.
    pub finger: Vec<f32>,
    /// From and to, each from 0 to 1.
    pub sent: Vec<(f32, f32)>,
}

const LANE: f32 = 22.0;
const HEIGHT: f32 = 17.0;
const WIDTH: f32 = 190.0;

fn cap_width(name: &str) -> f32 {
    (name.chars().count() as f32 * 5.6 + 9.0).max(HEIGHT)
}

fn cap(x: f32, y: f32, width: f32, name: &str, class: &'static str) -> impl IntoView + use<> {
    view! {
        <g class=format!("cap-{class}")>
            <rect x=x + 0.5 y=y + 0.5 width=width - 1.0 height=HEIGHT - 1.0 rx="3.5" />
            <text x=x + width / 2.0 y=y + HEIGHT / 2.0>{name.to_string()}</text>
        </g>
    }
}

/// A row per key: its cap, the finger on it and when it counts as pressed.
#[component]
pub fn Lanes(#[prop(into)] lanes: Signal<Vec<Lane>>) -> impl IntoView {
    view! {
        <span class="picture">
            {move || {
                let lanes = lanes.get();
                let left = lanes.iter().map(|l| cap_width(&l.name)).fold(0.0, f32::max) + 6.0;
                let height = (lanes.len() as f32 * LANE - LANE + HEIGHT).max(HEIGHT);
                let rows = lanes
                    .iter()
                    .enumerate()
                    .map(|(i, lane)| {
                        let y = i as f32 * LANE;
                        let x = |t: f32| left + t * (WIDTH - left);
                        let n = lane.finger.len().max(1) as f32;
                        let mut outline = format!("{left},{y} ");
                        for (t, z) in lane.finger.iter().enumerate() {
                            outline.push_str(&format!("{:.1},{:.1} ", x(t as f32 / n), y + z.min(1.0) * HEIGHT));
                        }
                        outline.push_str(&format!("{WIDTH},{y}"));
                        let bars = lane
                            .sent
                            .iter()
                            .map(|&(from, to)| {
                                view! {
                                    <rect
                                        class="sent"
                                        x=x(from)
                                        y=y + 5.0
                                        width=(x(to) - x(from)).max(5.0)
                                        height=HEIGHT - 10.0
                                        rx="2"
                                    />
                                }
                            })
                            .collect_view();
                        view! {
                            <rect class="track" x=left y=y width=WIDTH - left height=HEIGHT rx="3" />
                            {(!lane.finger.is_empty()).then(|| view! { <polygon class="finger" points=outline /> })}
                            {bars}
                            {cap(0.0, y, left - 6.0, &lane.name, if lane.finger.is_empty() { "sent" } else { "own" })}
                        }
                    })
                    .collect_view();
                view! {
                    <svg width=WIDTH height=height viewBox=format!("0 0 {WIDTH} {height}") aria-hidden="true">{rows}</svg>
                }
            }}
        </span>
    }
}

/// Rows of caps, each with its text and whether the option is about it. An
/// empty text leaves a gap.
#[component]
pub fn CapRows(rows: &'static [&'static [(&'static str, bool)]]) -> impl IntoView {
    let width = |row: &[(&str, bool)]| row.iter().map(|c| cap_width(c.0) + 3.0).sum::<f32>() - 3.0;
    let widest = rows.iter().map(|r| width(r)).fold(0.0, f32::max);
    let height = rows.len() as f32 * (HEIGHT + 3.0) - 3.0;
    let caps = rows
        .iter()
        .enumerate()
        .flat_map(|(r, row)| {
            let mut x = 0.0;
            row.iter().map(move |&(name, chosen)| {
                let at = x;
                x += cap_width(name) + 3.0;
                let class = if chosen { "sent" } else { "own" };
                (!name.is_empty()).then(|| cap(at, r as f32 * (HEIGHT + 3.0), cap_width(name), name, class))
            })
        })
        .collect_view();
    view! {
        <span class="picture">
            <svg width=widest height=height viewBox=format!("0 0 {widest} {height}") aria-hidden="true">{caps}</svg>
        </span>
    }
}

/// `(when, how deep in mm)`: past the point, up and down again below it, then
/// once more above it.
const HAND: [(f32, f32); 9] = [
    (0.0, 0.0),
    (6.0, 0.0),
    (36.0, 3.2),
    (54.0, 2.1),
    (72.0, 3.2),
    (106.0, 0.7),
    (124.0, 1.25),
    (142.0, 0.0),
    (150.0, 0.0),
];

fn hand(t: f32) -> f32 {
    HAND.windows(2).find(|w| t <= w[1].0).map_or(0.0, |w| w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / (w[1].0 - w[0].0))
}

/// When the key counts during `HAND`, by the code of the keyboard.
fn pressed(rapid_trigger: bool, continuous: bool) -> Vec<(f32, f32)> {
    let act = Actuation { point_um: 1500, press_um: 400, release_um: 400, rapid_trigger, continuous };
    let mut trigger = Trigger::default();
    let mut spans: Vec<(f32, f32)> = Vec::new();
    let mut was = false;
    for t in 0..=300 {
        let t = t as f32 / 2.0;
        let now = trigger.update((hand(t) * 1000.0) as u16, &act);
        match (was, now) {
            (false, true) => spans.push((t, t)),
            (true, _) => spans.last_mut().unwrap().1 = t,
            _ => (),
        }
        was = now;
    }
    spans
}

/// The same movement with one of the ways to trigger.
#[component]
pub fn TriggerPicture(rapid: bool, continuous: bool) -> impl IntoView {
    let line = (0..=150).map(|t| format!("{t},{:.1} ", 2.0 + hand(t as f32) * 13.0)).collect::<String>();
    let bars = pressed(rapid, continuous)
        .into_iter()
        .map(|(from, to)| view! { <rect class="sent" x=from y="52" width=to - from height="7" rx="2" /> })
        .collect_view();
    view! {
        <span class="picture">
            <svg width="190" height="75" viewBox="0 0 150 59" aria-hidden="true">
                <rect class="track" x="0" y="52" width="150" height="7" rx="2" />
                <polyline class="move" points=line />
                <path class="limit" d="M0 21.5h150" />
                {bars}
            </svg>
        </span>
    }
}

/// How often the computer hears of keys: a mark per report, and the first one
/// after a press.
#[component]
pub fn Polling(#[prop(into)] khz: Signal<u16>) -> impl IntoView {
    let marks = move || {
        let step = 40.0 / khz.get().max(1) as f32;
        let first = (45.0 / step).ceil() as usize;
        (0..)
            .map(|i| (i, i as f32 * step + 2.0))
            .take_while(|m| m.1 < 112.0)
            .map(|(i, x)| {
                let (class, top) = if i == first { ("report", 14) } else { ("mark", 24) };
                view! { <path class=class d=format!("M{x:.1} {top}V38") /> }
            })
            .collect_view()
    };
    view! {
        <span class="picture small">
            <svg width="112" height="40" viewBox="0 0 112 40" aria-hidden="true">
                <path class="move" d="M0 4H47V12" />
                {marks}
            </svg>
        </span>
    }
}

/// Ten held keys, and how many of them arrive.
#[component]
pub fn Rollover(#[prop(into)] all: Signal<bool>) -> impl IntoView {
    let caps = move || {
        (0..10)
            .map(|i| {
                let class = if all.get() || i < 6 { "cap-sent" } else { "cap-own" };
                let (x, y) = (i % 5 * 21, i / 5 * 20);
                view! { <g class=class><rect x=x as f32 + 4.5 y=y as f32 + 1.5 width="17" height="16" rx="3.5" /></g> }
            })
            .collect_view()
    };
    view! {
        <span class="picture small">
            <svg width="112" height="40" viewBox="0 0 112 40" aria-hidden="true">{caps}</svg>
        </span>
    }
}

#[component]
pub fn WinLock(#[prop(into)] on: Signal<bool>) -> impl IntoView {
    view! {
        <span class="picture small">
            <svg width="112" height="40" viewBox="0 0 112 40" aria-hidden="true">
                {cap(8.0, 11.0, 34.0, "Ctrl", "own")}
                <g class:off=on>{cap(45.0, 11.0, 28.0, "Win", "own")}</g>
                {cap(76.0, 11.0, 28.0, "Alt", "own")}
                <Show when=move || on.get()>
                    <path class="report" d="M48 31 70 8" />
                </Show>
            </svg>
        </span>
    }
}

/// A key at rest that then moves, before and after the filter of the keyboard.
#[component]
pub fn Noise(#[prop(into)] filter: Signal<FilterStrength>) -> impl IntoView {
    let samples: Vec<u16> = {
        let mut seed = 7u32;
        (0..112)
            .map(|t| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let noise = (seed >> 16) % 26;
                let moved = if t < 62 { 0 } else { ((t - 62) * 5).min(130) };
                (20 + noise + moved) as u16
            })
            .collect()
    };
    let raw = line(&samples);
    let smooth = move || {
        let mut f = Filter::default();
        let strength = filter.get();
        line(&samples.iter().map(|s| f.update(*s, strength, 80)).collect::<Vec<_>>())
    };
    view! {
        <span class="picture small">
            <svg width="112" height="40" viewBox="0 0 112 40" aria-hidden="true">
                <polyline class="move thin" points=raw />
                <polyline class="result" points=smooth />
            </svg>
        </span>
    }
}

fn line(samples: &[u16]) -> String {
    samples.iter().enumerate().map(|(t, s)| format!("{t},{:.1} ", *s as f32 * 0.22)).collect()
}

/// The travel of a key with the ends that do not count, to scale.
#[component]
pub fn DeadZones(
    #[prop(into)] first_um: Signal<u16>,
    #[prop(into)] last_um: Signal<u16>,
    #[prop(into)] travel_um: Signal<u16>,
) -> impl IntoView {
    let share = move |um: u16| um as f32 / travel_um.get().max(1) as f32 * 108.0;
    let counted = move || {
        let (a, b) = (share(first_um.get()), share(last_um.get()));
        view! { <rect class="sent" x=2.0 + a y="14" width=(108.0 - a - b).max(0.0) height="12" /> }
    };
    view! {
        <span class="picture small">
            <svg width="112" height="40" viewBox="0 0 112 40" aria-hidden="true">
                <rect class="finger" x="2" y="14" width="108" height="12" />
                {counted}
                <path class="mark" d="M2 9V31M110 9V31" />
            </svg>
        </span>
    }
}

/// A drifting sensor and what becomes of it.
#[component]
pub fn Drift(#[prop(into)] on: Signal<bool>) -> impl IntoView {
    view! {
        <span class="picture small">
            <svg width="112" height="40" viewBox="0 0 112 40" aria-hidden="true">
                <path class="move thin" d="M2 28C30 27 40 10 66 10S96 18 110 16" />
                <path class="result" d=move || if on.get() { "M2 29H110" } else { "M2 29C30 28 40 11 66 11S96 19 110 17" } />
            </svg>
        </span>
    }
}

/// A stroke that goes deeper than the known bottom.
#[component]
pub fn Bottom(#[prop(into)] on: Signal<bool>) -> impl IntoView {
    view! {
        <span class="picture small">
            <svg width="112" height="40" viewBox="0 0 112 40" aria-hidden="true">
                <path class="move" d="M2 4H12L40 34H66L94 4H110" />
                <path class="result" d=move || if on.get() { "M2 26H34V34H110" } else { "M2 26H110" } />
            </svg>
        </span>
    }
}

/// One of a few options that a picture tells apart.
#[component]
pub fn Choice(
    name: &'static str,
    #[prop(optional)] help: &'static str,
    #[prop(into)] chosen: Signal<bool>,
    choose: Callback<()>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type="button"
            role="radio"
            class="entry"
            aria-checked=move || chosen.get().to_string()
            on:click=move |_| choose.run(())
        >
            {children()}
            <b>{name}</b>
            {(!help.is_empty()).then(|| view! { <span>{help}</span> })}
        </button>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_ways_to_trigger_differ() {
        let count = |rapid, continuous| pressed(rapid, continuous).len();
        assert_eq!((count(false, false), count(true, false), count(true, true)), (1, 2, 3));
    }
}
