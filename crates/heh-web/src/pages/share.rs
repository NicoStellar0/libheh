//! A profile as a link. The link itself carries the settings, so there is no
//! server to store them and nobody to ask for them.

use super::settings::pack;
use crate::state::use_app;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use heh_client::Profile;
use heh_protocol::*;
use leptos::prelude::*;
use miniz_oxide::{deflate::compress_to_vec, inflate::decompress_to_vec_with_limit};
use wasm_bindgen_futures::{spawn_local, JsFuture};

/// Part of the address in front of the code.
pub const SHARED: &str = "#profile=";
/// Protocol version, board name, tables, CRC-16.
const FRAME: usize = 2 + Name::SIZE + 2;
/// No keyboard comes close. Stops a crafted link from filling the memory.
const LARGEST: usize = 1 << 18;

fn tables(p: &Profile) -> Vec<u8> {
    let mut out: Vec<u8> = p.keymap.iter().flatten().flat_map(|c| c.to_le_bytes()).collect();
    out.extend(pack(&p.actuation).concat());
    out.extend(pack(&p.advanced).concat());
    p.macros.iter().for_each(|m| out.extend(pack(m).concat()));
    out
}

/// Comes after the tables, and is missing in links from older versions.
fn controller(p: &Profile) -> Vec<u8> {
    let options = p.pad_options.map(|o| pack(&[o]).concat()).unwrap_or_default();
    [options, pack(&p.pad).concat()].concat()
}

pub fn encode(board: &str, p: &Profile) -> String {
    let mut raw = PROTOCOL_VERSION.to_le_bytes().to_vec();
    raw.extend(Name::new(board).0);
    raw.extend(tables(p));
    raw.extend(controller(p));
    raw.extend(crc16(&raw).to_le_bytes());
    URL_SAFE_NO_PAD.encode(compress_to_vec(&raw, 9))
}

/// Read a code or a whole link. `like` tells how large each table has to be.
pub fn decode(text: &str, board: &str, like: &Profile) -> Result<Profile, String> {
    const BROKEN: &str = "This link is incomplete or damaged. Copy all of it.";
    // Messengers break long links into lines.
    let text: String = text.split_whitespace().collect();
    let code = text.rsplit_once(SHARED).map_or(text.as_str(), |(_, code)| code);
    let raw = URL_SAFE_NO_PAD.decode(code).ok();
    let raw = raw.and_then(|z| decompress_to_vec_with_limit(&z, LARGEST).ok()).filter(|r| r.len() > FRAME);
    let raw = raw.ok_or(BROKEN)?;
    let (body, crc) = raw.split_at(raw.len() - 2);
    if crc != crc16(body).to_le_bytes() {
        return Err(BROKEN.into());
    }
    let r = &mut Reader::new(body);
    if r.u16() != Some(PROTOCOL_VERSION) {
        return Err("This link comes from another version and cannot be read.".into());
    }
    let from = Name::read(r).ok_or(BROKEN)?;
    if from != Name::new(board) {
        return Err(format!("These settings are for {}, not for {board}.", from.as_str()));
    }
    let keys = like.actuation.len();
    let has_pad = r.remaining() == tables(like).len() + PadOptions::SIZE + keys;
    if r.remaining() != tables(like).len() && !has_pad {
        return Err("These settings are for a different number of keys or layers than this keyboard has.".into());
    }
    fn list<T: Wire>(r: &mut Reader, n: usize) -> Option<Vec<T>> {
        (0..n).map(|_| T::read(r)).collect()
    }
    let mut read = || {
        Some(Profile {
            keymap: like.keymap.iter().map(|l| l.iter().map(|_| r.u16()).collect()).collect::<Option<_>>()?,
            actuation: list(r, like.actuation.len())?,
            advanced: list(r, like.advanced.len())?,
            macros: like.macros.iter().map(|m| list(r, m.len())).collect::<Option<_>>()?,
            pad_options: if has_pad { Some(PadOptions::read(r)?) } else { None },
            pad: if has_pad { list(r, keys)? } else { Vec::new() },
        })
        .map(|p| if like.pad_options.is_some() { p } else { Profile { pad: Vec::new(), pad_options: None, ..p } })
    };
    read().ok_or(BROKEN.into())
}

#[component]
pub fn Share() -> impl IntoView {
    let app = use_app();
    // Shown to copy by hand where the browser does not allow it.
    let link = RwSignal::new(None::<String>);
    let copy = move |_| {
        let page = window().location().href().unwrap_or_default();
        let page = page.split('#').next().unwrap_or_default();
        let code = app.profile.with_untracked(|p| encode(&app.session().board.name, p));
        let text = format!("{page}{SHARED}{code}");
        spawn_local(async move {
            let secure = window().is_secure_context();
            if secure && JsFuture::from(window().navigator().clipboard().write_text(&text)).await.is_ok() {
                link.set(None);
                app.say("Link copied");
            } else {
                link.set(Some(text));
            }
        });
    };
    let load = move |_| {
        let board = app.session().board.name.clone();
        let like = app.profile.get_untracked();
        match app.shared.with_untracked(|s| decode(s, &board, &like)) {
            Ok(p) => {
                app.shared.set(String::new());
                app.import(p);
            }
            Err(e) => app.fail(e),
        }
    };
    let waiting = move || app.shared.with(|s| !s.trim().is_empty());
    view! {
        <h3>"Share it as a link"</h3>
        <div class="tools">
            <button type="button" on:click=copy>"Copy link"</button>
        </div>
        <p class="hint">"The link holds the settings themselves. Macros are part of it, so leave out passwords."</p>
        {move || {
            link.get()
                .map(|l| {
                    view! {
                        <label class="field">
                            "The browser did not allow copying. Select this and copy it:"
                            <input type="text" readonly prop:value=l />
                        </label>
                    }
                })
        }}
        <label class="field spaced">
            "Link from somebody else"
            <input
                type="text"
                placeholder="Paste it here"
                prop:value=app.shared
                on:input=move |e| app.shared.set(event_target_value(&e))
            />
        </label>
        <Show when=waiting>
            <div class="tools">
                <button type="button" class="primary" on:click=load>"Load into this profile"</button>
                <button type="button" class="quiet" on:click=move |_| app.shared.set(String::new())>"Forget it"</button>
            </div>
            <Show when=move || app.is_demo()>
                <p class="hint">"This is the demo: try the settings here, or connect your keyboard first to load them there."</p>
            </Show>
        </Show>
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
            macros: vec![vec![MacroStep::Tap(4), MacroStep::Repeat(3)]],
            pad: vec![PadInput::A, PadInput::None, PadInput::LeftTrigger],
            pad_options: Some(PadOptions { on: true, ..Default::default() }),
        }
    }

    #[test]
    fn links_with_and_without_a_controller_fit_any_keyboard() {
        let new = profile();
        let old = Profile { pad: Vec::new(), pad_options: None, ..new.clone() };
        for like in [&new, &old] {
            assert_eq!(decode(&encode("X", &old), "X", like), Ok(old.clone()));
        }
        assert_eq!(decode(&encode("X", &new), "X", &old), Ok(old.clone()));
    }

    #[test]
    fn links_round_trip_and_damage_is_noticed() {
        let p = profile();
        let code = encode("HEH87", &p);
        assert!(code.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')));
        assert_eq!(decode(&code, "HEH87", &p), Ok(p.clone()));
        let (a, b) = code.split_at(20);
        assert_eq!(decode(&format!(" https://x.org/y{SHARED}{a}\n{b} "), "HEH87", &p), Ok(p.clone()));

        assert!(decode(&code, "Other", &p).unwrap_err().contains("HEH87"));
        let mut bigger = p.clone();
        bigger.actuation.push(Actuation::default());
        assert!(decode(&code, "HEH87", &bigger).unwrap_err().contains("number"));
        for n in 0..code.len() {
            assert!(decode(&code[..n], "HEH87", &p).is_err(), "cut at {n}");
        }
        for text in ["", "#profile=", "hello there", "ÄÖ"] {
            assert!(decode(text, "HEH87", &p).is_err());
        }
        let bomb = URL_SAFE_NO_PAD.encode(compress_to_vec(&vec![0; LARGEST * 4], 9));
        assert!(decode(&bomb, "HEH87", &p).is_err());
    }
}
