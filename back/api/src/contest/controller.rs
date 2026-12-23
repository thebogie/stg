use crate::contest::repository::{ContestRepository, ContestRepositoryImpl};
use crate::player::repository::PlayerRepository;
use crate::ratings::usecase::RatingsUsecase;
use crate::surreal_helpers::{canonical_id_from_http_path_param, record_id_to_key};
use actix_web::HttpMessage;
use actix_web::{delete, get, post, put, web, HttpRequest, HttpResponse, Responder};
use chrono::{NaiveDate, NaiveTime, TimeZone, Utc};
use serde::Deserialize;
use serde_json::json;
use shared::dto::contest::ContestDto;
use shared::models::contest_moderation::moderation_status;
use validator::Validate;

/// True if `email` is listed in `ADMIN_EMAILS` (comma-separated, case-insensitive).
fn admin_email_from_env(email: &str) -> bool {
    let list = match std::env::var("ADMIN_EMAILS") {
        Ok(s) if !s.trim().is_empty() => s,
        _ => return false,
    };
    let email_lower = email.trim().to_lowercase();
    list.split(',')
        .any(|e| e.trim().to_lowercase() == email_lower)
}

/// Approved (or legacy empty / missing field) contests are visible to everyone with auth.
/// Pending/rejected are visible to creator or admin only.
fn contest_is_visible_to_viewer(
    dto: &ContestDto,
    viewer_player_id: &str,
    viewer_is_admin: bool,
) -> bool {
    let status = dto.moderation_status.as_str();
    if status.is_empty() || status == moderation_status::APPROVED {
        return true;
    }
    if viewer_is_admin {
        return true;
    }
    let creator_key = record_id_to_key(&dto.creator_id, "player");
    let viewer_key = record_id_to_key(viewer_player_id, "player");
    !creator_key.is_empty() && creator_key == viewer_key
}

/// HTML `type="date"` sends `YYYY-MM-DD`. Comparing stored RFC3339 `start`/`stop` to that bare date
/// uses string ordering: `2023-12-31T15:00:00Z` is *greater* than `2023-12-31`, so `start <= $start_to`
/// excludes the entire end calendar day. Expand to [start, end] of day UTC in ISO form.
fn normalize_contest_search_date_param(s: Option<String>, is_upper_bound: bool) -> Option<String> {
    let s = s.filter(|x| !x.trim().is_empty())?;
    let t = s.trim();
    if t.len() != 10 || t.contains('T') {
        return Some(t.to_string());
    }
    let d = NaiveDate::parse_from_str(t, "%Y-%m-%d").ok()?;
    let naive = if is_upper_bound {
        let upper = NaiveTime::from_hms_micro_opt(23, 59, 59, 999_999)
            .or_else(|| NaiveTime::from_hms_opt(23, 59, 59))?;
        d.and_time(upper)
    } else {
        d.and_hms_opt(0, 0, 0)?
    };
    let utc = Utc.from_utc_datetime(&naive);
    Some(utc.to_rfc3339())
}

#[post("")]
pub async fn create_contest_handler(
    contest: web::Json<ContestDto>,
    req: HttpRequest,
    repo: web::Data<ContestRepositoryImpl>,
) -> impl Responder {
    // Validate input without logging sensitive payload data
    if let Err(e) = contest.validate() {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "validation_failed",
            "details": e.to_string(),
        }));
    }

    // Extract creator information from authenticated user (clone email before await — extensions use RefCell).
    let email_opt = req.extensions().get::<String>().cloned();
    let creator_id = match email_opt {
        Some(email) => {
            // Look up the player by email to get the actual player ID
            match repo
                .player_usecase
                .repo
                .find_by_email_for_auth(email.as_str())
                .await
            {
                Some(player) => player.id,
                None => {
                    log::error!("Authenticated user {} not found in player database", &email);
                    return HttpResponse::Unauthorized().json(serde_json::json!({
                        "error": "user_not_found",
                        "details": "Authenticated user not found in player database"
                    }));
                }
            }
        }
        None => {
            log::error!("No authenticated user found for contest creation");
            return HttpResponse::Unauthorized().json(serde_json::json!({
                "error": "not_authenticated",
                "details": "Authentication required to create contests"
            }));
        }
    };

    log::info!("Contest creation requested by player: {}", creator_id);
    match repo.create_contest(contest.into_inner(), creator_id).await {
        Ok(created) => {
            log::info!("Contest created successfully");
            HttpResponse::Ok().json(created)
        }
        Err(e) => {
            log::error!("Contest creation failed: {}", e);
            HttpResponse::InternalServerError().json(serde_json::json!({
                "error": e,
            }))
        }
    }
}

#[put("/{contest_id}")]
pub async fn update_contest_handler(
    path: web::Path<String>,
    contest: web::Json<ContestDto>,
    req: HttpRequest,
    repo: web::Data<ContestRepositoryImpl>,
    db: web::Data<crate::db::Db>,
) -> impl Responder {
    if let Err(e) = contest.validate() {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "validation_failed",
            "details": e.to_string(),
        }));
    }
    let param = path.into_inner();
    let contest_id = if param.contains('/') {
        param
    } else {
        format!("contest/{}", param)
    };
    let mut dto = contest.into_inner();
    dto.id = contest_id.clone();

    let existing = match repo
        .find_details_by_id_using(&contest_id, db.get_ref())
        .await
    {
        Some(c) => c,
        None => {
            return HttpResponse::NotFound().json(serde_json::json!({
                "error": "Contest not found",
            }));
        }
    };

    let email = match req.extensions().get::<String>().cloned() {
        Some(email) => email,
        None => {
            return HttpResponse::Unauthorized().json(serde_json::json!({
                "error": "not_authenticated",
            }));
        }
    };
    let player = match repo
        .player_usecase
        .repo
        .find_by_email_for_auth(email.as_str())
        .await
    {
        Some(player) => player,
        None => {
            return HttpResponse::Unauthorized().json(serde_json::json!({
                "error": "user_not_found",
            }));
        }
    };
    let caller_is_admin = player.is_admin || admin_email_from_env(&email);
    let creator_key = record_id_to_key(&existing.creator_id, "player");
    let caller_key = record_id_to_key(&player.id, "player");
    if creator_key != caller_key && !caller_is_admin {
        return HttpResponse::Forbidden().json(serde_json::json!({
            "error": "forbidden",
            "details": "Only the contest creator or an admin can update this contest",
        }));
    }

    let was_approved = contest_counts_for_ratings(&existing.moderation_status);
    let ratings = req
        .app_data::<web::Data<RatingsUsecase>>()
        .cloned();
    let previous_scope = if was_approved {
        if let Some(r) = ratings.as_ref() {
            r.resolve_contest_scope(&contest_id).await.ok().flatten()
        } else {
            None
        }
    } else {
        None
    };

    match repo.update_contest(dto).await {
        Ok(updated) => {
            if was_approved {
                if let Some(r) = ratings {
                    if let Err(e) = r
                        .on_approved_contest_edited(&contest_id, previous_scope)
                        .await
                    {
                        log::error!("Ratings rebuild after contest edit failed: {}", e);
                    }
                }
            }
            HttpResponse::Ok().json(updated)
        }
        Err(e) => {
            log::error!("Contest update failed: {}", e);
            HttpResponse::InternalServerError().json(serde_json::json!({ "error": e }))
        }
    }
}

#[get("/{contest_id}")]
pub async fn get_contest_handler(
    path: web::Path<String>,
    repo: web::Data<ContestRepositoryImpl>,
    db: web::Data<crate::db::Db>,
    req: HttpRequest,
) -> impl Responder {
    let contest_param = path.into_inner();

    // Normalize contest_id to full ID if it's just a key
    let contest_id = if contest_param.contains('/') {
        contest_param
    } else {
        format!("contest/{}", contest_param)
    };

    log::info!("Fetching contest details for ID: {}", contest_id);

    let Some(contest_details) = repo
        .find_details_by_id_using(&contest_id, db.get_ref())
        .await
    else {
        log::warn!("Contest not found");
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "Contest not found"
        }));
    };

    let Some(email) = req.extensions().get::<String>().cloned() else {
        log::warn!("get_contest: missing session email extension");
        return HttpResponse::Unauthorized().json(serde_json::json!({
            "error": "Authentication required"
        }));
    };

    let Some(player) = repo
        .player_usecase
        .repo
        .find_by_email_for_auth(email.as_str())
        .await
    else {
        return HttpResponse::Unauthorized().json(serde_json::json!({
            "error": "user_not_found"
        }));
    };

    let viewer_is_admin = player.is_admin || admin_email_from_env(&email);
    if !contest_is_visible_to_viewer(&contest_details, &player.id, viewer_is_admin) {
        log::debug!(
            "Contest {} hidden from non-creator non-admin (status={})",
            contest_id,
            contest_details.moderation_status
        );
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "Contest not found"
        }));
    }

    log::info!("Contest details found");
    HttpResponse::Ok().json(contest_details)
}

#[get("/player/{player_id}/game/{game_id}")]
pub async fn get_player_game_contests_handler(
    path: web::Path<(String, String)>,
    repo: web::Data<ContestRepositoryImpl>,
) -> impl Responder {
    let (player_param, game_id) = path.into_inner();

    // Normalize to full record id (table/key) for internal use; API accepts key or table/key
    let player_id = if player_param.contains('/') {
        player_param
    } else {
        format!("player/{}", player_param)
    };

    let game_id = if game_id.contains('/') {
        game_id
    } else {
        format!("game/{}", game_id)
    };

    log::info!(
        "Fetching contests for player {} and game {}",
        player_id,
        game_id
    );

    match repo
        .find_contests_by_player_and_game(&player_id, &game_id)
        .await
    {
        Ok(contests) => {
            log::info!(
                "Found {} contests for player {} and game {}",
                contests.len(),
                player_id,
                game_id
            );
            HttpResponse::Ok().json(contests)
        }
        Err(e) => {
            log::error!(
                "Failed to fetch contests for player {} and game {}: {}",
                player_id,
                game_id,
                e
            );
            HttpResponse::InternalServerError().json(json!({
                "error": "Failed to fetch contests"
            }))
        }
    }
}

#[derive(Deserialize)]
pub struct ContestSearchQuery {
    pub q: Option<String>,
    pub start_from: Option<String>,
    pub start_to: Option<String>,
    pub stop_from: Option<String>,
    pub stop_to: Option<String>,
    pub venue_id: Option<String>,
    pub game_ids: Option<String>, // csv
    pub sort_by: Option<String>,  // start|stop|created_at
    pub sort_dir: Option<String>, // asc|desc
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub scope: Option<String>,     // mine|my_venues|my_games|all
    pub player_id: Option<String>, // fallback if auth not plumbed
}

pub async fn search_contests_handler_impl(
    query: web::Query<ContestSearchQuery>,
    repo: web::Data<ContestRepositoryImpl>,
    player_repo: web::Data<crate::player::repository::PlayerRepositoryImpl>,
    db: web::Data<crate::db::Db>,
    req: actix_web::HttpRequest,
) -> impl Responder {
    let q = query.q.clone().unwrap_or_default();
    let sort_by = query.sort_by.clone().unwrap_or_else(|| "start".into());
    let sort_dir = query.sort_dir.clone().unwrap_or_else(|| "desc".into());
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(20).min(100);
    // Default to "all" so contest list shows all contests when scope param is missing (e.g. first load).
    let requested_scope = query.scope.clone().unwrap_or_else(|| "all".into());

    log::info!(
        "contest search: scope={} page={} page_size={} q={:?} venue_id={:?} game_ids_len={}",
        requested_scope,
        page,
        page_size,
        if q.is_empty() {
            None::<&str>
        } else {
            Some(q.as_str())
        },
        query.venue_id.as_deref(),
        query
            .game_ids
            .as_ref()
            .map(|s| s.split(',').count())
            .unwrap_or(0)
    );

    // If query.player_id is provided, use it for filtering (searching for a specific player's contests)
    // Otherwise, use authenticated user's player_id for scope filtering
    let (filter_player_id, scope_player_id, effective_scope, player_not_found) =
        if let Some(query_player_id) = &query.player_id {
            // User is searching for a specific player's contests
            // Check if the provided value is an email (contains '@') or a player ID
            let (normalized_id, not_found) = if query_player_id.contains('@') {
                // It's an email - look up the player by email to get the actual player ID
                match player_repo.find_by_email(query_player_id).await {
                    Some(player) => {
                        log::info!("Found player by email '{}': {}", query_player_id, player.id);
                        (player.id, false)
                    }
                    None => {
                        log::warn!("Player not found for email: {}", query_player_id);
                        // Return a special marker to indicate player not found (will return empty results)
                        (String::new(), true)
                    }
                }
            } else if query_player_id.contains('/') {
                // Already in record id format (player/xxx)
                (query_player_id.clone(), false)
            } else {
                // Assume it's a player ID without the prefix
                (format!("player/{}", query_player_id), false)
            };

            // If we couldn't find the player, return None to signal empty results
            let filter_id = if not_found || normalized_id.is_empty() {
                None
            } else {
                Some(normalized_id)
            };

            // When filtering by a specific player, always use "all" scope
            (filter_id, String::new(), "all".to_string(), not_found)
        } else {
            // No specific player filter, use authenticated user's player_id for scope
            let auth_email = req.extensions().get::<String>().cloned();
            let auth_player_id = match auth_email {
                Some(email) => match player_repo.find_by_email(&email).await {
                    Some(player) => player.id,
                    None => {
                        log::warn!("Player not found for email: {}", &email);
                        String::new()
                    }
                },
                None => String::new(),
            };
            // If there's no player context, force scope to 'all' to avoid 400s and allow browsing
            let effective_scope = if auth_player_id.is_empty() {
                "all".to_string()
            } else {
                requested_scope
            };
            (None, auth_player_id, effective_scope, false)
        };

    // If player was not found, return empty results immediately
    if player_not_found {
        log::info!("Player not found, returning empty contest results");
        return HttpResponse::Ok().json(json!({
            "items": [],
            "total": 0,
            "page": page,
            "page_size": page_size
        }));
    }

    let venue_id = query.venue_id.clone();
    let game_ids: Vec<String> = query
        .game_ids
        .as_ref()
        .map(|s| {
            s.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let start_from = normalize_contest_search_date_param(query.start_from.clone(), false);
    let start_to = normalize_contest_search_date_param(query.start_to.clone(), true);
    let stop_from = normalize_contest_search_date_param(query.stop_from.clone(), false);
    let stop_to = normalize_contest_search_date_param(query.stop_to.clone(), true);

    match repo
        .search_contests(
            &q,
            start_from.as_deref(),
            start_to.as_deref(),
            stop_from.as_deref(),
            stop_to.as_deref(),
            venue_id.as_deref(),
            &game_ids,
            &sort_by,
            &sort_dir,
            page,
            page_size,
            &effective_scope,
            &scope_player_id,
            filter_player_id.as_deref(),
            Some(db.get_ref()),
        )
        .await
    {
        Ok(result) => HttpResponse::Ok().json(result),
        Err(e) => {
            log::error!("search_contests failed: {}. Returning empty result set.", e);
            HttpResponse::Ok().json(json!({
                "items": [],
                "total": 0,
                "page": page,
                "page_size": page_size
            }))
        }
    }
}

#[get("/search")]
pub async fn search_contests_handler(
    query: web::Query<ContestSearchQuery>,
    repo: web::Data<ContestRepositoryImpl>,
    player_repo: web::Data<crate::player::repository::PlayerRepositoryImpl>,
    db: web::Data<crate::db::Db>,
    req: actix_web::HttpRequest,
) -> impl Responder {
    search_contests_handler_impl(query, repo, player_repo, db, req).await
}

#[cfg(test)]
mod contest_search_date_tests {
    use super::normalize_contest_search_date_param;

    #[test]
    fn calendar_start_to_expands_to_end_of_utc_day() {
        let out =
            normalize_contest_search_date_param(Some("2023-06-15".to_string()), true).unwrap();
        assert!(out.contains("2023-06-15T23:59:59"), "got {}", out);
    }

    #[test]
    fn calendar_start_from_expands_to_start_of_utc_day() {
        let out =
            normalize_contest_search_date_param(Some("2023-06-15".to_string()), false).unwrap();
        assert!(out.contains("2023-06-15T00:00:00"), "got {}", out);
    }

    #[test]
    fn full_iso_datetime_passes_through_unchanged() {
        let s = "2023-06-15T12:00:00Z".to_string();
        let out = normalize_contest_search_date_param(Some(s.clone()), true).unwrap();
        assert_eq!(out, s);
    }
}

/// JSON body for `POST .../reject` (reason is optional).
#[derive(Debug, Deserialize)]
pub struct RejectContestBody {
    #[serde(default)]
    pub reason: Option<String>,
}

/// Lists contests with `moderation_status = pending` (newest first).
/// Requires an authenticated admin session (see `AdminAuthMiddleware` on the route).
#[get("/moderation/pending")]
pub async fn list_pending_contests_handler(
    repo: web::Data<ContestRepositoryImpl>,
    db: web::Data<crate::db::Db>,
) -> impl Responder {
    match repo.list_pending_contests(db.get_ref()).await {
        Ok(rows) => HttpResponse::Ok().json(rows),
        Err(e) => {
            log::error!("list_pending_contests: {}", e);
            HttpResponse::InternalServerError().json(json!({ "error": e }))
        }
    }
}

/// Approves a contest for public listing.
/// Requires an authenticated admin session (see `AdminAuthMiddleware` on the route).
#[post("/{contest_id}/approve")]
pub async fn approve_contest_handler(
    path: web::Path<String>,
    repo: web::Data<ContestRepositoryImpl>,
    db: web::Data<crate::db::Db>,
    ratings: Option<web::Data<RatingsUsecase>>,
    req: HttpRequest,
) -> impl Responder {
    let param = path.into_inner();
    let id = canonical_id_from_http_path_param("contest", &param);
    if id.is_empty() {
        return HttpResponse::BadRequest().json(json!({ "error": "Invalid contest id" }));
    }
    if repo
        .find_details_by_id_using(&id, db.get_ref())
        .await
        .is_none()
    {
        return HttpResponse::NotFound().json(json!({ "error": "Contest not found" }));
    }
    let Some(email) = req.extensions().get::<String>().cloned() else {
        return HttpResponse::Unauthorized().json(json!({ "error": "Authentication required" }));
    };
    let Some(player) = repo
        .player_usecase
        .repo
        .find_by_email_for_auth(email.as_str())
        .await
    else {
        return HttpResponse::Unauthorized().json(json!({ "error": "user_not_found" }));
    };
    match repo
        .set_contest_moderation(
            db.get_ref(),
            &id,
            moderation_status::APPROVED,
            &player.id,
            None,
        )
        .await
    {
        Ok(()) => {
            if let Some(r) = ratings {
                if let Err(e) = r.on_contest_approved(&id).await {
                    log::error!("Ratings update after approve failed: {}", e);
                }
            }
            HttpResponse::NoContent().finish()
        }
        Err(e) => {
            log::error!("approve_contest: {}", e);
            HttpResponse::InternalServerError().json(json!({ "error": e }))
        }
    }
}

/// Rejects a contest (not shown in public search). Optional `reason` is stored on the record.
/// Requires an authenticated admin session (see `AdminAuthMiddleware` on the route).
#[post("/{contest_id}/reject")]
pub async fn reject_contest_handler(
    path: web::Path<String>,
    body: web::Json<RejectContestBody>,
    repo: web::Data<ContestRepositoryImpl>,
    db: web::Data<crate::db::Db>,
    ratings: Option<web::Data<RatingsUsecase>>,
    req: HttpRequest,
) -> impl Responder {
    let param = path.into_inner();
    let id = canonical_id_from_http_path_param("contest", &param);
    if id.is_empty() {
        return HttpResponse::BadRequest().json(json!({ "error": "Invalid contest id" }));
    }
    if repo
        .find_details_by_id_using(&id, db.get_ref())
        .await
        .is_none()
    {
        return HttpResponse::NotFound().json(json!({ "error": "Contest not found" }));
    }
    let Some(email) = req.extensions().get::<String>().cloned() else {
        return HttpResponse::Unauthorized().json(json!({ "error": "Authentication required" }));
    };
    let Some(player) = repo
        .player_usecase
        .repo
        .find_by_email_for_auth(email.as_str())
        .await
    else {
        return HttpResponse::Unauthorized().json(json!({ "error": "user_not_found" }));
    };
    let note = body.reason.as_deref().filter(|s| !s.trim().is_empty());
    match repo
        .set_contest_moderation(
            db.get_ref(),
            &id,
            moderation_status::REJECTED,
            &player.id,
            note,
        )
        .await
    {
        Ok(()) => {
            if let Some(r) = ratings {
                if let Err(e) = r.on_contest_removed_from_ratings(&id).await {
                    log::error!("Ratings rebuild after reject failed: {}", e);
                }
            }
            HttpResponse::NoContent().finish()
        }
        Err(e) => {
            log::error!("reject_contest: {}", e);
            HttpResponse::InternalServerError().json(json!({ "error": e }))
        }
    }
}

/// Deletes a contest and its graph edges (`played_at`, `played_with`, `resulted_in`).
/// Requires an authenticated admin session (see `AdminAuthMiddleware` on the route).
#[delete("/{id}")]
pub async fn delete_contest_handler(
    path: web::Path<String>,
    repo: web::Data<ContestRepositoryImpl>,
    ratings: Option<web::Data<RatingsUsecase>>,
) -> impl Responder {
    let param = path.into_inner();
    let id = canonical_id_from_http_path_param("contest", &param);
    if id.is_empty() {
        return HttpResponse::BadRequest().json(json!({
            "error": "Invalid contest id",
        }));
    }
    let previous_scope = if let Some(r) = ratings.as_ref() {
        r.resolve_contest_scope(&id).await.ok().flatten()
    } else {
        None
    };
    match repo.delete(&id).await {
        Ok(()) => {
            if let Some(r) = ratings {
                if let Some(scope) = previous_scope {
                    if let Err(e) = r.rebuild_game(&scope).await {
                        log::error!("Ratings rebuild after contest delete failed: {}", e);
                    }
                } else if let Err(e) = r.on_contest_removed_from_ratings(&id).await {
                    log::error!("Ratings rebuild after contest delete failed: {}", e);
                }
            }
            HttpResponse::NoContent().finish()
        }
        Err(e) => {
            if e.contains("not found") {
                HttpResponse::NotFound().json(json!({ "error": e }))
            } else {
                HttpResponse::InternalServerError().json(json!({ "error": e }))
            }
        }
    }
}

fn contest_counts_for_ratings(status: &str) -> bool {
    status.is_empty() || status == moderation_status::APPROVED
}
