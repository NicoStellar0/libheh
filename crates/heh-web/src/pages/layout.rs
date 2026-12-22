use crate::{
    state::use_app,
    ui::{keyboard::layer_legend, Keyboard},
};
use heh_protocol::{keycode::Keycode, AdvancedKind, KeyShape};
use leptos::prelude::*;

#[component]
pub fn Layout() -> impl IntoView {
    let app = use_app();
    let groups = move || {
        let session = app.session();
        let groups = &session.board.groups;
        groups
            .iter()
            .enumerate()
            .map(|(g, group)| {
                let set = move |step: i32, count: usize| {
                    let now = app.layout.with_untracked(|l| l.get(g).copied().unwrap_or(0)) as i32;
                    app.set_layout(g as u8, (now + step).rem_euclid(count as i32) as u8);
                };
                let count = group.choices.len();
                let choices = group
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(c, name)| {
                        let chosen = move || app.layout.with(|l| l.get(g).copied().unwrap_or(0)) as usize == c;
                        view! {
                            <button
                                type="button"
                                role="radio"
                                class="choice"
                                aria-checked=move || chosen().to_string()
                                on:click=move |_| app.set_layout(g as u8, c as u8)
                                on:keydown=move |e| {
                                    let step = match e.key().as_str() {
                                        "ArrowRight" | "ArrowDown" => 1,
                                        "ArrowLeft" | "ArrowUp" => -1,
                                        _ => return,
                                    };
                                    e.prevent_default();
                                    set(step, count);
                                }
                            >
                                <Caps shapes=session.board.shapes.clone() group=g as u8 choice=c as u8 />
                                <span>{name.clone()}</span>
                            </button>
                        }
                    })
                    .collect_view();
                view! {
                    <div class="layout-group">
                        <h2>{group.name.clone()}</h2>
                        <div role="radiogroup" aria-label=group.name.clone()>{choices}</div>
                    </div>
                }
            })
            .collect_view()
    };
    let stranded = move || {
        let layout = app.layout.get();
        let session = app.session();
        app.profile.with(|p| {
            let opens = |k: u8| {
                let base = p.keymap.first().and_then(|l| l.get(k as usize)).copied().unwrap_or(0);
                opens_layer(base)
                    || p.advanced.iter().filter(|a| (a.layer, a.key) == (0, k)).any(|a| match a.kind {
                        AdvancedKind::ModTap { tap, hold, .. } => opens_layer(tap) || opens_layer(hold),
                        AdvancedKind::Toggle { code, .. } => opens_layer(code),
                        _ => false,
                    })
            };
            let mounted = session.board.visible(&layout).any(|s| opens(s.key));
            !mounted && session.board.shapes.iter().any(|s| opens(s.key))
        })
    };
    view! {
        <Keyboard />
        <section class="panel">
            <div class="layout-groups">{groups}</div>
            <Show when=stranded>
                <p class="warning">
                    "No key in this layout opens the other layers any more. Give one of the remaining keys a layer key on the Keys page."
                </p>
            </Show>
        </section>
    }
}

/// The caps of one choice, all choices of a group at the same scale. Where the
/// others have a key and this one does not, there is a blank.
#[component]
fn Caps(shapes: Vec<KeyShape>, group: u8, choice: u8) -> impl IntoView {
    let app = use_app();
    let (all, rest): (Vec<_>, Vec<_>) = shapes.into_iter().partition(|s| s.group == group);
    let left = all.iter().map(|s| s.x).min().unwrap_or(0);
    let top = all.iter().map(|s| s.y).min().unwrap_or(0);
    let right = all.iter().map(|s| s.x + s.w as u16).max().unwrap_or(16);
    let bottom = all.iter().map(|s| s.y + s.h as u16).max().unwrap_or(16);
    // Keys between those of the group, so that it is clear where these are.
    let inside = |s: &KeyShape| s.x >= left && s.y >= top && s.x + s.w as u16 <= right && s.y + s.h as u16 <= bottom;
    let rest: Vec<_> = rest.into_iter().filter(|s| inside(s)).collect();
    let around = move || {
        let layout = app.layout.get();
        rest.iter()
            .filter(|s| s.visible(&layout))
            .map(|s| view! { <rect x=s.x as f32 + 0.6 y=s.y as f32 + 0.6 width=s.w as f32 - 1.2 height=s.h as f32 - 1.2 /> })
            .collect_view()
    };
    let notch = if all.iter().any(|s| s.flags & KeyShape::ISO_ENTER != 0) { 4 } else { 0 };
    let (here, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| s.choices & 1 << choice != 0);
    let apart = |a: &KeyShape, b: &KeyShape| {
        a.x + a.w as u16 <= b.x || b.x + b.w as u16 <= a.x || a.y + a.h as u16 <= b.y || b.y + b.h as u16 <= a.y
    };
    let blanks: Vec<_> = others.into_iter().filter(|o| here.iter().all(|s| apart(o, s))).collect();
    let cap = move |s: KeyShape, blank: bool| {
        let (x, y, w, h) = (s.x as f32 + 0.6, s.y as f32 + 0.6, s.w as f32 - 1.2, s.h as f32 - 1.2);
        let path = if s.flags & KeyShape::ISO_ENTER != 0 {
            format!("M{} {y}h{}v{h}h-{w}v-{}h-4z", x - 4.0, w + 4.0, h - 14.8)
        } else {
            format!("M{x} {y}h{w}v{h}h-{w}z")
        };
        let step = (s.flags & KeyShape::STEPPED != 0).then(|| view! { <path d=format!("M{} {y}v{h}", x + 19.4) /> });
        let text = move || {
            let text = layer_legend(app, s.key);
            // A name that would run over the edge says less than none.
            let fits = text.chars().count() as f32 * 2.15 <= w - 3.0;
            if fits && !blank {
                text
            } else {
                String::new()
            }
        };
        view! {
            <g class:blank=blank>
                <path d=path />
                {step}
                <text x=x + 3.0 y=y + 6.0>{text}</text>
            </g>
        }
    };
    let (width, height) = (right - left + notch, bottom - top);
    view! {
        <svg
            class="caps"
            aria-hidden="true"
            viewBox=format!("{} {} {} {}", left as f32 - notch as f32, top, width, height)
            style=format!("width:{:.2}em", width as f32 / 7.0)
        >
            {around}
            {here.into_iter().map(|s| cap(s, false)).collect_view()}
            {blanks.into_iter().map(|s| cap(s, true)).collect_view()}
        </svg>
    }
}

fn opens_layer(code: u16) -> bool {
    matches!(Keycode::from(code), Keycode::Layer(_, 1..) | Keycode::LayerTap { layer: 1.., .. })
}
