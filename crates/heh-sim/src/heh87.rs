//! Geometry of the HEH87 PCB, taken from `02_LAYOUT_COORDS.json`.

use heh_protocol::{keycode, KeyShape, LayoutGroup, NONE};

pub const KEYS: usize = 97;

pub const GROUPS: &[LayoutGroup] = &[
    LayoutGroup { name: "Backspace", choices: &["2u", "Split"] },
    LayoutGroup { name: "Enter", choices: &["ANSI", "ISO"] },
    LayoutGroup { name: "Caps Lock", choices: &["Normal", "Stepped"] },
    LayoutGroup { name: "Left Shift", choices: &["2.25u", "Split"] },
    LayoutGroup { name: "Right Shift", choices: &["2.75u", "Split"] },
    LayoutGroup { name: "Spacebar", choices: &["7u", "3u, 1u, 3u"] },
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
            (23, 2.0, 1.0, 0xE3),
            (24, 3.25, 1.5, 0xE2),
            (65, 11.75, 1.5, 0xE6),
            (66, 13.0, 1.0, 0xE7),
            (67, 14.25, 1.5, 0xE4),
            (78, 15.75, 1.0, 0x50),
            (79, 16.75, 1.0, 0x51),
            (80, 17.75, 1.0, 0x4F),
        ],
    ),
];

/// `(id, x, y, w, h, usage, group, choice mask, flags)`
#[rustfmt::skip]
const VARIANTS: &[(u8, f32, f32, f32, f32, u8, u8, u8, u8)] = &[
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
];

const UNDERGLOW_MM: [(f32, f32); 20] = [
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

#[allow(clippy::too_many_arguments)]
fn shape(id: u8, x: f32, y: f32, w: f32, h: f32, group: u8, choices: u8, flags: u8) -> KeyShape {
    let q = |v: f32| (v * 16.0).round() as u16;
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

pub fn shapes() -> Vec<KeyShape> {
    let fixed = FIXED
        .iter()
        .flat_map(|(y, keys)| keys.iter().map(move |(id, x, w, _)| shape(*id, *x, *y, *w, 1.0, NONE, 0, 0)));
    let variants = VARIANTS.iter().map(|&(id, x, y, w, h, _, g, c, f)| shape(id, x, y, w, h, g, c, f));
    fixed.chain(variants).collect()
}

pub fn underglow() -> Vec<(u16, u16)> {
    // Offsets from the `board` section: key unit 0 lies at -1.431 / -0.581 mm.
    let q = |mm: f32, off: f32| ((mm + off) / 19.05 * 16.0).round() as u16;
    UNDERGLOW_MM.iter().map(|(x, y)| (q(*x, 1.431), q(*y, 0.581))).collect()
}

/// Base layer plus an Fn layer reachable from split right shift and right GUI.
pub fn keymap(layers: usize) -> Vec<Vec<u16>> {
    use keycode::{layer, media, system, LayerOp};
    let mut map = vec![vec![keycode::TRANSPARENT; KEYS]; layers];
    for (_, keys) in FIXED {
        for (id, _, _, usage) in *keys {
            map[0][*id as usize - 1] = *usage as u16;
        }
    }
    for v in VARIANTS {
        map[0][v.0 as usize - 1] = v.5 as u16;
    }
    let mut set = |l: usize, id: usize, code: u16| {
        if let Some(layer) = map.get_mut(l) {
            layer[id - 1] = code;
        }
    };
    set(0, 94, layer(LayerOp::Momentary, 1));
    set(0, 66, layer(LayerOp::Momentary, 1));
    for (id, code) in [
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
    ] {
        set(1, id, code);
    }
    map
}
