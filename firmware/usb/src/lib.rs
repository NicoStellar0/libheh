//! High-speed USB of the HEH87, for the firmware and for its boot loader. Each of
//! them has the interrupt `OTG_HS` call [`on_interrupt`], and something else
//! call [`time::tick`] 8000 times per second.
#![no_std]

pub mod time;

use cortex_m::asm;
use embassy_futures::select::select;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::Timer;
use embassy_usb::class::hid::device::{self as hid, HidReaderWriter};
use embassy_usb::class::hid::{HidBootProtocol, HidSubclass};
use embassy_usb_driver::{Driver, EndpointAllocError, EndpointConfig, Speed};
use embassy_usb_synopsys_otg as otg;
use heh87_board::clock::{APB2_HZ, CORE_HZ};
use heh87_board::pac::{gpio::vals::Ospeedr, GPIOB, RCC, UID, USB_OTG_HS};
use heh87_board::pins;
use heh_protocol::{Action, Reply, PACKET};
use otg::otg_v1::{vals::Dspd, Otg};
use otg::{OtgInstance, PhyType, StateStorage};
use static_cell::{ConstStaticCell, StaticCell};

/// For testing, from pid.codes. Ask them for one of our own before selling any.
pub const VENDOR: u16 = 0x1209;
pub const PRODUCT: u16 = 0x0001;
/// The boot loader, which has other interfaces. Windows remembers them by number.
pub const RECOVERY: u16 = 0x0002;

const ENDPOINTS: usize = 9;
static STATE: StateStorage<ENDPOINTS> = StateStorage::new(CriticalSectionRawMutex::new());

fn regs() -> Otg {
    // SAFETY: the address of the peripheral.
    unsafe { Otg::from_ptr(USB_OTG_HS.as_ptr() as _) }
}

/// For the interrupt `OTG_HS`.
pub fn on_interrupt() {
    // SAFETY: the registers and the state that the driver was made with.
    unsafe { otg::on_interrupt(regs(), &STATE.as_state()) }
}

/// The high-speed PHY inside the STM32F723, which embassy does not start. As in
/// ST's `USB_HS_PHYCInit`.
mod phy {
    pub const BASE: usize = 0x4001_7C00;
    pub const PLL1: usize = 0x00;
    pub const TUNE: usize = 0x0C;
    pub const LDO: usize = 0x18;

    pub const PLL1_ON: u32 = 1;
    /// For a 25 MHz crystal.
    pub const PLL1_25_MHZ: u32 = 0b101 << 1;
    pub const TUNE_VALUE: u32 = 0xF13;
    pub const LDO_READY: u32 = 1 << 1;
    /// Named "disable" in the manual, but it switches the regulator on.
    pub const LDO_ON: u32 = 1 << 2;

    pub fn read(at: usize) -> u32 {
        // SAFETY: a register of the PHY controller, whose clock is on.
        unsafe { ((BASE + at) as *const u32).read_volatile() }
    }
    pub fn write(at: usize, value: u32) {
        // SAFETY: as above.
        unsafe { ((BASE + at) as *mut u32).write_volatile(value) }
    }
}

fn power_up() {
    RCC.ahb1enr().modify(|w| {
        w.set_gpioben(true);
        w.set_usb_otg_hsen(true);
        // The internal PHY wants the clock of an external one as well.
        w.set_usb_otg_hsulpien(true);
    });
    RCC.apb2enr().modify(|w| w.set_usbphycen(true));
    let _ = RCC.apb2enr().read();
    RCC.ahb1rstr().modify(|w| w.set_usb_otg_hsrst(true));
    RCC.apb2rstr().modify(|w| w.set_usbphycrst(true));
    asm::delay(100);
    RCC.ahb1rstr().modify(|w| w.set_usb_otg_hsrst(false));
    RCC.apb2rstr().modify(|w| w.set_usbphycrst(false));
    pins::alternate(GPIOB, 14, 12, Ospeedr::VERY_HIGH_SPEED);
    pins::alternate(GPIOB, 15, 12, Ospeedr::VERY_HIGH_SPEED);

    let r = regs();
    r.gccfg_v2().modify(|w| w.set_phyhsen(true));
    // Out of reset this points to an external PHY, and without a clock from the
    // PHY the reset of the core would never end.
    r.gusbcfg().modify(|w| {
        w.set_physel(false);
        w.set_ulpi_utmi_sel(false);
    });
    phy::write(phy::LDO, phy::read(phy::LDO) | phy::LDO_ON);
    while phy::read(phy::LDO) & phy::LDO_READY == 0 {}
    phy::write(phy::PLL1, phy::PLL1_25_MHZ);
    phy::write(phy::TUNE, phy::read(phy::TUNE) | phy::TUNE_VALUE);
    phy::write(phy::PLL1, phy::PLL1_25_MHZ | phy::PLL1_ON);
    asm::delay(2 * CORE_HZ / 1000);
}

/// The driver for the USB core, plus what this chip needs around it.
pub struct Port<'d>(otg::Driver<'d>);

impl<'d> Driver<'d> for Port<'d> {
    type EndpointOut = <otg::Driver<'d> as Driver<'d>>::EndpointOut;
    type EndpointIn = <otg::Driver<'d> as Driver<'d>>::EndpointIn;
    type Bus = otg::Bus<'d>;

    fn max_speed(&self) -> Speed {
        self.0.max_speed()
    }
    fn alloc_endpoint_in(&mut self, config: &EndpointConfig) -> Result<Self::EndpointIn, EndpointAllocError> {
        self.0.alloc_endpoint_in(config)
    }
    fn alloc_endpoint_out(&mut self, config: &EndpointConfig) -> Result<Self::EndpointOut, EndpointAllocError> {
        self.0.alloc_endpoint_out(config)
    }
    fn start(self, control_max_packet_size: u16) -> Self::Bus {
        let mut bus = self.0.start(control_max_packet_size);
        bus.core_soft_reset();
        bus.configure_as_device();
        bus.config_v2v3();
        bus
    }
}

fn turnaround(speed: Dspd) -> u8 {
    // From the reference manual, for an AHB clock above 32 MHz.
    if speed == Dspd::HIGH_SPEED {
        9
    } else {
        6
    }
}

/// Starts the PHY, which takes the crystal and full speed, and makes the driver.
/// Works once.
pub fn port() -> Port<'static> {
    static RECEIVED: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    const _: () = assert!(APB2_HZ > 32_000_000);
    power_up();
    let instance = OtgInstance {
        regs: regs(),
        state: STATE.as_state(),
        fifo_depth_words: 1024,
        phy_type: PhyType::InternalHighSpeed,
        extra_rx_fifo_words: 30,
        tx_fifo_count: ENDPOINTS as u8,
        hclk_gating: false,
        calculate_trdt_fn: turnaround,
    };
    Port(otg::Driver::new(RECEIVED.take(), instance, Default::default()))
}

/// How the device introduces itself. Works once.
pub fn config(product: u16, name: &'static str) -> embassy_usb::Config<'static> {
    let mut config = embassy_usb::Config::new(VENDOR, product);
    config.manufacturer = Some("HEH");
    config.product = Some(name);
    config.serial_number = Some(serial_number());
    config.max_power = 500;
    // Nothing but HID, which some BIOSes take literally.
    config.composite_with_iads = false;
    (config.device_class, config.device_sub_class, config.device_protocol) = (0, 0, 0);
    config
}

/// A HID interface without anything special.
pub fn plain(report_descriptor: &'static [u8], max_packet_size: u16, poll_ms: u8) -> hid::Config<'static> {
    hid::Config {
        report_descriptor,
        request_handler: None,
        poll_ms,
        max_packet_size,
        hid_subclass: HidSubclass::No,
        hid_boot_protocol: HidBootProtocol::None,
        interface_name: None,
    }
}

fn serial_number() -> &'static str {
    static TEXT: StaticCell<[u8; 24]> = StaticCell::new();
    let mut digits = [0; 24];
    for (i, d) in digits.iter_mut().enumerate() {
        let word = UID.uid(i / 8).read();
        *d = b"0123456789ABCDEF"[(word >> (28 - i % 8 * 4) & 15) as usize];
    }
    core::str::from_utf8(TEXT.init(digits)).unwrap_or("0")
}

/// Answers the configuration page, until it asks for a restart of some kind.
pub async fn page(
    mut io: HidReaderWriter<'static, Port<'static>, PACKET, PACKET>,
    mut handle: impl FnMut(&[u8]) -> Reply,
) -> Action {
    let mut request = [0; PACKET];
    loop {
        let Ok(n) = io.read(&mut request).await else {
            io.ready().await;
            continue;
        };
        let reply = handle(&request[..n]);
        if io.write(&reply.packet.0).await.is_err() {
            continue;
        }
        if reply.action != Action::None {
            // Repeat the reply to a page that has not got it.
            let again = async {
                while let Ok(n) = io.read(&mut request).await {
                    let reply = handle(&request[..n]);
                    let _ = io.write(&reply.packet.0).await;
                }
            };
            select(again, Timer::after_millis(400)).await;
            return reply.action;
        }
    }
}
