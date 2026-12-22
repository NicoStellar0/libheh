mod config;
mod keys;
mod link;
mod pages;
mod probe;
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

/// `#manual`, or one chapter of it.
fn take_chapter(app: App, hash: &str) -> bool {
    let chapter = hash.strip_prefix('#').filter(|h| *h == "manual" || h.starts_with(pages::CHAPTER));
    if let Some(chapter) = chapter {
        app.chapter.set(chapter.strip_prefix(pages::CHAPTER).unwrap_or_default().into());
    }
    chapter.is_some()
}

#[component]
fn Root() -> impl IntoView {
    let app = App::new();
    provide_context(app);
    let hash = window().location().hash().unwrap_or_default();
    take_shared(app, &hash);
    let page = match hash.as_str() {
        "#demo" => Page::Keys,
        "#flash" => Page::Firmware,
        _ if take_chapter(app, &hash) => Page::Manual,
        _ if app.shared.with_untracked(|s| !s.is_empty()) => Page::Settings,
        _ => Page::Landing,
    };
    app.start_demo(page);
    if page == Page::Landing {
        app.reconnect_remembered();
    }
    // A link opened in a tab that already shows this page.
    window_event_listener(ev::hashchange, move |_| {
        let hash = window().location().hash().unwrap_or_default();
        let page = match hash.as_str() {
            _ if take_shared(app, &hash) => Page::Settings,
            _ if take_chapter(app, &hash) => Page::Manual,
            "#flash" => Page::Firmware,
            _ => return,
        };
        // Setting it draws the page anew, even if it is the same.
        if app.page.get_untracked() != page {
            app.page.set(page);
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
                .map(|(what, done)| {
                    view! {
                        <div class="toast-area">
                            <div class="toast">
                                {format!("{what}, {:.0} %. Do not unplug the keyboard.", done * 100.0)}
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

struct Section {
    page: Page,
    name: &'static str,
    about: &'static str,
    /// Path of an icon in a box of 20.
    icon: &'static str,
}

impl Section {
    /// The chapter of the manual has the same name.
    fn chapter(&self) -> String {
        self.name.to_lowercase().replace(' ', "-")
    }
}

const fn section(page: Page, name: &'static str, about: &'static str, icon: &'static str) -> Section {
    Section { page, name, about, icon }
}

#[rustfmt::skip]
const NAV: &[(&str, &[Section])] = &[
    ("Typing", &[
        section(Page::Keys, "Keys", "Choose a key on the board, then what it does.",
            "M3.5 5.5h13a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-13a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1zM5.7 8.5h.01M8.6 8.5h.01M11.4 8.5h.01M14.3 8.5h.01M7 11.6h6"),
        section(Page::Actuation, "Actuation", "How far a key has to go down before it counts, and when it lets go again.",
            "M10 2.5v9.5M6.3 8.4 10 12l3.7-3.6M3.5 16.5h13"),
        section(Page::Behaviour, "Key behaviour", "Keys that limit each other or do more than one job.",
            "M2.5 10h5l4-5h6M7.5 10l4 5h6M15 2.6 17.5 5 15 7.4M15 12.6l2.5 2.4-2.5 2.4"),
        section(Page::Macros, "Macros", "Sequences of keys that a single one plays.",
            "M3 5.5h9M3 10h5.5M3 14.5h5.5M12.5 9.5v6.6l5-3.3z"),
        section(Page::Controller, "Controller", "Keys as an Xbox controller. How deep you press is how far the stick goes.",
            "M6.2 5.5h7.6a4 4 0 0 1 3.9 3.3l.7 3.8a2.1 2.1 0 0 1-3.8 1.5l-1.3-1.8H6.7l-1.3 1.8a2.1 2.1 0 0 1-3.8-1.5l.7-3.8a4 4 0 0 1 3.9-3.3zM6.8 7.6v2.8M5.4 9h2.8M12.4 9.9h.01M14.4 8.1h.01"),
    ]),
    ("Light", &[
        section(Page::Lighting, "Lighting", "Effects, painted colours and games on the LEDs.",
            "M10 2.5a5.2 5.2 0 0 0-3 9.4c.6.5.9 1.1.9 1.8h4.2c0-.7.3-1.3.9-1.8a5.2 5.2 0 0 0-3-9.4zM8.2 16.8h3.6"),
        section(Page::Indicators, "Indicators", "Keys that light up while a lock, a macro or another layer is on.",
            "M4.5 3.5h11a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1v-11a1 1 0 0 1 1-1zM7.5 7.2a.6.6 0 1 0 .01 0M10.5 7.2h3"),
    ]),
    ("Board", &[
        section(Page::Switches, "Switches", "Which switches you have mounted. Their magnets turn the signal into millimetres.",
            "M4 3.5h12v13H4zM7.2 7h5.6v5.6H7.2zM10 8.3v3M8.5 9.8h3M7.5 14.7h5"),
        section(Page::Calibration, "Calibration", "Teaches the keyboard where each of its keys rests and ends.",
            "M10 2.5v3.2M10 14.3v3.2M2.5 10h3.2M14.3 10h3.2M10 5.7a4.3 4.3 0 1 0 0 8.6 4.3 4.3 0 0 0 0-8.6z"),
        section(Page::Test, "Test", "What arrives at the computer, and how well each key measures.",
            "M2.5 10H6l2.2-5.5 3.6 11L14 10h3.5"),
        section(Page::Layout, "Layout", "The keys you have mounted. All other positions stay silent.",
            "M3 3.5h6v5.2H3zM12 3.5h5v5.2h-5zM3 11.5h10v5H3zM16 11.5h1v5h-1z"),
        section(Page::Settings, "Settings", "Polling, dead zones and profiles.",
            "M2.5 6h8.2M14.8 6h2.7M2.5 14h2.7M9.3 14h8.2M12.7 3.9a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2zM7.2 11.9a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2z"),
        section(Page::Firmware, "Firmware", "New versions, and a way back for a keyboard whose firmware does not work.",
            "M7 7h6v6H7zM8.5 3.5V7M11.5 3.5V7M8.5 13v3.5M11.5 13v3.5M3.5 8.5H7M3.5 11.5H7M13 8.5h3.5M13 11.5h3.5"),
    ]),
    ("Help", &[
        section(Page::Manual, "Manual", "Everything the keyboard and this page can do.",
            "M10 5.4C8.2 4.2 5.8 3.9 3 4v11.3c2.8-.1 5.2.2 7 1.4 1.8-1.2 4.2-1.5 7-1.4V4c-2.8-.1-5.2.2-7 1.4zM10 5.4v11.3"),
    ]),
];

/// A keycap from above.
#[component]
pub fn Mark() -> impl IntoView {
    view! {
        <svg class="logo" viewBox="0 0 24 24" aria-hidden="true">
            <rect x="1" y="1" width="22" height="22" rx="5" />
            <path d="M7.5 6.5v9M16.5 6.5v9M7.5 11h9" />
        </svg>
    }
}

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
            .map(|(group, sections)| {
                let items = sections
                    .iter()
                    .filter(|s| session.offers(s.page))
                    .map(|s| {
                        view! {
                            <button
                                type="button"
                                aria-current=move || (app.page.get() == s.page).then_some("page")
                                on:click=move |_| app.page.set(s.page)
                            >
                                <svg class="icon" viewBox="0 0 20 20" aria-hidden="true"><path d=s.icon /></svg>
                                {s.name}
                            </button>
                        }
                    })
                    .collect_view();
                (!items.is_empty()).then(|| view! { <div class="nav-group"><p>{*group}</p>{items}</div> })
            })
            .collect_view()
    };
    let here = move || NAV.iter().flat_map(|g| g.1).find(|s| s.page == app.page.get());
    let device = move || {
        let session = app.session();
        let [a, b, c] = session.hello.firmware;
        let rate = app.settings.get().polling.hz() / 1000;
        view! {
            <div class="device" class:demo-board=app.is_demo()>
                <p>{if app.is_demo() { "Demo, nothing connected" } else { "Connected by USB" }}</p>
                <p>
                    {if session.recovery() {
                        "Recovery mode".to_string()
                    } else {
                        format!("Firmware {a}.{b}.{c}, {rate} kHz")
                    }}
                </p>
            </div>
        }
    };
    view! {
        <header class="bar" inert=move || app.updating.get().is_some()>
            <button type="button" class="name" on:click=move |_| app.disconnect() title="Leave and go to the start page">
                <Mark />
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
            <nav aria-label="Sections">{nav}{device}</nav>
            <main>
                {move || {
                    here().map(|s| {
                        let help = (s.page != Page::Manual).then(|| {
                            let open = move |_| app.read_manual(&s.chapter());
                            view! { <button type="button" class="quiet" on:click=open>"Read the manual"</button> }
                        });
                        view! {
                            <header class="title">
                                <h1>{s.name}</h1>
                                <p>{s.about}</p>
                                {help}
                            </header>
                        }
                    })
                }}
                {move || match app.page.get() {
                    Page::Landing => ().into_any(),
                    Page::Keys => view! { <pages::Keys /> }.into_any(),
                    Page::Actuation => view! { <pages::Actuation /> }.into_any(),
                    Page::Behaviour => view! { <pages::Behaviour /> }.into_any(),
                    Page::Macros => view! { <pages::Macros /> }.into_any(),
                    Page::Controller => view! { <pages::Controller /> }.into_any(),
                    Page::Indicators => view! { <pages::Indicators /> }.into_any(),
                    Page::Lighting => view! { <pages::Lighting /> }.into_any(),
                    Page::Switches => view! { <pages::Switches /> }.into_any(),
                    Page::Calibration => view! { <pages::Calibration /> }.into_any(),
                    Page::Test => view! { <pages::Tester /> }.into_any(),
                    Page::Layout => view! { <pages::Layout /> }.into_any(),
                    Page::Settings => view! { <pages::Settings /> }.into_any(),
                    Page::Firmware => view! { <pages::Firmware /> }.into_any(),
                    Page::Manual => view! { <pages::Manual /> }.into_any(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_its_chapter() {
        for s in NAV.iter().flat_map(|g| g.1).filter(|s| s.page != Page::Manual) {
            assert!(pages::has_chapter(&s.chapter()), "{}", s.name);
        }
    }
}
