use crate::db::Db;
use crate::player::repository::PlayerRepositoryImpl;
use actix_web::{web, HttpMessage, HttpRequest, HttpResponse};
use serde::Deserialize;
use shared::dto::ratings::RatingScope;

use super::scheduler::RatingsScheduler;
use super::usecase::RatingsUsecase;

#[derive(Clone)]
pub struct RatingsController {
    usecase: RatingsUsecase,
    scheduler: web::Data<RatingsScheduler>,
}

impl RatingsController {
    pub fn new(usecase: RatingsUsecase, scheduler: RatingsScheduler) -> Self {
        Self {
            usecase,
            scheduler: web::Data::new(scheduler),
        }
    }

    #[cfg(test)]
    fn normalize_id(collection: &str, key_or_id: &str) -> String {
        if key_or_id.contains('/') {
            key_or_id.to_string()
        } else {
            format!("{}/{}", collection, key_or_id)
        }
    }

    pub fn configure_routes(
        cfg: &mut web::ServiceConfig,
        db: Db,
        scheduler: RatingsScheduler,
        redis: redis::Client,
        prefix: &str,
        player_repo: std::sync::Arc<PlayerRepositoryImpl>,
        usecase: RatingsUsecase,
    ) {
        let _ = db;
        let controller = web::Data::new(RatingsController {
            usecase,
            scheduler: web::Data::new(scheduler),
        });
        let scope_path = if prefix.is_empty() {
            "/ratings".to_string()
        } else {
            format!("{}/ratings", prefix)
        };

        cfg.service(
            web::scope(&scope_path)
                .app_data(controller.clone())
                .route("/recompute", web::post().to(|req: HttpRequest, query: web::Query<RecomputeQuery>, ctrl: web::Data<RatingsController>| async move {
                    ctrl.recompute(req, query.into_inner()).await
                }).wrap(crate::auth::AdminAuthMiddleware { redis: std::sync::Arc::new(redis.clone()), player_repo: player_repo.clone() }))
                .route("/leaderboard", web::get().to(|_req: HttpRequest, query: web::Query<LeaderboardQuery>, ctrl: web::Data<RatingsController>| async move {
                    let scope = parse_scope(query.scope.as_deref());
                    let min_games = query.min_games.unwrap_or(3);
                    let limit = query.limit.unwrap_or(50);
                    match ctrl.usecase.get_leaderboard(scope, min_games, limit).await {
                        Ok(rows) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(rows)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/leaderboard/simple", web::get().to(|_req: HttpRequest, query: web::Query<LeaderboardQuery>, ctrl: web::Data<RatingsController>| async move {
                    let scope = parse_scope(query.scope.as_deref());
                    let min_games = query.min_games.unwrap_or(3);
                    let limit = query.limit.unwrap_or(50);
                    match ctrl.usecase.get_simple_leaderboard(scope, min_games, limit).await {
                        Ok(rows) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(rows)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/leaderboard/enhanced", web::get().to(|_req: HttpRequest, query: web::Query<LeaderboardQuery>, ctrl: web::Data<RatingsController>| async move {
                    let scope = parse_scope(query.scope.as_deref());
                    let min_games = query.min_games.unwrap_or(3);
                    let limit = query.limit.unwrap_or(50);
                    match ctrl.usecase.get_leaderboard_with_contest_data(scope, min_games, limit).await {
                        Ok(rows) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(rows)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/debug/player-ids", web::get().to(|_req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    match ctrl.usecase.debug_player_ids().await {
                        Ok(debug_info) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(debug_info)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/debug/player-period", web::get().to(|_req: HttpRequest, query: web::Query<DebugPlayerPeriodQuery>, ctrl: web::Data<RatingsController>| async move {
                    match ctrl.usecase.debug_player_period_activity(&query.email, &query.period).await {
                        Ok(info) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(info)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/debug/collections", web::get().to(|_req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    match ctrl.usecase.debug_collections().await {
                        Ok(debug_info) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(debug_info)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/debug/resulted-in-vs-players", web::get().to(|_req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    match ctrl.usecase.debug_resulted_in_vs_players().await {
                        Ok(debug_info) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(debug_info)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/current", web::get().to(|req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    // Get current player's email from session
                    let email = match req.extensions().get::<String>() {
                        Some(email) => email.clone(),
                        None => return Ok(HttpResponse::Unauthorized().json(serde_json::json!({"error": "Not authenticated"})))
                    };

                    // Get player ID from email
                    let player_id = match ctrl.usecase.get_player_id_by_email(&email).await {
                        Ok(Some(pid)) => pid,
                        Ok(None) => return Ok(HttpResponse::NotFound().json(serde_json::json!({"error": "Player not found"}))),
                        Err(e) => return Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    };

                    // Get current player's ratings
                    match ctrl.usecase.get_player_ratings(&player_id).await {
                        Ok(rows) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(rows)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }).wrap(crate::auth::AuthMiddleware { redis: std::sync::Arc::new(redis.clone()) }))
                .route("/history", web::get().to(|req: HttpRequest, query: web::Query<HistoryQuery>, ctrl: web::Data<RatingsController>| async move {
                    // Auth: require session to read email
                    let email = match req.extensions().get::<String>() {
                        Some(email) => email.clone(),
                        None => return Ok(HttpResponse::Unauthorized().json(serde_json::json!({"error": "Not authenticated"})))
                    };

                    // Resolve player_id
                    let player_id = match ctrl.usecase.get_player_id_by_email(&email).await {
                        Ok(Some(pid)) => pid,
                        Ok(None) => return Ok(HttpResponse::NotFound().json(serde_json::json!({"error": "Player not found"}))),
                        Err(e) => return Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    };

                    let scope = parse_scope(query.scope.as_deref());
                    let history_player = query
                        .player_id
                        .as_deref()
                        .map(|p| {
                            if p.contains('/') {
                                p.to_string()
                            } else {
                                format!("player/{}", p)
                            }
                        })
                        .unwrap_or(player_id);

                    match ctrl.usecase.get_player_rating_history(&history_player, scope).await {
                        Ok(rows) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(rows)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }).wrap(crate::auth::AuthMiddleware { redis: std::sync::Arc::new(redis.clone()) }))
                .route("/player/{player_id}", web::get().to(|path: web::Path<String>, _req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    fn normalize_id(collection: &str, key_or_id: &str) -> String {
                        if key_or_id.contains('/') { key_or_id.to_string() } else { format!("{}/{}", collection, key_or_id) }
                    }
                    let player_param = path.into_inner();
                    let player_id = normalize_id("player", &player_param);
                    match ctrl.usecase.get_player_ratings(&player_id).await {
                        Ok(rows) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(rows)),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }))
                .route("/scheduler/status", web::get().to(|_req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    let status = ctrl.scheduler.get_status();
                    Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(status))
                }).wrap(crate::auth::AdminAuthMiddleware { redis: std::sync::Arc::new(redis.clone()), player_repo: player_repo.clone() }))
                .route("/scheduler/trigger", web::post().to(|_req: HttpRequest, query: web::Query<TriggerQuery>, ctrl: web::Data<RatingsController>| async move {
                    let period = query.period.clone();
                    let period_resp = period.clone();
                    match ctrl.scheduler.trigger_recalculation(period).await {
                        Ok(()) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(serde_json::json!({"status": "triggered", "period": period_resp}))),
                        Err(e) => Ok(HttpResponse::InternalServerError().json(serde_json::json!({"error": e.to_string()})))
                    }
                }).wrap(crate::auth::AdminAuthMiddleware { redis: std::sync::Arc::new(redis.clone()), player_repo: player_repo.clone() }))
                .route("/recalculate/historical", web::post().to(|_req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    let st = ctrl.usecase.rebuild_status();
                    if st.running {
                        return Ok::<HttpResponse, actix_web::Error>(
                            HttpResponse::Conflict().json(serde_json::json!({"error": "Ratings rebuild already running"}))
                        );
                    }

                    let usecase = ctrl.usecase.clone();
                    tokio::spawn(async move {
                        if let Err(e) = usecase.recalculate_all_historical_ratings().await {
                            log::error!("Historical ratings rebuild failed: {}", e);
                        }
                    });

                    Ok::<HttpResponse, actix_web::Error>(HttpResponse::Accepted().json(serde_json::json!({
                        "status": "started",
                        "message": "Historical ratings rebuild started"
                    })))
                }).wrap(crate::auth::AdminAuthMiddleware { redis: std::sync::Arc::new(redis.clone()), player_repo: player_repo.clone() }))
                .route("/rebuild/status", web::get().to(|_req: HttpRequest, ctrl: web::Data<RatingsController>| async move {
                    Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(ctrl.usecase.rebuild_status_with_last_completed().await))
                }).wrap(crate::auth::AdminAuthMiddleware { redis: std::sync::Arc::new(redis.clone()), player_repo: player_repo.clone() }))
                .route("/predict", web::get().to(|_req: HttpRequest, query: web::Query<PredictQuery>, ctrl: web::Data<RatingsController>| async move {
                    let player_ids: Vec<String> = query
                        .player_ids
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .map(|s| if s.contains('/') { s } else { format!("player/{}", s) })
                        .collect();
                    match ctrl.usecase.predict(&query.game_id, &player_ids).await {
                        Ok(pred) => Ok::<HttpResponse, actix_web::Error>(HttpResponse::Ok().json(pred)),
                        Err(e) => Ok(HttpResponse::BadRequest().json(serde_json::json!({"error": e.to_string()}))),
                    }
                }))
        );
    }

    async fn recompute(
        &self,
        _req: HttpRequest,
        query: RecomputeQuery,
    ) -> shared::Result<HttpResponse> {
        let period = query.period.clone();
        self.usecase.recompute_month_with_history(period).await?;
        Ok(HttpResponse::Accepted().json(serde_json::json!({"status":"started"})))
    }
}

#[derive(Deserialize)]
struct RecomputeQuery {
    period: Option<String>,
}

#[derive(Deserialize)]
struct TriggerQuery {
    period: Option<String>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct LeaderboardQuery {
    scope: Option<String>,
    min_games: Option<i32>,
    limit: Option<i32>,
}

#[derive(Deserialize)]
struct HistoryQuery {
    scope: Option<String>,
    player_id: Option<String>,
}

#[derive(Deserialize)]
struct PredictQuery {
    game_id: String,
    player_ids: String,
}

fn parse_scope(input: Option<&str>) -> RatingScope {
    match input {
        Some("global") | None => RatingScope::Global,
        Some(s) if s.starts_with("game/") || s.starts_with("bgg/") => RatingScope::Game(s.to_string()),
        Some(s) if !s.is_empty() => RatingScope::Game(format!("game/{}", s)),
        Some(_) => RatingScope::Global,
    }
}

#[derive(Deserialize)]
struct DebugPlayerPeriodQuery {
    email: String,
    period: String, // YYYY-MM
}

#[cfg(test)]
mod tests {
    use super::RatingsController;
    use shared::RatingScope;

    #[test]
    fn normalize_player_key_to_id() {
        let id = RatingsController::normalize_id("player", "p1");
        assert_eq!(id, "player/p1");
    }

    #[test]
    fn normalize_player_full_id_kept() {
        let id = RatingsController::normalize_id("player", "player/p1");
        assert_eq!(id, "player/p1");
    }

    fn parse_scope(input: Option<&str>) -> RatingScope {
        super::parse_scope(input)
    }

    #[test]
    fn scope_defaults_to_global_when_none() {
        assert!(matches!(parse_scope(None), RatingScope::Global));
    }

    #[test]
    fn scope_parses_global_string() {
        assert!(matches!(parse_scope(Some("global")), RatingScope::Global));
    }

    #[test]
    fn scope_parses_game_prefix() {
        match parse_scope(Some("game/abc123")) {
            RatingScope::Game(s) => assert_eq!(s, "game/abc123"),
            _ => panic!("expected Game scope"),
        }
    }

    #[test]
    fn scope_unknown_strings_become_game_ids() {
        match parse_scope(Some("weird")) {
            RatingScope::Game(s) => assert_eq!(s, "game/weird"),
            _ => panic!("expected Game scope"),
        }
    }

    fn defaults(min_games: Option<i32>, limit: Option<i32>) -> (i32, i32) {
        (min_games.unwrap_or(10), limit.unwrap_or(50))
    }

    #[test]
    fn leaderboard_defaults_applied() {
        let (mg, lim) = defaults(None, None);
        assert_eq!(mg, 10);
        assert_eq!(lim, 50);
    }

    #[test]
    fn leaderboard_respects_overrides() {
        let (mg, lim) = defaults(Some(3), Some(5));
        assert_eq!(mg, 3);
        assert_eq!(lim, 5);
    }
}
