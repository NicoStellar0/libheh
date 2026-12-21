/// A named program in source form.
#[derive(Clone, Copy, Debug)]
pub struct Effect {
    pub name: &'static str,
    /// Responds to key presses, so it is pointless on underglow alone.
    pub reactive: bool,
    pub source: &'static str,
}

const fn fx(name: &'static str, source: &'static str) -> Effect {
    Effect { name, reactive: false, source }
}
const fn re(name: &'static str, source: &'static str) -> Effect {
    Effect { name, reactive: true, source }
}

/// The index is the effect id stored on the keyboard: only ever append.
pub const BUILTIN: &[Effect] = &[
    fx("Solid", "c1"),
    fx("Breathing", "c1 * (0.05 + 0.95 * wave(t * 0.25) ^ 2)"),
    fx("Two-colour breathing", "mix(c1, c2, wave(t * 0.2))"),
    fx("Spectrum", "hsv(t * 0.1, 1, 1)"),
    fx("Rainbow wave", "hsv(x - t * 0.2, 1, 1)"),
    fx("Rainbow rise", "hsv(y * 1.5 + t * 0.2, 1, 1)"),
    fx("Rainbow bloom", "hsv(dist(x, y, cx, cy) * 1.5 - t * 0.2, 1, 1)"),
    fx("Pinwheel", "hsv(angle(x - cx, y - cy) + t * 0.15, 1, 1)"),
    fx("Spiral", "hsv(angle(x - cx, y - cy) + dist(x, y, cx, cy) * 2 - t * 0.2, 1, 1)"),
    fx("Gradient", "mix(c1, c2, x)"),
    fx("Moving gradient", "mix(c1, c2, wave(x * 0.8 - t * 0.2))"),
    fx("Plasma", "let a = sin(x * 9 + t) + sin(y * 12 - t * 1.3);\nlet b = sin((x + y) * 8 + t * 0.7) + sin(dist(x, y, cx, cy) * 14 - t);\nhsv((a + b) * 0.13 + t * 0.03, 1, 1)"),
    fx("Aurora", "let n = noise(x * 5 - t * 0.2, y * 3, t * 0.25);\nlet band = smoothstep(0.25, 0.8, noise(x * 3 + t * 0.3, y * 2 + n, t * 0.1));\nhsv(0.36 + n * 0.32, 0.85, 0.08 + band * 0.92)"),
    fx("Fire", "let n = noise(x * 14, y * 9 + t * 2.4, t * 0.9);\nlet glow = clamp(n * 0.7 + y * 2.6 - 0.25, 0, 1);\nhsv(glow * 0.13, 1 - glow ^ 6 * 0.5, glow ^ 1.4)"),
    fx("Ocean", "let swell = wave(x * 2 - t * 0.15 + noise(x * 4, y * 4, t * 0.3));\nhsv(0.62 - swell * 0.14, 1 - swell ^ 8 * 0.7, 0.25 + swell * 0.75)"),
    fx("Rain", "let column = floor(x * 18);\nlet drop = fract(t * (0.35 + hash(column) * 0.4) + hash(column + 50) - y * 1.6);\nc1 * drop ^ 5"),
    fx("Code rain", "let column = floor(x * 20);\nlet drop = fract(t * (0.3 + hash(column) * 0.5) + hash(column + 9) - y * 1.4);\nhsv(0.36, 1 - drop ^ 30, drop ^ 4)"),
    fx("Starlight", "let slot = t * 0.4 + hash(i) * 9;\nlet on = hash(i * 31 + floor(slot)) > 0.65;\nmix(c1, c2, hash(i + 7)) * (on * tri(slot) ^ 2)"),
    fx("Fireflies", "let n = noise(i * 7, t * 0.8, 3);\nhsv(0.17 + n * 0.05, 0.9, smoothstep(0.62, 0.9, n))"),
    fx("Heartbeat", "let b = fract(t * 0.6);\nlet pulse = max(1 - abs(b - 0.12) * 14, 0.7 - abs(b - 0.34) * 10);\nc1 * (0.06 + max(pulse, 0) * (1.1 - dist(x, y, cx, cy)))"),
    fx("Comet", "let d = fract(x - t * 0.3);\nmix(c2, c1, d ^ 3) * d ^ 6"),
    fx("Scanner", "let eye = tri(t * 0.25);\nc1 * max(1 - abs(x - eye) * 6, 0) ^ 1.5"),
    fx("Radar", "let sweep = fract(angle(x - cx, y - cy) - t * 0.25);\nc1 * (sweep ^ 4 + 0.03)"),
    fx("Lava", "let n = noise(x * 5, y * 5 - t * 0.15, t * 0.2);\nhsv(0.98 + n * 0.12, 1, 0.15 + smoothstep(0.35, 0.75, n) * 0.85)"),
    fx("Candy stripes", "fract((x + y) * 5 - t * 0.4) < 0.5 ? c1 : c2"),
    fx("Checkers", "(floor(x * 9 + t * 0.5) + floor(y * 9)) % 2 == 0 ? c1 : c2"),
    fx("Police", "let left = x < 0.5;\nlet blink = fract(t * 2.5 + (left ? 0 : 0.5));\n(left ? rgb(1, 0, 0) : rgb(0, 0.1, 1)) * (blink < 0.5 && fract(blink * 6) < 0.6)"),
    fx("Sunset", "hsv(0.78 + y * 0.7 + noise(x * 3, y * 2, t * 0.15) * 0.12, 0.9, 1)"),
    fx("Vaporwave", "let line = wave(y * 6 - t * 0.4) ^ 6;\nmix(hsv(0.88, 0.8, 1), hsv(0.52, 0.9, 1), x + line * 0.4)"),
    fx("Glitch", "let block = floor(t * 7) + floor(x * 8) * 13 + floor(y * 12) * 71;\nlet h = hash(block);\nh > 0.86 ? c2 : c1 * (0.25 + 0.75 * hash(block + 3))"),
    re("Depth", "mix(c1, c2, press) * (0.12 + 0.88 * press)"),
    re("Depth rainbow", "hsv(0.62 - press * 0.62, 1, 0.15 + 0.85 * press)"),
    re("Reactive", "c1 * max(1 - age * 1.2, press)"),
    re("Reactive on colour", "mix(c2 * 0.35, c1, max(1 - age * 1.2, press))"),
    re("Glow around keys", "c1 * max(near(0.18, 0.9), press)"),
    re("Ripple", "c1 * ripple(0.7, 0.09)"),
    re("Rainbow ripple", "hsv(t * 0.1 + dist(x, y, cx, cy), 1, ripple(0.7, 0.11))"),
    re("Splash on colour", "mix(c2 * 0.3, c1, ripple(0.8, 0.12))"),
    re("Heat map", "hsv(0.66 - heat * 0.66, 1, 0.12 + 0.88 * heat)"),
];

/// Contributed programs. To add yours: drop a file in `effects/` and add a line.
pub const COMMUNITY: &[Effect] = &[
    fx("Northern night", include_str!("../effects/northern-night.fx")),
    re("Magnet field", include_str!("../effects/magnet-field.fx")),
    fx("Kelp forest", include_str!("../effects/kelp-forest.fx")),
];
