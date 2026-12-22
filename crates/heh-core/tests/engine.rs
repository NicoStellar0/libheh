use heh_core::*;
use heh_protocol::*;

const MAGNET: Magnet = Magnet { radius_mm: 1.5, length_mm: 3.0, gap_mm: 1.2 };

/// Deterministic noise, roughly gaussian.
struct Rng(u32);
impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f64 / u32::MAX as f64
    }
    fn gauss(&mut self) -> f64 {
        (0..12).map(|_| self.unit()).sum::<f64>() - 6.0
    }
}

/// Ideal 16-bit signal for a travel in mm on a 4 mm switch.
fn signal(z: f64) -> f64 {
    let n = |z: f64| MAGNET.field(MAGNET.gap_mm + 4.0 - z);
    32768.0 + 25000.0 * (n(z) - n(0.0)) / (n(4.0) - n(0.0))
}

fn cal(noise_x10: u16) -> Calibration {
    Calibration { rest: 32768, bottom: 57768, noise_x10, curve: 0, rest_ok: true, bottom_ok: true }
}

#[test]
fn linearisation_stays_within_5_um() {
    let curve = MAGNET.curve(1, 4000);
    assert!(curve.is_valid());
    let mut hint = 0;
    for um in 0..=4000 {
        let norm = normalise(signal(um as f64 / 1000.0).round() as u16, 32768, 57768);
        let z = travel_um(&curve, norm, &mut hint) as i32;
        assert!((z - um).abs() <= 5, "{um} um measured as {z}");
    }
}

#[test]
fn both_magnet_poles_give_the_same_travel() {
    assert_eq!(normalise(40000, 30000, 50000), normalise(20000, 30000, 10000));
    assert_eq!(normalise(29000, 30000, 50000), 0);
    assert_eq!(normalise(60000, 30000, 50000), 65535);
    assert_eq!(normalise(5, 5, 5), 0);
}

#[test]
fn hint_never_changes_the_result() {
    let curve = MAGNET.curve(1, 4000);
    for norm in (0..=65535u16).step_by(97) {
        let want = travel_um(&curve, norm, &mut 0);
        for h in [0, 7, 31, 63, 255] {
            assert_eq!(travel_um(&curve, norm, &mut h.clone()), want);
        }
    }
}

#[test]
fn plain_actuation_does_not_chatter_on_the_point() {
    let act = Actuation { point_um: 1500, ..Default::default() };
    let mut t = Trigger::default();
    assert!(!t.update(1499, &act));
    let mut edges = 0;
    let mut was = false;
    for i in 0..1000u16 {
        let now = t.update(if i % 2 == 0 { 1500 } else { 1470 }, &act);
        edges += (now != was) as u32;
        was = now;
    }
    assert_eq!(edges, 1);
    assert!(!t.update(1449, &act));
}

#[test]
fn rapid_trigger_follows_direction() {
    let act = Actuation { point_um: 1000, press_um: 100, release_um: 200, rapid_trigger: true, continuous: false };
    let mut t = Trigger::default();
    let steps = [
        (900, false),
        (1000, true),
        (3000, true),
        (2801, true),
        (2800, false),
        (2700, false),
        (2799, false),
        (2800, true),
        (900, false),
        (990, false),
        (1000, true),
    ];
    for (z, want) in steps {
        assert_eq!(t.update(z, &act), want, "at {z}");
    }
}

#[test]
fn continuous_rapid_trigger_works_above_the_point() {
    let act = Actuation { point_um: 1500, press_um: 100, release_um: 100, rapid_trigger: true, continuous: true };
    let mut t = Trigger::default();
    assert!(t.update(1600, &act));
    assert!(!t.update(500, &act));
    assert!(t.update(600, &act), "re-press above the actuation point");
    assert!(!t.update(0, &act));
    assert!(!t.update(600, &act), "full release disarms");
}

#[test]
fn socd_modes() {
    let run = |mode, seq: &[([bool; 2], [u16; 2])]| {
        let mut s = Socd::default();
        seq.iter().map(|(h, t)| s.update(*h, *t, mode, 3800)).last().unwrap()
    };
    let a_then_b = [([true, false], [2000, 0]), ([true, true], [2000, 1600])];
    assert_eq!(run(SocdMode::LastInput, &a_then_b), [false, true]);
    assert_eq!(run(SocdMode::FirstInput, &a_then_b), [true, false]);
    assert_eq!(run(SocdMode::Neutral, &a_then_b), [false, false]);
    assert_eq!(run(SocdMode::PrimaryWins, &a_then_b), [true, false]);
    assert_eq!(run(SocdMode::PartnerWins, &a_then_b), [false, true]);
    assert_eq!(run(SocdMode::Deeper, &a_then_b), [true, false]);
    let back = [a_then_b[0], a_then_b[1], ([true, false], [2000, 0])];
    assert_eq!(run(SocdMode::LastInput, &back), [true, false], "first key resumes");
    assert_eq!(run(SocdMode::Neutral, &[([true, true], [3900, 3900])]), [true, true], "both bottomed out");
}

#[test]
fn a_noisy_still_key_is_steady_and_a_fast_one_is_not_delayed() {
    let mut rng = Rng(0x1234567);
    let sigma = 16.0; // one count of a 12-bit ADC
    let curve = MAGNET.curve(1, 4000);
    let set = Settings { filter: FilterStrength::High, temp_comp: false, ..Default::default() };
    let act = Actuation { point_um: 2000, ..Default::default() };
    let mut key = KeyEngine::default();
    let (mut lo, mut hi) = (u16::MAX, 0);
    for i in 0..20_000 {
        key.update((signal(2.0) + rng.gauss() * sigma).round() as u16, &cal(160), &curve, &act, &set);
        if i > 200 {
            lo = lo.min(key.travel_um());
            hi = hi.max(key.travel_um());
        }
    }
    assert!(hi - lo <= 15, "still key wanders {} um", hi - lo);

    // 1 m/s, a hard keystroke, scanned at 16 kHz: 62.5 um per sample.
    for i in 0..32 {
        let z = 2.0 + i as f64 * 0.0625;
        key.update(signal(z).round() as u16, &cal(160), &curve, &act, &set);
    }
    let lag = 3937 - key.travel_um() as i32;
    assert!((-20..=20).contains(&lag) || key.travel_um() == 4000, "lags {lag} um");
}

#[test]
fn drift_is_followed_but_a_slow_press_is_not_swallowed() {
    let curve = MAGNET.curve(1, 4000);
    let set = Settings::default();
    let act = Actuation { point_um: 200, ..Default::default() };
    let mut key = KeyEngine::default();
    for i in 0..150_000u32 {
        // The whole signal shifts by 300 counts: more than the top dead zone hides.
        let shifted = 32768 + (i / 200).min(300) as u16;
        assert!(!key.update(shifted, &cal(160), &curve, &act, &set), "phantom press at {i}");
    }
    assert_eq!(key.travel_um(), 0);
    let z = signal(1.0) as u16 + 300;
    (0..50).for_each(|_| {
        key.update(z, &cal(160), &curve, &act, &set);
    });
    assert!((key.travel_um() as i32 - 1000).abs() < 25, "{}", key.travel_um());
}

#[test]
fn uncalibrated_keys_stay_silent() {
    let curve = MAGNET.curve(1, 4000);
    let mut key = KeyEngine::default();
    let dead = Calibration { rest_ok: true, rest: 100, bottom: 120, ..Default::default() };
    for c in [Calibration::default(), dead] {
        assert!(!key.update(65535, &c, &curve, &Actuation::default(), &Settings::default()));
    }
}

#[test]
fn resolution_matches_the_slope() {
    let curve = MAGNET.curve(1, 4000);
    let deep = resolution_um(&curve, 25000, 160, 3500);
    let shallow = resolution_um(&curve, 25000, 160, 100);
    assert!(deep < shallow, "the field is steeper near the sensor");
    assert!(shallow < 60, "{shallow}");
}

#[test]
fn fits_published_flux() {
    // Gateron KS-20 Magnetic White: 4.1 mm, 102 Gs at rest, 905 Gs at the bottom.
    let m = Magnet::from_flux(4.1, 102.0, 905.0);
    let ratio = m.field(m.gap_mm) / m.field(m.gap_mm + 4.1);
    assert!((ratio - 905.0 / 102.0).abs() < 0.01, "{ratio}");
    assert!((0.3..3.0).contains(&m.gap_mm), "implausible gap {}", m.gap_mm);
}

#[test]
fn a_deeper_bottom_is_learned_from_holding_not_from_one_spike() {
    let curve = MAGNET.curve(1, 4000);
    let act = Actuation::default();
    let set = Settings { bottom_deadzone_um: 0, ..Default::default() };
    // A calibration that stopped 1500 counts early, for both magnet poles.
    for sign in [1i32, -1] {
        let at = |counts: i32| (32768 + sign * counts) as u16;
        let c = Calibration { bottom: at(23500), ..cal(160) };
        let mut key = KeyEngine::default();
        let depth_at_old_bottom = |key: &mut KeyEngine| {
            (0..50).for_each(|_| {
                key.update(at(23500), &c, &curve, &act, &set);
            });
            key.travel_um()
        };
        key.update(at(32000), &c, &curve, &act, &set);
        assert!(depth_at_old_bottom(&mut key) >= 3995, "one spike must not move the bottom");
        (0..4000).for_each(|_| {
            key.update(at(25000), &c, &curve, &act, &set);
        });
        assert_eq!(key.travel_um(), 4000);
        let z = depth_at_old_bottom(&mut key);
        assert!((3850..3980).contains(&z), "old bottom now reads {z}");
    }
}

#[test]
fn a_point_below_the_bottom_means_the_bottom() {
    // Set for a switch of 4 mm, then a flat one of 2.8 mm took its place.
    let curve = MAGNET.curve(1, 2800);
    let act = Actuation { point_um: 3800, ..Default::default() };
    let mut key = KeyEngine::default();
    let mut press = |sample| (0..64).map(|_| key.update(sample, &cal(80), &curve, &act, &Settings::default())).last();
    assert_eq!(press(32768), Some(false));
    assert_eq!(press(45000), Some(false));
    assert_eq!(press(57768), Some(true));
    assert_eq!(press(32768), Some(false));
}
