use heh_fx::*;

fn frame(t: f32, presses: &[Press]) -> Frame<'_> {
    Frame { t, count: 97.0, center: (0.5, 0.17), c1: [1.0, 0.0, 0.0], c2: [0.0, 0.0, 1.0], presses }
}

fn run(src: &str) -> [f32; 3] {
    let code = compile(src).unwrap_or_else(|e| panic!("{src}: {e}"));
    Program::load(&code).unwrap().eval(&frame(0.0, &[]), &Led { x: 0.25, age: 100.0, ..Default::default() })
}

#[test]
fn arithmetic() {
    for (src, want) in [
        ("1 + 2 * 3 - 6.5", 0.5),
        ("(1 + 2) * 0.25", 0.75),
        ("2 ^ 3 / 16", 0.5),
        ("-1 + 1.5", 0.5),
        ("7.5 % 2 - 1", 0.5),
        ("-0.25 % 1", 0.75),
        ("x < 0.5 ? 0.25 : 1", 0.25),
        ("x > 0.25", 0.0),
        ("x >= 0.25 && !(x != 0.25)", 1.0),
        ("mix(0, 1, 0.25)", 0.25),
        ("clamp(5, 0, 0.5)", 0.5),
        ("1 / 0", 0.0),
        ("smoothstep(0, 1, 0.5)", 0.5),
    ] {
        let got = run(&format!("let v = {src}; rgb(v, 0, 0)"))[0];
        assert!((got - want).abs() < 1e-5, "{src} = {got}, want {want}");
    }
}

#[test]
fn colours() {
    assert_eq!(run("c1"), [1.0, 0.0, 0.0]);
    assert_eq!(run("hsv(1/3, 1, 1)").map(|v| (v * 100.0).round()), [0.0, 100.0, 0.0]);
    assert_eq!(run("hsv(0.7, 0, 0.5)"), [0.5; 3]);
    assert_eq!(run("mix(c1, c2, 0.5) * 0.5 + c1"), [1.0, 0.0, 0.25]);
    assert_eq!(run("let k = c2; x > 1 ? c1 : k"), [0.0, 0.0, 1.0]);
}

#[test]
fn errors_point_at_the_problem() {
    for (src, line, text) in [
        ("hsv(1, 1)", 1, "takes 3"),
        ("let a = 1;\nlet b = foo;\nc1", 2, "unknown name `foo`"),
        ("x", 1, "must be a colour"),
        ("let x = 1; c1", 1, "already taken"),
        ("let a = 1 c1", 1, "expected `;`"),
        ("c1 + 1", 1, "does not work with a colour"),
        ("1.2.3", 1, "not a number"),
        ("", 1, "too early"),
        ("c1 é", 1, "unexpected character"),
    ] {
        let e = compile(src).unwrap_err();
        assert_eq!(e.line, line, "{src}");
        assert!(e.message.contains(text), "{src}: {}", e.message);
    }
    assert!(compile(&"(".repeat(100_000)).is_err());
    assert!(compile(&"-".repeat(100_000)).is_err());
}

#[test]
fn every_shipped_effect_compiles_fits_and_lights_up() {
    let presses = [Press { x: 0.3, y: 0.1, age: 0.2 }];
    for e in BUILTIN.iter().chain(COMMUNITY) {
        let code = compile(e.source).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        assert!(code.len() <= 512, "{} is {} bytes", e.name, code.len());
        let p = Program::load(&code).unwrap();
        let mut brightest = 0f32;
        for step in 0..200 {
            for i in 0..97 {
                let led = Led {
                    x: (i % 17) as f32 / 16.0,
                    y: (i / 17) as f32 / 16.0,
                    index: i as f32,
                    press: 0.9,
                    age: 0.2,
                    heat: 0.5,
                };
                let c = p.eval(&frame(step as f32 * 0.05, &presses), &led);
                assert!(c.iter().all(|v| (0.0..=1.0).contains(v)), "{}: {c:?}", e.name);
                brightest = c.iter().fold(brightest, |m, v| m.max(*v));
            }
        }
        assert!(brightest > 0.4, "{} stays dark ({brightest})", e.name);
    }
}

#[test]
fn corrupted_bytecode_is_rejected_or_runs_safely() {
    let mut seed = 1u32;
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) as usize
    };
    let programs: Vec<Vec<u8>> = BUILTIN.iter().map(|e| compile(e.source).unwrap()).collect();
    let (mut accepted, mut rejected) = (0, 0);
    for _ in 0..200_000 {
        let mut code = programs[next() % programs.len()].clone();
        for _ in 0..1 + next() % 3 {
            let at = next() % code.len();
            code[at] = next() as u8;
        }
        code.truncate(1 + next() % (code.len() * 2));
        match Program::load(&code) {
            Ok(p) => {
                accepted += 1;
                let c = p.eval(&frame(1.0, &[Press::default()]), &Led::default());
                assert!(c.iter().all(|v| (0.0..=1.0).contains(v)));
            }
            Err(_) => rejected += 1,
        }
    }
    assert!(accepted > 1000 && rejected > 1000, "{accepted} / {rejected}");
}

#[test]
fn power_budget() {
    let mut rgb = vec![255u8; 117 * 3];
    assert_eq!(current_ma(&rgb, 12), 4212);
    limit_current(&mut rgb, 12, 400);
    assert!(current_ma(&rgb, 12) <= 400);
    let mut dim = vec![1u8; 30];
    limit_current(&mut dim, 12, 400);
    assert_eq!(dim, vec![1u8; 30]);
}
