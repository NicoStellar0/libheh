use heh_core::{Mouse, MouseReport, Pad};
use heh_protocol::keycode::mouse;
use heh_protocol::{PadInput, PadOptions};
use PadInput::*;

/// Output equal to depth.
fn straight() -> PadOptions {
    PadOptions { curve: [[0, 0], [85, 85], [170, 170], [255, 255]], ..Default::default() }
}

fn pad(keys: &[(PadInput, u16)]) -> Pad {
    let mut p = Pad::default();
    keys.iter().for_each(|(i, d)| p.add(*i, *d > 20_000, *d));
    p
}

#[test]
fn report_has_the_layout_of_the_xbox_driver() {
    let p = pad(&[(A, 65535), (Up, 65535), (B, 100), (RightTrigger, 65535), (LeftStickLeft, 65535)]);
    let mut want = [0; 20];
    want[1] = 20;
    want[2] = 0x01;
    want[3] = 0x10;
    want[5] = 255;
    want[6..8].copy_from_slice(&(-32767i16).to_le_bytes());
    assert_eq!(p.report(&straight()), want);
    assert!(p.is_pressed(A) && !p.is_pressed(B) && !p.is_pressed(LeftTrigger));
    // Every button has a bit of its own.
    let bits: Vec<_> = PadInput::ALL[1..16]
        .iter()
        .map(|i| u16::from_le_bytes(pad(&[(*i, 65535)]).report(&straight())[2..4].try_into().unwrap()))
        .collect();
    assert_eq!(bits.iter().fold(0, |a, b| a | b).count_ones(), 15);
    assert!(bits.iter().all(|b| b.count_ones() == 1));
}

#[test]
fn sticks_follow_the_depth() {
    let o = straight();
    let mut last = -1;
    for d in (0..=65535).step_by(13) {
        let [x, y, ..] = pad(&[(LeftStickRight, d)]).sticks(&o);
        assert!(x as i32 >= last && y == 0, "{d}");
        assert!((x as i32 - d as i32 / 2).abs() <= 2, "{d} gives {x}");
        last = x as i32;
    }
    // Two keys fully down: 45 degrees, and still inside the circle.
    let both = [(LeftStickRight, 65535), (LeftStickUp, 65535)];
    let [x, y, ..] = pad(&both).sticks(&o);
    assert_eq!((x, y), (23169, 23169));
    let square = PadOptions { square: true, ..o };
    assert_eq!(pad(&both).sticks(&square), [32767, 32767, 0, 0]);
    // The second stick is independent.
    assert_eq!(pad(&[(RightStickDown, 65535)]).sticks(&o), [0, 0, 0, -32767]);
}

#[test]
fn opposite_directions() {
    let keys = [(LeftStickLeft, 60000), (LeftStickRight, 20000)];
    let deeper = pad(&keys).sticks(&straight())[0];
    let less = pad(&keys).sticks(&PadOptions { deeper_wins: false, ..straight() })[0];
    assert!((deeper + 30000).abs() < 3 && (less + 20000).abs() < 3, "{deeper} {less}");
    // Two keys for the same direction: the deeper one.
    assert_eq!(pad(&[(LeftTrigger, 65535), (LeftTrigger, 300)]).triggers(&straight()), [255, 0]);
}

#[test]
fn curve_has_dead_ends_and_may_fall() {
    let o = PadOptions { curve: [[20, 50], [100, 200], [180, 100], [240, 255]], ..Default::default() };
    assert!(o.is_valid());
    let at = |d: u16| pad(&[(LeftTrigger, d * 257)]).triggers(&o)[0];
    assert_eq!(
        [at(0), at(20), at(60), at(100), at(140), at(180), at(240), at(255)],
        [0, 0, 125, 200, 150, 100, 255, 255]
    );
    assert!(!PadOptions { curve: [[20, 0], [20, 9], [30, 9], [40, 9]], ..o }.is_valid());
    assert!(PadOptions::default().is_valid());
}

fn run(m: &mut Mouse, ms: u32) -> Vec<MouseReport> {
    (0..ms)
        .filter_map(|_| {
            m.tick();
            m.next_report()
        })
        .collect()
}

#[test]
fn the_pointer_speeds_up_and_stops() {
    let mut m = Mouse::default();
    m.set(mouse::RIGHT, true);
    let way = |r: &[MouseReport]| r.iter().map(|r| r.x as i32).sum::<i32>();
    let first = way(&run(&mut m, 100));
    run(&mut m, 900);
    let later = way(&run(&mut m, 100));
    assert!((25..45).contains(&first) && (159..=161).contains(&later), "{first} {later}");
    m.set(mouse::LEFT, true);
    assert_eq!(run(&mut m, 50), [], "both directions");
    m.set(mouse::RIGHT, false);
    assert!(way(&run(&mut m, 20)) < 0);
    m.set(mouse::LEFT, false);
    assert_eq!(run(&mut m, 50), []);
    // Nobody listens for a while: no jump across the screen afterwards.
    m.set(mouse::DOWN, true);
    (0..5000).for_each(|_| m.tick());
    assert_eq!(m.next_report().unwrap().y, 127);
}

#[test]
fn wheel_and_buttons() {
    let mut m = Mouse::default();
    m.set(mouse::WHEEL_UP, true);
    let notches = run(&mut m, 121);
    assert_eq!(notches.iter().map(|r| r.wheel).collect::<Vec<_>>(), [1, 1, 1]);
    m.set(mouse::WHEEL_UP, false);
    m.set(mouse::BUTTON + 1, true);
    assert_eq!(run(&mut m, 10), [MouseReport { buttons: 2, ..Default::default() }]);
    m.set(mouse::BUTTON + 1, false);
    assert_eq!(run(&mut m, 10), [MouseReport::default()]);
    m.set(4, true);
    assert_eq!(run(&mut m, 10), []);
}
