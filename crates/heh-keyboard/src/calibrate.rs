use heh_core::MIN_SPAN;
use heh_protocol::{Calibration, CalibrationPhase, CalibrationStatus};

const REST_MS: u32 = 1500;

/// Collected while nobody touches the keyboard. Sums of differences from the
/// first sample need no fractions and never get close to overflowing.
#[derive(Clone, Copy, Default)]
struct Rest {
    first: u16,
    sum: i32,
    squares: u64,
}

/// A slow average, and the furthest point it has reached. In 1/256 counts.
#[derive(Clone, Copy, Default)]
struct Bottom {
    average: i32,
    peak: i32,
    /// To fall back to if the key is never pressed.
    before: u16,
    before_ok: bool,
}

pub(crate) struct Calibrating<const KEYS: usize> {
    phase: CalibrationPhase,
    frames: u32,
    rest: [Rest; KEYS],
    bottom: [Bottom; KEYS],
}

impl<const KEYS: usize> Calibrating<KEYS> {
    pub fn new() -> Self {
        Self {
            phase: CalibrationPhase::Idle,
            frames: 0,
            rest: [Rest::default(); KEYS],
            bottom: [Bottom::default(); KEYS],
        }
    }

    pub fn phase(&self) -> CalibrationPhase {
        self.phase
    }

    pub fn start(&mut self, phase: CalibrationPhase, cal: &mut [Calibration; KEYS]) {
        if self.phase == CalibrationPhase::Bottom {
            for (c, b) in cal.iter_mut().zip(&self.bottom).filter(|(c, _)| !c.bottom_ok) {
                (c.bottom, c.bottom_ok) = (b.before, b.before_ok);
            }
        }
        self.phase = phase;
        self.frames = 0;
        self.rest = [Rest::default(); KEYS];
        if phase == CalibrationPhase::Bottom {
            for (c, b) in cal.iter_mut().zip(&mut self.bottom) {
                let rest = (c.rest as i32) << 8;
                *b = Bottom { average: rest, peak: rest, before: c.bottom, before_ok: c.bottom_ok };
                c.bottom_ok = false;
            }
        }
    }

    /// Once per frame. Returns whether a value has changed.
    pub fn frame(
        &mut self,
        raw: &[u16; KEYS],
        cal: &mut [Calibration; KEYS],
        frames_per_ms: u32,
        assumed_span: u16,
    ) -> bool {
        match self.phase {
            CalibrationPhase::Idle => false,
            CalibrationPhase::Rest => {
                if self.frames == 0 {
                    self.rest.iter_mut().zip(raw).for_each(|(r, v)| r.first = *v);
                }
                for (r, v) in self.rest.iter_mut().zip(raw) {
                    let d = *v as i32 - r.first as i32;
                    r.sum += d;
                    r.squares += d.unsigned_abs() as u64 * d.unsigned_abs() as u64;
                }
                self.frames += 1;
                if self.frames < REST_MS * frames_per_ms {
                    return false;
                }
                let n = self.frames as f32;
                for (c, r) in cal.iter_mut().zip(&self.rest) {
                    let mean = r.sum as f32 / n;
                    let rest = r.first as i32 + libm::roundf(mean) as i32;
                    let shift = rest - c.rest as i32;
                    // A key that has never been pressed: guess, `learn` corrects it.
                    let bottom = if c.rest_ok { c.bottom as i32 + shift } else { rest + assumed_span as i32 };
                    let deviation = libm::sqrtf((r.squares as f32 / n - mean * mean).max(0.0));
                    c.rest = rest as u16;
                    c.bottom = bottom.clamp(0, 65535) as u16;
                    c.noise_x10 = libm::roundf(deviation * 10.0) as u16;
                    c.rest_ok = true;
                }
                self.phase = CalibrationPhase::Idle;
                true
            }
            CalibrationPhase::Bottom => {
                let mut changed = false;
                // Every key once per millisecond.
                let step = frames_per_ms as usize;
                let first = self.frames as usize % step;
                self.frames = self.frames.wrapping_add(1);
                for k in (first..KEYS).step_by(step) {
                    let (c, b) = (&mut cal[k], &mut self.bottom[k]);
                    let rest = (c.rest as i32) << 8;
                    b.average += (((raw[k] as i32) << 8) - b.average) / 8;
                    let away = (b.average - rest).abs();
                    if away > (b.peak - rest).abs() {
                        b.peak = b.average;
                    }
                    let peak = (b.peak - rest).abs();
                    // Taken once the key has clearly come back up.
                    if peak > (MIN_SPAN as i32) << 8 && away < peak / 2 {
                        let bottom = ((b.peak + 128) >> 8).clamp(0, 65535) as u16;
                        changed |= !c.bottom_ok || c.bottom != bottom;
                        (c.bottom, c.bottom_ok) = (bottom, true);
                    }
                }
                changed
            }
        }
    }

    pub fn status(&self, cal: &[Calibration; KEYS], mounted: &[bool; KEYS], frames_per_ms: u32) -> CalibrationStatus {
        let (done, total) = match self.phase {
            CalibrationPhase::Idle => (0, 0),
            CalibrationPhase::Rest => ((self.frames * 100 / (REST_MS * frames_per_ms)).min(100) as u8, 100),
            CalibrationPhase::Bottom => {
                let count = |f: &dyn Fn(usize) -> bool| (0..KEYS).filter(|k| f(*k)).count() as u8;
                (count(&|k| mounted[k] && cal[k].bottom_ok), count(&|k| mounted[k]))
            }
        };
        CalibrationStatus { phase: self.phase, done, total }
    }
}

/// Keys of a new keyboard work at once: until a key has been calibrated, the
/// furthest it has been is its bottom, on whichever side of the rest value.
/// Returns whether that has moved.
pub(crate) fn learn(value: u16, cal: &mut Calibration) -> bool {
    if cal.bottom_ok || !cal.rest_ok {
        return false;
    }
    let (away, span) = (value as i32 - cal.rest as i32, cal.bottom as i32 - cal.rest as i32);
    // The other pole faces the sensor. An eighth of the swing is no accident.
    let turned = away.signum() != span.signum() && away.abs() > span.abs() / 8;
    if turned {
        cal.bottom = (cal.rest as i32 - span).clamp(0, 65535) as u16;
    } else if away.signum() == span.signum() && away.abs() > span.abs() {
        cal.bottom = value;
    } else {
        return false;
    }
    true
}
