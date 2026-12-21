use crate::{
    is_field, keys,
    state::use_app,
    ui::{keyboard::key_text, Keyboard, Segmented},
};
use heh_protocol::keycode;
use leptos::{ev, prelude::*};

#[component]
pub fn Keys() -> impl IntoView {
    let app = use_app();
    let picked = RwSignal::new(None::<u8>);
    let capture = RwSignal::new(false);
    let group = RwSignal::new(0u8);

    // Move on to the neighbour in reading order, so that a whole row can be typed in.
    let advance = move || {
        let session = app.session.get_untracked();
        let layout = app.layout.get_untracked();
        let Some(session) = session else { return };
        let mut order: Vec<_> = session.board.visible(&layout).collect();
        order.sort_by_key(|s| (s.y, s.x));
        let at = order.iter().position(|s| Some(s.key) == picked.get_untracked());
        picked.set(at.and_then(|i| order.get(i + 1)).map(|s| s.key));
    };
    let assign = move |code: u16| {
        if let Some(k) = picked.get_untracked() {
            app.set_keycode(app.layer.get_untracked(), k, code);
        }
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

    let current = move || {
        let (k, l) = (picked.get()? as usize, app.layer.get() as usize);
        app.profile.with(|p| p.keymap.get(l).and_then(|l| l.get(k)).copied())
    };
    let layers = move || (0..app.session().caps.layers).map(|l| (l, format!("{l}"))).collect::<Vec<_>>();
    let groups = move || keys::groups(&app.session().caps);
    let codes = move || {
        let all = groups();
        let list = all.get(group.get() as usize).map(|g| g.1.clone()).unwrap_or_default();
        list.into_iter()
            .map(|c| {
                view! {
                    <button
                        type="button"
                        class="code"
                        title=keys::long_name(c)
                        aria-pressed=move || (current() == Some(c)).to_string()
                        on:click=move |_| assign(c)
                    >
                        {if c == keycode::NO { "Nothing".into() } else { keys::name(c) }}
                    </button>
                }
            })
            .collect_view()
    };
    view! {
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
        <Keyboard
            mark=key_text(move |k| if picked.get() == Some(k) { "picked".into() } else { String::new() })
            on_key=Callback::new(move |k| picked.set((picked.get_untracked() != Some(k)).then_some(k)))
        />
        <Show
            when=move || picked.get().is_some()
            fallback=|| view! { <p class="empty">"Choose a key above to change what it does."</p> }
        >
            <section class="panel">
                <div class="tools">
                    <h2>{move || format!("Now: {}", current().map(keys::long_name).unwrap_or_default())}</h2>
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
                    <Show when=move || capture.get()>
                        <p class="hint">"Press the key you want here. The next key is chosen for you."</p>
                    </Show>
                </div>
                <div class="split">
                    <div class="list" role="tablist" aria-label="Kinds of keys">
                        {move || {
                            groups()
                                .into_iter()
                                .enumerate()
                                .map(|(i, (name, _))| {
                                    let i = i as u8;
                                    view! {
                                        <button
                                            type="button"
                                            role="tab"
                                            aria-selected=move || (group.get() == i).to_string()
                                            on:click=move |_| group.set(i)
                                        >
                                            {name}
                                        </button>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                    <div class="codes">{codes}</div>
                </div>
                <TapHold current=Signal::derive(move || current().unwrap_or(0)) assign=Callback::new(assign) />
            </section>
        </Show>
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
    let usage = move || match keycode::Keycode::from(current.get()) {
        keycode::Keycode::Key(u) => Some(u),
        keycode::Keycode::ModTap { usage, .. } | keycode::Keycode::LayerTap { usage, .. } => Some(usage),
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
