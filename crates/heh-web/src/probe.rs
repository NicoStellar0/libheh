//! Debug probes over WebUSB.

use futures::future::{select, Either};
use gloo_timers::future::TimeoutFuture;
use heh_flash::{Dap, Error, Part, Probe, Result, StLink, Step, Stm32f7, Usb};
use std::pin::pin;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{UsbDevice, UsbDeviceFilter, UsbDeviceRequestOptions, UsbDirection, UsbEndpointType, UsbTransferStatus};

const ST: u16 = 0x0483;
const VENDOR_SPECIFIC: u8 = 0xFF;
const PATIENCE_MS: u32 = 3000;

pub fn supported() -> bool {
    usb().is_some()
}

fn usb() -> Option<web_sys::Usb> {
    let navigator = web_sys::window()?.navigator();
    js_sys::Reflect::has(&navigator, &"usb".into()).ok()?.then(|| navigator.usb())
}

fn text(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())).unwrap_or_default()
}

fn why(e: JsValue) -> Error {
    Error::Usb(text(e))
}

/// Must be called from a click. `None` if the dialog was closed.
pub async fn choose() -> Option<UsbDevice> {
    // Every probe that fits has an interface of this class.
    let any = UsbDeviceFilter::new();
    any.set_class_code(VENDOR_SPECIFIC);
    let st = UsbDeviceFilter::new();
    st.set_vendor_id(ST);
    let options = UsbDeviceRequestOptions::new(&[any, st]);
    JsFuture::from(usb()?.request_device(&options)).await.ok()
}

struct Pipe {
    device: UsbDevice,
    send: u8,
    receive: u8,
}

impl Usb for Pipe {
    async fn send(&self, data: &[u8]) -> Result<()> {
        let sent = self.device.transfer_out_with_u8_array(self.send, &js_sys::Uint8Array::from(data)).map_err(why)?;
        match select(JsFuture::from(sent), pin!(TimeoutFuture::new(PATIENCE_MS))).await {
            Either::Left((result, _)) => result.map(drop).map_err(why),
            Either::Right(_) => Err(Error::Usb(String::new())),
        }
    }

    async fn receive(&self, most: usize) -> Result<Vec<u8>> {
        // Browsers want room for whole packets.
        let answer = JsFuture::from(self.device.transfer_in(self.receive, most.next_multiple_of(64) as u32));
        let answer = match select(answer, pin!(TimeoutFuture::new(PATIENCE_MS))).await {
            Either::Left((result, _)) => result.map_err(why)?,
            Either::Right(_) => return Err(Error::Usb(String::new())),
        };
        match (answer.status(), answer.data()) {
            (UsbTransferStatus::Ok, Some(d)) => {
                let bytes = js_sys::Uint8Array::new_with_byte_offset_and_length(
                    &d.buffer(),
                    d.byte_offset() as u32,
                    d.byte_length() as u32,
                );
                Ok(bytes.to_vec())
            }
            _ => Err(Error::Usb(String::new())),
        }
    }

    async fn pause(&self, ms: u32) {
        TimeoutFuture::new(ms).await;
    }
}

/// Interface and endpoints. CMSIS-DAP names its interface, as the standard wants.
fn pipe(device: &UsbDevice) -> Option<(u8, Pipe)> {
    let st = device.vendor_id() == ST;
    let called_dap =
        |name: Option<String>| name.is_some_and(|n| n.to_uppercase().replace('_', "-").contains("CMSIS-DAP"));
    let interfaces: Vec<_> = device.configuration()?.interfaces().iter().collect();
    let fits = |by_name: bool| {
        interfaces.iter().find(|i| {
            let a = i.alternate();
            a.interface_class() == VENDOR_SPECIFIC && (!by_name || called_dap(a.interface_name()))
        })
    };
    let whole = st || called_dap(device.product_name());
    let interface = fits(true).or_else(|| whole.then(|| fits(false)).flatten())?;
    let endpoints: Vec<_> = interface.alternate().endpoints().iter().collect();
    let first = |direction| {
        let e = endpoints.iter().find(|e| e.type_() == UsbEndpointType::Bulk && e.direction() == direction)?;
        Some(e.endpoint_number())
    };
    let (send, receive) = (first(UsbDirection::Out)?, first(UsbDirection::In)?);
    Some((interface.interface_number(), Pipe { device: device.clone(), send, receive }))
}

async fn write<P: Probe>(probe: P, parts: &[Part], progress: impl FnMut(Step, f64)) -> Result<()> {
    let mut chip = Stm32f7::open(probe).await?;
    let result = chip.write(parts, progress).await;
    chip.close().await;
    result
}

/// Write the parts through this probe, check them and start the keyboard.
pub async fn flash(
    device: UsbDevice,
    parts: &[Part],
    progress: impl FnMut(Step, f64),
) -> std::result::Result<(), String> {
    let busy = "Close other programs that use the probe. On Windows an ST-Link needs the driver from ST, on Linux a probe needs a rule: see the manual.";
    JsFuture::from(device.open())
        .await
        .map_err(|e| format!("The browser cannot open the probe. {busy} {}", text(e)))?;
    let result = async {
        if device.configuration().is_none() {
            JsFuture::from(device.select_configuration(1)).await.map_err(|e| why(e).to_string())?;
        }
        let (interface, pipe) = pipe(&device).ok_or(
            "This device is neither an ST-Link nor a probe with CMSIS-DAP version 2. If it is a probe, newer firmware for it may help.",
        )?;
        JsFuture::from(device.claim_interface(interface)).await.map_err(|_| format!("Another program uses the probe. {busy}"))?;
        let done = if device.vendor_id() == ST {
            match StLink::open(pipe).await {
                Ok(p) => write(p, parts, progress).await,
                Err(e) => Err(e),
            }
        } else {
            match Dap::open(pipe).await {
                Ok(p) => write(p, parts, progress).await,
                Err(e) => Err(e),
            }
        };
        done.map_err(|e| e.to_string())
    }
    .await;
    let _ = JsFuture::from(device.close()).await;
    result
}
