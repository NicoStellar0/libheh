use crate::pac::gpio::{vals, Gpio};

pub fn analog(port: Gpio, pins: &[usize]) {
    for n in pins {
        port.moder().modify(|w| w.set_moder(*n, vals::Moder::ANALOG));
    }
}

/// Starts low.
pub fn output(port: Gpio, n: usize) {
    set(port, n, false);
    port.moder().modify(|w| w.set_moder(n, vals::Moder::OUTPUT));
}

pub fn set(port: Gpio, n: usize, high: bool) {
    port.bsrr().write(|w| if high { w.set_bs(n, true) } else { w.set_br(n, true) });
}

pub fn alternate(port: Gpio, n: usize, function: u8, speed: vals::Ospeedr) {
    port.afr(n / 8).modify(|w| w.set_afr(n % 8, function));
    port.ospeedr().modify(|w| w.set_ospeedr(n, speed));
    port.moder().modify(|w| w.set_moder(n, vals::Moder::ALTERNATE));
}
