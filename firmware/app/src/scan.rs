//! 8000 complete scans per second, without the processor.
//!
//! ```text
//! TIM8, 64 kHz -> DMA writes the next multiplexer address to port E
//!              -> all three ADCs convert 14 channels -> DMA -> memory
//! 8 steps      -> one interrupt, with one sample set for every key
//! ```

use crate::keyboard::Lock;
use crate::usb;
use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{AtomicU16, AtomicU32, Ordering::Relaxed};
use cortex_m::asm;
use cortex_m::peripheral::DWT;
use heh87_board::clock::CORE_HZ;
use heh87_board::pac::{adc, adccommon, dma, gpio::vals::Ospeedr, timer::vals as tim};
use heh87_board::pac::{interrupt, ADC1, ADC123_COMMON, ADC2, ADC3, DMA2, GPIOA, GPIOB, GPIOC, GPIOE, RCC, TIM8};
use heh87_board::{pins, wiring};
use heh87_usb::time;
use heh_keyboard::heh87::KEYS;
use heh_keyboard::storage::Shared;
use wiring::{Frame, ADDRESSES, CHANNELS, RANKS, SAMPLES, STEPS};

pub const FRAMES_PER_MS: u32 = 8;
/// A scan that takes longer than this is followed by a pause. With something
/// lying on all the keys, everything else still gets its turn.
const LONG: u32 = CORE_HZ / 1000 / FRAMES_PER_MS * 4 / 5;
const STEP_HZ: u32 = FRAMES_PER_MS * 1000 * STEPS as u32;
const ADCS: [adc::Adc; 3] = [ADC1, ADC2, ADC3];
/// Stream and channel of DMA2 for each ADC, and for the address.
const STREAMS: [(usize, u8); 3] = [(4, 0), (2, 1), (0, 2)];
const ADDRESS_STREAM: (usize, u8) = (1, 7);
/// EXTSEL for the trigger output of TIM8.
const TIM8_TRGO: u8 = 7;

/// For every ADC two halves: the DMA fills one while the other is read.
#[link_section = ".dtcm.scan"]
static mut SAMPLED: [[[u16; SAMPLES]; 2]; 3] = [[[0; SAMPLES]; 2]; 3];
#[link_section = ".dtcm.scan"]
static mut TABLE: [u32; STEPS] = [0; STEPS];

/// Both thermistors. 0 means hot, so nothing lights up before the first scan.
pub static THERMISTORS: [AtomicU16; 2] = [const { AtomicU16::new(0) }; 2];

/// For bring-up, to be read with a debugger.
#[no_mangle]
pub static SCAN_CYCLES: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
pub static SCAN_CYCLES_MAX: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
pub static SCAN_RESTARTS: AtomicU32 = AtomicU32::new(0);
/// Scans left out because the one before took too long.
#[no_mangle]
pub static SCANS_SKIPPED: AtomicU32 = AtomicU32::new(0);
/// Counts up as long as keys are scanned. The watchdog depends on it.
#[no_mangle]
pub static SCANS: AtomicU32 = AtomicU32::new(0);

pub fn start() {
    RCC.ahb1enr().modify(|w| {
        w.set_gpioaen(true);
        w.set_gpioben(true);
        w.set_gpiocen(true);
        w.set_gpioeen(true);
        w.set_dma2en(true);
    });
    RCC.apb2enr().modify(|w| {
        w.set_adc1en(true);
        w.set_adc2en(true);
        w.set_adc3en(true);
        w.set_tim8en(true);
    });
    let _ = RCC.apb2enr().read();

    pins::analog(GPIOA, &[0, 1, 3, 4, 5, 6, 7]);
    pins::analog(GPIOB, &[0, 1]);
    pins::analog(GPIOC, &[0, 1, 2, 3, 4, 5]);
    for n in 7..=10 {
        GPIOE.ospeedr().modify(|w| w.set_ospeedr(n, Ospeedr::MEDIUM_SPEED));
        pins::output(GPIOE, n);
    }
    pins::set(GPIOE, 10, true);

    // 108 / 4 = 27 MHz. A conversion takes 15 + 12 cycles, 14 of them 14 us of
    // the 15.6 us that a step lasts.
    ADC123_COMMON.ccr().write(|w| w.set_adcpre(adccommon::vals::Adcpre::DIV4));
    for (adc, channels) in ADCS.into_iter().zip(&CHANNELS) {
        adc.cr1().write(|w| w.set_scan(true));
        adc.smpr1().write(|w| (0..9).for_each(|n| w.set_smp(n, adc::vals::SampleTime::CYCLES15)));
        adc.smpr2().write(|w| (0..10).for_each(|n| w.set_smp(n, adc::vals::SampleTime::CYCLES15)));
        adc.sqr3().write(|w| (0..6).for_each(|n| w.set_sq(n, channels[n])));
        adc.sqr2().write(|w| (0..6).for_each(|n| w.set_sq(n, channels[6 + n])));
        adc.sqr1().write(|w| {
            (0..RANKS - 12).for_each(|n| w.set_sq(n, channels[12 + n]));
            w.set_l(RANKS as u8 - 1);
        });
    }

    // SAFETY: the DMA is not running yet, and nobody else uses the table.
    unsafe { addr_of_mut!(TABLE).write_volatile(ADDRESSES) };
    // Without an update event, which would count as a step.
    TIM8.cr1().write(|w| w.set_urs(tim::Urs::COUNTER_ONLY));
    TIM8.cr2().write(|w| w.set_mms(tim::Mms::UPDATE));
    TIM8.arr().write(|w| w.set_arr((CORE_HZ / STEP_HZ - 1) as u16));
    run();
}

/// Start with the first address, now or after something went wrong.
fn run() {
    TIM8.cr1().modify(|w| w.set_cen(false));
    TIM8.dier().modify(|w| w.set_ude(false));
    for adc in ADCS {
        adc.cr2().write(|_| {});
    }
    let mode = |(stream, channel): (usize, u8), from: u32, to: u32, count: u16, cr: dma::regs::Cr| {
        let st = DMA2.st(stream);
        st.cr().modify(|w| w.set_en(false));
        while st.cr().read().en() {}
        DMA2.ifcr(stream / 4).write(|w| {
            w.set_feif(stream % 4, true);
            w.set_dmeif(stream % 4, true);
            w.set_teif(stream % 4, true);
            w.set_htif(stream % 4, true);
            w.set_tcif(stream % 4, true);
        });
        st.par().write_value(to);
        st.m0ar().write_value(from);
        st.ndtr().write(|w| w.set_ndt(count));
        let mut cr = cr;
        cr.set_chsel(channel);
        cr.set_minc(true);
        cr.set_circ(true);
        st.cr().write_value(cr);
        cr.set_en(true);
        asm::dsb();
        st.cr().write_value(cr);
    };

    let mut address = dma::regs::Cr(0);
    address.set_dir(dma::vals::Dir::MEMORY_TO_PERIPHERAL);
    address.set_psize(dma::vals::Size::BITS32);
    address.set_msize(dma::vals::Size::BITS32);
    address.set_pl(dma::vals::Pl::VERY_HIGH);
    mode(ADDRESS_STREAM, addr_of!(TABLE) as u32, GPIOE.bsrr().as_ptr() as u32, STEPS as u16, address);

    for (n, adc) in ADCS.into_iter().enumerate() {
        let mut samples = dma::regs::Cr(0);
        samples.set_psize(dma::vals::Size::BITS16);
        samples.set_msize(dma::vals::Size::BITS16);
        samples.set_pl(dma::vals::Pl::HIGH);
        // They all finish together, so one of them is enough to know.
        samples.set_htie(n == 0);
        samples.set_tcie(n == 0);
        // SAFETY: only an address, inside the array.
        let to = unsafe { addr_of!(SAMPLED[n]) } as u32;
        mode(STREAMS[n], to, adc.dr().as_ptr() as u32, 2 * SAMPLES as u16, samples);
        adc.sr().write(|_| {});
        adc.cr2().write(|w| {
            w.set_adon(true);
            w.set_dma(true);
            w.set_dds(adc::vals::Dds::CONTINUOUS);
        });
    }
    // The ADCs need 3 us to wake up.
    asm::delay(5 * (CORE_HZ / 1_000_000));
    for adc in ADCS {
        adc.cr2().modify(|w| {
            w.set_extsel(TIM8_TRGO);
            w.set_exten(adc::vals::Exten::RISING_EDGE);
        });
    }
    TIM8.cnt().write(|w| w.set_cnt(0));
    TIM8.dier().modify(|w| w.set_ude(true));
    TIM8.cr1().modify(|w| w.set_cen(true));
}

/// Which half is complete: the one that the DMA is not filling.
fn complete(stream: usize) -> usize {
    (DMA2.st(stream).ndtr().read().ndt() as usize > SAMPLES) as usize
}

/// Copies the newest frame, or `None` if the ADCs have got out of step.
fn newest(frame: &mut Frame) -> Option<()> {
    let half = complete(STREAMS[0].0);
    for (n, (stream, _)) in STREAMS.into_iter().enumerate() {
        // The others finish within a fraction of a microsecond.
        let mut patience = 200;
        while complete(stream) != half {
            patience -= 1;
            if patience == 0 {
                return None;
            }
        }
        // SAFETY: the DMA is busy with the other half for another 125 us.
        frame[n] = unsafe { addr_of!(SAMPLED[n][half]).read_volatile() };
    }
    let fine = ADCS.iter().all(|a| !a.sr().read().ovr()) && complete(STREAMS[0].0) == half;
    fine.then_some(())
}

#[interrupt]
fn DMA2_STREAM4() {
    let began = DWT::cycle_count();
    DMA2.ifcr(1).write(|w| {
        w.set_htif(0, true);
        w.set_tcif(0, true);
    });
    time::tick();
    if SCAN_CYCLES.load(Relaxed) > LONG {
        SCAN_CYCLES.store(0, Relaxed);
        SCANS_SKIPPED.store(SCANS_SKIPPED.load(Relaxed).wrapping_add(1), Relaxed);
        return;
    }
    let mut frame = [[0; SAMPLES]; 3];
    if newest(&mut frame).is_none() {
        SCAN_RESTARTS.store(SCAN_RESTARTS.load(Relaxed) + 1, Relaxed);
        run();
        return;
    }
    let mut keys = [0; KEYS];
    wiring::keys(&frame, &mut keys);
    for (to, value) in THERMISTORS.iter().zip(wiring::thermistors(&frame)) {
        to.store(value, Relaxed);
    }
    let due = Lock.with(|k| {
        k.frame(&keys, |_| {});
        usb::Due { keys: k.report_due(), mouse: k.mouse_due(), pad: k.pad_due() }
    });
    usb::report(due);
    SCANS.store(SCANS.load(Relaxed).wrapping_add(1), Relaxed);
    let took = DWT::cycle_count().wrapping_sub(began);
    SCAN_CYCLES.store(took, Relaxed);
    SCAN_CYCLES_MAX.store(SCAN_CYCLES_MAX.load(Relaxed).max(took), Relaxed);
}
