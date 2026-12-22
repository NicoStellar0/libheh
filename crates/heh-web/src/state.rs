//! Application state and everything that talks to the keyboard.

use crate::{
    config::FIRST_FLASH,
    link::{self, Link, Usb},
    pages::tester::{note, Press},
};
use gloo_timers::future::TimeoutFuture;
use heh_client::{Board, Client, Error, Profile, Turns};
use heh_core::Event;
use heh_protocol::*;
use heh_sim::VirtualBoard;
use leptos::prelude::*;
use std::{cell::RefCell, future::Future, rc::Rc, sync::Arc};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Landing,
    Keys,
    Actuation,
    Behaviour,
    Macros,
    Controller,
    Lighting,
    Indicators,
    Switches,
    Calibration,
    Test,
    Layout,
    Settings,
    Firmware,
    Manual,
}

const INSTALLING: &str = "Installing firmware";

#[derive(Clone, PartialEq, Debug)]
pub enum LinkState {
    Off,
    Connecting,
    Demo,
    Usb,
}

/// Facts about the connected keyboard that never change while it is connected.
#[derive(Clone, PartialEq, Debug)]
pub struct Session {
    pub hello: Hello,
    pub caps: Capabilities,
    pub board: Board,
}

const BEHAVIOURS: [Features; 6] =
    [Features::SOCD, Features::DKS, Features::MOD_TAP, Features::TOGGLE, Features::ON_RELEASE, Features::GROUPS];

impl Session {
    pub fn has(&self, f: Features) -> bool {
        self.caps.features.has(f)
    }
    pub fn zones(&self) -> Vec<Zone> {
        [(Zone::PerKey, self.caps.per_key_leds), (Zone::Underglow, self.caps.underglow_leds)]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(z, _)| z)
            .collect()
    }
    /// The boot loader answers, and waits for firmware.
    pub fn recovery(&self) -> bool {
        self.has(Features::RECOVERY)
    }
    pub fn offers(&self, page: Page) -> bool {
        match page {
            Page::Firmware | Page::Manual if self.recovery() => true,
            _ if self.recovery() => false,
            Page::Lighting => !self.zones().is_empty(),
            Page::Switches => self.has(Features::CURVES) && self.caps.curves > 0,
            Page::Layout => !self.board.groups.is_empty(),
            Page::Macros => self.caps.macros > 0 && self.has(Features::MACROS),
            Page::Controller => self.has(Features::CONTROLLER),
            Page::Indicators => self.has(Features::INDICATORS) && self.caps.per_key_leds > 0,
            Page::Firmware => {
                [Features::UPDATE, Features::BOOTLOADER].iter().any(|f| self.has(*f)) || self.board.name == FIRST_FLASH
            }
            Page::Behaviour => self.caps.advanced_slots > 0 && BEHAVIOURS.iter().any(|f| self.has(*f)),
            _ => true,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Toast {
    pub error: bool,
    pub text: String,
}

type Handle = Rc<Client<Link>>;

#[derive(Clone, Copy)]
pub struct App {
    client: StoredValue<Option<Handle>, LocalStorage>,
    turns: StoredValue<Rc<Turns>, LocalStorage>,
    sim: StoredValue<Option<Rc<RefCell<VirtualBoard>>>, LocalStorage>,
    /// Counts connections, so loops of an older one know when to stop.
    generation: StoredValue<u32>,
    pub link: RwSignal<LinkState>,
    pub page: RwSignal<Page>,
    pub session: RwSignal<Option<Arc<Session>>>,
    pub settings: RwSignal<Settings>,
    pub lighting: RwSignal<[Lighting; 2]>,
    pub layout: RwSignal<Vec<u8>>,
    pub profile: RwSignal<Profile>,
    pub calibration: RwSignal<Vec<Calibration>>,
    pub curves: RwSignal<Vec<Curve>>,
    pub fx: RwSignal<Vec<Vec<u8>>>,
    pub analog: RwSignal<Vec<Analog>>,
    pub dirty: RwSignal<bool>,
    pub toast: RwSignal<Option<Toast>>,
    pub busy: RwSignal<bool>,
    /// Selected key positions, sorted.
    pub selection: RwSignal<Vec<u8>>,
    pub layer: RwSignal<u8>,
    /// Program shown in the preview instead of the stored effect.
    pub fx_preview: RwSignal<Option<(Zone, Vec<u8>)>>,
    /// Colours painted by hand, per zone and LED.
    pub paint: RwSignal<[Vec<[u8; 3]>; 2]>,
    /// Zone that shows its painted colours whatever its effect is.
    pub painting: RwSignal<Option<Zone>>,
    /// Profile names, empty without `Features::NAMES`.
    pub names: RwSignal<Vec<Name>>,
    /// One per [`IndicatorKind`], empty without `Features::INDICATORS`.
    pub indicators: RwSignal<Vec<Indicator>>,
    /// When settings were last saved, and the page that was open.
    saved: StoredValue<Option<(f64, Page)>>,
    /// Settings that came with a link and wait to be loaded.
    pub shared: RwSignal<String>,
    /// What is being done with firmware right now, and the share that is done.
    pub updating: RwSignal<Option<(&'static str, f64)>>,
    /// Frame of a running game. Replaces the preview.
    pub game_frame: RwSignal<Option<Vec<[u8; 3]>>>,
    /// Chapter of the manual to open.
    pub chapter: RwSignal<String>,
    /// What arrived at the computer while the test page is open.
    pub presses: RwSignal<Vec<Press>>,
    /// Start time and table of a running key recording.
    pub recording: RwSignal<Option<(f64, String)>>,
    /// Settings and lighting as the keyboard last reported them.
    reported: StoredValue<Option<(Settings, [Lighting; 2])>>,
    /// Demo only: which LEDs the pretend board has (per key, underglow).
    pub demo_leds: RwSignal<(bool, bool)>,
}

pub fn use_app() -> App {
    expect_context()
}

impl App {
    pub fn new() -> Self {
        Self {
            client: StoredValue::new_local(None),
            turns: StoredValue::new_local(Rc::default()),
            sim: StoredValue::new_local(None),
            generation: StoredValue::new(0),
            link: RwSignal::new(LinkState::Off),
            page: RwSignal::new(Page::Landing),
            session: RwSignal::new(None),
            settings: RwSignal::new(Settings::default()),
            lighting: RwSignal::new([Lighting::default(); 2]),
            layout: RwSignal::new(Vec::new()),
            profile: RwSignal::new(Profile::default()),
            calibration: RwSignal::new(Vec::new()),
            curves: RwSignal::new(Vec::new()),
            fx: RwSignal::new(Vec::new()),
            analog: RwSignal::new(Vec::new()),
            dirty: RwSignal::new(false),
            toast: RwSignal::new(None),
            busy: RwSignal::new(false),
            selection: RwSignal::new(Vec::new()),
            layer: RwSignal::new(0),
            fx_preview: RwSignal::new(None),
            paint: RwSignal::new(Default::default()),
            painting: RwSignal::new(None),
            names: RwSignal::new(Vec::new()),
            indicators: RwSignal::new(Vec::new()),
            saved: StoredValue::new(None),
            shared: RwSignal::new(String::new()),
            updating: RwSignal::new(None),
            chapter: RwSignal::new(String::new()),
            game_frame: RwSignal::new(None),
            presses: RwSignal::new(Vec::new()),
            recording: RwSignal::new(None),
            reported: StoredValue::new(None),
            demo_leds: RwSignal::new((true, true)),
        }
    }

    // ---- small readers -------------------------------------------------

    pub fn session(&self) -> Arc<Session> {
        self.session.get().unwrap_or_else(|| Arc::new(empty_session()))
    }
    pub fn has(&self, f: Features) -> bool {
        self.session().has(f)
    }
    /// See [`Session::recovery`].
    pub fn in_recovery(&self) -> bool {
        self.session.with_untracked(|s| s.as_ref().is_some_and(|s| s.recovery()))
    }
    pub fn active_profile(&self) -> u8 {
        self.settings.with_untracked(|s| s.profile)
    }
    /// Full travel of the switch under a key.
    pub fn travel(&self, key: usize) -> u16 {
        let slot = self.calibration.with(|c| c.get(key).map_or(0, |c| c.curve as usize));
        self.curves.with(|c| c.get(slot).map_or(4000, |c| c.travel_um))
    }
    /// Travel of the longest switch on the board.
    pub fn max_travel(&self) -> u16 {
        let keys = self.calibration.with(|c| c.len());
        (0..keys).map(|k| self.travel(k)).max().unwrap_or(4000)
    }

    pub fn profile_name(&self, profile: u8) -> Option<String> {
        self.names.with(|n| n.get(profile as usize).map(|n| n.as_str().trim().to_owned()).filter(|n| !n.is_empty()))
    }

    pub fn say(&self, text: impl Into<String>) {
        self.show(Toast { error: false, text: text.into() });
    }
    pub fn fail(&self, text: impl Into<String>) {
        self.show(Toast { error: true, text: text.into() });
    }
    fn show(&self, toast: Toast) {
        let app = *self;
        // Longer texts take longer to read.
        let time = if toast.error { 9000 } else { (toast.text.len() as u32 * 70).max(2500) };
        self.toast.set(Some(toast.clone()));
        spawn_local(async move {
            TimeoutFuture::new(time).await;
            if app.toast.get_untracked().as_ref() == Some(&toast) {
                app.toast.set(None);
            }
        });
    }

    // ---- connection ----------------------------------------------------

    pub fn start_demo(&self, page: Page) {
        let app = *self;
        spawn_local(async move {
            let board = Rc::new(RefCell::new(VirtualBoard::new()));
            app.attach(Link::Sim(board.clone()), Some(board), LinkState::Demo, page).await;
        });
    }

    /// Must be called from a click: browsers only show the picker then.
    pub fn connect(&self) {
        let app = *self;
        spawn_local(async move {
            match link::choose().await {
                Ok(Some(device)) => app.open(device).await,
                Ok(None) => {}
                Err(e) => app.fail(e),
            }
        });
    }

    pub fn reconnect_remembered(&self) {
        let app = *self;
        spawn_local(async move {
            if let Some(device) = link::remembered().await {
                app.open(device).await;
            }
        });
    }

    async fn open(&self, device: web_sys::HidDevice) {
        self.link.set(LinkState::Connecting);
        // Free the device first in case it is the one already in use.
        self.client.set_value(None);
        match Usb::open(device).await {
            Ok(usb) => {
                // After a restart that this page has caused, go on where we were.
                let before = self.saved.get_value().filter(|(at, _)| now() - at < 20_000.0).map(|(_, page)| page);
                self.saved.set_value(None);
                let page = if self.shared.with_untracked(|s| s.is_empty()) {
                    before.unwrap_or(Page::Keys)
                } else {
                    Page::Settings
                };
                self.attach(Link::Usb(usb), None, LinkState::Usb, page).await
            }
            Err(e) => {
                self.fail(e);
                self.disconnect();
            }
        }
    }

    async fn attach(&self, link: Link, sim: Option<Rc<RefCell<VirtualBoard>>>, state: LinkState, page: Page) {
        let generation = self.generation.get_value() + 1;
        self.generation.set_value(generation);
        let client = Rc::new(Client::new(link));
        self.game_frame.set(None);
        self.fx_preview.set(None);
        self.painting.set(None);
        self.selection.set(Vec::new());
        self.layer.set(0);
        let loaded = self.load(&client).await;
        if self.generation.get_value() != generation {
            return; // Another connection has been started meanwhile.
        }
        match loaded {
            Ok(()) => {
                self.client.set_value(Some(client.clone()));
                self.sim.set_value(sim);
                self.link.set(state);
                if self.in_recovery() {
                    self.page.set(Page::Firmware);
                    return;
                }
                self.page.set(page);
                self.poll(client, generation);
            }
            Err(e) => {
                self.fail(e.to_string());
                self.disconnect();
            }
        }
    }

    async fn load(&self, c: &Client<Link>) -> Result<(), Error> {
        let hello = c.hello().await?;
        let caps = c.capabilities().await?;
        let board = c.board(&caps).await?;
        if caps.features.has(Features::RECOVERY) {
            // Nothing else is there to load.
            self.calibration.set(Vec::new());
            self.analog.set(Vec::new());
            self.dirty.set(false);
            self.session.set(Some(Arc::new(Session { hello, caps, board })));
            return Ok(());
        }
        let settings = c.settings().await?;
        let profile = c.profile(&caps, settings.profile).await?;
        let mut lighting = [Lighting::default(); 2];
        let mut paint: [Vec<[u8; 3]>; 2] = Default::default();
        for (zone, leds) in [(Zone::PerKey, caps.per_key_leds), (Zone::Underglow, caps.underglow_leds)] {
            if leds > 0 {
                lighting[zone as usize] = c.lighting(zone).await?;
                if caps.features.has(Features::PAINT) {
                    paint[zone as usize] = c.paint(zone, leds).await?;
                }
            }
        }
        let names = if caps.features.has(Features::NAMES) { c.names(&caps).await? } else { Vec::new() };
        let indicators = if caps.features.has(Features::INDICATORS) { c.indicators().await? } else { Vec::new() };
        let mut fx = Vec::new();
        for slot in 0..caps.fx_slots {
            fx.push(c.fx(slot, caps.fx_max_len as usize).await?);
        }
        let calibration = c.calibration(&caps).await?;
        let mut curves = Vec::new();
        for slot in 0..caps.curves {
            curves.push(c.curve(slot).await?);
        }
        let layout = c.layout().await?;
        let analog = c.analog(caps.keys).await?;

        self.reported.set_value(Some((settings, lighting)));
        self.settings.set(settings);
        self.profile.set(profile);
        self.lighting.set(lighting);
        self.fx.set(fx);
        self.paint.set(paint);
        self.names.set(names);
        self.indicators.set(indicators);
        self.calibration.set(calibration);
        self.curves.set(curves);
        self.layout.set(layout);
        self.analog.set(analog);
        self.dirty.set(c.dirty());
        self.session.set(Some(Arc::new(Session { hello, caps, board })));
        if matches!(c.transport(), Link::Sim(_)) {
            self.set_demo_leds(self.demo_leds.get_untracked());
        }
        Ok(())
    }

    /// Back to the landing page, where the simulated board keeps running.
    pub fn disconnect(&self) {
        self.client.set_value(None);
        self.link.set(LinkState::Off);
        self.start_demo(Page::Landing);
    }

    /// The keyboard is gone. Right after saving it has only restarted, because
    /// it now is, or no longer is, a controller as well.
    fn lost(&self, why: &str) {
        let why = if self.in_recovery() { "The keyboard was unplugged." } else { why };
        if self.saved.get_value().is_some_and(|(at, _)| now() - at < 3000.0) {
            self.say("Saved. The keyboard restarts, so that the computer notices the controller.");
        } else {
            self.fail(why);
        }
        self.disconnect();
    }

    /// Live key data for as long as this connection lasts.
    fn poll(&self, client: Handle, generation: u32) {
        let app = *self;
        spawn_local(async move {
            let mut last = now();
            let mut failures = 0;
            let mut round = 0u32;
            while app.generation.get_value() == generation {
                if app.updating.with_untracked(|u| u.is_some()) {
                    // Leave the cable to the new firmware.
                    TimeoutFuture::new(100).await;
                    continue;
                }
                if let Some(sim) = app.sim.get_value() {
                    let ms = (now() - last) as u32;
                    last += ms as f64;
                    let mut sim = sim.borrow_mut();
                    sim.tick(ms);
                    let events = sim.take_events();
                    if !events.is_empty() && app.page.get_untracked() == Page::Test {
                        app.presses.update(|p| {
                            for (at, e) in events {
                                let at = at as f64;
                                match e {
                                    Event::Down(c) => note(p, c, at, true),
                                    Event::Up(c) => note(p, c, at, false),
                                    Event::System(c) => [true, false].into_iter().for_each(|d| note(p, c, at, d)),
                                }
                            }
                        });
                    }
                }
                round += 1;
                if round % 40 == 0 {
                    app.follow_keyboard(&client, generation).await;
                }
                let keys = app.session.with_untracked(|s| s.as_ref().map_or(0, |s| s.caps.keys));
                match client.analog(keys).await {
                    Ok(a) => {
                        failures = 0;
                        if app.generation.get_value() == generation && app.analog.with_untracked(|old| *old != a) {
                            app.analog.set(a);
                        }
                    }
                    Err(e) => {
                        failures += 1;
                        let gone = matches!(e, Error::Disconnected(_)) || failures > 3;
                        if gone && app.generation.get_value() == generation {
                            app.lost(&e.to_string());
                            return;
                        }
                    }
                }
                TimeoutFuture::new(12).await;
            }
        });
    }

    /// Keys on the keyboard itself can change profile, lights and Win lock.
    /// Show that, but never overwrite what is being edited here: only a value
    /// that differs from the last report is news.
    async fn follow_keyboard(&self, client: &Handle, generation: u32) {
        let zones = self.session.with_untracked(|s| s.as_ref().map(|s| s.zones()).unwrap_or_default());
        let Ok(settings) = client.settings().await else { return };
        let mut lighting = self.lighting.get_untracked();
        for zone in zones {
            let Ok(l) = client.lighting(zone).await else { return };
            lighting[zone as usize] = l;
        }
        if self.generation.get_value() != generation {
            return;
        }
        let old = self.reported.get_value();
        self.reported.set_value(Some((settings, lighting)));
        let Some((old_settings, old_lighting)) = old else { return };
        let mine = self.settings.get_untracked();
        if settings != old_settings && settings != mine {
            if settings.profile != mine.profile {
                let _ = self.load(client).await;
                return;
            }
            self.settings.set(settings);
        }
        if lighting != old_lighting && lighting != self.lighting.get_untracked() {
            self.lighting.set(lighting);
        }
        if client.dirty() != self.dirty.get_untracked() {
            self.dirty.set(client.dirty());
        }
    }

    // ---- requests ------------------------------------------------------

    pub fn client(&self) -> Option<Handle> {
        self.client.get_value()
    }

    /// Run a request in the background and report a failure to the user.
    pub fn send<F, Fut>(&self, request: F)
    where
        F: FnOnce(Handle) -> Fut + 'static,
        Fut: Future<Output = Result<(), Error>> + 'static,
    {
        let app = *self;
        let Some(client) = self.client() else { return };
        let turns = self.turns.get_value();
        spawn_local(async move {
            // Whole requests, not only packets: saving waits for a macro that
            // takes several of them.
            let _turn = turns.take().await;
            let result = request(client.clone()).await;
            if !app.client().is_some_and(|c| Rc::ptr_eq(&c, &client)) {
                // Disconnected meanwhile, which has been said.
                return;
            }
            if let Err(e) = result {
                app.fail(e.to_string());
                // Show what the keyboard really holds, not what we hoped for.
                let _ = app.load(&client).await;
            }
            app.dirty.set(client.dirty());
        });
    }

    fn send_and_reload<F, Fut>(&self, done: &'static str, request: F)
    where
        F: FnOnce(Handle) -> Fut + 'static,
        Fut: Future<Output = Result<(), Error>> + 'static,
    {
        let app = *self;
        self.busy.set(true);
        self.send(move |c| async move {
            let result = match request(c.clone()).await {
                Ok(()) => app.load(&c).await,
                e => e,
            };
            app.busy.set(false);
            if result.is_ok() {
                app.say(done);
            }
            result
        });
    }

    pub fn save(&self) {
        let app = *self;
        self.send(move |c| async move {
            c.save().await?;
            app.saved.set_value(Some((now(), app.page.get_untracked())));
            app.say("Saved to the keyboard");
            Ok(())
        });
    }
    pub fn discard(&self) {
        self.send_and_reload("Changes discarded", |c| async move { c.revert().await });
    }
    pub fn factory_reset(&self) {
        self.send_and_reload("Factory settings restored", |c| async move { c.factory_reset().await });
    }
    pub fn import(&self, profile: Profile) {
        let p = self.active_profile();
        self.send_and_reload("Profile imported", move |c| async move { c.write_profile(p, &profile).await });
    }
    pub fn select_profile(&self, profile: u8) {
        let settings = Settings { profile, ..self.settings.get_untracked() };
        self.send_and_reload("Profile switched", move |c| async move { c.set_settings(&settings).await });
    }

    pub fn edit_settings(&self, edit: impl FnOnce(&mut Settings)) {
        self.settings.update(edit);
        self.send_settings();
    }
    pub fn send_settings(&self) {
        let s = self.settings.get_untracked();
        self.send(move |c| async move { c.set_settings(&s).await });
    }

    pub fn set_keycode(&self, layer: u8, key: u8, code: u16) {
        let p = self.active_profile();
        self.profile.update(|p| {
            if let Some(c) = p.keymap.get_mut(layer as usize).and_then(|l| l.get_mut(key as usize)) {
                *c = code;
            }
        });
        self.send(move |c| async move { c.set_keycode(p, layer, key, code).await });
    }

    /// Change the selected keys on screen. `send_actuation` makes it real.
    pub fn edit_actuation(&self, edit: impl Fn(&mut Actuation)) {
        self.selection.with_untracked(|keys| {
            self.profile.update(|p| {
                for k in keys {
                    if let Some(a) = p.actuation.get_mut(*k as usize) {
                        edit(a);
                    }
                }
            })
        });
    }
    pub fn send_actuation(&self) {
        let (p, keys) = (self.active_profile(), self.selection.get_untracked());
        let table = self.profile.with_untracked(|p| p.actuation.clone());
        self.send(move |c| async move { c.set_actuation(p, &table, &keys).await });
    }

    pub fn set_advanced(&self, slot: u8, value: AdvancedKey) {
        let p = self.active_profile();
        self.profile.update(|p| p.advanced[slot as usize] = value);
        self.send(move |c| async move { c.set_advanced(p, slot, value).await });
    }

    pub fn set_pad(&self, key: u8, input: PadInput) {
        let p = self.active_profile();
        self.profile.update(|p| {
            if let Some(i) = p.pad.get_mut(key as usize) {
                *i = input;
            }
        });
        self.send(move |c| async move { c.set_pad(p, key, input).await });
    }
    pub fn pad_options(&self) -> PadOptions {
        self.profile.with(|p| p.pad_options.unwrap_or_default())
    }
    /// Change the options on screen. `send_pad_options` makes it real.
    pub fn edit_pad_options(&self, edit: impl FnMut(&mut PadOptions)) {
        self.profile.update(|p| p.pad_options.iter_mut().for_each(edit));
    }
    pub fn send_pad_options(&self) {
        let (p, options) = (self.active_profile(), untrack(|| self.pad_options()));
        self.send(move |c| async move { c.set_pad_options(p, options).await });
    }

    pub fn set_indicator(&self, kind: IndicatorKind, value: Indicator) {
        self.indicators.update(|i| {
            if let Some(i) = i.get_mut(kind as usize) {
                *i = value;
            }
        });
        self.send(move |c| async move { c.set_indicator(kind, value).await });
    }

    pub fn set_macro(&self, n: u8, mut steps: Vec<MacroStep>) {
        steps.retain(|s| *s != MacroStep::End);
        steps.resize(MACRO_STEPS, MacroStep::End);
        let p = self.active_profile();
        self.profile.update(|p| p.macros[n as usize] = steps.clone());
        self.send(move |c| async move { c.set_macro(p, n, &steps).await });
    }

    pub fn edit_lighting(&self, zone: Zone, edit: impl FnOnce(&mut Lighting)) {
        self.lighting.update(|l| edit(&mut l[zone as usize]));
    }
    pub fn send_lighting(&self, zone: Zone) {
        let l = self.lighting.get_untracked()[zone as usize];
        self.send(move |c| async move { c.set_lighting(zone, &l).await });
    }

    pub fn show_effect(&self, zone: Zone, effect: u8) {
        self.edit_lighting(zone, |l| (l.effect, l.on) = (effect, true));
        self.send_lighting(zone);
    }

    /// Give LEDs (sorted) one colour.
    pub fn paint_leds(&self, zone: Zone, leds: Vec<u8>, colour: [u8; 3]) {
        let z = zone as usize;
        if self.paint.with_untracked(|p| leds.iter().any(|l| p[z].get(*l as usize).is_some_and(|c| *c != colour))) {
            self.paint.update(|p| {
                leds.iter().for_each(|l| {
                    if let Some(c) = p[z].get_mut(*l as usize) {
                        *c = colour;
                    }
                })
            });
            let table = self.paint.with_untracked(|p| p[z].clone());
            self.send(move |c| async move { c.set_paint(zone, &table, &leds).await });
        }
        let light = self.lighting.get_untracked()[z];
        if light.effect != PAINTED || !light.on {
            self.show_effect(zone, PAINTED);
        }
    }

    pub fn set_name(&self, text: &str) {
        let (p, name) = (self.active_profile(), Name::new(text.trim()));
        self.names.update(|n| {
            if let Some(n) = n.get_mut(p as usize) {
                *n = name;
            }
        });
        self.send(move |c| async move { c.set_name(p, name).await });
    }

    /// Send new firmware. The keyboard checks it and restarts.
    pub fn install(&self, header: ImageHeader, image: Vec<u8>) {
        let app = *self;
        let Some(client) = self.client() else { return };
        self.updating.set(Some((INSTALLING, 0.0)));
        spawn_local(async move {
            let sent = |n: usize| app.updating.set(Some((INSTALLING, n as f64 / image.len() as f64)));
            let result = client.install(&header, &image, sent).await;
            app.updating.set(None);
            match result {
                Ok(()) if matches!(client.transport(), Link::Sim(_)) => {
                    let _ = app.load(&client).await;
                    app.say("Installed on the simulated board. A real one restarts now.");
                }
                Ok(()) => {
                    // The browser has not met the keyboard itself yet, only its
                    // boot loader.
                    app.say(if app.in_recovery() {
                        "Sent and checked. The keyboard installs it now. Leave it plugged in for a minute, then choose Connect keyboard."
                    } else {
                        "Sent and checked. The keyboard installs it now. Leave it plugged in, it connects again within a minute."
                    });
                    app.disconnect();
                }
                Err(e) => app.fail(format!("{e} The firmware was not changed.")),
            }
        });
    }

    /// Leave the recovery mode with whatever firmware is there.
    pub fn start_firmware(&self) {
        let app = *self;
        self.send(move |c| async move {
            c.reboot().await?;
            app.say("The keyboard restarts. If it has no firmware that works, it comes back in recovery mode.");
            app.disconnect();
            Ok(())
        });
    }

    pub fn read_manual(&self, chapter: &str) {
        self.chapter.set(chapter.into());
        self.page.set(Page::Manual);
    }

    pub fn upload_fx(&self, zone: Zone, slot: u8, code: Vec<u8>) {
        let app = *self;
        self.send(move |c| async move {
            c.upload_fx(slot, &code).await?;
            app.fx.update(|f| f[slot as usize] = code);
            app.edit_lighting(zone, |l| l.effect = CUSTOM_EFFECT + slot);
            let l = app.lighting.get_untracked()[zone as usize];
            c.set_lighting(zone, &l).await?;
            app.say(format!("Stored as effect {}", slot + 1));
            Ok(())
        });
    }

    pub fn set_layout(&self, group: u8, choice: u8) {
        self.layout.update(|l| l[group as usize] = choice);
        self.selection.set(Vec::new());
        self.send(move |c| async move { c.set_layout(group, choice).await });
    }

    pub fn set_calibration(&self, table: Vec<Calibration>) {
        self.calibration.set(table.clone());
        self.send(move |c| async move { c.set_calibration(&table).await });
    }
    pub fn set_curve(&self, slot: u8, curve: Curve) {
        self.curves.update(|c| c[slot as usize] = curve);
        self.send(move |c| async move { c.set_curve(slot, &curve).await });
    }

    // ---- demo ----------------------------------------------------------

    pub fn is_demo(&self) -> bool {
        self.link.get() == LinkState::Demo
    }
    pub fn sim_press(&self, key: u8, depth: f32) {
        if let Some(sim) = self.sim.get_value() {
            sim.borrow_mut().press(key, depth);
        }
    }
    pub fn sim_release_all(&self) {
        if let Some(sim) = self.sim.get_value() {
            sim.borrow_mut().release_all();
        }
    }
    /// Show how the page looks for a keyboard with other LEDs.
    pub fn set_demo_leds(&self, (per_key, underglow): (bool, bool)) {
        self.demo_leds.set((per_key, underglow));
        self.session.update(|s| {
            if let Some(s) = s {
                let s = Arc::make_mut(s);
                s.caps.per_key_leds = if per_key { s.caps.keys } else { 0 };
                s.caps.underglow_leds = if underglow { s.board.underglow.len() as u8 } else { 0 };
            }
        });
        if !per_key && !underglow && self.page.get_untracked() == Page::Lighting {
            self.page.set(Page::Keys);
        }
    }
}

fn empty_session() -> Session {
    Session {
        hello: Hello { protocol: 0, firmware: [0; 3], mcu: Mcu::Other },
        caps: Capabilities {
            features: Features(0),
            polling: PollingRates(0),
            keys: 0,
            layers: 0,
            profiles: 0,
            advanced_slots: 0,
            macros: 0,
            curves: 0,
            per_key_leds: 0,
            underglow_leds: 0,
            effects: 0,
            fx_slots: 0,
            fx_max_len: 0,
            adc_bits: 0,
            scan_hz: 0,
            descriptor_len: 0,
        },
        board: Board::default(),
    }
}

pub fn now() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}

/// Leave for the landing page when the keyboard is unplugged, and pick up a
/// known one when it is plugged in.
pub fn watch_usb(app: App) {
    let Some(hid) = link::hid() else { return };
    let unplugged = Closure::<dyn FnMut(web_sys::HidConnectionEvent)>::new(move |e: web_sys::HidConnectionEvent| {
        let ours = app.client().is_some_and(|c| match c.transport() {
            Link::Usb(usb) => usb.device == e.device(),
            Link::Sim(_) => false,
        });
        if ours {
            app.lost("The keyboard was unplugged. Unsaved changes are gone.");
        }
    });
    let plugged = Closure::<dyn FnMut(web_sys::HidConnectionEvent)>::new(move |_| {
        if app.page.get_untracked() == Page::Landing {
            app.reconnect_remembered();
        }
    });
    hid.set_ondisconnect(Some(unplugged.as_ref().unchecked_ref()));
    hid.set_onconnect(Some(plugged.as_ref().unchecked_ref()));
    unplugged.forget();
    plugged.forget();
}
