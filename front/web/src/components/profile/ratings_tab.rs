use crate::components::chart_renderer::ChartRenderer;
use serde_json::Value;
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct RatingsTabProps {
    pub glicko_ratings: Option<Vec<Value>>,
    pub glicko_loading: bool,
    pub glicko_error: Option<String>,
    pub rating_history: Option<Vec<Value>>,
    pub rating_history_loading: bool,
    pub rating_history_error: Option<String>,
}

#[function_component(RatingsTab)]
pub fn ratings_tab(props: &RatingsTabProps) -> Html {
    html! {
        <div class="space-y-6">
            <div class="bg-white rounded-xl shadow-mobile-soft p-6 border border-gray-100">
                <div class="flex items-center justify-between mb-4">
                    <div>
                        <h2 class="text-2xl font-bold text-gray-900">{"OpenSkill Ratings"}</h2>
                        <p class="mt-1 text-gray-600">
                            {"Each base game has its own rating. Expansions count toward the base game. Ratings update when a contest is approved."}
                        </p>
                    </div>
                </div>

                if props.glicko_loading {
                    <div class="flex items-center justify-center py-8">
                        <div class="animate-spin rounded-full h-8 w-8 border-b-2 border-blue-600"></div>
                        <span class="ml-2 text-gray-600">{"Loading your ratings..."}</span>
                    </div>
                } else if let Some(error) = &props.glicko_error {
                    <div class="bg-red-50 border border-red-200 rounded-md p-4">
                        <h3 class="text-sm font-medium text-red-800">{"Error loading ratings"}</h3>
                        <div class="mt-2 text-sm text-red-700">{error}</div>
                    </div>
                } else if let Some(ratings) = &props.glicko_ratings {
                    { if ratings.is_empty() {
                        html! {
                            <div class="text-center py-8">
                                <h3 class="text-lg font-medium text-gray-900 mb-2">{"No Ratings Yet"}</h3>
                                <p class="text-gray-500">{"Play approved contests to earn a rating for each base game."}</p>
                            </div>
                        }
                    } else {
                        html! {
                            <div class="space-y-6">
                                <div class="overflow-x-auto">
                                    <table class="min-w-full divide-y divide-gray-200 text-sm">
                                        <thead class="bg-gray-50">
                                            <tr>
                                                <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Game"}</th>
                                                <th class="px-3 py-2 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">{"Rating"}</th>
                                                <th class="px-3 py-2 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">{"Mu"}</th>
                                                <th class="px-3 py-2 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">{"Sigma"}</th>
                                                <th class="px-3 py-2 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">{"Games"}</th>
                                                <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Last played"}</th>
                                            </tr>
                                        </thead>
                                        <tbody class="bg-white divide-y divide-gray-200">
                                            {ratings.iter().map(|r| {
                                                let game = r.get("game_name").and_then(|v| v.as_str())
                                                    .or_else(|| r.get("scope").and_then(|s| s.get("id")).and_then(|v| v.as_str()))
                                                    .unwrap_or("Unknown game");
                                                let rating = r.get("rating").and_then(|v| v.as_f64()).unwrap_or(1500.0);
                                                let mu = r.get("mu").and_then(|v| v.as_f64()).unwrap_or(25.0);
                                                let sigma = r.get("sigma").and_then(|v| v.as_f64()).unwrap_or(8.333);
                                                let games = r.get("games_played").and_then(|v| v.as_i64()).unwrap_or(0);
                                                let last = r.get("last_played_at").and_then(|v| v.as_str()).unwrap_or("-");
                                                html! {
                                                    <tr class="hover:bg-gray-50">
                                                        <td class="px-3 py-2 text-sm text-gray-900">{game}</td>
                                                        <td class="px-3 py-2 text-right text-sm font-medium text-gray-700">{format!("{:.0}", rating)}</td>
                                                        <td class="px-3 py-2 text-right text-sm text-gray-600">{format!("{:.2}", mu)}</td>
                                                        <td class="px-3 py-2 text-right text-sm text-gray-600">{format!("{:.2}", sigma)}</td>
                                                        <td class="px-3 py-2 text-right text-sm text-gray-600">{games}</td>
                                                        <td class="px-3 py-2 text-sm text-gray-600">{last}</td>
                                                    </tr>
                                                }
                                            }).collect::<Html>()}
                                        </tbody>
                                    </table>
                                </div>

                                <div class="bg-blue-50 rounded-lg p-6">
                                    <h4 class="text-lg font-semibold text-blue-900 mb-3">{"Understanding OpenSkill"}</h4>
                                    <div class="space-y-3 text-sm text-blue-800">
                                        <div><strong>{"Rating:"}</strong> {"A 1500-scale display of conservative skill (mu − 3×sigma). New players start near 1500."}</div>
                                        <div><strong>{"Mu:"}</strong> {"Estimated skill for that base game."}</div>
                                        <div><strong>{"Sigma:"}</strong> {"Uncertainty. It falls as you play and slowly rises while idle."}</div>
                                        <div><strong>{"Leaderboards:"}</strong> {"Players are ordered by conservative ordinal, so a rating does not jump just because uncertainty dropped."}</div>
                                    </div>
                                </div>

                                <div class="bg-white rounded-lg shadow p-6">
                                    <h4 class="text-lg font-semibold text-gray-900 mb-4">{"Rating history"}</h4>
                                    {
                                        if props.rating_history_loading {
                                            html! {<div class="h-64 bg-gray-50 rounded-lg flex items-center justify-center text-gray-500">{"Loading rating history..."}</div>}
                                        } else if let Some(err) = &props.rating_history_error {
                                            html! {<div class="bg-yellow-50 border border-yellow-200 rounded p-3 text-yellow-800">{err}</div>}
                                        } else if let Some(hist) = &props.rating_history {
                                            if hist.is_empty() {
                                                html! {<div class="h-64 bg-gray-50 rounded-lg flex items-center justify-center text-gray-500">{"No history yet"}</div>}
                                            } else {
                                                let mut rating_points: Vec<Value> = hist.iter()
                                                    .map(|h| {
                                                        let label = h["period_end"].as_str().unwrap_or("").to_string();
                                                        let value = h["rating"].as_f64().unwrap_or(1500.0);
                                                        serde_json::json!({
                                                            "label": label,
                                                            "value": value,
                                                            "color": null,
                                                            "metadata": null
                                                        })
                                                    }).collect();
                                                if rating_points.len() > 36 { let _ = rating_points.drain(0..(rating_points.len()-36)); }
                                                let chart_json = serde_json::json!({
                                                    "chart_type": "Line",
                                                    "config": {
                                                        "title": "Contest-by-contest rating",
                                                        "width": 900,
                                                        "height": 300,
                                                        "colors": ["#2563EB"],
                                                        "show_legend": true,
                                                        "show_grid": true,
                                                        "animation": true
                                                    },
                                                    "data": {
                                                        "MultiSeries": [
                                                            {
                                                                "name": "Rating",
                                                                "data": rating_points,
                                                                "color": "#2563EB"
                                                            }
                                                        ]
                                                    },
                                                    "metadata": {
                                                        "x_axis": "Contest",
                                                        "y_axis_left": "Rating",
                                                        "description": "OpenSkill display rating after each approved contest.",
                                                        "insight": "Each point is one rated contest, in play order."
                                                    }
                                                }).to_string();
                                                html! {
                                                    <div>
                                                        <ChartRenderer chart_data={chart_json} chart_id={"rating-history".to_string()} width={Some(900)} height={Some(320)} />
                                                        <div class="mt-6 overflow-x-auto">
                                                            <table class="min-w-full divide-y divide-gray-200 text-sm">
                                                                <thead class="bg-gray-50">
                                                                    <tr>
                                                                        <th class="px-3 py-2 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Contest"}</th>
                                                                        <th class="px-3 py-2 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">{"Rating"}</th>
                                                                        <th class="px-2 py-2 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">{"Mu"}</th>
                                                                        <th class="px-2 py-2 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">{"Sigma"}</th>
                                                                    </tr>
                                                                </thead>
                                                                <tbody class="bg-white divide-y divide-gray-200">
                                                                    {hist.iter().rev().take(20).map(|h| {
                                                                        let period = h["period_end"].as_str().unwrap_or("").to_string();
                                                                        let rating = h["rating"].as_f64().unwrap_or(1500.0);
                                                                        let mu = h["mu"].as_f64().unwrap_or(25.0);
                                                                        let sigma = h["sigma"].as_f64().unwrap_or(8.333);
                                                                        html! {
                                                                            <tr class="hover:bg-gray-50">
                                                                                <td class="px-3 py-2 text-sm text-gray-900">{period}</td>
                                                                                <td class="px-3 py-2 text-right text-sm font-medium text-gray-700">{format!("{:.0}", rating)}</td>
                                                                                <td class="px-2 py-2 text-right text-sm text-gray-600">{format!("{:.2}", mu)}</td>
                                                                                <td class="px-2 py-2 text-right text-sm text-gray-600">{format!("{:.2}", sigma)}</td>
                                                                            </tr>
                                                                        }
                                                                    }).collect::<Html>()}
                                                                </tbody>
                                                            </table>
                                                        </div>
                                                    </div>
                                                }
                                            }
                                        } else {
                                            html! {<div class="h-64 bg-gray-50 rounded-lg flex items-center justify-center text-gray-500">{"No history loaded"}</div>}
                                        }
                                    }
                                </div>
                            </div>
                        }
                    } }
                }
            </div>
        </div>
    }
}
