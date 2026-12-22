use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use validator::Validate;

/// Compact contest row for admin search and management lists.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdminContestSummary {
    #[serde(rename = "_id")]
    pub id: String,
    pub name: String,
    pub start: DateTime<FixedOffset>,
    pub stop: DateTime<FixedOffset>,
    pub duration_minutes: i32,
    #[serde(default)]
    pub venue_id: String,
    #[serde(default)]
    pub venue_name: String,
    #[serde(default)]
    pub moderation_status: String,
}

/// Admin request to adjust contest schedule, play time, name, or venue.
/// Omitted fields keep the current stored values.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, Default)]
pub struct AdminUpdateContestRequest {
    #[validate(length(min = 1, max = 200))]
    pub name: Option<String>,
    pub start: Option<DateTime<FixedOffset>>,
    pub stop: Option<DateTime<FixedOffset>>,
    pub duration_minutes: Option<i32>,
    pub venue_id: Option<String>,
}
