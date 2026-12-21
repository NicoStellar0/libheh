use crate::{
    state::use_app,
    ui::{Keyboard, Segmented},
};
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
    view! {
        <Keyboard />
        <section class="panel">
            <p>"Choose the keys you have mounted. Positions you leave out are ignored, so an empty sensor can never type."</p>
            {groups}
        </section>
    }
}
