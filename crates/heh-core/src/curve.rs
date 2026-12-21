use heh_protocol::{Curve, CURVE_POINTS};
use libm::sqrt;

/// Cylindrical magnet moving along its axis towards the sensor. Used to model a
/// switch until somebody measures it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Magnet {
    pub radius_mm: f64,
    pub length_mm: f64,
    /// Magnet face to sensor with the switch bottomed out.
    pub gap_mm: f64,
}

impl Magnet {
    /// Fit the gap from the flux a maker publishes for rest and bottom. Magnets
    /// used in switches are close to 2.9 mm wide and 3 mm long.
    pub fn from_flux(travel_mm: f64, rest_gauss: f64, bottom_gauss: f64) -> Self {
        let ratio = bottom_gauss / rest_gauss;
        let magnet = |gap_mm| Self { radius_mm: 1.45, length_mm: 3.0, gap_mm };
        // The ratio falls steadily with the gap, so bisection is enough.
        let (mut near, mut far) = (0.05, 10.0);
        for _ in 0..50 {
            let gap = (near + far) / 2.0;
            let m = magnet(gap);
            if m.field(gap) / m.field(gap + travel_mm) > ratio {
                near = gap;
            } else {
                far = gap;
            }
        }
        magnet((near + far) / 2.0)
    }

    /// Relative field on the axis at distance `d` from the face.
    pub fn field(&self, d: f64) -> f64 {
        let term = |z: f64| z / sqrt(z * z + self.radius_mm * self.radius_mm);
        term(d + self.length_mm) - term(d)
    }

    pub fn curve(&self, switch_id: u16, travel_um: u16) -> Curve {
        let travel = travel_um as f64 / 1000.0;
        let (rest, bottom) = (self.field(self.gap_mm + travel), self.field(self.gap_mm));
        let mut points = [0u16; CURVE_POINTS];
        for (i, p) in points.iter_mut().enumerate() {
            let z = travel * i as f64 / (CURVE_POINTS - 1) as f64;
            let n = (self.field(self.gap_mm + travel - z) - rest) / (bottom - rest);
            *p = (n * 65535.0 + 0.5) as u16;
        }
        Curve { switch_id, travel_um, points }
    }
}

/// Signal to distance. `hint` remembers the last segment: fingers move far
/// slower than the scan, so the search is nearly always zero or one step.
pub fn travel_um(curve: &Curve, norm: u16, hint: &mut u8) -> u16 {
    const LAST: usize = CURVE_POINTS - 2;
    let p = &curve.points;
    let mut i = (*hint as usize).min(LAST);
    while i > 0 && norm < p[i] {
        i -= 1;
    }
    while i < LAST && norm >= p[i + 1] {
        i += 1;
    }
    *hint = i as u8;
    let (lo, hi) = (p[i] as u32, p[i + 1] as u32);
    let norm = (norm as u32).clamp(lo, hi.max(lo));
    // 16.8 fixed point inside the segment.
    let frac = ((norm - lo) << 8).checked_div(hi - lo).unwrap_or(0);
    let pos = ((i as u32) << 8) + frac;
    let full = (CURVE_POINTS as u32 - 1) << 8;
    ((pos * curve.travel_um as u32 + full / 2) / full) as u16
}

/// How far the key must move at `at_um` for the signal to change by `noise_x10`
/// (tenths of a 16-bit count). This is the real precision of a key, as opposed
/// to the step size of a slider.
pub fn resolution_um(curve: &Curve, span: u16, noise_x10: u16, at_um: u16) -> u16 {
    if span == 0 || curve.travel_um == 0 {
        return u16::MAX;
    }
    let i = (at_um as usize * (CURVE_POINTS - 1) / curve.travel_um as usize).min(CURVE_POINTS - 2);
    let rise = (curve.points[i + 1] - curve.points[i]).max(1) as u64;
    // noise/10 counts * (segment length / (rise/65535 * span counts))
    let um = noise_x10 as u64 * curve.travel_um as u64 * 65535 / (10 * (CURVE_POINTS as u64 - 1) * rise * span as u64);
    um.min(u16::MAX as u64) as u16
}
