use crate::api::contests::{contest_key_from_any, delete_contest};
use crate::components::contest::thumbnail_editor::ContestThumbnailEditor;
use crate::api::ai::{ai_smacktalk, AiSmacktalkRequest};
use crate::api::utils::authenticated_get;
use crate::auth::AuthContext;
use crate::components::common::toast::{Toast, ToastContext, ToastType};
use crate::pages::contest::CONTEST_SUBMITTED_MODERATION_FLASH;
use crate::Route;
use gloo_storage::{SessionStorage, Storage};
use serde_json::Value;
use shared::dto::contest::{effective_duration_minutes, format_duration_minutes};
use shared::models::contest_moderation::moderation_status;
use yew::prelude::*;
use yew_router::prelude::*;

// Helper functions for formatting
fn format_date(date_str: &str, timezone_name: &str) -> String {
    if let Ok(utc_dt) = chrono::DateTime::parse_from_rfc3339(date_str) {
        // Convert UTC to the venue's timezone using our enhanced timezone utilities
        shared::timezone::format_with_timezone(utc_dt.with_timezone(&chrono::Utc), timezone_name)
    } else {
        date_str.to_string()
    }
}

/// Legacy imports use `points`; API normally sends coalesced `score`.
fn player_profile_key(player_id: &str) -> String {
    player_id
        .rsplit('/')
        .next()
        .unwrap_or(player_id)
        .trim()
        .to_string()
}

fn outcome_score_from_json(o: &Value) -> String {
    if let Some(s) = o.get("score").and_then(|v| v.as_str()) {
        let t = s.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Some(n) = o.get("score").and_then(|v| v.as_i64()) {
        return n.to_string();
    }
    if let Some(n) = o.get("score").and_then(|v| v.as_f64()) {
        return n.to_string();
    }
    if let Some(n) = o.get("points").and_then(|v| v.as_i64()) {
        return n.to_string();
    }
    if let Some(n) = o.get("points").and_then(|v| v.as_f64()) {
        return n.to_string();
    }
    String::new()
}

/// Reads `creator_id` from API JSON (string or Surreal record object).
fn contest_json_creator_id(contest: &Value) -> String {
    match contest.get("creator_id") {
        Some(v) if v.is_string() => v.as_str().unwrap_or("").to_string(),
        Some(v) if v.is_object() => {
            let tb = v.get("tb").and_then(|x| x.as_str()).unwrap_or("player");
            v.get("id")
                .and_then(|id| {
                    if let Some(s) = id.as_str() {
                        Some(format!("{}/{}", tb, s.trim_matches(|c| c == '`')))
                    } else if let Some(n) = id.as_i64() {
                        Some(format!("{}/{}", tb, n))
                    } else if let Some(n) = id.as_u64() {
                        Some(format!("{}/{}", tb, n))
                    } else {
                        None
                    }
                })
                .unwrap_or_default()
        }
        _ => String::new(),
    }
}

fn format_duration(minutes: i32) -> String {
    format_duration_minutes(minutes)
}

fn contest_play_minutes(contest_data: &Value) -> i32 {
    let stored = contest_data
        .get("duration_minutes")
        .and_then(|v| v.as_i64())
        .map(|n| n as i32);
    match (
        chrono::DateTime::parse_from_rfc3339(contest_data["start"].as_str().unwrap_or("")),
        chrono::DateTime::parse_from_rfc3339(contest_data["stop"].as_str().unwrap_or("")),
    ) {
        (Ok(start), Ok(stop)) => effective_duration_minutes(stored, start, stop),
        _ => stored.unwrap_or(0),
    }
}

#[derive(Properties, PartialEq)]
pub struct ContestDetailsProps {
    pub contest_id: String,
}

#[derive(Clone, PartialEq)]
struct ContestData {
    id: String,
    name: String,
    start: String,
    stop: String,
    duration_minutes: i32,
    venue: VenueInfo,
    games: Vec<GameInfo>,
    participants: Vec<ParticipantInfo>,
    stats: Option<ContestStats>,
    creator_id: String,
    creator_handle: Option<String>,
    created_at: Option<String>,
    /// `pending` | `approved` | `rejected` (empty treated like legacy approved).
    moderation_status: String,
    moderation_note: Option<String>,
    image_url: Option<String>,
    image_detail_url: Option<String>,
}

fn viewer_is_contest_creator(contest: &ContestData, auth: &AuthContext) -> bool {
    let Some(p) = auth.state.player.as_ref() else {
        return false;
    };
    contest_key_from_any(&p.id) == contest_key_from_any(&contest.creator_id)
}

/// Same rule as backend `can_mutate_image`: contest creator or admin.
fn viewer_can_edit_contest_image(contest: &ContestData, auth: &AuthContext) -> bool {
    auth.state.is_admin() || viewer_is_contest_creator(contest, auth)
}

impl ContestData {
    fn creator_summary_line(&self) -> String {
        let who = self
            .creator_handle
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|h| format!("@{}", h))
            .or_else(|| {
                if self.creator_id.is_empty() {
                    None
                } else {
                    Some(
                        self.creator_id
                            .strip_prefix("player/")
                            .unwrap_or(&self.creator_id)
                            .to_string(),
                    )
                }
            })
            .unwrap_or_default();
        let when_str = self
            .created_at
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| format_date(s, &self.venue.timezone))
            .filter(|s| !s.is_empty());

        match (who.is_empty(), when_str) {
            (true, None) => String::new(),
            (true, Some(w)) => format!("Created {}", w),
            (false, None) => format!("Created by {}", who),
            (false, Some(w)) => format!("Created by {} · {}", who, w),
        }
    }
}

#[derive(Clone, PartialEq)]
struct VenueInfo {
    id: String,
    name: String,
    display_name: Option<String>,
    formatted_address: Option<String>,
    lat: f64,
    lng: f64,
    timezone: String,
}

#[derive(Clone, PartialEq)]
struct GameInfo {
    id: String,
    name: String,
    bgg_id: Option<i64>,
}

#[derive(Clone, PartialEq)]
struct ParticipantInfo {
    player_id: String,
    handle: String,
    firstname: Option<String>,
    lastname: Option<String>,
    place: i32,
    result: String,
    score: String,
}

#[derive(Clone, PartialEq)]
struct RivalryLine {
    handle: String,
    my_wins: i32,
    opponent_wins: i32,
    total_contests: i32,
}

fn build_share_summary(contest: &ContestData) -> String {
    let game = contest
        .games
        .first()
        .map(|g| g.name.as_str())
        .unwrap_or("a game");
    let venue = contest.venue.display_name.as_deref().unwrap_or(&contest.venue.name);
    let winner = contest
        .participants
        .iter()
        .find(|p| p.place == 1 || p.place.to_string() == "1")
        .map(|p| p.handle.as_str())
        .unwrap_or("someone");
    let when = format_date(&contest.start, &contest.venue.timezone);
    format!(
        "{} won {} at {} ({}) — logged on Smack Talk Gaming",
        winner, game, venue, when
    )
}

#[derive(Clone, PartialEq)]
struct ContestStats {
    participant_count: i32,
    completion_count: i32,
    completion_rate: f64,
    average_placement: f64,
    duration_minutes: i32,
    most_popular_game: Option<String>,
    difficulty_rating: f64,
    excitement_rating: f64,
}

#[function_component(ContestDetails)]
pub fn contest_details(props: &ContestDetailsProps) -> Html {
    let auth = use_context::<AuthContext>().expect("Auth context not found");
    let toast_context = use_context::<ToastContext>().expect("Toast context not found");
    let navigator = use_navigator().unwrap();

    // Use contest_id from props instead of URL
    let contest_id = props.contest_id.clone();

    // --- AI: Smacktalk generator (MVP) ---
    let smack_open = use_state(|| false);
    let smack_loading = use_state(|| false);
    let smack_error = use_state(|| None::<String>);
    let smack_lines = use_state(|| Vec::<String>::new());
    let smack_featured = use_state(|| None::<String>);
    let smack_options_open = use_state(|| false);
    let smack_target = use_state(|| "everyone".to_string());
    let smack_style = use_state(|| "set_3".to_string());
    let smack_intensity = use_state(|| "med".to_string());

    let share_text = use_state(|| None::<String>);
    let rivalry_lines = use_state(Vec::<RivalryLine>::new);

    let on_open_smack = {
        let smack_open = smack_open.clone();
        Callback::from(move |_| smack_open.set(true))
    };
    let on_close_smack = {
        let smack_open = smack_open.clone();
        Callback::from(move |_| smack_open.set(false))
    };

    let on_smack_generate = {
        let contest_id = contest_id.clone();
        let smack_loading = smack_loading.clone();
        let smack_error = smack_error.clone();
        let smack_lines = smack_lines.clone();
        let smack_featured = smack_featured.clone();
        let smack_target = smack_target.clone();
        let smack_style = smack_style.clone();
        let smack_intensity = smack_intensity.clone();
        Callback::from(move |_| {
            smack_loading.set(true);
            smack_error.set(None);
            smack_lines.set(vec![]);
            smack_featured.set(None);
            let req = AiSmacktalkRequest {
                contest_id: contest_id.clone(),
                target: Some((*smack_target).clone()),
                style: Some((*smack_style).clone()),
                intensity: Some((*smack_intensity).clone()),
            };
            let smack_lines = smack_lines.clone();
            let smack_featured = smack_featured.clone();
            let smack_error = smack_error.clone();
            let smack_loading = smack_loading.clone();
            wasm_bindgen_futures::spawn_local(async move {
                match ai_smacktalk(req).await {
                    Ok(resp) => {
                        if let Some(first) = resp.lines.first().cloned() {
                            smack_featured.set(Some(first));
                        }
                        smack_lines.set(resp.lines);
                    }
                    Err(e) => smack_error.set(Some(e)),
                }
                smack_loading.set(false);
            });
        })
    };

    let contest_details = use_state(|| None::<ContestData>);
    let loading = use_state(|| true);
    let error = use_state(|| None::<String>);
    let _came_from = use_state(|| {
        gloo_storage::LocalStorage::get::<String>("profile_last_tab")
            .unwrap_or_else(|_| "Profile".to_string())
    });

    // Load contest details
    {
        let contest_details = contest_details.clone();
        let loading = loading.clone();
        let error = error.clone();
        let contest_id = contest_id.clone();

        use_effect_with(contest_id.clone(), move |_| {
            let contest_details = contest_details.clone();
            let loading = loading.clone();
            let error = error.clone();
            let contest_id = contest_id.clone();

            wasm_bindgen_futures::spawn_local(async move {
                loading.set(true);
                error.set(None);

                gloo::console::log!("Fetching contest details for ID:", &contest_id);

                // Normalize contest id from route/list (supports `contest:<uuid>`, backticks, etc.)
                let contest_key = contest_key_from_any(&contest_id);

                // First get contest stats
                let stats_url = format!("/api/analytics/contests/{}/stats", contest_key);
                let stats_result = authenticated_get(&stats_url).send().await;

                let contest_url = format!("/api/contests/{}", contest_key);
                gloo::console::log!("Fetching from URL:", &contest_url);
                let contest_result = authenticated_get(&contest_url).send().await;

                match (stats_result, contest_result) {
                    (Ok(stats_response), Ok(contest_response)) => {
                        if stats_response.ok() && contest_response.ok() {
                            if let (Ok(stats_data), Ok(contest_data)) = (
                                stats_response.json::<Value>().await,
                                contest_response.json::<Value>().await,
                            ) {
                                // Debug: Log venue data structure
                                log::debug!("🔍 Venue data structure: {:?}", contest_data["venue"]);
                                log::debug!(
                                    "🔍 Venue display_name: {:?}",
                                    contest_data["venue"]["display_name"]
                                );
                                log::debug!("🔍 Venue name: {:?}", contest_data["venue"]["name"]);
                                log::debug!(
                                    "🔍 Venue formatted_address: {:?}",
                                    contest_data["venue"]["formatted_address"]
                                );
                                log::debug!("🔍 Venue lat: {:?}", contest_data["venue"]["lat"]);
                                log::debug!("🔍 Venue lng: {:?}", contest_data["venue"]["lng"]);
                                log::debug!(
                                    "🔍 All venue fields: {:?}",
                                    contest_data["venue"]
                                        .as_object()
                                        .map(|obj| obj.keys().collect::<Vec<_>>())
                                );

                                // Parse contest details
                                let contest = ContestData {
                                    id: contest_id,
                                    name: contest_data["name"]
                                        .as_str()
                                        .unwrap_or("Unknown Contest")
                                        .to_string(),
                                    start: contest_data["start"].as_str().unwrap_or("").to_string(),
                                    stop: contest_data["stop"].as_str().unwrap_or("").to_string(),
                                    duration_minutes: contest_play_minutes(&contest_data),
                                    creator_id: contest_json_creator_id(&contest_data),
                                    creator_handle: contest_data["creator_handle"]
                                        .as_str()
                                        .or_else(|| contest_data["creatorHandle"].as_str())
                                        .map(|s| s.to_string()),
                                    created_at: contest_data["created_at"]
                                        .as_str()
                                        .or_else(|| contest_data["createdAt"].as_str())
                                        .map(|s| s.to_string()),
                                    venue: VenueInfo {
                                        id: contest_data["venue"]["id"]
                                            .as_str()
                                            .unwrap_or("")
                                            .to_string(),
                                        name: contest_data["venue"]["displayName"]
                                            .as_str()
                                            .unwrap_or("Venue")
                                            .to_string(),
                                        display_name: contest_data["venue"]["displayName"]
                                            .as_str()
                                            .map(|s| s.to_string()),
                                        formatted_address: contest_data["venue"]
                                            ["formattedAddress"]
                                            .as_str()
                                            .map(|s| s.to_string()),
                                        lat: contest_data["venue"]["lat"].as_f64().unwrap_or(0.0),
                                        lng: contest_data["venue"]["lng"].as_f64().unwrap_or(0.0),
                                        timezone: contest_data["venue"]["timezone"]
                                            .as_str()
                                            .unwrap_or("UTC")
                                            .to_string(),
                                    },
                                    games: contest_data["games"]
                                        .as_array()
                                        .map(|games| {
                                            games
                                                .iter()
                                                .map(|g| {
                                                    // Extract bgg_id from URL string if it's stored as a URL
                                                    let bgg_id = if let Some(bgg_id_value) =
                                                        g["bgg_id"].as_str()
                                                    {
                                                        if bgg_id_value.contains(
                                                            "boardgamegeek.com/boardgame/",
                                                        ) {
                                                            // Extract the numeric ID from the URL
                                                            bgg_id_value
                                                                .split(
                                                                    "boardgamegeek.com/boardgame/",
                                                                )
                                                                .last()
                                                                .and_then(|id_str| {
                                                                    id_str.parse::<i64>().ok()
                                                                })
                                                        } else {
                                                            // Try to parse as direct numeric value
                                                            bgg_id_value.parse::<i64>().ok()
                                                        }
                                                    } else {
                                                        // Try to parse as numeric value directly
                                                        g["bgg_id"].as_i64()
                                                    };

                                                    GameInfo {
                                                        id: g["id"]
                                                            .as_str()
                                                            .unwrap_or("")
                                                            .to_string(),
                                                        name: g["name"]
                                                            .as_str()
                                                            .unwrap_or("Unknown Game")
                                                            .to_string(),
                                                        bgg_id,
                                                    }
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default(),
                                    participants: {
                                        let mut participants: Vec<ParticipantInfo> = contest_data
                                            ["outcomes"]
                                            .as_array()
                                            .map(|outcomes| {
                                                outcomes
                                                    .iter()
                                                    .map(|o| ParticipantInfo {
                                                        player_id: o["player_id"]
                                                            .as_str()
                                                            .unwrap_or("")
                                                            .to_string(),
                                                        handle: o["handle"]
                                                            .as_str()
                                                            .unwrap_or("Unknown Player")
                                                            .to_string(),
                                                        firstname: None, // Backend doesn't send firstname/lastname
                                                        lastname: None,
                                                        place: o["place"]
                                                            .as_i64()
                                                            .map(|n| n as i32)
                                                            .or_else(|| {
                                                                o["place"]
                                                                    .as_str()
                                                                    .and_then(|s| s.parse().ok())
                                                            })
                                                            .unwrap_or(0),
                                                        result: o["result"]
                                                            .as_str()
                                                            .unwrap_or("")
                                                            .to_string(),
                                                        score: outcome_score_from_json(o),
                                                    })
                                                    .collect()
                                            })
                                            .unwrap_or_default();

                                        // Sort participants by place (1st place first, then 2nd, etc.)
                                        participants.sort_by_key(|p| p.place);
                                        participants
                                    },
                                    stats: Some(ContestStats {
                                        participant_count: stats_data["participant_count"]
                                            .as_i64()
                                            .unwrap_or(0)
                                            as i32,
                                        completion_count: stats_data["completion_count"]
                                            .as_i64()
                                            .unwrap_or(0)
                                            as i32,
                                        completion_rate: stats_data["completion_rate"]
                                            .as_f64()
                                            .unwrap_or(0.0),
                                        average_placement: stats_data["average_placement"]
                                            .as_f64()
                                            .unwrap_or(0.0),
                                        duration_minutes: contest_play_minutes(&contest_data),
                                        most_popular_game: stats_data["most_popular_game"]
                                            .as_str()
                                            .map(|s| s.to_string()),
                                        difficulty_rating: stats_data["difficulty_rating"]
                                            .as_f64()
                                            .unwrap_or(5.0),
                                        excitement_rating: stats_data["excitement_rating"]
                                            .as_f64()
                                            .unwrap_or(5.0),
                                    }),
                                    moderation_status: contest_data["moderation_status"]
                                        .as_str()
                                        .unwrap_or("")
                                        .to_string(),
                                    moderation_note: contest_data["moderation_note"]
                                        .as_str()
                                        .filter(|s| !s.is_empty())
                                        .map(|s| s.to_string()),
                                    image_url: contest_data["image_url"]
                                        .as_str()
                                        .map(|s| s.to_string()),
                                    image_detail_url: contest_data["image_detail_url"]
                                        .as_str()
                                        .or_else(|| contest_data["imageDetailUrl"].as_str())
                                        .map(|s| s.to_string()),
                                };

                                // Debug: Log the final parsed venue data
                                log::debug!("🔍 Final parsed venue: id={}, name={}, display_name={:?}, formatted_address={:?}, lat={}, lng={}, timezone={}",
                                    contest.venue.id, contest.venue.name, contest.venue.display_name,
                                    contest.venue.formatted_address, contest.venue.lat, contest.venue.lng, contest.venue.timezone);

                                contest_details.set(Some(contest));
                            } else {
                                error.set(Some("Failed to parse contest data".to_string()));
                            }
                        } else {
                            gloo::console::error!(
                                "Failed to fetch contest data - stats ok:",
                                stats_response.ok(),
                                "contest ok:",
                                contest_response.ok()
                            );
                            error.set(Some("Failed to fetch contest data".to_string()));
                        }
                    }
                    (Err(e), _) => {
                        gloo::console::error!("Stats fetch error:", &e.to_string());
                        error.set(Some(format!("Failed to fetch contest stats: {}", e)));
                    }
                    (_, Err(e)) => {
                        gloo::console::error!("Contest fetch error:", &e.to_string());
                        error.set(Some(format!("Failed to fetch contest details: {}", e)));
                    }
                }

                loading.set(false);
            });

            || ()
        });
    }

    {
        let share_text = share_text.clone();
        let rivalry_lines = rivalry_lines.clone();
        let auth = auth.clone();
        use_effect_with(contest_details.clone(), move |details| {
            if let Some(contest) = details.as_ref() {
                share_text.set(Some(build_share_summary(contest)));
                if let Some(me) = auth.state.player.as_ref() {
                    let my_id = contest_key_from_any(&me.id);
                    let opponents: Vec<String> = contest
                        .participants
                        .iter()
                        .filter(|p| contest_key_from_any(&p.player_id) != my_id)
                        .map(|p| p.player_id.clone())
                        .collect();
                    let rivalry_lines = rivalry_lines.clone();
                    wasm_bindgen_futures::spawn_local(async move {
                        let mut lines = Vec::new();
                        for opp_id in opponents {
                            let url = format!(
                                "/api/analytics/player/head-to-head/{}",
                                contest_key_from_any(&opp_id)
                            );
                            if let Ok(resp) = authenticated_get(&url).send().await {
                                if resp.ok() {
                                    if let Ok(v) = resp.json::<Value>().await {
                                        let handle = v
                                            .get("opponent_handle")
                                            .and_then(|x| x.as_str())
                                            .unwrap_or("opponent")
                                            .to_string();
                                        lines.push(RivalryLine {
                                            handle,
                                            my_wins: v
                                                .get("my_wins")
                                                .and_then(|x| x.as_i64())
                                                .unwrap_or(0) as i32,
                                            opponent_wins: v
                                                .get("opponent_wins")
                                                .and_then(|x| x.as_i64())
                                                .unwrap_or(0) as i32,
                                            total_contests: v
                                                .get("total_contests")
                                                .and_then(|x| x.as_i64())
                                                .unwrap_or(0) as i32,
                                        });
                                    }
                                }
                            }
                        }
                        rivalry_lines.set(lines);
                    });
                }
            }
            || ()
        });
    }

    let on_back = {
        let navigator = navigator.clone();
        Callback::from(move |_| navigator.push(&Route::Contests))
    };

    let submit_moderation_flash = use_state(|| None::<String>);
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
                }
            }
            || ()
        });
    }

    let on_delete_contest = {
        let navigator = navigator.clone();
        let toast_context = toast_context.clone();
        let contest_details = contest_details.clone();
        Callback::from(move |_| {
            let Some(contest) = (*contest_details).clone() else {
                return;
            };
            if !gloo::dialogs::confirm(&format!(
                "Permanently delete contest \"{}\"? This cannot be undone.",
                contest.name
            )) {
                return;
            }
            let navigator = navigator.clone();
            let toast_context = toast_context.clone();
            let id_for_api = contest_key_from_any(&contest.id);
            wasm_bindgen_futures::spawn_local(async move {
                match delete_contest(&id_for_api).await {
                    Ok(()) => {
                        let toast = Toast::new("Contest deleted".to_string(), ToastType::Success)
                            .with_duration(5000);
                        toast_context.add_toast.emit(toast);
                        navigator.push(&Route::Contests);
                    }
                    Err(e) => {
                        let toast = Toast::new(e, ToastType::Error).with_duration(8000);
                        toast_context.add_toast.emit(toast);
                    }
                }
            });
        })
    };

    html! {
        <div class="stg-page">
            <header class="app-bar-material">
                <div class="container mx-auto px-4 py-3">
                    <div class="flex flex-wrap items-center gap-3">
                        <button
                            onclick={on_back}
                            class="stg-btn px-3 py-1.5 text-sm"
                        >
                            <svg class="h-4 w-4" fill="currentColor" viewBox="0 0 20 20">
                                <path fill-rule="evenodd" d="M9.707 16.707a1 1 0 01-1.414 0l-6-6a1 1 0 010-1.414l6-6a1 1 0 011.414 1.414L5.414 9H17a1 1 0 110 2H5.414l4.293 4.293a1 1 0 010 1.414z" clip-rule="evenodd" />
                            </svg>
                            <span class="font-medium text-sm">{"Back to contests"}</span>
                        </button>
                        <div class="min-w-0 flex-1 basis-40">
                            <h1 class="stg-heading text-xl">{"Contest Details"}</h1>
                            <p class="text-sm text-muted">{"View contest information, participants, and statistics"}</p>
                        </div>
                        if auth.state.is_admin() && contest_details.is_some() {
                            <button
                                type="button"
                                onclick={on_delete_contest.clone()}
                                class="px-3 py-1.5 text-sm font-medium text-red-700 bg-red-50 border border-red-200 rounded-md hover:bg-red-100 transition-colors"
                            >
                                {"Delete contest"}
                            </button>
                        }
                        if let Some(contest) = contest_details.as_ref() {
                            if auth.state.is_admin() || viewer_is_contest_creator(contest, &auth) {
                                <a
                                    href={format!("/contest/create?edit={}", contest_key_from_any(&contest_id))}
                                    class="stg-btn px-3 py-1.5 text-sm"
                                >
                                    {"Edit contest"}
                                </a>
                            }
                        }
                        if contest_details.is_some() {
                            <a
                                href={format!("/contest/create?from={}", contest_key_from_any(&contest_id))}
                                class="stg-btn-secondary px-3 py-1.5 text-sm"
                            >
                                {"Record similar contest"}
                            </a>
                        }
                    </div>
                </div>
            </header>

            <main class="container mx-auto px-4 py-4">
                if *loading {
                    <div class="flex items-center justify-center py-12">
                        <div class="animate-spin rounded-full h-12 w-12 border-b-2 border-blue-600"></div>
                        <span class="ml-3 text-lg text-gray-600">{"Loading contest details..."}</span>
                    </div>
                } else if let Some(err) = &*error {
                    <div class="bg-red-50 border border-red-200 rounded-lg p-6 shadow-sm">
                        <div class="flex items-center">
                            <div class="flex-shrink-0">
                                <svg class="h-5 w-5 text-red-400" viewBox="0 0 20 20" fill="currentColor">
                                    <path fill-rule="evenodd" d="M10 18a8 8 0 100-16 8 8 0 000 16zM8.707 7.293a1 1 0 00-1.414 1.414L8.586 10l-1.293 1.293a1 1 0 101.414 1.414L10 11.414l1.293 1.293a1 1 0 001.414-1.414L11.414 10l1.293-1.293a1 1 0 00-1.414-1.414L10 8.586 8.707 7.293z" clip-rule="evenodd" />
                                </svg>
                            </div>
                            <div class="ml-3">
                                <h3 class="text-sm font-medium text-red-800">{"Error loading contest details"}</h3>
                                <div class="mt-2 text-sm text-red-700">{err}</div>
                            </div>
                        </div>
                    </div>
                } else if let Some(contest) = &*contest_details {
                    <div class="space-y-6">
                        if let Some(msg) = (*submit_moderation_flash).clone() {
                            <div class="rounded-lg border border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-950">
                                {msg}
                            </div>
                        }
                        if (auth.state.is_admin() || viewer_is_contest_creator(contest, &auth))
                            && contest.moderation_status == moderation_status::PENDING
                        {
                            <div class="rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-950 shadow-sm">
                                <strong>{"Pending review"}</strong>
                                {" — This contest is not public yet. It will appear in search after a moderator approves it. Community moderation is not legal advice."}
                            </div>
                        }
                        if (auth.state.is_admin() || viewer_is_contest_creator(contest, &auth))
                            && contest.moderation_status == moderation_status::REJECTED
                        {
                            <div class="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-900 shadow-sm">
                                <strong>{"Not approved"}</strong>
                                {if let Some(note) = contest.moderation_note.as_deref().filter(|s| !s.is_empty()) {
                                    html! { <span>{format!(" — {}", note)}</span> }
                                } else {
                                    html! { <span>{" — See a moderator if you think this was a mistake."}</span> }
                                }}
                            </div>
                        }
                        // Contest Header with gradient background
                        <div class="relative overflow-hidden rounded-xl bg-felt-dark p-4 text-paper shadow-sm">
                            <div class="relative z-10">
                                <div class="flex justify-between items-start mb-3 gap-4">
                                    <div class="flex flex-1 items-start gap-4 min-w-0">
                                        <ContestThumbnailEditor
                                            contest_id={contest.id.clone()}
                                            image_url={contest.image_url.clone()}
                                            image_detail_url={contest.image_detail_url.clone()}
                                            can_edit={viewer_can_edit_contest_image(contest, &auth)}
                                            on_image_url_change={{
                                                let contest_details = contest_details.clone();
                                                Callback::from(move |(url, detail_url): (Option<String>, Option<String>)| {
                                                    if let Some(c) = (*contest_details).clone() {
                                                        let mut updated = c;
                                                        updated.image_url = url;
                                                        updated.image_detail_url = detail_url;
                                                        contest_details.set(Some(updated));
                                                    }
                                                })
                                            }}
                                        />
                                        <div class="flex-1 min-w-0">
                                        <h2 class="font-serif text-2xl font-bold mb-2">{&contest.name}</h2>
                                        <div class="flex items-center space-x-4 text-paper/80 text-sm">
                                            <div class="flex items-center space-x-1">
                                                <svg class="h-3 w-3" fill="currentColor" viewBox="0 0 20 20">
                                                    <path fill-rule="evenodd" d="M6 2a1 1 0 00-1 1v1H4a2 2 0 00-2 2v10a2 2 0 002 2h12a2 2 0 002-2V6a2 2 0 00-2-2h-1V3a1 1 0 10-2 0v1H7V3a1 1 0 00-1-1zm0 5a1 1 0 000 2h8a1 1 0 100-2H6z" clip-rule="evenodd" />
                                                </svg>
                                                <span>{format_date(&contest.start, &contest.venue.timezone)}</span>
                                                <span>{" → "}</span>
                                                <span>{format_date(&contest.stop, &contest.venue.timezone)}</span>
                                            </div>
                                            <div class="flex items-center space-x-1">
                                                <svg class="h-3 w-3" fill="currentColor" viewBox="0 0 20 20">
                                                    <path fill-rule="evenodd" d="M10 18a8 8 0 100-16 8 8 0 000 16zm1-12a1 1 0 10-2 0v4a1 1 0 00.293.707l2.828 2.829a1 1 0 101.415-1.415L11 9.586V6z" clip-rule="evenodd" />
                                                </svg>
                                                <span>{"Duration: "}{format_duration(contest.duration_minutes)}</span>
                                            </div>
                                        </div>
                                        if !contest.creator_summary_line().is_empty() {
                                            <p class="mt-2 text-sm text-paper/80 border-t border-paper/20 pt-2">
                                                {contest.creator_summary_line()}
                                            </p>
                                        }
                                        </div>
                                    </div>
                                    if let Some(stats) = &contest.stats {
                                        <div class="text-right bg-white bg-opacity-20 rounded-md p-2 backdrop-blur-sm">
                                            <div class="text-2xl font-bold">{stats.participant_count}</div>
                                            <div class="text-xs text-paper/80">{"Participants"}</div>
                                        </div>
                                    }
                                </div>
                            </div>
                        </div>

                                                // Venue and Games in a tighter grid
                        <div class="grid grid-cols-1 lg:grid-cols-2 gap-4">
                            <div class="bg-white rounded-md shadow-sm border border-gray-100 p-3 hover:shadow-md transition-shadow duration-200">
                                <div class="flex items-center mb-2">
                                    <div class="p-1.5 bg-blue-100 rounded-md mr-2">
                                        <svg class="h-4 w-4 text-blue-600" fill="currentColor" viewBox="0 0 20 20">
                                            <path fill-rule="evenodd" d="M5.05 4.05a7 7 0 119.9 9.9L10 18.9l-4.95-4.95a7 7 0 010-9.9zM10 11a2 2 0 100-4 2 2 0 000 4z" clip-rule="evenodd" />
                                        </svg>
                                    </div>
                                    <h3 class="text-base font-semibold text-gray-900">{"Venue"}</h3>
                                </div>
                                <div class="space-y-1.5">
                                    <p class="text-sm font-medium text-gray-900">
                                        {if let Some(display_name) = &contest.venue.display_name {
                                            if !display_name.is_empty() && display_name != "Unknown Venue" {
                                                display_name.clone()
                                            } else if !contest.venue.name.is_empty() && contest.venue.name != "Venue" {
                                                contest.venue.name.clone()
                                            } else {
                                                "Venue".to_string()
                                            }
                                        } else if !contest.venue.name.is_empty() && contest.venue.name != "Venue" {
                                            contest.venue.name.clone()
                                        } else {
                                            "Venue".to_string()
                                        }}
                                    </p>
                                    if contest.venue.lat != 0.0 && contest.venue.lng != 0.0 {
                                        <p class="text-xs text-gray-600 flex items-center">
                                            <svg class="h-3 w-3 mr-1.5 text-gray-400" fill="currentColor" viewBox="0 0 20 20">
                                                <path fill-rule="evenodd" d="M5.05 4.05a7 7 0 119.9 9.9L10 18.9l-4.95-4.95a7 7 0 010-9.9zM10 11a2 2 0 100-4 2 2 0 000 4z" clip-rule="evenodd" />
                                            </svg>
                                            <a
                                                href={format!("https://www.google.com/maps?q={},{}", contest.venue.lat, contest.venue.lng)}
                                                target="_blank"
                                                rel="noopener noreferrer"
                                                class="text-blue-600 hover:text-blue-800 underline hover:no-underline transition-colors"
                                            >
                                                {format!("{:.4}, {:.4}", contest.venue.lat, contest.venue.lng)}
                                            </a>
                                        </p>
                                    }
                                    if let Some(address) = &contest.venue.formatted_address {
                                        if !address.is_empty() && address != "Address not available" {
                                            <p class="text-xs text-gray-500 flex items-center">
                                                <svg class="h-3 w-3 mr-1.5 text-gray-400" fill="currentColor" viewBox="0 0 20 20">
                                                    <path fill-rule="evenodd" d="M5.05 4.05a7 7 0 119.9 9.9L10 18.9l-4.95-4.95a7 7 0 010-9.9zM10 11a2 2 0 100-4 2 2 0 000 4z" clip-rule="evenodd" />
                                                </svg>
                                                {address}
                                            </p>
                                        }
                                    }
                                </div>
                            </div>

                            <div class="bg-white rounded-md shadow-sm border border-gray-100 p-3 hover:shadow-md transition-shadow duration-200">
                                <div class="flex items-center mb-2">
                                    <div class="p-1.5 bg-green-100 rounded-md mr-2">
                                        <svg class="h-4 w-4 text-green-600" fill="currentColor" viewBox="0 0 20 20">
                                            <path d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
                                        </svg>
                                    </div>
                                    <h3 class="text-base font-semibold text-gray-900">{"Games Played"}</h3>
                                </div>
                                <div class="space-y-1.5">
                                    {contest.games.iter().map(|game| {
                                        html! {
                                            <div class="flex items-center justify-between p-1.5 bg-gray-50 rounded-md hover:bg-gray-100 transition-colors">
                                                <div class="flex items-center">
                                                    {if let Some(bgg_id) = game.bgg_id {
                                                        html! {
                                                            <a
                                                                href={format!("https://boardgamegeek.com/boardgame/{}", bgg_id)}
                                                                target="_blank"
                                                                rel="noopener noreferrer"
                                                                class="font-medium text-blue-600 hover:text-blue-800 underline hover:no-underline transition-colors text-sm"
                                                            >
                                                                {&game.name}
                                                            </a>
                                                        }
                                                    } else {
                                                        html! {
                                                            <span class="font-medium text-gray-900 text-sm">{&game.name}</span>
                                                        }
                                                    }}

                                                </div>
                                                <div class="w-1.5 h-1.5 bg-green-400 rounded-full"></div>
                                            </div>
                                        }
                                    }).collect::<Html>()}
                                </div>
                            </div>
                        </div>

                        // Share result + rivalry
                        if let Some(summary) = (*share_text).clone() {
                            <div class="bg-white rounded-md shadow-sm border border-gray-100 p-3 mb-4">
                                <h3 class="text-base font-semibold text-gray-900 mb-2">{"Share result"}</h3>
                                <p class="text-sm text-gray-700 mb-3">{summary.clone()}</p>
                                <div class="flex flex-wrap gap-2">
                                    <button
                                        type="button"
                                        class="px-3 py-2 rounded-md border border-gray-300 text-sm hover:bg-gray-50"
                                        onclick={{
                                            let summary = summary.clone();
                                            let toast_context = toast_context.clone();
                                            Callback::from(move |_| {
                                                if let Some(win) = web_sys::window() {
                                                    let clipboard = win.navigator().clipboard();
                                                    let _ = clipboard.write_text(&summary);
                                                    let toast = Toast::new(
                                                        "Summary copied".to_string(),
                                                        ToastType::Success,
                                                    )
                                                    .with_duration(3000);
                                                    toast_context.add_toast.emit(toast);
                                                }
                                            })
                                        }}
                                    >
                                        {"Copy summary"}
                                    </button>
                                </div>
                                if !(*rivalry_lines).is_empty() {
                                    <div class="mt-4 border-t border-gray-100 pt-3">
                                        <h4 class="text-sm font-semibold text-gray-800 mb-2">{"Your rivalries in this game"}</h4>
                                        <ul class="space-y-1 text-sm text-gray-600">
                                            {(*rivalry_lines).iter().map(|r| html! {
                                                <li>
                                                    {format!(
                                                        "@{} — you {}-{} ({} contests)",
                                                        r.handle, r.my_wins, r.opponent_wins, r.total_contests
                                                    )}
                                                </li>
                                            }).collect::<Html>()}
                                        </ul>
                                    </div>
                                }
                            </div>
                        }

                        // AI: Smacktalk generator (MVP)
                        <div class="bg-white rounded-md shadow-sm border border-gray-100 p-3 mb-4">
                            <div class="flex items-center justify-between gap-3">
                                <div class="min-w-0">
                                    <h3 class="text-base font-semibold text-gray-900">{"Smacktalk generator"}</h3>
                                </div>
                                <button
                                    type="button"
                                    onclick={on_open_smack}
                                    class="px-3 py-2 rounded-md bg-gray-900 text-white text-sm hover:bg-black"
                                >
                                    {"Generate"}
                                </button>
                            </div>

                            if *smack_open {
                                <div class="mt-3 border-t border-gray-200 pt-3 space-y-3">
                                    <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
                                        <div class="flex items-center gap-2">
                                            <button
                                                type="button"
                                                onclick={on_smack_generate.clone()}
                                                disabled={*smack_loading}
                                                class="px-3 py-2 rounded-md bg-blue-600 text-white text-sm hover:bg-blue-700 disabled:opacity-50"
                                            >
                                                if *smack_loading {
                                                    {"Generating…"}
                                                } else if smack_featured.is_some() {
                                                    {"Regenerate"}
                                                } else {
                                                    {"Generate"}
                                                }
                                            </button>
                                            <button
                                                type="button"
                                                onclick={{
                                                    let smack_options_open = smack_options_open.clone();
                                                    Callback::from(move |_| smack_options_open.set(!*smack_options_open))
                                                }}
                                                class="px-3 py-2 rounded-md border border-gray-300 text-sm hover:bg-gray-50"
                                            >
                                                if *smack_options_open {{"Hide options"}} else {{"Options"}}
                                            </button>
                                            <button
                                                type="button"
                                                onclick={on_close_smack}
                                                class="px-3 py-2 rounded-md border border-gray-300 text-sm hover:bg-gray-50"
                                            >
                                                {"Close"}
                                            </button>
                                        </div>
                                        <div class="text-xs text-gray-500">
                                            {"One line, ready to copy."}
                                        </div>
                                    </div>

                                    if *smack_options_open {
                                        <div class="grid grid-cols-1 sm:grid-cols-3 gap-3">
                                            <div>
                                                <label class="block text-xs font-medium text-gray-600 mb-1">{"Target"}</label>
                                                <select
                                                    value={(*smack_target).clone()}
                                                    onchange={{
                                                        let smack_target = smack_target.clone();
                                                        Callback::from(move |e: Event| {
                                                            let s: web_sys::HtmlSelectElement = e.target_unchecked_into();
                                                            smack_target.set(s.value());
                                                        })
                                                    }}
                                                    class="w-full px-2 py-2 text-sm border border-gray-300 rounded-md"
                                                >
                                                    <option value="everyone">{"Everyone"}</option>
                                                    <option value="winner">{"Winner"}</option>
                                                    <option value="runner_up">{"Runner-up"}</option>
                                                </select>
                                            </div>
                                            <div>
                                                <label class="block text-xs font-medium text-gray-600 mb-1">{"Style"}</label>
                                                <select
                                                    value={(*smack_style).clone()}
                                                    onchange={{
                                                        let smack_style = smack_style.clone();
                                                        Callback::from(move |e: Event| {
                                                            let s: web_sys::HtmlSelectElement = e.target_unchecked_into();
                                                            smack_style.set(s.value());
                                                        })
                                                    }}
                                                    class="w-full px-2 py-2 text-sm border border-gray-300 rounded-md"
                                                >
                                                    <option value="short">{"Short"}</option>
                                                    <option value="medium">{"Medium"}</option>
                                                    <option value="set_3">{"Set of 3"}</option>
                                                </select>
                                            </div>
                                            <div>
                                                <label class="block text-xs font-medium text-gray-600 mb-1">{"Intensity"}</label>
                                                <select
                                                    value={(*smack_intensity).clone()}
                                                    onchange={{
                                                        let smack_intensity = smack_intensity.clone();
                                                        Callback::from(move |e: Event| {
                                                            let s: web_sys::HtmlSelectElement = e.target_unchecked_into();
                                                            smack_intensity.set(s.value());
                                                        })
                                                    }}
                                                    class="w-full px-2 py-2 text-sm border border-gray-300 rounded-md"
                                                >
                                                    <option value="low">{"Low"}</option>
                                                    <option value="med">{"Med"}</option>
                                                    <option value="high">{"High"}</option>
                                                </select>
                                            </div>
                                        </div>
                                    }

                                    if let Some(err) = (*smack_error).clone() {
                                        <div class="rounded-md border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-800">
                                            {err}
                                        </div>
                                    }

                                    if let Some(featured) = (*smack_featured).clone() {
                                        <div class="rounded-md border border-gray-200 bg-gray-50 px-3 py-3">
                                            <div class="flex items-start justify-between gap-3">
                                                <div class="text-sm font-medium text-gray-900 whitespace-pre-wrap flex-1">
                                                    {featured.clone()}
                                                </div>
                                                <button
                                                    type="button"
                                                    onclick={{
                                                        let add_toast = toast_context.add_toast.clone();
                                                        Callback::from(move |_| {
                                                            if let Some(w) = web_sys::window() {
                                                                let clipboard = w.navigator().clipboard();
                                                                let _ = clipboard.write_text(&featured);
                                                                add_toast.emit(Toast::new(
                                                                    "Copied to clipboard".to_string(),
                                                                    ToastType::Success,
                                                                ));
                                                            }
                                                        })
                                                    }}
                                                    class="shrink-0 text-xs px-2 py-1 rounded border border-gray-300 hover:bg-white"
                                                >
                                                    {"Copy"}
                                                </button>
                                            </div>
                                        </div>
                                    }
                                </div>
                            }
                        </div>

                        // Participants Table with enhanced styling
                        <div class="stg-card overflow-hidden">
                            <div class="px-3 py-2 border-b border-[#e4d9c5] bg-paper">
                                <h3 class="text-base font-semibold text-gray-900 flex items-center">
                                    <svg class="h-4 w-4 mr-2 text-blue-600" fill="currentColor" viewBox="0 0 20 20">
                                        <path d="M13 6a3 3 0 11-6 0 3 3 0 016 0zM18 8a2 2 0 11-4 0 2 2 0 014 0zM14 15a4 4 0 00-8 0v3h8v-3z" />
                                    </svg>
                                    {"Participants"}
                                </h3>
                            </div>
                            <div class="overflow-x-auto">
                                <table class="min-w-full divide-y divide-gray-200">
                                    <thead class="bg-gray-50">
                                        <tr>
                                            <th class="px-3 py-1.5 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Place"}</th>
                                            <th class="px-3 py-1.5 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Player"}</th>
                                            <th class="px-3 py-1.5 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Score"}</th>
                                            <th class="px-3 py-1.5 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">{"Result"}</th>
                                        </tr>
                                    </thead>
                                    <tbody class="bg-white divide-y divide-gray-200">
                                        {contest.participants.iter().map(|participant| {
                                            let place_class = if participant.place == 1 {
                                                "bg-gradient-to-r from-yellow-400 to-yellow-500 text-white"
                                            } else if participant.place == 2 {
                                                "bg-gradient-to-r from-gray-400 to-gray-500 text-white"
                                            } else if participant.place == 3 {
                                                "bg-gradient-to-r from-orange-400 to-orange-500 text-white"
                                            } else {
                                                "bg-gray-100 text-gray-700"
                                            };

                                            html! {
                                                <tr class="hover:bg-gray-50 transition-colors">
                                                    <td class="px-3 py-2 whitespace-nowrap">
                                                        <span class={classes!("inline-flex", "items-center", "px-1.5", "py-0.5", "rounded-full", "text-xs", "font-medium", place_class)}>
                                                            {if participant.place > 0 { format!("#{}", participant.place) } else { "N/A".to_string() }}
                                                        </span>
                                                    </td>
                                                    <td class="px-3 py-2 whitespace-nowrap">
                                                        <div class="flex items-center">
                                                            <div class="flex-shrink-0 h-6 w-6">
                                                                <div class="h-6 w-6 rounded-full bg-felt flex items-center justify-center text-white font-bold text-xs">
                                                                    {participant.handle.chars().next().unwrap_or('?').to_uppercase().next().unwrap_or('?')}
                                                                </div>
                                                            </div>
                                                            <div class="ml-2">
                                                                if player_profile_key(&participant.player_id).is_empty() {
                                                                    <div class="text-sm font-medium text-gray-900">{&participant.handle}</div>
                                                                } else {
                                                                    <Link<Route>
                                                                        to={Route::PlayerProfile { player_id: player_profile_key(&participant.player_id) }}
                                                                        classes="text-sm font-medium text-felt hover:text-felt-700 hover:underline"
                                                                    >
                                                                        {&participant.handle}
                                                                    </Link<Route>>
                                                                }
                                                                if let (Some(first), Some(last)) = (&participant.firstname, &participant.lastname) {
                                                                    <div class="text-xs text-gray-500">{first} {" "} {last}</div>
                                                                }
                                                            </div>
                                                        </div>
                                                    </td>
                                                    <td class="px-3 py-2 whitespace-nowrap text-sm text-gray-800">
                                                        {if participant.score.trim().is_empty() {
                                                            html! { <span class="text-gray-400">{"—"}</span> }
                                                        } else {
                                                            html! { <span>{participant.score.trim()}</span> }
                                                        }}
                                                    </td>
                                                    <td class="px-3 py-2 whitespace-nowrap">
                                                        <span class={classes!("inline-flex", "items-center", "px-1.5", "py-0.5", "rounded-full", "text-xs", "font-medium",
                                                            if participant.result.to_lowercase() == "won" { "bg-green-100 text-green-800" }
                                                            else if participant.result.to_lowercase() == "lost" { "bg-red-100 text-red-800" }
                                                            else { "bg-gray-100 text-gray-800" }
                                                        )}>
                                                            {&participant.result}
                                                        </span>
                                                    </td>
                                                </tr>
                                            }
                                        }).collect::<Html>()}
                                    </tbody>
                                </table>
                            </div>
                        </div>

                        // Contest Statistics with beautiful cards
                        if let Some(stats) = &contest.stats {
                            <div class="stg-card p-3">
                                <h3 class="text-base font-semibold text-ink mb-3 flex items-center">
                                    <svg class="h-4 w-4 mr-2 text-felt" fill="currentColor" viewBox="0 0 20 20">
                                        <path d="M2 11a1 1 0 011-1h2a1 1 0 011 1v5a1 1 0 01-1 1H3a1 1 0 01-1-1v-5zM8 7a1 1 0 011-1h2a1 1 0 011 1v9a1 1 0 01-1 1H9a1 1 0 01-1-1V7zM14 4a1 1 0 011-1h2a1 1 0 011 1v12a1 1 0 01-1 1h-2a1 1 0 01-1-1V4z" />
                                    </svg>
                                    {"Contest Statistics"}
                                </h3>
                                <div class="grid grid-cols-2 md:grid-cols-4 gap-3">
                                    <div class="text-center p-2 bg-gradient-to-br from-blue-50 to-blue-100 rounded-md border border-blue-200">
                                        <div class="text-xl font-bold text-blue-600">{format!("{:.1}%", stats.completion_rate)}</div>
                                        <div class="text-xs text-blue-700 font-medium">{"Completion Rate"}</div>
                                    </div>
                                    <div class="text-center p-2 bg-gradient-to-br from-green-50 to-green-100 rounded-md border border-green-200">
                                        <div class="text-xl font-bold text-green-600">{format!("{:.1}", stats.average_placement)}</div>
                                        <div class="text-xs text-green-700 font-medium">{"Avg Placement"}</div>
                                    </div>
                                    <div class="text-center p-2 bg-felt-50 rounded-md border border-felt-200">
                                        <div class="text-xl font-bold text-felt">{format!("{:.1}", stats.difficulty_rating)}</div>
                                        <div class="text-xs text-felt-700 font-medium">{"Difficulty"}</div>
                                    </div>
                                    <div class="text-center p-2 bg-gradient-to-br from-orange-50 to-orange-100 rounded-md border border-orange-200">
                                        <div class="text-xl font-bold text-orange-600">{format!("{:.1}", stats.excitement_rating)}</div>
                                        <div class="text-xs text-orange-700 font-medium">{"Excitement"}</div>
                                    </div>
                                </div>
                            </div>
                        }
                    </div>
                }
            </main>
        </div>
    }
}
