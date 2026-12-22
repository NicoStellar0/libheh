//! Keyboard, media keys, the configuration page, mouse and controller, over
//! high-speed USB.

use crate::keyboard::{leave, Lock};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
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
use embassy_usb_driver::{Driver, Endpoint, EndpointIn, EndpointOut};
use heh87_board::pac::interrupt;
use heh87_usb::{plain, Port, PRODUCT};
use heh_keyboard::heh87::NAME;
use heh_keyboard::storage::Shared;
use heh_keyboard::{
    BOOT_REPORT, KEY_REPORT, KEY_REPORT_DESCRIPTOR, MEDIA_REPORT_DESCRIPTOR, MOUSE_REPORT, MOUSE_REPORT_DESCRIPTOR,
};
use heh_protocol::{handle, PACKET, REPORT_DESCRIPTOR};
use static_cell::{ConstStaticCell, StaticCell};

/// embassy-usb counts in milliseconds and makes the shortest interval there is
/// out of 0: 125 us at high speed, 1 ms at full speed.
const EVERY_CHANCE: u8 = 0;

/// Packets of the controller, in both directions.
const PAD_PACKET: usize = 32;
/// Class, subclass and protocol of an Xbox 360 controller.
const XBOX: (u8, u8, u8) = (0xFF, 0x5D, 0x01);
/// For Windows, which asks for its own kind of descriptor with this request.
const ASK_WINDOWS: u8 = 0x20;

#[interrupt]
fn OTG_HS() {
    heh87_usb::on_interrupt()
}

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

#[embassy_executor::task]
pub async fn run() {
    static CONFIG: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static BOS: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);
    static WINDOWS: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);
    static CONTROL: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static REQUESTS: StaticCell<Requests> = StaticCell::new();
    static EVENTS: StaticCell<Events> = StaticCell::new();
    static HID: StaticCell<[hid::State<'static>; 4]> = StaticCell::new();
    static MEDIA: Media = Channel::new();

    let driver = heh87_usb::port();
    let mut config = heh87_usb::config(PRODUCT, NAME);
    config.supports_remote_wakeup = true;

    let mut builder = Builder::new(driver, config, CONFIG.take(), BOS.take(), WINDOWS.take(), CONTROL.take());
    builder.handler(EVENTS.init(Events));
    let [a, b, c, d] = HID.init([const { hid::State::new() }; 4]);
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
    let page = async {
        let action = heh87_usb::page(config, |request| Lock.with(|k| handle(k, request))).await;
        leave(action)
    };
    let hid = join5(device(usb), keys(keyboard, &MEDIA), media_keys(media, &MEDIA), page, mouse(pointer));
    join(hid, pad(pipes)).await;
}
