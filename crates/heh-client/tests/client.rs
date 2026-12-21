use futures::executor::block_on;
use heh_client::*;
use heh_protocol::*;
use heh_sim::VirtualBoard;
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
