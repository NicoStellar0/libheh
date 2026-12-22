//! docs/MANUAL.md, made into HTML by build.rs.

use crate::state::{use_app, Page};
use leptos::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

/// In front of every chapter in the address.
pub const CHAPTER: &str = "manual-";
const TEXT: &str = include_str!(concat!(env!("OUT_DIR"), "/manual.html"));
const CONTENTS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/contents.rs"));

#[cfg(test)]
pub fn has_chapter(id: &str) -> bool {
    CONTENTS.iter().any(|(_, i)| *i == id)
}

#[component]
pub fn Manual() -> impl IntoView {
    let app = use_app();
    let go = move || match document().get_element_by_id(&format!("{CHAPTER}{}", app.chapter.get_untracked())) {
        Some(place) => place.scroll_into_view(),
        None => window().scroll_to_with_x_and_y(0.0, 0.0),
    };
    Effect::new(move |_| {
        app.chapter.track();
        go();
    });
    // Lines break elsewhere once the typeface is there.
    spawn_local(async move {
        if let Ok(loaded) = document().fonts().ready() {
            let _ = JsFuture::from(loaded).await;
            if app.page.get_untracked() == Page::Manual {
                go();
            }
        }
    });
    let contents = CONTENTS
        .iter()
        .map(|(name, id)| view! { <li><a href=format!("#{CHAPTER}{id}")>{*name}</a></li> })
        .collect_view();
    view! {
        <div class="manual">
            <aside aria-label="Chapters"><ul>{contents}</ul></aside>
            <article inner_html=TEXT></article>
        </div>
    }
}
