//! 60 pictures per second on 117 LEDs.

use crate::keyboard::{restart, Lock};
use crate::scan::THERMISTORS;
use core::sync::atomic::Ordering::Relaxed;
use cortex_m::Peripherals;
use embassy_time::{Duration, Ticker, Timer};
use heh87_board::pac::{dma, gpio::vals::Ospeedr, timer::vals as tim, DMA2, GPIOA, GPIOE, RCC, TIM1};
use heh87_board::wave::{Wave, PERIOD, SLOTS};
use heh87_board::{pins, wiring};
use heh_fx::limit_current;
use heh_keyboard::heh87::{GLOW, KEYS};
use heh_keyboard::storage::Shared;
use heh_keyboard::{Board, Lights, View};
use heh_protocol::Action;
use static_cell::{ConstStaticCell, StaticCell};

/// Port E: per-key LEDs and underglow.
pub const SUPPLIES: [usize; 2] = [0, 1];
/// One colour of an SK6812MINI-E at full brightness.
const CHANNEL_MA: u32 = 12;
/// DMA2 stream and channel of the update event of TIM1.
const STREAM: usize = 5;
const CHANNEL: u8 = 6;
/// CCR1 as a register number, where the bursts begin.
const CCR1: u8 = 13;

fn start() {
    RCC.ahb1enr().modify(|w| {
        w.set_gpioaen(true);
        w.set_gpioeen(true);
        w.set_dma2en(true);
    });
    RCC.apb2enr().modify(|w| w.set_tim1en(true));
    let _ = RCC.apb2enr().read();
    SUPPLIES.into_iter().for_each(|n| pins::output(GPIOE, n));

    for n in 0..3 {
        TIM1.ccmr_output(n / 2).modify(|w| {
            w.set_ocm(n % 2, tim::Ocm::PWM_MODE1);
            w.set_ocpe(n % 2, true);
        });
        TIM1.ccer().modify(|w| w.set_cce(n, true));
    }
    TIM1.arr().write(|w| w.set_arr(PERIOD - 1));
    TIM1.bdtr().modify(|w| w.set_moe(true));
    TIM1.cr1().modify(|w| w.set_cen(true));
    for n in 8..=10 {
        pins::alternate(GPIOA, n, 1, Ospeedr::HIGH_SPEED);
    }
}

fn sending() -> bool {
    DMA2.st(STREAM).cr().read().en()
}

fn send(wave: &'static Wave) {
    // SAFETY: only the cache maintenance registers are used.
    let mut core = unsafe { Peripherals::steal() };
    // The DMA reads memory behind the back of the data cache.
    core.SCB.clean_dcache_by_slice(&wave.0);

    TIM1.dier().modify(|w| w.set_ude(false));
    TIM1.dcr().write(|w| {
        w.set_dba(CCR1);
        w.set_dbl(2); // three registers
    });
    DMA2.ifcr(STREAM / 4).write(|w| {
        w.set_feif(STREAM % 4, true);
        w.set_dmeif(STREAM % 4, true);
        w.set_teif(STREAM % 4, true);
        w.set_htif(STREAM % 4, true);
        w.set_tcif(STREAM % 4, true);
    });
    let st = DMA2.st(STREAM);
    st.par().write_value(TIM1.dmar().as_ptr() as u32);
    st.m0ar().write_value(wave.0.as_ptr() as u32);
    st.ndtr().write(|w| w.set_ndt(3 * SLOTS as u16));
    st.cr().write(|w| {
        w.set_chsel(CHANNEL);
        w.set_dir(dma::vals::Dir::MEMORY_TO_PERIPHERAL);
        w.set_minc(true);
        w.set_psize(dma::vals::Size::BITS16);
        w.set_msize(dma::vals::Size::BITS16);
        w.set_pl(dma::vals::Pl::MEDIUM);
    });
    st.cr().modify(|w| w.set_en(true));
    TIM1.dier().modify(|w| w.set_ude(true));
}

#[embassy_executor::task]
pub async fn run(board: Board<KEYS, GLOW>) {
    static WAVE: ConstStaticCell<Wave> = ConstStaticCell::new(Wave::EMPTY);
    static VIEW: StaticCell<View<KEYS, GLOW>> = StaticCell::new();
    static LIGHTS: StaticCell<Lights<KEYS, GLOW>> = StaticCell::new();
    let wave: *mut Wave = WAVE.take();
    let (view, lights) = (VIEW.init_with(View::default), LIGHTS.init_with(|| Lights::new(board)));
    let mut powered = [false; 2];
    start();
    let mut ticker = Ticker::every(Duration::from_hz(60));
    loop {
        ticker.next().await;
        let action = Lock.with(|k| {
            k.look(view);
            k.take_action()
        });
        if action == Action::Reboot {
            restart();
        }

        let mut all = [[0; 3]; KEYS + GLOW];
        let Some((keys, glow)) = all.split_first_chunk_mut::<KEYS>() else { continue };
        let Some(glow) = glow.first_chunk_mut::<GLOW>() else { continue };
        let mut lit = lights.draw(1.0 / 60.0, view, keys, glow);
        let budget = wiring::led_budget_ma([0, 1].map(|n| THERMISTORS[n].load(Relaxed)));
        limit_current(all.as_flattened_mut(), CHANNEL_MA, budget);
        if budget == 0 {
            lit = [false; 2];
        }

        while sending() {
            Timer::after_millis(1).await;
        }
        let rising = [0, 1].map(|zone| lit[zone] && !powered[zone]);
        for zone in [0, 1] {
            pins::set(GPIOE, SUPPLIES[zone], lit[zone]);
        }
        powered = lit;
        if rising.contains(&true) {
            // The supplies come up slowly on purpose.
            Timer::after_millis(5).await;
        }
        let Some((keys, glow)) = all.split_first_chunk::<KEYS>() else { continue };
        let Some(glow) = glow.first_chunk::<GLOW>() else { continue };
        // SAFETY: the DMA has finished with it, and this is the only user.
        unsafe {
            (*wave).draw(keys, glow, powered);
            send(&*wave);
        }
    }
}
