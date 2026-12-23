use crate::api::utils::authenticated_get;
use crate::Route;
use serde_json::Value;
use shared::dto::analytics::HeadToHeadRecordDto;
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;
use yew_router::prelude::*;

#[derive(Properties, PartialEq, Clone)]
pub struct HeadToHeadModalProps {
    pub record: Option<HeadToHeadRecordDto>,
    pub opponent_handle: String,
    pub opponent_name: String,
    pub loading: bool,
    pub error: Option<String>,
    pub on_close: Callback<MouseEvent>,
    #[prop_or_default]
    pub my_player_id: Option<String>,
    #[prop_or_default]
    pub opponent_id: Option<String>,
}

#[function_component(HeadToHeadModal)]
pub fn head_to_head_modal(props: &HeadToHeadModalProps) -> Html {
    let record = props.record.clone();
    let selected_game = use_state(|| None::<(String, String)>);
    let prediction = use_state(|| None::<Value>);
    let prediction_error = use_state(|| None::<String>);

    let games: Vec<(String, String)> = record
        .as_ref()
        .map(|rec| {
            let mut out = Vec::new();
            for c in &rec.contest_history {
                if let Some(gid) = &c.game_id {
                    if !out.iter().any(|(id, _)| id == gid) {
                        out.push((gid.clone(), c.game_name.clone()));
                    }
                }
            }
            out
        })
        .unwrap_or_default();

    {
        let selected_game = selected_game.clone();
        let games = games.clone();
        use_effect_with(games, move |games| {
            if selected_game.is_none() {
                if let Some(first) = games.first() {
                    selected_game.set(Some(first.clone()));
                }
            }
            || ()
        });
    }

    {
        let prediction = prediction.clone();
        let prediction_error = prediction_error.clone();
        let my_player_id = props.my_player_id.clone();
        let opponent_id = props
            .opponent_id
            .clone()
            .or_else(|| record.as_ref().map(|r| r.opponent_id.clone()));
        let selected = (*selected_game).clone();
        use_effect_with(
            (selected, my_player_id, opponent_id),
            move |(selected, my_player_id, opponent_id)| {
                prediction.set(None);
                prediction_error.set(None);
                if let (Some((game_id, _)), Some(me), Some(opp)) =
                    (selected.clone(), my_player_id.clone(), opponent_id.clone())
                {
                    spawn_local(async move {
                        let url = format!(
                            "/api/ratings/predict?game_id={}&player_ids={},{}",
                            game_id, me, opp
                        );
                        match authenticated_get(&url).send().await {
                            Ok(resp) if resp.ok() => {
                                if let Ok(v) = resp.json::<Value>().await {
                                    prediction.set(Some(v));
                                }
                            }
                            Ok(resp) => prediction_error
                                .set(Some(format!("Prediction failed: {}", resp.status()))),
                            Err(e) => prediction_error.set(Some(format!("Prediction failed: {}", e))),
                        }
                    });
                }
                || ()
            },
        );
    }

    html! {
        <div class="fixed inset-0 z-50 flex items-center justify-center bg-black bg-opacity-50">
            <div class="bg-white rounded-lg shadow-xl max-w-4xl w-full max-h-[90vh] overflow-auto p-4">
                <div class="flex items-start justify-between mb-3">
                    <div>
                        <h3 class="text-lg font-semibold">{"Head-to-Head vs "}{&props.opponent_name}</h3>
                        <p class="text-sm text-gray-600">{"@"}{&props.opponent_handle}</p>
                    </div>
                    <button class="text-gray-500 hover:text-gray-700" onclick={props.on_close.clone()}>
                        <svg class="h-5 w-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
                        </svg>
                    </button>
                </div>

                if props.loading {
                    <div class="p-6 text-center text-gray-600">{"Loading..."}</div>
                } else if let Some(err) = &props.error {
                    <div class="p-4 text-red-600 bg-red-50 rounded">{err.clone()}</div>
                } else if let Some(rec) = record.as_ref() {
                    <div class="grid grid-cols-2 gap-4 mb-4">
                        <div class="p-3 bg-gray-50 rounded">
                            <div class="text-sm text-gray-600">{"Total Contests"}</div>
                            <div class="text-xl font-semibold">{rec.total_contests}</div>
                        </div>
                        <div class="p-3 bg-gray-50 rounded">
                            <div class="text-sm text-gray-600">{"My Wins"}</div>
                            <div class="text-xl font-semibold">{rec.my_wins}</div>
                        </div>
                        <div class="p-3 bg-gray-50 rounded">
                            <div class="text-sm text-gray-600">{"Their Wins"}</div>
                            <div class="text-xl font-semibold">{rec.opponent_wins}</div>
                        </div>
                        <div class="p-3 bg-gray-50 rounded">
                            <div class="text-sm text-gray-600">{"My Win Rate"}</div>
                            <div class="text-xl font-semibold">{format!("{:.1}%", rec.my_win_rate)}</div>
                        </div>
                    </div>

                    if !games.is_empty() {
                        <div class="mb-4 p-3 bg-blue-50 rounded">
                            <label class="block text-sm font-medium text-blue-900 mb-2">{"Win prediction for game"}</label>
                            <select
                                class="border rounded px-2 py-1 text-sm"
                                onchange={{
                                    let selected_game = selected_game.clone();
                                    let games = games.clone();
                                    Callback::from(move |e: Event| {
                                        let value = e.target_unchecked_into::<web_sys::HtmlSelectElement>().value();
                                        if let Some(found) = games.iter().find(|(id, _)| id == &value) {
                                            selected_game.set(Some(found.clone()));
                                        }
                                    })
                                }}
                            >
                                {games.iter().map(|(id, name)| {
                                    let selected = selected_game.as_ref().map(|(gid, _)| gid == id).unwrap_or(false);
                                    html! { <option value={id.clone()} selected={selected}>{name}</option> }
                                }).collect::<Html>()}
                            </select>
                            if let Some(err) = &*prediction_error {
                                <p class="mt-2 text-sm text-red-700">{err}</p>
                            } else if let Some(pred) = &*prediction {
                                {render_prediction(
                                    pred,
                                    props.my_player_id.as_deref(),
                                    &props.opponent_handle,
                                    props.opponent_id.as_deref().or_else(|| {
                                        record.as_ref().map(|r| r.opponent_id.as_str())
                                    }),
                                )}
                            } else {
                                <p class="mt-2 text-sm text-blue-800">{"Loading prediction..."}</p>
                            }
                        </div>
                    }

                    <div class="table-container overflow-x-auto">
                        <table class="game-performance-table w-full divide-y divide-gray-200">
                            <thead class="bg-gray-50">
                                <tr>
                                    <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Date"}</th>
                                    <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Contest"}</th>
                                    <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Game"}</th>
                                    <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Venue"}</th>
                                    <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"My Place"}</th>
                                    <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Their Place"}</th>
                                    <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Result"}</th>
                                </tr>
                            </thead>
                            <tbody class="bg-white divide-y divide-gray-200">
                                {rec.contest_history.iter().map(|c| {
                                    let date_str = c.contest_date.format("%Y-%m-%d").to_string();
                                    html! {
                                        <tr>
                                            <td class="px-3 py-2 text-sm text-gray-700">{date_str}</td>
                                            <td class="px-3 py-2 text-sm text-gray-700">
                                                <Link<Route> to={Route::ContestDetails { contest_id: c.contest_id.rsplit('/').next().unwrap_or(&c.contest_id).to_string() }} classes="text-blue-600 hover:underline artifact-link">
                                                    {&c.contest_name}
                                                </Link<Route>>
                                            </td>
                                            <td class="px-3 py-2 text-sm text-gray-700">
                                                {if let Some(gid) = &c.game_id {
                                                    html! {
                                                        <Link<Route> to={Route::GameDetails { game_id: gid.clone() }} classes="text-blue-600 hover:underline artifact-link">
                                                            {&c.game_name}
                                                        </Link<Route>>
                                                    }
                                                } else {
                                                    html! { {&c.game_name} }
                                                }}
                                            </td>
                                            <td class="px-3 py-2 text-sm text-gray-700">{&c.venue_name}</td>
                                            <td class="px-3 py-2 text-sm text-gray-700">{c.my_placement}</td>
                                            <td class="px-3 py-2 text-sm text-gray-700">{c.opponent_placement}</td>
                                            <td class="px-3 py-2 text-sm text-gray-700">{if c.i_won { "Won" } else { "Lost" }}</td>
                                        </tr>
                                    }
                                }).collect::<Html>()}
                            </tbody>
                        </table>
                    </div>
                } else {
                    <div class="p-6 text-center text-gray-600">{"No data available."}</div>
                }
            </div>
        </div>
    }
}

fn player_key(id: &str) -> &str {
    id.trim_matches('`')
        .rsplit('/')
        .next()
        .unwrap_or(id)
        .trim_matches('`')
}

fn render_prediction(
    pred: &Value,
    my_player_id: Option<&str>,
    opponent_handle: &str,
    opponent_id: Option<&str>,
) -> Html {
    let draw = pred
        .get("draw_probability")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let players = pred
        .get("players")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    html! {
        <div class="mt-2 text-sm text-blue-900 space-y-1">
            {players.iter().map(|p| {
                let pid = p.get("player_id").and_then(|v| v.as_str()).unwrap_or("player");
                let label = if my_player_id.is_some_and(|me| player_key(me) == player_key(pid)) {
                    "You".to_string()
                } else if opponent_id.is_some_and(|opp| player_key(opp) == player_key(pid))
                    && !opponent_handle.is_empty()
                {
                    opponent_handle.to_string()
                } else {
                    pid.replace('`', "")
                };
                let win = p.get("win_probability").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let low = p.get("low_confidence").and_then(|v| v.as_bool()).unwrap_or(false);
                html! {
                    <div>
                        {format!("{} finish-ahead chance: {:.0}%", label, win * 100.0)}
                        {if low { " (low confidence)" } else { "" }}
                    </div>
                }
            }).collect::<Html>()}
            <div>{format!("Draw / closeness: {:.0}%", draw * 100.0)}</div>
        </div>
    }
}
