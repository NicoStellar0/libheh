//! The tables of the HEH87 against the files they come from.

use heh_keyboard::{heh87, KEY_REPORT, KEY_REPORT_DESCRIPTOR, MEDIA_REPORT_DESCRIPTOR};

#[test]
fn sensors_match_the_schematic() {
    let csv = include_str!("../../../../docs/HEH87_hall_mux_map.csv");
    let rows: Vec<Vec<&str>> = csv.lines().skip(1).map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), heh87::KEYS);
    for (k, row) in rows.iter().enumerate() {
        assert_eq!(row[0], format!("H{}", k + 1));
        let want = match row[2].strip_prefix("U_MUX") {
            Some(mux) => (mux.parse().unwrap(), row[4].parse().unwrap()),
            None => (heh87::DIRECT, 0),
        };
        assert_eq!(heh87::SENSORS[k], want, "{}", row[0]);
    }
}

#[test]
fn no_two_keys_share_an_input() {
    let mut all = heh87::SENSORS.to_vec();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), heh87::KEYS);
}

/// The keyboard has no compiler, so the effects are compiled in advance.
#[test]
fn effects_are_up_to_date() {
    let text = include_str!("../src/effects.rs");
    let numbers = |s: &str| -> Vec<u8> {
        s.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).map(|n| n.parse().unwrap()).collect()
    };
    let inside: String = text.lines().skip_while(|l| !l.contains("EFFECTS")).skip(1).collect::<Vec<_>>().join("\n");
    let inside: String = inside.lines().map(|l| l.split("//").next().unwrap()).collect();
    let stored: Vec<Vec<u8>> = inside.split("&[").skip(1).map(numbers).collect();
    let fresh: Vec<Vec<u8>> = heh_fx::BUILTIN.iter().map(|e| heh_fx::compile(e.source).unwrap()).collect();
    assert_eq!(stored, fresh, "run `cargo run -q -p heh-fx --features compiler --example bytecode`");
}

/// Adds up the sizes in a descriptor: (input bits, output bits).
fn bits(descriptor: &[u8]) -> (usize, usize) {
    let (mut size, mut count, mut depth) = (0, 0, 0);
    let (mut input, mut output, mut i) = (0, 0, 0);
    while i < descriptor.len() {
        let n = [0, 1, 2, 4][descriptor[i] as usize & 3];
        let value = descriptor[i + 1..i + 1 + n].iter().rev().fold(0, |v, b| v << 8 | *b as usize);
        match descriptor[i] & 0xFC {
            0x74 => size = value,
            0x94 => count = value,
            0x80 => input += size * count,
            0x90 => output += size * count,
            0xA0 => depth += 1,
            0xC0 => depth -= 1,
            _ => {}
        }
        i += 1 + n;
    }
    assert_eq!((i, depth), (descriptor.len(), 0));
    (input, output)
}

#[test]
fn descriptors_describe_the_reports() {
    assert_eq!(bits(&KEY_REPORT_DESCRIPTOR), (KEY_REPORT * 8, 8));
    assert_eq!(bits(&MEDIA_REPORT_DESCRIPTOR), (16, 0));
    assert_eq!(bits(&heh_protocol::REPORT_DESCRIPTOR), (512, 512));
}
