use super::{share::Share, update::Update};
use crate::{
    state::use_app,
    ui::{
        picture::{Bottom, DeadZones, Drift, Noise, Polling, Rollover, WinLock},
        Range, Segmented, Toggle,
    },
};
use heh_client::Profile;
use heh_protocol::*;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::{spawn_local, JsFuture};

/// Exported profile. Tables are stored in wire form, which is versioned with
/// the protocol; `board` and the sizes guard against mixing keyboards.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    protocol: u16,
    board: String,
    keymap: Vec<Vec<u16>>,
    actuation: Vec<Vec<u8>>,
    advanced: Vec<Vec<u8>>,
    macros: Vec<Vec<Vec<u8>>>,
    /// Missing in files from older versions.
    #[serde(default)]
    pad: Vec<Vec<u8>>,
    #[serde(default)]
    pad_options: Option<Vec<u8>>,
}

const WIN_LOCK_HELP: &str = "To switch this while playing, assign \"Win lock\" to a key on the Keys page.";
const FORMAT: &str = "heh-profile";

pub fn pack<T: Wire>(items: &[T]) -> Vec<Vec<u8>> {
    items
        .iter()
        .map(|i| {
            let mut b = vec![0; T::SIZE];
            i.write(&mut Writer::new(&mut b));
            b
        })
        .collect()
}

fn unpack<T: Wire>(items: &[Vec<u8>]) -> Option<Vec<T>> {
    items.iter().map(|b| if b.len() == T::SIZE { T::read(&mut Reader::new(b)) } else { None }).collect()
}

fn export(board: &str, p: &Profile) -> String {
    let file = File {
        format: FORMAT.into(),
        protocol: PROTOCOL_VERSION,
        board: board.into(),
        keymap: p.keymap.clone(),
        actuation: pack(&p.actuation),
        advanced: pack(&p.advanced),
        macros: p.macros.iter().map(|m| pack(m)).collect(),
        pad: pack(&p.pad),
        pad_options: p.pad_options.and_then(|o| pack(&[o]).pop()),
    };
    serde_json::to_string(&file).unwrap_or_default()
}

fn import(text: &str, board: &str, like: &Profile) -> Result<Profile, String> {
    let file: File = serde_json::from_str(text).map_err(|e| format!("This is not a profile file: {e}"))?;
    if file.format != FORMAT || file.protocol != PROTOCOL_VERSION {
        return Err("This profile comes from another version and cannot be read.".into());
    }
    if file.board != board {
        return Err(format!("This profile is for {}, not for {board}.", file.board));
    }
    let read = || {
        Some(Profile {
            keymap: file.keymap.clone(),
            actuation: unpack(&file.actuation)?,
            advanced: unpack(&file.advanced)?,
            macros: file.macros.iter().map(|m| unpack(m)).collect::<Option<_>>()?,
            pad: unpack(&file.pad)?,
            pad_options: match &file.pad_options {
                Some(o) => Some(unpack(std::slice::from_ref(o))?.pop()?),
                None => None,
            },
        })
    };
    let mut p = read().ok_or("The profile file is damaged.")?;
    let sizes = |p: &Profile| {
        (
            p.keymap.iter().map(Vec::len).collect::<Vec<_>>(),
            p.actuation.len(),
            p.advanced.len(),
            p.macros.iter().map(Vec::len).collect::<Vec<_>>(),
        )
    };
    if sizes(&p) != sizes(like) {
        return Err("The profile has a different number of keys or layers than this keyboard.".into());
    }
    if p.pad.len() != like.pad.len() || like.pad_options.is_none() {
        (p.pad, p.pad_options) = (Vec::new(), None);
    }
    Ok(p)
}

pub fn download(name: &str, text: &str) -> Result<(), JsValue> {
    let blob = web_sys::Blob::new_with_str_sequence(&js_sys::Array::of1(&text.into()).unchecked_into())?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let a: web_sys::HtmlAnchorElement = document().create_element("a")?.unchecked_into();
    a.set_href(&url);
    a.set_download(name);
    a.click();
    web_sys::Url::revoke_object_url(&url)
}

#[component]
pub fn Settings() -> impl IntoView {
    let app = use_app();
    let s = move || app.settings.get();
    let send = Callback::new(move |()| app.send_settings());
    let um = |v: f64| (v * 1000.0).round() as u16;
    let rates = move || {
        let has = app.session().caps.polling;
        PollingRate::ALL
            .iter()
            .filter(|r| has.has(r.flag()))
            .map(|r| (*r as u8, format!("{} kHz", r.hz() / 1000)))
            .collect::<Vec<_>>()
    };
    let load = move |e: leptos::ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
        input.set_value("");
        spawn_local(async move {
            let text = JsFuture::from(file.text()).await.map(|t| t.as_string().unwrap_or_default());
            let name = app.session.with_untracked(|s| s.as_ref().map(|s| s.board.name.clone()).unwrap_or_default());
            let like = app.profile.get_untracked();
            match text.map_err(|_| "The file could not be read.".to_string()).and_then(|t| import(&t, &name, &like)) {
                Ok(p) => app.import(p),
                Err(e) => app.fail(e),
            }
        });
    };
    let sure = RwSignal::new(false);
    let facts = move || {
        let s = app.session();
        let [a, b, c] = s.hello.firmware;
        let lights = match (s.caps.per_key_leds, s.caps.underglow_leds) {
            (0, 0) => "None".to_string(),
            (k, 0) => format!("{k} per-key"),
            (0, u) => format!("{u} underglow"),
            (k, u) => format!("{k} per-key, {u} underglow"),
        };
        [
            ("Controller", s.hello.mcu.name().to_string()),
            ("Firmware", format!("{a}.{b}.{c}")),
            ("Sensors", s.caps.keys.to_string()),
            ("Scan rate", format!("{:.0} kHz", s.caps.scan_hz as f64 / 1000.0)),
            ("Converter", format!("{} bit", s.caps.adc_bits)),
            ("LEDs", lights),
            ("Layers", s.caps.layers.to_string()),
        ]
        .into_iter()
        .map(|(k, v)| view! { <dt>{k}</dt><dd>{v}</dd> })
        .collect_view()
    };
    view! {
            <section class="panel two">
                <div>
                    <h2>"Speed"</h2>
                    <div class="pictured"><Polling khz=Signal::derive(move || s().polling.hz() as u16 / 1000) /><div><div class="row">
                        <span>"Polling rate"</span>
                        <Segmented
                            label="Polling rate"
                            options=Signal::derive(rates)
                            value=Signal::derive(move || s().polling as u8)
                            set=Callback::new(move |r| {
                                if let Some(polling) = PollingRate::from_u8(r) {
                                    app.edit_settings(|s| s.polling = polling)
                                }
                            })
                        />
                    </div>
                    <p class="hint">"How often the computer is told about key changes. 8 kHz costs more processor time in games."</p></div></div>
                    <Show when=move || app.has(Features::NKRO)>
                        <div class="pictured"><Rollover all=Signal::derive(move || s().nkro) /><div><Toggle
                            label="N-key rollover"
                            help="Any number of keys at once. Turn off for old BIOS menus and consoles, which accept six."
                            on=Signal::derive(move || s().nkro)
                            set=Callback::new(move |on| app.edit_settings(|s| s.nkro = on))
                        />
    </div></div>                </Show>
                    <div class="pictured"><WinLock on=Signal::derive(move || s().win_lock) /><div><Toggle
                        label="Lock the Windows key"
                        help=WIN_LOCK_HELP
                        on=Signal::derive(move || s().win_lock)
                        set=Callback::new(move |on| app.edit_settings(|s| s.win_lock = on))
                    />
    </div></div>                <h2>"Sensors"</h2>
                    <div class="pictured"><Noise filter=Signal::derive(move || s().filter) /><div><div class="row">
                        <span>"Noise filter"</span>
                        <Segmented
                            label="Noise filter"
                            options=Signal::derive(|| {
                                ["Off", "Low", "Medium", "High"].iter().enumerate().map(|(i, n)| (i as u8, n.to_string())).collect()
                            })
                            value=Signal::derive(move || s().filter as u8)
                            set=Callback::new(move |f| {
                                if let Some(filter) = FilterStrength::from_u8(f) {
                                    app.edit_settings(|s| s.filter = filter)
                                }
                            })
                        />
                    </div>
                    <p class="hint">"Steadies a key that is held still. Real movement passes straight through."</p></div></div>
                    <div class="pictured"><DeadZones
                        first_um=Signal::derive(move || s().top_deadzone_um)
                        last_um=Signal::derive(move || s().bottom_deadzone_um)
                        travel_um=Signal::derive(move || app.max_travel())
                    /><div><Range
                        label="Ignore the first"
                        value=Signal::derive(move || s().top_deadzone_um as f64 / 1000.0)
                        max=Signal::derive(|| 0.5)
                        step=0.01
                        digits=2
                        unit="mm"
                        on_input=Callback::new(move |v| app.settings.update(|s| s.top_deadzone_um = um(v)))
                        on_change=send
                    />
                    <Range
                        label="Ignore the last"
                        value=Signal::derive(move || s().bottom_deadzone_um as f64 / 1000.0)
                        max=Signal::derive(|| 0.5)
                        step=0.01
                        digits=2
                        unit="mm"
                        on_input=Callback::new(move |v| app.settings.update(|s| s.bottom_deadzone_um = um(v)))
                        on_change=send
                    />
    </div></div>                <Show when=move || app.has(Features::TEMP_COMP)>
                        <div class="pictured"><Drift on=Signal::derive(move || s().temp_comp) /><div><Toggle
                            label="Follow temperature"
                            help="Corrects the slow drift of magnets and sensors while keys are released."
                            on=Signal::derive(move || s().temp_comp)
                            set=Callback::new(move |on| app.edit_settings(|s| s.temp_comp = on))
                        />
    </div></div>                </Show>
                    <div class="pictured"><Bottom on=Signal::derive(move || s().auto_calibrate) /><div><Toggle
                        label="Keep learning the bottom"
                        help="If a key goes deeper than during calibration, use that as its bottom."
                        on=Signal::derive(move || s().auto_calibrate)
                        set=Callback::new(move |on| app.edit_settings(|s| s.auto_calibrate = on))
                    />
    </div></div>                <Show when=move || !app.session().zones().is_empty()>
                        <Range
                            label="Lights off after (0 = never)"
                            value=Signal::derive(move || s().led_timeout_min as f64)
                            max=Signal::derive(|| 60.0)
                            step=1.0
                            unit="min"
                            on_input=Callback::new(move |v| app.settings.update(|s| s.led_timeout_min = v as u8))
                            on_change=send
                        />
                    </Show>
                </div>
                <div>
                    <h2>"This profile"</h2>
                    <Show when=move || app.has(Features::NAMES)>
                        <label class="row">
                            "Name"
                            <input
                                type="text"
                                maxlength=Name::SIZE
                                prop:value=move || app.profile_name(app.settings.get().profile).unwrap_or_default()
                                on:change=move |e| app.set_name(&event_target_value(&e))
                            />
                        </label>
                    </Show>
                    <div class="tools">
                        <button
                            type="button"
                            on:click=move |_| {
                                let board = app.session().board.name.clone();
                                let text = app.profile.with_untracked(|p| export(&board, p));
                                let name = format!("{}-profile-{}.json", board.to_lowercase(), app.active_profile() + 1);
                                if download(&name, &text).is_err() {
                                    app.fail("The browser blocked the download.");
                                }
                            }
                        >
                            "Export"
                        </button>
                        <label class="button">
                            "Import"
                            <input type="file" accept="application/json,.json" on:change=load />
                        </label>
                    </div>
                    <p class="hint">"Keys, actuation, key behaviour and macros as a file."</p>
                    <Share />
                    <h2>"Keyboard"</h2>
                    <dl class="facts">{facts}</dl>
                    <Show when=move || app.has(Features::UPDATE)>
                        <Update />
                    </Show>
                    <Show when=move || app.has(Features::BOOTLOADER) && !app.is_demo()>
                        <button
                            type="button"
                            on:click=move |_| {
                                app.send(move |c| async move {
                                    c.bootloader().await?;
                                    app.say("The keyboard is now waiting for new firmware");
                                    Ok(())
                                })
                            }
                        >
                            "Start firmware update mode"
                        </button>
                    </Show>
                    <h2>"Start over"</h2>
                    <p class="hint">"Restores every setting of all profiles. Calibration is kept."</p>
                    <Show
                        when=move || sure.get()
                        fallback=move || view! { <button type="button" on:click=move |_| sure.set(true)>"Factory reset"</button> }
                    >
                        <div class="tools">
                            <button
                                type="button"
                                class="danger"
                                on:click=move |_| {
                                    sure.set(false);
                                    app.factory_reset();
                                }
                            >
                                "Erase all profiles"
                            </button>
                            <button type="button" class="quiet" on:click=move |_| sure.set(false)>"Keep them"</button>
                        </div>
                    </Show>
                </div>
            </section>
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile {
            keymap: vec![vec![4, 5, 0x4104]; 2],
            actuation: vec![Actuation::default(); 3],
            advanced: vec![AdvancedKey { layer: 0, key: 1, kind: AdvancedKind::Toggle { code: 4, term_ms: 9 } }],
            macros: vec![vec![MacroStep::Tap(4), MacroStep::End]],
            pad: vec![PadInput::A, PadInput::None, PadInput::LeftTrigger],
            pad_options: Some(PadOptions::default()),
        }
    }

    #[test]
    fn export_round_trips_and_rejects_strangers() {
        let p = profile();
        let text = export("HEH87", &p);
        assert_eq!(import(&text, "HEH87", &p), Ok(p.clone()));
        assert!(import(&text, "Other", &p).unwrap_err().contains("HEH87"));
        let mut bigger = p.clone();
        bigger.actuation.push(Actuation::default());
        assert!(import(&text, "HEH87", &bigger).is_err());
        assert!(import("{}", "HEH87", &p).is_err());
    }
}
