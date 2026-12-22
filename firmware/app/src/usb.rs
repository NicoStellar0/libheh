//! Keyboard, media keys, the configuration page, mouse and controller, over
//! high-speed USB.

use crate::keyboard::{restart, Lock};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use cortex_m::asm;
use embassy_futures::join::{join, join5};
use embassy_futures::select::{select, Either};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Instant, Timer};
use embassy_usb::class::hid::device::{self as hid, HidReaderWriter, HidWriter, RequestHandler};
use embassy_usb::class::hid::{HidBootProtocol, HidProtocolMode, HidSubclass, ReportId};
use embassy_usb::control::OutResponse;
use embassy_usb::msos::{windows_version, CompatibleIdFeatureDescriptor};
use embassy_usb::{Builder, Handler, UsbDevice};
use embassy_usb_driver::{Driver, Endpoint, EndpointAllocError, EndpointConfig, EndpointIn, EndpointOut, Speed};
use embassy_usb_synopsys_otg as otg;
use heh87_board::clock::{APB2_HZ, CORE_HZ};
use heh87_board::pac::{gpio::vals::Ospeedr, interrupt, GPIOB, RCC, UID, USB_OTG_HS};
use heh87_board::pins;
use heh_keyboard::heh87::NAME;
use heh_keyboard::storage::Shared;
use heh_keyboard::{
    BOOT_REPORT, KEY_REPORT, KEY_REPORT_DESCRIPTOR, MEDIA_REPORT_DESCRIPTOR, MOUSE_REPORT, MOUSE_REPORT_DESCRIPTOR,
};
use heh_protocol::{handle, Action, PACKET, REPORT_DESCRIPTOR};
use otg::otg_v1::{vals::Dspd, Otg};
use otg::{OtgInstance, PhyType, StateStorage};
use static_cell::{ConstStaticCell, StaticCell};

/// For testing, from pid.codes. Ask them for one of our own before selling any.
const VENDOR: u16 = 0x1209;
const PRODUCT: u16 = 0x0001;

const ENDPOINTS: usize = 9;
/// embassy-usb counts in milliseconds and makes the shortest interval there is
/// out of 0: 125 us at high speed, 1 ms at full speed.
const EVERY_CHANCE: u8 = 0;

static STATE: StateStorage<ENDPOINTS> = StateStorage::new(CriticalSectionRawMutex::new());

/// Packets of the controller, in both directions.
const PAD_PACKET: usize = 32;
/// Class, subclass and protocol of an Xbox 360 controller.
const XBOX: (u8, u8, u8) = (0xFF, 0x5D, 0x01);
/// For Windows, which asks for its own kind of descriptor with this request.
const ASK_WINDOWS: u8 = 0x20;

/// A report is due.
static REPORT: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static MOUSE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static PAD: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static WAKE_HOST: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static ASLEEP: AtomicBool = AtomicBool::new(false);
static BOOT: AtomicBool = AtomicBool::new(false);
/// When the computer accepted this keyboard, in seconds plus one. 0 if it has not.
static ACCEPTED: AtomicU32 = AtomicU32::new(0);

/// What the scan has for the computer.
#[derive(Clone, Copy)]
pub struct Due {
    pub keys: bool,
    pub mouse: bool,
    pub pad: bool,
}

/// Called by the scan.
pub fn report(due: Due) {
    if due.keys {
        REPORT.signal(());
        if ASLEEP.load(Relaxed) {
            WAKE_HOST.signal(());
        }
    }
    if due.mouse {
        MOUSE.signal(());
    }
    if due.pad {
        PAD.signal(());
    }
}

/// Whether a computer has been happy with this firmware for some seconds.
pub fn proven() -> bool {
    let since = ACCEPTED.load(Relaxed);
    since != 0 && seconds() >= since + 5
}

fn seconds() -> u32 {
    Instant::now().as_secs() as u32 + 1
}

fn regs() -> Otg {
    // SAFETY: the address of the peripheral.
    unsafe { Otg::from_ptr(USB_OTG_HS.as_ptr() as _) }
}

#[interrupt]
fn OTG_HS() {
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
struct Port<'d>(otg::Driver<'d>);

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

struct Events;

impl Handler for Events {
    fn reset(&mut self) {
        BOOT.store(false, Relaxed);
        self.suspended(false);
    }
    fn configured(&mut self, on: bool) {
        ACCEPTED.store(if on { seconds() } else { 0 }, Relaxed);
        if on {
            Lock.with(|k| k.reconnected());
        }
    }
    fn suspended(&mut self, on: bool) {
        ASLEEP.store(on, Relaxed);
        Lock.with(|k| k.sleep(on));
    }
}

/// Requests to the keyboard interface.
struct Requests {
    idle_ms: u32,
}

impl RequestHandler for Requests {
    fn set_report(&mut self, _: ReportId, data: &[u8]) -> OutResponse {
        if let Some(bits) = data.first() {
            Lock.with(|k| k.host_leds(*bits));
        }
        OutResponse::Accepted
    }
    fn get_protocol(&self) -> HidProtocolMode {
        if BOOT.load(Relaxed) {
            HidProtocolMode::Boot
        } else {
            HidProtocolMode::Report
        }
    }
    fn set_protocol(&mut self, protocol: HidProtocolMode) -> OutResponse {
        BOOT.store(protocol == HidProtocolMode::Boot, Relaxed);
        OutResponse::Accepted
    }
    fn get_idle_ms(&mut self, _: Option<ReportId>) -> Option<u32> {
        Some(self.idle_ms)
    }
    fn set_idle_ms(&mut self, _: Option<ReportId>, ms: u32) {
        self.idle_ms = ms;
    }
}

fn serial_number() -> &'static str {
    static TEXT: StaticCell<[u8; 24]> = StaticCell::new();
    let mut digits = [0; 24];
    for (i, d) in digits.iter_mut().enumerate() {
        let word = UID.uid(i / 8).read();
        *d = b"0123456789ABCDEF"[(word >> (28 - i % 8 * 4) & 15) as usize];
    }
    core::str::from_utf8(TEXT.init(digits)).unwrap_or(NAME)
}

type Bus = UsbDevice<'static, Port<'static>>;

async fn device(mut usb: Bus) {
    loop {
        usb.run_until_suspend().await;
        WAKE_HOST.reset();
        while let Either::Second(()) = select(usb.wait_resume(), WAKE_HOST.wait()).await {
            if usb.remote_wakeup().await.is_ok() {
                break;
            }
            // The computer does not want to be woken by this keyboard.
        }
    }
}

type Media = Channel<CriticalSectionRawMutex, u16, 8>;

async fn keys(mut to: HidWriter<'static, Port<'static>, KEY_REPORT>, media: &Media) {
    let mut last_media = 0;
    loop {
        // One report per signal keeps to the polling rate that is set.
        REPORT.wait().await;
        awake().await;
        let Some(report) = Lock.with(|k| k.next_report()) else { continue };
        if report.media != last_media {
            last_media = report.media;
            let _ = media.try_send(report.media);
        }
        let bytes = report.bytes();
        let len = if BOOT.load(Relaxed) { BOOT_REPORT } else { KEY_REPORT };
        if to.write(&bytes[..len]).await.is_err() {
            to.ready().await;
        }
    }
}

async fn media_keys(mut to: HidWriter<'static, Port<'static>, 2>, media: &Media) {
    loop {
        let usage = media.receive().await;
        if to.write(&usage.to_le_bytes()).await.is_err() {
            to.ready().await;
        }
    }
}

async fn awake() {
    while ASLEEP.load(Relaxed) {
        Timer::after_millis(1).await;
    }
}

async fn mouse(mut to: HidWriter<'static, Port<'static>, MOUSE_REPORT>) {
    loop {
        MOUSE.wait().await;
        awake().await;
        let Some(report) = Lock.with(|k| k.next_mouse()) else { continue };
        if to.write(&report.bytes()).await.is_err() {
            to.ready().await;
        }
    }
}

type Pipes = (<Port<'static> as Driver<'static>>::EndpointIn, <Port<'static> as Driver<'static>>::EndpointOut);

/// Must come last, as it adds a second kind of interface.
fn controller(builder: &mut Builder<'static, Port<'static>>) -> Pipes {
    builder.msos_descriptor(windows_version::WIN8_1, ASK_WINDOWS);
    let mut function = builder.function(XBOX.0, XBOX.1, XBOX.2);
    function.msos_feature(CompatibleIdFeatureDescriptor::new("XUSB20", ""));
    let mut interface = function.interface();
    let mut alt = interface.alt_setting(XBOX.0, XBOX.1, XBOX.2, None);
    // Drivers for this controller expect to find something here. It names the
    // two endpoints and the size of their messages.
    alt.descriptor(0x21, &[0x10, 0x01, 0x01, 0x24, 0x85, 0x14, 0x03, 0x00, 0x03, 0x13, 0x02, 0x00, 0x03, 0x00]);
    let input = alt.endpoint_interrupt_in(None, PAD_PACKET as u16, EVERY_CHANCE);
    let output = alt.endpoint_interrupt_out(None, PAD_PACKET as u16, 8);
    debug_assert!(input.info().addr.index() == 5 && output.info().addr.index() == 2);
    (input, output)
}

async fn pad(pipes: Option<Pipes>) {
    let Some((mut input, mut output)) = pipes else { return };
    let send = async {
        loop {
            PAD.wait().await;
            awake().await;
            let Some(report) = Lock.with(|k| k.next_pad()) else { continue };
            if input.write_transfer(&report, false).await.is_err() {
                input.wait_enabled().await;
            }
        }
    };
    let receive = async {
        let mut packet = [0; PAD_PACKET];
        loop {
            // Rumble, and which player this is. There is nothing to show it with.
            if output.read_transfer(&mut packet).await.is_err() {
                output.wait_enabled().await;
            }
        }
    };
    join(send, receive).await;
}

async fn page(mut io: HidReaderWriter<'static, Port<'static>, PACKET, PACKET>) {
    let mut request = [0; PACKET];
    loop {
        let Ok(n) = io.read(&mut request).await else {
            io.ready().await;
            continue;
        };
        let reply = Lock.with(|k| handle(k, &request[..n]));
        if io.write(&reply.packet.0).await.is_err() {
            continue;
        }
        if matches!(reply.action, Action::Reboot | Action::Install) {
            // Repeat the reply to a page that has not got it.
            let again = async {
                while let Ok(n) = io.read(&mut request).await {
                    let reply = Lock.with(|k| handle(k, &request[..n]));
                    let _ = io.write(&reply.packet.0).await;
                }
            };
            select(again, Timer::after_millis(400)).await;
            restart();
        }
    }
}

#[embassy_executor::task]
pub async fn run() {
    static RECEIVED: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static CONFIG: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static BOS: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);
    static WINDOWS: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);
    static CONTROL: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static REQUESTS: StaticCell<Requests> = StaticCell::new();
    static EVENTS: StaticCell<Events> = StaticCell::new();
    static HID: StaticCell<[hid::State<'static>; 4]> = StaticCell::new();
    static MEDIA: Media = Channel::new();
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
    let driver = Port(otg::Driver::new(RECEIVED.take(), instance, Default::default()));

    let mut config = embassy_usb::Config::new(VENDOR, PRODUCT);
    config.manufacturer = Some("HEH");
    config.product = Some(NAME);
    config.serial_number = Some(serial_number());
    config.max_power = 500;
    config.supports_remote_wakeup = true;
    // Nothing but HID, which some BIOSes take literally.
    config.composite_with_iads = false;
    (config.device_class, config.device_sub_class, config.device_protocol) = (0, 0, 0);

    let mut builder = Builder::new(driver, config, CONFIG.take(), BOS.take(), WINDOWS.take(), CONTROL.take());
    builder.handler(EVENTS.init(Events));
    let [a, b, c, d] = HID.init([const { hid::State::new() }; 4]);
    let plain = |report_descriptor, max_packet_size, poll_ms| hid::Config {
        report_descriptor,
        request_handler: None,
        poll_ms,
        max_packet_size,
        hid_subclass: HidSubclass::No,
        hid_boot_protocol: HidBootProtocol::None,
        interface_name: None,
    };
    let keyboard = hid::Config {
        request_handler: Some(REQUESTS.init(Requests { idle_ms: 0 })),
        hid_subclass: HidSubclass::Boot,
        hid_boot_protocol: HidBootProtocol::Keyboard,
        ..plain(&KEY_REPORT_DESCRIPTOR, 64, EVERY_CHANCE)
    };
    let keyboard = HidWriter::new(&mut builder, a, keyboard);
    let media = HidWriter::new(&mut builder, b, plain(&MEDIA_REPORT_DESCRIPTOR, 8, 1));
    let config = HidReaderWriter::new(&mut builder, c, plain(&REPORT_DESCRIPTOR, PACKET as u16, 1));
    let pointer = HidWriter::new(&mut builder, d, plain(&MOUSE_REPORT_DESCRIPTOR, 8, 1));
    // Only for those who use it: some games ignore the keyboard while there is
    // a controller.
    let pipes = Lock.with(|k| {
        let wanted = k.wants_controller();
        k.exposes_controller(wanted);
        wanted
    });
    let pipes = pipes.then(|| controller(&mut builder));
    let usb = builder.build();
    // SAFETY: the driver is ready for it.
    unsafe { cortex_m::peripheral::NVIC::unmask(interrupt::OTG_HS) };
    let hid = join5(device(usb), keys(keyboard, &MEDIA), media_keys(media, &MEDIA), page(config), mouse(pointer));
    join(hid, pad(pipes)).await;
}
