use crate::{
    is_field, keys,
    state::{use_app, App},
    ui::{
        keyboard::key_text,
        picture::{CapRows, Choice},
        Keyboard, Segmented,
    },
};
use heh_protocol::keycode::{self, Keycode, LayerOp};
use heh_protocol::KeyShape;
use leptos::{ev, prelude::*};

#[component]
pub fn Keys() -> impl IntoView {
    let app = use_app();
    let picked = RwSignal::new(None::<u8>);
    let capture = RwSignal::new(false);
    let group = RwSignal::new(keys::BASIC);
    let search = RwSignal::new(String::new());
    let looked_at = RwSignal::new(None::<u16>);

    // Move on to the neighbour in reading order, so that a whole row can be typed in.
    let advance = move || {
        let order = reading_order(app);
        let at = order.iter().position(|s| Some(s.key) == picked.get_untracked());
        picked.set(at.and_then(|i| order.get(i + 1)).map(|s| s.key));
    };
    let assign = move |code: u16| match picked.get_untracked() {
        Some(k) => app.set_keycode(app.layer.get_untracked(), k, code),
        None => app.fail("Choose a key on the board first."),
    };
    let listener = window_event_listener(ev::keydown, move |e| {
        if !capture.get_untracked() || picked.get_untracked().is_none() || is_field(e.target()) {
            return;
        }
        if let Some(u) = keys::usage_of(&e.code()) {
            e.prevent_default();
            assign(u as u16);
            advance();
        }
    });
    on_cleanup(move || listener.remove());

    let current = Memo::new(move |_| {
        let (k, l) = (picked.get()? as usize, app.layer.get() as usize);
        app.profile.with(|p| p.keymap.get(l).and_then(|l| l.get(k)).copied())
    });
    let layers = move || (0..app.session().caps.layers).map(|l| (l, format!("{l}"))).collect::<Vec<_>>();
    let groups = Memo::new(move |_| keys::groups(&app.session().caps));

    let code = move |c: u16| {
        let text = match c {
            keycode::NO => "Nothing".into(),
            keycode::TRANSPARENT => "As the layer below".into(),
            c => keys::name(c),
        };
        view! {
            <button
                type="button"
                class="code"
                aria-pressed=move || (current.get() == Some(c)).to_string()
                on:click=move |_| assign(c)
                on:pointerenter=move |_| looked_at.set(Some(c))
                on:pointerleave=move |_| looked_at.set(None)
                on:focus=move |_| looked_at.set(Some(c))
                on:blur=move |_| looked_at.set(None)
            >
                {text}
            </button>
        }
    };
    let drawn = move || {
        let (w, h) = keys::DRAWN_SIZE;
        let caps = keys::drawn()
            .into_iter()
            .map(|(usage, x, y, kw)| {
                let place = format!(
                    "left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%",
                    x / w * 100.0,
                    y / h * 100.0,
                    kw / w * 100.0,
                    100.0 / h
                );
                view! { <span style=place>{code(usage as u16)}</span> }
            })
            .collect_view();
        view! {
            <div class="codes">
                {code(keycode::NO)}
                {code(keycode::TRANSPARENT)}
            </div>
            <div class="scroll"><div class="drawn" style=format!("aspect-ratio:{w}/{h}")>{caps}</div></div>
        }
    };
    let codes = move || {
        let text = search.get();
        let list = if !text.trim().is_empty() {
            keys::search(&app.session().caps, &text)
        } else if group.get() == keys::BASIC {
            return drawn().into_any();
        } else {
            groups.get().into_iter().find(|g| g.0 == group.get()).map(|g| g.1).unwrap_or_default()
        };
        if list.is_empty() {
            return view! { <p class="hint">"No key does that. Try a shorter word."</p> }.into_any();
        }
        view! { <div class="codes">{list.into_iter().map(code).collect_view()}</div> }.into_any()
    };
    let explained = move || match looked_at.get().or(current.get()) {
        Some(c) => {
            let (name, what) = (keys::long_name(c), keys::describe(c));
            let what = if what == name { "Types itself".into() } else { what };
            view! { <b>{name}</b> {what} }.into_any()
        }
        None => "Point at a key below to see what it does.".into_any(),
    };
    view! {
        <Keyboard
            mark=key_text(move |k| if picked.get() == Some(k) { "picked".into() } else { String::new() })
            on_key=Callback::new(move |k| picked.set((picked.get_untracked() != Some(k)).then_some(k)))
        />
        <div class="tools">
            <span>"Layer"</span>
            <Segmented
                label="Layer"
                options=Signal::derive(layers)
                value=app.layer
                set=Callback::new(move |l| app.layer.set(l))
            />
            <p class="hint">"Layer 0 is always active. Reach the others with a layer key."</p>
        </div>
        <section class="panel">
            <div class="tools">
                <h2>
                    {move || match current.get() {
                        Some(c) => format!("Now: {}", keys::long_name(c)),
                        None => "Choose a key on the board".into(),
                    }}
                </h2>
                <Show when=move || picked.get().is_some()>
                    <button
                        type="button"
                        aria-pressed=move || capture.get().to_string()
                        on:click=move |e| {
                            capture.update(|c| *c = !*c);
                            // Otherwise space and enter would click this button again.
                            blur(e);
                        }
                    >
                        {move || if capture.get() { "Stop typing" } else { "Type to assign" }}
                    </button>
                </Show>
                <Show when=move || capture.get()>
                    <p class="hint">"Press the key you want here. The next key is chosen for you."</p>
                </Show>
                <input
                    type="search"
                    class="find"
                    placeholder="Search, for example copy or volume"
                    aria-label="Search for a key"
                    prop:value=search
                    on:input=move |e| search.set(event_target_value(&e))
                />
            </div>
            <div class="tabs" role="tablist" aria-label="Kinds of keys">
                {move || {
                    groups
                        .get()
                        .into_iter()
                        .map(|(name, _)| {
                            view! {
                                <button
                                    type="button"
                                    role="tab"
                                    aria-selected=move || (search.with(|s| s.trim().is_empty()) && group.get() == name).to_string()
                                    on:click=move |_| {
                                        search.set(String::new());
                                        group.set(name);
                                    }
                                >
                                    {name}
                                </button>
                            }
                        })
                        .collect_view()
                }}
            </div>
            <p class="explain hint">{explained}</p>
            {codes}
            <Show when=move || search.with(|s| s.trim().is_empty()) && group.get() == keys::SHORTCUT>
                <Combine assign=Callback::new(assign) />
            </Show>
            <TapHold current=Signal::derive(move || current.get().unwrap_or(0)) assign=Callback::new(assign) />
        </section>
        <Sets />
    }
}

/// The mounted keys, left to right and top to bottom.
fn reading_order(app: App) -> Vec<KeyShape> {
    let Some(session) = app.session.get_untracked() else { return Vec::new() };
    let layout = app.layout.get_untracked();
    let mut order: Vec<_> = session.board.visible(&layout).copied().collect();
    order.sort_by_key(|s| (s.y, s.x));
    order
}

/// Any modifiers with any key.
#[component]
fn Combine(assign: Callback<u16>) -> impl IntoView {
    let mods = RwSignal::new(1u8);
    let usage = RwSignal::new(4u16);
    let options = keys::drawn()
        .into_iter()
        .filter(|k| k.0 < 0xE0)
        .map(|k| {
            let u = k.0 as u16;
            view! { <option value=u selected=move || usage.get() == u>{keys::long_name(u)}</option> }
        })
        .collect_view();
    view! {
        <div class="tap-hold">
            <span>"Your own"</span>
            {keys::MODS
                .iter()
                .filter(|(m, _)| *m < 0x10)
                .map(|&(m, name)| {
                    view! {
                        <button
                            type="button"
                            class="code"
                            aria-pressed=move || (mods.get() & m != 0).to_string()
                            on:click=move |_| mods.update(|v| *v ^= m)
                        >
                            {name}
                        </button>
                    }
                })
                .collect_view()}
            <select aria-label="Key" on:change=move |e| usage.set(event_target_value(&e).parse().unwrap_or(4))>{options}</select>
            <button
                type="button"
                class="primary"
                disabled=move || mods.get() == 0
                on:click=move |_| assign.run(keycode::shortcut(mods.get_untracked(), usage.get_untracked() as u8))
            >
                "Assign"
            </button>
        </div>
    }
}

/// The last keys of the main block in the bottom row and the row above it,
/// from the right. Arrows that stand apart do not belong to the block.
fn corner(order: &[KeyShape]) -> Option<(Vec<u8>, u8)> {
    let bottom = order.iter().map(|s| s.y).max()?;
    let block = |y: u16| {
        let row: Vec<_> = order.iter().filter(|s| s.y == y).collect();
        let mut end = row.iter().position(|s| s.w == row.iter().map(|s| s.w).max().unwrap_or(0))?;
        while let Some(next) = row.get(end + 1) {
            // A blocker instead of a key leaves room for one.
            if !matches!(next.x - row[end].x - row[end].w as u16, 0 | 16) {
                break;
            }
            end += 1;
        }
        Some(row[..=end].iter().rev().map(|s| s.key).collect::<Vec<_>>())
    };
    let above = order.iter().map(|s| s.y).filter(|y| *y < bottom).max()?;
    let (low, high) = (block(bottom)?, block(above)?);
    (low.len() >= 3).then_some((low, *high.first()?))
}

/// Five letters of the upper and of the middle row, in the order of
/// `keys::ALPHABETS`. Marked are those that are not where QWERTY has them.
const HOME_ROWS: [&[&[(&str, bool)]]; 4] = [
    &[
        &[("Q", false), ("W", false), ("E", false), ("R", false), ("T", false)],
        &[("A", false), ("S", false), ("D", false), ("F", false), ("G", false)],
    ],
    &[
        &[("'", true), (",", true), (".", true), ("P", true), ("Y", true)],
        &[("A", false), ("O", true), ("E", true), ("U", true), ("I", true)],
    ],
    &[
        &[("Q", false), ("W", false), ("F", true), ("P", true), ("G", true)],
        &[("A", false), ("R", true), ("S", true), ("T", true), ("D", true)],
    ],
    &[
        &[("Q", false), ("W", false), ("F", true), ("P", true), ("B", true)],
        &[("A", false), ("R", true), ("S", true), ("T", true), ("G", false)],
    ],
];

/// Changes to many keys at once, all on layer 0.
#[component]
fn Sets() -> impl IntoView {
    let app = use_app();
    let base = move || app.profile.with(|p| p.keymap.first().cloned().unwrap_or_default());
    let set = move |k: u8, code: u16| app.set_keycode(0, k, code);
    let swapped = |code: u16| match code {
        0xE2 => 0xE3,
        0xE3 => 0xE2,
        0xE6 => 0xE7,
        0xE7 => 0xE6,
        c => c,
    };
    let mac = move |_| {
        for (k, c) in (0u8..).zip(untrack(base)).filter(|(_, c)| swapped(*c) != *c) {
            set(k, swapped(c));
        }
        app.say("Alt and Win have changed places");
    };
    let arrows = move |_| {
        let Some((low, up)) = corner(&reading_order(app)) else {
            return app.fail("This keyboard has no room for that.");
        };
        for (k, code) in [(up, 0x52), (low[0], 0x4F), (low[1], 0x51), (low[2], 0x50)] {
            set(k, code);
        }
        app.say("Arrows are at the bottom right");
    };
    let layer_key = move |_| {
        let Some((low, _)) = corner(&reading_order(app)) else {
            return app.fail("This keyboard has no room for that.");
        };
        set(low[1], keycode::layer(LayerOp::Momentary, 1));
        app.say("The key left of the last one opens layer 1");
    };
    // The 35 keys that alphabets disagree on, where they are now.
    let letters = move || -> Vec<(u8, u8)> {
        app.layout.track();
        let base = base();
        let has = |c: u16| keys::ALPHABETS[0].1.iter().any(|l| *l as u16 == c);
        let of = |s: &KeyShape| base.get(s.key as usize).copied().unwrap_or(0);
        reading_order(app).iter().filter(|s| has(of(s))).map(|s| (s.key, of(s) as u8)).collect()
    };
    let write = move |(name, wanted): (&'static str, [u8; 35])| {
        let now = untrack(letters);
        if now.len() != wanted.len() {
            return app.fail("Some letters are missing on layer 0, or there twice.");
        }
        for ((k, _), new) in now.into_iter().zip(wanted).filter(|((_, old), new)| old != new) {
            set(k, new as u16);
        }
        app.say(format!("Letters are {name}"));
    };
    let has_layers = move || app.session().caps.layers > 1;
    view! {
        <section class="panel">
            <h2>"Many keys at once"</h2>
            <div class="presets">
                <button type="button" class="entry" on:click=mac>
                    <CapRows rows=&[&[("Ctrl", false), ("Win", false), ("Alt", false)], &[("Ctrl", false), ("Alt", true), ("Win", true)]] />
                    <b>"Swap Alt and Win"</b>
                    <span>"The order of a Mac keyboard. Once more puts them back."</span>
                </button>
                <button type="button" class="entry" on:click=arrows>
                    <CapRows rows=&[&[("Enter", false), ("Up", true)], &[("Left", true), ("Down", true), ("Right", true)]] />
                    <b>"Arrows at the bottom right"</b>
                    <span>"Right Shift and the last three keys of the bottom row."</span>
                </button>
                <Show when=has_layers>
                    <button type="button" class="entry" on:click=layer_key>
                        <CapRows rows=&[&[("R Shift", false)], &[("R Alt", false), ("Fn 1", true), ("R Ctrl", false)]] />
                        <b>"Put the layer key back"</b>
                        <span>"On the second to last key of the bottom row."</span>
                    </button>
                </Show>
            </div>
            <h3>"Letters as"</h3>
            <div class="presets" role="radiogroup" aria-label="Letters as">
                {keys::ALPHABETS
                    .iter()
                    .zip(HOME_ROWS)
                    .map(|(&a, rows)| {
                        let chosen = Signal::derive(move || letters().iter().map(|l| l.1).eq(a.1));
                        view! {
                            <Choice name=a.0 chosen choose=Callback::new(move |()| write(a))><CapRows rows /></Choice>
                        }
                    })
                    .collect_view()}
            </div>
        </section>
    }
}

fn blur(e: ev::MouseEvent) {
    use wasm_bindgen::JsCast;
    if let Some(b) = e.current_target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
        let _ = b.blur();
    }
}

/// Turn a plain key into "tap for the key, hold for a modifier or layer".
#[component]
fn TapHold(#[prop(into)] current: Signal<u16>, assign: Callback<u16>) -> impl IntoView {
    let app = use_app();
    let usage = move || match Keycode::from(current.get()) {
        Keycode::Key(u) => Some(u),
        Keycode::ModTap { usage, .. } | Keycode::LayerTap { usage, .. } => Some(usage),
        _ => None,
    };
    let button = move |text: String, make: Box<dyn Fn(u8) -> u16 + Send + Sync>| {
        let make = std::sync::Arc::new(make);
        let on = make.clone();
        view! {
            <button
                type="button"
                class="code"
                aria-pressed=move || (usage().map(|u| on(u)) == Some(current.get())).to_string()
                on:click=move |_| {
                    if let Some(u) = usage() {
                        assign.run(make(u))
                    }
                }
            >
                {text}
            </button>
        }
    };
    view! {
        <Show when=move || usage().is_some_and(|u| u < 0xE0)>
            <div class="tap-hold">
                <span>{move || format!("Tap for {}, hold for", usage().map(|u| keys::name(u as u16)).unwrap_or_default())}</span>
                {button("Nothing else".into(), Box::new(|u| u as u16))}
                {keys::MODS
                    .iter()
                    .map(|&(m, n)| button(n.to_string(), Box::new(move |u| keycode::mod_tap(m, u))))
                    .collect_view()}
                {move || {
                    (1..app.session().caps.layers)
                        .map(|l| button(format!("Layer {l}"), Box::new(move |u| keycode::layer_tap(l, u))))
                        .collect_view()
                }}
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heh_protocol::NONE;

    fn row(y: u16, keys: &[(u16, u8)]) -> Vec<KeyShape> {
        let shape = |(i, &(x, w)): (usize, &(u16, u8))| KeyShape {
            key: y as u8 + i as u8,
            led: NONE,
            x,
            y,
            w,
            h: 16,
            group: NONE,
            choices: 0,
            flags: 0,
        };
        keys.iter().enumerate().map(shape).collect()
    }

    #[test]
    fn the_corner_is_found_with_and_without_blockers() {
        let above = row(16, &[(0, 36), (36, 16), (52, 44), (120, 16)]);
        // Space, three keys, then arrows that stand apart.
        let full = [above.clone(), row(32, &[(0, 20), (20, 100), (120, 20), (140, 20), (160, 20), (184, 16)])].concat();
        assert_eq!(corner(&full), Some((vec![36, 35, 34, 33, 32], 18)));
        // The middle one is a blocker.
        let wkl = [above, row(32, &[(0, 24), (40, 112), (152, 24), (192, 24), (220, 16)])].concat();
        assert_eq!(corner(&wkl), Some((vec![35, 34, 33, 32], 18)));
        assert_eq!(corner(&row(0, &[(0, 16)])), None);
    }
}
