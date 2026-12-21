const STACK: usize = 48;
const LOCALS: usize = 32;

macro_rules! ops {
    ($($name:ident = $code:expr, $text:expr, $pops:expr, $pushes:expr;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum Op { $($name = $code),+ }
        impl Op {
            pub fn from_u8(v: u8) -> Option<Op> {
                match v { $($code => Some(Op::$name),)+ _ => None }
            }
            /// Function name in the language, empty for operators.
            pub fn text(self) -> &'static str { match self { $(Op::$name => $text),+ } }
            pub fn pops(self) -> usize { match self { $(Op::$name => $pops),+ } }
            pub fn pushes(self) -> usize { match self { $(Op::$name => $pushes),+ } }
            pub const ALL: &'static [Op] = &[$(Op::$name),+];
        }
    };
}

ops! {
    // followed by f32
    Const = 0, "", 0, 1;
    // followed by index
    Var = 1, "", 0, 1;
    Get = 2, "", 0, 1;
    Set = 3, "", 1, 0;
    Add = 10, "", 2, 1;
    Sub = 11, "", 2, 1;
    Mul = 12, "", 2, 1;
    Div = 13, "", 2, 1;
    Mod = 14, "", 2, 1;
    Pow = 15, "pow", 2, 1;
    Neg = 16, "", 1, 1;
    Not = 17, "", 1, 1;
    Lt = 18, "", 2, 1;
    Le = 19, "", 2, 1;
    Eq = 20, "", 2, 1;
    And = 21, "", 2, 1;
    Or = 22, "", 2, 1;
    Select = 23, "", 3, 1;
    Sin = 30, "sin", 1, 1;
    Cos = 31, "cos", 1, 1;
    Abs = 32, "abs", 1, 1;
    Fract = 33, "fract", 1, 1;
    Floor = 34, "floor", 1, 1;
    Sqrt = 35, "sqrt", 1, 1;
    Min = 36, "min", 2, 1;
    Max = 37, "max", 2, 1;
    Clamp = 38, "clamp", 3, 1;
    Mix = 39, "mix", 3, 1;
    Smooth = 40, "smoothstep", 3, 1;
    Wave = 41, "wave", 1, 1;
    Tri = 42, "tri", 1, 1;
    Hash = 43, "hash", 1, 1;
    Noise = 44, "noise", 3, 1;
    Dist = 45, "dist", 4, 1;
    Angle = 46, "angle", 2, 1;
    Ripple = 47, "ripple", 2, 1;
    Near = 48, "near", 2, 1;
    Hsv = 60, "hsv", 3, 3;
    ColorAdd = 61, "", 6, 3;
    ColorScale = 62, "", 4, 3;
    ColorMix = 63, "", 7, 3;
    ColorSelect = 64, "", 7, 3;
}

/// Names readable from programs, in `Var` index order.
pub(crate) const VARS: [&str; 17] = [
    "x", "y", "i", "press", "age", "heat", "t", "count", "cx", "cy", "pi", "c1.r", "c1.g", "c1.b", "c2.r", "c2.g",
    "c2.b",
];

/// A recent key press. Coordinates as in [`Led`], age in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Press {
    pub x: f32,
    pub y: f32,
    pub age: f32,
}

/// Inputs shared by all LEDs of a frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// Seconds, already scaled by the speed setting.
    pub t: f32,
    pub count: f32,
    pub center: (f32, f32),
    pub c1: [f32; 3],
    pub c2: [f32; 3],
    /// The latest presses; eight are plenty.
    pub presses: &'a [Press],
}

/// Inputs of a single LED. The board is 1.0 wide; `y` uses the same scale, so
/// circles are round.
#[derive(Clone, Copy, Debug, Default)]
pub struct Led {
    pub x: f32,
    pub y: f32,
    pub index: f32,
    /// Travel of the key above, 0..1.
    pub press: f32,
    /// Seconds since that key was last pressed.
    pub age: f32,
    /// How much that key has been used lately, 0..1.
    pub heat: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    UnknownOp,
    Truncated,
    StackUnderflow,
    StackOverflow,
    BadIndex,
    /// The program must leave exactly one colour.
    BadResult,
}

/// Verified bytecode.
#[derive(Clone, Copy, Debug)]
pub struct Program<'a>(&'a [u8]);

impl<'a> Program<'a> {
    pub fn load(code: &'a [u8]) -> Result<Self, LoadError> {
        let (mut pc, mut depth, mut set) = (0, 0usize, 0u32);
        while pc < code.len() {
            let op = Op::from_u8(code[pc]).ok_or(LoadError::UnknownOp)?;
            pc += 1;
            match op {
                Op::Const => pc += 4,
                Op::Var | Op::Get | Op::Set => {
                    let i = *code.get(pc).ok_or(LoadError::Truncated)? as usize;
                    let ok = match op {
                        Op::Var => i < VARS.len(),
                        Op::Get => i < LOCALS && set & (1 << i) != 0,
                        _ => i < LOCALS,
                    };
                    if !ok {
                        return Err(LoadError::BadIndex);
                    }
                    if op == Op::Set {
                        set |= 1 << i;
                    }
                    pc += 1;
                }
                _ => {}
            }
            if pc > code.len() {
                return Err(LoadError::Truncated);
            }
            depth = depth.checked_sub(op.pops()).ok_or(LoadError::StackUnderflow)? + op.pushes();
            if depth > STACK {
                return Err(LoadError::StackOverflow);
            }
        }
        if depth == 3 {
            Ok(Self(code))
        } else {
            Err(LoadError::BadResult)
        }
    }

    /// Colour of one LED, every channel in 0..=1.
    pub fn eval(&self, f: &Frame, l: &Led) -> [f32; 3] {
        let code = self.0;
        let mut s = [0f32; STACK];
        let mut locals = [0f32; LOCALS];
        let mut sp = 0;
        let mut pc = 0;
        while let Some(op) = code.get(pc).and_then(|b| Op::from_u8(*b)) {
            pc += 1;
            // Safe indexing: `load` proved that sp stays within bounds.
            sp -= op.pops();
            let a = &s[sp..];
            let arg = code.get(pc).copied().unwrap_or(0) as usize;
            let mut out = [0f32; 3];
            match op {
                Op::Const => {
                    out[0] = f32::from_le_bytes([code[pc], code[pc + 1], code[pc + 2], code[pc + 3]]);
                    pc += 4;
                }
                Op::Var => {
                    out[0] = var(arg, f, l);
                    pc += 1;
                }
                Op::Get => {
                    out[0] = locals[arg];
                    pc += 1;
                }
                Op::Set => {
                    locals[arg] = a[0];
                    pc += 1;
                }
                Op::Hsv => out = hsv(a[0], a[1], a[2]),
                Op::ColorAdd => out = [a[0] + a[3], a[1] + a[4], a[2] + a[5]],
                Op::ColorScale => out = [a[0] * a[3], a[1] * a[3], a[2] * a[3]],
                Op::ColorMix => {
                    let k = unit(a[6]);
                    out = [lerp(a[0], a[3], k), lerp(a[1], a[4], k), lerp(a[2], a[5], k)];
                }
                Op::ColorSelect => {
                    let b = if a[0] != 0.0 { &a[1..4] } else { &a[4..7] };
                    out.copy_from_slice(b);
                }
                _ => out[0] = scalar(op, a, f, l),
            }
            let n = op.pushes();
            s[sp..sp + n].copy_from_slice(&out[..n]);
            sp += n;
        }
        [unit(s[0]), unit(s[1]), unit(s[2])]
    }
}

fn var(i: usize, f: &Frame, l: &Led) -> f32 {
    match i {
        0 => l.x,
        1 => l.y,
        2 => l.index,
        3 => l.press,
        4 => l.age,
        5 => l.heat,
        6 => f.t,
        7 => f.count,
        8 => f.center.0,
        9 => f.center.1,
        10 => core::f32::consts::PI,
        11..=13 => f.c1[i - 11],
        _ => f.c2[(i - 14).min(2)],
    }
}

fn scalar(op: Op, a: &[f32], f: &Frame, l: &Led) -> f32 {
    let truth = |b: bool| b as u8 as f32;
    match op {
        Op::Add => a[0] + a[1],
        Op::Sub => a[0] - a[1],
        Op::Mul => a[0] * a[1],
        Op::Div => {
            if a[1] == 0.0 {
                0.0
            } else {
                a[0] / a[1]
            }
        }
        Op::Mod => {
            if a[1] == 0.0 {
                0.0
            } else {
                a[0] - a[1] * libm::floorf(a[0] / a[1])
            }
        }
        Op::Pow => libm::powf(a[0].max(0.0), a[1]),
        Op::Neg => -a[0],
        Op::Not => truth(a[0] == 0.0),
        Op::Lt => truth(a[0] < a[1]),
        Op::Le => truth(a[0] <= a[1]),
        Op::Eq => truth(a[0] == a[1]),
        Op::And => truth(a[0] != 0.0 && a[1] != 0.0),
        Op::Or => truth(a[0] != 0.0 || a[1] != 0.0),
        Op::Select => {
            if a[0] != 0.0 {
                a[1]
            } else {
                a[2]
            }
        }
        Op::Sin => libm::sinf(a[0]),
        Op::Cos => libm::cosf(a[0]),
        Op::Abs => libm::fabsf(a[0]),
        Op::Fract => fract(a[0]),
        Op::Floor => libm::floorf(a[0]),
        Op::Sqrt => libm::sqrtf(a[0].max(0.0)),
        Op::Min => a[0].min(a[1]),
        Op::Max => a[0].max(a[1]),
        Op::Clamp => a[0].max(a[1]).min(a[2]),
        Op::Mix => lerp(a[0], a[1], a[2]),
        Op::Smooth => smooth(if a[1] == a[0] { truth(a[2] >= a[0]) } else { unit((a[2] - a[0]) / (a[1] - a[0])) }),
        Op::Wave => 0.5 + 0.5 * libm::sinf(fract(a[0]) * core::f32::consts::TAU),
        Op::Tri => 1.0 - libm::fabsf(2.0 * fract(a[0]) - 1.0),
        Op::Hash => hash(libm::floorf(a[0]) as i32, 0, 0),
        Op::Noise => noise(a[0], a[1], a[2]),
        Op::Dist => hypot(a[0] - a[2], a[1] - a[3]),
        Op::Angle => fract(libm::atan2f(a[1], a[0]) / core::f32::consts::TAU),
        Op::Ripple => f.presses.iter().fold(0.0, |m: f32, p| {
            let ring = 1.0 - libm::fabsf(hypot(l.x - p.x, l.y - p.y) - p.age * a[0]) / a[1].max(0.001);
            m.max(ring * unit(1.2 - p.age))
        }),
        Op::Near => f.presses.iter().fold(0.0, |m: f32, p| {
            let d = 1.0 - hypot(l.x - p.x, l.y - p.y) / a[0].max(0.001);
            m.max(d.max(0.0) * unit(1.0 - p.age / a[1].max(0.001)))
        }),
        _ => 0.0,
    }
}

/// Clamp to 0..=1; NaN becomes 0.
fn unit(v: f32) -> f32 {
    if v > 0.0 {
        v.min(1.0)
    } else {
        0.0
    }
}
fn fract(v: f32) -> f32 {
    v - libm::floorf(v)
}
fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn smooth(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}
fn hypot(x: f32, y: f32) -> f32 {
    libm::sqrtf(x * x + y * y)
}

/// Hue wraps, saturation and value are clamped to 0..=1.
pub fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let (h, s, v) = (fract(h) * 6.0, unit(s), unit(v));
    let ch = |shift: f32| {
        let k = (h + shift) % 6.0;
        v - v * s * unit(k.min(4.0 - k))
    };
    [ch(5.0), ch(3.0), ch(1.0)]
}

fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add((y as u32).wrapping_mul(0x85EB_CA77))
        .wrapping_add((z as u32).wrapping_mul(0xC2B2_AE3D));
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

/// Smooth value noise, 0..1.
fn noise(x: f32, y: f32, z: f32) -> f32 {
    let (fx, fy, fz) = (libm::floorf(x), libm::floorf(y), libm::floorf(z));
    let (u, v, w) = (smooth(x - fx), smooth(y - fy), smooth(z - fz));
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let at = |dx: i32, dy: i32, dz: i32| hash(ix.wrapping_add(dx), iy.wrapping_add(dy), iz.wrapping_add(dz));
    let plane = |dz| lerp(lerp(at(0, 0, dz), at(1, 0, dz), u), lerp(at(0, 1, dz), at(1, 1, dz), u), v);
    lerp(plane(0), plane(1), w)
}
