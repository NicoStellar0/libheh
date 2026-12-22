use futures::executor::block_on;
use heh_flash::sim::{FakeProbe, Kind};
use heh_flash::*;
use std::cell::RefCell;

const KINDS: [Kind; 6] =
    [Kind::Dap(64), Kind::Dap(512), Kind::Dap(1024), Kind::StLink(2, 26), Kind::StLink(2, 37), Kind::StLink(3, 3)];

async fn flash(probe: &RefCell<FakeProbe>, parts: &[Part], steps: &mut Vec<(Step, f64)>) -> Result<()> {
    async fn with<P: Probe>(probe: P, parts: &[Part], steps: &mut Vec<(Step, f64)>) -> Result<()> {
        let mut chip = Stm32f7::open(probe).await?;
        let result = chip.write(parts, |s, f| steps.push((s, f))).await;
        chip.close().await;
        result
    }
    let kind = probe.borrow().kind;
    if let Kind::StLink(..) = kind {
        return with(StLink::open(probe).await?, parts, steps).await;
    }
    with(Dap::open(probe).await?, parts, steps).await
}

fn parts() -> [Part; 2] {
    let noise =
        |n: usize, seed: u32| (0..n as u32).map(|i| ((i + seed).wrapping_mul(2_654_435_761) >> 23) as u8).collect();
    // The second one ends within a word, and reaches into another sector.
    [Part { at: FLASH, data: noise(20_000, 1) }, Part { at: FLASH + 0x1_0000, data: noise(150_001, 9) }]
}

#[test]
fn both_parts_arrive_through_every_probe() {
    for kind in KINDS {
        let probe = RefCell::new(FakeProbe::new(kind));
        // Something was there before, also in sectors that are not used.
        probe.borrow_mut().chip.flash.fill(0x5A);
        let parts = parts();
        let mut steps = Vec::new();
        assert_eq!(block_on(flash(&probe, &parts, &mut steps)), Ok(()), "{kind:?}");
        let chip = &probe.borrow().chip;
        for p in &parts {
            let from = (p.at - FLASH) as usize;
            assert!(chip.flash[from..].starts_with(&p.data), "{kind:?}");
        }
        assert_eq!(chip.flash[0x1_0000 + 150_001], 0xFF);
        assert!(chip.flash[0x6_0000..].iter().all(|b| *b == 0x5A), "the last sector was not asked for");
        assert_eq!(chip.starts, 1, "it runs afterwards");
        assert!(!chip.halted);
        assert!(steps.windows(2).all(|w| w[0].0 != w[1].0 || w[0].1 <= w[1].1), "backwards");
        assert_eq!(steps.last(), Some(&(Step::Check, 1.0)));
    }
}

#[test]
fn a_loose_wire_is_told_apart_from_a_missing_chip() {
    for kind in KINDS {
        let probe = RefCell::new(FakeProbe::new(kind));
        probe.borrow_mut().connected = false;
        let error = block_on(flash(&probe, &parts(), &mut vec![])).unwrap_err();
        assert!(matches!(error, Error::NoChip(_)), "{kind:?}: {error:?}");

        let mut last = None;
        for after in [1, 3, 10, 100, 1000, 20_000, 60_000] {
            let probe = RefCell::new(FakeProbe::new(kind));
            probe.borrow_mut().falls_off = Some(after);
            let error = block_on(flash(&probe, &parts(), &mut vec![])).unwrap_err();
            assert!(matches!(error, Error::Lost | Error::NoChip(_)), "{kind:?} after {after}: {error:?}");
            last = Some(error);
        }
        assert_eq!(last, Some(Error::Lost));
    }
}

#[test]
fn what_does_not_belong_here_is_left_alone() {
    for kind in KINDS {
        let refused = |change: fn(&mut FakeProbe), parts: &[Part]| {
            let probe = RefCell::new(FakeProbe::new(kind));
            probe.borrow_mut().chip.flash.fill(0x5A);
            change(&mut probe.borrow_mut());
            let error = block_on(flash(&probe, parts, &mut vec![])).unwrap_err();
            assert!(probe.borrow().chip.flash.iter().all(|b| *b == 0x5A), "{error:?} came too late");
            assert!(!probe.borrow().chip.halted, "{error:?} leaves it halted");
            error
        };
        assert_eq!(refused(|p| p.chip.id = 0x2003_6411, &parts()), Error::OtherChip(0x411));
        assert_eq!(refused(|p| p.chip.options = 0xFFFF_55FD, &parts()), Error::Locked);
        assert_eq!(refused(|p| p.chip.options = 0xFFFE_AAFD, &parts()), Error::Locked);
        let part = |at, n| Part { at: FLASH + at, data: vec![1; n] };
        assert_eq!(refused(|_| (), &[part(0x1_0000, 448 * 1024 + 1)]), Error::TooLarge);
        assert_eq!(refused(|_| (), &[part(0x100, 10)]), Error::TooLarge);
        assert_eq!(refused(|_| (), &[part(0, 64 * 1024 + 1), part(0x1_0000, 10)]), Error::TooLarge);
    }
}

#[test]
fn a_bad_cell_is_found() {
    let probe = RefCell::new(FakeProbe::new(Kind::Dap(64)));
    probe.borrow_mut().chip.stuck = Some(FLASH + 0x1_2344);
    assert_eq!(block_on(flash(&probe, &parts(), &mut vec![])), Err(Error::Verify(FLASH + 0x1_2344)));
}

#[test]
fn an_old_stlink_is_not_trusted() {
    let probe = RefCell::new(FakeProbe::new(Kind::StLink(2, 17)));
    assert_eq!(block_on(flash(&probe, &parts(), &mut vec![])), Err(Error::OldStLink(17)));
}

#[test]
fn old_answers_are_skipped() {
    let probe = RefCell::new(FakeProbe::new(Kind::Dap(64)));
    probe.borrow_mut().replies = vec![vec![6, 14, 0, 1], vec![5, 1, 1]];
    assert_eq!(block_on(flash(&probe, &parts(), &mut vec![])), Ok(()));
}
