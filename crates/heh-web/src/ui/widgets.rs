use crate::{keys, state::use_app};
use leptos::prelude::*;

/// Slider with an exact number field. `on_input` fires while dragging,
/// `on_change` once the value is final.
#[component]
pub fn Range(
    #[prop(into)] label: String,
    #[prop(into)] value: Signal<f64>,
    #[prop(into)] max: Signal<f64>,
    #[prop(optional)] min: f64,
    step: f64,
    #[prop(optional)] unit: &'static str,
    /// Decimals shown.
    #[prop(optional)]
    digits: usize,
    on_input: Callback<f64>,
    on_change: Callback<()>,
    #[prop(optional, into)] disabled: Signal<bool>,
) -> impl IntoView {
    let typed = move |text: String| {
        if let Ok(v) = text.trim().replace(',', ".").parse::<f64>() {
            on_input.run(v.clamp(min, max.get_untracked()));
        }
    };
    let name = label.clone();
    view! {
        <label class="range" class:off=disabled>
            <span class="range-label">{label}</span>
            <input
                type="range"
                min=min
                max=max
                step=step
                aria-label=name
                disabled=disabled
                prop:value=move || value.get()
                style=move || {
                    let (v, hi) = (value.get(), max.get());
                    format!("--fill:{}%", if hi > min { (v - min) / (hi - min) * 100.0 } else { 0.0 })
                }
                on:input=move |e| typed(event_target_value(&e))
                on:change=move |_| on_change.run(())
            />
            <span class="range-number">
                <input
                    type="text"
                    inputmode="decimal"
                    size="5"
                    disabled=disabled
                    prop:value=move || format!("{:.*}", digits, value.get())
                    on:change=move |e| {
                        typed(event_target_value(&e));
                        on_change.run(());
                    }
                />
                {unit}
            </span>
        </label>
    }
}

#[component]
pub fn Toggle(
    #[prop(into)] label: String,
    /// One sentence on what it does.
    #[prop(optional, into)]
    help: String,
    #[prop(into)] on: Signal<bool>,
    set: Callback<bool>,
) -> impl IntoView {
    view! {
        <label class="toggle">
            <input type="checkbox" role="switch" prop:checked=on on:change=move |e| set.run(event_target_checked(&e)) />
            <span class="toggle-text">
                {label}
                {(!help.is_empty()).then(|| view! { <small>{help}</small> })}
            </span>
        </label>
    }
}

/// One choice out of a few, all visible.
#[component]
pub fn Segmented(
    #[prop(into)] label: String,
    #[prop(into)] options: Signal<Vec<(u8, String)>>,
    #[prop(into)] value: Signal<u8>,
    set: Callback<u8>,
) -> impl IntoView {
    view! {
        <div class="segmented" role="radiogroup" aria-label=label>
            {move || {
                options
                    .get()
                    .into_iter()
                    .map(|(v, text)| {
                        view! {
                            <button
                                type="button"
                                role="radio"
                                aria-checked=move || (value.get() == v).to_string()
                                on:click=move |_| set.run(v)
                            >
                                {text}
                            </button>
                        }
                    })
                    .collect_view()
            }}
        </div>
    }
}

/// Drop-down with every assignable keycode.
#[component]
pub fn CodeSelect(#[prop(into)] label: String, #[prop(into)] value: Signal<u16>, set: Callback<u16>) -> impl IntoView {
    let app = use_app();
    let groups = move || {
        keys::groups(&app.session().caps)
            .into_iter()
            .map(|(title, codes)| {
                let options = codes
                    .into_iter()
                    .map(|c| {
                        view! { <option value=c selected=move || value.get() == c>{keys::long_name(c)}</option> }
                    })
                    .collect_view();
                view! { <optgroup label=title>{options}</optgroup> }
            })
            .collect_view()
    };
    view! {
        <select
            aria-label=label
            prop:value=move || value.get().to_string()
            on:change=move |e| if let Ok(c) = event_target_value(&e).parse() { set.run(c) }
        >
            {groups}
        </select>
    }
}
