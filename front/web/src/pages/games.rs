use crate::api::games::browse_games;
use crate::components::catalog::{PaginationBar, CATALOG_PAGE_SIZE};
use crate::components::clickable::on_activate_keydown;
use crate::components::user_feedback::{ListSkeleton, LoadError};
use crate::Route;
use gloo_timers::callback::Timeout;
use shared::dto::game::GameDto;
use shared::PagedList;
use wasm_bindgen_futures::spawn_local;
use yew::functional::use_mut_ref;
use yew::prelude::*;
use yew_router::prelude::*;

#[function_component(Games)]
pub fn games() -> Html {
    let navigator = use_navigator().unwrap();

    let draft_query = use_state(String::new);
    let query = use_state(String::new);
    let page = use_state(|| 1u32);
    let results = use_state(|| None::<PagedList<GameDto>>);
    let loading = use_state(|| true);
    let error = use_state(|| None::<String>);
    let search_timeout = use_mut_ref(|| None::<Timeout>);

    let load_page = {
        let results = results.clone();
        let loading = loading.clone();
        let error = error.clone();
        Callback::from(move |(search_query, page_num): (String, u32)| {
            loading.set(true);
            error.set(None);
            let results = results.clone();
            let loading = loading.clone();
            let error = error.clone();
            spawn_local(async move {
                match browse_games(&search_query, page_num, CATALOG_PAGE_SIZE).await {
                    Ok(page) => {
                        results.set(Some(page));
                        error.set(None);
                    }
                    Err(e) => {
                        error.set(Some(e));
                        results.set(None);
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
                    <h1 class="stg-heading">{"Games"}</h1>
                    <p class="mt-2 text-gray-600">{"Browse and search games in your collection"}</p>
                </div>

                <div class="bg-white shadow rounded-lg p-6 mb-6">
                    <div class="flex flex-col sm:flex-row gap-4">
                        <div class="flex-1">
                            <label for="game-search" class="block text-sm font-medium text-gray-700 mb-2">
                                {"Search Games"}
                            </label>
                            <input
                                id="game-search"
                                type="text"
                                placeholder="Search by name, year, or description..."
                                value={(*draft_query).clone()}
                                oninput={on_query_change}
                                class="w-full px-3 py-2 border border-gray-300 rounded-md shadow-sm focus:outline-none focus:ring-blue-500 focus:border-blue-500"
                            />
                        </div>
                        <div class="flex items-end gap-2">
                            <button
                                onclick={apply_filters}
                                class="px-4 py-2 bg-blue-600 text-white rounded-md hover:bg-blue-700 focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2"
                            >
                                {"Search"}
                            </button>
                            <button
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
                            resource="games"
                            detail={error_msg.clone()}
                            on_retry={retry_load.clone()}
                        />
                    } else if let Some(page_data) = &*results {
                        if page_data.items.is_empty() {
                            <div class="p-8 text-center">
                                <h3 class="text-lg font-medium text-gray-900 mb-2">{"No Games Found"}</h3>
                                <p class="text-gray-500">{"Try adjusting your search criteria"}</p>
                            </div>
                        } else {
                            <div class="md:hidden divide-y divide-gray-200" data-testid="game-cards">
                                {for page_data.items.iter().map(|game| {
                                    let game_id = game.id.clone();
                                    let navigator = navigator.clone();
                                    html! {
                                        <button
                                            type="button"
                                            class="w-full text-left p-4 hover:bg-gray-50"
                                            onclick={Callback::from(move |_| {
                                                navigator.push(&Route::GameDetails { game_id: game_id.clone() });
                                            })}
                                        >
                                            <div class="text-sm font-medium text-gray-900">{&game.name}</div>
                                            <div class="mt-1 text-sm text-gray-500">
                                                {game.year_published.map(|y| y.to_string()).unwrap_or_else(|| "Year unknown".to_string())}
                                            </div>
                                            if let Some(description) = &game.description {
                                                <div class="mt-1 text-sm text-gray-500 line-clamp-2">{description}</div>
                                            }
                                        </button>
                                    }
                                })}
                            </div>
                            <div class="hidden md:block overflow-x-auto">
                                <table class="min-w-full divide-y divide-gray-200">
                                    <thead class="bg-gray-50">
                                        <tr>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                {"Name"}
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                {"Year Published"}
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                {"BGG ID"}
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                {"Source"}
                                            </th>
                                        </tr>
                                    </thead>
                                    <tbody class="bg-white divide-y divide-gray-200">
                                        {for page_data.items.iter().map(|game| {
                                            let game_id = game.id.clone();
                                            let navigator = navigator.clone();
                                            html! {
                                                <tr
                                                    class="hover:bg-gray-50 cursor-pointer clickable-row"
                                                    tabindex="0"
                                                    role="link"
                                                    onclick={{
                                                        let navigator = navigator.clone();
                                                        let game_id = game_id.clone();
                                                        Callback::from(move |_| {
                                                            navigator.push(&Route::GameDetails { game_id: game_id.clone() });
                                                        })
                                                    }}
                                                    onkeydown={{
                                                        let navigator = navigator.clone();
                                                        let game_id = game_id.clone();
                                                        on_activate_keydown(Callback::from(move |_| {
                                                            navigator.push(&Route::GameDetails { game_id: game_id.clone() });
                                                        }))
                                                    }}
                                                >
                                                    <td class="px-6 py-4 whitespace-nowrap">
                                                        <div class="text-sm font-medium text-gray-900">
                                                            {&game.name}
                                                        </div>
                                                        if let Some(description) = &game.description {
                                                            <div class="text-sm text-gray-500 truncate max-w-xs">
                                                                {description}
                                                            </div>
                                                        }
                                                    </td>
                                                    <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-900">
                                                        {game.year_published.map(|y| y.to_string()).unwrap_or_else(|| "Unknown".to_string())}
                                                    </td>
                                                    <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-900">
                                                        {game.bgg_id.map(|id| id.to_string()).unwrap_or_else(|| "N/A".to_string())}
                                                    </td>
                                                    <td class="px-6 py-4 whitespace-nowrap">
                                                        <span class="inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium bg-green-100 text-green-800">
                                                            {format!("{:?}", game.source)}
                                                        </span>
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
                    }
                </div>
            </div>
        </div>
    }
}
