use heh_core::Event;
use heh_protocol::*;
use heh_sim::*;

/// The demo must stay in step with the PCB.
#[test]
fn geometry_matches_the_pcb() {
    let text = include_str!("../../../firmware/key_positions.json");
    let json: serde_json::Value = serde_json::from_str(text).unwrap();
    let shapes = heh87::SHAPES;
    for k in json["keys"].as_array().unwrap() {
        let (id, name) = (k["id"].as_u64().unwrap(), k["name"].as_str().unwrap());
        let mut own = shapes.iter().filter(|s| s.key as u64 + 1 == id).peekable();
        assert!(own.peek().is_some(), "{name} is missing");
        for s in own {
            let x = (s.x as f64 + s.w as f64 / 2.0) / 16.0;
            let y = (s.y as f64 + s.h as f64 / 2.0) / 16.0;
            // The stepped cap is centred on 1.75u while its stem is not.
            let want = if name == "CAPS_STEP" { 0.875 } else { k["x_u"].as_f64().unwrap() };
            assert_eq!((x, y), (want, k["y_u"].as_f64().unwrap()), "{name}");
        }
    }
}

#[test]
fn no_caps_overlap_in_any_layout() {
    let shapes = heh87::SHAPES;
    for bits in 0..1u8 << heh87::GROUPS.len() {
        let layout: Vec<u8> = (0..heh87::GROUPS.len()).map(|g| bits >> g & 1).collect();
        let on: Vec<_> = shapes.iter().filter(|s| s.visible(&layout)).collect();
        for (i, a) in on.iter().enumerate() {
            for b in &on[i + 1..] {
                let apart = a.x + a.w as u16 <= b.x
                    || b.x + b.w as u16 <= a.x
                    || a.y + a.h as u16 <= b.y
                    || b.y + b.h as u16 <= a.y;
                assert!(apart, "{a:?} overlaps {b:?} with {layout:?}");
            }
        }
    }
}

#[test]
fn travel_is_accurate_and_presses_register() {
    let mut b = VirtualBoard::new();
    b.press(16, 0.5);
    b.tick(200);
    let a = b.analog(16).unwrap();
    assert!((a.travel_um as i32 - 2000).abs() < 20, "{a:?}");
    assert!(a.pressed);
    assert!(!b.analog(17).unwrap().pressed);
    b.release_all();
    b.tick(200);
    assert_eq!((b.analog(16).unwrap().travel_um, b.analog(16).unwrap().pressed), (0, false));
}

#[test]
fn heat_does_not_cause_presses() {
    let mut b = VirtualBoard::new();
    for _ in 0..500 {
        b.heat_drift += 0.4;
        b.tick(200);
    }
    assert!((0..97).all(|k| b.analog(k).unwrap().travel_um == 0));
}

#[test]
fn snap_tap_on_the_board() {
    let mut b = VirtualBoard::new();
    let slot = AdvancedKey {
        layer: 0,
        key: 16,
        kind: AdvancedKind::Socd { partner: 18, mode: SocdMode::LastInput, both_um: 0 },
    };
    let mut data = vec![0; AdvancedKey::SIZE];
    slot.write(&mut Writer::new(&mut data));
    b.write_blob(Blob::Advanced, 0, 0, &data).unwrap();
    let pressed = |b: &VirtualBoard| [16, 18].map(|k| b.analog(k).unwrap().pressed);
    b.press(16, 1.0);
    b.tick(200);
    assert_eq!(pressed(&b), [true, false]);
    b.press(18, 1.0);
    b.tick(200);
    assert_eq!(pressed(&b), [false, true]);
    b.press(18, 0.0);
    b.tick(200);
    assert_eq!(pressed(&b), [true, false]);
}

#[test]
fn guided_calibration() {
    let mut b = VirtualBoard::new();
    b.heat_drift = 200.0;
    b.start_calibration(CalibrationPhase::Rest).unwrap();
    b.tick(200);
    assert_eq!(b.calibration_status().phase, CalibrationPhase::Rest);
    (0..10).for_each(|_| b.tick(200));
    assert_eq!(b.calibration_status().phase, CalibrationPhase::Idle);

    b.start_calibration(CalibrationPhase::Bottom).unwrap();
    assert_eq!(b.calibration_status(), CalibrationStatus { phase: CalibrationPhase::Bottom, done: 0, total: 86 });
    b.press(16, 1.0);
    b.tick(200);
    assert!(!b.analog(16).unwrap().pressed, "must not type while calibrating");
    b.release_all();
    b.tick(200);
    assert_eq!(b.calibration_status().done, 1);
    b.start_calibration(CalibrationPhase::Idle).unwrap();

    b.press(16, 0.5);
    b.press(17, 0.5);
    b.tick(200);
    for k in [16, 17] {
        let z = b.analog(k).unwrap().travel_um as i32;
        assert!((z - 2000).abs() < 30, "key {k}: {z}");
    }
}

#[test]
fn hostile_reports_never_panic() {
    let mut b = VirtualBoard::new();
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) as u8
    };
    for i in 0..60_000 {
        let command = Command::ALL[next() as usize % Command::ALL.len()];
        let n = next() as usize % (MAX_PAYLOAD + 1);
        let payload: Vec<u8> = (0..n).map(|j| if j < 4 { next() % 12 } else { next() }).collect();
        let reply = handle(&mut b, &Packet::request(command, i as u8, &payload).0);
        assert!(Packet::parse(&reply.packet.0).is_ok());
        assert_eq!(reply.packet.seq(), i as u8);
        if i % 500 == 0 {
            b.tick(3);
        }
    }
    for n in [0, 1, 63, 65] {
        assert_eq!(handle(&mut b, &vec![1; n]).packet.status(), Ok(Status::BadLength));
    }
    assert_eq!(handle(&mut b, &[1; 64]).packet.status(), Ok(Status::BadCrc));
}

#[test]
fn positions_outside_the_layout_never_type() {
    let mut b = VirtualBoard::new();
    let shapes = heh87::SHAPES;
    let hidden = shapes.iter().find(|s| !shapes.iter().any(|o| o.key == s.key && o.visible(&b.layout()))).unwrap().key;
    b.press(hidden, 1.0);
    b.press(16, 1.0);
    b.tick(200);
    assert!(b.analog(16).unwrap().pressed);
    assert!(!b.analog(hidden).unwrap().pressed);
}

#[test]
fn wkl_blocks_both_win_keys() {
    let mut b = VirtualBoard::new();
    let group = heh87::GROUPS.iter().position(|g| g.name == "Win keys").unwrap() as u8;
    let win = [23 - 1, 66 - 1];
    // ANSI with Win keys out of the box.
    assert_eq!(b.layout(), [0; MAX_LAYOUT_GROUPS]);
    for (choice, works) in [(0, true), (1, false), (0, true)] {
        b.set_layout(group, choice).unwrap();
        for k in win {
            b.press(k, 1.0);
            b.tick(200);
            assert_eq!(b.take_events().iter().any(|e| matches!(e.1, Event::Down(_))), works && k == win[0]);
            b.release_all();
            b.tick(200);
            b.take_events();
        }
    }
}

fn set<T: Wire>(b: &mut VirtualBoard, blob: Blob, index: u8, at: usize, value: &T) {
    let mut data = vec![0; T::SIZE];
    value.write(&mut Writer::new(&mut data));
    b.write_blob(blob, index, at * T::SIZE, &data).unwrap();
}

#[test]
fn the_board_types_what_was_configured() {
    let mut b = VirtualBoard::new();
    let tap_hold = AdvancedKind::ModTap { tap: 0x29, hold: 0xE0, term_ms: 200, hold_on_other: true };
    set(&mut b, Blob::Advanced, 0, 0, &AdvancedKey { layer: 0, key: 16, kind: tap_hold });
    let typed = |b: &mut VirtualBoard, depth: f32, ms: u32| {
        b.press(16, depth);
        (0..ms).for_each(|_| b.tick(1));
        b.take_events().into_iter().map(|e| e.1).collect::<Vec<_>>()
    };
    let mut events = typed(&mut b, 1.0, 100);
    events.extend(typed(&mut b, 0.0, 150));
    assert_eq!(events, [Event::Down(0x29), Event::Up(0x29)]);
    let mut events = typed(&mut b, 1.0, 400);
    events.extend(typed(&mut b, 0.0, 150));
    assert_eq!(events, [Event::Down(0xE0), Event::Up(0xE0)]);

    // A key that switches the profile takes the new keymap along.
    b.write_blob(Blob::Keymap, 0, 17 * 2, &keycode::system::PROFILE_NEXT.to_le_bytes()).unwrap();
    b.press(17, 1.0);
    b.tick(200);
    assert_eq!(b.settings().profile, 1);
    b.release_all();
    b.tick(200);
    b.take_events();
    assert_eq!(typed(&mut b, 1.0, 100), [Event::Down(4)], "plain A in the other profile");
}

/// Magnets reach the next sensor, but the dead zone takes care of that.
#[test]
fn neighbours_feel_a_key_but_do_not_move() {
    let mut b = VirtualBoard::new();
    let mean = |b: &mut VirtualBoard, k: u8| {
        (0..200)
            .map(|_| {
                b.tick(1);
                b.analog(k).unwrap().raw as f64
            })
            .sum::<f64>()
            / 200.0
    };
    let before = mean(&mut b, 17);
    b.press(16, 1.0);
    b.press(18, 1.0);
    b.tick(200);
    let moved = mean(&mut b, 17) - before;
    assert!((30.0..120.0).contains(&moved), "{moved}");
    assert_eq!(b.analog(17).unwrap().travel_um, 0);
}

#[test]
fn a_group_on_the_board() {
    let mut b = VirtualBoard::new();
    let store = |b: &mut VirtualBoard, others| {
        let slot = AdvancedKey {
            layer: 0,
            key: 16,
            kind: AdvancedKind::Group { others, mode: GroupMode::LastTwo, turn_ms: 30 },
        };
        let mut data = vec![0; AdvancedKey::SIZE];
        slot.write(&mut Writer::new(&mut data));
        b.write_blob(Blob::Advanced, 0, 0, &data)
    };
    assert_eq!(store(&mut b, [17, 17, NONE, NONE, NONE]), Err(Status::Invalid), "twice the same key");
    assert_eq!(store(&mut b, [17, 97, NONE, NONE, NONE]), Err(Status::Invalid), "no such key");
    store(&mut b, [17, 18, NONE, NONE, NONE]).unwrap();
    for k in [16, 17, 18, 19] {
        b.press(k, 1.0);
        b.tick(200);
    }
    assert_eq!([16, 17, 18, 19].map(|k| b.analog(k).unwrap().pressed), [false, true, true, true]);
}
