//! Turns docs/MANUAL.md into the manual page.

use pulldown_cmark::{html, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::{env, fs, path::Path};

const SOURCE: &str = "../../docs/MANUAL.md";
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

fn slug(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(str::to_lowercase).collect::<Vec<_>>().join("-")
}

/// What works on GitHub has to work in the page too.
fn link(to: &str) -> String {
    if let Some(chapter) = to.strip_prefix('#') {
        format!("#manual-{chapter}")
    } else if to.contains("://") {
        to.into()
    } else if let Some(up) = to.strip_prefix("../") {
        format!("{REPOSITORY}/blob/HEAD/{up}")
    } else {
        format!("{REPOSITORY}/blob/HEAD/docs/{to}")
    }
}

/// Width and height of a WebP file, so that nothing jumps when it arrives.
fn size(file: &str) -> (u32, u32) {
    let path = format!("../../docs/{file}");
    println!("cargo:rerun-if-changed={path}");
    let data = fs::read(&path).unwrap_or_else(|_| panic!("{file} is missing"));
    assert_eq!(&data[8..16], b"WEBPVP8X", "make {file} with e2e/manual.js");
    let number = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], 0]) + 1;
    (number(24), number(27))
}

fn main() {
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed=build.rs");
    let text = fs::read_to_string(SOURCE).expect("the manual is missing");
    let mut events: Vec<Event> = Parser::new_ext(&text, Options::ENABLE_TABLES).collect();
    let mut chapters = Vec::new();
    let mut sizes = Vec::new();
    for i in 0..events.len() {
        let after = |i: usize| {
            events[i + 1..].iter().take_while(|e| !matches!(e, Event::End(TagEnd::Heading(_)))).fold(
                String::new(),
                |mut all, e| {
                    if let Event::Text(t) | Event::Code(t) = e {
                        all.push_str(t);
                    }
                    all
                },
            )
        };
        if let Event::Start(Tag::Image { dest_url, .. }) = &events[i] {
            sizes.push(size(dest_url));
        }
        let changed = match &events[i] {
            Event::Start(Tag::Heading { level, classes, attrs, .. }) => {
                let name = after(i);
                let id = slug(&name);
                assert!(!chapters.iter().any(|(_, other, _)| *other == id), "two headings are called {name}");
                chapters.push((name, id.clone(), *level));
                let id = Some(CowStr::from(format!("manual-{id}")));
                Event::Start(Tag::Heading { level: *level, id, classes: classes.clone(), attrs: attrs.clone() })
            }
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => Event::Start(Tag::Link {
                link_type: *link_type,
                dest_url: link(dest_url).into(),
                title: title.clone(),
                id: id.clone(),
            }),
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => Event::Start(Tag::Image {
                link_type: *link_type,
                dest_url: dest_url.replace("images/manual/", "manual/").into(),
                title: title.clone(),
                id: id.clone(),
            }),
            _ => continue,
        };
        events[i] = changed;
    }
    // The page has its own title.
    let begin =
        events.iter().position(|e| matches!(e, Event::End(TagEnd::Heading(HeadingLevel::H1)))).map_or(0, |i| i + 1);
    let mut page = String::new();
    html::push_html(&mut page, events.drain(begin..));
    for (width, height) in sizes {
        page =
            page.replacen("<img src", &format!("<img loading=\"lazy\" width=\"{width}\" height=\"{height}\" src"), 1);
    }
    let page = page
        .replace("<a href=\"http", "<a target=\"_blank\" rel=\"noopener\" href=\"http")
        .replace("<table>", "<div class=\"scroll\"><table>")
        .replace("</table>", "</table></div>");

    for (at, _) in page.match_indices("href=\"#manual-") {
        let id = page[at + 14..].split('"').next().unwrap_or_default();
        assert!(chapters.iter().any(|c| c.1 == id), "no chapter is called {id}");
    }
    let contents = chapters.iter().filter(|c| c.2 == HeadingLevel::H2).map(|(name, id, _)| (name, id));
    let out = env::var("OUT_DIR").expect("set by cargo");
    fs::write(Path::new(&out).join("manual.html"), page).expect("OUT_DIR is writable");
    fs::write(Path::new(&out).join("contents.rs"), format!("&{:?}", contents.collect::<Vec<_>>()))
        .expect("OUT_DIR is writable");
}
