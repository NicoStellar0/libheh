//! The HEH87: positions from `firmware/key_positions.json`, wiring from
//! `firmware/hall_mux_map.csv`. The tests compare both.

use crate::board::*;
use crate::config::Code;
use heh_core::Magnet;
use heh_protocol::keycode::{layer, media, system, LayerOp, TRANSPARENT};
use heh_protocol::*;

pub const KEYS: usize = 97;
pub const GLOW: usize = 20;
pub const NAME: &str = "HEH87";

/// The board, with whatever depends on who runs the code.
pub const fn board(mcu: Mcu, firmware: [u8; 3], frames_per_ms: u32, image_room: u32) -> Board<KEYS, GLOW> {
    Board {
        name: NAME,
        vendor: "HEH",
        firmware,
        mcu,
        shapes: &SHAPES,
        underglow: &UNDERGLOW,
        groups: GROUPS,
        keymap: &KEYMAP,
        magnet: MAGNET,
        travel_um: 4000,
        assumed_span: 17_000,
        adc_bits: 12,
        frames_per_ms,
        polling: PollingRates(0xF),
        image_room,
    }
}

/// Stands in for the switch until somebody measures it.
pub const MAGNET: Magnet = Magnet { radius_mm: 1.45, length_mm: 3.0, gap_mm: 1.3 };

pub const GROUPS: &[LayoutGroup] = &[
    LayoutGroup { name: "Backspace", choices: &["2u", "Split"] },
    LayoutGroup { name: "Enter", choices: &["ANSI", "ISO"] },
    LayoutGroup { name: "Caps Lock", choices: &["Normal", "Stepped"] },
    LayoutGroup { name: "Left Shift", choices: &["2.25u", "Split"] },
    LayoutGroup { name: "Right Shift", choices: &["2.75u", "Split"] },
    LayoutGroup { name: "Spacebar", choices: &["7u", "3u, 1u, 3u"] },
    // WKL has blockers instead of both 1u keys of the bottom row.
    LayoutGroup { name: "Win keys", choices: &["WK", "WKL"] },
];

/// Centre x and width in key units, default HID usage.
type Row = (f32, &'static [(u8, f32, f32, u8)]);

/// Keys that exist in every layout.
const FIXED: &[Row] = &[
    (
        0.5,
        &[
            (1, 0.5, 1.0, 0x29),
            (2, 2.5, 1.0, 0x3A),
            (3, 3.5, 1.0, 0x3B),
            (9, 4.5, 1.0, 0x3C),
            (10, 5.5, 1.0, 0x3D),
            (33, 7.0, 1.0, 0x3E),
            (34, 8.0, 1.0, 0x3F),
            (35, 9.0, 1.0, 0x40),
            (41, 10.0, 1.0, 0x41),
            (49, 11.5, 1.0, 0x42),
            (50, 12.5, 1.0, 0x43),
            (51, 13.5, 1.0, 0x44),
            (52, 14.5, 1.0, 0x45),
            (68, 15.75, 1.0, 0x46),
            (69, 16.75, 1.0, 0x47),
            (70, 17.75, 1.0, 0x48),
        ],
    ),
    (
        1.75,
        &[
            (4, 0.5, 1.0, 0x35),
            (5, 1.5, 1.0, 0x1E),
            (6, 2.5, 1.0, 0x1F),
            (11, 3.5, 1.0, 0x20),
            (12, 4.5, 1.0, 0x21),
            (13, 5.5, 1.0, 0x22),
            (36, 6.5, 1.0, 0x23),
            (37, 7.5, 1.0, 0x24),
            (38, 8.5, 1.0, 0x25),
            (42, 9.5, 1.0, 0x26),
            (53, 10.5, 1.0, 0x27),
            (54, 11.5, 1.0, 0x2D),
            (55, 12.5, 1.0, 0x2E),
            (71, 15.75, 1.0, 0x49),
            (72, 16.75, 1.0, 0x4A),
            (73, 17.75, 1.0, 0x4B),
        ],
    ),
    (
        2.75,
        &[
            (7, 0.75, 1.5, 0x2B),
            (8, 2.0, 1.0, 0x14),
            (14, 3.0, 1.0, 0x1A),
            (15, 4.0, 1.0, 0x08),
            (16, 5.0, 1.0, 0x15),
            (25, 6.0, 1.0, 0x17),
            (39, 7.0, 1.0, 0x1C),
            (40, 8.0, 1.0, 0x18),
            (43, 9.0, 1.0, 0x0C),
            (44, 10.0, 1.0, 0x12),
            (56, 11.0, 1.0, 0x13),
            (57, 12.0, 1.0, 0x2F),
            (58, 13.0, 1.0, 0x30),
            (74, 15.75, 1.0, 0x4C),
            (75, 16.75, 1.0, 0x4D),
            (76, 17.75, 1.0, 0x4E),
        ],
    ),
    (
        3.75,
        &[
            (17, 2.25, 1.0, 0x04),
            (18, 3.25, 1.0, 0x16),
            (19, 4.25, 1.0, 0x07),
            (26, 5.25, 1.0, 0x09),
            (27, 6.25, 1.0, 0x0A),
            (45, 7.25, 1.0, 0x0B),
            (46, 8.25, 1.0, 0x0D),
            (47, 9.25, 1.0, 0x0E),
            (59, 10.25, 1.0, 0x0F),
            (60, 11.25, 1.0, 0x33),
            (61, 12.25, 1.0, 0x34),
        ],
    ),
    (
        4.75,
        &[
            (20, 2.75, 1.0, 0x1D),
            (21, 3.75, 1.0, 0x1B),
            (28, 4.75, 1.0, 0x06),
            (29, 5.75, 1.0, 0x19),
            (30, 6.75, 1.0, 0x05),
            (31, 7.75, 1.0, 0x11),
            (48, 8.75, 1.0, 0x10),
            (62, 9.75, 1.0, 0x36),
            (63, 10.75, 1.0, 0x37),
            (64, 11.75, 1.0, 0x38),
            (77, 16.75, 1.0, 0x52),
        ],
    ),
    (
        5.75,
        &[
            (22, 0.75, 1.5, 0xE0),
            (24, 3.25, 1.5, 0xE2),
            (65, 11.75, 1.5, 0xE6),
            (67, 14.25, 1.5, 0xE4),
            (78, 15.75, 1.0, 0x50),
            (79, 16.75, 1.0, 0x51),
            (80, 17.75, 1.0, 0x4F),
        ],
    ),
];

/// `(id, x, y, w, h, usage, group, choice mask, flags)`
#[rustfmt::skip]
const VARIANTS: [(u8, f32, f32, f32, f32, u8, u8, u8, u8); 21] = [
    (83, 14.0,   1.75, 2.0,  1.0, 0x2A, 0, 0b01, 0),
    (84, 13.5,   1.75, 1.0,  1.0, 0x31, 0, 0b10, 0),
    (85, 14.5,   1.75, 1.0,  1.0, 0x2A, 0, 0b10, 0),
    (88, 13.875, 3.75, 2.25, 1.0, 0x28, 1, 0b01, 0),
    (89, 14.25,  2.75, 1.5,  1.0, 0x31, 1, 0b01, 0),
    (86, 14.375, 3.25, 1.25, 2.0, 0x28, 1, 0b10, KeyShape::ISO_ENTER),
    (87, 13.25,  3.75, 1.0,  1.0, 0x32, 1, 0b10, 0),
    (81, 0.875,  3.75, 1.75, 1.0, 0x39, 2, 0b01, 0),
    // The stem sits at 0.625, the cap still covers 1.75u.
    (82, 0.875,  3.75, 1.75, 1.0, 0x39, 2, 0b10, KeyShape::STEPPED),
    (92, 1.125,  4.75, 2.25, 1.0, 0xE1, 3, 0b01, 0),
    (90, 0.625,  4.75, 1.25, 1.0, 0xE1, 3, 0b10, 0),
    (91, 1.75,   4.75, 1.0,  1.0, 0x64, 3, 0b10, 0),
    (95, 13.625, 4.75, 2.75, 1.0, 0xE5, 4, 0b01, 0),
    (93, 13.125, 4.75, 1.75, 1.0, 0xE5, 4, 0b10, 0),
    (94, 14.5,   4.75, 1.0,  1.0, 0x00, 4, 0b10, 0),
    (32, 7.5,    5.75, 7.0,  1.0, 0x2C, 5, 0b01, 0),
    (96, 5.5,    5.75, 3.0,  1.0, 0x2C, 5, 0b10, 0),
    (32, 7.5,    5.75, 1.0,  1.0, 0x2C, 5, 0b10, 0),
    (97, 9.5,    5.75, 3.0,  1.0, 0x2C, 5, 0b10, 0),
    (23, 2.0,    5.75, 1.0,  1.0, 0xE3, 6, 0b01, 0),
    (66, 13.0,   5.75, 1.0,  1.0, 0x00, 6, 0b01, 0),
];

const UNDERGLOW_MM: [(f32, f32); GLOW] = [
    (27.0, 19.5),
    (92.0, 19.5),
    (135.0, 19.5),
    (185.0, 19.5),
    (222.0, 19.5),
    (272.0, 19.5),
    (318.0, 19.5),
    (333.0, 42.3),
    (333.0, 61.3),
    (333.0, 89.9),
    (318.0, 99.5),
    (272.0, 99.5),
    (225.0, 99.5),
    (150.0, 99.5),
    (135.0, 99.5),
    (62.0, 99.5),
    (25.0, 99.5),
    (11.5, 80.4),
    (11.5, 61.3),
    (11.5, 42.3),
];

/// Multiplexer and its input for every sensor. [`DIRECT`] has a pin of its own.
#[rustfmt::skip]
pub const SENSORS: [(u8, u8); KEYS] = [
    (0, 6), (0, 4), (1, 5), (0, 7), (0, 5), (1, 7), (0, 2), (0, 0), (1, 4), (4, 7),
    (1, 6), (1, 0), (3, 7), (1, 3), (1, 1), (3, 3), (2, 7), (1, 2), (3, 2), (2, 6),
    (3, 1), (2, 0), (2, 5), (2, 4), (3, 6), (3, 5), (3, 4), (3, 0), (11, 2), (11, 1),
    (11, 5), (11, 4), (4, 6), (4, 5), (4, 4), (4, 3), (4, 1), (4, 0), (4, 2), (5, 2),
    (5, 7), (5, 3), (5, 1), (5, 5), (11, 3), (11, 7), (5, 0), (11, 6), (6, 7), (6, 5),
    (6, 4), (8, 2), (5, 6), (6, 6), (6, 1), (6, 3), (6, 2), (10, 3), (5, 4), (7, 3),
    (7, 7), (7, 2), (7, 1), (7, 6), (7, 0), (7, 4), (9, 3), (8, 3), (8, 6), (8, 7),
    (8, 1), (8, 0), (8, 5), (9, 6), (9, 5), (8, 4), (9, 4), (9, 2), (9, 1), (9, 0),
    (0, 1), (0, 3), (10, 7), (6, 0), (10, 6), (10, 4), (10, 1), (10, 2), (10, 5), (2, 2),
    (2, 1), (2, 3), (7, 5), (9, 7), (10, 0), (11, 0), (12, 0),
];
pub const DIRECT: u8 = 12;

/// Key units to sixteenths.
const fn q(v: f32) -> u16 {
    (v * 16.0 + 0.5) as u16
}

#[allow(clippy::too_many_arguments)]
const fn shape(id: u8, x: f32, y: f32, w: f32, h: f32, group: u8, choices: u8, flags: u8) -> KeyShape {
    KeyShape {
        key: id - 1,
        led: id - 1,
        x: q(x - w / 2.0),
        y: q(y - h / 2.0),
        w: q(w) as u8,
        h: q(h) as u8,
        group,
        choices,
        flags,
    }
}

const fn fixed_keys() -> usize {
    let (mut row, mut n) = (0, 0);
    while row < FIXED.len() {
        n += FIXED[row].1.len();
        row += 1;
    }
    n
}

// Loops instead of iterators, so that the tables end up in flash.
pub const SHAPES: [KeyShape; fixed_keys() + VARIANTS.len()] = {
    let mut out = [shape(1, 1.0, 1.0, 1.0, 1.0, NONE, 0, 0); fixed_keys() + VARIANTS.len()];
    let (mut n, mut row) = (0, 0);
    while row < FIXED.len() {
        let (y, keys) = FIXED[row];
        let mut i = 0;
        while i < keys.len() {
            let (id, x, w, _) = keys[i];
            out[n] = shape(id, x, y, w, 1.0, NONE, 0, 0);
            (n, i) = (n + 1, i + 1);
        }
        row += 1;
    }
    let mut i = 0;
    while i < VARIANTS.len() {
        let (id, x, y, w, h, _, group, choices, flags) = VARIANTS[i];
        out[n] = shape(id, x, y, w, h, group, choices, flags);
        (n, i) = (n + 1, i + 1);
    }
    out
};

pub const UNDERGLOW: [(u16, u16); GLOW] = {
    let mut out = [(0, 0); GLOW];
    let mut i = 0;
    while i < GLOW {
        // Offsets from the `board` section: key unit 0 lies at -1.431 / -0.581 mm.
        let (x, y) = UNDERGLOW_MM[i];
        out[i] = (q((x + 1.431) / 19.05), q((y + 0.581) / 19.05));
        i += 1;
    }
    out
};

/// The second layer, reachable from the outer key of split right shift and
/// from the right 1u key of the bottom row, which WKL does not have.
#[rustfmt::skip]
const FN_LAYER: [(usize, u16); 22] = [
    (1, system::BOOTLOADER),
    (2, media::BRIGHT_DOWN),
    (3, media::BRIGHT_UP),
    (33, media::PREV),
    (34, media::PLAY),
    (35, media::NEXT),
    (41, media::MUTE),
    (49, media::VOL_DOWN),
    (50, media::VOL_UP),
    (5, system::PROFILE),
    (6, system::PROFILE + 1),
    (11, system::PROFILE + 2),
    (12, system::PROFILE + 3),
    (23, system::WIN_LOCK),
    (71, system::LED_TOGGLE),
    (72, system::LED_NEXT),
    (73, system::LED_FASTER),
    (74, system::GLOW_TOGGLE),
    (75, system::LED_HUE),
    (76, system::LED_SLOWER),
    (77, system::LED_BRIGHTER),
    (79, system::LED_DIMMER),
];

pub const KEYMAP: [[Code; KEYS]; LAYERS] = {
    let mut map = [[Code(TRANSPARENT); KEYS]; LAYERS];
    let mut row = 0;
    while row < FIXED.len() {
        let keys = FIXED[row].1;
        let mut i = 0;
        while i < keys.len() {
            map[0][keys[i].0 as usize - 1] = Code(keys[i].3 as u16);
            i += 1;
        }
        row += 1;
    }
    let mut i = 0;
    while i < VARIANTS.len() {
        map[0][VARIANTS[i].0 as usize - 1] = Code(VARIANTS[i].5 as u16);
        i += 1;
    }
    map[0][94 - 1] = Code(layer(LayerOp::Momentary, 1));
    map[0][66 - 1] = Code(layer(LayerOp::Momentary, 1));
    let mut i = 0;
    while i < FN_LAYER.len() {
        map[1][FN_LAYER[i].0 - 1] = Code(FN_LAYER[i].1);
        i += 1;
    }
    map
};
