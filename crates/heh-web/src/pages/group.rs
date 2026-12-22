//! Keys that limit each other.

use super::{
    behaviour::{access, Open, READ, RULES},
    timeline::{Glance, Scene},
};
use crate::{
    state::use_app,
    ui::{picture::Choice, Range},
};
use heh_protocol::*;
use leptos::prelude::*;

const MODES: [(GroupMode, &str, &str); 6] = [
    (GroupMode::Last, "Last press wins", "The older keys resume when the newer one is released."),
    (GroupMode::First, "First press wins", "The others are ignored until it is released."),
    (GroupMode::Listed, "Lowest number wins", "The numbers on the keys above are the ranking."),
    (GroupMode::Deepest, "Deepest press wins", "Compares how far the keys are down."),
    (GroupMode::LastTwo, "The last two", "Never more than two at a time."),
    (
        GroupMode::Turns,
        "Take turns",
        "Held keys are pressed one after the other, over and over. A single one just stays down.",
    ),
];

pub fn name(mode: GroupMode) -> &'static str {
    MODES.iter().find(|m| m.0 == mode).map_or("", |m| m.1)
}

pub fn new(_: u8, d: u8) -> AdvancedKind {
    AdvancedKind::Group { others: fill(&[d]), mode: GroupMode::Last, turn_ms: 30 }
}

fn fill(keys: &[u8]) -> [u8; GROUP_KEYS - 1] {
    std::array::from_fn(|i| keys.get(i).copied().unwrap_or(NONE))
}

/// Keys of a group in their order, nothing for other kinds.
pub fn members(a: &AdvancedKey) -> Vec<u8> {
    match a.kind {
        AdvancedKind::Group { others, .. } => std::iter::once(a.key).chain(others).filter(|k| *k != NONE).collect(),
        _ => Vec::new(),
    }
}

pub fn place(a: &AdvancedKey, key: u8) -> Option<usize> {
    members(a).iter().position(|k| *k == key)
}

/// The group with a key added or taken out, if it still has a valid size.
pub fn toggled(a: AdvancedKey, key: u8) -> Option<AdvancedKey> {
    let AdvancedKind::Group { mode, turn_ms, .. } = a.kind else { return None };
    let mut keys = members(&a);
    match place(&a, key) {
        Some(i) => {
            keys.remove(i);
        }
        None => keys.push(key),
    }
    (2..=GROUP_KEYS).contains(&keys.len()).then(|| AdvancedKey {
        key: keys[0],
        kind: AdvancedKind::Group { others: fill(&keys[1..]), mode, turn_ms },
        ..a
    })
}

/// Three keys, enough to show every mode.
fn example(mode: GroupMode) -> Scene {
    Scene {
        cast: [0x1E, 0x1F, 0x20].map(|c| (c, Actuation::default())).to_vec(),
        kind: AdvancedKind::Group { others: fill(&[1, 2]), mode, turn_ms: 60 },
    }
}

#[component]
pub fn GroupEditor(open: Open) -> impl IntoView {
    let app = use_app();
    let (get, put, commit) = access(app, open);
    let parts = move || match get().kind {
        AdvancedKind::Group { others, mode, turn_ms } => (others, mode, turn_ms),
        _ => (fill(&[]), GroupMode::Last, 30),
    };
    view! {
        <h2>"Key group"</h2>
        <p class="hint">{format!("Click keys on the board to add them or take them out, up to {GROUP_KEYS}.")}</p>
        <h3>"While several are held"</h3>
        <div class="presets" role="radiogroup" aria-label="While several are held">
            {MODES
                .iter()
                .map(|&(m, name, help)| {
                    let choose = Callback::new(move |()| {
                        let (others, _, turn_ms) = untrack(parts);
                        put(AdvancedKind::Group { others, mode: m, turn_ms });
                        commit.run(());
                    });
                    view! {
                        <Choice name help chosen=Signal::derive(move || parts().1 == m) choose>
                            <Glance scene=Signal::stored(Some(example(m))) compare=true />
                        </Choice>
                    }
                })
                .collect_view()}
        </div>
        <p class="hint">{READ}</p>
        <Show when=move || parts().1 == GroupMode::Turns>
            <Range
                label="Each key stays down for"
                value=Signal::derive(move || parts().2 as f64)
                min=5.0
                max=Signal::derive(|| 300.0)
                step=5.0
                unit="ms"
                on_input=Callback::new(move |v: f64| {
                    let (others, mode, _) = untrack(parts);
                    put(AdvancedKind::Group { others, mode, turn_ms: v as u16 })
                })
                on_change=commit
            />
        </Show>
        <p class="hint">{RULES}</p>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_join_and_leave_in_order() {
        let start = AdvancedKey { layer: 0, key: 5, kind: new(5, 7) };
        assert_eq!(members(&start), [5, 7]);
        assert_eq!(toggled(start, 7), None, "one key is no group");
        let mut a = start;
        for k in 10..14 {
            a = toggled(a, k).unwrap();
        }
        assert_eq!(toggled(a, 20), None, "full");
        // The first one leaves and the next takes its place.
        let a = toggled(a, 5).unwrap();
        assert_eq!((a.key, members(&a), place(&a, 10)), (7, vec![7, 10, 11, 12, 13], Some(1)));
    }
}
