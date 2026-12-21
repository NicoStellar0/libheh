use crate::pac::{flash::vals::Latency, rcc::vals::*, FLASH, PWR, RCC};

/// Full speed. Timers run at the same rate, the ADCs at a quarter of APB2.
pub const CORE_HZ: u32 = 216_000_000;
pub const APB2_HZ: u32 = 108_000_000;
/// What the boot loader uses. It needs no crystal and no overdrive.
pub const LOADER_HZ: u32 = 108_000_000;

struct Plan {
    source: Pllsrc,
    m: u8,
    n: u16,
    wait: Latency,
    overdrive: bool,
}

/// 216 MHz from the 25 MHz crystal, right after reset.
pub fn full_speed() {
    RCC.cr().modify(|w| w.set_hseon(true));
    while !RCC.cr().read().hserdy() {}
    start(Plan { source: Pllsrc::HSE, m: 25, n: 432, wait: Latency::WS7, overdrive: true });
}

/// 108 MHz from the internal oscillator.
pub fn loader() {
    start(Plan { source: Pllsrc::HSI, m: 8, n: 108, wait: Latency::WS3, overdrive: false });
}

fn start(plan: Plan) {
    RCC.apb1enr().modify(|w| w.set_pwren(true));
    let _ = RCC.apb1enr().read();
    RCC.pllcfgr().modify(|w| {
        w.set_pllsrc(plan.source);
        w.set_pllm(Pllm::from_bits(plan.m));
        w.set_plln(Plln::from_bits(plan.n));
        w.set_pllp(Pllp::DIV2);
        w.set_pllq(Pllq::DIV9);
    });
    RCC.cr().modify(|w| w.set_pllon(true));
    if plan.overdrive {
        PWR.cr1().modify(|w| w.set_oden(true));
        while !PWR.csr1().read().odrdy() {}
        PWR.cr1().modify(|w| w.set_odswen(true));
        while !PWR.csr1().read().odswrdy() {}
    }
    while !RCC.cr().read().pllrdy() {}
    FLASH.acr().modify(|w| w.set_latency(plan.wait));
    while FLASH.acr().read().latency() != plan.wait {}
    RCC.cfgr().modify(|w| {
        w.set_ppre1(Ppre::DIV4);
        w.set_ppre2(Ppre::DIV2);
    });
    RCC.cfgr().modify(|w| w.set_sw(Sw::PLL1_P));
    while RCC.cfgr().read().sws() != Sw::PLL1_P {}
}

/// Back to how the controller wakes up, for whoever runs next.
pub fn reset() {
    RCC.cfgr().modify(|w| w.set_sw(Sw::HSI));
    while RCC.cfgr().read().sws() != Sw::HSI {}
    RCC.cfgr().modify(|w| {
        w.set_ppre1(Ppre::DIV1);
        w.set_ppre2(Ppre::DIV1);
    });
    RCC.cr().modify(|w| w.set_pllon(false));
    FLASH.acr().modify(|w| w.set_latency(Latency::WS0));
}
