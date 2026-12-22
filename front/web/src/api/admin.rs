use crate::api::api_url;
use crate::api::contests::contest_key_from_any;
use crate::api::utils::{authenticated_get, authenticated_post, authenticated_put};
use serde::Deserialize;
use shared::dto::admin::{AdminContestSummary, AdminUpdateContestRequest};
use shared::dto::contest::ContestDto;
use shared::dto::venue::VenueDto;
use shared::ErrorResponse;

#[derive(Debug, Deserialize)]
struct AdminContestSearchResponse {
    contests: Vec<AdminContestSummary>,
}

#[derive(Debug, Deserialize)]
struct AdminVenueSearchResponse {
    venues: Vec<VenueDto>,
}

fn venue_key_from_any(id: &str) -> String {
    id.trim()
        .trim_start_matches("venue/")
        .trim_start_matches("venue:")
        .to_string()
}

async fn error_from_response(response: gloo_net::http::Response) -> String {
    response
        .json::<ErrorResponse>()
        .await
        .map(|e| e.error)
        .unwrap_or_else(|_| "Unknown error occurred".to_string())
}

pub async fn search_admin_contests(query: &str) -> Result<Vec<AdminContestSummary>, String> {
    let url = format!(
        "{}?q={}&limit=20",
        api_url("/api/admin/contests/search"),
        js_sys::encode_uri_component(query)
            .as_string()
            .unwrap_or_else(|| query.to_string())
    );
    let response = authenticated_get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to search contests: {}", e))?;
    if !response.ok() {
        return Err(error_from_response(response).await);
    }
    response
        .json::<AdminContestSearchResponse>()
        .await
        .map(|body| body.contests)
        .map_err(|e| format!("Failed to parse contest search: {}", e))
}

pub async fn get_admin_contest(id: &str) -> Result<ContestDto, String> {
    let key = contest_key_from_any(id);
    let response = authenticated_get(&format!("{}/{}", api_url("/api/admin/contests"), key))
        .send()
        .await
        .map_err(|e| format!("Failed to fetch contest: {}", e))?;
    if !response.ok() {
        return Err(error_from_response(response).await);
    }
    response
        .json::<ContestDto>()
        .await
        .map_err(|e| format!("Failed to parse contest: {}", e))
}

pub async fn update_admin_contest(
    id: &str,
    request: &AdminUpdateContestRequest,
) -> Result<ContestDto, String> {
    let key = contest_key_from_any(id);
    let response = authenticated_put(&format!("{}/{}", api_url("/api/admin/contests"), key))
        .json(request)
        .map_err(|e| format!("Failed to serialize contest update: {}", e))?
        .send()
        .await
        .map_err(|e| format!("Failed to update contest: {}", e))?;
    if !response.ok() {
        return Err(error_from_response(response).await);
    }
    response
        .json::<ContestDto>()
        .await
        .map_err(|e| format!("Failed to parse contest update: {}", e))
}

pub async fn search_admin_venues(query: &str) -> Result<Vec<VenueDto>, String> {
    let url = format!(
        "{}?q={}&limit=20",
        api_url("/api/admin/venues/search"),
        js_sys::encode_uri_component(query)
            .as_string()
            .unwrap_or_else(|| query.to_string())
    );
    let response = authenticated_get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to search venues: {}", e))?;
    if !response.ok() {
        return Err(error_from_response(response).await);
    }
    response
        .json::<AdminVenueSearchResponse>()
        .await
        .map(|body| body.venues)
        .map_err(|e| format!("Failed to parse venue search: {}", e))
}

pub async fn create_admin_venue(venue: &VenueDto) -> Result<VenueDto, String> {
    let response = authenticated_post(&api_url("/api/admin/venues"))
        .json(venue)
        .map_err(|e| format!("Failed to serialize venue: {}", e))?
        .send()
        .await
        .map_err(|e| format!("Failed to create venue: {}", e))?;
    if !response.ok() {
        return Err(error_from_response(response).await);
    }
    response
        .json::<VenueDto>()
        .await
        .map_err(|e| format!("Failed to parse created venue: {}", e))
}

pub async fn update_admin_venue(id: &str, venue: &VenueDto) -> Result<VenueDto, String> {
    let key = venue_key_from_any(id);
    let response = authenticated_put(&format!("{}/{}", api_url("/api/admin/venues"), key))
        .json(venue)
        .map_err(|e| format!("Failed to serialize venue update: {}", e))?
        .send()
        .await
        .map_err(|e| format!("Failed to update venue: {}", e))?;
    if !response.ok() {
        return Err(error_from_response(response).await);
    }
    response
        .json::<VenueDto>()
        .await
        .map_err(|e| format!("Failed to parse venue update: {}", e))
}
