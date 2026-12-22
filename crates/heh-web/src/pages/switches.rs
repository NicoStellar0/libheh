//! Which switches the board has: the list with a picture of each, and the
//! keys they sit under.

use super::calibration::{median, visible};
use crate::{
    config::{REPOSITORY, SWITCH_REQUEST_EMAIL},
    state::{use_app, App},
    switches::{self, Look, Shape, Switch, Tone},
    ui::{keyboard::key_text, Keyboard, Segmented},
};
use heh_protocol::Calibration as Cal;
use leptos::prelude::*;

const FILTERS: [&str; 4] = ["Maker", "Colour", "Travel", "Curve"];
/// Lower and upper end in mm.
const TRAVELS: [(&str, f64, f64); 4] = [
    ("Under 3.4 mm", 0.0, 3.4),
    ("3.4 to 3.5 mm", 3.4, 3.55),
    ("3.6 to 3.9 mm", 3.55, 3.95),
    ("4 mm and more", 3.95, 99.0),
];

/// A switch from above, in its own colours.
#[component]
fn Picture(look: Option<Look>) -> impl IntoView {
    let look = look.unwrap_or_default();
    let part = |p: Option<switches::Part>, name: &str| match p {
        None => String::new(),
        Some(p) => format!("--{name}:{};", p.css()),
    };
    let style = format!("{}{}{}", part(look.top, "top"), part(look.stem, "stem"), part(look.bottom, "bottom"));
    let cross = "M29.6 25h4.8v4.6H39v4.8h-4.6V39h-4.8v-4.6H25v-4.8h4.6z";
    let body = if look.shape == Shape::Ufo {
        view! {
            <circle class="bottom" cx="32" cy="32" r="27" />
            <circle class="top" cx="32" cy="32" r="23.5" />
            <path class="hole" d="M22 13.5q10-4.5 20 0l-2.5 5h-15zM22 50.5q10 4.5 20 0l-2.5-5h-15zM13.5 22q-4.5 10 0 20l5-2.5v-15zM50.5 22q4.5 10 0 20l-5-2.5v-15z" />
        }
            .into_any()
    } else {
        view! {
            <path class="bottom" d="M9 5h11v3h24V5h11a3 3 0 0 1 3 3v11h-2v26h2v11a3 3 0 0 1-3 3H44v-3H20v3H9a3 3 0 0 1-3-3V45h2V19H6V8a3 3 0 0 1 3-3z" />
            <path class="top" d="M14.5 9.5h35a3 3 0 0 1 3 3v39a3 3 0 0 1-3 3h-35a3 3 0 0 1-3-3v-39a3 3 0 0 1 3-3z" />
            <path class="roof" d="M18 15h28v31H18z" />
            <path class="window" d="M21 48.2h22v3.6H21z" />
        }
            .into_any()
    };
    let stem = match look.shape {
        Shape::Cross => view! {
            <path class="stem" d="M21.5 23.5h21v17h-21z" />
            <path class="raised" d=cross />
        }
        .into_any(),
        Shape::Box => view! {
            <path class="stem" d="M19.5 19.5h25v25h-25z" />
            <path class="inside" d="M22.5 22.5h19v19h-19z" />
            <path class="raised" d=cross />
        }
        .into_any(),
        Shape::Round | Shape::Ufo => view! {
            <circle class="stem" cx="32" cy="32" r="12.5" />
            <circle class="inside" cx="32" cy="32" r="9.7" />
            <path class="raised" d=cross />
        }
        .into_any(),
    };
    view! { <svg class="switch-picture" viewBox="0 0 64 64" style=style aria-hidden="true">{body}<g>{stem}</g></svg> }
}

fn curve_text(s: &Switch) -> String {
    match s.pcb_mm {
        Some(t) => format!("Curve from the maker's flux on a {t:.1} mm PCB."),
        None if s.has_flux() => "Curve from the maker's flux.".into(),
        None => "Typical curve, the maker's flux is not known.".into(),
    }
}

/// How many keys use each curve of the keyboard: slot, id of the switch, keys.
fn used(app: App) -> Vec<(u8, u16, Vec<u8>)> {
    let keys = visible(app);
    app.curves.with(|curves| {
        let slot = |k: &u8| app.calibration.with(|c| c.get(*k as usize).map_or(0, |c| c.curve));
        (0..curves.len() as u8)
            .map(|i| (i, curves[i as usize].switch_id, keys.iter().copied().filter(|k| slot(k) == i).collect()))
            .filter(|(_, _, keys): &(_, _, Vec<u8>)| !keys.is_empty())
            .collect()
    })
}

/// Give keys another switch. All of them, or as many kinds as there are curves.
fn assign(app: App, s: &Switch, keys: &[u8]) {
    let mut table = app.calibration.get_untracked();
    let before = table.clone();
    let slot = if keys.is_empty() {
        table.iter_mut().for_each(|c| c.curve = 0);
        Some(0)
    } else {
        // Keys that are not mounted follow whatever happens to their curve.
        let mounted = untrack(|| visible(app));
        let others = |slot: u8| {
            mounted.iter().any(|k| !keys.contains(k) && table.get(*k as usize).is_some_and(|c| c.curve == slot))
        };
        let slot = app.curves.with_untracked(|curves| {
            let slots = 0..curves.len() as u8;
            // The same switch again, or a curve that nothing needs any more.
            slots
                .clone()
                .find(|i| curves[*i as usize].switch_id == s.id && others(*i))
                .or(slots.clone().find(|i| !others(*i)))
        });
        if let Some(slot) = slot {
            keys.iter().for_each(|k| {
                if let Some(c) = table.get_mut(*k as usize) {
                    c.curve = slot
                }
            });
        }
        slot
    };
    let Some(slot) = slot else {
        let n = app.curves.with_untracked(|c| c.len());
        return app.fail(format!("The keyboard can keep {n} kinds of switches apart, and all are in use."));
    };
    app.set_curve(slot, s.curve());
    if table != before {
        app.set_calibration(table);
    }
    app.say(match keys.len() {
        0 => format!("All keys use the {} {}", s.maker, s.name),
        1 => format!("1 key uses the {} {}", s.maker, s.name),
        n => format!("{n} keys use the {} {}", s.maker, s.name),
    });
}

#[component]
pub fn Switches() -> impl IntoView {
    let app = use_app();
    let list = StoredValue::new(switches::by_maker());
    let search = RwSignal::new(String::new());
    let filter = RwSignal::new(0u8);
    // Empty is everything.
    let picked = RwSignal::new(String::new());
    let requesting = RwSignal::new(false);
    let selection = RwSignal::new(Vec::<u8>::new());

    let add = move |k: u8| {
        selection.update(|s| {
            if let Err(i) = s.binary_search(&k) {
                s.insert(i, k);
            }
        })
    };
    let toggle = move |k: u8| {
        selection.update(|s| match s.binary_search(&k) {
            Ok(i) => {
                s.remove(i);
            }
            Err(i) => s.insert(i, k),
        })
    };
    let sorted = move || {
        let mut v = visible(app);
        v.sort_unstable();
        v.dedup();
        v
    };

    // Names of the chips, with a colour for some.
    let chips = move || -> Vec<(String, Option<Tone>)> {
        match filter.get() {
            0 => list.with_value(|l| switches::makers(l)).into_iter().map(|m| (m, None)).collect(),
            1 => Tone::ALL.into_iter().map(|t| (t.name().to_string(), Some(t))).collect(),
            2 => TRAVELS.iter().map(|t| (t.0.to_string(), None)).collect(),
            _ => vec![("Published by the maker".into(), None), ("Typical".into(), None)],
        }
    };
    let found = Memo::new(move |_| {
        let (wanted, filter, picked) = (search.get().to_lowercase(), filter.get(), picked.get());
        list.with_value(|l| {
            let makers = switches::makers(l);
            l.iter()
                .filter(|s| {
                    let name = format!("{} {}", s.maker, s.name).to_lowercase();
                    let fits = picked.is_empty()
                        || match filter {
                            0 if picked == switches::OTHERS => !makers.contains(&s.maker),
                            0 => s.maker == picked,
                            1 => s.tone().is_some_and(|t| t.name() == picked),
                            2 => TRAVELS.iter().any(|t| t.0 == picked && (t.1..t.2).contains(&s.travel_mm)),
                            _ => s.has_flux() == (picked != "Typical"),
                        };
                    fits && wanted.split_whitespace().all(|w| name.contains(w))
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let in_use = Memo::new(move |_| used(app));
    // The switch of the chosen keys, or of the whole board.
    let current = Memo::new(move |_| {
        let keys = selection.get();
        let mut ids: Vec<u16> = in_use
            .get()
            .into_iter()
            .filter(|(_, _, k)| keys.is_empty() || keys.iter().any(|x| k.contains(x)))
            .map(|u| u.1)
            .collect();
        ids.dedup();
        ids
    });
    let look_of = move |id: u16| list.with_value(|l| l.iter().find(|s| s.id == id).and_then(|s| s.look.clone()));
    let dots = move || {
        let colour = |(slot, id, _): (u8, u16, _)| {
            let stem = look_of(id).and_then(|l| l.stem).map_or("var(--edge)".to_string(), |p| p.css());
            format!("--kind{slot}:{stem};")
        };
        in_use.get().into_iter().map(colour).collect::<String>()
    };
    let mark = key_text(move |k| {
        let kind = app.calibration.with(|c| c.get(k as usize).map_or(0, |c| c.curve));
        let picked = if selection.with(|s| s.binary_search(&k).is_ok()) { "picked" } else { "" };
        format!("kind{kind} {picked}")
    });

    let mounted = move || {
        let kinds = in_use.get();
        let several = kinds.len() > 1;
        kinds
            .into_iter()
            .map(|(_, id, keys)| {
                let s = list.with_value(|l| l.iter().find(|s| s.id == id).cloned());
                let title = s.as_ref().map_or("Not chosen yet".to_string(), |s| format!("{} {}", s.maker, s.name));
                let detail = s.as_ref().map_or("A typical magnet is assumed.".to_string(), |s| {
                    format!("{:.1} mm travel. {}", s.travel_mm, curve_text(s))
                });
                let source = s.as_ref().map(|s| s.source.clone());
                let n = keys.len();
                view! {
                    <li>
                        <Picture look=s.and_then(|s| s.look) />
                        <div>
                            <b>{title}</b>
                            <span>
                                {detail}" "
                                {source.map(|s| view! { <a href=s target="_blank" rel="noopener">"Source"</a> })}
                            </span>
                        </div>
                        {several
                            .then(|| {
                                view! {
                                    <button type="button" class="quiet" on:click=move |_| selection.set(keys.clone())>
                                        {if n == 1 { "Select 1 key".to_string() } else { format!("Select {n} keys") }}
                                    </button>
                                }
                            })}
                    </li>
                }
            })
            .collect_view()
    };
    let tiles = move || {
        let found = found.get();
        if found.is_empty() {
            return view! { <p class="empty">"No such switch in the list yet. You can request it below."</p> }
                .into_any();
        }
        found
            .into_iter()
            .map(|s| {
                let id = s.id;
                let on = move || current.with(|c| c.contains(&id));
                let look = s.look.clone();
                let (name, about) = (s.name.clone(), format!("{}, {:.1}\u{a0}mm", s.maker, s.travel_mm));
                let title = format!("{} {}. {}", s.maker, s.name, curve_text(&s));
                view! {
                    <button
                        type="button"
                        class="switch"
                        title=title
                        aria-pressed=move || on().to_string()
                        on:click=move |_| selection.with_untracked(|k| assign(app, &s, k))
                    >
                        <Picture look=look />
                        <b>{name}</b>
                        <span>{about}</span>
                    </button>
                }
            })
            .collect_view()
            .into_any()
    };
    let chip = move |text: String, value: String, tone: Option<Tone>| {
        let this = value.clone();
        view! {
            <button
                type="button"
                role="radio"
                aria-checked=move || picked.with(|p| *p == this).to_string()
                on:click=move |_| picked.set(value.clone())
            >
                {tone.map(|t| view! { <i style=format!("background:{}", t.css())></i> })}
                {text}
            </button>
        }
    };

    view! {
        <div class="tools">
            <button type="button" on:click=move |_| selection.set(sorted())>"Select all"</button>
            <button
                type="button"
                on:click=move |_| {
                    let old = selection.get_untracked();
                    selection.set(sorted().into_iter().filter(|k| old.binary_search(k).is_err()).collect())
                }
            >
                "Invert"
            </button>
            <button
                type="button"
                class="quiet"
                disabled=move || selection.with(|s| s.is_empty())
                on:click=move |_| selection.set(Vec::new())
            >
                "Clear"
            </button>
            <p class="hint">
                {move || match selection.with(|s| s.len()) {
                    0 => "The switch you choose is for all keys. Select some first to give only them another one.".to_string(),
                    1 => "The switch you choose is for 1 key.".to_string(),
                    n => format!("The switch you choose is for {n} keys."),
                }}
            </p>
        </div>
        <div class="kinds" style=dots>
            <Keyboard mark=mark on_key=Callback::new(toggle) on_drag=Callback::new(add) />
        </div>
        <section class="panel">
            <h2>"On your keyboard"</h2>
            <ul class="mounted">{mounted}</ul>
        </section>
        <section class="panel">
            <div class="catalogue">
                <Segmented
                    label="Filter by"
                    options=Signal::derive(|| FILTERS.iter().enumerate().map(|(i, n)| (i as u8, n.to_string())).collect())
                    value=filter
                    set=Callback::new(move |f| {
                        picked.set(String::new());
                        filter.set(f);
                    })
                />
                <input
                    type="search"
                    placeholder="Search by maker or name"
                    aria-label="Search switches"
                    prop:value=search
                    on:input=move |e| search.set(event_target_value(&e))
                />
                <p class="hint">
                    {move || {
                        let all = list.with_value(|l| l.len());
                        match found.with(|f| f.len()) {
                            n if n == all => format!("{all} switches"),
                            n => format!("{n} of {all} switches"),
                        }
                    }}
                </p>
            </div>
            <div class="chips" role="radiogroup" aria-label=move || FILTERS[filter.get() as usize]>
                {chip("All".into(), String::new(), None)}
                {move || chips().into_iter().map(|(n, t)| chip(n.clone(), n, t)).collect_view()}
            </div>
            <div class="switches">{tiles}</div>
            <p class="hint">
                "The drawings show the real colours, but every maker has details of its own. Grey ones are switches we found no photo of. Calibrate after changing switches."
            </p>
            <button type="button" aria-expanded=move || requesting.get().to_string() on:click=move |_| requesting.update(|r| *r = !*r)>
                "My switch is not listed"
            </button>
            <Show when=move || requesting.get()>
                <SwitchRequest />
            </Show>
        </section>
    }
}

fn encode(s: &str) -> String {
    js_sys::encode_uri_component(s).into()
}

/// Opens a ready-made GitHub issue or mail. Nothing is sent by itself.
#[component]
fn SwitchRequest() -> impl IntoView {
    let app = use_app();
    let name = RwSignal::new(String::new());
    let travel = RwSignal::new(String::new());
    let link = RwSignal::new(String::new());
    let ready = move || name.with(|n| !n.trim().is_empty());
    let title = move || format!("Switch request: {}", name.get().trim());
    let body = move || {
        // Medians of the visible keys say a lot about the magnet and nothing about the person.
        let keys = visible(app);
        let pick = |f: fn(&Cal) -> u16| {
            app.calibration.with(|c| median(keys.iter().filter_map(|k| c.get(*k as usize)).map(f).collect()))
        };
        let measured = if app.is_demo() {
            "No measurements, requested from the demo.".to_string()
        } else {
            format!(
                "Measured on {} ({}, {} bit): rest {}, bottom {}, noise {:.1}",
                app.session().board.name,
                app.session().hello.mcu.name(),
                app.session().caps.adc_bits,
                pick(|c| c.rest),
                pick(|c| c.bottom),
                pick(|c| c.noise_x10) as f32 / 10.0
            )
        };
        format!(
            "Switch: {}\nTotal travel: {} mm\nSpecifications: {}\n\n{measured}\n",
            name.get().trim(),
            travel.get().trim(),
            link.get().trim()
        )
    };
    let field = move |label: &'static str, value: RwSignal<String>, hint: &'static str| {
        view! {
            <label class="field">
                {label}
                <input type="text" placeholder=hint prop:value=value on:input=move |e| value.set(event_target_value(&e)) />
            </label>
        }
    };
    view! {
        <div class="request">
            {field("Maker and name", name, "Gateron Magnetic Jade")}
            {field("Total travel in mm", travel, "3.5")}
            {field("Link to its specifications", link, "https://")}
            <p class="hint">"This opens a filled-in request for you to check and send. Your calibration averages are included."</p>
            <div class="tools">
                <a
                    class="button primary"
                    aria-disabled=move || (!ready()).to_string()
                    target="_blank"
                    rel="noopener"
                    href=move || {
                        ready().then(|| format!("{REPOSITORY}/issues/new?labels=switch&title={}&body={}", encode(&title()), encode(&body())))
                    }
                >
                    "Request on GitHub"
                </a>
                {(!SWITCH_REQUEST_EMAIL.is_empty())
                    .then(|| {
                        view! {
                            <a
                                class="button"
                                aria-disabled=move || (!ready()).to_string()
                                href=move || {
                                    ready()
                                        .then(|| format!("mailto:{SWITCH_REQUEST_EMAIL}?subject={}&body={}", encode(&title()), encode(&body())))
                                }
                            >
                                "Request by mail"
                            </a>
                        }
                    })}
            </div>
        </div>
    }
}
