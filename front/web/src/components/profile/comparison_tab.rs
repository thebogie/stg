use crate::api::utils::authenticated_get;
use crate::auth::AuthContext;
use crate::components::chart_renderer::ChartRenderer;
use js_sys::Date;
use serde_json::Value;
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;
use yew::use_effect_with;

#[derive(Properties, PartialEq)]
pub struct ComparisonTabProps {
    #[prop_or_default]
    pub player_id: Option<String>,
}

#[function_component(ComparisonTab)]
pub fn comparison_tab(props: &ComparisonTabProps) -> Html {
    let auth_context = use_context::<AuthContext>().expect("AuthContext not found");
    let chart_data = use_state(|| None::<String>);
    let chart_loading = use_state(|| false);
    let chart_error = use_state(|| None::<String>);
    let last_updated = use_state(|| None::<String>);
    let leaderboard = use_state(|| None::<Vec<Value>>);
    let leaderboard_loading = use_state(|| false);
    let leaderboard_error = use_state(|| None::<String>);
    let my_ratings = use_state(|| None::<Vec<Value>>);
    let selected_game = use_state(|| None::<String>);
    let prediction = use_state(|| None::<Value>);
    let compare_opponent = use_state(|| None::<String>);

    {
        let leaderboard = leaderboard.clone();
        let leaderboard_loading = leaderboard_loading.clone();
        let leaderboard_error = leaderboard_error.clone();

        use_effect_with((), move |_| {
            leaderboard_loading.set(true);
            leaderboard_error.set(None);

            spawn_local(async move {
                match authenticated_get(
                    "/api/ratings/leaderboard?scope=global&min_games=1&limit=10",
                )
                .send()
                .await
                {
                    Ok(response) => {
                        if response.ok() {
                            match response.json::<Vec<Value>>().await {
                                Ok(rows) => leaderboard.set(Some(rows)),
                                Err(e) => leaderboard_error
                                    .set(Some(format!("Failed to parse leaderboard: {}", e))),
                            }
                        } else {
                            leaderboard_error.set(Some(format!(
                                "Leaderboard request failed: {}",
                                response.status()
                            )));
                        }
                    }
                    Err(e) => {
                        leaderboard_error.set(Some(format!("Failed to fetch leaderboard: {}", e)))
                    }
                }

                leaderboard_loading.set(false);
            });

            || ()
        });
    }

    // Build player IDs for comparison
    let me_id = if let Some(player_id) = props.player_id.as_ref() {
        player_id.clone()
    } else {
        auth_context
            .state
            .player
            .as_ref()
            .map(|p| p.id.clone())
            .unwrap_or_default()
    };

    {
        let my_ratings = my_ratings.clone();
        let selected_game = selected_game.clone();
        let me_id = me_id.clone();
        use_effect_with(me_id, move |me_id| {
            let my_ratings = my_ratings.clone();
            let selected_game = selected_game.clone();
            let me_id = me_id.clone();
            spawn_local(async move {
                let url = if me_id.is_empty() || me_id == "me" {
                    "/api/ratings/current".to_string()
                } else {
                    format!("/api/ratings/player/{}", me_id)
                };
                if let Ok(resp) = authenticated_get(&url).send().await {
                    if resp.ok() {
                        if let Ok(rows) = resp.json::<Vec<Value>>().await {
                            if selected_game.is_none() {
                                if let Some(first) = rows.first() {
                                    if let Some(gid) = first
                                        .get("scope")
                                        .and_then(|s| s.get("id"))
                                        .and_then(|v| v.as_str())
                                    {
                                        selected_game.set(Some(gid.to_string()));
                                    }
                                }
                            }
                            my_ratings.set(Some(rows));
                        }
                    }
                }
            });
            || ()
        });
    }
    let mut ids: Vec<String> = Vec::new();
    let mut labels: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if !me_id.is_empty() {
        ids.push(me_id.clone());
        labels.insert(me_id.clone(), "You".to_string());
    }

    // Add other players from leaderboard for comparison
    if let Some(leaderboard) = &*leaderboard {
        for rating in leaderboard.iter() {
            let Some(pid) = rating.get("player_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let pid_str = pid.replace('`', "");
            let handle = rating
                .get("handle")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&pid_str)
                .to_string();
            labels.entry(pid_str.clone()).or_insert(handle);
            // Only add if it's not already in the list and not the same as me
            if !ids.contains(&pid_str) && pid_str != me_id {
                ids.push(pid_str);
                if ids.len() >= 6 {
                    break;
                } // Limit to 6 players total
            }
        }
    }

    {
        let chart_data = chart_data.clone();
        let chart_loading = chart_loading.clone();
        let chart_error = chart_error.clone();
        let last_updated = last_updated.clone();
        let ids = ids.clone();

        use_effect_with(ids, move |ids| -> Box<dyn FnOnce()> {
            let ids = ids.clone();

            if ids.len() < 2 {
                chart_data.set(None);
                chart_error.set(None);
                chart_loading.set(false);
                last_updated.set(None);
                return Box::new(|| ());
            }

            chart_loading.set(true);
            chart_error.set(None);

            spawn_local(async move {
                let url = format!(
                    "/api/analytics/charts/player-comparison?player_ids={}&title=Player%20Performance%20Comparison",
                    ids.join(",")
                );

                match authenticated_get(&url).send().await {
                    Ok(response) => {
                        if response.ok() {
                            match response.text().await {
                                Ok(chart_json) => {
                                    chart_data.set(Some(chart_json));
                                    last_updated.set(Some(
                                        Date::new_0()
                                            .to_iso_string()
                                            .as_string()
                                            .unwrap_or_default(),
                                    ));
                                }
                                Err(e) => {
                                    chart_data.set(None);
                                    chart_error
                                        .set(Some(format!("Failed to parse chart data: {}", e)));
                                }
                            }
                        } else {
                            chart_data.set(None);
                            chart_error.set(Some(format!(
                                "Comparison chart request failed: {}",
                                response.status()
                            )));
                            last_updated.set(None);
                        }
                    }
                    Err(e) => {
                        chart_data.set(None);
                        chart_error.set(Some(format!("Failed to fetch comparison chart: {}", e)));
                        last_updated.set(None);
                    }
                }

                chart_loading.set(false);
            });

            Box::new(|| ())
        });
    }

    {
        let prediction = prediction.clone();
        let selected_game = selected_game.clone();
        let compare_opponent = compare_opponent.clone();
        let ids = ids.clone();
        let me_id = me_id.clone();
        use_effect_with(
            ((*selected_game).clone(), (*compare_opponent).clone(), ids.clone()),
            move |(game, opponent, ids)| {
                let prediction = prediction.clone();
                let opponent = opponent.clone().or_else(|| {
                    ids.iter().find(|id| *id != &me_id).cloned()
                });
                if let (Some(game_id), Some(opp)) = (game.clone(), opponent) {
                    let me = me_id.clone();
                    spawn_local(async move {
                        let url = format!(
                            "/api/ratings/predict?game_id={}&player_ids={},{}",
                            game_id, me, opp
                        );
                        if let Ok(resp) = authenticated_get(&url).send().await {
                            if resp.ok() {
                                if let Ok(v) = resp.json::<Value>().await {
                                    prediction.set(Some(v));
                                }
                            }
                        }
                    });
                } else {
                    prediction.set(None);
                }
                || ()
            },
        );
    }

    let status = if let Some(error) = chart_error.as_ref().or_else(|| leaderboard_error.as_ref()) {
        html! {
            <div class="mb-4 p-3 bg-red-50 rounded text-sm text-red-800">
                {error}
            </div>
        }
    } else if *leaderboard_loading || *chart_loading {
        html! {
            <div class="mb-4 p-3 bg-blue-50 rounded text-sm text-blue-800">
                {"Loading comparison data..."}
            </div>
        }
    } else if ids.len() < 2 {
        html! {
            <div class="mb-4 p-3 bg-gray-50 rounded text-sm text-gray-600">
                {"Not enough player data to build a comparison yet."}
            </div>
        }
    } else {
        let compare_count = ids.len().saturating_sub(1);
        let updated_text = if let Some(updated_at) = last_updated.as_ref() {
            format!("Last updated: {}", updated_at)
        } else {
            "Last updated: just now".to_string()
        };
        html! {
            <div class="mb-4 p-3 bg-blue-50 rounded text-sm text-blue-800">
                <div>{format!("Comparing you to {} top players from the global leaderboard.", compare_count)}</div>
                <div class="text-xs text-blue-700 mt-1">{updated_text}</div>
            </div>
        }
    };

    html! {
        <div class="space-y-6">
            <div class="bg-white rounded-xl shadow-mobile-soft p-6 border border-gray-100">
                <div class="flex items-center justify-between mb-4">
                    <div>
                        <h2 class="text-2xl font-bold text-gray-900">{"Player Comparison"}</h2>
                        <p class="mt-1 text-gray-600">
                            {"Compare your key metrics to top peers from the leaderboard."}
                        </p>
                    </div>
                </div>

                {status}

                <div class="mb-4 p-3 bg-gray-50 rounded">
                    <label class="block text-sm font-medium text-gray-700 mb-2">{"Win prediction"}</label>
                    <div class="flex flex-wrap gap-3">
                        <select
                            class="border rounded px-2 py-1 text-sm"
                            onchange={{
                                let selected_game = selected_game.clone();
                                Callback::from(move |e: Event| {
                                    let value = e.target_unchecked_into::<web_sys::HtmlSelectElement>().value();
                                    selected_game.set(if value.is_empty() { None } else { Some(value) });
                                })
                            }}
                        >
                            <option value="">{"Choose a game"}</option>
                            {if let Some(rows) = &*my_ratings {
                                rows.iter().map(|r| {
                                    let gid = r.get("scope").and_then(|s| s.get("id")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    let name = r.get("game_name").and_then(|v| v.as_str()).unwrap_or(&gid).to_string();
                                    let selected = selected_game.as_ref() == Some(&gid);
                                    html! { <option value={gid} selected={selected}>{name}</option> }
                                }).collect::<Html>()
                            } else { html!{} }}
                        </select>
                        <select
                            class="border rounded px-2 py-1 text-sm"
                            onchange={{
                                let compare_opponent = compare_opponent.clone();
                                Callback::from(move |e: Event| {
                                    let value = e.target_unchecked_into::<web_sys::HtmlSelectElement>().value();
                                    compare_opponent.set(if value.is_empty() { None } else { Some(value) });
                                })
                            }}
                        >
                            {ids.iter().filter(|id| *id != &me_id).map(|id| {
                                let label = labels.get(id).cloned().unwrap_or_else(|| id.clone());
                                let selected = compare_opponent.as_ref() == Some(id)
                                    || (compare_opponent.is_none()
                                        && ids.iter().find(|other| *other != &me_id) == Some(id));
                                html! { <option value={id.clone()} selected={selected}>{label}</option> }
                            }).collect::<Html>()}
                        </select>
                    </div>
                    {if let Some(pred) = &*prediction {
                        let draw = pred.get("draw_probability").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let players = pred.get("players").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                        html! {
                            <div class="mt-2 text-sm text-gray-800 space-y-1">
                                {players.iter().map(|p| {
                                    let pid = p.get("player_id").and_then(|v| v.as_str()).unwrap_or("player").replace('`', "");
                                    let label = labels.get(&pid).cloned().unwrap_or(pid);
                                    let win = p.get("win_probability").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                    html! { <div>{format!("{} finish-ahead chance: {:.0}%", label, win * 100.0)}</div> }
                                }).collect::<Html>()}
                                <div>{format!("Draw / closeness: {:.0}%", draw * 100.0)}</div>
                            </div>
                        }
                    } else {
                        html! { <p class="mt-2 text-sm text-gray-600">{"Pick a base game to see who is favored now."}</p> }
                    }}
                </div>

                {
                    if let Some(chart_json) = (*chart_data).clone() {
                        html! {
                            <ChartRenderer
                                chart_data={chart_json}
                                chart_id={"profile-comparison-chart".to_string()}
                                width={Some(800)}
                                height={Some(400)}
                            />
                        }
                    } else {
                        html! {
                            <div class="h-64 bg-gray-50 rounded-lg flex items-center justify-center text-gray-500">
                                {"Insufficient data to build comparison."}
                            </div>
                        }
                    }
                }
            </div>
        </div>
    }
}
