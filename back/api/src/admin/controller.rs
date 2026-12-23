use actix_web::{web, HttpMessage, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use shared::dto::admin::AdminUpdateContestRequest;
use shared::dto::player::{
    AdminCreatePlayerRequest, AdminResetPasswordRequest, AdminUpdatePlayerRequest, PlayerDto,
};
use shared::dto::venue::VenueDto;
use shared::models::venue::VenueSource;
use validator::Validate;

use crate::auth::AdminAuthMiddleware;
use crate::contest::repository::ContestRepositoryImpl;
use crate::ratings::usecase::RatingsUsecase;
use crate::player::error::PlayerError;
use crate::player::repository::{PlayerRepository, PlayerRepositoryImpl};
use crate::player::usecase::{PlayerUseCase, PlayerUseCaseImpl};
use crate::sell::playwright_queue;
use crate::surreal_helpers::canonical_id_from_http_path_param;
use crate::venue::repository::{VenueRepository, VenueRepositoryImpl};
use crate::venue::usecase::{VenueUseCase, VenueUseCaseImpl};

fn normalize_player_id(player_id: &str) -> String {
    if player_id.contains('/') {
        player_id.to_string()
    } else {
        format!("player/{}", player_id)
    }
}

fn player_error_response(err: PlayerError) -> HttpResponse {
    match err {
        PlayerError::NotFound => HttpResponse::NotFound().json(json!({ "error": err.to_string() })),
        PlayerError::AlreadyExists | PlayerError::ValidationError(_) => {
            HttpResponse::BadRequest().json(json!({ "error": err.to_string() }))
        }
        PlayerError::AccountDisabled => {
            HttpResponse::Forbidden().json(json!({ "error": err.to_string() }))
        }
        PlayerError::InvalidPassword => {
            HttpResponse::Unauthorized().json(json!({ "error": err.to_string() }))
        }
        PlayerError::DatabaseError(msg) | PlayerError::SessionError(msg) => {
            HttpResponse::InternalServerError().json(json!({ "error": msg }))
        }
    }
}

#[derive(Deserialize)]
struct SetAdminBody {
    is_admin: bool,
}

async fn search_users_handler(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    let q = query.get("q").map(String::as_str).unwrap_or("");
    let limit = query
        .get("limit")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20);
    let players = repo.search_players(q, limit, true).await;
    let out: Vec<shared::dto::player::PlayerDto> =
        players.iter().map(shared::dto::player::PlayerDto::from).collect();
    HttpResponse::Ok().json(json!({ "users": out }))
}

async fn create_user_handler(
    body: web::Json<AdminCreatePlayerRequest>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    if let Err(e) = body.validate() {
        return HttpResponse::BadRequest().json(json!({ "error": e.to_string() }));
    }
    let usecase = PlayerUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.admin_create_player(body.into_inner()).await {
        Ok(player) => {
            log::info!("Admin created player {}", player.id);
            HttpResponse::Created().json(PlayerDto::from(&player))
        }
        Err(e) => player_error_response(e),
    }
}

async fn delete_user_handler(
    path: web::Path<String>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    let player_id = normalize_player_id(&path.into_inner());
    let usecase = PlayerUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.admin_delete_player(&player_id).await {
        Ok(()) => {
            log::info!("Admin deleted player {}", player_id);
            HttpResponse::Ok().json(json!({ "ok": true, "message": "Player deleted" }))
        }
        Err(e) => player_error_response(e),
    }
}

async fn deactivate_user_handler(
    path: web::Path<String>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    let player_id = normalize_player_id(&path.into_inner());
    let usecase = PlayerUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.admin_set_active(&player_id, false).await {
        Ok(player) => {
            log::info!("Admin deactivated player {}", player_id);
            HttpResponse::Ok().json(PlayerDto::from(&player))
        }
        Err(e) => player_error_response(e),
    }
}

async fn reactivate_user_handler(
    path: web::Path<String>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    let player_id = normalize_player_id(&path.into_inner());
    let usecase = PlayerUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.admin_set_active(&player_id, true).await {
        Ok(player) => {
            log::info!("Admin reactivated player {}", player_id);
            HttpResponse::Ok().json(PlayerDto::from(&player))
        }
        Err(e) => player_error_response(e),
    }
}

async fn get_user_handler(
    path: web::Path<String>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    let player_id = normalize_player_id(&path.into_inner());
    match repo.find_by_id(&player_id).await {
        Some(player) => HttpResponse::Ok().json(PlayerDto::from(&player)),
        None => HttpResponse::NotFound().json(json!({ "error": "Player not found" })),
    }
}

async fn update_user_handler(
    path: web::Path<String>,
    body: web::Json<AdminUpdatePlayerRequest>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    if let Err(e) = body.validate() {
        return HttpResponse::BadRequest().json(json!({ "error": e.to_string() }));
    }
    let player_id = normalize_player_id(&path.into_inner());
    let usecase = PlayerUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase
        .admin_update_player(&player_id, body.into_inner())
        .await
    {
        Ok(player) => {
            log::info!("Admin updated player {}", player_id);
            HttpResponse::Ok().json(PlayerDto::from(&player))
        }
        Err(e) => player_error_response(e),
    }
}

async fn reset_password_handler(
    path: web::Path<String>,
    body: web::Json<AdminResetPasswordRequest>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    if let Err(e) = body.validate() {
        return HttpResponse::BadRequest().json(json!({ "error": e.to_string() }));
    }
    let player_id = normalize_player_id(&path.into_inner());
    let usecase = PlayerUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let request = body.into_inner();
    match usecase
        .admin_reset_password(&player_id, &request.new_password)
        .await
    {
        Ok(player) => {
            log::info!("Admin reset password for player {}", player_id);
            HttpResponse::Ok().json(json!({
                "message": "Password reset successfully",
                "player": PlayerDto::from(&player),
            }))
        }
        Err(e) => player_error_response(e),
    }
}

async fn set_admin_handler(
    path: web::Path<String>,
    body: web::Json<SetAdminBody>,
    repo: web::Data<PlayerRepositoryImpl>,
) -> HttpResponse {
    let player_id = normalize_player_id(&path.into_inner());
    match repo.set_admin_status(&player_id, body.is_admin).await {
        Ok(player) => HttpResponse::Ok().json(shared::dto::player::PlayerDto::from(&player)),
        Err(e) => HttpResponse::BadRequest().json(json!({ "error": e })),
    }
}

fn normalize_contest_id(contest_id: &str) -> String {
    canonical_id_from_http_path_param("contest", contest_id)
}

fn normalize_venue_id(venue_id: &str) -> String {
    canonical_id_from_http_path_param("venue", venue_id)
}

async fn search_contests_handler(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<ContestRepositoryImpl>,
    db: web::Data<crate::db::Db>,
) -> HttpResponse {
    let q = query.get("q").map(String::as_str).unwrap_or("");
    let limit = query
        .get("limit")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20);
    match repo.admin_search_contests(db.get_ref(), q, limit).await {
        Ok(contests) => HttpResponse::Ok().json(json!({ "contests": contests })),
        Err(e) => HttpResponse::InternalServerError().json(json!({ "error": e })),
    }
}

async fn get_contest_handler(
    path: web::Path<String>,
    repo: web::Data<ContestRepositoryImpl>,
) -> HttpResponse {
    let contest_id = normalize_contest_id(&path.into_inner());
    match repo.find_details_by_id(&contest_id).await {
        Some(contest) => HttpResponse::Ok().json(contest),
        None => HttpResponse::NotFound().json(json!({ "error": "Contest not found" })),
    }
}

async fn update_contest_handler(
    path: web::Path<String>,
    body: web::Json<AdminUpdateContestRequest>,
    repo: web::Data<ContestRepositoryImpl>,
    ratings: Option<web::Data<RatingsUsecase>>,
) -> HttpResponse {
    if let Err(e) = body.validate() {
        return HttpResponse::BadRequest().json(json!({ "error": e.to_string() }));
    }
    let contest_id = normalize_contest_id(&path.into_inner());
    let start_changed = body.start.is_some();
    match repo
        .admin_update_contest_info(&contest_id, body.into_inner())
        .await
    {
        Ok(contest) => {
            log::info!("Admin updated contest {}", contest_id);
            let approved = contest.moderation_status.is_empty()
                || contest.moderation_status == "approved";
            if start_changed && approved {
                if let Some(r) = ratings {
                    if let Err(e) = r.on_approved_contest_edited(&contest_id, None).await {
                        log::error!("Ratings rebuild after admin contest edit failed: {}", e);
                    }
                }
            }
            HttpResponse::Ok().json(contest)
        }
        Err(e) if e.contains("not found") => {
            HttpResponse::NotFound().json(json!({ "error": e }))
        }
        Err(e) if e.starts_with("validation_failed") => {
            HttpResponse::BadRequest().json(json!({ "error": e }))
        }
        Err(e) => HttpResponse::InternalServerError().json(json!({ "error": e })),
    }
}

async fn search_venues_handler(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<VenueRepositoryImpl>,
) -> HttpResponse {
    let q = query.get("q").map(String::as_str).unwrap_or("").trim();
    let limit = query
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(20)
        .clamp(1, 100);
    let venues = if q.is_empty() {
        repo.find_all().await
    } else {
        repo.search(q)
            .await
            .into_iter()
            .filter(|v| v.source == VenueSource::Database && !v.id.is_empty())
            .collect()
    };
    let out: Vec<VenueDto> = venues
        .into_iter()
        .take(limit)
        .map(|v| VenueDto::from(&v))
        .collect();
    HttpResponse::Ok().json(json!({ "venues": out }))
}

async fn get_venue_handler(
    path: web::Path<String>,
    repo: web::Data<VenueRepositoryImpl>,
) -> HttpResponse {
    let venue_id = normalize_venue_id(&path.into_inner());
    match repo.find_by_id(&venue_id).await {
        Some(venue) => HttpResponse::Ok().json(VenueDto::from(&venue)),
        None => HttpResponse::NotFound().json(json!({ "error": "Venue not found" })),
    }
}

async fn create_venue_handler(
    body: web::Json<VenueDto>,
    repo: web::Data<VenueRepositoryImpl>,
) -> HttpResponse {
    let mut dto = body.into_inner();
    dto.id.clear();
    dto.source = VenueSource::Database;
    if dto.place_id.trim().is_empty() {
        dto.place_id = format!("manual_{}", uuid::Uuid::new_v4());
    }
    if dto.timezone.trim().is_empty() {
        dto.timezone = "UTC".to_string();
    }
    if let Err(e) = dto.validate() {
        return HttpResponse::BadRequest().json(json!({
            "error": "validation_failed",
            "details": e.to_string(),
        }));
    }
    let usecase = VenueUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.create_venue(dto).await {
        Ok(venue) => {
            log::info!("Admin created venue {}", venue.id);
            HttpResponse::Created().json(VenueDto::from(&venue))
        }
        Err(e) => HttpResponse::BadRequest().json(json!({ "error": e })),
    }
}

async fn update_venue_handler(
    path: web::Path<String>,
    body: web::Json<VenueDto>,
    repo: web::Data<VenueRepositoryImpl>,
) -> HttpResponse {
    if let Err(e) = body.validate() {
        return HttpResponse::BadRequest().json(json!({
            "error": "validation_failed",
            "details": e.to_string(),
        }));
    }
    let venue_id = normalize_venue_id(&path.into_inner());
    let usecase = VenueUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.update_venue(&venue_id, body.into_inner()).await {
        Ok(venue) => {
            log::info!("Admin updated venue {}", venue_id);
            HttpResponse::Ok().json(VenueDto::from(&venue))
        }
        Err(e) if e.contains("not found") => {
            HttpResponse::NotFound().json(json!({ "error": e }))
        }
        Err(e) => HttpResponse::BadRequest().json(json!({ "error": e })),
    }
}

async fn enqueue_smoke_handler(
    redis: web::Data<redis::Client>,
    req: actix_web::HttpRequest,
) -> HttpResponse {
    let player_id = req
        .extensions()
        .get::<String>()
        .cloned()
        .unwrap_or_else(|| "admin".to_string());
    let base_url = std::env::var("STG_BASE_URL")
        .or_else(|_| std::env::var("PUBLIC_BASE_URL"))
        .unwrap_or_else(|_| "http://localhost:8080".to_string());
    match playwright_queue::enqueue_smoke_job(redis.get_ref(), &player_id, &base_url).await {
        Ok(job_id) => HttpResponse::Ok().json(json!({ "ok": true, "job_id": job_id })),
        Err(e) => HttpResponse::InternalServerError().json(json!({ "error": e })),
    }
}

/// Configure admin-only utility routes.
/// Pass prefix "/api" for /api/admin, "" for /admin (Trunk proxy).
pub fn configure_routes(
    cfg: &mut web::ServiceConfig,
    redis_client: std::sync::Arc<redis::Client>,
    prefix: &str,
    player_repo: std::sync::Arc<PlayerRepositoryImpl>,
    contest_repo: web::Data<ContestRepositoryImpl>,
    venue_repo: web::Data<VenueRepositoryImpl>,
    db: web::Data<crate::db::Db>,
) {
    let scope_path = if prefix.is_empty() {
        "/admin".to_string()
    } else {
        format!("{}/admin", prefix)
    };

    let repo_data = web::Data::from(player_repo.clone());
    let redis_data = web::Data::new((*redis_client).clone());

    cfg.service(
        web::scope(&scope_path)
            .app_data(repo_data)
            .app_data(redis_data)
            .app_data(contest_repo)
            .app_data(venue_repo)
            .app_data(db)
            .wrap(AdminAuthMiddleware {
                redis: redis_client.clone(),
                player_repo,
            })
            .route(
                "/cache/analytics/clear",
                web::post().to(|redis: web::Data<redis::Client>| async move {
                    let cache =
                        crate::analytics::cache::RedisAnalyticsCache::new(redis.get_ref().clone());
                    cache.clear().await;
                    HttpResponse::Ok().json(json!({ "ok": true }))
                }),
            )
            .route("/users/search", web::get().to(search_users_handler))
            .route("/users", web::post().to(create_user_handler))
            .route(
                "/users/{player_id:.*}/deactivate",
                web::post().to(deactivate_user_handler),
            )
            .route(
                "/users/{player_id:.*}/reactivate",
                web::post().to(reactivate_user_handler),
            )
            .route(
                "/users/{player_id:.*}/password",
                web::post().to(reset_password_handler),
            )
            .route("/users/{player_id:.*}/admin", web::post().to(set_admin_handler))
            .route("/users/{player_id:.*}", web::get().to(get_user_handler))
            .route("/users/{player_id:.*}", web::put().to(update_user_handler))
            .route("/users/{player_id:.*}", web::delete().to(delete_user_handler))
            .route("/contests/search", web::get().to(search_contests_handler))
            .route("/contests/{contest_id:.*}", web::get().to(get_contest_handler))
            .route("/contests/{contest_id:.*}", web::put().to(update_contest_handler))
            .route("/venues/search", web::get().to(search_venues_handler))
            .route("/venues", web::post().to(create_venue_handler))
            .route("/venues/{venue_id:.*}", web::get().to(get_venue_handler))
            .route("/venues/{venue_id:.*}", web::put().to(update_venue_handler))
            .route("/playwright/smoke", web::post().to(enqueue_smoke_handler)),
    );
}
