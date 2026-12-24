use crate::api::venues::browse_venues;
use crate::components::catalog::{PaginationBar, CATALOG_PAGE_SIZE};
use crate::components::clickable::on_activate_keydown;
use crate::components::user_feedback::{ListSkeleton, LoadError};
use crate::Route;
use gloo_timers::callback::Timeout;
use shared::{PagedList, VenueDto};
use yew::functional::use_mut_ref;
use yew::prelude::*;
use yew_router::prelude::*;

#[function_component(Venues)]
pub fn venues() -> Html {
    let navigator = use_navigator().unwrap();
    let draft_query = use_state(String::new);
    let query = use_state(String::new);
    let page = use_state(|| 1u32);
    let loading = use_state(|| true);
    let error = use_state(|| None::<String>);
    let results = use_state(|| None::<PagedList<VenueDto>>);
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
            wasm_bindgen_futures::spawn_local(async move {
                match browse_venues(&search_query, page_num, CATALOG_PAGE_SIZE).await {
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

    let on_query_input = {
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
        let draft_query = draft_query.clone();
        let query = query.clone();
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

    let active_filter_count = if query.trim().is_empty() { 0 } else { 1 };

    html! {
        <div class="min-h-screen bg-gray-50">
            <header class="app-bar-material p-4">
                <div class="container mx-auto flex justify-between items-center flex-wrap gap-3">
                    <div>
                        <h1 class="stg-heading text-2xl">{"Venues"}</h1>
                        <p class="text-sm text-muted">{"Find the tables where club contests happen."}</p>
                    </div>
                </div>
            </header>

            <main class="container mx-auto px-4 py-6">
                <div class="bg-white rounded-lg shadow-sm p-4 mb-6">
                    <div class="flex flex-col md:flex-row gap-4">
                        <div class="flex-1">
                            <input
                                type="text"
                                placeholder="Search venues..."
                                value={(*draft_query).clone()}
                                oninput={on_query_input}
                                class="w-full px-4 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-transparent"
                            />
                        </div>
                        <div class="flex gap-2">
                            <button
                                onclick={apply_filters.reform(|_| ())}
                                disabled={*loading}
                                class="px-6 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 disabled:opacity-50"
                            >
                                {if *loading { "Searching..." } else { "Search" }}
                            </button>
                            <button
                                onclick={clear_filters.reform(|_| ())}
                                class="px-4 py-2 border border-gray-300 rounded-lg hover:bg-gray-50"
                            >
                                {"Clear"}
                            </button>
                        </div>
                    </div>

                    if active_filter_count > 0 {
                        <div class="mt-3 flex flex-wrap gap-2">
                            <span class="inline-flex items-center gap-1 px-2 py-1 bg-gray-100 text-gray-800 text-xs rounded-full">
                                {format!("Query: {}", (*query).clone())}
                                <button type="button" onclick={clear_filters.reform(|_| ())} class="ml-1 text-gray-500 hover:text-gray-700" aria-label="Clear venue search">{"✕"}</button>
                            </span>
                        </div>
                    }
                </div>

                if *loading {
                    <ListSkeleton rows={8} />
                } else if let Some(err) = &*error {
                    <LoadError
                        resource="venues"
                        detail={err.clone()}
                        on_retry={{
                            let query = query.clone();
                            let page = page.clone();
                            let load_page = load_page.clone();
                            Callback::from(move |_| load_page.emit(((*query).clone(), *page)))
                        }}
                    />
                } else if let Some(page_data) = &*results {
                    <div class="bg-white rounded-lg shadow-sm overflow-hidden">
                        <div class="overflow-x-auto">
                            <table class="min-w-full divide-y divide-gray-200">
                                <thead class="bg-gray-50">
                                    <tr>
                                        <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Name"}</th>
                                        <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Address"}</th>
                                        <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Timezone"}</th>
                                        <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Source"}</th>
                                    </tr>
                                </thead>
                                <tbody class="bg-white divide-y divide-gray-200">
                                    {for page_data.items.iter().map(|v| {
                                        let venue_id = v.id.clone();
                                        let navigator = navigator.clone();
                                        html!{
                                            <tr
                                                class="hover:bg-gray-50 cursor-pointer clickable-row"
                                                tabindex="0"
                                                role="link"
                                                onclick={{
                                                    let navigator = navigator.clone();
                                                    let venue_id = venue_id.clone();
                                                    Callback::from(move |_| {
                                                        navigator.push(&Route::VenueDetails { venue_id: venue_id.clone() });
                                                    })
                                                }}
                                                onkeydown={{
                                                    let navigator = navigator.clone();
                                                    let venue_id = venue_id.clone();
                                                    on_activate_keydown(Callback::from(move |_| {
                                                        navigator.push(&Route::VenueDetails { venue_id: venue_id.clone() });
                                                    }))
                                                }}
                                            >
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-900">{&v.display_name}</td>
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-500">{v.formatted_address.clone()}</td>
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-500">{v.timezone.clone()}</td>
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-500">{format!("{:?}", v.source)}</td>
                                            </tr>
                                        }
                                    })}
                                </tbody>
                            </table>
                        </div>
                        if page_data.items.is_empty() {
                            <div class="p-8 text-center text-gray-500">{"No venues found"}</div>
                        } else {
                            <PaginationBar
                                page={page_data.page}
                                page_size={page_data.page_size}
                                total={page_data.total}
                                on_page_change={on_page_change}
                            />
                        }
                    </div>
                }
            </main>
        </div>
    }
}
