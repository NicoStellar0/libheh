use futures::executor::block_on;
use heh_client::*;
use heh_keyboard::storage::{self, Fault, Flash};
use heh_protocol::*;
use heh_sim::{heh87, VirtualBoard};
use std::cell::{Cell, RefCell};

/// Loopback that can lose or corrupt packets in both directions.
struct Loop {
    board: RefCell<VirtualBoard>,
    count: Cell<u32>,
    fail_every: u32,
}

impl Transport for Loop {
    async fn transact(&self, request: &Packet) -> Result<Packet, Error> {
        let n = self.count.get() + 1;
        self.count.set(n);
        let mut bytes = request.0;
        let failing = self.fail_every != 0 && n % self.fail_every == 0;
        if failing && n % 2 == 0 {
            bytes[9] ^= 0x10;
        }
        let reply = handle(&mut *self.board.borrow_mut(), &bytes).packet;
        if failing && n % 2 == 1 {
            return Err(Error::Timeout); // reply lost after it took effect
        }
        Ok(reply)
    }

    async fn pause(&self) {}
}

fn client(fail_every: u32) -> Client<Loop> {
    Client::new(Loop { board: VirtualBoard::new().into(), count: 0.into(), fail_every })
}

#[test]
fn loads_a_whole_board_even_over_a_bad_cable() {
    for fail_every in [0, 3] {
        let c = client(fail_every);
        block_on(async {
            c.hello().await.unwrap();
            let caps = c.capabilities().await.unwrap();
            let board = c.board(&caps).await.unwrap();
            assert_eq!((board.name.as_str(), board.shapes.len(), board.underglow.len()), ("HEH87", 98, 20));
            assert_eq!(board.groups[5].choices, ["7u", "3u, 1u, 3u"]);
            assert_eq!(board.visible(&[0; 8]).count(), 86);
            let p = c.profile(&caps, 0).await.unwrap();
            assert_eq!((p.keymap.len(), p.keymap[0].len(), p.keymap[0][16]), (4, 97, 4));
            assert_eq!(c.analog(caps.keys).await.unwrap().len(), 97);
        });
    }
}

#[test]
fn edits_survive_errors_and_can_be_saved_or_reverted() {
    let c = client(3);
    block_on(async {
        let caps = c.capabilities().await.unwrap();
        let mut p = c.profile(&caps, 1).await.unwrap();
        for k in [3usize, 4, 5, 90] {
            p.actuation[k].point_um = 800 + k as u16;
        }
        assert!(!c.dirty());
        c.set_actuation(1, &p.actuation, &[3, 4, 5, 90]).await.unwrap();
        assert!(c.dirty());
        c.set_keycode(1, 2, 96, 0x1234).await.unwrap();
        p.keymap[2][96] = 0x1234;
        assert_eq!(c.profile(&caps, 1).await.unwrap(), p);
        c.revert().await.unwrap();
        assert!(!c.dirty());
        assert_ne!(c.profile(&caps, 1).await.unwrap(), p);
        c.write_profile(1, &p).await.unwrap();
        c.save().await.unwrap();
        c.revert().await.unwrap();
        assert_eq!(c.profile(&caps, 1).await.unwrap(), p);
    });
}

#[test]
fn curves_effects_and_refusals() {
    let c = client(0);
    block_on(async {
        let curve = heh_sim::SIM_MAGNET.curve(7, 3500);
        c.set_curve(2, &curve).await.unwrap();
        assert_eq!(c.curve(2).await.unwrap(), curve);

        let code = heh_fx::compile(heh_fx::COMMUNITY[0].source).unwrap();
        c.upload_fx(1, &code).await.unwrap();
        assert_eq!(c.fx(1, 512).await.unwrap(), code);
        let refused = c.upload_fx(1, &[255, 1, 2]).await;
        assert_eq!(refused, Err(Error::Refused(Command::FxCommit, Status::Invalid)));
        assert_eq!(c.fx(1, 512).await.unwrap(), code, "a bad upload must not replace the old one");

        assert!(matches!(c.set_layout(5, 9).await, Err(Error::Refused(..))));
    });
}

#[test]
fn renderer_reacts_to_presses_and_respects_the_budget() {
    let c = client(0);
    let board = block_on(async { c.board(&c.capabilities().await.unwrap()).await.unwrap() });
    let mut keys = vec![Analog::default(); 97];
    let mut presses = Presses::default();
    let mut r = Renderer::default();
    let effect = heh_fx::BUILTIN.iter().position(|e| e.name == "Reactive").unwrap() as u8;
    let light = Lighting { effect, brightness: 255, ..Default::default() };
    let mut draw = |keys: &[Analog], light: &Lighting, budget| {
        presses.update(0.016, keys, |k| board.position(&[0; 8], k));
        r.render(0.016, Zone::PerKey, light, &[], &board, &[0; 8], keys, &|_| 4000, &presses, budget)
    };
    assert!(draw(&keys, &light, 5000).iter().flatten().all(|v| *v == 0));
    keys[16] = Analog { raw: 0, travel_um: 4000, pressed: true };
    let lit: Vec<usize> =
        draw(&keys, &light, 5000).iter().enumerate().filter(|(_, c)| **c != [0; 3]).map(|(i, _)| i).collect();
    assert_eq!(lit, [16]);
    let white = Lighting { effect: 0, brightness: 255, c1: Hsv { h: 0, s: 0, v: 255 }, ..Default::default() };
    let frame = draw(&keys, &white, 400);
    assert!(heh_fx::current_ma(frame.as_flattened(), 12) <= 400);
}

#[test]
fn paint_and_names() {
    let c = client(3);
    block_on(async {
        let caps = c.capabilities().await.unwrap();
        let mut table = c.paint(Zone::PerKey, caps.per_key_leds).await.unwrap();
        for led in [0usize, 1, 2, 96] {
            table[led] = [led as u8, 20, 30];
        }
        c.set_paint(Zone::PerKey, &table, &[0, 1, 2, 96]).await.unwrap();
        assert_eq!(c.paint(Zone::PerKey, caps.per_key_leds).await.unwrap(), table);
        let light = Lighting { on: true, effect: PAINTED, brightness: 255, ..Default::default() };
        c.set_lighting(Zone::PerKey, &light).await.unwrap();

        let board = c.board(&caps).await.unwrap();
        let draw = |light: &Lighting| {
            let flat = table.as_flattened();
            let full = |_: usize| 4000;
            let presses = Presses::default();
            Renderer::default().render(0.01, Zone::PerKey, light, flat, &board, &[0; 8], &[], &full, &presses, u32::MAX)
        };
        assert_eq!(draw(&light)[1], [1, 20, 30]);
        assert_eq!(draw(&Lighting { on: false, ..light })[1], [0; 3]);

        c.set_name(2, Name::new("Games")).await.unwrap();
        let names = c.names(&caps).await.unwrap();
        assert_eq!(names.iter().map(Name::as_str).collect::<Vec<_>>(), ["", "", "Games", ""]);
    });
}

#[test]
fn firmware_is_installed_over_a_bad_cable() {
    let image: Vec<u8> = (0..5000u32).map(|i| (i * 7) as u8).collect();
    let crc = heh_protocol::update::crc32(&image);
    let header = ImageHeader { board: Name::new("HEH87"), version: [0, 9, 0], len: 5000, crc };
    let c = client(3);
    block_on(async {
        let mut seen = Vec::new();
        c.install(&header, &image, |n| seen.push(n)).await.unwrap();
        assert_eq!((seen.is_sorted(), seen.last()), (true, Some(&5000)));
        assert_eq!(c.hello().await.unwrap().firmware, [0, 9, 0]);

        let wrong = ImageHeader { crc: crc ^ 1, version: [1, 0, 0], ..header };
        assert!(c.install(&wrong, &image, |_| ()).await.is_err());
        let other = ImageHeader { board: Name::new("Other"), ..header };
        assert_eq!(c.install(&other, &image, |_| ()).await, Err(Error::Refused(Command::UpdateBegin, Status::Invalid)));
        assert_eq!(c.hello().await.unwrap().firmware, [0, 9, 0]);
    });
}

/// A real keyboard: the flash works in the background, and the page has to wait.
struct Slow {
    keyboard: RefCell<heh_keyboard::Keyboard<{ heh87::KEYS }, { heh87::GLOW }>>,
    flash: RefCell<Vec<u8>>,
    pauses: Cell<u32>,
}

struct Chip<'a>(&'a RefCell<Vec<u8>>);

impl Flash for Chip<'_> {
    fn read(&mut self, at: u32, out: &mut [u8]) -> Result<(), Fault> {
        out.copy_from_slice(&self.0.borrow()[at as usize..][..out.len()]);
        Ok(())
    }
    fn erase(&mut self, at: u32) -> Result<(), Fault> {
        self.0.borrow_mut()[at as usize..][..storage::SECTOR as usize].fill(0xFF);
        Ok(())
    }
    fn program(&mut self, at: u32, data: &[u8]) -> Result<(), Fault> {
        self.0.borrow_mut()[at as usize..].iter_mut().zip(data).for_each(|(old, new)| *old &= new);
        Ok(())
    }
}

impl Transport for Slow {
    async fn transact(&self, request: &Packet) -> Result<Packet, Error> {
        Ok(handle(&mut *self.keyboard.borrow_mut(), &request.0).packet)
    }
    async fn pause(&self) {
        self.pauses.set(self.pauses.get() + 1);
        // One piece of work per pause, as if the chip were slow.
        storage::work(&mut Chip(&self.flash), &self.keyboard);
    }
}

#[test]
fn the_page_waits_for_the_flash() {
    let board = heh87::board(Mcu::Stm32F7, [1, 0, 0], 8, heh_keyboard::install::IMAGE_ROOM);
    let mut keyboard = heh_keyboard::Keyboard::new(board);
    keyboard.start();
    let c = Client::new(Slow {
        keyboard: keyboard.into(),
        flash: vec![0xFF; storage::USED as usize].into(),
        pauses: 0.into(),
    });
    block_on(async {
        c.set_keycode(0, 0, 16, 5).await.unwrap();
        assert!(c.dirty());
        c.save().await.unwrap();
        assert!(!c.dirty());
        assert_eq!(c.transport().pauses.get(), 1);

        let image: Vec<u8> = (0..20_000u32).map(|i| (i * 7 / 8) as u8).collect();
        let header = ImageHeader {
            board: Name::new("HEH87"),
            version: [2, 0, 0],
            len: image.len() as u32,
            crc: update::crc32(&image),
        };
        c.install(&header, &image, |_| {}).await.unwrap();
        assert!(c.transport().pauses.get() > 20);
        let flash = c.transport().flash.borrow();
        assert_eq!(flash[heh_keyboard::install::IMAGE as usize..][..image.len()], image);
    });
}

/// The preview must not promise anything that the keyboard draws differently.
#[test]
fn keyboard_and_preview_draw_the_same() {
    let board = heh87::board(Mcu::Stm32F7, [1, 0, 0], 1, 1);
    let mut keyboard = heh_keyboard::Keyboard::new(board);
    let rest = Calibration { rest: 30000, bottom: 60000, noise_x10: 50, curve: 0, rest_ok: true, bottom_ok: true };
    let mut record = [0; Calibration::SIZE];
    rest.write(&mut Writer::new(&mut record));
    for k in 0..heh87::KEYS {
        keyboard.write_blob(Blob::Calibration, 0, k * record.len(), &record).unwrap();
    }
    keyboard.start();
    let c = client(0);
    let shown = block_on(async { c.board(&c.capabilities().await.unwrap()).await.unwrap() });
    let mut raw = [30000; heh87::KEYS];
    for effect in 0..heh_fx::BUILTIN.len() as u8 {
        let light = Lighting { effect, brightness: 255, ..Default::default() };
        keyboard.set_lighting(Zone::PerKey, light).unwrap();
        keyboard.set_lighting(Zone::Underglow, light).unwrap();
        let mut lights = heh_keyboard::Lights::new(board);
        let mut view = heh_keyboard::View::default();
        let (mut presses, mut per_key, mut glow) = (Presses::default(), Renderer::default(), Renderer::default());
        let (mut keys, mut under) = ([[0; 3]; heh87::KEYS], [[0; 3]; heh87::GLOW]);
        for picture in 0..40u16 {
            for k in [16, 40, 71] {
                raw[k] = if (picture + k as u16) % 12 < 5 { 52000 } else { 30000 };
            }
            (0..16).for_each(|_| keyboard.frame(&raw, |_| {}));
            keyboard.look(&mut view);
            lights.draw(0.016, &view, &mut keys, &mut under);
            let state: Vec<_> = (0..heh87::KEYS as u8).map(|k| keyboard.analog(k).unwrap()).collect();
            presses.update(0.016, &state, |k| shown.position(&[0; 8], k));
            let draw = |r: &mut Renderer, zone| {
                r.render(0.016, zone, &light, &[], &shown, &[0; 8], &state, &|_| 4000, &presses, u32::MAX)
            };
            for (want, got) in
                [(draw(&mut per_key, Zone::PerKey), &keys[..]), (draw(&mut glow, Zone::Underglow), &under)]
            {
                for (i, (a, b)) in want.iter().zip(got).enumerate() {
                    // Depth has 256 steps on the keyboard, which can show in reactive effects.
                    let near = a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 3);
                    assert!(near, "effect {effect}, picture {picture}, LED {i}: {a:?} {b:?}");
                }
            }
        }
    }
}
