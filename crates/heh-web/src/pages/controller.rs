//! Keys as a game controller.

use crate::{
    state::{use_app, App},
    ui::{
        keyboard::{key_text, layer_legend},
        mm, Keyboard, Segmented, Toggle,
    },
};
use heh_core::Pad;
use heh_protocol::*;
use leptos::{ev, prelude::*};
use wasm_bindgen::JsCast;
// Not `None`, which would hide that of `Option`.
use PadInput::{
    Back, Down, Home, Left, LeftBumper, LeftStick, LeftStickDown, LeftStickLeft, LeftStickRight, LeftStickUp,
    LeftTrigger, Right, RightBumper, RightStick, RightStickDown, RightStickLeft, RightStickRight, RightStickUp,
    RightTrigger, Start, Up, A, B, X, Y,
};

/// Short enough for a keycap, and in full.
fn names(input: PadInput) -> (&'static str, &'static str) {
    match input {
        PadInput::None => ("", "Nothing"),
        A => ("A", "A"),
        B => ("B", "B"),
        X => ("X", "X"),
        Y => ("Y", "Y"),
        Up => ("D up", "D-pad up"),
        Down => ("D down", "D-pad down"),
        Left => ("D left", "D-pad left"),
        Right => ("D right", "D-pad right"),
        Start => ("Start", "Start"),
        Back => ("Back", "Back"),
        Home => ("Home", "Home"),
        LeftStick => ("LS", "Left stick, pressed"),
        RightStick => ("RS", "Right stick, pressed"),
        LeftBumper => ("LB", "Left bumper"),
        RightBumper => ("RB", "Right bumper"),
        LeftStickUp => ("LS up", "Left stick up"),
        LeftStickDown => ("LS dn", "Left stick down"),
        LeftStickLeft => ("LS left", "Left stick left"),
        LeftStickRight => ("LS right", "Left stick right"),
        RightStickUp => ("RS up", "Right stick up"),
        RightStickDown => ("RS dn", "Right stick down"),
        RightStickLeft => ("RS left", "Right stick left"),
        RightStickRight => ("RS right", "Right stick right"),
        LeftTrigger => ("LT", "Left trigger"),
        RightTrigger => ("RT", "Right trigger"),
    }
}

/// The state of the controller, by the same code that the keyboard runs.
fn live(app: App, table: &[PadInput]) -> Pad {
    let mut pad = Pad::default();
    let analog = app.analog.get();
    for (k, (input, a)) in table.iter().zip(&analog).enumerate().filter(|(_, (i, _))| **i != PadInput::None) {
        let depth = a.travel_um as u32 * 65535 / app.travel(k).max(1) as u32;
        pad.add(*input, a.pressed, depth.min(65535) as u16);
    }
    pad
}

/// A quarter of a ring, `turn` quarters clockwise from the top.
fn quarter((x, y): (f32, f32), turn: u8) -> String {
    let at = |radius: f32, degrees: f32| {
        let a = (degrees - 90.0 + turn as f32 * 90.0).to_radians();
        format!("{:.1} {:.1}", x + radius * a.cos(), y + radius * a.sin())
    };
    let (inner, outer) = (24.0, 42.0);
    format!(
        "M{} A{outer} {outer} 0 0 1 {} L{} A{inner} {inner} 0 0 0 {}z",
        at(outer, -42.0),
        at(outer, 42.0),
        at(inner, 42.0),
        at(inner, -42.0)
    )
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> String {
    let (iw, ih) = (w - 2.0 * r, h - 2.0 * r);
    format!("M{} {y}h{iw}a{r} {r} 0 0 1 {r} {r}v{ih}a{r} {r} 0 0 1 -{r} {r}h-{iw}a{r} {r} 0 0 1 -{r} -{r}v-{ih}a{r} {r} 0 0 1 {r} -{r}z", x + r)
}

fn circle(x: f32, y: f32, r: f32) -> String {
    format!("M{} {y}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 -{} 0z", x - r, 2.0 * r, 2.0 * r)
}

const LEFT: (f32, f32) = (122.0, 124.0);
const RIGHT: (f32, f32) = (296.0, 182.0);

/// Every input with its outline, and where its letter goes.
fn drawing() -> Vec<(PadInput, String, Option<(f32, f32)>)> {
    let mut out = vec![
        (LeftTrigger, rounded(86.0, 6.0, 72.0, 26.0, 9.0), Some((122.0, 19.0))),
        (RightTrigger, rounded(322.0, 6.0, 72.0, 26.0, 9.0), Some((358.0, 19.0))),
        (LeftBumper, rounded(76.0, 38.0, 92.0, 20.0, 9.0), Some((122.0, 48.0))),
        (RightBumper, rounded(312.0, 38.0, 92.0, 20.0, 9.0), Some((358.0, 48.0))),
        (Y, circle(358.0, 94.0, 16.0), Some((358.0, 94.0))),
        (X, circle(328.0, 124.0, 16.0), Some((328.0, 124.0))),
        (B, circle(388.0, 124.0, 16.0), Some((388.0, 124.0))),
        (A, circle(358.0, 154.0, 16.0), Some((358.0, 154.0))),
        (Back, rounded(196.0, 116.0, 28.0, 16.0, 8.0), None),
        (Start, rounded(256.0, 116.0, 28.0, 16.0, 8.0), None),
        (Home, circle(240.0, 88.0, 13.0), None),
        (Up, rounded(172.0, 148.0, 24.0, 26.0, 4.0), None),
        (Down, rounded(172.0, 190.0, 24.0, 26.0, 4.0), None),
        (Left, rounded(150.0, 170.0, 26.0, 24.0, 4.0), None),
        (Right, rounded(192.0, 170.0, 26.0, 24.0, 4.0), None),
    ];
    let left = [LeftStickUp, LeftStickRight, LeftStickDown, LeftStickLeft];
    let right = [RightStickUp, RightStickRight, RightStickDown, RightStickLeft];
    for (centre, stick, inputs) in [(LEFT, LeftStick, left), (RIGHT, RightStick, right)] {
        out.extend((0..4).map(|i| (inputs[i as usize], quarter(centre, i), None)));
        out.push((stick, circle(centre.0, centre.1, 19.0), None));
    }
    out
}

/// The drawn controller. With `choose` its parts are buttons.
#[component]
pub fn PadView(
    #[prop(into)] table: Signal<Vec<PadInput>>,
    #[prop(into)] options: Signal<PadOptions>,
    #[prop(into)] chosen: Signal<PadInput>,
    #[prop(optional, into)] choose: Option<Callback<PadInput>>,
) -> impl IntoView {
    let app = use_app();
    let pad = Memo::new(move |_| live(app, &table.get()));
    let used = Memo::new(move |_| table.get());
    let level = move |input: PadInput| {
        let (pad, o) = (pad.get(), options.get());
        let toward = |v: i16, sign: i32| (v as i32 * sign).max(0) as f32 / 32767.0;
        let [lx, ly, rx, ry] = pad.sticks(&o);
        let [lt, rt] = pad.triggers(&o).map(|t| t as f32 / 255.0);
        match input {
            LeftStickUp => toward(ly, 1),
            LeftStickDown => toward(ly, -1),
            LeftStickLeft => toward(lx, -1),
            LeftStickRight => toward(lx, 1),
            RightStickUp => toward(ry, 1),
            RightStickDown => toward(ry, -1),
            RightStickLeft => toward(rx, -1),
            RightStickRight => toward(rx, 1),
            LeftTrigger => lt,
            RightTrigger => rt,
            i => pad.is_pressed(i) as u8 as f32,
        }
    };
    let parts = drawing()
        .into_iter()
        .map(|(input, path, letter)| {
            let class = move || {
                let set = if used.with(|u| u.contains(&input)) { "set" } else { "" };
                let picked = if input != PadInput::None && chosen.get() == input { "picked" } else { "" };
                format!("part {set} {picked}")
            };
            // A stick moves with its directions.
            let shift = move || {
                let [lx, ly, rx, ry] = pad.get().sticks(&options.get()).map(|v| v as f32 / 32767.0 * 9.0);
                match input {
                    LeftStick => format!("translate({lx:.2} {:.2})", -ly),
                    RightStick => format!("translate({rx:.2} {:.2})", -ry),
                    _ => String::new(),
                }
            };
            let (short, long) = names(input);
            view! {
                <g
                    class=class
                    role=choose.map(|_| "button")
                    tabindex=choose.map(|_| "0")
                    aria-label=long
                    aria-pressed=choose.map(|_| move || (chosen.get() == input).to_string())
                    transform=shift
                    style=move || format!("--z:{:.3}", level(input))
                    on:click=move |_| if let Some(f) = choose { f.run(input) }
                    on:keydown=move |e| {
                        if let (Some(f), "Enter" | " ") = (choose, e.key().as_str()) {
                            e.prevent_default();
                            f.run(input);
                        }
                    }
                >
                    <title>{long}</title>
                    <path d=path />
                    {letter.map(|(x, y)| view! { <text x=x y=y>{short}</text> })}
                </g>
            }
        })
        .collect_view();
    view! {
        <svg class="pad" class:choosable=choose.is_some() viewBox="0 0 480 300" role="group" aria-label="Controller">
            <path class="body" d=BODY />
            {parts}
        </svg>
    }
}

/// The controller with the parts that a set uses.
#[component]
fn PadPicture(list: &'static [(u16, PadInput)]) -> impl IntoView {
    let parts = drawing()
        .into_iter()
        .map(|(input, path, _)| {
            view! { <path class=if list.iter().any(|l| l.1 == input) { "sent" } else { "blank" } d=path /> }
        })
        .collect_view();
    view! {
        <span class="picture">
            <svg width="112" height="70" viewBox="0 0 480 300" aria-hidden="true">
                <path class="body" d=BODY />
                {parts}
            </svg>
        </span>
    }
}

const BODY: &str = "M146 66h188c52 0 80 22 94 70l26 92c10 38-2 62-28 64-22 2-36-10-52-32l-18-22c-6-7-10-8-18-8H142c-8 0-12 1-18 8l-18 22c-16 22-30 34-52 32-26-2-38-26-28-64l26-92c14-48 42-70 94-70z";

const W: u16 = 0x1A;
const KEY_A: u16 = 0x04;
const S: u16 = 0x16;
const D: u16 = 0x07;

/// Name, what for, and `(HID usage, input)`.
type Preset = (&'static str, &'static str, &'static [(u16, PadInput)]);

const STICK: &[(u16, PadInput)] = &[(W, LeftStickUp), (KEY_A, LeftStickLeft), (S, LeftStickDown), (D, LeftStickRight)];

const PRESETS: [Preset; 4] = [
    ("Walk with W A S D", "Only the left stick. Everything else keeps typing.", STICK),
    (
        "Driving",
        "W and S as triggers, A and D steer, Space is the handbrake.",
        &[
            (W, RightTrigger),
            (S, LeftTrigger),
            (KEY_A, LeftStickLeft),
            (D, LeftStickRight),
            (0x2C, A),
            (0x08, B),
            (0x14, X),
            (0x15, Y),
        ],
    ),
    (
        "Whole controller",
        "W A S D and the arrows as sticks, the rest around them.",
        &[
            (W, LeftStickUp),
            (KEY_A, LeftStickLeft),
            (S, LeftStickDown),
            (D, LeftStickRight),
            (0x52, RightStickUp),
            (0x50, RightStickLeft),
            (0x51, RightStickDown),
            (0x4F, RightStickRight),
            (0x2C, A),
            (0xE0, B),
            (0x15, X),
            (0x09, Y),
            (0x14, LeftBumper),
            (0x08, RightBumper),
            (0x2B, Back),
            (0x29, Start),
            (0xE1, LeftStick),
            (0x19, RightStick),
            (0x1E, Up),
            (0x1F, Right),
            (0x20, Down),
            (0x21, Left),
            (0x1D, LeftTrigger),
            (0x06, RightTrigger),
        ],
    ),
    ("Nothing", "Takes every key off the controller.", &[]),
];

/// What a new visitor sees move.
pub fn stick_table(base: &[u16]) -> Vec<PadInput> {
    table(base, STICK)
}

fn table(base: &[u16], preset: &[(u16, PadInput)]) -> Vec<PadInput> {
    base.iter().map(|c| preset.iter().find(|p| p.0 == *c).map_or(PadInput::None, |p| p.1)).collect()
}

#[component]
pub fn Controller() -> impl IntoView {
    let app = use_app();
    let chosen = RwSignal::new(PadInput::None);
    let options = Signal::derive(move || app.pad_options());
    let inputs = Signal::derive(move || app.profile.with(|p| p.pad.clone()));
    let of = move |k: u8| app.profile.with(|p| p.pad.get(k as usize).copied()).unwrap_or(PadInput::None);
    let change = move |edit: &dyn Fn(&mut PadOptions)| {
        app.edit_pad_options(|o| edit(o));
        app.send_pad_options();
    };
    let click = Callback::new(move |k: u8| {
        let (now, input) = (untrack(|| of(k)), chosen.get_untracked());
        if input == PadInput::None {
            chosen.set(now);
        } else {
            app.set_pad(k, if now == input { PadInput::None } else { input });
        }
    });
    let apply = move |(name, _, list): Preset| {
        let (base, old) =
            app.profile.with_untracked(|p| (p.keymap.first().cloned().unwrap_or_default(), p.pad.clone()));
        for (k, input) in table(&base, list).into_iter().enumerate().filter(|(k, i)| old.get(*k) != Some(i)) {
            app.set_pad(k as u8, input);
        }
        chosen.set(PadInput::None);
        change(&|o| o.on = !list.is_empty());
        app.say(if list.is_empty() { "No key is on the controller".into() } else { format!("{name} is set up") });
    };
    let holders = move || {
        let input = chosen.get();
        let base = app.profile.with(|p| p.keymap.first().cloned().unwrap_or_default());
        let keys: Vec<_> = inputs
            .get()
            .iter()
            .enumerate()
            .filter(|(_, i)| **i == input)
            .map(|(k, _)| crate::keys::long_name(base.get(k).copied().unwrap_or(0)))
            .collect();
        match (input, keys.is_empty()) {
            (PadInput::None, _) => "Choose a part of the controller, then click the keys for it on the board.".into(),
            (i, true) => format!("{}: no key yet. Click one on the board.", names(i).1),
            (i, false) => format!("{}: {}. Click a key on the board to add or remove it.", names(i).1, keys.join(", ")),
        }
    };
    let typing = [(PadTyping::Others, "Other keys"), (PadTyping::All, "All keys"), (PadTyping::Nothing, "None")];
    view! {
        <Keyboard
            legend=key_text(move |k| layer_legend(app, k))
            note=key_text(move |k| names(of(k)).0.into())
            mark=key_text(move |k| {
                let input = of(k);
                match input {
                    PadInput::None => String::new(),
                    i if i == chosen.get() => "picked".into(),
                    _ => "partner".into(),
                }
            })
            on_key=click
        />
        <section class="panel controller">
            <div>
                <PadView table=inputs options=options chosen=chosen choose=Callback::new(move |i| {
                    chosen.update(|c| *c = if *c == i { PadInput::None } else { i });
                }) />
                <p class="hint" role="status">{holders}</p>
            </div>
            <div>
                <Toggle
                    label="Act as a controller"
                    help="In this profile. The computer sees it after you save; the keyboard restarts for that."
                    on=Signal::derive(move || options.get().on)
                    set=Callback::new(move |on| change(&|o| o.on = on))
                />
                <div class="row">
                    <span>"Still type"</span>
                    <Segmented
                        label="Still type"
                        options=Signal::stored(typing.iter().map(|(t, n)| (*t as u8, n.to_string())).collect::<Vec<_>>())
                        value=Signal::derive(move || options.get().typing as u8)
                        set=Callback::new(move |t| change(&|o| o.typing = PadTyping::from_u8(t).unwrap_or(o.typing)))
                    />
                </div>
                <Toggle
                    label="Deeper direction wins"
                    help="With left and right held, the deeper key moves the stick. Off: the difference of both."
                    on=Signal::derive(move || options.get().deeper_wins)
                    set=Callback::new(move |on| change(&|o| o.deeper_wins = on))
                />
                <Toggle
                    label="Full reach on diagonals"
                    help="Moves both axes to their end, further than a round stick can go. Some games then run faster diagonally."
                    on=Signal::derive(move || options.get().square)
                    set=Callback::new(move |on| change(&|o| o.square = on))
                />
                <p class="hint">
                    "Windows and Linux see an Xbox 360 controller. macOS has no driver for it. To switch it while playing, put \"Controller on/off\" on a key."
                </p>
            </div>
        </section>
        <section class="panel controller">
            <Curve options=options />
            <div>
                <h2>"Ready-made"</h2>
                <div class="presets">
                    {PRESETS
                        .iter()
                        .map(|&p| {
                            view! {
                                <button type="button" class="entry" on:click=move |_| apply(p)>
                                    <PadPicture list=p.2 />
                                    <b>{p.0}</b>
                                    <span>{p.1}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </div>
        </section>
    }
}

const CURVES: [(&str, [[u8; 2]; 4]); 4] = [
    ("Standard", [[10, 30], [90, 100], [170, 180], [240, 255]]),
    ("Straight", [[8, 8], [88, 88], [168, 168], [248, 255]]),
    ("Quick", [[6, 70], [50, 150], [110, 215], [170, 255]]),
    ("Gentle", [[12, 12], [110, 50], [190, 130], [245, 255]]),
];

/// Travel to output, with four points to drag.
#[component]
fn Curve(options: Signal<PadOptions>) -> impl IntoView {
    let app = use_app();
    let dragged = RwSignal::new(None::<usize>);
    let point = RwSignal::new(0usize);
    let put = move |i: usize, x: i32, y: i32| {
        app.edit_pad_options(|o| {
            let low = if i == 0 { 0 } else { o.curve[i - 1][0] as i32 + 1 };
            let high = if i == 3 { 255 } else { o.curve[i + 1][0] as i32 - 1 };
            o.curve[i] = [x.clamp(low, high) as u8, y.clamp(0, 255) as u8];
        })
    };
    let moved = move |e: ev::PointerEvent| {
        let Some(i) = dragged.get_untracked() else { return };
        let Some(svg) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
        let area = svg.get_bounding_client_rect();
        // The box is 275 wide and high, with 10 around the curve.
        let x = (e.client_x() - area.left()) / area.width() * 275.0 - 10.0;
        let y = 265.0 - (e.client_y() - area.top()) / area.height() * 275.0;
        put(i, x.round() as i32, y.round() as i32);
    };
    let done = move |_| {
        if dragged.get_untracked().is_some() {
            dragged.set(None);
            app.send_pad_options();
        }
    };
    let line = move || {
        let c = options.get().curve;
        let up = |v: u8| 255 - v as i32;
        let mut d = format!("M0 255H{}", c[0][0]);
        c.iter().for_each(|p| d.push_str(&format!("L{} {}", p[0], up(p[1]))));
        format!("{d}V0H255")
    };
    // The deepest key that counts, as a share of its travel.
    let deepest = move || {
        let inputs = app.profile.with(|p| p.pad.clone());
        let analog = app.analog.get();
        let keys = inputs.iter().zip(&analog).enumerate().filter(|(_, (i, _))| i.is_analog());
        keys.map(|(k, (_, a))| a.travel_um as f32 / app.travel(k).max(1) as f32).fold(0.0, f32::max).min(1.0)
    };
    let shown = move || {
        let [x, y] = options.get().curve[point.get().min(3)];
        let um = x as u32 * app.max_travel() as u32 / 255;
        format!(
            "Point {}: at {} mm the stick is {} % out",
            point.get() + 1,
            mm(um as u16),
            (y as u32 * 100 + 127) / 255
        )
    };
    view! {
        <div class="curve">
            <h2>"From key to stick"</h2>
            <p class="hint">"Left to right is how far the key is down, upwards how far the stick or trigger moves. Drag the points."</p>
            <svg
                viewBox="-10 -10 275 275"
                role="group"
                aria-label="Curve from travel to output"
                on:pointermove=moved
                on:pointerup=done
                on:pointercancel=done
                on:pointerleave=done
            >
                <path class="grid" d="M0 0V255H255M0 191.25H255M0 127.5H255M0 63.75H255M63.75 0V255M127.5 0V255M191.25 0V255" />
                {move || {
                    let x = deepest() * 255.0;
                    (x > 0.5).then(|| view! { <line class="now" x1=x x2=x y1="0" y2="255" /> })
                }}
                <path class="line" d=line />
                {(0..4)
                    .map(|i| {
                        view! {
                            <circle
                                r="6"
                                cx=move || options.get().curve[i][0]
                                cy=move || 255 - options.get().curve[i][1] as i32
                                class:picked=move || point.get() == i
                                tabindex="0"
                                role="slider"
                                aria-label=format!("Point {}", i + 1)
                                aria-valuetext=shown
                                aria-valuenow=move || options.get().curve[i][1]
                                on:focus=move |_| point.set(i)
                                on:pointerdown=move |e| {
                                    e.prevent_default();
                                    point.set(i);
                                    dragged.set(Some(i));
                                }
                                on:keydown=move |e| {
                                    let [x, y] = options.get_untracked().curve[i].map(|v| v as i32);
                                    let (x, y) = match e.key().as_str() {
                                        "ArrowLeft" => (x - 2, y),
                                        "ArrowRight" => (x + 2, y),
                                        "ArrowUp" => (x, y + 2),
                                        "ArrowDown" => (x, y - 2),
                                        _ => return,
                                    };
                                    e.prevent_default();
                                    put(i, x, y);
                                    app.send_pad_options();
                                }
                            />
                        }
                    })
                    .collect_view()}
            </svg>
            <p class="hint">{shown}</p>
            <div class="codes">
                {CURVES
                    .iter()
                    .map(|&(name, curve)| {
                        let mut line = format!("M0 40H{}", curve[0][0] as f32 / 6.375);
                        for [x, y] in curve {
                            line.push_str(&format!("L{:.1} {:.1}", x as f32 / 6.375, 40.0 - y as f32 / 6.375));
                        }
                        line.push_str("H40");
                        view! {
                            <button
                                type="button"
                                class="code curve-choice"
                                aria-pressed=move || (options.get().curve == curve).to_string()
                                on:click=move |_| {
                                    app.edit_pad_options(|o| o.curve = curve);
                                    app.send_pad_options();
                                }
                            >
                                <svg viewBox="-2 -2 44 44" aria-hidden="true"><path class="line" d=line /></svg>
                                {name}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawing_has_every_input_once() {
        let mut drawn: Vec<u8> = drawing().iter().map(|d| d.0 as u8).collect();
        drawn.sort();
        assert_eq!(drawn, (1..=25).collect::<Vec<_>>());
    }

    #[test]
    fn curves_and_presets_are_valid() {
        assert!(CURVES.iter().all(|c| PadOptions { curve: c.1, ..Default::default() }.is_valid()));
        assert_eq!(CURVES[0].1, PadOptions::default().curve);
        for (name, _, list) in PRESETS {
            let (mut keys, mut inputs): (Vec<_>, Vec<_>) = list.iter().map(|p| (p.0, p.1 as u8)).unzip();
            for v in [keys.len(), inputs.len()] {
                assert_eq!(v, list.len());
            }
            keys.sort();
            keys.dedup();
            inputs.sort();
            inputs.dedup();
            assert_eq!((keys.len(), inputs.len()), (list.len(), list.len()), "{name}");
        }
    }
}
