use serde::{Deserialize, Serialize};
use std::hash::Hash;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "type", content = "id")]
pub enum RatingScope {
    Global,
    Game(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerRatingDto {
    pub player_id: String,
    pub scope: RatingScope,
    /// 1500-scale display rating derived from the OpenSkill ordinal.
    pub rating: f64,
    /// Kept for older clients; OpenSkill uncertainty is `sigma`.
    #[serde(default)]
    pub rd: f64,
    #[serde(default)]
    pub volatility: f64,
    #[serde(default)]
    pub mu: f64,
    #[serde(default)]
    pub sigma: f64,
    #[serde(default)]
    pub ordinal: f64,
    pub games_played: i32,
    pub last_period_end: Option<String>,
    #[serde(default)]
    pub last_played_at: Option<String>,
    #[serde(default)]
    pub game_name: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerRatingHistoryPointDto {
    pub player_id: String,
    pub scope: RatingScope,
    pub period_end: String,
    pub rating: f64,
    #[serde(default)]
    pub rd: f64,
    #[serde(default)]
    pub volatility: f64,
    #[serde(default)]
    pub mu: f64,
    #[serde(default)]
    pub sigma: f64,
    #[serde(default)]
    pub ordinal: f64,
    pub period_games: i32,
    pub wins: i32,
    pub losses: i32,
    pub draws: i32,
    #[serde(default)]
    pub contest_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RatingLeaderboardEntryDto {
    pub player_id: String,
    pub handle: Option<String>,
    pub rating: f64,
    #[serde(default)]
    pub rd: f64,
    #[serde(default)]
    pub mu: f64,
    #[serde(default)]
    pub sigma: f64,
    #[serde(default)]
    pub ordinal: f64,
    #[serde(default)]
    pub percentile: Option<f64>,
    pub games_played: i32,
    pub last_active: Option<String>,
    pub contest_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RatingPredictPlayerDto {
    pub player_id: String,
    pub win_probability: f64,
    pub mu: f64,
    pub sigma: f64,
    pub rating: f64,
    pub low_confidence: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RatingPredictDto {
    pub game_id: String,
    pub draw_probability: f64,
    pub players: Vec<RatingPredictPlayerDto>,
}
