//! New firmware over the same connection as everything else.

use crate::state::use_app;
use heh_protocol::{update::crc32, Features, ImageHeader, Name, Reader, Wire};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

/// Check a file before anything is sent.
pub fn open(file: &[u8], board: &str) -> Result<(ImageHeader, Vec<u8>), String> {
    let header = ImageHeader::read(&mut Reader::new(file)).ok_or("This is not a firmware file for this page.")?;
    let image = &file[ImageHeader::SIZE..];
    if header.board != Name::new(board) {
        return Err(format!("This firmware is for {}, not for {board}.", header.board.as_str()));
    }
    if image.is_empty() || image.len() != header.len as usize || crc32(image) != header.crc {
        return Err("The firmware file is incomplete or damaged. Download it again.".into());
    }
    Ok((header, image.to_vec()))
}

pub fn version([a, b, c]: [u8; 3]) -> String {
    format!("{a}.{b}.{c}")
}

/// A file next to the page. `None` if it is not there.
pub async fn beside(name: &str) -> Option<Vec<u8>> {
    let answer = JsFuture::from(window().fetch_with_str(&format!("firmware/{}", name.to_lowercase()))).await.ok()?;
    let answer = answer.dyn_into::<web_sys::Response>().ok().filter(|a| a.ok())?;
    let bytes = JsFuture::from(answer.array_buffer().ok()?).await.ok()?;
    Some(js_sys::Uint8Array::new(&bytes).to_vec())
}

pub type Firmware = (ImageHeader, Vec<u8>);

/// Lets the user choose a file for this board.
#[component]
pub fn Choose(
    label: &'static str,
    #[prop(into)] board: Signal<String>,
    #[prop(into)] set: Callback<Firmware>,
) -> impl IntoView {
    let app = use_app();
    let choose = move |e: leptos::ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
        input.set_value("");
        spawn_local(async move {
            let bytes = JsFuture::from(file.array_buffer()).await.map(|b| js_sys::Uint8Array::new(&b).to_vec());
            let board = board.get_untracked();
            match bytes.map_err(|_| "The file could not be read.".into()).and_then(|b| open(&b, &board)) {
                Ok(found) => set.run(found),
                Err(e) => app.fail(e),
            }
        });
    };
    view! {
        <label class="button">
            {label}
            <input type="file" accept=".heh" on:change=choose />
        </label>
    }
}

/// New firmware through the USB cable that is plugged in anyway.
#[component]
pub fn Update() -> impl IntoView {
    let app = use_app();
    let ready = RwSignal::new(None::<Firmware>);
    let beside_page = RwSignal::new(None::<Firmware>);
    let board =
        Signal::derive(move || app.session.with(|s| s.as_ref().map(|s| s.board.name.clone()).unwrap_or_default()));
    let installed = app.session.with_untracked(|s| s.as_ref().map(|s| s.hello.firmware).unwrap_or_default());
    spawn_local(async move {
        let name = board.get_untracked();
        let found = beside(&format!("{name}.heh")).await.and_then(|f| open(&f, &name).ok());
        beside_page.try_set(found);
    });
    let practise = move |_| {
        let image: Vec<u8> = (0..30_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        let [a, b, c] = installed;
        let header = ImageHeader {
            board: Name::new(&board.get_untracked()),
            version: [a, b.wrapping_add(1), c],
            len: image.len() as u32,
            crc: crc32(&image),
        };
        ready.set(Some((header, image)));
    };
    let install = move |_| {
        if let Some((header, image)) = ready.get_untracked() {
            ready.set(None);
            app.install(header, image);
        }
    };
    let news = move || {
        beside_page.with(|f| f.as_ref().map(|f| f.0.version)).map(|v| {
            if v > installed {
                let take = move |_| ready.set(beside_page.get_untracked());
                let label = format!("Install version {}", version(v));
                view! { <button type="button" class="primary" on:click=take>{label}</button> }.into_any()
            } else {
                view! { <p class="hint">"This is the newest version."</p> }.into_any()
            }
        })
    };
    let found = move || {
        ready.with(|r| r.as_ref().map(|(h, _)| *h)).map(|h| {
            let age = match h.version.cmp(&installed) {
                std::cmp::Ordering::Less => ", which is newer",
                std::cmp::Ordering::Equal => ", which is the same",
                std::cmp::Ordering::Greater => "",
            };
            let text = format!(
                "Version {}, {} KB. Installed is {}{age}.",
                version(h.version),
                h.len.div_ceil(1024),
                version(installed)
            );
            view! {
                <p class="spaced">{text}</p>
                <Show when=move || app.dirty.get()>
                    <p class="warning">"The keyboard restarts, and changes that are not saved are lost."</p>
                </Show>
                <div class="tools">
                    <button type="button" class="primary" on:click=install>"Install"</button>
                    <button type="button" class="quiet" on:click=move |_| ready.set(None)>"Cancel"</button>
                </div>
            }
        })
    };
    view! {
        <p>{format!("Version {} is installed.", version(installed))}</p>
        <Show when=move || app.has(Features::UPDATE)>
            <div class="tools">
                {news}
                <Choose label="Choose a file" board=board set=Callback::new(move |f| ready.set(Some(f))) />
                <Show when=move || app.is_demo()>
                    <button type="button" on:click=practise>"Try it with a pretend update"</button>
                </Show>
            </div>
            {found}
            <ul class="plain">
                <li>"Your settings and the calibration stay."</li>
                <li>"The keyboard checks the file, restarts and installs it. That takes up to a minute."</li>
                <li>"The keyboard cannot tell who made a file. Only use files from a maker you trust."</li>
            </ul>
        </Show>
        <Show when=move || app.has(Features::BOOTLOADER) && !app.has(Features::UPDATE)>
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
    }
}

/// A keyboard whose boot loader waits for firmware.
#[component]
pub fn Recovery() -> impl IntoView {
    let app = use_app();
    let board =
        Signal::derive(move || app.session.with(|s| s.as_ref().map(|s| s.board.name.clone()).unwrap_or_default()));
    // `None` while it loads.
    let file = RwSignal::new(None::<Option<Firmware>>);
    spawn_local(async move {
        let name = board.get_untracked();
        let found = beside(&format!("{name}.heh")).await.and_then(|f| open(&f, &name).ok());
        file.try_update(|f| f.get_or_insert(found).is_some());
    });
    let install = move |_| {
        if let Some(Some((header, image))) = file.get_untracked() {
            app.install(header, image);
        }
    };
    let chosen = move || {
        file.with(|f| f.as_ref().map(|f| f.as_ref().map(|(h, _)| version(h.version)))).map(|v| match v {
            Some(v) => {
                view! { <button type="button" class="primary" on:click=install>{format!("Install version {v}")}</button> }
                    .into_any()
            }
            None => view! { <p class="hint">"This copy of the page has no firmware next to it."</p> }.into_any(),
        })
    };
    view! {
        <h2>{move || format!("Your {} is in recovery mode", board.get())}</h2>
        <p>"It waits for firmware and types nothing until then. It needs no other cable and no tool."</p>
        <div class="tools">
            {chosen}
            <Choose label="Choose a file" board=board set=Callback::new(move |f| file.set(Some(Some(f)))) />
            <button type="button" class="quiet" on:click=move |_| app.start_firmware()>"Start without installing"</button>
        </div>
        <ul class="plain">
            <li>"Your settings and the calibration stay."</li>
            <li>"The keyboard checks the file, restarts and installs it. That takes up to a minute."</li>
            <li>"If the plug comes out on the way, plug it in again and start over."</li>
        </ul>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heh_protocol::Writer;

    #[test]
    fn only_whole_files_for_this_board_are_sent() {
        let image = vec![7; 300];
        let header = ImageHeader { board: Name::new("HEH87"), version: [1, 0, 0], len: 300, crc: crc32(&image) };
        let mut file = vec![0; ImageHeader::SIZE];
        header.write(&mut Writer::new(&mut file));
        file.extend(&image);
        assert_eq!(open(&file, "HEH87"), Ok((header, image)));
        assert!(open(&file, "Other").unwrap_err().contains("HEH87"));
        for n in 0..file.len() {
            assert!(open(&file[..n], "HEH87").is_err(), "cut at {n}");
        }
        file[100] ^= 1;
        assert!(open(&file, "HEH87").is_err());
        assert!(open(&[0; 400], "HEH87").is_err());
    }
}
