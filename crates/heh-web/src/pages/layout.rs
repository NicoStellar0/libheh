use crate::{
    state::use_app,
    ui::{Keyboard, Segmented},
};
use heh_protocol::{keycode::Keycode, AdvancedKind};
use leptos::prelude::*;

#[component]
pub fn Layout() -> impl IntoView {
    let app = use_app();
    let groups = move || {
        app.session()
            .board
            .groups
            .iter()
            .enumerate()
            .map(|(g, group)| {
                let options: Vec<(u8, String)> =
                    group.choices.iter().cloned().enumerate().map(|(i, c)| (i as u8, c)).collect();
                view! {
                    <div class="row">
                        <span>{group.name.clone()}</span>
                        <Segmented
                            label=group.name.clone()
                            options=Signal::stored(options)
                            value=Signal::derive(move || app.layout.with(|l| l.get(g).copied().unwrap_or(0)))
                            set=Callback::new(move |c| app.set_layout(g as u8, c))
                        />
                    </div>
                }
            })
            .collect_view()
    };
    let stranded = move || {
        let layout = app.layout.get();
        let session = app.session();
        app.profile.with(|p| {
            let opens = |k: u8| {
                let base = p.keymap.first().and_then(|l| l.get(k as usize)).copied().unwrap_or(0);
                opens_layer(base)
                    || p.advanced.iter().filter(|a| (a.layer, a.key) == (0, k)).any(|a| match a.kind {
                        AdvancedKind::ModTap { tap, hold, .. } => opens_layer(tap) || opens_layer(hold),
                        AdvancedKind::Toggle { code, .. } => opens_layer(code),
                        _ => false,
                    })
            };
            let mounted = session.board.visible(&layout).any(|s| opens(s.key));
            !mounted && session.board.shapes.iter().any(|s| opens(s.key))
        })
    };
    view! {
        <Keyboard />
        <section class="panel">
            <p>"Choose the keys you have mounted. Positions you leave out are ignored, so an empty sensor can never type."</p>
            {groups}
            <Show when=stranded>
                <p class="warning">
                    "No key in this layout opens the other layers any more. Give one of the remaining keys a layer key on the Keys page."
                </p>
            </Show>
        </section>
    }
}

fn opens_layer(code: u16) -> bool {
    matches!(Keycode::from(code), Keycode::Layer(_, 1..) | Keycode::LayerTap { layer: 1.., .. })
}
