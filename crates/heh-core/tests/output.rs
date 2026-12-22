use heh_core::*;
use heh_protocol::keycode::{self, media, system, LayerOp};
use heh_protocol::*;

const N: usize = 8;
const A: u16 = 4;
const B: u16 = 5;
const C: u16 = 6;
const SHIFT: u16 = 0xE1;
const F1: u16 = 0x3A;

struct Rig {
    out: Output<N>,
    map: [[u16; N]; 3],
    advanced: Vec<AdvancedKey>,
    macros: Vec<MacroStep>,
    travel: [u16; N],
    pressed: [bool; N],
    now: u32,
    log: Vec<String>,
}

struct Tables<'a>(&'a [[u16; N]; 3], &'a [AdvancedKey], &'a [MacroStep]);
impl Bindings for Tables<'_> {
    fn layers(&self) -> u8 {
        3
    }
    fn keycode(&self, layer: u8, key: u8) -> u16 {
        self.0[layer as usize][key as usize]
    }
    fn advanced(&self) -> &[AdvancedKey] {
        self.1
    }
    fn macro_step(&self, _: u8, step: usize) -> MacroStep {
        self.2.get(step).copied().unwrap_or_default()
    }
}

impl Rig {
    /// Keys 0, 1 and 2 type A, B and C. The clock is about to wrap around.
    fn new() -> Self {
        let mut map = [[keycode::TRANSPARENT; N]; 3];
        map[0] = [A, B, C, 0, 0, 0, 0, 0];
        Self {
            out: Output::default(),
            map,
            advanced: Vec::new(),
            macros: Vec::new(),
            travel: [0; N],
            pressed: [false; N],
            now: u32::MAX - 50,
            log: Vec::new(),
        }
    }
    fn with(kind: AdvancedKind) -> Self {
        let mut r = Self::new();
        r.advanced.push(AdvancedKey { layer: 0, key: 0, kind });
        r
    }
    fn wait(&mut self, ms: u32) -> &mut Self {
        for _ in 0..ms {
            self.now = self.now.wrapping_add(1);
            let (t, log) = (self.travel, &mut self.log);
            let tables = Tables(&self.map, &self.advanced, &self.macros);
            self.out.update(self.now, &self.pressed, |k| t[k], &tables, &mut |e| {
                log.push(match e {
                    Event::Down(c) => format!("+{c:x}"),
                    Event::Up(c) => format!("-{c:x}"),
                    Event::System(c) => format!("!{c:x}"),
                })
            });
        }
        self
    }
    fn down(&mut self, k: usize) -> &mut Self {
        self.pressed[k] = true;
        self.wait(1)
    }
    fn up(&mut self, k: usize) -> &mut Self {
        self.pressed[k] = false;
        self.wait(1)
    }
    fn log(&mut self) -> String {
        std::mem::take(&mut self.log).join(" ")
    }
}

#[test]
fn layers_fall_through_and_never_leave_a_key_stuck() {
    let mut r = Rig::new();
    r.map[0][3] = keycode::layer(LayerOp::Momentary, 1);
    r.map[1][0] = F1;
    r.down(3).down(0).down(1);
    assert_eq!(r.out.layer(), 1);
    // The layer goes first: the key still releases what it pressed.
    r.up(3).up(0).up(1);
    assert_eq!(r.log(), "+3a +5 -3a -5");
    r.down(0).up(0);
    assert_eq!(r.log(), "+4 -4");
}

#[test]
fn layer_operations() {
    let mut r = Rig::new();
    r.map[0][3] = keycode::layer(LayerOp::Toggle, 1);
    r.map[0][4] = keycode::layer(LayerOp::OneShot, 1);
    r.map[0][5] = keycode::layer(LayerOp::To, 2);
    r.map[0][6] = SHIFT;
    r.map[1][0] = F1;
    r.map[2] = [C, 0, 0, 0, 0, keycode::layer(LayerOp::To, 0), 0, 0];
    r.down(3).up(3).down(0).up(0).down(3).up(3).down(0).up(0);
    assert_eq!(r.log(), "+3a -3a +4 -4", "toggle");
    r.down(4).up(4).down(6).down(0).up(0).up(6).down(0).up(0);
    assert_eq!(r.log(), "+e1 +3a -3a -e1 +4 -4", "next key only, modifiers do not count");
    r.down(5).up(5).down(0).up(0).down(5).up(5).down(0).up(0);
    assert_eq!(r.log(), "+6 -6 +4 -4", "go to and back");
}

#[test]
fn tap_or_hold() {
    let kind = |hold_on_other| AdvancedKind::ModTap { tap: A, hold: SHIFT, term_ms: 200, hold_on_other };
    let mut r = Rig::with(kind(true));
    r.down(0).wait(150).up(0).wait(20);
    assert_eq!(r.log(), "+4 -4", "tap");
    r.down(0).wait(250);
    assert_eq!(r.log(), "+e1", "hold is known without letting go");
    r.up(0);
    assert_eq!(r.log(), "-e1");
    r.down(0).down(1).up(1).up(0);
    assert_eq!(r.log(), "+e1 +5 -5 -e1", "another key makes it a hold");

    let mut r = Rig::with(kind(false));
    r.down(0).down(1).up(0).up(1);
    assert_eq!(r.log(), "+4 +5 -4 -5", "or a tap, in the order typed");

    // The same with a keycode.
    let mut r = Rig::new();
    r.map[0][0] = keycode::mod_tap(1 | 2 | 16, A as u8);
    r.map[0][3] = keycode::layer_tap(1, C as u8);
    r.map[1][1] = F1;
    r.down(0).down(1).up(1).up(0);
    assert_eq!(r.log(), "+e4 +e5 +5 -5 -e4 -e5");
    r.down(3).down(1).up(1).up(3).down(3).up(3).wait(20);
    assert_eq!(r.log(), "+3a -3a +6 -6");
}

#[test]
fn a_toggle_latches_on_tap_and_works_as_usual_when_held() {
    let mut r = Rig::with(AdvancedKind::Toggle { code: SHIFT, term_ms: 200 });
    r.down(0).up(0).wait(500);
    assert_eq!(r.log(), "+e1");
    r.down(0).up(0);
    assert_eq!(r.log(), "-e1");
    r.down(0).wait(300).up(0);
    assert_eq!(r.log(), "+e1 -e1");
}

#[test]
fn dynamic_keystroke() {
    // A from press to bottom, B from bottom until it is left, C tapped on release.
    let mut r = Rig::with(AdvancedKind::Dks {
        codes: [A, B, C, 0],
        actions: [2 | 3 << 2, 2 << 2 | 3 << 4, 1 << 6, 0],
        bottom_um: 3000,
    });
    r.travel[0] = 1500;
    r.down(0);
    assert_eq!(r.log(), "+4");
    r.travel[0] = 3000;
    r.wait(5);
    assert_eq!(r.log(), "-4 +5");
    r.travel[0] = 2980;
    r.wait(5);
    assert_eq!(r.log(), "", "no chatter at the bottom point");
    r.travel[0] = 2000;
    r.wait(5);
    assert_eq!(r.log(), "-5");
    r.travel[0] = 0;
    r.up(0).wait(20);
    assert_eq!(r.log(), "+6 -6");

    // From the bottom straight to released, nothing stays down.
    r.travel[0] = 4000;
    r.down(0);
    r.travel[0] = 0;
    r.up(0).wait(20);
    assert_eq!(r.log(), "+4 -4 +5 -5 +6 -6");
}

#[test]
fn a_release_key_follows_and_gives_way() {
    let mut r = Rig::with(AdvancedKind::OnRelease { code: B, hold_ms: 40 });
    r.down(0).wait(100).up(0);
    assert_eq!(r.log(), "+4 -4 +5");
    r.wait(39);
    assert_eq!(r.log(), "");
    r.wait(1);
    assert_eq!(r.log(), "-5");
    // Pressed again within the 40 ms.
    r.down(0).up(0).wait(5).down(0);
    assert_eq!(r.log(), "+4 -4 +5 -5 +4");
    // The real key takes over without a gap.
    r.up(0).down(1).wait(100);
    assert_eq!(r.log(), "-4 +5");
    r.up(1);
    assert_eq!(r.log(), "-5");
}

#[test]
fn macros_play_once_and_clean_up() {
    let mut r = Rig::new();
    r.map[0][0] = keycode::macro_key(0);
    r.macros = vec![MacroStep::Press(SHIFT), MacroStep::Tap(B), MacroStep::DelayMs(100), MacroStep::Tap(C)];
    r.down(0).up(0).down(0).up(0).wait(50);
    assert_eq!(r.log(), "+e1 +5 -5", "a second press while playing is ignored");
    r.wait(100);
    assert_eq!(r.log(), "+6 -6 -e1", "what it still holds is released at the end");
    r.macros = vec![MacroStep::Release(B)];
    r.down(1).down(0).up(0).wait(20);
    assert_eq!(r.log(), "+5", "a macro cannot release a key held by a finger");
}

#[test]
fn shared_codes_locks_and_reset() {
    let mut r = Rig::new();
    r.map[0] = [A, A, 0xE3, media::MUTE, system::WIN_LOCK, 0, 0, 0];
    r.down(0).down(1).up(0);
    assert_eq!(r.log(), "+4", "still held by the other key");
    r.up(1).down(3).up(3).down(4).up(4);
    assert_eq!(r.log(), "-4 +100 -100 !502");
    r.down(2);
    r.out.win_lock = true;
    r.up(2).down(2);
    r.out.win_lock = false;
    r.up(2);
    assert_eq!(r.log(), "+e3 -e3");
    r.down(0).log();
    let mut up = Vec::new();
    r.out.release_all(&mut |e| up.push(e));
    assert_eq!(up, [Event::Up(A)]);
    assert!(!r.out.is_down(A));
}

/// Whatever is pressed, once all keys are up only latched toggles may remain.
#[test]
fn random_typing_never_leaves_a_key_stuck() {
    let mut seed = 99u32;
    let mut next = move |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    for round in 0..300 {
        let mut r = Rig::new();
        r.map[0] =
            [A, B, C, keycode::layer(LayerOp::Momentary, 1), keycode::mod_tap(2, 7), keycode::layer_tap(2, 8), 9, 10];
        r.map[1][0] = F1;
        r.map[1][6] = keycode::macro_key(0);
        r.map[2][1] = SHIFT;
        r.macros = vec![MacroStep::Press(A), MacroStep::DelayMs(7), MacroStep::Tap(B)];
        let kinds = [
            AdvancedKind::ModTap { tap: A, hold: SHIFT, term_ms: 30, hold_on_other: round % 2 == 0 },
            AdvancedKind::OnRelease { code: A, hold_ms: 25 },
            AdvancedKind::Dks {
                codes: [A, B, C, 9],
                actions: [round as u8, 0b10_01_10_10, 0b1001, 0xFF],
                bottom_um: 2000,
            },
        ];
        for (i, kind) in kinds.into_iter().enumerate() {
            r.advanced.push(AdvancedKey { layer: next(3) as u8, key: (i * 2 + 1) as u8, kind });
        }
        for _ in 0..200 {
            let k = next(N as u32) as usize;
            r.pressed[k] = !r.pressed[k];
            r.travel[k] = next(4000) as u16;
            r.wait(1 + next(20));
        }
        r.pressed = [false; N];
        r.wait(200);
        let held: Vec<u16> = (0..0x110).filter(|c| r.out.is_down(*c)).collect();
        assert!(held.is_empty(), "round {round}: {held:x?}");
        assert_eq!(r.out.layer(), 0);
    }
}

#[test]
fn macros_repeat() {
    let mut r = Rig::new();
    r.map[0][0] = keycode::macro_key(0);
    let count = |log: &str| log.matches("+5").count();
    r.macros = vec![MacroStep::Press(SHIFT), MacroStep::Tap(B), MacroStep::DelayMs(20), MacroStep::Repeat(3)];
    r.down(0).up(0).wait(300);
    let log = r.log();
    assert_eq!((count(&log), log.matches("-e1").count()), (3, 3), "{log}");

    r.macros[3] = MacroStep::Repeat(0);
    r.down(0).up(0).wait(300);
    assert_eq!(count(&r.log()), 1, "a short press plays it once");
    r.down(0).wait(200);
    assert!(count(&r.log()) >= 5);
    r.up(0).wait(5).log();
    r.wait(200);
    assert_eq!(r.log(), "", "stops when released");

    r.macros[3] = MacroStep::Repeat(1);
    r.down(0).up(0).wait(200);
    assert!(count(&r.log()) >= 5, "goes on after the release");
    r.down(0).up(0).wait(30).log();
    r.wait(200);
    assert_eq!(r.log(), "", "until pressed again");
    assert!(!r.out.is_down(SHIFT) && !r.out.is_down(B));

    r.macros = vec![MacroStep::Press(SHIFT), MacroStep::DelayMs(5000), MacroStep::Repeat(1)];
    r.down(0).up(0).wait(5);
    assert!(r.out.is_down(SHIFT));
    r.down(0).up(0).wait(5);
    assert!(!r.out.is_down(SHIFT), "a long pause does not delay the stop");
}

#[test]
fn groups_limit_each_other() {
    use GroupMode::*;
    // Presses key 2, then 0, then 1. Key 1 is deepest.
    let down = |g: &mut Group, mode, at: u32, n: usize| {
        let held = [n > 1, n > 2, n > 0, false, false, false];
        let out = g.update(at, held, [1000, 3000, 2000, 0, 0, 0], mode, 30);
        (0..6).filter(|k| out[*k]).collect::<Vec<_>>()
    };
    for (mode, want) in [
        (Last, [vec![2], vec![0], vec![1]]),
        (First, [vec![2], vec![2], vec![2]]),
        (Listed, [vec![2], vec![0], vec![0]]),
        (Deepest, [vec![2], vec![2], vec![1]]),
        (LastTwo, [vec![2], vec![0, 2], vec![0, 1]]),
    ] {
        let mut g = Group::default();
        assert_eq!([1, 2, 3].map(|n| down(&mut g, mode, 0, n)), want, "{mode:?}");
        // Letting go of the newest brings the older one back.
        assert_eq!(down(&mut g, mode, 0, 1), [2], "{mode:?}");
        assert!(down(&mut g, mode, 0, 0).is_empty());
    }
    let mut g = Group::default();
    assert_eq!(down(&mut g, Turns, 0, 1), [2]);
    assert_eq!(down(&mut g, Turns, 500, 1), [2], "alone it is an ordinary key");
    let seen: Vec<_> = (0..120).map(|t| down(&mut g, Turns, 1000 + t, 2)).collect();
    assert!(seen.iter().all(|s| s.len() == 1));
    let changes = seen.windows(2).filter(|w| w[0] != w[1]).count();
    assert_eq!(changes, 3, "every 30 ms");
}

#[test]
fn escape_is_a_backtick_next_to_shift() {
    let mut r = Rig::new();
    r.map[0][3] = keycode::GRAVE_ESC;
    r.map[0][4] = SHIFT;
    r.down(3).up(3).down(4).down(3);
    // Shift may go first: what was pressed is what is released.
    r.up(4).up(3);
    assert_eq!(r.log(), "+29 -29 +e1 +35 -e1 -35");
}

#[test]
fn shortcuts_wrap_their_key() {
    let mut r = Rig::new();
    r.map[0][3] = keycode::shortcut(1 | 2, C as u8);
    r.map[0][4] = 0xE0;
    r.down(3).up(3);
    assert_eq!(r.log(), "+e0 +e1 +6 -6 -e0 -e1");
    // A Ctrl that is held anyway stays.
    r.down(4).down(3).up(3).up(4);
    assert_eq!(r.log(), "+e0 +e1 +6 -6 -e1 -e0");
}
