//! The two transports: a real keyboard over WebHID, or the simulated one.

use futures::{
    channel::oneshot,
    future::{select, Either},
};
use gloo_timers::future::TimeoutFuture;
use heh_client::{Error, Transport};
use heh_protocol::{handle, Packet, PACKET, USAGE, USAGE_PAGE};
use heh_sim::VirtualBoard;
use js_sys::Uint8Array;
use std::{cell::RefCell, pin::pin, rc::Rc};
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Hid, HidDevice, HidDeviceFilter, HidDeviceRequestOptions, HidInputReportEvent};

const REPLY_TIMEOUT_MS: u32 = 250;

pub enum Link {
    Usb(Usb),
    Sim(Rc<RefCell<VirtualBoard>>),
}

impl Transport for Link {
    async fn transact(&self, request: &Packet) -> Result<Packet, Error> {
        match self {
            Link::Usb(usb) => usb.transact(request).await,
            Link::Sim(board) => Ok(handle(&mut *board.borrow_mut(), &request.0).packet),
        }
    }

    async fn pause(&self) {
        TimeoutFuture::new(20).await;
    }
}

type Waiting = Rc<RefCell<Option<(u8, oneshot::Sender<Packet>)>>>;

thread_local! {
    /// The newest connection. An older one to the same device may end later and
    /// must not close it any more.
    static NEWEST: RefCell<Option<(u32, HidDevice)>> = const { RefCell::new(None) };
    static CLOSING: RefCell<Option<js_sys::Promise>> = const { RefCell::new(None) };
}

pub struct Usb {
    pub device: HidDevice,
    id: u32,
    waiting: Waiting,
    _on_report: Closure<dyn FnMut(HidInputReportEvent)>,
}

/// `None` where the browser has no WebHID (Firefox, Safari, plain http).
pub fn hid() -> Option<Hid> {
    let navigator = web_sys::window()?.navigator();
    js_sys::Reflect::has(&navigator, &"hid".into()).ok()?.then(|| navigator.hid())
}

fn speaks_our_protocol(device: &HidDevice) -> bool {
    device.collections().iter().any(|c| c.get_usage_page() == Some(USAGE_PAGE) && c.get_usage() == Some(USAGE))
}

fn text(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())).unwrap_or_else(|| format!("{e:?}"))
}

/// Ask the user to pick a keyboard. `Ok(None)` if they closed the dialog.
pub async fn choose() -> Result<Option<HidDevice>, String> {
    let hid = hid().ok_or("This browser has no WebHID. Use Chrome, Edge, Opera or another Chromium browser.")?;
    let filter = HidDeviceFilter::new();
    filter.set_usage_page(USAGE_PAGE);
    filter.set_usage(USAGE);
    let options = HidDeviceRequestOptions::new(&[filter]);
    let list = JsFuture::from(hid.request_device(&options)).await.map_err(text)?;
    Ok(list.iter().find(speaks_our_protocol))
}

/// Keyboards the user already allowed earlier.
pub async fn remembered() -> Option<HidDevice> {
    let list = JsFuture::from(hid()?.get_devices()).await.ok()?;
    list.iter().find(speaks_our_protocol)
}

impl Usb {
    pub async fn open(device: HidDevice) -> Result<Self, String> {
        let closing = CLOSING.take();
        if let Some(closing) = closing {
            let _ = JsFuture::from(closing).await;
        }
        if !device.opened() {
            JsFuture::from(device.open()).await.map_err(|e| {
                format!("Could not open the keyboard: {}. Close other tabs or programs using it.", text(e))
            })?;
        }
        let waiting: Waiting = Default::default();
        let inbox = waiting.clone();
        let on_report = Closure::new(move |event: HidInputReportEvent| {
            let data = event.data();
            if data.byte_length() != PACKET {
                return;
            }
            let mut bytes = [0; PACKET];
            Uint8Array::new_with_byte_offset_and_length(&data.buffer(), data.byte_offset() as u32, PACKET as u32)
                .copy_to(&mut bytes);
            // Broken or late replies are dropped; the client asks again.
            let Ok(packet) = Packet::parse(&bytes) else { return };
            let mut slot = inbox.borrow_mut();
            if slot.as_ref().is_some_and(|(seq, _)| *seq == packet.seq()) {
                if let Some((_, reply)) = slot.take() {
                    let _ = reply.send(packet);
                }
            }
        });
        device.set_oninputreport(Some(on_report.as_ref().unchecked_ref()));
        let id = NEWEST.with_borrow_mut(|n| {
            let id = n.as_ref().map_or(0, |(id, _)| id.wrapping_add(1));
            *n = Some((id, device.clone()));
            id
        });
        Ok(Self { device, id, waiting, _on_report: on_report })
    }

    async fn transact(&self, request: &Packet) -> Result<Packet, Error> {
        let (sender, receiver) = oneshot::channel();
        *self.waiting.borrow_mut() = Some((request.seq(), sender));
        let mut bytes = request.0;
        let sent = self.device.send_report_with_u8_slice(0, &mut bytes);
        let sent = match sent {
            Ok(promise) => JsFuture::from(promise).await.map(drop),
            Err(e) => Err(e),
        };
        sent.map_err(|e| Error::Disconnected(text(e)))?;
        match select(receiver, pin!(TimeoutFuture::new(REPLY_TIMEOUT_MS))).await {
            Either::Left((Ok(packet), _)) => Ok(packet),
            _ => Err(Error::Timeout),
        }
    }
}

impl Drop for Usb {
    fn drop(&mut self) {
        if NEWEST.with_borrow(|n| n.as_ref().is_some_and(|(id, d)| *id != self.id && *d == self.device)) {
            return;
        }
        self.device.set_oninputreport(None);
        CLOSING.set(Some(self.device.close().unchecked_into()));
    }
}
