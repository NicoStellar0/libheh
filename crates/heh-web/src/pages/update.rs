//! New firmware over the same connection as everything else.

use crate::state::use_app;
use heh_protocol::{update::crc32, ImageHeader, Name, Reader, Wire};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

/// Check a file before anything is sent.
fn open(file: &[u8], board: &str) -> Result<(ImageHeader, Vec<u8>), String> {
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

fn version([a, b, c]: [u8; 3]) -> String {
    format!("{a}.{b}.{c}")
}

#[component]
pub fn Update() -> impl IntoView {
    let app = use_app();
    let ready = RwSignal::new(None::<(ImageHeader, Vec<u8>)>);
    let board = move || app.session.with_untracked(|s| s.as_ref().map(|s| s.board.name.clone()).unwrap_or_default());
    let choose = move |e: leptos::ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
        input.set_value("");
        spawn_local(async move {
            let bytes = JsFuture::from(file.array_buffer()).await.map(|b| js_sys::Uint8Array::new(&b).to_vec());
            match bytes.map_err(|_| "The file could not be read.".into()).and_then(|b| open(&b, &board())) {
                Ok(found) => ready.set(Some(found)),
                Err(e) => app.fail(e),
            }
        });
    };
    let practise = move |_| {
        let image: Vec<u8> = (0..30_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        let [a, b, c] = app.session().hello.firmware;
        let header = ImageHeader {
            board: Name::new(&board()),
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
    let found = move || {
        ready.with(|r| r.as_ref().map(|(h, _)| *h)).map(|h| {
            let installed = app.session().hello.firmware;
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
                <p>{text}</p>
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
        <h3>"Update the firmware"</h3>
        <div class="tools">
            <label class="button">
                "Choose a file"
                <input type="file" accept=".heh" on:change=choose />
            </label>
            <Show when=move || app.is_demo()>
                <button type="button" on:click=practise>"Try it with a pretend update"</button>
            </Show>
        </div>
        {found}
        <p class="hint">
            "The keyboard checks that a file is complete and made for it, but not who made it. Only use files from a maker you trust."
        </p>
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
