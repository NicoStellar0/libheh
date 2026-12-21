use crate::{
    keys,
    state::{use_app, App},
    ui::{
        keyboard::{key_text, layer_legend},
        CodeSelect, Keyboard, Range, Toggle,
    },
};
use heh_protocol::*;
use leptos::prelude::*;

const SOCD: [(SocdMode, &str, &str); 6] = [
    (
        SocdMode::LastInput,
        "Last press wins",
        "Known as Snap Tap. The older key resumes when the newer one is released.",
    ),
    (SocdMode::Deeper, "Deeper press wins", "Known as Rappy Snappy. Compares how far both keys are down."),
    (SocdMode::Neutral, "Neither", "Both cancel out while held together."),
    (SocdMode::FirstInput, "First press wins", "The second key is ignored until the first is released."),
    (SocdMode::PrimaryWins, "First key always wins", "Regardless of order."),
    (SocdMode::PartnerWins, "Second key always wins", "Regardless of order."),
];

const STAGES: [&str; 4] = ["Press", "Bottom", "Leave bottom", "Release"];
const ACTIONS: [&str; 4] = ["Nothing", "Tap", "Hold from here", "Let go here"];

fn legend(app: App, key: u8) -> String {
    let code = app.profile.with(|p| p.keymap.first().and_then(|l| l.get(key as usize)).copied()).unwrap_or(0);
    let name = keys::name(code);
    if name.is_empty() {
        format!("Key {}", key + 1)
    } else {
        name
    }
}

fn describe(app: App, a: &AdvancedKey) -> (String, &'static str) {
    let key = legend(app, a.key);
    match a.kind {
        AdvancedKind::Empty => (String::new(), ""),
        AdvancedKind::Socd { partner, mode, .. } => {
            let mode = SOCD.iter().find(|m| m.0 == mode).map_or("", |m| m.1);
            (format!("{key} and {}", legend(app, partner)), mode)
        }
        AdvancedKind::Dks { .. } => (key, "Dynamic keystroke"),
        AdvancedKind::ModTap { .. } => (key, "Tap or hold"),
        AdvancedKind::Toggle { .. } => (key, "Toggle"),
    }
}

#[component]
pub fn Behaviour() -> impl IntoView {
    let app = use_app();
    let open = RwSignal::new(None::<u8>);
    // Which key of the open entry the next click on the board sets.
    let partner = RwSignal::new(false);

    let entry = move || app.profile.with(|p| open.get().and_then(|s| p.advanced.get(s as usize).copied()));
    let change = move |edit: &dyn Fn(&mut AdvancedKey)| {
        let Some(slot) = open.get_untracked() else { return };
        let Some(mut a) = app.profile.with_untracked(|p| p.advanced.get(slot as usize).copied()) else { return };
        edit(&mut a);
        app.set_advanced(slot, a);
    };
    let find = move |usage: u16| {
        app.profile.with_untracked(|p| p.keymap.first()?.iter().position(|c| *c == usage)).unwrap_or(0) as u8
    };
    let add = move |kind: fn(u8, u8) -> AdvancedKind| {
        let free = app.profile.with_untracked(|p| p.advanced.iter().position(|a| a.kind == AdvancedKind::Empty));
        let Some(slot) = free else { return app.fail("All slots are in use. Remove an entry first.") };
        // A and D are what nearly everybody wants to pair.
        let (a, d) = (find(0x04), find(0x07));
        app.set_advanced(slot as u8, AdvancedKey { layer: 0, key: a, kind: kind(a, d) });
        open.set(Some(slot as u8));
        partner.set(false);
    };
    let list = move || {
        app.profile
            .get()
            .advanced
            .iter()
            .enumerate()
            .filter(|(_, a)| a.kind != AdvancedKind::Empty)
            .map(|(i, a)| {
                let slot = i as u8;
                let (keys, what) = describe(app, a);
                view! {
                    <button
                        type="button"
                        class="entry"
                        aria-pressed=move || (open.get() == Some(slot)).to_string()
                        on:click=move |_| {
                            open.set((open.get_untracked() != Some(slot)).then_some(slot));
                            partner.set(false);
                        }
                    >
                        <b>{keys}</b>
                        <span>{what}</span>
                    </button>
                }
            })
            .collect_view()
    };
    let none = move || app.profile.with(|p| p.advanced.iter().all(|a| a.kind == AdvancedKind::Empty));
    let mark = key_text(move |k| match entry() {
        Some(a) if a.key == k => "picked".into(),
        Some(AdvancedKey { kind: AdvancedKind::Socd { partner, .. }, .. }) if partner == k => "partner".into(),
        _ => String::new(),
    });
    let click = Callback::new(move |k: u8| {
        change(&|a| {
            if let AdvancedKind::Socd { partner: p, .. } = &mut a.kind {
                if partner.get_untracked() {
                    if a.key != k {
                        *p = k;
                    }
                } else if *p != k {
                    a.key = k;
                }
            } else {
                a.key = k;
            }
        });
        partner.update(|p| *p = !*p && matches!(entry().map(|e| e.kind), Some(AdvancedKind::Socd { .. })));
    });
    let editor = move || {
        // Rebuild only when another entry or another kind is opened.
        let slot = open.get()?;
        let kind = app.profile.with(|p| p.advanced.get(slot as usize).map(|a| std::mem::discriminant(&a.kind)))?;
        Some((slot, kind))
    };
    let editor = Memo::new(move |_| editor());
    view! {
        <Keyboard mark=mark legend=key_text(move |k| layer_legend(app, k)) on_key=click />
        <section class="panel split">
            <div class="list">
                {list}
                <Show when=none>
                    <p class="hint">"Nothing here yet. Add a behaviour, then choose its keys on the board."</p>
                </Show>
                <div class="add">
                    <Show when=move || app.has(Features::SOCD)>
                        <button type="button" on:click=move |_| add(|_, d| AdvancedKind::Socd { partner: d, mode: SocdMode::LastInput, both_um: 0 })>
                            "Add opposing keys (Snap Tap, SOCD)"
                        </button>
                    </Show>
                    <Show when=move || app.has(Features::DKS)>
                        <button
                            type="button"
                            on:click=move |_| add(|_, _| AdvancedKind::Dks { codes: [0x04, 0, 0, 0], actions: [0b10, 0, 0, 0], bottom_um: 3000 })
                        >
                            "Add dynamic keystroke"
                        </button>
                    </Show>
                    <Show when=move || app.has(Features::MOD_TAP)>
                        <button
                            type="button"
                            on:click=move |_| add(|_, _| AdvancedKind::ModTap { tap: 0x04, hold: 0xE1, term_ms: 200, hold_on_other: true })
                        >
                            "Add tap or hold"
                        </button>
                    </Show>
                    <Show when=move || app.has(Features::TOGGLE)>
                        <button type="button" on:click=move |_| add(|_, _| AdvancedKind::Toggle { code: 0xE1, term_ms: 200 })>
                            "Add toggle"
                        </button>
                    </Show>
                </div>
            </div>
            <div>
                {move || {
                    editor
                        .get()
                        .map(|_| {
                            let now = app.profile.with_untracked(|p| p.advanced[open.get_untracked().unwrap_or(0) as usize]);
                            view! {
                                {match now.kind {
                                    AdvancedKind::Empty => ().into_any(),
                                    AdvancedKind::Socd { .. } => view! { <SocdEditor open partner /> }.into_any(),
                                    AdvancedKind::Dks { .. } => view! { <DksEditor open /> }.into_any(),
                                    AdvancedKind::ModTap { .. } => view! { <ModTapEditor open /> }.into_any(),
                                    AdvancedKind::Toggle { .. } => view! { <ToggleEditor open /> }.into_any(),
                                }}
                                <button
                                    type="button"
                                    class="quiet"
                                    on:click=move |_| {
                                        change(&|a| *a = AdvancedKey::default());
                                        open.set(None);
                                    }
                                >
                                    "Remove"
                                </button>
                            }
                        })
                }}
            </div>
        </section>
    }
}

type Open = RwSignal<Option<u8>>;

/// Read and write the open entry. The write goes to the screen only until `commit`.
fn access(
    app: App,
    open: Open,
) -> (impl Fn() -> AdvancedKey + Copy + Send + Sync, impl Fn(AdvancedKind) + Copy + Send + Sync, Callback<()>) {
    let get =
        move || app.profile.with(|p| open.get().and_then(|s| p.advanced.get(s as usize).copied()).unwrap_or_default());
    let put = move |kind: AdvancedKind| {
        if let Some(s) = open.get_untracked() {
            app.profile.update(|p| p.advanced[s as usize].kind = kind);
        }
    };
    let commit = Callback::new(move |()| {
        if let Some(s) = open.get_untracked() {
            app.set_advanced(s, untrack(get));
        }
    });
    (get, put, commit)
}

fn key_title(app: App, open: Open) -> impl Fn() -> String {
    move || {
        let key = app.profile.with(|p| open.get().and_then(|s| p.advanced.get(s as usize)).map_or(0, |a| a.key));
        legend(app, key)
    }
}

#[component]
fn SocdEditor(open: Open, partner: RwSignal<bool>) -> impl IntoView {
    let app = use_app();
    let (get, put, commit) = access(app, open);
    let parts = move || match get().kind {
        AdvancedKind::Socd { partner, mode, both_um } => (partner, mode, both_um),
        _ => (0, SocdMode::LastInput, 0),
    };
    view! {
        <h2>"Opposing keys"</h2>
        <div class="tools">
            <button type="button" aria-pressed=move || (!partner.get()).to_string() on:click=move |_| partner.set(false)>
                {move || format!("First: {}", legend(app, get().key))}
            </button>
            <button type="button" aria-pressed=move || partner.get().to_string() on:click=move |_| partner.set(true)>
                {move || format!("Second: {}", legend(app, parts().0))}
            </button>
            <p class="hint">"Pick one of these, then click its key on the board."</p>
        </div>
        <fieldset class="choices">
            <legend>"While both are held"</legend>
            {SOCD
                .iter()
                .map(|&(m, name, help)| {
                    view! {
                        <label>
                            <input
                                type="radio"
                                name="socd"
                                prop:checked=move || parts().1 == m
                                on:change=move |_| {
                                    let (partner, _, both_um) = untrack(parts);
                                    put(AdvancedKind::Socd { partner, mode: m, both_um });
                                    commit.run(());
                                }
                            />
                            <span>{name}<small>{help}</small></span>
                        </label>
                    }
                })
                .collect_view()}
        </fieldset>
        <Range
            label="Allow both past (0 = never)"
            value=Signal::derive(move || parts().2 as f64 / 1000.0)
            max=Signal::derive(move || app.max_travel() as f64 / 1000.0)
            step=0.05
            digits=2
            unit="mm"
            on_input=Callback::new(move |v: f64| {
                let (partner, mode, _) = untrack(parts);
                put(AdvancedKind::Socd { partner, mode, both_um: (v * 1000.0) as u16 })
            })
            on_change=commit
        />
        <p class="hint">
            "Some games forbid automatic counter-strafing, and Counter-Strike 2 servers can kick for it. Keep a profile without it."
        </p>
    }
}

#[component]
fn DksEditor(open: Open) -> impl IntoView {
    let app = use_app();
    let (get, put, commit) = access(app, open);
    let parts = move || match get().kind {
        AdvancedKind::Dks { codes, actions, bottom_um } => (codes, actions, bottom_um),
        _ => ([0; 4], [0; 4], 3000),
    };
    let row = move |i: usize| {
        let cells = (0..4)
            .map(|stage| {
                let options = (0..4u8)
                    .map(|v| {
                        view! {
                            <option value=v selected=move || parts().1[i] >> (stage * 2) & 3 == v>{ACTIONS[v as usize]}</option>
                        }
                    })
                    .collect_view();
                view! {
                    <td>
                        <select
                            aria-label=format!("Key {}, {}", i + 1, STAGES[stage])
                            on:change=move |e| {
                                let v: u8 = event_target_value(&e).parse().unwrap_or(0);
                                let (codes, mut actions, bottom_um) = untrack(parts);
                                actions[i] = actions[i] & !(3 << (stage * 2)) | v << (stage * 2);
                                put(AdvancedKind::Dks { codes, actions, bottom_um });
                                commit.run(());
                            }
                        >
                            {options}
                        </select>
                    </td>
                }
            })
            .collect_view();
        view! {
            <tr>
                <th scope="row">
                    <CodeSelect
                        label=format!("Key {}", i + 1)
                        value=Signal::derive(move || parts().0[i])
                        set=Callback::new(move |c| {
                            let (mut codes, actions, bottom_um) = untrack(parts);
                            codes[i] = c;
                            put(AdvancedKind::Dks { codes, actions, bottom_um });
                            commit.run(());
                        })
                    />
                </th>
                {cells}
            </tr>
        }
    };
    view! {
        <h2>{key_title(app, open)} ": dynamic keystroke"</h2>
        <p class="hint">"One stroke can send up to four keys at four points on the way down and up."</p>
        <div class="scroll">
            <table>
                <thead>
                    <tr>
                        <th scope="col">"Sends"</th>
                        {STAGES.map(|s| view! { <th scope="col">{s}</th> }).collect_view()}
                    </tr>
                </thead>
                <tbody>{(0..4).map(row).collect_view()}</tbody>
            </table>
        </div>
        <Range
            label="Bottom starts at"
            value=Signal::derive(move || parts().2 as f64 / 1000.0)
            min=0.5
            max=Signal::derive(move || app.max_travel() as f64 / 1000.0)
            step=0.05
            digits=2
            unit="mm"
            on_input=Callback::new(move |v: f64| {
                let (codes, actions, _) = untrack(parts);
                put(AdvancedKind::Dks { codes, actions, bottom_um: (v * 1000.0) as u16 })
            })
            on_change=commit
        />
    }
}

#[component]
fn ModTapEditor(open: Open) -> impl IntoView {
    let app = use_app();
    let (get, put, commit) = access(app, open);
    let parts = move || match get().kind {
        AdvancedKind::ModTap { tap, hold, term_ms, hold_on_other } => (tap, hold, term_ms, hold_on_other),
        _ => (0, 0, 200, true),
    };
    let set = move |tap, hold, term_ms, hold_on_other| put(AdvancedKind::ModTap { tap, hold, term_ms, hold_on_other });
    view! {
        <h2>{key_title(app, open)} ": tap or hold"</h2>
        <div class="pair">
            <label>"Tap" <CodeSelect label="Tap" value=Signal::derive(move || parts().0) set=Callback::new(move |c| {
                let (_, h, t, o) = untrack(parts);
                set(c, h, t, o);
                commit.run(());
            }) /></label>
            <label>"Hold" <CodeSelect label="Hold" value=Signal::derive(move || parts().1) set=Callback::new(move |c| {
                let (t, _, ms, o) = untrack(parts);
                set(t, c, ms, o);
                commit.run(());
            }) /></label>
        </div>
        <Range
            label="Counts as hold after"
            value=Signal::derive(move || parts().2 as f64)
            min=50.0
            max=Signal::derive(|| 600.0)
            step=5.0
            unit="ms"
            on_input=Callback::new(move |v: f64| {
                let (t, h, _, o) = untrack(parts);
                set(t, h, v as u16, o)
            })
            on_change=commit
        />
        <Toggle
            label="Hold as soon as another key is pressed"
            on=Signal::derive(move || parts().3)
            set=Callback::new(move |on| {
                let (t, h, ms, _) = untrack(parts);
                set(t, h, ms, on);
                commit.run(());
            })
        />
    }
}

#[component]
fn ToggleEditor(open: Open) -> impl IntoView {
    let app = use_app();
    let (get, put, commit) = access(app, open);
    let parts = move || match get().kind {
        AdvancedKind::Toggle { code, term_ms } => (code, term_ms),
        _ => (0, 200),
    };
    view! {
        <h2>{key_title(app, open)} ": toggle"</h2>
        <p class="hint">"A tap keeps the key down until the next tap. Holding it works as usual."</p>
        <div class="pair">
            <label>"Sends" <CodeSelect label="Sends" value=Signal::derive(move || parts().0) set=Callback::new(move |code| {
                put(AdvancedKind::Toggle { code, term_ms: untrack(parts).1 });
                commit.run(());
            }) /></label>
        </div>
        <Range
            label="Counts as a tap up to"
            value=Signal::derive(move || parts().1 as f64)
            min=50.0
            max=Signal::derive(|| 600.0)
            step=5.0
            unit="ms"
            on_input=Callback::new(move |v: f64| put(AdvancedKind::Toggle { code: untrack(parts).0, term_ms: v as u16 }))
            on_change=commit
        />
    }
}
