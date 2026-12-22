use crate::api::admin::{search_admin_venues, update_admin_venue};
use crate::components::common::toast::{Toast, ToastContext, ToastType};
use shared::dto::venue::VenueDto;
use yew::prelude::*;

#[function_component(AdminVenueManagement)]
pub fn admin_venue_management() -> Html {
    let toast_context = use_context::<ToastContext>().expect("Toast context not found");
    let query = use_state(String::new);
    let results = use_state(Vec::<VenueDto>::new);
    let loading = use_state(|| false);
    let editing = use_state(|| None::<VenueDto>);
    let saving = use_state(|| false);

    let show_success = {
        let toast_context = toast_context.clone();
        Callback::from(move |message: String| {
            toast_context
                .add_toast
                .emit(Toast::new(message, ToastType::Success).with_duration(5000));
        })
    };
    let show_error = {
        let toast_context = toast_context.clone();
        Callback::from(move |message: String| {
            toast_context
                .add_toast
                .emit(Toast::new(message, ToastType::Error).with_duration(8000));
        })
    };

    let on_search = {
        let query = query.clone();
        let results = results.clone();
        let loading = loading.clone();
        let show_error = show_error.clone();
        Callback::from(move |_| {
            let q = (*query).clone();
            let results = results.clone();
            let loading = loading.clone();
            let show_error = show_error.clone();
            loading.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match search_admin_venues(&q).await {
                    Ok(rows) => results.set(rows),
                    Err(e) => show_error.emit(e),
                }
                loading.set(false);
            });
        })
    };

    let on_save = {
        let editing = editing.clone();
        let saving = saving.clone();
        let results = results.clone();
        let query = query.clone();
        let show_success = show_success.clone();
        let show_error = show_error.clone();
        Callback::from(move |_| {
            let Some(venue) = (*editing).clone() else {
                return;
            };
            let editing = editing.clone();
            let saving = saving.clone();
            let results = results.clone();
            let query = (*query).clone();
            let show_success = show_success.clone();
            let show_error = show_error.clone();
            saving.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match update_admin_venue(&venue.id, &venue).await {
                    Ok(updated) => {
                        editing.set(Some(updated));
                        show_success.emit("Venue updated".to_string());
                        if let Ok(rows) = search_admin_venues(&query).await {
                            results.set(rows);
                        }
                    }
                    Err(e) => show_error.emit(e),
                }
                saving.set(false);
            });
        })
    };

    html! {
        <div class="venues-section space-y-4">
            <div>
                <h2 class="text-xl font-semibold">{"Venue management"}</h2>
                <p class="text-gray-600">{"Search venues and adjust name, address, timezone, and coordinates."}</p>
            </div>
            <div class="flex flex-col sm:flex-row gap-2">
                <input
                    type="search"
                    class="flex-1 rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                    placeholder="Search by venue name or address"
                    value={(*query).clone()}
                    oninput={{
                        let query = query.clone();
                        Callback::from(move |e: InputEvent| {
                            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                            query.set(input.value());
                        })
                    }}
                />
                <button class="action-btn primary min-h-[44px]" onclick={on_search.clone()} disabled={*loading}>
                    {if *loading { "Searching…" } else { "Search" }}
                </button>
            </div>
            if !results.is_empty() {
                <div class="overflow-x-auto rounded-lg border border-gray-200 bg-white">
                    <table class="min-w-full text-sm">
                        <thead class="bg-gray-50 text-left">
                            <tr>
                                <th class="px-3 py-2">{"Name"}</th>
                                <th class="px-3 py-2">{"Address"}</th>
                                <th class="px-3 py-2">{"Timezone"}</th>
                                <th class="px-3 py-2">{"Actions"}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {results.iter().map(|venue| {
                                let venue_for_edit = venue.clone();
                                let editing = editing.clone();
                                html! {
                                    <tr class="border-t border-gray-100">
                                        <td class="px-3 py-2 font-medium">{&venue.display_name}</td>
                                        <td class="px-3 py-2">{&venue.formatted_address}</td>
                                        <td class="px-3 py-2">{&venue.timezone}</td>
                                        <td class="px-3 py-2">
                                            <button
                                                type="button"
                                                class="text-xs text-blue-700 hover:underline"
                                                onclick={Callback::from(move |_| editing.set(Some(venue_for_edit.clone())))}
                                            >
                                                {"Edit"}
                                            </button>
                                        </td>
                                    </tr>
                                }
                            }).collect::<Html>()}
                        </tbody>
                    </table>
                </div>
            }
            if let Some(venue) = (*editing).clone() {
                <div class="rounded-lg border border-indigo-200 bg-white p-4 space-y-4 shadow-sm">
                    <div class="flex items-center justify-between gap-2">
                        <h3 class="text-lg font-semibold text-gray-900">{format!("Edit: {}", venue.display_name)}</h3>
                        <button
                            type="button"
                            class="text-sm text-gray-600 hover:text-gray-900"
                            onclick={{
                                let editing = editing.clone();
                                Callback::from(move |_| editing.set(None))
                            }}
                        >
                            {"Cancel"}
                        </button>
                    </div>
                    <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                        <label class="block space-y-1 sm:col-span-2">
                            <span class="text-sm font-medium text-gray-700">{"Name"}</span>
                            <input
                                type="text"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={venue.display_name.clone()}
                                oninput={{
                                    let editing = editing.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        if let Some(mut current) = (*editing).clone() {
                                            current.display_name = input.value();
                                            editing.set(Some(current));
                                        }
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1 sm:col-span-2">
                            <span class="text-sm font-medium text-gray-700">{"Address"}</span>
                            <input
                                type="text"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={venue.formatted_address.clone()}
                                oninput={{
                                    let editing = editing.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        if let Some(mut current) = (*editing).clone() {
                                            current.formatted_address = input.value();
                                            editing.set(Some(current));
                                        }
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"Timezone"}</span>
                            <input
                                type="text"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={venue.timezone.clone()}
                                oninput={{
                                    let editing = editing.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        if let Some(mut current) = (*editing).clone() {
                                            current.timezone = input.value();
                                            editing.set(Some(current));
                                        }
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"Place ID"}</span>
                            <input
                                type="text"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={venue.place_id.clone()}
                                oninput={{
                                    let editing = editing.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        if let Some(mut current) = (*editing).clone() {
                                            current.place_id = input.value();
                                            editing.set(Some(current));
                                        }
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"Latitude"}</span>
                            <input
                                type="number"
                                step="any"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={venue.lat.to_string()}
                                oninput={{
                                    let editing = editing.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        if let (Some(mut current), Ok(lat)) = ((*editing).clone(), input.value().parse::<f64>()) {
                                            current.lat = lat;
                                            editing.set(Some(current));
                                        }
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"Longitude"}</span>
                            <input
                                type="number"
                                step="any"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={venue.lng.to_string()}
                                oninput={{
                                    let editing = editing.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        if let (Some(mut current), Ok(lng)) = ((*editing).clone(), input.value().parse::<f64>()) {
                                            current.lng = lng;
                                            editing.set(Some(current));
                                        }
                                    })
                                }}
                            />
                        </label>
                    </div>
                    <button
                        type="button"
                        class="action-btn primary min-h-[44px]"
                        onclick={on_save.clone()}
                        disabled={*saving}
                    >
                        {if *saving { "Saving…" } else { "Save changes" }}
                    </button>
                </div>
            }
        </div>
    }
}
