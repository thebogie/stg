use crate::api::players::browse_players;
use crate::components::catalog::{PaginationBar, CATALOG_PAGE_SIZE};
use crate::components::clickable::on_activate_keydown;
use crate::components::user_feedback::{ListSkeleton, LoadError};
use crate::Route;
use gloo_timers::callback::Timeout;
use shared::dto::player::PlayerDto;
use shared::PagedList;
use wasm_bindgen_futures::spawn_local;
use yew::functional::use_mut_ref;
use yew::prelude::*;
use yew_router::prelude::use_navigator;

#[function_component(Players)]
pub fn players() -> Html {
    let navigator = use_navigator().unwrap();

    let draft_query = use_state(String::new);
    let query = use_state(String::new);
    let page = use_state(|| 1u32);
    let players_state = use_state(|| None::<PagedList<PlayerDto>>);
    let loading = use_state(|| true);
    let error = use_state(|| None::<String>);
    let search_timeout = use_mut_ref(|| None::<Timeout>);

    let load_page = {
        let players_state = players_state.clone();
        let loading = loading.clone();
        let error = error.clone();
        Callback::from(move |(search_query, page_num): (String, u32)| {
            loading.set(true);
            error.set(None);
            let players_state = players_state.clone();
            let loading = loading.clone();
            let error = error.clone();
            spawn_local(async move {
                match browse_players(search_query.trim(), page_num, CATALOG_PAGE_SIZE).await {
                    Ok(page) => {
                        players_state.set(Some(page));
                        error.set(None);
                    }
                    Err(e) => {
                        error.set(Some(e));
                        players_state.set(None);
                    }
                }
                loading.set(false);
            });
        })
    };

    {
        let query = query.clone();
        let page = page.clone();
        let load_page = load_page.clone();
        use_effect_with(((*query).clone(), *page), move |(q, p)| {
            load_page.emit((q.clone(), *p));
            || ()
        });
    }

    let schedule_query = {
        let query = query.clone();
        let page = page.clone();
        let search_timeout = search_timeout.clone();
        Callback::from(move |next_query: String| {
            let query = query.clone();
            let page = page.clone();
            *search_timeout.borrow_mut() = Some(Timeout::new(300, move || {
                query.set(next_query);
                page.set(1);
            }));
        })
    };

    let on_query_change = {
        let draft_query = draft_query.clone();
        let schedule_query = schedule_query.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            let value = input.value();
            draft_query.set(value.clone());
            schedule_query.emit(value);
        })
    };

    let apply_filters = {
        let query = query.clone();
        let draft_query = draft_query.clone();
        let page = page.clone();
        let search_timeout = search_timeout.clone();
        Callback::from(move |_| {
            *search_timeout.borrow_mut() = None;
            query.set((*draft_query).clone());
            page.set(1);
        })
    };

    let clear_filters = {
        let draft_query = draft_query.clone();
        let query = query.clone();
        let page = page.clone();
        let search_timeout = search_timeout.clone();
        Callback::from(move |_| {
            *search_timeout.borrow_mut() = None;
            draft_query.set(String::new());
            query.set(String::new());
            page.set(1);
        })
    };

    let on_page_change = {
        let page = page.clone();
        Callback::from(move |next: u32| page.set(next.max(1)))
    };

    let retry_load = {
        let query = query.clone();
        let page = page.clone();
        let load_page = load_page.clone();
        Callback::from(move |_| load_page.emit(((*query).clone(), *page)))
    };

    let filter_chips = if !query.is_empty() {
        html! {
            <div class="flex items-center gap-2 mb-4">
                <span class="inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium bg-blue-100 text-blue-800">
                    {"Search: "}{(*query).clone()}
                </span>
            </div>
        }
    } else {
        html! {}
    };

    html! {
        <div class="min-h-screen bg-gray-50">
            <div class="max-w-7xl mx-auto py-6 px-4 sm:px-6 lg:px-8">
                <div class="mb-8">
                    <h1 class="stg-heading">{"Players"}</h1>
                    <p class="mt-2 text-gray-600">
                        {"Browse community members or search by handle, name, or email. Open a row to view their public profile."}
                    </p>
                </div>

                <div class="bg-white shadow rounded-lg p-6 mb-6">
                    <div class="flex flex-col sm:flex-row gap-4">
                        <div class="flex-1">
                            <label for="player-search" class="block text-sm font-medium text-gray-700 mb-2">
                                {"Search players"}
                            </label>
                            <input
                                id="player-search"
                                type="text"
                                placeholder="Leave empty to browse from A–Z, or type to filter..."
                                value={(*draft_query).clone()}
                                oninput={on_query_change}
                                class="w-full px-3 py-2 border border-gray-300 rounded-md shadow-sm focus:outline-none focus:ring-blue-500 focus:border-blue-500"
                            />
                        </div>
                        <div class="flex items-end gap-2">
                            <button
                                type="button"
                                onclick={apply_filters}
                                class="px-4 py-2 bg-blue-600 text-white rounded-md hover:bg-blue-700 focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2"
                            >
                                {"Search"}
                            </button>
                            <button
                                type="button"
                                onclick={clear_filters}
                                class="px-4 py-2 bg-gray-300 text-gray-700 rounded-md hover:bg-gray-400 focus:outline-none focus:ring-2 focus:ring-gray-500 focus:ring-offset-2"
                            >
                                {"Clear"}
                            </button>
                        </div>
                    </div>

                    {filter_chips}
                </div>

                <div class="bg-white shadow rounded-lg">
                    if *loading {
                        <ListSkeleton rows={8} />
                    } else if let Some(error_msg) = &*error {
                        <LoadError
                            resource="players"
                            detail={error_msg.clone()}
                            on_retry={retry_load.clone()}
                        />
                    } else if let Some(page_data) = &*players_state {
                        if page_data.items.is_empty() {
                            <div class="p-8 text-center">
                                <h3 class="text-lg font-medium text-gray-900 mb-2">{"No players found"}</h3>
                                <p class="text-gray-500">{"Try a different search term."}</p>
                            </div>
                        } else {
                            <div class="overflow-x-auto">
                                <table class="min-w-full divide-y divide-gray-200">
                                    <thead class="bg-gray-50">
                                        <tr>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                {"Handle"}
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                {"Display name"}
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                {"Profile"}
                                            </th>
                                        </tr>
                                    </thead>
                                    <tbody class="bg-white divide-y divide-gray-200">
                                        {for page_data.items.iter().map(|player| {
                                            let player_id = player.id.clone();
                                            let navigator = navigator.clone();
                                            html! {
                                                <tr
                                                    class="hover:bg-gray-50 cursor-pointer clickable-row"
                                                    tabindex="0"
                                                    role="link"
                                                    onclick={{
                                                        let navigator = navigator.clone();
                                                        let player_id = player_id.clone();
                                                        Callback::from(move |_| {
                                                            navigator.push(&Route::PlayerProfile { player_id: player_id.clone() });
                                                        })
                                                    }}
                                                    onkeydown={{
                                                        let navigator = navigator.clone();
                                                        let player_id = player_id.clone();
                                                        on_activate_keydown(Callback::from(move |_| {
                                                            navigator.push(&Route::PlayerProfile { player_id: player_id.clone() });
                                                        }))
                                                    }}
                                                >
                                                    <td class="px-6 py-4 whitespace-nowrap">
                                                        <div class="text-sm font-medium text-gray-900">{&player.handle}</div>
                                                    </td>
                                                    <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-900">
                                                        {&player.firstname}
                                                    </td>
                                                    <td class="px-6 py-4 whitespace-nowrap text-sm text-blue-600 font-medium">
                                                        {"View →"}
                                                    </td>
                                                </tr>
                                            }
                                        })}
                                    </tbody>
                                </table>
                            </div>
                            <PaginationBar
                                page={page_data.page}
                                page_size={page_data.page_size}
                                total={page_data.total}
                                on_page_change={on_page_change}
                            />
                        }
                    } else {
                        <div class="p-8 text-center text-gray-500">{"No data"}</div>
                    }
                </div>
            </div>
        </div>
    }
}
