mod config;
mod keys;
mod link;
mod pages;
mod state;
mod switches;
mod ui;

use leptos::{ev, prelude::*};
use state::{App, LinkState, Page};
use wasm_bindgen::JsCast;

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(Root);
}

/// Whether the event belongs to a form control that needs its keys itself.
pub fn is_field(target: Option<web_sys::EventTarget>) -> bool {
    target.and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|e| {
        matches!(e.tag_name().as_str(), "TEXTAREA" | "SELECT")
            || e.matches("input:not([type=range]):not([type=checkbox])").unwrap_or(false)
    })
}

/// The visitor's own keyboard plays the simulated one.
fn play_with_own_keyboard(app: App) {
    let find = move |code: &str| {
        let usage = keys::usage_of(code)? as u16;
        let session = app.session.get_untracked()?;
        let layout = app.layout.get_untracked();
        app.profile.with_untracked(|p| {
            let base = p.keymap.first()?;
            session.board.visible(&layout).map(|s| s.key).find(|k| base.get(*k as usize) == Some(&usage))
        })
    };
    window_event_listener(ev::keydown, move |e| {
        if app.link.get_untracked() == LinkState::Usb || e.repeat() || is_field(e.target()) {
            return;
        }
        if let Some(k) = find(&e.code()) {
            app.sim_press(k, 1.0);
        }
    });
    window_event_listener(ev::keyup, move |e| {
        if let Some(k) = find(&e.code()) {
            app.sim_press(k, 0.0);
        }
    });
    window_event_listener(ev::blur, move |_| app.sim_release_all());
}

/// Settings in the address stay in the browser: servers never see that part.
fn take_shared(app: App, hash: &str) -> bool {
    let code = hash.strip_prefix(pages::SHARED);
    if let Some(code) = code {
        app.shared.set(code.into());
    }
    code.is_some()
}

#[component]
fn Root() -> impl IntoView {
    let app = App::new();
    provide_context(app);
    let hash = window().location().hash().unwrap_or_default();
    take_shared(app, &hash);
    let page = match hash.as_str() {
        "#demo" => Page::Keys,
        _ if app.shared.with_untracked(|s| !s.is_empty()) => Page::Settings,
        _ => Page::Landing,
    };
    app.start_demo(page);
    if page == Page::Landing {
        app.reconnect_remembered();
    }
    // A link opened in a tab that already shows this page.
    window_event_listener(ev::hashchange, move |_| {
        if take_shared(app, &window().location().hash().unwrap_or_default()) {
            app.page.set(Page::Settings);
        }
    });
    state::watch_usb(app);
    play_with_own_keyboard(app);
    ui::keyboard::start_painting(app);

    view! {
        {move || match app.page.get() {
            Page::Landing => view! { <pages::Landing /> }.into_any(),
            _ => view! { <Shell /> }.into_any(),
        }}
        {move || {
            app.updating
                .get()
                .map(|done| {
                    view! {
                        <div class="toast-area">
                            <div class="toast">
                                {format!("Installing firmware, {:.0} %. Do not unplug the keyboard.", done * 100.0)}
                                <progress max="1" value=done.to_string()></progress>
                            </div>
                        </div>
                    }
                })
        }}
        <div class="toast-area" role="status" aria-live="polite">
            {move || app.toast.get().map(|t| view! { <p class="toast" class:error=t.error>{t.text}</p> })}
        </div>
    }
}

const NAV: &[(Page, &str)] = &[
    (Page::Keys, "Keys"),
    (Page::Actuation, "Actuation"),
    (Page::Behaviour, "Key behaviour"),
    (Page::Macros, "Macros"),
    (Page::Lighting, "Lighting"),
    (Page::Calibration, "Calibration"),
    (Page::Test, "Test"),
    (Page::Layout, "Layout"),
    (Page::Settings, "Settings"),
];

#[component]
fn Shell() -> impl IntoView {
    let app = state::use_app();
    let profiles = move || {
        let n = app.session().caps.profiles;
        (0..n).map(|p| (p, format!("{}", p + 1))).collect::<Vec<_>>()
    };
    let named = move || (0..app.session().caps.profiles).any(|p| app.profile_name(p).is_some());
    let nav = move || {
        let session = app.session();
        NAV.iter()
            .filter(|(p, _)| session.offers(*p))
            .map(|&(p, name)| {
                view! {
                    <button
                        type="button"
                        aria-current=move || (app.page.get() == p).then_some("page")
                        on:click=move |_| app.page.set(p)
                    >
                        {name}
                    </button>
                }
            })
            .collect_view()
    };
    view! {
        <header class="bar" inert=move || app.updating.get().is_some()>
            <button type="button" class="name" on:click=move |_| app.disconnect() title="Leave and go to the start page">
                {move || app.session().board.name.clone()}
            </button>
            <Show when=move || app.is_demo()>
                <DemoLeds />
            </Show>
            <Show when=move || { app.session().caps.profiles > 1 }>
                <div class="bar-group">
                    <span>"Profile"</span>
                    <Show
                        when=named
                        fallback=move || {
                            view! {
                                <ui::Segmented
                                    label="Profile"
                                    options=Signal::derive(profiles)
                                    value=Signal::derive(move || app.settings.get().profile)
                                    set=Callback::new(move |p| app.select_profile(p))
                                />
                            }
                        }
                    >
                        <select
                            aria-label="Profile"
                            on:change=move |e| if let Ok(p) = event_target_value(&e).parse() { app.select_profile(p) }
                        >
                            {move || {
                                profiles()
                                    .into_iter()
                                    .map(|(p, n)| {
                                        let name = app.profile_name(p).unwrap_or(format!("Profile {n}"));
                                        view! { <option value=p selected=move || app.settings.get().profile == p>{name}</option> }
                                    })
                                    .collect_view()
                            }}
                        </select>
                    </Show>
                </div>
            </Show>
            <div class="bar-group end">
                <Show when=move || app.dirty.get()>
                    <button type="button" class="quiet" on:click=move |_| app.discard()>"Discard"</button>
                    <button type="button" class="primary" on:click=move |_| app.save()>"Save to keyboard"</button>
                </Show>
                <Show when=move || app.is_demo()>
                    <button type="button" on:click=move |_| app.connect()>"Connect keyboard"</button>
                </Show>
            </div>
        </header>
        <div class="shell" class:busy=app.busy inert=move || app.updating.get().is_some()>
            <nav aria-label="Sections">{nav}</nav>
            <main>
                {move || match app.page.get() {
                    Page::Landing => ().into_any(),
                    Page::Keys => view! { <pages::Keys /> }.into_any(),
                    Page::Actuation => view! { <pages::Actuation /> }.into_any(),
                    Page::Behaviour => view! { <pages::Behaviour /> }.into_any(),
                    Page::Macros => view! { <pages::Macros /> }.into_any(),
                    Page::Lighting => view! { <pages::Lighting /> }.into_any(),
                    Page::Calibration => view! { <pages::Calibration /> }.into_any(),
                    Page::Test => view! { <pages::Tester /> }.into_any(),
                    Page::Layout => view! { <pages::Layout /> }.into_any(),
                    Page::Settings => view! { <pages::Settings /> }.into_any(),
                }}
            </main>
        </div>
    }
}

/// The page only shows what a keyboard has. This lets visitors see that.
#[component]
fn DemoLeds() -> impl IntoView {
    let app = state::use_app();
    let options = [
        ("Per-key and underglow", (true, true)),
        ("Per-key", (true, false)),
        ("Underglow", (false, true)),
        ("None", (false, false)),
    ];
    view! {
        <label class="bar-group">
            <span class="demo">"Demo board with LEDs:"</span>
            <select on:change=move |e| {
                let i: usize = event_target_value(&e).parse().unwrap_or(0);
                app.set_demo_leds(options[i.min(3)].1);
            }>
                {options
                    .iter()
                    .enumerate()
                    .map(|(i, (name, leds))| {
                        let leds = *leds;
                        view! { <option value=i selected=move || app.demo_leds.get() == leds>{*name}</option> }
                    })
                    .collect_view()}
            </select>
        </label>
    }
}
