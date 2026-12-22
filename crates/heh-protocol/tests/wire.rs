use heh_protocol::*;

fn round<T: Wire + PartialEq + std::fmt::Debug>(v: T) {
    let mut buf = vec![0u8; T::SIZE];
    let mut w = Writer::new(&mut buf);
    v.write(&mut w);
    assert_eq!(w.finish(), Some(T::SIZE), "SIZE is wrong");
    assert_eq!(T::read(&mut Reader::new(&buf)).as_ref(), Some(&v));
    assert_eq!(T::read(&mut Reader::new(&buf[..T::SIZE - 1])), None);
}

#[test]
fn records_round_trip() {
    round(Hello { protocol: 1, firmware: [1, 2, 3], mcu: Mcu::Rp2350 });
    round(Capabilities {
        features: Features::SOCD.with(Features::DKS),
        polling: PollingRates(0xF),
        keys: 97,
        layers: 4,
        profiles: 4,
        advanced_slots: 32,
        macros: 16,
        curves: 4,
        per_key_leds: 97,
        underglow_leds: 20,
        effects: 30,
        fx_slots: 4,
        fx_max_len: 512,
        adc_bits: 12,
        scan_hz: 16_000,
        descriptor_len: 1200,
    });
    round(Settings { polling: PollingRate::Hz8000, ..Default::default() });
    round(Actuation { rapid_trigger: true, continuous: true, ..Default::default() });
    for kind in [
        AdvancedKind::Empty,
        AdvancedKind::Socd { partner: 9, mode: SocdMode::Deeper, both_um: 3000 },
        AdvancedKind::Dks { codes: [4, 5, 6, 7], actions: [1, 2, 3, 4], bottom_um: 3200 },
        AdvancedKind::ModTap { tap: 4, hold: 0xE0, term_ms: 200, hold_on_other: true },
        AdvancedKind::Toggle { code: 0x39, term_ms: 180 },
        AdvancedKind::OnRelease { code: 7, hold_ms: 40 },
        AdvancedKind::Group { others: [1, 2, 3, NONE, NONE], mode: GroupMode::Turns, turn_ms: 30 },
    ] {
        round(AdvancedKey { layer: 1, key: 7, kind });
    }
    round(MacroStep::DelayMs(50));
    round(Calibration { rest: 2000, bottom: 900, noise_x10: 150, curve: 1, rest_ok: true, bottom_ok: false });
    round(Analog { raw: 4095, travel_um: 3999, pressed: true });
    round(Lighting::default());
    round(PadOptions { on: true, typing: PadTyping::All, deeper_wins: false, square: true, ..Default::default() });
    round(PadInput::RightTrigger);
    round(Indicator { on: true, colour: [1, 2, 3], keys: [4, 5, NONE, NONE] });
    round(KeyShape { key: 1, led: 1, x: 290, y: 92, w: 112, h: 16, group: 5, choices: 1, flags: 0 });
}

#[test]
fn packets_detect_any_single_bit_flip() {
    let p = Packet::request(Command::SetSettings, 42, &[1, 2, 3]);
    assert_eq!(Packet::parse(&p.0), Ok(p));
    for bit in 0..512 {
        let mut b = p.0;
        b[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(Packet::parse(&b), Err(FrameError::Crc));
    }
}

#[test]
fn crc_check_values() {
    assert_eq!(crc8(b"123456789"), 0xF4);
    assert_eq!(crc16(b"123456789"), 0x29B1);
}

#[test]
fn commands_have_unique_ids() {
    let mut ids: Vec<u8> = Command::ALL.iter().map(|c| *c as u8).collect();
    ids.dedup();
    assert_eq!(ids.len(), Command::ALL.len());
}

/// The values printed in docs/PROTOCOL.md, for implementations in other languages.
#[test]
fn documented_test_vectors() {
    let hello = Packet::request(Command::Hello, 42, &[]).0;
    assert_eq!((&hello[..4], hello[63]), (&[1, 0x2A, 0, 0][..], 0x93));
    assert_eq!((crc8(b"123456789"), crc16(b"123456789")), (0xF4, 0x29B1));
    let sizes = [Hello::SIZE, Capabilities::SIZE, Settings::SIZE, Actuation::SIZE, AdvancedKey::SIZE];
    assert_eq!(sizes, [10, 24, 12, 8, 24]);
    let sizes = [MacroStep::SIZE, Calibration::SIZE, Curve::SIZE, Analog::SIZE, Lighting::SIZE, KeyShape::SIZE];
    assert_eq!(sizes, [4, 8, 134, 4, 10, 11]);
    assert_eq!([PadInput::SIZE, PadOptions::SIZE, Indicator::SIZE], [1, 12, 8]);
}

#[test]
fn names_are_cut_at_characters() {
    let long = "Pokój gościnny żółty";
    let name = Name::new(long);
    assert!(long.starts_with(name.as_str()) && name.as_str().len() >= Name::SIZE - 1);
    assert_eq!(Name::default().as_str(), "");
    round(name);
    assert_eq!(Name::read(&mut Reader::new(&[0xFF; Name::SIZE])), None);
}

#[test]
fn updates_arrive_in_order_and_undamaged() {
    use heh_protocol::update::*;
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    let data: Vec<u8> = (0..200).collect();
    let image = ImageHeader { board: Name::new("HEH87"), version: [1, 2, 3], len: 200, crc: crc32(&data) };
    round(image);
    assert_eq!(Receiver::new(image, "Other", 1000).err(), Some(Status::Invalid));
    assert_eq!(Receiver::new(image, "HEH87", 199).err(), Some(Status::OutOfRange));

    let mut r = Receiver::new(image, "HEH87", 200).unwrap();
    assert_eq!(r.accept(0, &data[..100]), Ok(true));
    r.written(&data[..100]);
    assert_eq!(r.accept(0, &data[..100]), Ok(false), "a repeated chunk");
    assert_eq!(r.accept(150, &data[150..]), Err(Status::Invalid), "a gap");
    assert_eq!(r.accept(100, &[0; 101]), Err(Status::OutOfRange));
    assert_eq!(r.accept(u32::MAX, &[0; 9]), Err(Status::OutOfRange));
    assert_eq!(r.complete(), Err(Status::Invalid), "half of it");
    let mut damaged = r;
    damaged.written(&[7; 100]);
    assert_eq!(damaged.complete(), Err(Status::BadCrc));
    r.written(&data[100..]);
    assert_eq!(r.complete(), Ok(()));
}
