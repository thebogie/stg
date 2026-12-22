use crate::api::admin::{
    get_admin_contest, search_admin_contests, search_admin_venues, update_admin_contest,
};
use crate::components::common::toast::{ToastContext, ToastType};
use crate::components::common::toast::Toast;
use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};
use crate::api::contests::contest_key_from_any;
use shared::dto::admin::{AdminContestSummary, AdminUpdateContestRequest};
use shared::dto::contest::{
    elapsed_minutes_between, format_duration_minutes, ContestDto,
};
use shared::dto::venue::VenueDto;
use yew::prelude::*;

fn tz_or_utc(name: &str) -> chrono_tz::Tz {
    name.parse().unwrap_or(chrono_tz::UTC)
}

fn utc_to_datetime_local(dt: DateTime<FixedOffset>, tz_name: &str) -> String {
    dt.with_timezone(&tz_or_utc(tz_name))
        .format("%Y-%m-%dT%H:%M")
        .to_string()
}

fn datetime_local_to_utc(value: &str, tz_name: &str) -> Option<DateTime<FixedOffset>> {
    let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M").ok()?;
    let local = tz_or_utc(tz_name).from_local_datetime(&naive).earliest()?;
    Some(local.with_timezone(&Utc).fixed_offset())
}

#[function_component(AdminContestManagement)]
pub fn admin_contest_management() -> Html {
    let toast_context = use_context::<ToastContext>().expect("Toast context not found");
    let query = use_state(String::new);
    let results = use_state(Vec::<AdminContestSummary>::new);
    let loading = use_state(|| false);
    let editing = use_state(|| None::<ContestDto>);
    let edit_name = use_state(String::new);
    let edit_start = use_state(String::new);
    let edit_stop = use_state(String::new);
    let edit_hours = use_state(|| 0i32);
    let edit_minutes = use_state(|| 0i32);
    let duration_overridden = use_state(|| false);
    let venue_query = use_state(String::new);
    let venue_results = use_state(Vec::<VenueDto>::new);
    let selected_venue = use_state(|| None::<VenueDto>);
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
                match search_admin_contests(&q).await {
                    Ok(rows) => results.set(rows),
                    Err(e) => show_error.emit(e),
                }
                loading.set(false);
            });
        })
    };

    let on_edit = {
        let editing = editing.clone();
        let edit_name = edit_name.clone();
        let edit_start = edit_start.clone();
        let edit_stop = edit_stop.clone();
        let edit_hours = edit_hours.clone();
        let edit_minutes = edit_minutes.clone();
        let duration_overridden = duration_overridden.clone();
        let selected_venue = selected_venue.clone();
        let venue_query = venue_query.clone();
        let venue_results = venue_results.clone();
        let show_error = show_error.clone();
        Callback::from(move |id: String| {
            let editing = editing.clone();
            let edit_name = edit_name.clone();
            let edit_start = edit_start.clone();
            let edit_stop = edit_stop.clone();
            let edit_hours = edit_hours.clone();
            let edit_minutes = edit_minutes.clone();
            let duration_overridden = duration_overridden.clone();
            let selected_venue = selected_venue.clone();
            let venue_query = venue_query.clone();
            let venue_results = venue_results.clone();
            let show_error = show_error.clone();
            wasm_bindgen_futures::spawn_local(async move {
                match get_admin_contest(&id).await {
                    Ok(contest) => {
                        let tz = contest.venue.timezone.clone();
                        let play = contest.play_minutes().max(0);
                        edit_name.set(contest.name.clone());
                        edit_start.set(utc_to_datetime_local(contest.start, &tz));
                        edit_stop.set(utc_to_datetime_local(contest.stop, &tz));
                        edit_hours.set(play / 60);
                        edit_minutes.set(play % 60);
                        duration_overridden.set(play != contest.elapsed_minutes());
                        venue_query.set(contest.venue.display_name.clone());
                        selected_venue.set(Some(contest.venue.clone()));
                        venue_results.set(Vec::new());
                        editing.set(Some(contest));
                    }
                    Err(e) => show_error.emit(e),
                }
            });
        })
    };

    let sync_duration_from_window = {
        let edit_start = edit_start.clone();
        let edit_stop = edit_stop.clone();
        let edit_hours = edit_hours.clone();
        let edit_minutes = edit_minutes.clone();
        let duration_overridden = duration_overridden.clone();
        let selected_venue = selected_venue.clone();
        Callback::from(move |_| {
            if *duration_overridden {
                return;
            }
            let tz = selected_venue
                .as_ref()
                .map(|v| v.timezone.clone())
                .unwrap_or_else(|| "UTC".to_string());
            if let (Some(start), Some(stop)) = (
                datetime_local_to_utc(edit_start.as_str(), &tz),
                datetime_local_to_utc(edit_stop.as_str(), &tz),
            ) {
                let elapsed = elapsed_minutes_between(start, stop).max(0);
                edit_hours.set(elapsed / 60);
                edit_minutes.set(elapsed % 60);
            }
        })
    };

    let on_venue_search = {
        let venue_query = venue_query.clone();
        let venue_results = venue_results.clone();
        let show_error = show_error.clone();
        Callback::from(move |_| {
            let q = (*venue_query).clone();
            let venue_results = venue_results.clone();
            let show_error = show_error.clone();
            wasm_bindgen_futures::spawn_local(async move {
                match search_admin_venues(&q).await {
                    Ok(rows) => venue_results.set(rows),
                    Err(e) => show_error.emit(e),
                }
            });
        })
    };

    let on_save = {
        let editing = editing.clone();
        let edit_name = edit_name.clone();
        let edit_start = edit_start.clone();
        let edit_stop = edit_stop.clone();
        let edit_hours = edit_hours.clone();
        let edit_minutes = edit_minutes.clone();
        let selected_venue = selected_venue.clone();
        let saving = saving.clone();
        let results = results.clone();
        let query = query.clone();
        let show_success = show_success.clone();
        let show_error = show_error.clone();
        Callback::from(move |_| {
            let Some(contest) = (*editing).clone() else {
                return;
            };
            let tz = selected_venue
                .as_ref()
                .map(|v| v.timezone.clone())
                .unwrap_or_else(|| contest.venue.timezone.clone());
            let Some(start) = datetime_local_to_utc(edit_start.as_str(), &tz) else {
                show_error.emit("Start time is invalid.".to_string());
                return;
            };
            let Some(stop) = datetime_local_to_utc(edit_stop.as_str(), &tz) else {
                show_error.emit("End time is invalid.".to_string());
                return;
            };
            let duration = (*edit_hours).max(0) * 60 + (*edit_minutes).clamp(0, 59);
            let elapsed = elapsed_minutes_between(start, stop);
            if duration <= 0 || duration > elapsed {
                show_error.emit(
                    "Play time must be greater than 0 and no longer than the time between start and end."
                        .to_string(),
                );
                return;
            }
            let request = AdminUpdateContestRequest {
                name: Some((*edit_name).clone()),
                start: Some(start),
                stop: Some(stop),
                duration_minutes: Some(duration),
                venue_id: selected_venue.as_ref().map(|v| v.id.clone()),
            };
            let contest_id = contest.id.clone();
            let editing = editing.clone();
            let saving = saving.clone();
            let results = results.clone();
            let query = (*query).clone();
            let show_success = show_success.clone();
            let show_error = show_error.clone();
            saving.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match update_admin_contest(&contest_id, &request).await {
                    Ok(updated) => {
                        editing.set(Some(updated));
                        show_success.emit("Contest updated".to_string());
                        if let Ok(rows) = search_admin_contests(&query).await {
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
        <div class="contest-management-section space-y-4 mt-10 pt-8 border-t border-gray-200">
            <div>
                <h2 class="text-xl font-semibold text-gray-900">{"Contest management"}</h2>
                <p class="mt-1 text-sm text-gray-600">
                    {"Search any contest, including pending review, and adjust name, schedule, play time, or venue."}
                </p>
            </div>
            <div class="flex flex-col sm:flex-row gap-2">
                <input
                    type="search"
                    class="flex-1 rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                    placeholder="Search by contest name or id"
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
                                <th class="px-3 py-2">{"Venue"}</th>
                                <th class="px-3 py-2">{"Play time"}</th>
                                <th class="px-3 py-2">{"Status"}</th>
                                <th class="px-3 py-2">{"Actions"}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {results.iter().map(|c| {
                                let id = c.id.clone();
                                let on_edit = on_edit.clone();
                                html! {
                                    <tr class="border-t border-gray-100">
                                        <td class="px-3 py-2 font-medium">{&c.name}</td>
                                        <td class="px-3 py-2">{if c.venue_name.is_empty() { "—" } else { c.venue_name.as_str() }}</td>
                                        <td class="px-3 py-2">{format_duration_minutes(c.duration_minutes)}</td>
                                        <td class="px-3 py-2">{if c.moderation_status.is_empty() { "approved" } else { c.moderation_status.as_str() }}</td>
                                        <td class="px-3 py-2">
                                            <button
                                                type="button"
                                                class="text-xs text-blue-700 hover:underline"
                                                onclick={Callback::from(move |_| on_edit.emit(id.clone()))}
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
            if let Some(contest) = (*editing).clone() {
                <div class="rounded-lg border border-indigo-200 bg-white p-4 space-y-4 shadow-sm">
                    <div class="flex items-center justify-between gap-2">
                        <h3 class="text-lg font-semibold text-gray-900">{format!("Edit: {}", contest.name)}</h3>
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
                                value={(*edit_name).clone()}
                                oninput={{
                                    let edit_name = edit_name.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        edit_name.set(input.value());
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"Start"}</span>
                            <input
                                type="datetime-local"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={(*edit_start).clone()}
                                oninput={{
                                    let edit_start = edit_start.clone();
                                    let sync_duration_from_window = sync_duration_from_window.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        edit_start.set(input.value());
                                        sync_duration_from_window.emit(());
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"End"}</span>
                            <input
                                type="datetime-local"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={(*edit_stop).clone()}
                                oninput={{
                                    let edit_stop = edit_stop.clone();
                                    let sync_duration_from_window = sync_duration_from_window.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        edit_stop.set(input.value());
                                        sync_duration_from_window.emit(());
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"Play hours"}</span>
                            <input
                                type="number"
                                min="0"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={(*edit_hours).to_string()}
                                oninput={{
                                    let edit_hours = edit_hours.clone();
                                    let duration_overridden = duration_overridden.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        edit_hours.set(input.value().parse::<i32>().unwrap_or(0).max(0));
                                        duration_overridden.set(true);
                                    })
                                }}
                            />
                        </label>
                        <label class="block space-y-1">
                            <span class="text-sm font-medium text-gray-700">{"Play minutes"}</span>
                            <input
                                type="number"
                                min="0"
                                max="59"
                                class="w-full rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                value={(*edit_minutes).to_string()}
                                oninput={{
                                    let edit_minutes = edit_minutes.clone();
                                    let duration_overridden = duration_overridden.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        edit_minutes.set(input.value().parse::<i32>().unwrap_or(0).clamp(0, 59));
                                        duration_overridden.set(true);
                                    })
                                }}
                            />
                        </label>
                    </div>
                    <p class="text-xs text-gray-500">
                        {format!(
                            "Times use venue timezone {}. Play time defaults to the start-to-end window unless you override it.",
                            selected_venue.as_ref().map(|v| v.timezone.as_str()).unwrap_or("UTC")
                        )}
                    </p>
                    <div class="space-y-2">
                        <span class="text-sm font-medium text-gray-700">{"Venue"}</span>
                        if let Some(venue) = selected_venue.as_ref() {
                            <p class="text-sm text-gray-800">{format!("{} — {}", venue.display_name, venue.formatted_address)}</p>
                        }
                        <div class="flex flex-col sm:flex-row gap-2">
                            <input
                                type="search"
                                class="flex-1 rounded-md border border-gray-300 px-3 py-2 min-h-[44px]"
                                placeholder="Search venues"
                                value={(*venue_query).clone()}
                                oninput={{
                                    let venue_query = venue_query.clone();
                                    Callback::from(move |e: InputEvent| {
                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                        venue_query.set(input.value());
                                    })
                                }}
                            />
                            <button type="button" class="action-btn secondary min-h-[44px]" onclick={on_venue_search.clone()}>
                                {"Find venue"}
                            </button>
                        </div>
                        if !venue_results.is_empty() {
                            <ul class="border border-gray-200 rounded-md divide-y divide-gray-100">
                                {venue_results.iter().map(|venue| {
                                    let venue = venue.clone();
                                    let label = format!("{} — {}", venue.display_name, venue.formatted_address);
                                    let selected_venue = selected_venue.clone();
                                    let venue_results = venue_results.clone();
                                    let venue_query = venue_query.clone();
                                    html! {
                                        <li>
                                            <button
                                                type="button"
                                                class="w-full text-left px-3 py-2 text-sm hover:bg-gray-50"
                                                onclick={Callback::from(move |_| {
                                                    venue_query.set(venue.display_name.clone());
                                                    selected_venue.set(Some(venue.clone()));
                                                    venue_results.set(Vec::new());
                                                })}
                                            >
                                                {label}
                                            </button>
                                        </li>
                                    }
                                }).collect::<Html>()}
                            </ul>
                        }
                    </div>
                    <div class="text-sm text-gray-600">
                        <p>{format!("Games: {}", contest.games.iter().map(|g| g.name.clone()).collect::<Vec<_>>().join(", "))}</p>
                        <p class="mt-1">{format!("Players: {}", contest.outcomes.iter().map(|o| {
                            if o.handle.is_empty() { o.player_id.clone() } else { o.handle.clone() }
                        }).collect::<Vec<_>>().join(", "))}</p>
                        <a
                            href={format!("/contest/create?edit={}", contest_key_from_any(&contest.id))}
                            class="inline-block mt-2 text-sm text-indigo-700 hover:underline"
                        >
                            {"Edit players, games, and full contest"}
                        </a>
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
