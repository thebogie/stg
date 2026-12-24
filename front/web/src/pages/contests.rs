use crate::api::contests::{contest_key_from_any, search_contests, ContestSearchResponse};
use crate::components::contest::thumbnail::ContestThumbnail;
use crate::api::ai::{ai_ask, ai_ask_my_view, AiClarify};
use crate::api::games::{get_all_games, search_games};
use crate::api::players::search_players;
use crate::api::venues::get_all_venues;
use crate::auth::AuthContext;
use crate::components::clickable::on_activate_keydown;
use crate::components::user_feedback::{ListSkeleton, LoadError};
use crate::pages::contest::CONTEST_SUBMITTED_MODERATION_FLASH;
use crate::Route;
use chrono::DateTime;
use gloo_storage::{SessionStorage, Storage};
use gloo_timers::callback::Timeout;
use shared::dto::contest::{effective_duration_minutes, format_duration_minutes};
use shared::dto::player::PlayerDto;
use shared::{GameDto, VenueDto};
use std::rc::Rc;
use web_sys::js_sys;
use yew::functional::use_mut_ref;
use yew::prelude::*;
use yew_router::prelude::*;

#[derive(Properties, PartialEq)]
pub struct ContestsProps {
    /// When set (e.g. from Profile → Game Performance → game link), contests list is filtered to this game and scope set to "mine".
    #[prop_or_default]
    pub initial_game_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchState {
    pub query: String,
    /// Inclusive range lower bound on contest `start` (API `start_from`).
    pub start_from: String,
    /// Inclusive range upper bound on contest `start` (API `start_to`).
    pub start_to: String,
    pub venue_id: String,
    pub game_ids: Vec<String>,
    pub player_ids: Vec<String>,
    pub scope: String,
    pub page: u32,
    pub page_size: u32,
    pub sort_by: String,
    pub sort_dir: String,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            start_from: String::new(),
            start_to: String::new(),
            venue_id: String::new(),
            game_ids: Vec::new(),
            player_ids: Vec::new(),
            scope: "all".to_string(),
            page: 1,
            page_size: 20,
            sort_by: "start".to_string(),
            sort_dir: "desc".to_string(),
        }
    }
}

#[function_component(Contests)]
pub fn contests(props: &ContestsProps) -> Html {
    let auth = use_context::<AuthContext>().expect("Auth context not found");
    let navigator = use_navigator().unwrap();

    // When opening from Profile → Game Performance → game link, pre-fill game filter and "My Contests"
    let initial_state = {
        if let Some(ref g) = props.initial_game_id {
            let game_id_full = if g.starts_with("game/") || g.contains(':') {
                g.clone()
            } else {
                format!("game/{}", g)
            };
            SearchState {
                game_ids: vec![game_id_full],
                scope: "mine".to_string(),
                ..SearchState::default()
            }
        } else {
            SearchState::default()
        }
    };

    // Active filters used for querying
    let search_state = use_state(|| initial_state.clone());
    // Draft filters edited in the UI before applying
    let draft_state = use_state(|| initial_state.clone());
    let search_results = use_state(|| None::<ContestSearchResponse>);
    let loading = use_state(|| false);
    let error = use_state(|| None::<String>);
    let venues = use_state(|| Vec::<VenueDto>::new());
    let games = use_state(|| Vec::<GameDto>::new());
    let draft_players = use_state(|| Vec::<PlayerDto>::new());
    let selected_players = use_state(|| Vec::<PlayerDto>::new());
    let game_search_query = use_state(|| String::new());
    let game_search_results = use_state(|| Vec::<GameDto>::new());
    let player_search_query = use_state(|| String::new());
    let player_search_results = use_state(|| Vec::<PlayerDto>::new());
    let show_filters = use_state(|| props.initial_game_id.is_some());
    let show_undo = use_state(|| false);
    let last_applied_state = use_state(|| SearchState::default());
    let last_applied_players = use_state(|| Vec::<PlayerDto>::new());
    let undo_timeout = use_mut_ref(|| None::<Timeout>);
    let apply_timeout = use_mut_ref(|| None::<Timeout>);
    let submit_moderation_flash = use_state(|| None::<String>);

    // --- AI: Ask STG (MVP) ---
    let ask_text = use_state(String::new);
    let ask_loading = use_state(|| false);
    let ask_error = use_state(|| None::<String>);
    let ask_answer = use_state(|| None::<String>);
    let ask_warnings = use_state(|| Vec::<String>::new());
    let ask_clarify = use_state(|| None::<AiClarify>);
    let ask_my_view = use_state(|| false);

    let on_ask_input = {
        let ask_text = ask_text.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlTextAreaElement = e.target_unchecked_into();
            ask_text.set(input.value());
        })
    };

    let on_ask_submit = {
        let ask_text = ask_text.clone();
        let ask_loading = ask_loading.clone();
        let ask_error = ask_error.clone();
        let ask_answer = ask_answer.clone();
        let ask_warnings = ask_warnings.clone();
        let ask_clarify = ask_clarify.clone();
        let ask_my_view = ask_my_view.clone();
        let auth_state = auth.state.clone();
        Callback::from(move |_| {
            let q = (*ask_text).trim().to_string();
            if q.is_empty() {
                ask_error.set(Some("Type a question first.".to_string()));
                return;
            }
            if *ask_my_view && auth_state.player.is_none() {
                ask_error.set(Some("Log in to use Ask STG (My view).".to_string()));
                return;
            }
            ask_loading.set(true);
            ask_error.set(None);
            ask_answer.set(None);
            ask_warnings.set(vec![]);
            ask_clarify.set(None);
            let ask_answer = ask_answer.clone();
            let ask_warnings = ask_warnings.clone();
            let ask_clarify = ask_clarify.clone();
            let ask_error = ask_error.clone();
            let ask_loading = ask_loading.clone();
            let my_view = *ask_my_view;
            wasm_bindgen_futures::spawn_local(async move {
                let res = if my_view {
                    ai_ask_my_view(q).await
                } else {
                    ai_ask(q).await
                };
                match res {
                    Ok(resp) => {
                        ask_answer.set(Some(resp.answer));
                        ask_warnings.set(resp.warnings);
                        ask_clarify.set(resp.clarify);
                    }
                    Err(e) => ask_error.set(Some(e)),
                }
                ask_loading.set(false);
            });
        })
    };

    let on_ask_clarify_choice = {
        let ask_text = ask_text.clone();
        let ask_loading = ask_loading.clone();
        let ask_error = ask_error.clone();
        let ask_answer = ask_answer.clone();
        let ask_warnings = ask_warnings.clone();
        let ask_clarify = ask_clarify.clone();
        let ask_my_view = ask_my_view.clone();
        let auth_state = auth.state.clone();
        Callback::from(move |question: String| {
            ask_text.set(question.clone());
            if *ask_my_view && auth_state.player.is_none() {
                ask_error.set(Some("Log in to use Ask STG (My view).".to_string()));
                return;
            }
            ask_loading.set(true);
            ask_error.set(None);
            ask_answer.set(None);
            ask_warnings.set(vec![]);
            ask_clarify.set(None);
            let ask_answer = ask_answer.clone();
            let ask_warnings = ask_warnings.clone();
            let ask_clarify = ask_clarify.clone();
            let ask_error = ask_error.clone();
            let ask_loading = ask_loading.clone();
            let my_view = *ask_my_view;
            wasm_bindgen_futures::spawn_local(async move {
                let res = if my_view {
                    ai_ask_my_view(question).await
                } else {
                    ai_ask(question).await
                };
                match res {
                    Ok(resp) => {
                        ask_answer.set(Some(resp.answer));
                        ask_warnings.set(resp.warnings);
                        ask_clarify.set(resp.clarify);
                    }
                    Err(e) => ask_error.set(Some(e)),
                }
                ask_loading.set(false);
            });
        })
    };

    {
        let submit_moderation_flash = submit_moderation_flash.clone();
        use_effect_with((), move |_| {
            if let Ok(v) = SessionStorage::get::<String>(CONTEST_SUBMITTED_MODERATION_FLASH) {
                if v == "1" {
                    let _ = SessionStorage::delete(CONTEST_SUBMITTED_MODERATION_FLASH);
                    submit_moderation_flash.set(Some(
                        "Submitted for review. It will appear in public listings after a moderator approves it. Community moderation is not legal advice."
                            .to_string(),
                    ));
                    if let Some(w) = web_sys::window() {
                        let _ = w.scroll_to_with_x_and_y(0.0, 0.0);
                    }
                }
            }
            || ()
        });
    }

    let on_create_contest = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Contest);
        })
    };

    // Load venues and games on mount
    {
        let venues = venues.clone();
        let games = games.clone();
        use_effect_with((), move |_| {
            let venues = venues.clone();
            let games = games.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(venue_list) = get_all_venues().await {
                    venues.set(venue_list);
                }
                if let Ok(game_list) = get_all_games().await {
                    games.set(game_list);
                }
            });
        });
    }

    // Search function (uses provided state)
    let perform_search = {
        let search_results = search_results.clone();
        let loading = loading.clone();
        let error = error.clone();
        Callback::from(move |state: SearchState| {
            let search_results = search_results.clone();
            let loading = loading.clone();
            let error = error.clone();

            loading.set(true);
            error.set(None);

            wasm_bindgen_futures::spawn_local(async move {
                let mut params = Vec::new();

                if !state.query.is_empty() {
                    params.push(("q", state.query.clone()));
                }
                if !state.start_from.is_empty() {
                    params.push(("start_from", state.start_from.clone()));
                }
                if !state.start_to.is_empty() {
                    params.push(("start_to", state.start_to.clone()));
                }
                if !state.venue_id.is_empty() {
                    params.push(("venue_id", state.venue_id.clone()));
                }
                if !state.game_ids.is_empty() {
                    let csv = state.game_ids.join(",");
                    params.push(("game_ids", csv));
                }
                // Send player_id only when a player has been selected
                if !state.player_ids.is_empty() {
                    // Backend currently supports a single player_id; use the first selected
                    params.push(("player_id", state.player_ids[0].clone()));
                }
                // Scope is already set appropriately in state (defaults to 'all' when unauthenticated)
                params.push(("scope", state.scope.clone()));
                params.push(("page", state.page.to_string()));
                params.push(("page_size", state.page_size.to_string()));
                params.push(("sort_by", state.sort_by.clone()));
                params.push(("sort_dir", state.sort_dir.clone()));

                match search_contests(&params).await {
                    Ok(results) => {
                        gloo::console::log!("Search returned", results.items.len(), "contests");
                        if let Some(first_contest) = results.items.first() {
                            gloo::console::log!("First contest ID:", &first_contest.id);
                        }
                        search_results.set(Some(results));
                        loading.set(false);
                    }
                    Err(e) => {
                        error.set(Some(e));
                        loading.set(false);
                    }
                }
            });
        })
    };

    let apply_instant = {
        let search_state = search_state.clone();
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let selected_players = selected_players.clone();
        let last_applied_state = last_applied_state.clone();
        let last_applied_players = last_applied_players.clone();
        let perform_search = perform_search.clone();
        let show_undo = show_undo.clone();
        let undo_timeout = undo_timeout.clone();
        Callback::from(
            move |(next_state, next_players): (SearchState, Vec<PlayerDto>)| {
                let prev_state = (*search_state).clone();
                let prev_players = (*selected_players).clone();
                last_applied_state.set(prev_state);
                last_applied_players.set(prev_players);

                search_state.set(next_state.clone());
                draft_state.set(next_state.clone());
                selected_players.set(next_players.clone());
                draft_players.set(next_players);
                perform_search.emit(next_state);

                show_undo.set(true);
                if let Some(timeout) = undo_timeout.borrow_mut().take() {
                    timeout.cancel();
                }
                let show_undo = show_undo.clone();
                *undo_timeout.borrow_mut() = Some(Timeout::new(5000, move || {
                    show_undo.set(false);
                }));
            },
        )
    };

    let schedule_apply = {
        let apply_timeout = apply_timeout.clone();
        let apply_instant = apply_instant.clone();
        Rc::new(
            move |next_state: SearchState, next_players: Vec<PlayerDto>, delay_ms: u32| {
                if let Some(timeout) = apply_timeout.borrow_mut().take() {
                    timeout.cancel();
                }
                let apply_instant = apply_instant.clone();
                *apply_timeout.borrow_mut() = Some(Timeout::new(delay_ms, move || {
                    apply_instant.emit((next_state, next_players));
                }));
            },
        )
    };

    // Initial search on mount
    {
        let perform_search = perform_search.clone();
        let search_state = search_state.clone();
        let last_applied_state = last_applied_state.clone();
        use_effect_with((), move |_| {
            let initial = (*search_state).clone();
            last_applied_state.set(initial.clone());
            perform_search.emit(initial);
        });
    }

    // If not authenticated, default scope to 'all' so search doesn't request 'mine'
    {
        let auth = auth.clone();
        let search_state = search_state.clone();
        let perform_search = perform_search.clone();
        use_effect_with((), move |_| {
            if auth.state.player.is_none() {
                let mut state = (*search_state).clone();
                if state.scope != "all" {
                    state.scope = "all".to_string();
                    search_state.set(state.clone());
                    perform_search.emit(state);
                }
            }
            || ()
        });
    }

    // Input handlers (write to draft_state only)
    let on_query_change = {
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let schedule_apply = schedule_apply.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            let mut state = (*draft_state).clone();
            state.query = input.value();
            state.page = 1;
            draft_state.set(state.clone());
            schedule_apply(state, (*draft_players).clone(), 300);
        })
    };

    let on_scope_change = {
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |e: Event| {
            let input: web_sys::HtmlSelectElement = e.target_unchecked_into();
            let mut state = (*draft_state).clone();
            state.scope = input.value();
            state.page = 1;
            draft_state.set(state.clone());
            apply_instant.emit((state, (*draft_players).clone()));
        })
    };

    let on_venue_filter_change = {
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |e: Event| {
            let input: web_sys::HtmlSelectElement = e.target_unchecked_into();
            let mut state = (*draft_state).clone();
            state.venue_id = input.value();
            state.page = 1;
            draft_state.set(state.clone());
            apply_instant.emit((state, (*draft_players).clone()));
        })
    };

    let _on_games_filter_change = {
        let draft_state = draft_state.clone();
        Callback::from(move |e: Event| {
            let input: web_sys::HtmlSelectElement = e.target_unchecked_into();
            let selected_options = input.selected_options();
            let mut game_ids = Vec::new();
            for i in 0..selected_options.length() {
                if let Some(option) = selected_options.item(i) {
                    // Option elements are just Element types in web_sys
                    // Get the value from the value attribute
                    if let Some(value) = option.get_attribute("value") {
                        game_ids.push(value);
                    }
                }
            }
            let mut state = (*draft_state).clone();
            state.game_ids = game_ids;
            draft_state.set(state);
        })
    };

    // Typeahead search handlers
    let on_game_search_input = {
        let query_state = game_search_query.clone();
        let results_state = game_search_results.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            let q = input.value();
            query_state.set(q.clone());
            let results_state = results_state.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if q.len() >= 2 {
                    match search_games(&q).await {
                        Ok(list) => results_state.set(list),
                        Err(_) => results_state.set(Vec::new()),
                    }
                } else {
                    results_state.set(Vec::new());
                }
            });
        })
    };

    let on_pick_game = {
        let draft_state = draft_state.clone();
        let query_state = game_search_query.clone();
        let results_state = game_search_results.clone();
        let draft_players = draft_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |game: GameDto| {
            let mut state = (*draft_state).clone();
            if !state.game_ids.iter().any(|id| id == &game.id) {
                state.game_ids.push(game.id.clone());
            }
            state.page = 1;
            draft_state.set(state.clone());
            query_state.set(String::new());
            results_state.set(Vec::new());
            apply_instant.emit((state, (*draft_players).clone()));
        })
    };

    let on_player_search_input = {
        let query_state = player_search_query.clone();
        let results_state = player_search_results.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            let q = input.value();
            gloo::console::log!("[DEBUG] Player search input changed:", &q);
            query_state.set(q.clone());
            let results_state = results_state.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if q.len() >= 2 {
                    match search_players(&q, 10).await {
                        Ok(list) => {
                            gloo::console::log!("[DEBUG] Player search results:", list.len());
                            results_state.set(list)
                        }
                        Err(e) => {
                            gloo::console::log!("[DEBUG] Player search error:", &e);
                            results_state.set(Vec::new())
                        }
                    }
                } else {
                    results_state.set(Vec::new());
                }
            });
        })
    };

    let on_pick_player = {
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let query_state = player_search_query.clone();
        let results_state = player_search_results.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |player: PlayerDto| {
            let mut ids_state = (*draft_state).clone();
            if !ids_state.player_ids.iter().any(|id| id == &player.id) {
                ids_state.player_ids.push(player.id.clone());
            }
            ids_state.page = 1;
            draft_state.set(ids_state.clone());
            let mut players = (*draft_players).clone();
            if !players.iter().any(|p| p.id == player.id) {
                players.push(player);
            }
            draft_players.set(players.clone());
            query_state.set(String::new());
            results_state.set(Vec::new());
            apply_instant.emit((ids_state, players));
        })
    };

    let on_start_from_change = {
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let schedule_apply = schedule_apply.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            let mut state = (*draft_state).clone();
            state.start_from = input.value();
            state.page = 1;
            draft_state.set(state.clone());
            schedule_apply(state, (*draft_players).clone(), 300);
        })
    };

    let on_start_to_change = {
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let schedule_apply = schedule_apply.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            let mut state = (*draft_state).clone();
            state.start_to = input.value();
            state.page = 1;
            draft_state.set(state.clone());
            schedule_apply(state, (*draft_players).clone(), 300);
        })
    };

    let clear_filters = {
        let draft_state = draft_state.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |_| {
            let mut cleared = SearchState::default();
            // Preserve current scope if user has no admin access guard below
            cleared.scope = (*draft_state).scope.clone();
            draft_state.set(cleared.clone());
            apply_instant.emit((cleared, Vec::new()));
        })
    };

    let on_page_change = {
        let search_state = search_state.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |page: u32| {
            let mut state = (*search_state).clone();
            state.page = page;
            apply_instant.emit((state, (*selected_players).clone()));
        })
    };

    let on_sort_change = {
        let search_state = search_state.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |(sort_by, sort_dir): (String, String)| {
            let mut state = (*search_state).clone();
            state.sort_by = sort_by;
            state.sort_dir = sort_dir;
            state.page = 1; // Reset to first page
            apply_instant.emit((state, (*selected_players).clone()));
        })
    };

    let toggle_filters = {
        let show_filters = show_filters.clone();
        Callback::from(move |_| {
            show_filters.set(!*show_filters);
        })
    };

    // Helper function to format time in venue timezone
    let format_time = |time_str: &str, venue: &Option<serde_json::Value>| {
        if let Ok(utc_time) = DateTime::parse_from_rfc3339(time_str) {
            // Get venue timezone, fallback to UTC
            let timezone = if let Some(venue) = venue {
                venue
                    .get("timezone")
                    .and_then(|v| v.as_str())
                    .unwrap_or("UTC")
            } else {
                "UTC"
            };

            // Convert to venue timezone using JavaScript
            let js_code = format!(
                r#"
                (function() {{
                    const utcDate = new Date('{}');
                    const options = {{
                        timeZone: '{}',
                        year: 'numeric',
                        day: '2-digit',
                        month: '2-digit',
                        hour: '2-digit',
                        minute: '2-digit',
                        hour12: false
                    }};
                    const formatted = utcDate.toLocaleString('en-US', options);
                    const offset = utcDate.toLocaleString('en-US', {{
                        timeZone: '{}',
                        timeZoneName: 'short'
                    }}).split(' ').pop();
                    return formatted + ' ' + offset;
                }})()
                "#,
                utc_time.to_rfc3339(),
                timezone,
                timezone
            );

            // Execute JavaScript to get properly formatted time
            if let Ok(result) = js_sys::eval(&js_code) {
                if let Some(formatted) = result.as_string() {
                    return formatted;
                }
            }

            // Fallback: just format with timezone name
            format!("{} {}", utc_time.format("%d/%m/%Y %H:%M"), timezone)
        } else {
            time_str.to_string()
        }
    };

    let contest_duration_label = |contest: &crate::api::contests::ContestSearchItem| {
        let start = DateTime::parse_from_rfc3339(&contest.start).ok();
        let stop = DateTime::parse_from_rfc3339(&contest.stop).ok();
        match (start, stop) {
            (Some(start), Some(stop)) => format_duration_minutes(effective_duration_minutes(
                contest.duration_minutes,
                start,
                stop,
            )),
            _ => contest
                .duration_minutes
                .map(format_duration_minutes)
                .unwrap_or_else(|| "Unknown".to_string()),
        }
    };

    // Extract values for use in HTML
    let current_page = search_state.page;
    let current_page_size = search_state.page_size;
    // Active filter chips and count (based on applied search_state)
    let active_filter_count = {
        let mut c = 0u32;
        if !search_state.query.is_empty() {
            c += 1;
        }
        if !search_state.start_from.is_empty() {
            c += 1;
        }
        if !search_state.start_to.is_empty() {
            c += 1;
        }
        if !search_state.venue_id.is_empty() {
            c += 1;
        }
        c + (search_state.game_ids.len() as u32) + (selected_players.len() as u32)
    };

    let undo_changes = {
        let last_applied_state = last_applied_state.clone();
        let last_applied_players = last_applied_players.clone();
        let search_state = search_state.clone();
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let selected_players = selected_players.clone();
        let perform_search = perform_search.clone();
        let show_undo = show_undo.clone();
        Callback::from(move |_| {
            let prev_state = (*last_applied_state).clone();
            let prev_players = (*last_applied_players).clone();
            search_state.set(prev_state.clone());
            draft_state.set(prev_state.clone());
            selected_players.set(prev_players.clone());
            draft_players.set(prev_players.clone());
            perform_search.emit(prev_state);
            show_undo.set(false);
        })
    };

    // Removal handlers update both draft and active states and trigger a search
    let remove_query = {
        let draft_state = draft_state.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |_| {
            let mut next_draft = (*draft_state).clone();
            next_draft.query.clear();
            draft_state.set(next_draft.clone());
            let mut next_active = (*draft_state).clone();
            next_active.query.clear();
            next_active.page = 1;
            apply_instant.emit((next_active, (*selected_players).clone()));
        })
    };

    let remove_start_from = {
        let draft_state = draft_state.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |_| {
            let mut d = (*draft_state).clone();
            d.start_from.clear();
            draft_state.set(d.clone());
            let mut s = (*draft_state).clone();
            s.start_from.clear();
            s.page = 1;
            apply_instant.emit((s, (*selected_players).clone()));
        })
    };

    let remove_start_to = {
        let draft_state = draft_state.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |_| {
            let mut d = (*draft_state).clone();
            d.start_to.clear();
            draft_state.set(d.clone());
            let mut s = (*draft_state).clone();
            s.start_to.clear();
            s.page = 1;
            apply_instant.emit((s, (*selected_players).clone()));
        })
    };

    let remove_venue = {
        let draft_state = draft_state.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |_| {
            let mut d = (*draft_state).clone();
            d.venue_id.clear();
            draft_state.set(d.clone());
            let mut s = (*draft_state).clone();
            s.venue_id.clear();
            s.page = 1;
            apply_instant.emit((s, (*selected_players).clone()));
        })
    };

    let remove_game = {
        let draft_state = draft_state.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |game_id: String| {
            let mut d = (*draft_state).clone();
            d.game_ids.retain(|g| g != &game_id);
            draft_state.set(d.clone());
            let mut s = (*draft_state).clone();
            s.game_ids.retain(|g| g != &game_id);
            s.page = 1;
            apply_instant.emit((s, (*selected_players).clone()));
        })
    };

    let remove_player = {
        let draft_state = draft_state.clone();
        let draft_players = draft_players.clone();
        let selected_players = selected_players.clone();
        let apply_instant = apply_instant.clone();
        Callback::from(move |player_id: String| {
            let mut d = (*draft_state).clone();
            d.player_ids.retain(|g| g != &player_id);
            draft_state.set(d.clone());
            let mut dp = (*draft_players).clone();
            dp.retain(|p| p.id != player_id);
            let mut sp = (*selected_players).clone();
            sp.retain(|p| p.id != player_id);
            let mut s = (*draft_state).clone();
            s.player_ids.retain(|g| g != &player_id);
            s.page = 1;
            apply_instant.emit((s, sp.clone()));
            draft_players.set(dp);
            selected_players.set(sp);
        })
    };

    // Precompute all filter chips to avoid complex logic inside html! arms
    let filter_chips: Html = {
        let mut chips: Vec<Html> = Vec::new();
        if !search_state.query.is_empty() {
            chips.push(html!{
                <span class="inline-flex items-center gap-1 px-2 py-1 bg-gray-100 text-gray-800 text-xs rounded-full">
                    {format!("Query: {}", search_state.query)}
                    <button type="button" onclick={remove_query.reform(|_| ())} class="ml-1 text-gray-500 hover:text-gray-700" aria-label="Remove query filter">{"✕"}</button>
                </span>
            });
        }
        if !search_state.start_from.is_empty() {
            chips.push(html!{
                <span class="inline-flex items-center gap-1 px-2 py-1 bg-gray-100 text-gray-800 text-xs rounded-full">
                    {format!("Started from {}", search_state.start_from)}
                    <button type="button" onclick={remove_start_from.reform(|_| ())} class="ml-1 text-gray-500 hover:text-gray-700" aria-label="Remove start date filter">{"✕"}</button>
                </span>
            });
        }
        if !search_state.start_to.is_empty() {
            chips.push(html!{
                <span class="inline-flex items-center gap-1 px-2 py-1 bg-gray-100 text-gray-800 text-xs rounded-full">
                    {format!("Started through {}", search_state.start_to)}
                    <button type="button" onclick={remove_start_to.reform(|_| ())} class="ml-1 text-gray-500 hover:text-gray-700" aria-label="Remove end date filter">{"✕"}</button>
                </span>
            });
        }
        if !search_state.venue_id.is_empty() {
            let venue_name = venues
                .iter()
                .find(|v| v.id == search_state.venue_id)
                .map(|v| v.display_name.clone())
                .unwrap_or_else(|| "Venue".to_string());
            chips.push(html!{
                <span class="inline-flex items-center gap-1 px-2 py-1 bg-gray-100 text-gray-800 text-xs rounded-full">
                    {format!("Venue: {}", venue_name)}
                    <button type="button" onclick={remove_venue.reform(|_| ())} class="ml-1 text-gray-500 hover:text-gray-700" aria-label="Remove venue filter">{"✕"}</button>
                </span>
            });
        }
        for gid in &search_state.game_ids {
            let name = games
                .iter()
                .find(|g| g.id == *gid)
                .map(|g| g.name.clone())
                .unwrap_or_else(|| "Game".to_string());
            let remove_game_cb = {
                let remove_game = remove_game.clone();
                let gid_clone = gid.clone();
                Callback::from(move |_| remove_game.emit(gid_clone.clone()))
            };
            chips.push(html!{
                <span class="inline-flex items-center gap-1 px-2 py-1 bg-blue-50 text-blue-800 text-xs rounded-full">
                    {format!("Game: {}", name)}
                    <button type="button" onclick={remove_game_cb} class="ml-1" aria-label="Remove game filter">{"✕"}</button>
                </span>
            });
        }
        for p in &*selected_players {
            let pid = p.id.clone();
            let remove_player_cb = {
                let remove_player = remove_player.clone();
                Callback::from(move |_| remove_player.emit(pid.clone()))
            };
            chips.push(html!{
                <span class="inline-flex items-center gap-1 px-2 py-1 bg-purple-100 text-purple-800 text-xs rounded-full">
                    {format!("Player: {} ({})", p.handle, p.email)}
                    <button type="button" onclick={remove_player_cb} class="ml-1 text-purple-500 hover:text-purple-700" aria-label="Remove player filter">{"✕"}</button>
                </span>
            });
        }
        html! { <>{ for chips }</> }
    };

    html! {
        <div class="min-h-screen bg-gray-50">
            <header class="app-bar-material p-4">
                <div class="container mx-auto flex justify-between items-center flex-wrap gap-3">
                    <div>
                        <h1 class="stg-heading text-2xl">{"Contests"}</h1>
                        <p class="text-sm text-muted">{"Search club history, then open a contest for the full result."}</p>
                    </div>
                    if auth.state.player.is_some() {
                        <button
                            onclick={on_create_contest.clone()}
                            class="stg-btn px-6"
                        >
                            {"Record contest"}
                        </button>
                    }
                </div>
            </header>

            <main class="container mx-auto px-4 py-6">
                if let Some(msg) = (*submit_moderation_flash).clone() {
                    <div class="mb-4 rounded-lg border border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-950">
                        {msg}
                    </div>
                }
                // AI: Ask STG (MVP)
                <div class="stg-card p-4 mb-6">
                    <div class="flex items-center justify-between gap-3 mb-3">
                        <h2 class="text-sm font-semibold text-ink">{"Ask STG"}</h2>
                        <div class="flex items-center gap-2">
                            <label class="inline-flex items-center gap-2 text-xs text-gray-600">
                                <input
                                    type="checkbox"
                                    checked={*ask_my_view}
                                    onchange={{
                                        let ask_my_view = ask_my_view.clone();
                                        Callback::from(move |e: Event| {
                                            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                            ask_my_view.set(input.checked());
                                        })
                                    }}
                                />
                                {"My view"}
                            </label>
                            if *ask_my_view {
                                <span class="text-[10px] px-2 py-1 rounded-full bg-blue-50 text-blue-700 border border-blue-200">
                                    {"Uses your account permissions"}
                                </span>
                            } else {
                                <span class="text-[10px] px-2 py-1 rounded-full bg-gray-50 text-gray-600 border border-gray-200">
                                    {"Public"}
                                </span>
                            }
                        </div>
                    </div>
                    <textarea
                        value={(*ask_text).clone()}
                        oninput={on_ask_input}
                        placeholder="Ask about contests, players, venues… (e.g. “Top 5 win rates in Catan last 90 days”)"
                        class="w-full min-h-[88px] px-3 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-transparent text-sm"
                        maxlength="500"
                    />
                    <div class="mt-3 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
                        <div class="text-xs text-gray-500">
                            {format!("{}/500", (*ask_text).chars().count())}
                        </div>
                        <button
                            type="button"
                            onclick={on_ask_submit}
                            disabled={*ask_loading}
                            class="px-4 py-2 rounded-lg bg-blue-600 text-white text-sm font-medium hover:bg-blue-700 disabled:opacity-50 disabled:cursor-not-allowed"
                        >
                            if *ask_loading {{"Thinking…"}} else {{"Ask"}}
                        </button>
                    </div>
                    if let Some(err) = (*ask_error).clone() {
                        <div class="mt-3 rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-800">
                            {err}
                        </div>
                    }
                    if !ask_warnings.is_empty() {
                        <div class="mt-3 rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-900">
                            {for ask_warnings.iter().map(|w| html!{<div>{w}</div>})}
                        </div>
                    }
                    if let Some(ans) = (*ask_answer).clone() {
                        <div class="mt-3 rounded-lg border border-gray-200 bg-gray-50 px-3 py-2 text-sm text-gray-900 whitespace-pre-wrap">
                            {ans}
                        </div>
                    }
                    if let Some(c) = (*ask_clarify).clone() {
                        if !c.choices.is_empty() {
                            <div class="mt-3 flex flex-wrap gap-2">
                                {for c.choices.iter().map(|ch| {
                                    let on_pick = on_ask_clarify_choice.clone();
                                    let q = ch.question.clone();
                                    html!{
                                        <button
                                            type="button"
                                            onclick={Callback::from(move |_| on_pick.emit(q.clone()))}
                                            class="px-3 py-2 rounded-lg border border-blue-200 bg-blue-50 text-blue-800 text-xs font-medium hover:bg-blue-100"
                                        >
                                            {ch.label.clone()}
                                        </button>
                                    }
                                })}
                            </div>
                        }
                    }
                </div>
                // Search Bar
                <div class="bg-white rounded-lg shadow-sm p-4 mb-6">
                    <div class="flex flex-col md:flex-row gap-4">
                        <div class="flex-1">
                            <input
                                type="text"
                                placeholder="Search contests..."
                                value={draft_state.query.clone()}
                                oninput={on_query_change}
                                class="w-full px-4 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-transparent"
                            />
                        </div>
                        <div class="flex gap-2">
                            <select
                                value={draft_state.scope.clone()}
                                onchange={on_scope_change}
                                class="px-4 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500"
                            >
                                <option value="all">{"All Contests"}</option>
                                if auth.state.player.is_some() {
                                    <option value="mine">{"My Contests"}</option>
                                }
                            </select>
                            <button
                                onclick={toggle_filters}
                                class="px-4 py-2 border border-gray-300 rounded-lg hover:bg-gray-50 flex items-center gap-2 relative"
                            >
                                <span>{"Filters"}</span>
                                <span class="text-sm">{"▼"}</span>
                                {if active_filter_count > 0 {
                                    html! { <span class="absolute -top-2 -right-2 inline-flex items-center justify-center rounded-full bg-blue-600 text-white text-xs w-5 h-5">{active_filter_count}</span> }
                                } else { html! {} }}
                            </button>
                            <button
                                onclick={undo_changes.reform(|_| ())}
                                class={classes!(
                                    "px-4", "py-2", "border", "border-gray-300",
                                    "rounded-lg", "hover:bg-gray-50",
                                    if *show_undo { "" } else { "hidden" }
                                )}
                            >
                                {"Undo"}
                            </button>
                            <button
                                onclick={clear_filters.reform(|_| ())}
                                class="px-4 py-2 border border-gray-300 rounded-lg hover:bg-gray-50"
                            >
                                {"Clear"}
                            </button>
                        </div>
                    </div>
                    {if *loading {
                        html! {
                            <p class="mt-2 text-xs text-gray-500">
                                {"Updating results..."}
                            </p>
                        }
                    } else { html! {} }}

                    // Active filter chips (applied)
                    if active_filter_count > 0 {
                        <div class="mt-3 flex flex-wrap gap-2">{filter_chips.clone()}</div>
                    }

                    // Advanced Filters (collapsible)
                    if *show_filters {
                        <div class="mt-4 pt-4 border-t border-gray-200">
                            <p class="text-sm text-gray-600 mb-3">
                                {"Contest start date: include contests whose scheduled start falls on or between the dates below (inclusive). Leave blank for no bound."}
                            </p>
                            <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
                                <div>
                                    <label class="block text-sm font-medium text-gray-700 mb-1">{"From"}</label>
                                    <input
                                        type="date"
                                        value={draft_state.start_from.clone()}
                                        oninput={on_start_from_change}
                                        class="w-full px-3 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500"
                                    />
                                </div>
                                <div>
                                    <label class="block text-sm font-medium text-gray-700 mb-1">{"To"}</label>
                                    <input
                                        type="date"
                                        value={draft_state.start_to.clone()}
                                        oninput={on_start_to_change}
                                        class="w-full px-3 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500"
                                    />
                                </div>
                                <div>
                                    <label class="block text-sm font-medium text-gray-700 mb-1">
                                        {"Venue"}
                                        <span class="text-xs text-gray-500 ml-1">{"(filter by venue)"}</span>
                                    </label>
                                    <select
                                        value={draft_state.venue_id.clone()}
                                        onchange={on_venue_filter_change}
                                        class="w-full px-3 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500"
                                    >
                                        <option value="">{"All Venues"}</option>
                                        {for venues.iter().map(|venue| html! {
                                            <option value={venue.id.clone()}>{&venue.display_name}</option>
                                        })}
                                    </select>
                                </div>
                                <div>
                                    <label class="block text-sm font-medium text-gray-700 mb-1">
                                        {"Games"}
                                        <span class="text-xs text-gray-500 ml-1">{"(filter by game)"}</span>
                                    </label>
                                    <input
                                        type="text"
                                        placeholder="Search games... (click to select)"
                                        value={(*game_search_query).clone()}
                                        oninput={on_game_search_input}
                                        class="w-full px-3 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500 mb-2"
                                    />
                                    <p class="text-xs text-gray-500 mb-2">
                                        {"Click a game from the dropdown to add it as a filter"}
                                    </p>
                                    {if !game_search_results.is_empty() { html! {
                                        <div class="max-h-40 overflow-auto border border-gray-200 rounded-md">
                                            {for game_search_results.iter().map(|g| {
                                                let pick = on_pick_game.clone();
                                                let g_clone = g.clone();
                                                html!{
                                                    <button onclick={Callback::from(move |_| pick.emit(g_clone.clone()))} class="w-full text-left px-3 py-2 hover:bg-gray-50">
                                                        {&g.name}
                                                    </button>
                                                }
                                            })}
                                        </div>
                                    }} else { html!{} }}
                                    <div class="mt-2 flex flex-wrap gap-2">
                                        {for draft_state.game_ids.iter().map(|gid| {
                                            let name = games.iter().find(|g| g.id == *gid).map(|g| g.name.clone()).unwrap_or_else(|| "Game".to_string());
                                            let remove = remove_game.clone();
                                            let gid_clone = gid.clone();
                                            html!{
                                                <span class="inline-flex items-center gap-1 px-2 py-1 bg-blue-50 text-blue-800 text-xs rounded-full">
                                                    {name}
                                                    <button type="button" onclick={Callback::from(move |_| remove.emit(gid_clone.clone()))} class="ml-1" aria-label="Remove selected game">{"✕"}</button>
                                                </span>
                                            }
                                        })}
                                    </div>
                                </div>
                                <div>
                                    <label class="block text-sm font-medium text-gray-700 mb-1">
                                        {"Players"}
                                        <span class="text-xs text-gray-500 ml-1">{"(search by email or handle)"}</span>
                                    </label>
                                    <input
                                        type="text"
                                        placeholder="Type a name, handle, or email..."
                                        value={(*player_search_query).clone()}
                                        oninput={on_player_search_input}
                                        class="w-full px-3 py-2 border border-gray-300 rounded-lg focus:ring-2 focus:ring-blue-500 mb-2"
                                    />
                                    <p class="text-xs text-gray-500 mb-2">
                                        {"Start typing, then select a player from the dropdown to apply the filter."}
                                    </p>
                                    {if !player_search_results.is_empty() { html! {
                                        <div class="max-h-40 overflow-auto border border-gray-200 rounded-md">
                                            {for player_search_results.iter().map(|p| {
                                                let pick = on_pick_player.clone();
                                                let p_clone = p.clone();
                                                html!{
                                                    <button onclick={Callback::from(move |_| pick.emit(p_clone.clone()))} class="w-full text-left px-3 py-2 hover:bg-gray-50">
                                                        {format!("{} ({})", &p.handle, &p.email)}
                                                    </button>
                                                }
                                            })}
                                        </div>
                                    }} else { html!{} }}
                                    <div class="mt-2 flex flex-wrap gap-2">
                                        {for draft_players.iter().map(|p| {
                                            let remove_player = remove_player.clone();
                                            let pid = p.id.clone();
                                            html!{
                                                <span class="inline-flex items-center gap-1 px-2 py-1 bg-purple-50 text-purple-800 text-xs rounded-full">
                                                    {&p.handle}
                                                    <button type="button" onclick={Callback::from(move |_| remove_player.emit(pid.clone()))} class="ml-1" aria-label="Remove selected player">{"✕"}</button>
                                                </span>
                                            }
                                        })}
                                    </div>
                                </div>
                            </div>
                        </div>
                    }
                </div>

                // Results
                if *loading && search_results.is_none() {
                    <ListSkeleton rows={8} />
                } else if let Some(error) = &*error {
                    <LoadError
                        resource="contests"
                        detail={error.clone()}
                        on_retry={{
                            let perform_search = perform_search.clone();
                            let search_state = search_state.clone();
                            Callback::from(move |_| perform_search.emit((*search_state).clone()))
                        }}
                    />
                } else if let Some(results) = &*search_results {
                    if results.items.is_empty() {
                        <div class="bg-white rounded-lg shadow-sm p-12 text-center">
                            <div class="text-sm font-semibold uppercase tracking-wide text-brass mb-4">{"No results"}</div>
                            <h2 class="text-2xl font-bold text-gray-900 mb-4">{"No Contests Found"}</h2>
                            <p class="text-gray-600 mb-6">
                                {"No contests match your search criteria. Try adjusting your filters or record a new contest."}
                            </p>
                            if auth.state.player.is_some() {
                                <button
                                    onclick={on_create_contest.clone()}
                                    class="stg-btn px-6"
                                >
                                    {"Record Contest"}
                                </button>
                            }
                        </div>
                    } else {
                        // Results Table
                        <div class="bg-white rounded-lg shadow-sm overflow-hidden">
                            <div class="overflow-x-auto">
                                <table class="min-w-full divide-y divide-gray-200">
                                    <thead class="bg-gray-50">
                                        <tr>
                                            <th class="px-3 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider w-14">{" "}</th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                <button
                                                    onclick={on_sort_change.reform({
                                                        let sort_by = search_state.sort_by.clone();
                                                        let sort_dir = search_state.sort_dir.clone();
                                                        move |_| ("name".to_string(), if sort_by == "name" && sort_dir == "asc" { "desc".to_string() } else { "asc".to_string() })
                                                    })}
                                                    class="flex items-center gap-1 hover:text-gray-700"
                                                >
                                                    {"Name"}
                                                    {if search_state.sort_by == "name" {
                                                        if search_state.sort_dir == "asc" { "↑" } else { "↓" }
                                                    } else { "" }}
                                                </button>
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                <button
                                                    onclick={on_sort_change.reform({
                                                        let sort_by = search_state.sort_by.clone();
                                                        let sort_dir = search_state.sort_dir.clone();
                                                        move |_| ("start".to_string(), if sort_by == "start" && sort_dir == "asc" { "desc".to_string() } else { "asc".to_string() })
                                                    })}
                                                    class="flex items-center gap-1 hover:text-gray-700"
                                                >
                                                    {"Start"}
                                                    {if search_state.sort_by == "start" {
                                                        if search_state.sort_dir == "asc" { "↑" } else { "↓" }
                                                    } else { "" }}
                                                </button>
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
                                                <button
                                                    onclick={on_sort_change.reform({
                                                        let sort_by = search_state.sort_by.clone();
                                                        let sort_dir = search_state.sort_dir.clone();
                                                        move |_| ("stop".to_string(), if sort_by == "stop" && sort_dir == "asc" { "desc".to_string() } else { "asc".to_string() })
                                                    })}
                                                    class="flex items-center gap-1 hover:text-gray-700"
                                                >
                                                    {"End"}
                                                    {if search_state.sort_by == "stop" {
                                                        if search_state.sort_dir == "asc" { "↑" } else { "↓" }
                                                    } else { "" }}
                                                </button>
                                            </th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Duration"}</th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Venue"}</th>
                                            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider min-w-0">{"Games"}</th>
                                        </tr>
                                    </thead>
                                    <tbody class="bg-white divide-y divide-gray-200">
                                        {for results.items.iter().map(|contest| {
                                            let contest_key = contest_key_from_any(&contest.id);
                                            let navigator = navigator.clone();
                                            let thumb_url = contest.image_url.clone();
                                            let detail_url = contest.image_detail_url.clone();
                                            html! {
                                                <tr
                                                    class="hover:bg-gray-50 cursor-pointer clickable-row"
                                                    tabindex="0"
                                                    role="link"
                                                    onclick={{
                                                        let navigator = navigator.clone();
                                                        let contest_key = contest_key.clone();
                                                        Callback::from(move |_| {
                                                            navigator.push(&Route::ContestDetails { contest_id: contest_key.clone() });
                                                        })
                                                    }}
                                                    onkeydown={{
                                                        let navigator = navigator.clone();
                                                        let contest_key = contest_key.clone();
                                                        on_activate_keydown(Callback::from(move |_| {
                                                            navigator.push(&Route::ContestDetails { contest_id: contest_key.clone() });
                                                        }))
                                                    }}
                                                >
                                                <td
                                                    class="px-3 py-4 whitespace-nowrap"
                                                    onclick={Callback::from(|e: web_sys::MouseEvent| e.stop_propagation())}
                                                >
                                                    <ContestThumbnail
                                                        image_url={thumb_url}
                                                        image_detail_url={detail_url}
                                                        preview_on_hover={true}
                                                        expand_on_click={true}
                                                    />
                                                </td>
                                                <td class="px-6 py-4 whitespace-nowrap">
                                                    <div class="text-sm font-medium text-gray-900">{&contest.name}</div>
                                                </td>
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-500">
                                                    <div class="text-xs text-gray-600">
                                                        {format_time(&contest.start, &contest.venue)}
                                                    </div>
                                                </td>
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-500">
                                                    <div class="text-xs text-gray-600">
                                                        {format_time(&contest.stop, &contest.venue)}
                                                    </div>
                                                </td>
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-500">
                                                    {contest_duration_label(contest)}
                                                </td>
                                                <td class="px-6 py-4 whitespace-nowrap text-sm text-gray-500">
                                                    {if let Some(venue) = &contest.venue {
                                                        if let Some(name) = venue.get("displayName").and_then(|v| v.as_str()) {
                                                            name
                                                        } else {
                                                            "Unknown"
                                                        }
                                                    } else {
                                                        "Online"
                                                    }}
                                                </td>
                                                <td class="px-6 py-4 text-sm text-gray-500 min-w-0">
                                                    <div class="flex flex-wrap gap-1">
                                                        {for contest.games.iter().filter_map(|game| {
                                                            if let Some(name) = game.get("name").and_then(|v| v.as_str()) {
                                                                // Accept either `_id` or `id` from backend payloads
                                                                if let Some(game_id) = game.get("_id").or_else(|| game.get("id")).and_then(|v| v.as_str()) {
                                                                    // Only show games that match the current filter, or all games if no filter is applied
                                                                    let should_show = search_state.game_ids.is_empty() ||
                                                                        search_state.game_ids.iter().any(|filter_id| filter_id == game_id);
                                                                    if should_show {
                                                                        Some(html! {
                                                                            <span class="inline-flex px-2 py-1 text-xs font-medium bg-blue-100 text-blue-800 rounded">
                                                                                {name}
                                                                            </span>
                                                                        })
                                                                    } else {
                                                                        None
                                                                    }
                                                                } else {
                                                                    // No _id present for this game entry
                                                                    if search_state.game_ids.is_empty() {
                                                                        // When no filter is active, still show named games even without _id
                                                                        Some(html! {
                                                                            <span class="inline-flex px-2 py-1 text-xs font-medium bg-blue-100 text-blue-800 rounded">
                                                                                {name}
                                                                            </span>
                                                                        })
                                                                    } else {
                                                                        // When filtered by game_ids, skip items without an _id match
                                                                        None
                                                                    }
                                                                }
                                                            } else {
                                                                None
                                                            }
                                                        }).collect::<Vec<_>>()}
                                                    </div>
                                                </td>
                                                </tr>
                                            }
                                        })}
                                    </tbody>
                                </table>
                            </div>

                            // Pagination
                            if results.total > results.page_size as u64 {
                                <div class="bg-white px-4 py-3 flex items-center justify-between border-t border-gray-200 sm:px-6">
                                    <div class="flex-1 flex justify-between sm:hidden">
                                        <button
                                            onclick={on_page_change.reform(move |_| if current_page > 1 { current_page - 1 } else { 1 })}
                                            disabled={current_page <= 1}
                                            class="relative inline-flex items-center px-4 py-2 border border-gray-300 text-sm font-medium rounded-md text-gray-700 bg-white hover:bg-gray-50 disabled:opacity-50"
                                        >
                                            {"Previous"}
                                        </button>
                                        <button
                                            onclick={on_page_change.reform(move |_| current_page + 1)}
                                            disabled={current_page * current_page_size >= results.total as u32}
                                            class="ml-3 relative inline-flex items-center px-4 py-2 border border-gray-300 text-sm font-medium rounded-md text-gray-700 bg-white hover:bg-gray-50 disabled:opacity-50"
                                        >
                                            {"Next"}
                                        </button>
                                    </div>
                                    <div class="hidden sm:flex-1 sm:flex sm:items-center sm:justify-between">
                                        <div>
                                            <p class="text-sm text-gray-700">
                                                {"Showing "}
                                                <span class="font-medium">{(current_page - 1) * current_page_size + 1}</span>
                                                {" to "}
                                                <span class="font-medium">{(current_page * current_page_size).min(results.total as u32)}</span>
                                                {" of "}
                                                <span class="font-medium">{results.total}</span>
                                                {" results"}
                                            </p>
                                        </div>
                                        <div>
                                            <nav class="relative z-0 inline-flex rounded-md shadow-sm -space-x-px">
                                                <button
                                                    onclick={on_page_change.reform(move |_| if current_page > 1 { current_page - 1 } else { 1 })}
                                                    disabled={current_page <= 1}
                                                    class="relative inline-flex items-center px-2 py-2 rounded-l-md border border-gray-300 bg-white text-sm font-medium text-gray-500 hover:bg-gray-50 disabled:opacity-50"
                                                >
                                                    {"Previous"}
                                                </button>

                                                // Page numbers
                                                {{
                                                    let total_pages = ((results.total as f64) / (current_page_size as f64)).ceil() as u32;
                                                    let start_page = if current_page <= 3 { 1 } else { current_page - 2 };
                                                    let end_page = if current_page + 2 >= total_pages { total_pages } else { current_page + 2 };

                                                    (start_page..=end_page).map(|page_num| {
                                                        let is_current = page_num == current_page;
                                                        html! {
                                                            <button
                                                                onclick={on_page_change.reform(move |_| page_num)}
                                                                class={classes!(
                                                                    "relative", "inline-flex", "items-center", "px-4", "py-2", "border", "text-sm", "font-medium",
                                                                    if is_current {
                                                                        classes!("z-10", "bg-indigo-50", "border-indigo-500", "text-indigo-600")
                                                                    } else {
                                                                        classes!("bg-white", "border-gray-300", "text-gray-500", "hover:bg-gray-50")
                                                                    }
                                                                )}
                                                            >
                                                                {page_num}
                                                            </button>
                                                        }
                                                    }).collect::<Vec<_>>()
                                                }}

                                                <button
                                                    onclick={on_page_change.reform(move |_| current_page + 1)}
                                                    disabled={current_page * current_page_size >= results.total as u32}
                                                    class="relative inline-flex items-center px-2 py-2 rounded-r-md border border-gray-300 bg-white text-sm font-medium text-gray-500 hover:bg-gray-50 disabled:opacity-50"
                                                >
                                                    {"Next"}
                                                </button>
                                            </nav>
                                        </div>
                                    </div>
                                </div>
                            }
                        </div>
                    }
                }
            </main>

            // Floating Record Contest CTA (mobile)
            if auth.state.player.is_some() {
                <div class="fixed bottom-6 right-6 z-50 md:hidden">
                    <button
                        onclick={on_create_contest}
                        class="w-16 h-16 bg-blue-600 text-white rounded-full shadow-lg hover:bg-blue-700 transform hover:scale-110 transition-all duration-200 flex items-center justify-center"
                    >
                        <span class="text-3xl">{"+"}</span>
                    </button>
                </div>
            }
        </div>
    }
}
