use super::{
    group::{self, GroupEditor},
    timeline::{scene, scene_in, Glance, Scene, Timeline},
};
use crate::{
    keys,
    state::{use_app, App},
    ui::{
        keyboard::{key_text, layer_legend},
        picture::{CapRows, Choice},
        CodeSelect, Keyboard, Range, Segmented, Toggle,
    },
};
use heh_protocol::keycode::{Keycode, LayerOp};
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

pub const RULES: &str = "Some games forbid help with strafing and stopping, and Counter-Strike 2 servers can kick for it. Keep a profile without it.";

pub const READ: &str = "In the pictures, grey is your finger and green is what the computer sees.";

const STAGES: [&str; 4] = ["Press", "Bottom", "Leave bottom", "Release"];
const ACTIONS: [&str; 4] = ["Nothing", "Tap", "Hold from here", "Let go here"];

pub fn legend(app: App, key: u8) -> String {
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
        AdvancedKind::Group { mode, .. } => {
            let names: Vec<_> = group::members(a).into_iter().map(|k| legend(app, k)).collect();
            (names.join(", "), group::name(mode))
        }
        AdvancedKind::Dks { .. } => (key, "Dynamic keystroke"),
        AdvancedKind::ModTap { .. } => (key, "Tap or hold"),
        AdvancedKind::Toggle { .. } => (key, "Toggle"),
        AdvancedKind::OnRelease { code, .. } => (format!("{key}, then {}", keys::long_name(code)), "Key on release"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum For {
    Games,
    Typing,
}

/// One entry of a preset. The behaviour is made from the partner's position
/// and from what the key has done so far.
struct Entry {
    /// Usages to look for, best first. 0 stands for a layer key.
    on: &'static [u16],
    partner: u16,
    kind: fn(u8, u16) -> AdvancedKind,
}

const fn entry(on: &'static [u16], partner: u16, kind: fn(u8, u16) -> AdvancedKind) -> Entry {
    Entry { on, partner, kind }
}

/// A ready-made set: what it needs, its name, and what it does.
struct Preset {
    needs: Features,
    group: For,
    name: &'static str,
    help: &'static str,
    entries: &'static [Entry],
}

const W: u16 = 0x1A;
const A: u16 = 0x04;
const S: u16 = 0x16;
const D: u16 = 0x07;
const CTRL: u16 = 0xE0;
const SHIFT: u16 = 0xE1;
const ALT: u16 = 0xE2;
const TAB: u16 = 0x2B;
const CAPS: u16 = 0x39;
const ESC: u16 = 0x29;
const LAYER_KEY: u16 = 0;

fn strafe(partner: u8, _: u16) -> AdvancedKind {
    AdvancedKind::Socd { partner, mode: SocdMode::LastInput, both_um: 0 }
}
fn deeper(partner: u8, _: u16) -> AdvancedKind {
    AdvancedKind::Socd { partner, mode: SocdMode::Deeper, both_um: 0 }
}
fn both_at_the_bottom(partner: u8, _: u16) -> AdvancedKind {
    AdvancedKind::Socd { partner, mode: SocdMode::Deeper, both_um: 3500 }
}
fn stop_with<const CODE: u16>(_: u8, _: u16) -> AdvancedKind {
    AdvancedKind::OnRelease { code: CODE, hold_ms: 40 }
}
/// Holds its own key and taps the other one when it is let go.
fn stop_at_the_top<const CODE: u16>(_: u8, own: u16) -> AdvancedKind {
    AdvancedKind::Dks { codes: [own, CODE, 0, 0], actions: [2, 1 << 6, 0, 0], bottom_um: 3000 }
}
/// Taps something new, holds what the key did before.
fn tap<const CODE: u16>(_: u8, own: u16) -> AdvancedKind {
    AdvancedKind::ModTap { tap: CODE, hold: own, term_ms: 180, hold_on_other: true }
}
/// The other way round.
fn hold<const CODE: u16>(_: u8, own: u16) -> AdvancedKind {
    AdvancedKind::ModTap { tap: own, hold: CODE, term_ms: 250, hold_on_other: false }
}

const PRESETS: &[Preset] = &[
    Preset {
        needs: Features::SOCD,
        group: For::Games,
        name: "Quick strafing",
        help: "A and D, W and S: the last press wins, and the first one comes back when it is let go.",
        entries: &[entry(&[A], D, strafe), entry(&[W], S, strafe)],
    },
    Preset {
        needs: Features::SOCD,
        group: For::Games,
        name: "Depth priority",
        help: "Of A and D the deeper one counts, so shifting your weight changes direction.",
        entries: &[entry(&[A], D, deeper)],
    },
    Preset {
        needs: Features::ON_RELEASE,
        group: For::Games,
        name: "Stop on release",
        help: "Letting go of W, A, S or D briefly presses the opposite key. Follows rapid trigger.",
        entries: &[
            entry(&[A], A, stop_with::<D>),
            entry(&[D], D, stop_with::<A>),
            entry(&[W], W, stop_with::<S>),
            entry(&[S], S, stop_with::<W>),
        ],
    },
    Preset {
        needs: Features::DKS,
        group: For::Games,
        name: "Stop by keystroke",
        help: "The same for A and D as a dynamic keystroke, whose four stages you can change.",
        entries: &[entry(&[A], A, stop_at_the_top::<D>), entry(&[D], D, stop_at_the_top::<A>)],
    },
    Preset {
        needs: Features::GROUPS,
        group: For::Games,
        name: "Crouch between strafes",
        help: "Hold left Ctrl while strafing with A and D. Whenever one of them is let go, you crouch until the next.",
        entries: &[entry(&[CTRL], A, |a, _| AdvancedKind::Group {
            others: [a, NONE, NONE, NONE, NONE],
            mode: GroupMode::Last,
            turn_ms: 30,
        })],
    },
    Preset {
        needs: Features::SOCD,
        group: For::Games,
        name: "Sprint and prone",
        help: "Left Shift and left Alt: the last press wins. Hold Shift to sprint and tap Alt in rhythm, with prone on Alt in the game.",
        entries: &[entry(&[SHIFT], ALT, strafe)],
    },
    Preset {
        needs: Features::DKS,
        group: For::Games,
        name: "Walk, then run",
        help: "W walks. Pressed to the bottom it also holds Shift.",
        entries: &[entry(&[W], W, |_, own| AdvancedKind::Dks {
            codes: [own, SHIFT, 0, 0],
            actions: [2, 2 << 2 | 3 << 4, 0, 0],
            bottom_um: 3000,
        })],
    },
    Preset {
        needs: Features::TOGGLE,
        group: For::Games,
        name: "Stay crouched",
        help: "Tap left Ctrl to crouch and again to stand up. Holding works as usual.",
        entries: &[entry(&[CTRL], CTRL, |_, own| AdvancedKind::Toggle { code: own, term_ms: 200 })],
    },
    Preset {
        needs: Features::SOCD,
        group: For::Games,
        name: "No accidental Alt+Tab",
        help: "Alt and Tab count together only when both are at the bottom. Otherwise the deeper one does.",
        entries: &[entry(&[ALT], TAB, both_at_the_bottom)],
    },
    Preset {
        needs: Features::MOD_TAP,
        group: For::Typing,
        name: "Useful Caps Lock",
        help: "Tap for Esc, hold for Ctrl.",
        entries: &[entry(&[CAPS], CAPS, |_, _| AdvancedKind::ModTap {
            tap: ESC,
            hold: CTRL,
            term_ms: 200,
            hold_on_other: true,
        })],
    },
    Preset {
        needs: Features::MOD_TAP,
        group: For::Typing,
        name: "Right Shift as Up",
        help: "Tap right Shift for the up arrow, hold it for Shift.",
        entries: &[entry(&[0xE5], 0xE5, tap::<0x52>)],
    },
    Preset {
        needs: Features::MOD_TAP,
        group: For::Typing,
        name: "Arrows at the bottom right",
        help: "Tap right Shift, Alt, Ctrl and the key between them for arrows. Held, they are what they were.",
        entries: &[
            entry(&[0xE5], 0xE5, tap::<0x52>),
            entry(&[0xE6], 0xE6, tap::<0x50>),
            entry(&[0x65, 0xE7, LAYER_KEY], 0xE5, tap::<0x51>),
            entry(&[0xE4], 0xE4, tap::<0x4F>),
        ],
    },
    Preset {
        needs: Features::MOD_TAP,
        group: For::Typing,
        name: "Digits as F keys",
        help: "Tap 1 to = as usual, hold them for F1 to F12.",
        entries: &[
            entry(&[0x1E], 0x1E, hold::<0x3A>),
            entry(&[0x1F], 0x1F, hold::<0x3B>),
            entry(&[0x20], 0x20, hold::<0x3C>),
            entry(&[0x21], 0x21, hold::<0x3D>),
            entry(&[0x22], 0x22, hold::<0x3E>),
            entry(&[0x23], 0x23, hold::<0x3F>),
            entry(&[0x24], 0x24, hold::<0x40>),
            entry(&[0x25], 0x25, hold::<0x41>),
            entry(&[0x26], 0x26, hold::<0x42>),
            entry(&[0x27], 0x27, hold::<0x43>),
            entry(&[0x2D], 0x2D, hold::<0x44>),
            entry(&[0x2E], 0x2E, hold::<0x45>),
        ],
    },
];

/// Put a preset into the slots. Entries of the same kind of key are replaced,
/// so that applying it twice changes nothing. `exists` tells which positions
/// have a key. `None` if there is no room or a key is missing.
fn place(
    preset: &Preset,
    base: &[u16],
    exists: &dyn Fn(u8) -> bool,
    slots: &[AdvancedKey],
) -> Option<Vec<(u8, AdvancedKey)>> {
    let mut slots = slots.to_vec();
    let mut changes = Vec::new();
    let find = |usage: u16| {
        let is = |c: u16| match usage {
            LAYER_KEY => matches!(Keycode::from(c), Keycode::Layer(LayerOp::Momentary, 1..)),
            u => c == u,
        };
        (0u8..).zip(base).find(|(k, c)| is(**c) && exists(*k)).map(|(k, c)| (k, *c))
    };
    for e in preset.entries {
        let (key, own) = e.on.iter().find_map(|u| find(*u))?;
        let mut kind = (e.kind)(find(e.partner)?.0, own);
        if let AdvancedKind::Group { others, .. } = &mut kind {
            // The only group there is has a third key.
            others[1] = find(D)?.0;
        }
        let new = AdvancedKey { layer: 0, key, kind };
        // SOCD and groups work on the key itself and can be combined with the
        // others, but a key can only be in one of them.
        let clashes = |a: &AdvancedKey| match (a.kind.limits_keys(), kind.limits_keys()) {
            _ if a.kind == AdvancedKind::Empty => false,
            (true, true) => limited(a).iter().any(|k| limited(&new).contains(k)),
            (false, false) => (a.layer, a.key) == (0, key),
            _ => false,
        };
        let mut old = (0..slots.len()).filter(|i| clashes(&slots[*i])).collect::<Vec<_>>().into_iter();
        let at = old.next().or_else(|| slots.iter().position(|a| a.kind == AdvancedKind::Empty))?;
        for (i, a) in [(at, new)].into_iter().chain(old.map(|i| (i, AdvancedKey::default()))) {
            slots[i] = a;
            changes.push((i as u8, a));
        }
    }
    Some(changes)
}

/// Keys that this SOCD pair or group concerns.
fn limited(a: &AdvancedKey) -> Vec<u8> {
    match a.kind {
        AdvancedKind::Socd { partner, .. } => vec![a.key, partner],
        AdvancedKind::Group { .. } => group::members(a),
        _ => Vec::new(),
    }
}

/// What can be added: what it needs, its name, what it is good for, and the
/// first settings from the positions of A and D.
type Kind = (Features, &'static str, &'static str, fn(u8, u8) -> AdvancedKind);

const KINDS: [Kind; 6] = [
    (
        Features::SOCD,
        "Opposing keys",
        "Two keys that never count together. Also known as Snap Tap, SOCD, or RS when the deeper one wins.",
        |_, d| AdvancedKind::Socd { partner: d, mode: SocdMode::LastInput, both_um: 0 },
    ),
    (
        Features::GROUPS,
        "Key group",
        "The same for two to six keys, or at most two of them at a time. Also known as MKP and ISA.",
        group::new,
    ),
    (
        Features::DKS,
        "Dynamic keystroke",
        "Up to four keys at four points of one stroke, on the way down and up. Also known as DKS.",
        |_, _| AdvancedKind::Dks { codes: [A, 0, 0, 0], actions: [0b10, 0, 0, 0], bottom_um: 3000 },
    ),
    (
        Features::MOD_TAP,
        "Tap or hold",
        "One key for a tap, another while it is held. Also known as mod-tap or MT.",
        |_, _| AdvancedKind::ModTap { tap: A, hold: SHIFT, term_ms: 200, hold_on_other: true },
    ),
    (Features::TOGGLE, "Toggle", "A tap keeps the key down until the next tap. Also known as TGL.", |_, _| {
        AdvancedKind::Toggle { code: SHIFT, term_ms: 200 }
    }),
    (
        Features::ON_RELEASE,
        "Key on release",
        "Letting go presses another key for a moment. Also known as END.",
        |_, _| AdvancedKind::OnRelease { code: D, hold_ms: 40 },
    ),
];

const ARROWS: &[&[(&str, bool)]] =
    &[&[("Shift", false), ("Up", true)], &[("Left", true), ("Down", true), ("Right", true)]];
const DIGITS: &[&[(&str, bool)]] = &[
    &[("1", false), ("2", false), ("3", false), ("4", false), ("5", false)],
    &[("F1", true), ("F2", true), ("F3", true), ("F4", true), ("F5", true)],
];

/// An entry as it would play with the usual keys and settings.
fn ordinary(make: impl Fn(&[u16]) -> Option<AdvancedKey>) -> Option<Scene> {
    let base = [W, A, S, D, CTRL, CAPS, SHIFT, ALT, TAB, 0xE5, 0xE6, 0x65, 0xE4];
    scene(&make(&base)?, &base, &[Actuation::default(); 13])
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
    // Whether a position has a key in the layout that is set.
    let changes = move |preset: &Preset| {
        let (session, layout) = (app.session(), app.layout.get());
        let exists = |k: u8| session.board.visible(&layout).any(|s| s.key == k);
        app.profile.with(|p| place(preset, p.keymap.first()?, &exists, &p.advanced))
    };
    // Without the keys for it, as it would be on an ordinary keyboard.
    let shown = move |preset: &'static Preset| {
        changes(preset).and_then(|c| scene_in(app, &c.first()?.1)).or_else(|| {
            ordinary(|base| place(preset, base, &|_| true, &[AdvancedKey::default(); 16])?.first().map(|c| c.1))
        })
    };
    let looked_at = RwSignal::new(None::<usize>);
    // The preview may be out of sight above the button that opens it.
    Effect::new(move |_| {
        if looked_at.get().is_some() {
            request_animation_frame(|| {
                if let Some(e) = document().get_element_by_id("preview") {
                    let options = web_sys::ScrollIntoViewOptions::new();
                    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    e.scroll_into_view_with_scroll_into_view_options(&options);
                }
            });
        }
    });
    let apply = move |preset: &'static Preset| {
        let Some(changes) = untrack(|| changes(preset)) else {
            return app.fail("This needs keys or free slots that are not there.");
        };
        for (slot, a) in changes {
            app.set_advanced(slot, a);
        }
        looked_at.set(None);
        app.say(format!("{} is set up", preset.name));
    };
    let filter = RwSignal::new(0u8);
    let presets = move || {
        PRESETS
            .iter()
            .enumerate()
            .filter(|(_, p)| app.has(p.needs))
            .filter(|(_, p)| match filter.get() {
                0 => true,
                1 => p.group == For::Games,
                _ => p.group == For::Typing,
            })
            .map(|(i, p)| {
                view! {
                    <button
                        type="button"
                        class="entry"
                        aria-pressed=move || (looked_at.get() == Some(i)).to_string()
                        on:click=move |_| looked_at.update(|l| *l = (*l != Some(i)).then_some(i))
                    >
                        {match p.name {
                            // These are about where, not about when.
                            "Arrows at the bottom right" => view! { <CapRows rows=ARROWS /> }.into_any(),
                            "Digits as F keys" => view! { <CapRows rows=DIGITS /> }.into_any(),
                            _ => view! { <Glance scene=Signal::derive(move || shown(p)) /> }.into_any(),
                        }}
                        <b>{p.name}</b>
                        <span>{p.help}</span>
                    </button>
                }
            })
            .collect_view()
    };
    let preview = move || {
        let preset = &PRESETS[looked_at.get()?];
        let first = Signal::derive(move || {
            let (_, a) = *changes(preset)?.first()?;
            scene_in(app, &a)
        });
        Some(view! {
            <div class="preview" id="preview">
                <h2>{preset.name}</h2>
                <p>{preset.help}</p>
                <Timeline scene=first />
                <Show
                    when=move || first.get().is_some()
                    fallback=|| view! { <p class="warning">"Your keyboard has no key for this on the first layer, or all slots are in use."</p> }
                >
                    <div class="tools">
                        <button type="button" class="primary" on:click=move |_| apply(preset)>"Set it up"</button>
                        <button type="button" class="quiet" on:click=move |_| looked_at.set(None)>"Close"</button>
                    </div>
                </Show>
            </div>
        })
    };
    let kinds = move || {
        KINDS
            .iter()
            .filter(|k| app.has(k.0))
            .map(|&(_, name, help, kind)| {
                view! {
                    <button type="button" class="entry" on:click=move |_| add(kind)>
                        <Glance scene=Signal::stored(ordinary(|_| {
                            let kind = match kind(1, 3) {
                                // Something to see at each end of the stroke.
                                AdvancedKind::Dks { bottom_um, .. } => {
                                    AdvancedKind::Dks { codes: [A, SHIFT, 0, 0], actions: [2, 2 << 2 | 3 << 4, 0, 0], bottom_um }
                                }
                                AdvancedKind::Group { others: [d, ..], mode, turn_ms } => {
                                    AdvancedKind::Group { others: [2, d, NONE, NONE, NONE], mode, turn_ms }
                                }
                                AdvancedKind::ModTap { hold, term_ms, hold_on_other, .. } => {
                                    AdvancedKind::ModTap { tap: ESC, hold, term_ms, hold_on_other }
                                }
                                AdvancedKind::Toggle { term_ms, .. } => AdvancedKind::Toggle { code: A, term_ms },
                                k => k,
                            };
                            Some(AdvancedKey { layer: 0, key: 1, kind })
                        })) />
                        <b>{name}</b>
                        <span>{help}</span>
                    </button>
                }
            })
            .collect_view()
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
        Some(a) if group::place(&a, k).is_some() => "picked".into(),
        Some(AdvancedKey { kind: AdvancedKind::Socd { partner, .. }, .. }) if partner == k => "partner".into(),
        _ => String::new(),
    });
    let note =
        key_text(move |k| entry().and_then(|a| group::place(&a, k)).map(|n| (n + 1).to_string()).unwrap_or_default());
    let click = Callback::new(move |k: u8| {
        if let Some(a) = untrack(entry).filter(|a| matches!(a.kind, AdvancedKind::Group { .. })) {
            match group::toggled(a, k) {
                Some(new) => change(&|a| *a = new),
                None => app.fail(format!("A group has two to {GROUP_KEYS} keys.")),
            }
            return;
        }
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
        <Keyboard mark=mark note=note legend=key_text(move |k| layer_legend(app, k)) on_key=click />
        <section class="panel split">
            <div class="list">
                <h2>"In use"</h2>
                {list}
                <Show when=none>
                    <p class="hint">"Nothing yet. Add one below, or start from a ready-made one."</p>
                </Show>
                <h2>"Add"</h2>
                {kinds}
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
                                    AdvancedKind::Group { .. } => view! { <GroupEditor open /> }.into_any(),
                                    AdvancedKind::Dks { .. } => view! { <DksEditor open /> }.into_any(),
                                    AdvancedKind::ModTap { .. } => view! { <ModTapEditor open /> }.into_any(),
                                    AdvancedKind::Toggle { .. } => view! { <ToggleEditor open /> }.into_any(),
                                    AdvancedKind::OnRelease { .. } => view! { <ReleaseEditor open /> }.into_any(),
                                }}
                                <Timeline scene=Signal::derive(move || entry().and_then(|a| scene_in(app, &a))) />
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
                <Show when=move || editor.get().is_none()>
                    <div class="tools">
                        <h2>"Ready-made"</h2>
                        <Segmented
                            label="Show"
                            options=Signal::stored(vec![(0, "All".into()), (1, "Games".into()), (2, "Typing".into())])
                            value=filter
                            set=Callback::new(move |f| filter.set(f))
                        />
                    </div>
                    {preview}
                    <div class="presets">{presets}</div>
                    <p class="hint">{READ}</p>
                    <p class="hint">{RULES}</p>
                </Show>
            </div>
        </section>
    }
}

pub type Open = RwSignal<Option<u8>>;

/// Read and write the open entry. The write goes to the screen only until `commit`.
pub fn access(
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
        <h3>"While both are held"</h3>
        <div class="presets" role="radiogroup" aria-label="While both are held">
            {SOCD
                .iter()
                .map(|&(m, name, help)| {
                    let scene = move || {
                        let a = get();
                        let AdvancedKind::Socd { partner, .. } = a.kind else { return None };
                        scene_in(app, &AdvancedKey { kind: AdvancedKind::Socd { partner, mode: m, both_um: 0 }, ..a })
                    };
                    let choose = Callback::new(move |()| {
                        let (partner, _, both_um) = untrack(parts);
                        put(AdvancedKind::Socd { partner, mode: m, both_um });
                        commit.run(());
                    });
                    view! {
                        <Choice name help chosen=Signal::derive(move || parts().1 == m) choose>
                            <Glance scene=Signal::derive(scene) compare=true />
                        </Choice>
                    }
                })
                .collect_view()}
        </div>
        <p class="hint">{READ}</p>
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
        <p class="hint">{RULES}</p>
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
            help="Off: another key pressed that early makes it a tap."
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

#[component]
fn ReleaseEditor(open: Open) -> impl IntoView {
    let app = use_app();
    let (get, put, commit) = access(app, open);
    let parts = move || match get().kind {
        AdvancedKind::OnRelease { code, hold_ms } => (code, hold_ms),
        _ => (0, 40),
    };
    view! {
        <h2>{key_title(app, open)} ": key on release"</h2>
        <p class="hint">"The key works as usual. Letting go of it presses another key for a moment."</p>
        <div class="pair">
            <label>"Then press" <CodeSelect label="Then press" value=Signal::derive(move || parts().0) set=Callback::new(move |code| {
                put(AdvancedKind::OnRelease { code, hold_ms: untrack(parts).1 });
                commit.run(());
            }) /></label>
        </div>
        <Range
            label="For"
            value=Signal::derive(move || parts().1 as f64)
            min=5.0
            max=Signal::derive(|| 300.0)
            step=5.0
            unit="ms"
            on_input=Callback::new(move |v: f64| put(AdvancedKind::OnRelease { code: untrack(parts).0, hold_ms: v as u16 }))
            on_change=commit
        />
        <p class="hint">{RULES}</p>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_fit_together_and_apply_once() {
        let mut base = vec![W, A, S, D, CTRL, CAPS, SHIFT, ALT, TAB, 0xE5, 0xE6, 0x0301, 0xE4, 0x2D, 0x2E];
        base.extend(0x1E..=0x27);
        let all = |_: u8| true;
        let mut slots = vec![AdvancedKey::default(); 32];
        let mut used = Vec::new();
        for _ in 0..2 {
            for p in PRESETS {
                for (slot, a) in place(p, &base, &all, &slots).expect(p.name) {
                    slots[slot as usize] = a;
                }
            }
            let mut now: Vec<_> = slots.iter().map(|a| format!("{a:?}")).collect();
            now.sort();
            used.push(now);
        }
        assert_eq!(used[0], used[1]);
        let count = |f: fn(&AdvancedKind) -> bool| slots.iter().filter(|a| f(&a.kind)).count();
        // Of those for the same key, the later one is left.
        assert_eq!(count(|k| matches!(k, AdvancedKind::ModTap { .. })), 1 + 4 + 12);
        assert_eq!(count(|k| matches!(k, AdvancedKind::Toggle { .. })), 1);
        let mut keys: Vec<_> = slots.iter().flat_map(limited).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n, "a key is in two of them");

        assert!(place(&PRESETS[0], &[W, A, S], &all, &slots).is_none(), "D is missing");
        assert!(place(&PRESETS[0], &base, &|k| k != 3, &slots).is_none(), "D is not mounted");
        assert!(place(&PRESETS[2], &base, &all, &slots[..1]).is_none(), "no room");
    }

    #[test]
    fn every_preset_can_be_shown() {
        use super::super::timeline::play;
        let base = [W, A, S, D, CTRL, CAPS, SHIFT, ALT, TAB, 0xE5, 0xE6, 0x65, 0xE4, 0x2D, 0x2E, 0x1E]
            .into_iter()
            .chain(0x1F..=0x27)
            .collect::<Vec<u16>>();
        let actuation = vec![Actuation::default(); base.len()];
        for p in PRESETS {
            let changes = place(p, &base, &|_| true, &[AdvancedKey::default(); 32]).unwrap();
            let played = play(&scene(&changes[0].1, &base, &actuation).unwrap()).unwrap();
            assert!(!played.sent.is_empty(), "{}", p.name);
        }
    }
}
