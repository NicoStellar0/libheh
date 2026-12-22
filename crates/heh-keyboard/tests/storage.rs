mod common;
use common::*;
use heh_keyboard::install::{confirm, prepare, IMAGE_ROOM};
use heh_keyboard::recovery::{self, Recovery};
use heh_keyboard::storage::{load, work};
use heh_protocol::update::{crc32, CHUNK};
use heh_protocol::*;
use std::cell::RefCell;

type Shared = RefCell<Heh87>;

fn save(k: &Shared, chip: &mut Chip) -> Result<(), Status> {
    for _ in 0..10 {
        let result = k.borrow_mut().save();
        if result != Err(Status::Busy) {
            return result;
        }
        work(chip, k);
    }
    panic!("never finishes");
}

fn booted(chip: &mut Chip) -> Shared {
    let mut k = keyboard();
    load(chip, &mut k);
    k.into()
}

fn all_blobs(k: &Heh87) -> Vec<u8> {
    let mut all = Vec::new();
    for blob in Blob::ALL {
        for index in 0..=255 {
            let (mut offset, mut buf) = (0, [0; MAX_READ]);
            while let Ok(n @ 1..) = k.read_blob(*blob, index, offset, &mut buf) {
                all.extend_from_slice(&buf[..n]);
                offset += n;
            }
        }
    }
    all
}

/// Changes something in every table.
fn edit(k: &Shared, n: u8) {
    let mut k = k.borrow_mut();
    let settings = k.settings();
    k.set_settings(Settings { profile: 2, top_deadzone_um: n as u16, ..settings }).unwrap();
    k.set_lighting(Zone::Underglow, Lighting { speed: n, ..Default::default() }).unwrap();
    k.set_layout(1, 1).unwrap();
    for (blob, index) in [
        (Blob::Keymap, 0x31),
        (Blob::Actuation, 3),
        (Blob::Macro, 0x2F),
        (Blob::Paint, 0),
        (Blob::Paint, 1),
        (Blob::Names, 0),
        (Blob::Pad, 1),
        (Blob::Indicators, 0),
    ] {
        let record: &[u8] = if blob == Blob::Indicators { &[1, 9, n, 9, n, 255, 255, 255] } else { &[2, 0, n, 0] };
        k.write_blob(blob, index, 40, record).unwrap();
    }
    let slot = AdvancedKey { layer: 1, key: 96, kind: AdvancedKind::Toggle { code: n as u16, term_ms: 200 } };
    let mut record = [0; AdvancedKey::SIZE];
    slot.write(&mut Writer::new(&mut record));
    k.write_blob(Blob::Advanced, 1, 31 * record.len(), &record).unwrap();
    k.write_blob(Blob::Calibration, 0, 0, &[n, 100, 0, 200, 60, 0, 1, 3]).unwrap();
    k.write_blob(Blob::PadOptions, 2, 0, &[1, 2, 3, 0, n, 0, 100, 9, 150, 9, 255, 9]).unwrap();
    let code = heh_fx::compile(&format!("hsv({n} / 256, 1, 1)")).unwrap();
    k.write_blob(Blob::Fx, 3, 0, &code).unwrap();
    k.commit_fx(3, code.len() as u16, crc16(&code)).unwrap();
}

#[test]
fn everything_survives_a_restart() {
    let mut chip = Chip::new();
    let k = booted(&mut chip);
    assert!(!k.borrow().dirty());
    for n in 1..=5 {
        edit(&k, n);
        assert!(k.borrow().dirty());
        save(&k, &mut chip).unwrap();
        assert!(!k.borrow().dirty());
        let again = booted(&mut chip);
        assert!(all_blobs(&k.borrow()) == all_blobs(&again.borrow()));
        assert_eq!(k.borrow().settings(), again.borrow().settings());
        assert_eq!(k.borrow().layout(), again.borrow().layout());
        assert_eq!(k.borrow().lighting(Zone::Underglow), again.borrow().lighting(Zone::Underglow));
    }
    let before = chip.operations;
    save(&k, &mut chip).unwrap();
    assert_eq!(chip.operations, before, "nothing to save, nothing worn out");
    edit(&k, 9);
    k.borrow_mut().revert().unwrap();
    assert_eq!(k.borrow().settings().top_deadzone_um, 5);
}

#[test]
fn a_power_cut_while_saving_keeps_the_old_settings() {
    let mut chip = Chip::new();
    let k = booted(&mut chip);
    edit(&k, 1);
    save(&k, &mut chip).unwrap();
    edit(&k, 2);
    let start = chip.operations;
    save(&k, &mut chip.clone()).unwrap();
    let mut probe = chip.clone();
    edit(&k, 3);
    save(&k, &mut probe).unwrap();
    let total = probe.operations - start;
    assert!(total > 50);
    let mut seen = [0; 2];
    for n in 1..=total {
        edit(&k, 2);
        edit(&k, 3);
        let mut chip = chip.clone();
        chip.power = Power(Some(n));
        let result = save(&k, &mut chip);
        chip.power = Power(None);
        let value = booted(&mut chip).borrow().settings().top_deadzone_um;
        assert!(value == 1 || value == 3, "after {n} operations: {value}");
        assert!(result.is_err() || value == 3);
        seen[(value == 3) as usize] += 1;
        assert!(k.borrow().dirty() || result.is_ok());
        // And the next attempt works.
        save(&k, &mut chip).unwrap();
        assert_eq!(booted(&mut chip).borrow().settings().top_deadzone_um, 3);
    }
    assert!(seen[0] > 50, "{seen:?}");
}

#[test]
fn changes_made_with_keys_save_themselves() {
    let mut chip = Chip::new();
    let k = booted(&mut chip);
    // Let the first calibration pass.
    (0..1600 * 8).for_each(|_| k.borrow_mut().frame(&[30000; KEYS], |_| {}));
    let cal = Calibration { rest: 30000, bottom: 60000, noise_x10: 50, curve: 0, rest_ok: true, bottom_ok: true };
    let mut record = [0; Calibration::SIZE];
    cal.write(&mut Writer::new(&mut record));
    for i in 0..KEYS {
        k.borrow_mut().write_blob(Blob::Calibration, 0, i * record.len(), &record).unwrap();
    }
    k.borrow_mut().write_blob(Blob::Keymap, 0, 32, &keycode::system::WIN_LOCK.to_le_bytes()).unwrap();
    let mut run = |k: &Shared, down: bool, ms: u32| {
        let mut raw = [30000; KEYS];
        raw[16] = if down { 60000 } else { 30000 };
        for _ in 0..ms * 8 {
            k.borrow_mut().frame(&raw, |_| {});
        }
        work(&mut chip, k)
    };
    // Unsaved work from the page is nobody else's to save.
    run(&k, true, 10);
    assert!(k.borrow().settings().win_lock);
    assert!(!run(&k, false, 4000));
    assert!(k.borrow().dirty());

    k.borrow_mut().save().unwrap_err();
    assert!(run(&k, false, 1));
    run(&k, true, 10);
    assert!(!run(&k, false, 2000), "waits for more");
    assert!(run(&k, false, 1100));
    assert!(!k.borrow().dirty() && !k.borrow().settings().win_lock);
}

fn image(len: usize, seed: u8) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31) ^ (i >> 8) as u8 ^ seed).collect()
}

fn header(image: &[u8]) -> ImageHeader {
    ImageHeader { board: Name::new("HEH87"), version: [2, 0, 0], len: image.len() as u32, crc: crc32(image) }
}

fn send(k: &Shared, chip: &mut Chip, image: &[u8]) -> Result<(), Status> {
    k.borrow_mut().update_begin(header(image))?;
    for (i, chunk) in image.chunks(CHUNK).enumerate() {
        let mut tries = 0;
        loop {
            let result = k.borrow_mut().update_write((i * CHUNK) as u32, chunk);
            let Err(why) = result else { break };
            tries += 1;
            if why != Status::Busy || tries > 3 {
                return Err(why);
            }
            work(chip, k);
        }
    }
    for _ in 0..10_000 {
        let result = k.borrow_mut().update_finish();
        if result != Err(Status::Busy) {
            return result;
        }
        work(chip, k);
    }
    panic!("never finishes");
}

fn internal(firmware: &[u8]) -> Internal {
    let mut bytes = vec![0xFF; IMAGE_ROOM as usize];
    bytes[..firmware.len()].copy_from_slice(firmware);
    Internal { bytes, power: Power(None) }
}

#[test]
fn an_update_from_the_page_to_the_program_memory() {
    let mut chip = Chip::new();
    let k = booted(&mut chip);
    edit(&k, 7);
    save(&k, &mut chip).unwrap();
    let (old, new) = (image(200_000, 1), image(150_001, 2));
    let mut program = internal(&old);
    prepare(&mut chip, &mut program).unwrap();
    assert!(program.bytes == internal(&old).bytes, "nothing waiting, nothing changed");

    send(&k, &mut chip, &new).unwrap();
    prepare(&mut chip, &mut program).unwrap();
    assert!(program.bytes == internal(&new).bytes);
    confirm(&mut chip).unwrap();
    let before = chip.operations;
    (0..20).for_each(|_| prepare(&mut chip, &mut program).unwrap());
    confirm(&mut chip).unwrap();
    assert_eq!(chip.operations, before, "settled");
    assert_eq!(booted(&mut chip).borrow().settings().top_deadzone_um, 7, "settings stay");

    // And once more, to be sure that the space can be used again.
    send(&k, &mut chip, &old).unwrap();
    prepare(&mut chip, &mut program).unwrap();
    assert!(program.bytes == internal(&old).bytes);
}

#[test]
fn firmware_that_never_works_is_taken_back() {
    let mut chip = Chip::new();
    let k = booted(&mut chip);
    let (old, new) = (image(90_000, 1), image(100_000, 2));
    let mut program = internal(&old);
    send(&k, &mut chip, &new).unwrap();
    for boot in 0..5 {
        prepare(&mut chip, &mut program).unwrap();
        assert!(program.bytes == internal(&new).bytes, "boot {boot}");
    }
    prepare(&mut chip, &mut program).unwrap();
    assert!(program.bytes == internal(&old).bytes);
    prepare(&mut chip, &mut program).unwrap();
    assert!(program.bytes == internal(&old).bytes, "and it stays that way");
}

#[test]
fn damaged_images_are_refused() {
    let mut chip = Chip::new();
    let k = booted(&mut chip);
    let new = image(30_000, 2);
    let old = internal(&image(30_000, 1));
    let mut wrong = header(&new);
    wrong.board = Name::new("HEH88");
    assert_eq!(k.borrow_mut().update_begin(wrong), Err(Status::Invalid));
    let mut large = header(&new);
    large.len = IMAGE_ROOM + 1;
    assert_eq!(k.borrow_mut().update_begin(large), Err(Status::OutOfRange));

    send(&k, &mut chip, &new).unwrap();
    // A bit flips while it waits.
    chip.bytes[0x2_1000 + 12_345] ^= 4;
    let mut program = old.clone();
    prepare(&mut chip, &mut program).unwrap();
    assert!(program.bytes == old.bytes);

    // A chip that stops working is noticed at once.
    let mut broken = chip.clone();
    broken.power = Power(Some(20));
    assert_eq!(send(&k, &mut broken, &new), Err(Status::FlashError));
}

/// Pull the plug during any step, then start again until it stays on.
#[test]
fn a_power_cut_during_installation_never_ends_without_firmware() {
    let mut chip = Chip::new();
    let k = booted(&mut chip);
    let (old, new) = (image(2_000, 1), image(3_000, 2));
    send(&k, &mut chip, &new).unwrap();
    let old = internal(&old);
    let new = internal(&new);
    let count = |chip: &Chip| {
        let mut probe = chip.clone();
        probe.operations = 0;
        prepare(&mut probe, &mut old.clone()).unwrap();
        probe.operations
    };
    let total = count(&chip);
    assert!(total > 100, "{total}");
    for n in 1..=total {
        let (mut chip, mut program) = (chip.clone(), old.clone());
        chip.power = Power(Some(n));
        let _ = prepare(&mut chip, &mut program);
        chip.power = Power(None);
        prepare(&mut chip, &mut program).unwrap();
        assert!(program.bytes == new.bytes, "flash chip, {n} operations");
    }
    for n in 1..=14 {
        let (mut chip, mut program) = (chip.clone(), old.clone());
        program.power = Power(Some(n));
        let _ = prepare(&mut chip, &mut program);
        program.power = Power(None);
        prepare(&mut chip, &mut program).unwrap();
        assert!(program.bytes == new.bytes, "program memory, {n} operations");
    }
    // The way back is just as safe.
    let mut chip = chip.clone();
    let mut program = old.clone();
    (0..5).for_each(|_| prepare(&mut chip, &mut program).unwrap());
    for n in 1..=20 {
        let (mut chip, mut program) = (chip.clone(), program.clone());
        program.power = Power(Some(n));
        let _ = prepare(&mut chip, &mut program);
        program.power = Power(None);
        prepare(&mut chip, &mut program).unwrap();
        assert!(program.bytes == old.bytes, "restoring, {n} operations");
    }
}

#[test]
fn a_board_without_firmware_gets_some() {
    let mut chip = Chip::new();
    let mut program = internal(&[]);
    prepare(&mut chip, &mut program).unwrap();
    let recovery = RefCell::new(Recovery::new("HEH87", "HEH", Mcu::Stm32F7, [1, 0, 0], IMAGE_ROOM));
    let new = image(150_001, 2);
    assert_eq!(
        recovery.borrow_mut().update_begin(ImageHeader { board: Name::new("HEH88"), ..header(&new) }),
        Err(Status::Invalid)
    );
    recovery.borrow_mut().update_begin(header(&new)).unwrap();
    for (i, chunk) in new.chunks(CHUNK).enumerate() {
        while recovery.borrow_mut().update_write((i * CHUNK) as u32, chunk) == Err(Status::Busy) {
            assert!(recovery::work(&mut chip, &recovery));
        }
    }
    while recovery.borrow_mut().update_finish() == Err(Status::Busy) {
        assert!(recovery::work(&mut chip, &recovery));
    }
    assert_eq!(recovery.borrow_mut().update_finish(), Ok(()));
    prepare(&mut chip, &mut program).unwrap();
    assert!(program.bytes == internal(&new).bytes);

    // It never comes up: the board is empty again, and asks for another one.
    (0..5).for_each(|_| prepare(&mut chip, &mut program).unwrap());
    assert!(program.bytes == internal(&[]).bytes);
}

#[test]
fn recovery_answers_everything_without_a_keyboard() {
    let mut recovery = Recovery::new("HEH87", "HEH", Mcu::Stm32F7, [1, 0, 0], IMAGE_ROOM);
    assert!(recovery.capabilities().features.has(Features::RECOVERY));
    for command in 0..=255 {
        for payload in [&[][..], &[0; 55], &[255; 55], &CONFIRM] {
            let request = Packet::new(command, 1, 0, payload);
            let reply = handle(&mut recovery, &request.0);
            assert!(reply.action != Action::Install && reply.action != Action::Bootloader, "{command:#x}");
        }
    }
}
