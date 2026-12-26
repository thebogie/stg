use crate::analytics::events::{track_cta_create_contest_click, track_login_click};
use crate::api::contests::{contest_key_from_any, search_contests, ContestSearchItem};
use crate::auth::AuthContext;
use crate::components::user_feedback::{ListSkeleton, LoadError};
use crate::Route;
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;
use yew_router::prelude::*;

fn contest_games_label(contest: &ContestSearchItem) -> String {
    let names: Vec<String> = contest
        .games
        .iter()
        .filter_map(|game| {
            game.get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect();
    if names.is_empty() {
        "Game night".to_string()
    } else {
        names.join(", ")
    }
}

fn contest_venue_label(contest: &ContestSearchItem) -> String {
    contest
        .venue
        .as_ref()
        .and_then(|venue| {
            venue
                .get("displayName")
                .or_else(|| venue.get("display_name"))
                .or_else(|| venue.get("name"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|name| !name.is_empty())
        })
        .unwrap_or("Venue TBD")
        .to_string()
}

#[function_component(Home)]
pub fn home() -> Html {
    let auth = use_context::<AuthContext>().expect("Auth context not found");
    let navigator = use_navigator().unwrap();
    let recent = use_state(|| None::<Vec<ContestSearchItem>>);
    let loading = use_state(|| true);
    let error = use_state(|| None::<String>);
    let retry_tick = use_state(|| 0u32);

    {
        let recent = recent.clone();
        let loading = loading.clone();
        let error = error.clone();
        let retry_tick = *retry_tick;
        let signed_in = auth.state.player.is_some();
        use_effect_with((retry_tick, signed_in), move |(_, signed_in)| {
            if *signed_in {
                loading.set(true);
                error.set(None);
                spawn_local(async move {
                    let params = [
                        ("scope", "all".to_string()),
                        ("page", "1".to_string()),
                        ("page_size", "5".to_string()),
                        ("sort_by", "start".to_string()),
                        ("sort_dir", "desc".to_string()),
                    ];
                    match search_contests(&params).await {
                        Ok(results) => {
                            recent.set(Some(results.items));
                            loading.set(false);
                        }
                        Err(e) => {
                            error.set(Some(e));
                            loading.set(false);
                        }
                    }
                });
            } else {
                loading.set(false);
            }
            || ()
        });
    }

    let on_record = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            track_cta_create_contest_click("hero");
            navigator.push(&Route::Contest);
        })
    };

    let on_login = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            track_login_click("hero", false);
            navigator.push(&Route::Login);
        })
    };

    let on_leaderboards = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Leaderboards);
        })
    };

    let on_help = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Help);
        })
    };

    let on_contests = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Contests);
        })
    };

    html! {
        <div class="stg-page">
            <div class="stg-page-inner">
                <div class="stg-card p-6 sm:p-8 mb-8">
                    <p class="text-sm font-semibold tracking-wide uppercase text-felt mb-2">{"Smack Talk Gaming"}</p>
                    <h1 class="stg-heading mb-3">{"Log the games you actually played"}</h1>
                    <p class="text-muted text-lg max-w-2xl mb-6">
                        {"STG is a club contest log. Record venue, games, players, and outcomes after the table is done, then follow ratings and history."}
                    </p>
                    <div class="flex flex-col sm:flex-row gap-3">
                        if auth.state.player.is_some() {
                            <button onclick={on_record} class="stg-btn px-6">
                                {"Record contest"}
                            </button>
                            <button onclick={on_contests} class="stg-btn-secondary px-6">
                                {"Browse contests"}
                            </button>
                        } else {
                            <button onclick={on_login} class="stg-btn px-6">
                                {"Log in"}
                            </button>
                        }
                        <button onclick={on_leaderboards} class="stg-btn-secondary px-6">
                            {"Leaderboards"}
                        </button>
                        <button onclick={on_help} class="stg-btn-secondary px-6">
                            {"Help"}
                        </button>
                    </div>
                </div>

                <div class="grid grid-cols-1 md:grid-cols-3 gap-4 mb-8">
                    <div class="stg-card p-5">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"Record after play"}</h2>
                        <p class="text-sm text-muted">{"Add the venue, games, players, and finishing order once the session is over."}</p>
                    </div>
                    <div class="stg-card p-5">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"Keep club history"}</h2>
                        <p class="text-sm text-muted">{"Find past contests by game, venue, or player and open a contest for the full result."}</p>
                    </div>
                    <div class="stg-card p-5">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"Follow ratings"}</h2>
                        <p class="text-sm text-muted">{"Leaderboards rank players within a category. Scores stay tied to each game."}</p>
                    </div>
                </div>

                if auth.state.player.is_some() {
                    <div class="stg-card p-5 sm:p-6">
                        <div class="flex items-center justify-between gap-3 mb-4">
                            <h2 class="font-serif text-2xl font-semibold text-ink">{"Recent contests"}</h2>
                            <Link<Route> to={Route::Contests} classes="text-sm font-semibold text-felt hover:text-felt-700">
                                {"View all"}
                            </Link<Route>>
                        </div>
                        if *loading {
                            <ListSkeleton rows={4} />
                        } else if let Some(err) = &*error {
                            <LoadError
                                resource="recent contests"
                                detail={err.clone()}
                                on_retry={{
                                    let retry_tick = retry_tick.clone();
                                    Callback::from(move |_| retry_tick.set(*retry_tick + 1))
                                }}
                            />
                        } else if let Some(items) = &*recent {
                            if items.is_empty() {
                                <p class="text-muted">{"No contests recorded yet. Record the first one after your next game."}</p>
                            } else {
                                <ul class="divide-y divide-[#e4d9c5]">
                                    {for items.iter().map(|contest| {
                                        let key = contest_key_from_any(&contest.id);
                                        html! {
                                            <li class="py-3 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-1">
                                                <div>
                                                    <Link<Route>
                                                        to={Route::ContestDetails { contest_id: key }}
                                                        classes="font-semibold text-ink hover:text-felt"
                                                    >
                                                        {contest.name.clone()}
                                                    </Link<Route>>
                                                    <p class="text-sm text-muted">
                                                        {format!("{} · {}", contest_games_label(contest), contest_venue_label(contest))}
                                                    </p>
                                                </div>
                                                <span class="text-xs text-muted">{contest.start.clone()}</span>
                                            </li>
                                        }
                                    })}
                                </ul>
                            }
                        }
                    </div>
                }
            </div>
        </div>
    }
}
