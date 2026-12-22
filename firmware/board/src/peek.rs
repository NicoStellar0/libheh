//! One look at all sensors, step by step. The boot loader needs no more, and the
//! firmware brings its own scan.

use crate::pac::{adc, adccommon, ADC1, ADC123_COMMON, GPIOA, GPIOB, GPIOC, GPIOE, RCC};
use crate::{pins, wiring};
use cortex_m::asm::delay;
use heh_keyboard::heh87::{DIRECT, KEYS, SENSORS};

/// Channel of ADC1 for every multiplexer, and for the key without one.
const CHANNELS: [u8; 13] = [4, 5, 6, 7, 8, 9, 14, 15, 10, 11, 12, 13, 3];
/// Conversions in a row. Together they take about 40 us, so that a spike does
/// not count.
const REPEATS: u32 = 8;

fn convert(channel: u8) -> u16 {
    ADC1.sqr3().write(|w| w.set_sq(0, channel));
    ADC1.sr().write(|_| {});
    ADC1.cr2().modify(|w| w.set_swstart(true));
    while !ADC1.sr().read().eoc() {}
    ADC1.dr().read().0 as u16
}

/// Every key, left-aligned to 16 bits. Leaves the ADC as after a reset.
pub fn keys(core_hz: u32) -> [u16; KEYS] {
    let us = core_hz / 1_000_000;
    RCC.ahb1enr().modify(|w| {
        w.set_gpioaen(true);
        w.set_gpioben(true);
        w.set_gpiocen(true);
        w.set_gpioeen(true);
    });
    RCC.apb2enr().modify(|w| w.set_adc1en(true));
    let _ = RCC.apb2enr().read();
    pins::analog(GPIOA, &[3, 4, 5, 6, 7]);
    pins::analog(GPIOB, &[0, 1]);
    pins::analog(GPIOC, &[0, 1, 2, 3, 4, 5]);
    (7..=10).for_each(|n| pins::output(GPIOE, n));
    pins::set(GPIOE, 10, true);

    ADC123_COMMON.ccr().write(|w| w.set_adcpre(adccommon::vals::Adcpre::DIV4));
    ADC1.smpr1().write(|w| (0..9).for_each(|n| w.set_smp(n, adc::vals::SampleTime::CYCLES56)));
    ADC1.smpr2().write(|w| (0..10).for_each(|n| w.set_smp(n, adc::vals::SampleTime::CYCLES56)));
    ADC1.sqr1().write(|w| w.set_l(0));
    ADC1.cr2().write(|w| w.set_adon(true));
    delay(10 * us);

    let mut out = [0; KEYS];
    for (address, pins) in wiring::ADDRESSES.iter().enumerate() {
        GPIOE.bsrr().write_value(crate::pac::gpio::regs::Bsrr(*pins));
        delay(10 * us);
        for (key, (mux, input)) in out.iter_mut().zip(SENSORS) {
            if input as usize == address && (mux != DIRECT || address == 0) {
                let sum: u32 = (0..REPEATS).map(|_| convert(CHANNELS[mux as usize]) as u32).sum();
                *key = (sum * 16 / REPEATS) as u16;
            }
        }
    }
    RCC.apb2rstr().modify(|w| w.set_adcrst(true));
    RCC.apb2rstr().modify(|w| w.set_adcrst(false));
    out
}
