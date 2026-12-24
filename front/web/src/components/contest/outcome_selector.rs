use crate::api::players;
use crate::components::common::modal::Modal;
use crate::pages::contest::LAST_SELECTED_PLAYERS_KEY;
use gloo_storage::{LocalStorage, Storage};
use regex;
use shared::dto::contest::OutcomeDto;
use shared::dto::player::PlayerDto;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

#[derive(Properties, PartialEq, Clone)]
pub struct OutcomeSelectorProps {
    pub on_outcomes_change: Callback<Vec<OutcomeDto>>,
    #[prop_or_default]
    pub initial_outcomes: Vec<OutcomeDto>,
    #[prop_or(true)]
    pub suggest_last_table: bool,
}

fn player_outcome_from_dto(outcome: &OutcomeDto) -> PlayerOutcome {
    PlayerOutcome {
        player_id: outcome.player_id.clone(),
        handle: outcome.handle.clone(),
        email: if outcome.email.trim().is_empty() {
            outcome.player_id.clone()
        } else {
            outcome.email.clone()
        },
        place: outcome.place.clone(),
        result: outcome.result.clone(),
        score: outcome.score.clone(),
    }
}

#[derive(Clone, PartialEq, Debug)]
struct PlayerSearchResult {
    player: PlayerDto,
    exists: bool,
}

#[derive(Clone, PartialEq)]
struct PlayerOutcome {
    player_id: String,
    handle: String,
    email: String,
    place: String,
    result: String,
    /// Free-form (often numeric); may be empty.
    score: String,
}

/// Normalize result from DOM or storage: first participant cannot be "drop" (defaults to won).
fn normalize_outcome_result(row_index: usize, result: &str) -> String {
    let r = result.trim().to_ascii_lowercase();
    if row_index == 0 {
        return match r.as_str() {
            "won" | "lost" => r,
            "drop" | "" | _ => "won".to_string(),
        };
    }
    match r.as_str() {
        "won" | "lost" | "drop" => r,
        "" | _ => "lost".to_string(),
    }
}

#[function_component(OutcomeSelector)]
pub fn outcome_selector(props: &OutcomeSelectorProps) -> Html {
    let props = props.clone();
    let outcomes = use_state({
        let initial = props.initial_outcomes.clone();
        move || initial.iter().map(player_outcome_from_dto).collect::<Vec<_>>()
    });
    let search_query = use_state(String::new);
    let search_results = use_state(Vec::<PlayerSearchResult>::new);
    let is_searching = use_state(|| false);
    let show_suggestions = use_state(|| false);
    let show_modal = use_state(|| false);
    let modal_message = use_state(String::new);
    let show_new_player_confirm = use_state(|| false);
    let pending_new_player = use_state(|| None::<PlayerDto>);
    let search_error = use_state(|| None::<String>);
    let last_table = use_state(Vec::<OutcomeDto>::new);
    let drag_index = use_state(|| None::<usize>);

    {
        let last_table = last_table.clone();
        let suggest_last_table = props.suggest_last_table;
        use_effect_with(suggest_last_table, move |suggest| {
            if *suggest {
                last_table.set(
                    LocalStorage::get::<Vec<OutcomeDto>>(LAST_SELECTED_PLAYERS_KEY)
                        .unwrap_or_default(),
                );
            } else {
                last_table.set(Vec::new());
            }
            || ()
        });
    }

    // Keep stored results consistent (esp. row 0 = never "drop") so the <select> matches state.
    {
        let outcomes_state = outcomes.clone();
        let props_sync = props.clone();
        use_effect_with((*outcomes_state).clone(), move |list: &Vec<PlayerOutcome>| {
            let mut fixed: Vec<PlayerOutcome> = list.clone();
            let mut changed = false;
            for (i, o) in fixed.iter_mut().enumerate() {
                let n = normalize_outcome_result(i, &o.result);
                if o.result != n {
                    o.result = n;
                    changed = true;
                }
            }
            if changed {
                let dtos: Vec<OutcomeDto> = fixed
                    .iter()
                    .map(|o| OutcomeDto {
                        player_id: o.player_id.clone(),
                        place: o.place.clone(),
                        result: o.result.clone(),
                        score: o.score.clone(),
                        email: o.email.clone(),
                        handle: o.handle.clone(),
                    })
                    .collect();
                outcomes_state.set(fixed);
                props_sync.on_outcomes_change.emit(dtos);
            }
            || ()
        });
    }

    // Email validation pattern
    let email_pattern =
        regex::Regex::new(r"^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$").unwrap();
    let is_valid_email = email_pattern.is_match(&*search_query);
    let is_valid_handle = !search_query.is_empty() && search_query.len() >= 3;
    let show_invalid_email = !search_query.is_empty() && !is_valid_email && !is_valid_handle;

    // Function to generate handle from email
    let generate_handle_from_email = |email: &str| -> String {
        // Extract the part before @ and clean it up
        let before_at = email.split('@').next().unwrap_or("user");
        before_at
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_')
            .collect::<String>()
            .to_lowercase()
    };

    // Search for players
    let on_search_change = {
        let search_query = search_query.clone();
        let search_results = search_results.clone();
        let is_searching = is_searching.clone();
        let show_suggestions = show_suggestions.clone();
        let search_error = search_error.clone();

        Callback::from(move |e: InputEvent| {
            let input: HtmlInputElement = e.target_unchecked_into();
            let query = input.value();
            search_query.set(query.clone());
            show_suggestions.set(true);
            search_error.set(None); // Clear error on new input

            if query.is_empty() {
                search_results.set(Vec::new());
                return;
            }

            is_searching.set(true);
            let search_results = search_results.clone();
            let is_searching = is_searching.clone();
            let search_error = search_error.clone();

            spawn_local(async move {
                match players::search_players(&query, 10).await {
                    Ok(players) => {
                        let lc_query = query.to_lowercase();
                        let results: Vec<PlayerSearchResult> = players
                            .into_iter()
                            .map(|player| {
                                // Check if this result matches the query (by handle or email)
                                let exists = player.handle.to_lowercase() == lc_query
                                    || player.email.to_lowercase() == lc_query;
                                PlayerSearchResult { player, exists }
                            })
                            .collect();
                        search_results.set(results);
                        search_error.set(None);
                    }
                    Err(e) => {
                        search_results.set(Vec::new());
                        search_error.set(Some(format!("Failed to search players: {}", e)));
                    }
                }
                is_searching.set(false);
            });
        })
    };

    let reset_place_numbers = {
        let outcomes = outcomes.clone();
        let props = props.clone();

        Callback::from(move |mut current_outcomes: Vec<PlayerOutcome>| {
            // Reset place numbers based on row order; first participant is always "won"
            for (index, outcome) in current_outcomes.iter_mut().enumerate() {
                outcome.place = (index + 1).to_string();
                outcome.result = if index == 0 {
                    "won".to_string()
                } else {
                    "lost".to_string()
                };
            }

            outcomes.set(current_outcomes.clone());
            // Convert to OutcomeDto for the parent component
            let outcome_dtos: Vec<OutcomeDto> = current_outcomes
                .iter()
                .map(|o| OutcomeDto {
                    player_id: o.player_id.clone(),
                    place: o.place.clone(),
                    result: o.result.clone(),
                    score: o.score.clone(),
                    email: o.email.clone(),
                    handle: o.handle.clone(),
                })
                .collect();
            props.on_outcomes_change.emit(outcome_dtos);
        })
    };

    let on_player_select = {
        let _props = props.clone();
        let outcomes = outcomes.clone();
        let show_suggestions = show_suggestions.clone();
        let search_query = search_query.clone();
        let reset_place_numbers = reset_place_numbers.clone();
        let show_modal = show_modal.clone();
        let modal_message = modal_message.clone();

        Callback::from(move |player: PlayerDto| {
            let current_outcomes = (*outcomes).clone();

            // Check if player is already added (by ID or email)
            if current_outcomes.iter().any(|o| {
                o.player_id == player.id || o.email.to_lowercase() == player.email.to_lowercase()
            }) {
                modal_message.set(format!(
                    "Player with email {} is already in the contest",
                    player.email
                ));
                show_modal.set(true);
                return;
            }

            // Search results are existing database players. New guests are added from a typed email.
            // Existing player - add directly
            let outcome = PlayerOutcome {
                player_id: player.id.clone(),
                handle: player.handle.clone(),
                email: player.email.clone(),
                place: "1".to_string(), // Will be reset by reset_place_numbers
                result: "won".to_string(), // Will be reset by reset_place_numbers
                score: String::new(),
            };

            let mut new_outcomes = current_outcomes;
            new_outcomes.push(outcome);
            reset_place_numbers.emit(new_outcomes);

            search_query.set(String::new());
            show_suggestions.set(false);
        })
    };

    let on_confirm_new_player = {
        let _props = props.clone();
        let outcomes = outcomes.clone();
        let reset_place_numbers = reset_place_numbers.clone();
        let show_new_player_confirm = show_new_player_confirm.clone();
        let pending_new_player = pending_new_player.clone();

        Callback::from(move |_: ()| {
            if let Some(player) = (*pending_new_player).clone() {
                let current_outcomes = (*outcomes).clone();
                let outcome = PlayerOutcome {
                    player_id: String::new(), // Set to empty for new player
                    handle: generate_handle_from_email(&player.email),
                    email: player.email.clone(),
                    place: "1".to_string(), // Will be reset by reset_place_numbers
                    result: "won".to_string(), // Will be reset by reset_place_numbers
                    score: String::new(),
                };

                let mut new_outcomes = current_outcomes;
                new_outcomes.push(outcome);
                reset_place_numbers.emit(new_outcomes);
            }

            show_new_player_confirm.set(false);
            pending_new_player.set(None);
        })
    };

    let _on_cancel_new_player = {
        let show_new_player_confirm = show_new_player_confirm.clone();
        let pending_new_player = pending_new_player.clone();

        Callback::from(move |_: ()| {
            show_new_player_confirm.set(false);
            pending_new_player.set(None);
        })
    };

    let on_add_player = {
        let _props = props.clone();
        let outcomes = outcomes.clone();
        let search_query = search_query.clone();
        let _reset_place_numbers = reset_place_numbers.clone();
        let show_modal = show_modal.clone();
        let modal_message = modal_message.clone();
        let show_new_player_confirm = show_new_player_confirm.clone();
        let pending_new_player = pending_new_player.clone();

        Callback::from(move |_| {
            let query = (*search_query).clone();
            if !query.is_empty() && is_valid_email {
                let current_outcomes = (*outcomes).clone();

                // Check if a player with this email already exists in the contest
                if current_outcomes
                    .iter()
                    .any(|o| o.email.to_lowercase() == query.to_lowercase())
                {
                    modal_message.set(format!(
                        "A player with email '{}' is already in the contest",
                        query
                    ));
                    show_modal.set(true);
                    return;
                }

                // Generate handle from email
                let generated_handle = generate_handle_from_email(&query);

                let new_player = PlayerDto {
                    id: format!("player/{}", uuid::Uuid::new_v4()),
                    firstname: "New".to_string(),
                    handle: generated_handle,
                    email: query.clone(),
                    created_at: chrono::Utc::now().fixed_offset(),
                    is_admin: false,
                    is_active: true,
                };

                // Show confirmation for new player
                pending_new_player.set(Some(new_player));
                show_new_player_confirm.set(true);
                search_query.set(String::new());
            }
        })
    };

    let on_move_row = {
        let outcomes = outcomes.clone();
        let reset_place_numbers = reset_place_numbers.clone();
        Callback::from(move |(index, delta): (usize, i32)| {
            let mut current = (*outcomes).clone();
            let target = index as i32 + delta;
            if target < 0 || target as usize >= current.len() {
                return;
            }
            current.swap(index, target as usize);
            reset_place_numbers.emit(current);
        })
    };

    let on_add_last_table = {
        let outcomes = outcomes.clone();
        let last_table = last_table.clone();
        let reset_place_numbers = reset_place_numbers.clone();
        Callback::from(move |_| {
            let mut current = (*outcomes).clone();
            for player in (*last_table).iter() {
                let already = current.iter().any(|o| {
                    (!player.player_id.is_empty() && o.player_id == player.player_id)
                        || (!player.email.is_empty()
                            && o.email.to_lowercase() == player.email.to_lowercase())
                });
                if already {
                    continue;
                }
                current.push(PlayerOutcome {
                    player_id: player.player_id.clone(),
                    handle: if player.handle.trim().is_empty() {
                        player.email.clone()
                    } else {
                        player.handle.clone()
                    },
                    email: if player.email.trim().is_empty() {
                        player.player_id.clone()
                    } else {
                        player.email.clone()
                    },
                    place: "1".to_string(),
                    result: "won".to_string(),
                    score: String::new(),
                });
            }
            reset_place_numbers.emit(current);
        })
    };

    let on_remove_outcome = {
        let _props = props.clone();
        let outcomes = outcomes.clone();
        let reset_place_numbers = reset_place_numbers.clone();

        Callback::from(move |email: String| {
            let mut new_outcomes = (*outcomes).clone();
            new_outcomes.retain(|o| o.email != email);
            reset_place_numbers.emit(new_outcomes);
        })
    };

    let on_place_change = {
        let props = props.clone();
        let outcomes = outcomes.clone();

        Callback::from(move |(email, place): (String, String)| {
            let mut new_outcomes = (*outcomes).clone();
            if let Some(outcome) = new_outcomes.iter_mut().find(|o| o.email == email) {
                outcome.place = place;
                outcomes.set(new_outcomes.clone());
                let outcome_dtos: Vec<OutcomeDto> = new_outcomes
                    .iter()
                    .map(|o| OutcomeDto {
                        player_id: o.player_id.clone(),
                        place: o.place.clone(),
                        result: o.result.clone(),
                        score: o.score.clone(),
                        email: o.email.clone(),
                        handle: o.handle.clone(),
                    })
                    .collect();
                props.on_outcomes_change.emit(outcome_dtos);
            }
        })
    };

    let on_score_change = {
        let props = props.clone();
        let outcomes = outcomes.clone();
        Callback::from(move |(email, score): (String, String)| {
            let mut new_outcomes = (*outcomes).clone();
            if let Some(outcome) = new_outcomes.iter_mut().find(|o| o.email == email) {
                outcome.score = score;
                outcomes.set(new_outcomes.clone());
                let outcome_dtos: Vec<OutcomeDto> = new_outcomes
                    .iter()
                    .map(|o| OutcomeDto {
                        player_id: o.player_id.clone(),
                        place: o.place.clone(),
                        result: o.result.clone(),
                        score: o.score.clone(),
                        email: o.email.clone(),
                        handle: o.handle.clone(),
                    })
                    .collect();
                props.on_outcomes_change.emit(outcome_dtos);
            }
        })
    };

    let on_result_change: Callback<Event> = {
        let props = props.clone();
        let outcomes = outcomes.clone();
        Callback::from(move |e: Event| {
            let select: HtmlSelectElement = e.target_unchecked_into();
            let email_key = select.get_attribute("data-outcome-email").unwrap_or_default();
            let mut new_outcomes = (*outcomes).clone();
            let Some(row_index) = new_outcomes.iter().position(|o| o.email == email_key) else {
                return;
            };
            let raw = select.value();
            let value = normalize_outcome_result(row_index, raw.trim());
            if let Some(outcome) = new_outcomes.iter_mut().find(|o| o.email == email_key) {
                outcome.result = value;
                outcomes.set(new_outcomes.clone());
                let outcome_dtos: Vec<OutcomeDto> = new_outcomes
                    .iter()
                    .map(|o| OutcomeDto {
                        player_id: o.player_id.clone(),
                        place: o.place.clone(),
                        result: o.result.clone(),
                        score: o.score.clone(),
                        email: o.email.clone(),
                        handle: o.handle.clone(),
                    })
                    .collect();
                props.on_outcomes_change.emit(outcome_dtos);
            }
        })
    };

    let on_modal_close = {
        let show_modal = show_modal.clone();
        Callback::from(move |_| {
            show_modal.set(false);
        })
    };

    let result_options = vec!["won", "lost", "drop"];

    // Existing players keep their database id, including UUID keys. New guests have an empty id.
    fn is_real_player_id(player_id: &str) -> bool {
        !player_id.is_empty() && player_id.starts_with("player/")
    }

    html! {
        <div class="w-full min-w-0 space-y-4">
            <div class="w-full min-w-0">
                if props.suggest_last_table && outcomes.is_empty() && !last_table.is_empty() {
                    <div class="rounded-lg border border-[#e4d9c5] bg-paper p-3">
                        <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                            <div>
                                <p class="text-sm font-medium text-gray-800">{"Same table as last time"}</p>
                                <p class="text-xs text-gray-600">
                                    {last_table.iter().map(|p| {
                                        if p.handle.trim().is_empty() { p.email.clone() } else { p.handle.clone() }
                                    }).collect::<Vec<_>>().join(", ")}
                                </p>
                            </div>
                            <button
                                type="button"
                                onclick={on_add_last_table.clone()}
                                class="btn-material-secondary w-full sm:w-auto min-h-[44px]"
                            >
                                {"Add last table"}
                            </button>
                        </div>
                    </div>
                }

                <div class="w-full min-w-0 space-y-2">
                    <label class="block text-sm font-medium text-gray-700">
                        {"Add players"}
                    </label>
                    <div class="relative w-full min-w-0">
                        <input
                            type="text"
                            placeholder="Search by handle or email..."
                            value={(*search_query).clone()}
                            oninput={on_search_change}
                            class={classes!(
                                "w-full", "min-h-[48px]", "px-3", "py-2.5", "sm:min-h-0", "sm:py-2", "text-base", "sm:text-sm", "border", "rounded-md",
                                "focus:outline-none", "focus:ring-2", "focus:ring-blue-500", "focus:border-blue-500",
                                if show_invalid_email { "border-red-500" } else { "border-gray-300" }
                            )}
                        />
                        if *is_searching {
                            <div class="pointer-events-none absolute right-3 top-3 sm:top-2.5">
                                <div class="animate-spin rounded-full h-5 w-5 border-b-2 border-blue-600"></div>
                            </div>
                        }
                    </div>
                        if *show_suggestions && !search_results.is_empty() {
                        <div class="mt-2 w-full rounded-xl border border-gray-300 bg-white shadow-sm max-h-[50vh] overflow-y-auto overscroll-contain mobile-scroll sm:max-h-72">
                            {search_results.iter().map(|result| {
                                let player = result.player.clone();
                                let on_click = {
                                    let on_player_select = on_player_select.clone();
                                    let player = player.clone();
                                    Callback::from(move |_| on_player_select.emit(player.clone()))
                                };
                                html! {
                                    <div
                                        class={classes!(
                                            "px-3", "py-3", "sm:py-2", "cursor-pointer", "hover:bg-gray-100", "active:bg-gray-200",
                                            if !result.exists {
                                                classes!("bg-yellow-50", "border-l-4", "border-yellow-400", "border-r", "border-yellow-200")
                                            } else {
                                                classes!("bg-green-50", "border-l-4", "border-green-400", "border-r", "border-green-200")
                                            }
                                        )}
                                        tabindex="0"
                                        role="button"
                                        onclick={on_click.clone()}
                                        onkeydown={{
                                            let on_click = on_click.clone();
                                            Callback::from(move |e: KeyboardEvent| {
                                                if e.key() == "Enter" || e.key() == " " {
                                                    e.prevent_default();
                                                    on_click.emit(MouseEvent::new("click").unwrap());
                                                }
                                            })
                                        }}
                                    >
                                        <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                                            <div class="min-w-0 flex-1">
                                                <div class={classes!(
                                                    "font-medium", "break-words",
                                                    if !result.exists { "text-yellow-800" } else { "text-green-800" }
                                                )}>
                                                    {&player.handle}
                                                </div>
                                                <div class={classes!(
                                                    "text-sm", "break-all",
                                                    if !result.exists { "text-yellow-600" } else { "text-green-600" }
                                                )}>
                                                    {&player.email}
                                                </div>
                                            </div>
                                            <div class={classes!(
                                                "shrink-0", "self-start", "text-xs", "px-2", "py-1", "rounded", "font-medium",
                                                if !result.exists {
                                                    classes!("text-yellow-800", "bg-yellow-200")
                                                } else {
                                                    classes!("text-green-800", "bg-green-200")
                                                }
                                            )}>
                                                if !result.exists {
                                                    {"⚠️ New Player"}
                                                } else {
                                                    {"✓ Existing"}
                                                }
                                            </div>
                                        </div>
                                    </div>
                                }
                            }).collect::<Html>()}
                        </div>
                        }
                    if show_invalid_email {
                        <div class="text-xs text-red-600 mt-1">
                            {"Please enter a valid email address or handle (at least 3 characters)."}
                        </div>
                    }
                    if let Some(error_msg) = &*search_error {
                        <div class="text-xs text-red-600 mt-1">
                            {error_msg}
                        </div>
                    }

                    // Only allow adding a new player if there is a valid email, no error, and no results
                    if !search_query.is_empty() && is_valid_email && search_results.is_empty() && !*is_searching && search_error.is_none() {
                        <div class="mt-2">
                            <button
                                type="button"
                                onclick={on_add_player}
                                class="w-full min-h-[48px] px-3 py-2 text-left text-sm sm:text-base bg-yellow-100 border border-yellow-300 rounded-md text-yellow-800 hover:bg-yellow-200 focus:outline-none focus:ring-2 focus:ring-yellow-500 font-medium break-words"
                                disabled={!is_valid_email}
                            >
                                {"⚠️ Create new player with email '"} {&*search_query} {"' (handle: '"} {generate_handle_from_email(&*search_query)} {"')"}
                            </button>
                        </div>
                    }
                </div>
            </div>

            if !outcomes.is_empty() {
                <div class="mt-6 w-full min-w-0 space-y-4">
                    <div>
                        <h3 class="text-sm font-medium text-gray-700">{"Finishing order"}</h3>
                        <p class="text-xs text-gray-500 mt-1">
                            {"Top row finished first. Use the arrows or drag a row to reorder. Score is optional and only meaningful for this game."}
                        </p>
                    </div>
                    <div class="space-y-3">
                        {outcomes.iter().enumerate().map(|(row_index, outcome)| {
                            let player_id = outcome.player_id.clone();
                            let row_email = outcome.email.clone();
                            let is_new_player = !is_real_player_id(&player_id);
                            let row_count = outcomes.len();
                            // Ensure the displayed default is deterministic for each row.
                            let current_result = normalize_outcome_result(row_index, &outcome.result);
                            let on_remove = {
                                let on_remove_outcome = on_remove_outcome.clone();
                                let row_email = row_email.clone();
                                Callback::from(move |_| on_remove_outcome.emit(row_email.clone()))
                            };
                            let on_move_up = {
                                let on_move_row = on_move_row.clone();
                                Callback::from(move |_| on_move_row.emit((row_index, -1)))
                            };
                            let on_move_down = {
                                let on_move_row = on_move_row.clone();
                                Callback::from(move |_| on_move_row.emit((row_index, 1)))
                            };
                            let on_drag_start = {
                                let drag_index = drag_index.clone();
                                Callback::from(move |_e: DragEvent| {
                                    drag_index.set(Some(row_index));
                                })
                            };
                            let on_drag_over = Callback::from(|e: DragEvent| {
                                e.prevent_default();
                            });
                            let on_drop = {
                                let drag_index = drag_index.clone();
                                let outcomes = outcomes.clone();
                                let reset_place_numbers = reset_place_numbers.clone();
                                Callback::from(move |e: DragEvent| {
                                    e.prevent_default();
                                    if let Some(from) = *drag_index {
                                        if from != row_index {
                                            let mut current = (*outcomes).clone();
                                            if from < current.len() && row_index < current.len() {
                                                let moved = current.remove(from);
                                                current.insert(row_index, moved);
                                                reset_place_numbers.emit(current);
                                            }
                                        }
                                    }
                                    drag_index.set(None);
                                })
                            };
                            let on_place_change = {
                                let on_place_change = on_place_change.clone();
                                let row_email = row_email.clone();
                                Callback::from(move |e: InputEvent| {
                                    let input: HtmlInputElement = e.target_unchecked_into();
                                    on_place_change.emit((row_email.clone(), input.value()));
                                })
                            };
                            let on_score_change_row = {
                                let on_score_change = on_score_change.clone();
                                let row_email = row_email.clone();
                                Callback::from(move |e: InputEvent| {
                                    let input: HtmlInputElement = e.target_unchecked_into();
                                    on_score_change.emit((row_email.clone(), input.value()));
                                })
                            };
                            html! {
                                <div
                                key={row_email.clone()}
                                draggable="true"
                                ondragstart={on_drag_start}
                                ondragover={on_drag_over}
                                ondrop={on_drop}
                                class={classes!(
                                    "flex", "flex-col", "gap-3", "sm:flex-row", "sm:items-center", "sm:gap-4",
                                    "p-3", "rounded-md", "min-w-0",
                                    if is_new_player {
                                        classes!("bg-yellow-50", "border", "border-yellow-200")
                                    } else {
                                        classes!("bg-green-50", "border", "border-green-200")
                                    }
                                )}>
                                    <div class="flex items-start gap-3 flex-1 min-w-0">
                                        <div class="flex flex-col gap-1">
                                            <button
                                                type="button"
                                                class="min-h-[44px] min-w-[44px] rounded-md border border-gray-300 bg-white text-sm font-semibold text-gray-700 disabled:opacity-40"
                                                onclick={on_move_up}
                                                disabled={row_index == 0}
                                                aria-label={format!("Move {} up", outcome.handle)}
                                            >
                                                {"↑"}
                                            </button>
                                            <button
                                                type="button"
                                                class="min-h-[44px] min-w-[44px] rounded-md border border-gray-300 bg-white text-sm font-semibold text-gray-700 disabled:opacity-40"
                                                onclick={on_move_down}
                                                disabled={row_index + 1 == row_count}
                                                aria-label={format!("Move {} down", outcome.handle)}
                                            >
                                                {"↓"}
                                            </button>
                                        </div>
                                        <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-felt text-sm font-bold text-white">
                                            {outcome.place.clone()}
                                        </div>
                                        <div class="flex flex-wrap items-center gap-2 min-w-0">
                                            <div class="min-w-0">
                                                <div class={classes!(
                                                    "text-sm", "font-medium", "truncate",
                                                    if is_new_player { "text-yellow-800" } else { "text-green-800" }
                                                )}>
                                                    {&outcome.handle}
                                                </div>
                                                <div class={classes!(
                                                    "text-xs", "break-all", "mt-0.5",
                                                    if is_new_player { "text-yellow-700" } else { "text-green-700" }
                                                )}>
                                                    {&outcome.email}
                                                </div>
                                            </div>
                                            if is_new_player {
                                                <span class="text-xs text-yellow-600 bg-yellow-200 px-2 py-1 rounded shrink-0">
                                                    {"NEW"}
                                                </span>
                                            } else {
                                                <span class="text-xs text-green-600 bg-green-200 px-2 py-1 rounded shrink-0">
                                                    {"EXISTING"}
                                                </span>
                                            }
                                        </div>
                                    </div>
                                    <div class="flex flex-row gap-3 sm:gap-4 w-full sm:w-auto sm:shrink-0 items-end">
                                        <div class="flex-1 sm:flex-none sm:w-24">
                                            <label class="block text-xs font-medium text-gray-600 mb-1 sm:sr-only">
                                                {"Place / rank"}
                                            </label>
                                            <input
                                                type="number"
                                                min="1"
                                                value={outcome.place.clone()}
                                                oninput={on_place_change}
                                                class="w-full min-h-[44px] sm:min-h-0 px-2 py-2 sm:px-2 sm:py-1 text-base sm:text-sm border border-gray-300 rounded focus:outline-none focus:ring-1 focus:ring-blue-500"
                                                placeholder="Place"
                                            />
                                        </div>
                                        <div class="flex-1 sm:flex-none sm:w-28 min-w-0">
                                            <label class="block text-xs font-medium text-gray-600 mb-1 sm:sr-only">
                                                {"Score (optional)"}
                                            </label>
                                            <input
                                                type="text"
                                                value={outcome.score.clone()}
                                                oninput={on_score_change_row}
                                                class="w-full min-h-[44px] sm:min-h-0 px-2 py-2 sm:px-2 sm:py-1 text-base sm:text-sm border border-gray-300 rounded focus:outline-none focus:ring-1 focus:ring-blue-500"
                                                placeholder="Score"
                                                inputmode="decimal"
                                            />
                                        </div>
                                        <div class="flex-1 sm:flex-none sm:w-36 min-w-0">
                                            <label class="block text-xs font-medium text-gray-600 mb-1 sm:sr-only">
                                                {"Won / lost / drop"}
                                            </label>
                                            <select
                                                key={format!("{}:{}", row_email, outcome.result)}
                                                value={current_result.clone()}
                                                data-outcome-email={outcome.email.clone()}
                                                onchange={on_result_change.clone()}
                                                class="w-full min-h-[44px] sm:min-h-0 px-2 py-2 sm:px-2 sm:py-1 text-base sm:text-sm border border-gray-300 rounded focus:outline-none focus:ring-1 focus:ring-blue-500 max-w-full"
                                            >
                                                {result_options.iter().map(|opt| html! {
                                                    <option
                                                        key={opt.to_string()}
                                                        value={opt.to_string()}
                                                        selected={current_result == *opt}
                                                    >
                                                        {opt}
                                                    </option>
                                                }).collect::<Html>()}
                                            </select>
                                        </div>
                                        <button
                                            type="button"
                                            onclick={on_remove}
                                            class="shrink-0 min-h-[44px] min-w-[44px] sm:min-h-0 sm:min-w-0 flex items-center justify-center text-red-500 hover:text-red-700 text-xl leading-none rounded-md hover:bg-red-50 active:bg-red-100"
                                            aria-label="Remove player"
                                        >
                                            {"×"}
                                        </button>
                                    </div>
                                </div>
                            }
                        }).collect::<Html>()}
                    </div>
                </div>
            }

            <Modal
                is_open={*show_modal}
                title={"Duplicate Player".to_string()}
                message={(*modal_message).clone()}
                on_close={on_modal_close}
                button_class={"bg-red-600 hover:bg-red-700".to_string()}
                button_text={"OK".to_string()}
            />

            <Modal
                is_open={*show_new_player_confirm}
                title={"Confirm New Player".to_string()}
                message={if let Some(player) = (*pending_new_player).as_ref() {
                    format!("Are you sure you want to add '{}' as a new player? This will create a new player record in the database.", player.handle)
                } else {
                    "Are you sure you want to add this new player?".to_string()
                }}
                on_close={on_confirm_new_player}
                button_class={"bg-yellow-600 hover:bg-yellow-700".to_string()}
                button_text={"Yes, Add Player".to_string()}
            />
        </div>
    }
}
