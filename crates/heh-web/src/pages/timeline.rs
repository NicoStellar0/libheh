//! What a behaviour does, played on a second simulated keyboard: a scripted
//! hand above, and below what this makes the computer see.

use super::group;
use crate::{
    keys,
    state::App,
    ui::picture::{Lane, Lanes},
};
use heh_core::Event;
use heh_protocol::*;
use heh_sim::VirtualBoard;
use leptos::prelude::*;

/// Sensors of the simulated board that play the keys. Any that exist in every
/// layout will do.
const STAGE: [u8; GROUP_KEYS] = [16, 17, 18, 25, 26, 44];

/// One behaviour with everything it needs, independent of the real keyboard.
#[derive(Clone, PartialEq, Debug)]
pub struct Scene {
    /// Keycode and actuation of the keys involved, the owner first.
    pub cast: Vec<(u16, Actuation)>,
    /// Refers to the keys by their place in `cast`.
    pub kind: AdvancedKind,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Played {
    pub length: u32,
    /// Depth of every key per millisecond, 0 to 1, and whether it counts as pressed.
    pub hands: Vec<(String, Vec<f32>)>,
    /// Name and spans in milliseconds of everything that was sent.
    pub sent: Vec<(String, Vec<(u32, u32)>)>,
}

/// Take the keys of an entry out of a profile.
pub fn scene(a: &AdvancedKey, base: &[u16], actuation: &[Actuation]) -> Option<Scene> {
    let mut keys = vec![a.key];
    let kind = match a.kind {
        AdvancedKind::Empty => return None,
        AdvancedKind::Socd { partner, mode, both_um } => {
            keys.push(partner);
            AdvancedKind::Socd { partner: 1, mode, both_um }
        }
        AdvancedKind::Group { mode, turn_ms, .. } => {
            keys = group::members(a);
            let others = std::array::from_fn(|i| if i + 1 < keys.len() { i as u8 + 1 } else { NONE });
            AdvancedKind::Group { others, mode, turn_ms }
        }
        kind => kind,
    };
    let member = |k: &u8| Some((*base.get(*k as usize)?, *actuation.get(*k as usize)?));
    Some(Scene { cast: keys.iter().map(member).collect::<Option<_>>()?, kind })
}

/// `(when, which key, how deep)`
type Move = (u32, usize, f32);

fn script(scene: &Scene) -> (Vec<Move>, u32) {
    match scene.kind {
        // Both halfway, then both at the bottom.
        AdvancedKind::Socd { both_um: 1.., .. } => {
            (vec![(40, 0, 0.75), (160, 1, 0.55), (420, 0, 1.0), (440, 1, 1.0), (680, 1, 0.0), (760, 0, 0.0)], 840)
        }
        // The weight moves from one key to the other and back.
        AdvancedKind::Socd { mode: SocdMode::Deeper, .. } => (
            vec![
                (40, 0, 1.0),
                (160, 1, 0.55),
                (300, 1, 1.0),
                (320, 0, 0.55),
                (540, 0, 1.0),
                (560, 1, 0.55),
                (720, 1, 0.0),
                (780, 0, 0.0),
            ],
            860,
        ),
        AdvancedKind::Socd { .. } | AdvancedKind::Group { .. } => {
            let n = scene.cast.len() as u32;
            let mut moves = Vec::new();
            // Each finger joins before the one in front of it has gone.
            for i in 0..n {
                moves.push((40 + i * 180, i as usize, if i % 2 == 0 { 0.75 } else { 1.0 }));
                moves.push((40 + n * 180 + (n - 1 - i) * 180, i as usize, 0.0));
            }
            moves.sort_by_key(|m| m.0);
            (moves, 40 + n * 360 + 80)
        }
        AdvancedKind::Dks { bottom_um, .. } => {
            let above = (bottom_um as f32 / 4000.0 - 0.12).clamp(0.2, 0.9);
            (vec![(40, 0, above), (240, 0, 1.0), (460, 0, above), (640, 0, 0.0)], 820)
        }
        AdvancedKind::ModTap { term_ms, .. } => {
            let hold = term_ms as u32 + 320;
            (vec![(40, 0, 1.0), (130, 0, 0.0), (400, 0, 1.0), (400 + hold, 0, 0.0)], 540 + hold)
        }
        AdvancedKind::Toggle { .. } => (vec![(40, 0, 1.0), (130, 0, 0.0), (560, 0, 1.0), (650, 0, 0.0)], 820),
        AdvancedKind::OnRelease { hold_ms, .. } => (vec![(40, 0, 1.0), (340, 0, 0.0)], 560 + hold_ms as u32),
        AdvancedKind::Empty => (Vec::new(), 0),
    }
}

/// The order that tells the modes of pairs and groups apart.
fn comparison(scene: &Scene) -> (Vec<Move>, u32) {
    match scene.kind {
        AdvancedKind::Socd { mode: SocdMode::Deeper, .. } => script(scene),
        AdvancedKind::Socd { .. } => {
            let (a, b) = ([(40, 0, 1.0), (160, 1, 1.0), (300, 1, 0.0), (420, 0, 0.0)], 480);
            let other_way = a.map(|(t, key, z)| (t + b, 1 - key, z));
            (a.into_iter().chain(other_way).collect(), 2 * b)
        }
        AdvancedKind::Group { .. } => {
            let order = [(1, 0.6), (2, 1.0), (0, 0.8)];
            let mut moves: Vec<Move> = Vec::new();
            for (i, (key, depth)) in (0..).zip(order) {
                moves.push((40 + i * 140, key, depth));
                moves.push((820 - i * 140, key, 0.0));
            }
            moves.sort_by_key(|m| m.0);
            (moves, 880)
        }
        _ => script(scene),
    }
}

pub fn play(scene: &Scene) -> Option<Played> {
    play_moves(scene, script(scene))
}

fn play_moves(scene: &Scene, (moves, length): (Vec<Move>, u32)) -> Option<Played> {
    let mut board = VirtualBoard::new();
    let mut write = |blob: Blob, offset: usize, record: &[u8]| board.write_blob(blob, 0, offset, record).ok();
    let mut record = [0; AdvancedKey::SIZE];
    for ((code, actuation), at) in scene.cast.iter().zip(STAGE) {
        write(Blob::Keymap, at as usize * 2, &code.to_le_bytes())?;
        actuation.write(&mut Writer::new(&mut record));
        write(Blob::Actuation, at as usize * Actuation::SIZE, &record[..Actuation::SIZE])?;
    }
    let kind = match scene.kind {
        AdvancedKind::Socd { partner, mode, both_um } => {
            AdvancedKind::Socd { partner: STAGE[partner as usize], mode, both_um }
        }
        AdvancedKind::Group { others, mode, turn_ms } => {
            let others = others.map(|o| STAGE.get(o as usize).copied().unwrap_or(NONE));
            AdvancedKind::Group { others, mode, turn_ms }
        }
        kind => kind,
    };
    let mut record = [0; AdvancedKey::SIZE];
    AdvancedKey { layer: 0, key: STAGE[0], kind }.write(&mut Writer::new(&mut record));
    write(Blob::Advanced, 0, &record)?;

    let mut hands = vec![Vec::with_capacity(length as usize); scene.cast.len()];
    let mut sent: Vec<(u16, Vec<(u32, u32)>)> = Vec::new();
    for t in 0..length {
        for (_, key, depth) in moves.iter().filter(|m| m.0 == t) {
            board.press(STAGE[*key], *depth);
        }
        board.tick(1);
        for (hand, at) in hands.iter_mut().zip(STAGE) {
            hand.push(board.analog(at)?.travel_um as f32 / 4000.0);
        }
        for (_, event) in board.take_events() {
            let (code, down) = match event {
                Event::Down(c) => (c, true),
                Event::Up(c) => (c, false),
                Event::System(c) => (c, true),
            };
            let place = sent.iter().position(|s| s.0 == code).unwrap_or_else(|| {
                sent.push((code, Vec::new()));
                sent.len() - 1
            });
            let spans = &mut sent[place].1;
            match spans.last_mut().filter(|_| !down) {
                Some(last) => last.1 = t,
                None => spans.push((t, length)),
            }
        }
    }
    let names = scene.cast.iter().map(|c| keys::long_name(c.0));
    Some(Played {
        length,
        hands: names.zip(hands).collect(),
        sent: sent.into_iter().map(|(c, spans)| (keys::long_name(c), spans)).collect(),
    })
}

/// The entry as it would be in the profile that is being edited.
pub fn scene_in(app: App, a: &AdvancedKey) -> Option<Scene> {
    app.profile.with(|p| scene(a, p.keymap.first()?, &p.actuation))
}

/// A key that is both touched and sent gets one row.
fn lanes(p: Played) -> Vec<Lane> {
    let share = |t: u32| t as f32 / p.length.max(1) as f32;
    let mut lanes: Vec<Lane> = p
        .hands
        .into_iter()
        .map(|(name, z)| Lane { name, finger: z.into_iter().step_by(8).collect(), sent: Vec::new() })
        .collect();
    for (name, spans) in p.sent {
        let sent = spans.into_iter().map(|(a, b)| (share(a), share(b))).collect();
        match lanes.iter_mut().find(|l| l.name == name) {
            Some(l) => l.sent = sent,
            None => lanes.push(Lane { name, finger: Vec::new(), sent }),
        }
    }
    lanes
}

/// A behaviour at a glance. With `compare` it shows how its mode differs from
/// the others.
#[component]
pub fn Glance(#[prop(into)] scene: Signal<Option<Scene>>, #[prop(optional)] compare: bool) -> impl IntoView {
    let lanes = Memo::new(move |_| {
        let s = scene.get()?;
        play_moves(&s, if compare { comparison(&s) } else { script(&s) }).map(lanes)
    });
    view! { <Lanes lanes=Signal::derive(move || lanes.get().unwrap_or_default()) /> }
}

#[component]
pub fn Timeline(#[prop(into)] scene: Signal<Option<Scene>>) -> impl IntoView {
    let played = Memo::new(move |_| scene.get().as_ref().and_then(play));
    let percent = |t: u32, length: u32| t as f32 / length.max(1) as f32 * 100.0;
    let rows = move || {
        let p = played.get()?;
        let hands = p
            .hands
            .iter()
            .map(|(name, depth)| {
                let mut line = String::from("0,0 ");
                for (t, z) in depth.iter().enumerate().step_by(5) {
                    line.push_str(&format!("{t},{:.3} ", z.min(1.0)));
                }
                line.push_str(&format!("{},0", p.length));
                view! {
                    <dt>{name.clone()}</dt>
                    <dd>
                        <svg viewBox=format!("0 0 {} 1", p.length) preserveAspectRatio="none" aria-hidden="true">
                            <polygon points=line />
                        </svg>
                    </dd>
                }
            })
            .collect_view();
        let sent = p
            .sent
            .iter()
            .map(|(name, spans)| {
                let bars = spans
                    .iter()
                    .map(|(from, to)| {
                        let style =
                            format!("left:{:.2}%;width:{:.2}%", percent(*from, p.length), percent(to - from, p.length));
                        view! { <i style=style title=format!("{} ms", to - from)></i> }
                    })
                    .collect_view();
                view! { <dt>{name.clone()}</dt><dd>{bars}</dd> }
            })
            .collect_view();
        Some(view! {
            <h3>"Your fingers"</h3>
            <dl class="hands">{hands}</dl>
            <h3>"What the computer sees"</h3>
            <dl class="sent">{sent}</dl>
            <p class="hint">{format!("{:.1} seconds, played by the same code that runs in the keyboard.", p.length as f32 / 1000.0)}</p>
        })
    };
    view! { <div class="timeline">{rows}</div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(kind: AdvancedKind, codes: &[u16]) -> Played {
        let cast = codes.iter().map(|c| (*c, Actuation::default())).collect();
        play(&Scene { cast, kind }).unwrap()
    }

    #[test]
    fn the_last_press_wins_and_the_first_comes_back() {
        let p = run(AdvancedKind::Socd { partner: 1, mode: SocdMode::LastInput, both_um: 0 }, &[4, 7]);
        assert_eq!(p.hands.len(), 2);
        let spans: Vec<_> = p.sent.iter().map(|s| (s.0.as_str(), s.1.len())).collect();
        assert_eq!(spans, [("A", 2), ("D", 1)]);
        let (a, d) = (&p.sent[0].1, &p.sent[1].1);
        assert!(a[0].1 <= d[0].0 && d[0].1 <= a[1].0 && a[1].1 < p.length);
    }

    #[test]
    fn pictures_tell_the_modes_apart() {
        let scene =
            |kind, codes: &[u16]| Scene { cast: codes.iter().map(|c| (*c, Actuation::default())).collect(), kind };
        let look = |s: Scene| lanes(play_moves(&s, comparison(&s)).unwrap());
        let mut pairs: Vec<_> = (0..)
            .map_while(SocdMode::from_u8)
            .map(|mode| look(scene(AdvancedKind::Socd { partner: 1, mode, both_um: 0 }, &[4, 7])))
            .collect();
        let others = [1, 2, NONE, NONE, NONE];
        pairs.extend(
            (0..)
                .map_while(GroupMode::from_u8)
                .map(|mode| look(scene(AdvancedKind::Group { others, mode, turn_ms: 60 }, &[4, 22, 7]))),
        );
        for (i, a) in pairs.iter().enumerate() {
            assert!(pairs[..i].iter().all(|b| a != b), "{i} looks like another");
        }
    }

    #[test]
    fn every_kind_shows_something() {
        let kinds = [
            AdvancedKind::Dks { codes: [4, 0xE1, 0, 0], actions: [2, 2 << 2 | 3 << 4, 0, 0], bottom_um: 3000 },
            AdvancedKind::ModTap { tap: 4, hold: 0xE1, term_ms: 200, hold_on_other: true },
            AdvancedKind::OnRelease { code: 7, hold_ms: 40 },
        ];
        for kind in kinds {
            assert_eq!(run(kind, &[4]).sent.len(), 2, "{kind:?}");
        }
        let toggled = run(AdvancedKind::Toggle { code: 0xE0, term_ms: 200 }, &[4]);
        assert!(toggled.sent[0].1[0].1 - toggled.sent[0].1[0].0 > 400);
    }

    #[test]
    fn groups_keep_their_order() {
        let a = AdvancedKey {
            layer: 0,
            key: 2,
            kind: AdvancedKind::Group { others: [0, 1, NONE, NONE, NONE], mode: GroupMode::Last, turn_ms: 30 },
        };
        let s = scene(&a, &[4, 5, 6], &[Actuation::default(); 3]).unwrap();
        assert_eq!(s.cast.iter().map(|c| c.0).collect::<Vec<_>>(), [6, 4, 5]);
        assert_eq!(
            s.kind,
            AdvancedKind::Group { others: [1, 2, NONE, NONE, NONE], mode: GroupMode::Last, turn_ms: 30 }
        );
        assert_eq!(play(&s).unwrap().sent.len(), 3);
    }
}
