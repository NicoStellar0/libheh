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
    pub look: Option<Look>,
}

/// Colours and stem as on photos of the switch.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub top: Option<Part>,
    pub stem: Option<Part>,
    pub bottom: Option<Part>,
    pub shape: Shape,
}

/// "clear" or a colour like "#1f5a45".
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(try_from = "String")]
pub enum Part {
    Clear,
    Solid([u8; 3]),
}

impl TryFrom<String> for Part {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        if s == "clear" {
            return Ok(Part::Clear);
        }
        let hex = s.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
        hex.map(|h| Part::Solid([(h >> 16) as u8, (h >> 8) as u8, h as u8])).ok_or(format!("{s} is no colour"))
    }
}

impl Part {
    pub fn css(&self) -> String {
        match self {
            Part::Clear => "var(--clear)".into(),
            Part::Solid([r, g, b]) => format!("rgb({r} {g} {b})"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Cross,
    /// A cross with walls around it.
    Box,
    /// The same with a round wall.
    Round,
    Ufo,
}

/// Rough colour of the stem, to look for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    White,
    Black,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Pink,
}

impl Tone {
    pub const ALL: [Tone; 9] = [
        Tone::White,
        Tone::Black,
        Tone::Red,
        Tone::Orange,
        Tone::Yellow,
        Tone::Green,
        Tone::Blue,
        Tone::Purple,
        Tone::Pink,
    ];

    pub fn name(self) -> &'static str {
        ["White", "Black", "Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Pink"][self as usize]
    }
    pub fn css(self) -> &'static str {
        ["#f4f4f4", "#222222", "#c8221c", "#f0843a", "#f2ce1e", "#4fb87c", "#3a78d0", "#7a52c8", "#f0a0b4"]
            [self as usize]
    }

    fn of(rgb: [u8; 3]) -> Self {
        let [r, g, b] = rgb.map(|c| c as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (chroma, light) = (max - min, (max + min) / 2.0);
        if chroma < 0.1 {
            return if light < 0.5 { Tone::Black } else { Tone::White };
        }
        let hue = 60.0
            * if max == r {
                ((g - b) / chroma).rem_euclid(6.0)
            } else if max == g {
                (b - r) / chroma + 2.0
            } else {
                (r - g) / chroma + 4.0
            };
        match hue {
            _ if light < 0.12 => Tone::Black,
            h if !(18.0..290.0).contains(&h) && light > 0.66 => Tone::Pink,
            h if (290.0..345.0).contains(&h) => Tone::Pink,
            h if !(12.0..345.0).contains(&h) => Tone::Red,
            h if h < 41.0 => Tone::Orange,
            h if h < 68.0 => Tone::Yellow,
            h if h < 175.0 => Tone::Green,
            h if h < 243.0 => Tone::Blue,
            _ => Tone::Purple,
        }
    }
}

/// Chip for the makers with a single switch.
pub const OTHERS: &str = "Others";

/// The makers with several switches, those with most first.
pub fn makers(list: &[Switch]) -> Vec<String> {
    let mut count: Vec<(usize, &str)> = Vec::new();
    for s in list {
        match count.iter_mut().find(|c| c.1 == s.maker) {
            Some(c) => c.0 += 1,
            None => count.push((1, &s.maker)),
        }
    }
    count.retain(|c| c.0 > 1);
    count.sort_by_key(|c| std::cmp::Reverse(c.0));
    count.iter().map(|c| c.1.to_string()).chain([OTHERS.to_string()]).collect()
}

/// Flux rises about ninefold in the switches that publish numbers.
const TYPICAL_FLUX: (f64, f64) = (100.0, 900.0);

impl Switch {
    pub fn curve(&self) -> Curve {
        let (rest, bottom) = self.rest_gauss.zip(self.bottom_gauss).unwrap_or(TYPICAL_FLUX);
        Magnet::from_flux(self.travel_mm, rest, bottom).curve(self.id, (self.travel_mm * 1000.0).round() as u16)
    }
    pub fn tone(&self) -> Option<Tone> {
        match self.look.as_ref()?.stem? {
            Part::Clear => Some(Tone::White),
            Part::Solid(rgb) => Some(Tone::of(rgb)),
        }
    }
    pub fn has_flux(&self) -> bool {
        self.rest_gauss.is_some() && self.bottom_gauss.is_some()
    }
}

pub fn all() -> Vec<Switch> {
    serde_json::from_str(include_str!("../../../switches/switches.json")).expect("switches.json is valid")
}

/// The same with the switches of a maker next to each other.
pub fn by_maker() -> Vec<Switch> {
    let mut list = all();
    let makers = makers(&list);
    list.sort_by_key(|s| makers.iter().position(|m| *m == s.maker).unwrap_or(makers.len()));
    list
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

    #[test]
    fn stems_are_sorted_by_colour() {
        let list = all();
        let tone = |name: &str| list.iter().find(|s| s.name == name).and_then(|s| s.tone());
        for (name, wanted) in [
            ("Magnetic Jade Pro", Tone::White),
            ("Flash", Tone::Black),
            ("RGB Magneto", Tone::Red),
            ("Helios", Tone::Orange),
            ("Milky Yellow HE", Tone::Yellow),
            ("Magnetic Green Dragon", Tone::Green),
            ("Magnetic Jade Sapphire HE", Tone::Blue),
            ("Nebula, dual rail", Tone::Purple),
            ("Lychee", Tone::Pink),
        ] {
            assert_eq!(tone(name), Some(wanted), "{name}");
        }
        for t in Tone::ALL {
            let names: Vec<_> = list.iter().filter(|s| s.tone() == Some(t)).map(|s| &s.name).collect();
            println!("{t:?} {names:?}");
            assert!(!names.is_empty(), "nothing is {t:?}");
        }
    }
}
