mod common;
use common::*;
use heh_core::{Event, KeyEngine};
use heh_keyboard::{heh87, Lights, View};
use heh_protocol::*;

const REST: u16 = 32000;
const SPAN: i32 = 26000;

struct Hand {
    raw: [u16; KEYS],
    seed: u32,
}

impl Hand {
    fn new() -> Self {
        Self { raw: [REST; KEYS], seed: 1 }
    }
    /// Samples with noise of about 6 counts.
    fn samples(&mut self) -> [u16; KEYS] {
        self.raw.map(|v| {
            let mut n = 0;
            for _ in 0..4 {
                self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                n += (self.seed >> 16) as i32 % 11 - 5;
            }
            (v as i32 + n).clamp(0, 65535) as u16
        })
    }
    fn run(&mut self, k: &mut Heh87, ms: u32) -> Vec<Event> {
        let mut events = Vec::new();
        (0..ms * 8).for_each(|_| k.frame(&self.samples(), |e| events.push(e)));
        events
    }
    fn press(&mut self, key: usize, span: i32) {
        self.raw[key] = (REST as i32 + span) as u16;
    }
}

fn calibrated() -> Heh87 {
    let mut k = keyboard();
    let cal = Calibration {
        rest: REST,
        bottom: (REST as i32 + SPAN) as u16,
        noise_x10: 60,
        curve: 0,
        rest_ok: true,
        bottom_ok: true,
    };
    set_all(&mut k, Blob::Calibration, &cal);
    k.start();
    k
}

fn set_all<T: Wire>(k: &mut Heh87, blob: Blob, value: &T) {
    let mut data = vec![0; T::SIZE];
    value.write(&mut Writer::new(&mut data));
    (0..KEYS).for_each(|i| k.write_blob(blob, 0, i * T::SIZE, &data).unwrap());
}

/// Resting keys are checked in passing. That must not cost a single scan of
/// delay compared to an engine that always does the full work.
#[test]
fn saving_time_on_resting_keys_delays_nothing() {
    let mut k = calibrated();
    let act = Actuation { point_um: 200, press_um: 100, release_um: 100, rapid_trigger: true, continuous: false };
    set_all(&mut k, Blob::Actuation, &act);
    let mut hand = Hand::new();
    hand.run(&mut k, 50);
    let mut cal = [0; Calibration::SIZE];
    k.read_blob(Blob::Calibration, 0, 0, &mut cal).unwrap();
    let cal = Calibration::read(&mut Reader::new(&cal)).unwrap();
    let curve = heh87::MAGNET.curve(0, 4000);
    let settings = k.settings();
    let mut reference = [KeyEngine::default(); KEYS];
    // Scan of every press and release, from both.
    let mut changes = vec![[Vec::new(), Vec::new()]; KEYS];
    let mut was = [[false; 2]; KEYS];
    for f in 0..60_000i32 {
        // Every key bounces at a speed and phase of its own, except for Fn: with
        // it, others would switch the profile.
        for i in (0..80).filter(|i| *i != 65) {
            let t = (f + i * 137) % (900 + i * 13);
            let depth = if t < 200 { t * SPAN / 200 } else { (400 - t).max(0) * SPAN / 200 };
            hand.press(i as usize, depth);
        }
        let raw = hand.samples();
        k.frame(&raw, |_| {});
        for i in 0..80 {
            let want = reference[i].update(raw[i], &cal, &curve, &act, &settings);
            let now = [want, k.analog(i as u8).unwrap().pressed];
            (0..2).filter(|w| now[*w] != was[i][*w]).for_each(|w| changes[i][w].push(f));
            was[i] = now;
        }
    }
    let (mut late, mut count) = (0, 0);
    for [want, got] in &changes[..80] {
        assert_eq!(want.len(), got.len());
        for (want, got) in want.iter().zip(got) {
            // Heat is followed at another pace, which moves the odd one by a scan.
            assert!((want - got).abs() <= 1, "{want} {got}");
            late += got - want;
            count += 1;
        }
    }
    assert!(count > 5000);
    assert!((late as f64 / count as f64) < 0.01, "{late} scans late in {count} changes");
}

#[test]
fn a_new_keyboard_types_without_any_calibration() {
    for pole in [1, -1] {
        let mut k = keyboard();
        k.start();
        let mut hand = Hand::new();
        assert_eq!(k.calibration_status().phase, CalibrationPhase::Rest);
        hand.run(&mut k, 1600);
        assert_eq!(k.calibration_status().phase, CalibrationPhase::Idle);
        assert!(!k.dirty(), "nobody has edited anything");
        // The first stroke teaches the keyboard which pole it is.
        let stroke = |k: &mut Heh87, hand: &mut Hand| {
            let mut events = Vec::new();
            for step in (0..=100).chain((0..100).rev()) {
                hand.press(16, pole * SPAN * step / 100);
                events.extend(hand.run(k, 1));
            }
            events
        };
        assert_eq!(stroke(&mut k, &mut hand), [Event::Down(4), Event::Up(4)]);
        hand.press(16, pole * SPAN);
        hand.run(&mut k, 20);
        assert!(k.analog(16).unwrap().travel_um > 3900);
        hand.press(16, 0);
        assert_eq!(hand.run(&mut k, 20), [Event::Up(4)]);
    }
}

#[test]
fn guided_calibration_at_full_speed() {
    let mut k = calibrated();
    let mut hand = Hand::new();
    hand.raw = [REST + 300; KEYS];
    k.start_calibration(CalibrationPhase::Rest).unwrap();
    hand.run(&mut k, 700);
    let half = k.calibration_status();
    assert!((40..55).contains(&half.done), "{half:?}");
    hand.run(&mut k, 900);
    let read = |k: &Heh87, key: usize| {
        let mut b = [0; Calibration::SIZE];
        k.read_blob(Blob::Calibration, 0, key * Calibration::SIZE, &mut b).unwrap();
        Calibration::read(&mut Reader::new(&b)).unwrap()
    };
    let c = read(&k, 30);
    assert!(c.rest.abs_diff(REST + 300) <= 1 && (50..80).contains(&c.noise_x10), "{c:?}");

    k.start_calibration(CalibrationPhase::Bottom).unwrap();
    hand.press(30, 300 + 24000);
    assert_eq!(hand.run(&mut k, 80), [], "nothing is typed meanwhile");
    hand.raw[30] = REST + 300;
    hand.run(&mut k, 80);
    let c = read(&k, 30);
    assert!(c.bottom_ok && c.bottom.abs_diff(REST + 300 + 24000) < 15, "{c:?}");
    assert!(!read(&k, 31).bottom_ok);
    k.start_calibration(CalibrationPhase::Idle).unwrap();
    assert!(read(&k, 31).bottom_ok, "keeps what it knew");
    assert!(k.dirty());
}

#[test]
fn a_page_that_vanishes_does_not_leave_a_mute_keyboard() {
    let mut k = calibrated();
    let mut hand = Hand::new();
    k.start_calibration(CalibrationPhase::Bottom).unwrap();
    k.stream(true).unwrap();
    hand.run(&mut k, 9_000);
    assert!(k.streaming());
    hand.run(&mut k, 1_100);
    assert!(!k.streaming());
    hand.press(16, SPAN);
    assert_eq!(hand.run(&mut k, 20), [Event::Down(4)]);
}

fn drain(k: &mut Heh87) -> Vec<Vec<u8>> {
    std::iter::from_fn(|| k.next_report()).map(|r| (4..=0xE7).filter(|u| r.is_down(*u)).collect()).collect()
}

#[test]
fn reports_follow_the_polling_rate() {
    for (polling, every) in PollingRate::ALL.iter().zip([8, 4, 2, 1]) {
        let mut k = calibrated();
        k.set_settings(Settings { polling: *polling, ..k.settings() }).unwrap();
        let mut hand = Hand::new();
        hand.run(&mut k, 5);
        let mut sent = Vec::new();
        for f in 0..4000 {
            for key in 16..20 {
                hand.press(key, if (f + key * 3) % 40 < 20 { SPAN } else { 0 });
            }
            k.frame(&hand.samples(), |_| {});
            if k.report_due() {
                sent.push(f);
                k.next_report().unwrap();
            }
        }
        assert!(sent.len() > 300);
        assert!(sent.windows(2).all(|w| (w[1] - w[0]) % every == 0), "{polling:?}");
    }
}

/// The computer polls far too slowly. Whatever it collects, every key must be
/// seen going down and up as often as it did, up to the size of the queue.
#[test]
fn slow_computers_miss_no_press() {
    let mut k = calibrated();
    let mut hand = Hand::new();
    hand.run(&mut k, 5);
    for key in [16, 17, 18] {
        hand.press(key, SPAN);
        hand.run(&mut k, 1);
    }
    assert_eq!(drain(&mut k), [[4, 7, 22]], "presses may be put together");
    hand.press(16, 0);
    hand.run(&mut k, 5);
    hand.press(16, SPAN);
    hand.run(&mut k, 5);
    hand.press(17, 0);
    hand.run(&mut k, 5);
    assert_eq!(drain(&mut k), [vec![7, 22], vec![4, 7]], "but a second press stays visible");
}

#[test]
fn six_keys_without_rollover() {
    let mut k = calibrated();
    k.set_settings(Settings { nkro: false, ..k.settings() }).unwrap();
    let mut hand = Hand::new();
    hand.run(&mut k, 5);
    let keys = [16, 17, 18, 25, 26, 44, 45, 46]; // A S D F G H J K
    for key in keys {
        hand.press(key, SPAN);
        hand.run(&mut k, 5);
    }
    assert_eq!(drain(&mut k).last().unwrap().len(), 6);
    hand.press(21, SPAN); // Left Ctrl still works
    hand.run(&mut k, 5);
    let report = k.next_report().unwrap();
    assert!(report.is_down(0xE0));
    let bytes = report.bytes();
    assert_eq!(bytes[..8], [1, 0, 4, 7, 9, 10, 11, 22]);
    hand.press(16, 0);
    hand.press(17, 0);
    hand.run(&mut k, 5);
    assert_eq!(drain(&mut k), [[7, 9, 10, 11, 13, 14, 0xE0]], "room for the ones that waited");
}

#[test]
fn full_rollover_and_the_boot_protocol() {
    let mut k = calibrated();
    let mut hand = Hand::new();
    hand.run(&mut k, 5);
    // All but the Fn key.
    (0..80).filter(|key| *key != 65).for_each(|key| hand.press(key, SPAN));
    hand.run(&mut k, 5);
    let report = k.next_report().unwrap();
    assert_eq!((4..=0xE7).filter(|u| report.is_down(*u)).count(), 79);
    let bytes = report.bytes();
    assert_eq!(bytes[2..8], [1; 6], "too many keys for a BIOS");
    assert_ne!(bytes[8..], [0; 28]);
}

#[test]
fn media_keys_and_a_new_connection() {
    let mut k = calibrated();
    k.write_blob(Blob::Keymap, 0, 32, &keycode::media::VOL_UP.to_le_bytes()).unwrap();
    let mut hand = Hand::new();
    hand.press(16, SPAN);
    hand.press(17, SPAN);
    hand.run(&mut k, 5);
    let report = k.next_report().unwrap();
    assert_eq!((report.media, report.is_down(22)), (0xE9, true));
    k.reconnected();
    assert!(k.next_report().is_none());
    hand.press(16, 0);
    hand.press(17, 0);
    hand.run(&mut k, 5);
    hand.press(17, SPAN);
    hand.run(&mut k, 5);
    let report = k.next_report().unwrap();
    assert_eq!((report.media, report.is_down(22)), (0, true));
}

#[test]
fn lights_react_and_go_out() {
    let mut k = calibrated();
    let mut hand = Hand::new();
    let mut lights = Lights::new(heh87::board(Mcu::Stm32F7, [1, 0, 0], 8, 1));
    let mut view = View::default();
    let (mut keys, mut glow) = ([[0; 3]; KEYS], [[0; 3]; heh87::GLOW]);
    let reactive = heh_fx::BUILTIN.iter().position(|e| e.name == "Reactive").unwrap() as u8;
    k.set_lighting(Zone::PerKey, Lighting { effect: reactive, ..Default::default() }).unwrap();
    k.set_lighting(Zone::Underglow, Lighting { on: false, ..Default::default() }).unwrap();
    k.set_settings(Settings { led_timeout_min: 1, ..k.settings() }).unwrap();
    hand.run(&mut k, 5);
    // A tap far shorter than one picture.
    hand.press(16, SPAN);
    hand.run(&mut k, 2);
    hand.press(16, 0);
    hand.run(&mut k, 14);
    k.look(&mut view);
    assert_eq!(lights.draw(0.016, &view, &mut keys, &mut glow), [true, false]);
    assert!(keys[16].iter().any(|c| *c > 100), "{:?}", keys[16]);
    assert_eq!((keys[17], glow[0]), ([0; 3], [0; 3]));

    hand.run(&mut k, 61_000);
    k.look(&mut view);
    assert_eq!(lights.draw(0.016, &view, &mut keys, &mut glow), [false; 2]);
    hand.press(16, SPAN);
    hand.run(&mut k, 5);
    k.look(&mut view);
    assert_eq!(lights.draw(0.016, &view, &mut keys, &mut glow), [true, false]);
    k.sleep(true);
    k.look(&mut view);
    assert_eq!(lights.draw(0.016, &view, &mut keys, &mut glow), [false; 2]);
}

fn drawn(k: &mut Heh87) -> [[u8; 3]; KEYS] {
    let mut lights = Lights::new(heh87::board(Mcu::Stm32F7, [1, 0, 0], 8, 1));
    let (mut keys, mut glow) = ([[0; 3]; KEYS], [[0; 3]; heh87::GLOW]);
    let mut view = View::default();
    k.look(&mut view);
    lights.draw(0.016, &view, &mut keys, &mut glow);
    keys
}

#[test]
fn indicators_show_what_is_on() {
    let mut k = calibrated();
    for zone in [Zone::PerKey, Zone::Underglow] {
        k.set_lighting(zone, Lighting { on: false, ..Default::default() }).unwrap();
    }
    let mut hand = Hand::new();
    hand.run(&mut k, 5);
    let lit = |k: &mut Heh87| (0..KEYS).filter(|i| drawn(k)[*i] != [0; 3]).collect::<Vec<_>>();
    assert!(lit(&mut k).is_empty());
    let caps = 80; // full-width Caps Lock
    k.host_leds(0b010);
    assert_eq!(lit(&mut k), [caps]);
    // The kind, not a place in a list, decides.
    k.host_leds(0b100);
    assert_eq!(lit(&mut k).len(), 1);
    assert_ne!(lit(&mut k), [caps]);
    k.host_leds(0);
    k.set_settings(Settings { win_lock: true, ..k.settings() }).unwrap();
    assert_eq!(lit(&mut k), [22]);
    k.write_blob(Blob::Indicators, 0, 5 * 8, &[1, 0, 255, 0, 16, 17, 255, 255]).unwrap();
    assert_eq!(lit(&mut k), [16, 17]);
    assert!(drawn(&mut k)[16][1] > 50 && drawn(&mut k)[16][0] == 0);
    k.write_blob(Blob::Indicators, 0, 5 * 8, &[0, 0, 255, 0, 16, 17, 255, 255]).unwrap();
    assert!(lit(&mut k).is_empty());
    assert_eq!(k.write_blob(Blob::Indicators, 0, 0, &[1, 0, 0, 0, 97, 255, 255, 255]), Err(Status::Invalid));

    // While Fn is held, its keys are all there is to see.
    k.set_lighting(Zone::PerKey, Lighting::default()).unwrap();
    hand.press(65, SPAN);
    hand.run(&mut k, 5);
    let fn_keys: Vec<_> = heh87::KEYMAP[1].iter().enumerate().filter(|(_, c)| c.0 > 1).map(|(i, _)| i).collect();
    assert!(lit(&mut k).iter().all(|i| fn_keys.contains(i)));
    assert!(lit(&mut k).len() > 15);
}

fn set_pad(k: &mut Heh87, options: PadOptions, keys: &[(usize, PadInput)]) {
    let mut data = [0; PadOptions::SIZE];
    options.write(&mut Writer::new(&mut data));
    k.write_blob(Blob::PadOptions, 0, 0, &data).unwrap();
    keys.iter().for_each(|(key, input)| k.write_blob(Blob::Pad, 0, *key, &[*input as u8]).unwrap());
}

#[test]
fn keys_become_a_controller() {
    let mut k = calibrated();
    let on = PadOptions { on: true, ..Default::default() };
    set_pad(&mut k, on, &[(16, PadInput::LeftStickLeft), (17, PadInput::A)]);
    let mut hand = Hand::new();
    hand.run(&mut k, 5);
    while k.next_pad().is_some() {}
    assert_eq!(drain(&mut k), [[0u8; 0]; 0]);
    let x = |r: [u8; 20]| i16::from_le_bytes([r[6], r[7]]) as i32;
    let last = |k: &mut Heh87| {
        while !k.pad_due() {
            k.frame(&[REST; KEYS], |_| {});
        }
        let report = k.next_pad().expect("a new report");
        assert!(!k.pad_due() && k.next_pad().is_none());
        report
    };
    hand.press(16, SPAN / 10);
    hand.run(&mut k, 5);
    let some = x(last(&mut k));
    hand.press(16, SPAN);
    hand.press(17, SPAN);
    hand.press(18, SPAN); // D, not on the controller
    hand.run(&mut k, 5);
    let full = last(&mut k);
    assert!(-20_000 < some && some < -2_000, "{some}");
    assert_eq!((x(full), full[3]), (-32767, 0x10));
    assert_eq!(drain(&mut k), [[7]], "only keys without a place on it type");

    let typed = |k: &mut Heh87, hand: &mut Hand, typing| {
        set_pad(k, PadOptions { typing, ..on }, &[]);
        [16, 17, 18].iter().for_each(|key| hand.press(*key, 0));
        hand.run(k, 5);
        [16, 17, 18].iter().for_each(|key| hand.press(*key, SPAN));
        hand.run(k, 5);
        drain(k).pop().unwrap_or_default()
    };
    assert_eq!(typed(&mut k, &mut hand, PadTyping::All), [4, 7, 22]);
    assert_eq!(typed(&mut k, &mut hand, PadTyping::Nothing), [0u8; 0]);
    // Off again: the stick goes back, the keys type. D waits for a new press.
    set_pad(&mut k, PadOptions { on: false, ..on }, &[]);
    hand.run(&mut k, 5);
    assert_eq!((x(last(&mut k)), drain(&mut k).pop().unwrap()), (0, vec![4, 22]));
}

#[test]
fn a_controller_that_comes_or_goes_needs_a_restart() {
    let mut chip = Chip::new();
    let k = std::cell::RefCell::new(calibrated());
    let mut save = |k: &std::cell::RefCell<Heh87>| {
        while k.borrow_mut().save() == Err(Status::Busy) {
            heh_keyboard::storage::work(&mut chip, k);
        }
        let mut hand = Hand::new();
        hand.run(&mut k.borrow_mut(), 600);
        k.borrow_mut().take_action() == Action::Reboot
    };
    k.borrow_mut().exposes_controller(false);
    assert!(!save(&k));
    set_pad(&mut k.borrow_mut(), PadOptions { on: true, ..Default::default() }, &[]);
    assert!(save(&k));
    k.borrow_mut().exposes_controller(true);
    assert!(!save(&k));
    // A key that can switch it on is reason enough to keep it.
    set_pad(&mut k.borrow_mut(), PadOptions::default(), &[]);
    let code = keycode::system::CONTROLLER.to_le_bytes();
    k.borrow_mut().write_blob(Blob::Keymap, 0x21, 0, &code).unwrap();
    assert!(!save(&k));
    k.borrow_mut().write_blob(Blob::Keymap, 0x21, 0, &[0, 0]).unwrap();
    assert!(save(&k));
}

#[test]
fn keys_become_a_mouse() {
    let mut k = calibrated();
    for (key, code) in [(16, keycode::mouse::RIGHT), (17, keycode::mouse::BUTTON)] {
        k.write_blob(Blob::Keymap, 0, 2 * key, &code.to_le_bytes()).unwrap();
    }
    let mut hand = Hand::new();
    hand.run(&mut k, 5);
    assert!(!k.mouse_due());
    hand.press(16, SPAN);
    hand.press(17, SPAN);
    let (mut x, mut buttons) = (0, 0);
    for _ in 0..200 {
        hand.run(&mut k, 1);
        while let Some(r) = k.next_mouse() {
            (x, buttons) = (x + r.x as i32, r.buttons);
        }
    }
    assert!((50..150).contains(&x) && buttons == 1, "{x} {buttons}");
    assert_eq!(drain(&mut k), [[0u8; 0]; 0]);
}
