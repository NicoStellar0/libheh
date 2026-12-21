//! The public switch list.

use heh_core::Magnet;
use heh_protocol::Curve;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub id: u16,
    pub maker: String,
    pub name: String,
    pub travel_mm: f64,
    /// Flux at the sensor, if the maker publishes it.
    pub rest_gauss: Option<f64>,
    pub bottom_gauss: Option<f64>,
    /// PCB thickness these values were measured with, which changes them a lot.
    pub pcb_mm: Option<f64>,
    pub source: String,
}

/// Flux rises about ninefold in the switches that publish numbers.
const TYPICAL_FLUX: (f64, f64) = (100.0, 900.0);

impl Switch {
    pub fn curve(&self) -> Curve {
        let (rest, bottom) = self.rest_gauss.zip(self.bottom_gauss).unwrap_or(TYPICAL_FLUX);
        Magnet::from_flux(self.travel_mm, rest, bottom).curve(self.id, (self.travel_mm * 1000.0).round() as u16)
    }
    pub fn has_flux(&self) -> bool {
        self.rest_gauss.is_some() && self.bottom_gauss.is_some()
    }
}

pub fn all() -> Vec<Switch> {
    serde_json::from_str(include_str!("../../../switches/switches.json")).expect("switches.json is valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_valid() {
        let list = all();
        let mut ids: Vec<u16> = list.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), list.len(), "ids must be unique");
        for s in &list {
            assert!(s.id != 0 && s.curve().is_valid(), "{}", s.name);
            assert!((1.0..=6.0).contains(&s.travel_mm), "{}", s.name);
            assert!(s.pcb_mm.is_none_or(|t| (0.8..=2.0).contains(&t) && s.has_flux()), "{}", s.name);
            assert_eq!(s.rest_gauss.is_some(), s.bottom_gauss.is_some(), "{}", s.name);
            assert!(s.source.starts_with("https://"), "{} needs a source", s.name);
        }
    }
}
