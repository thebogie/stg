use crate::game::repository::{GameRepository, GameRepositoryImpl};
use crate::game::usecase::{GameUseCase, GameUseCaseImpl};
use crate::ratings::usecase::RatingsUsecase;
use crate::surreal_helpers::canonical_id_from_http_path_param;
use actix_web::{delete, get, post, put, web, HttpResponse, Responder};
use shared::dto::common::{ErrorResponse, PagedList};
use shared::dto::game::{GameDto, MergeGamesRequest};
use validator::Validate;

fn json_error(status: actix_web::http::StatusCode, message: impl Into<String>) -> HttpResponse {
    HttpResponse::build(status).json(ErrorResponse {
        error: message.into(),
    })
}

fn browse_params(
    query: &std::collections::HashMap<String, String>,
) -> (String, u32, u32) {
    let q = query.get("query").cloned().unwrap_or_default();
    let page = query
        .get("page")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);
    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20)
        .clamp(1, 100);
    (q, page, page_size)
}

pub async fn get_game_handler_impl<R>(path: web::Path<String>, repo: web::Data<R>) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let param = path.into_inner();
    let id = canonical_id_from_http_path_param("game", &param);
    match usecase.get_game(&id).await {
        Ok(game) => {
            let game_dto = GameDto::from(&game);
            HttpResponse::Ok().json(game_dto)
        }
        Err(e) => HttpResponse::NotFound().body(e),
    }
}

pub async fn get_game_play_facts_handler_impl<R>(
    path: web::Path<String>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let param = path.into_inner();
    let id = canonical_id_from_http_path_param("game", &param);
    match usecase.play_facts(&id).await {
        Ok(facts) => HttpResponse::Ok().json(facts),
        Err(e) if e.contains("not found") => json_error(actix_web::http::StatusCode::NOT_FOUND, e),
        Err(e) => json_error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Published player count, play time, and club duration. Path is `/api/games/play/{id}`.
#[get("/play/{id}")]
pub async fn get_game_play_facts_handler(
    path: web::Path<String>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    get_game_play_facts_handler_impl::<GameRepositoryImpl>(path, repo).await
}

/// Path segment = **raw record key** (UUID) or legacy `game/<key>` in one segment; JSON uses `game/<key>` (`_id`).
#[get("/{id}")]
pub async fn get_game_handler(
    path: web::Path<String>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    get_game_handler_impl::<GameRepositoryImpl>(path, repo).await
}

pub async fn get_all_games_handler_impl<R>(repo: web::Data<R>) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.get_all_games().await {
        Ok(games) => {
            let game_dtos: Vec<GameDto> = games.iter().map(GameDto::from).collect();
            HttpResponse::Ok().json(game_dtos)
        }
        Err(e) => HttpResponse::InternalServerError().body(e),
    }
}

#[get("")]
pub async fn get_all_games_handler(repo: web::Data<GameRepositoryImpl>) -> impl Responder {
    get_all_games_handler_impl::<GameRepositoryImpl>(repo).await
}

pub async fn browse_games_handler_impl<R>(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let (q, page, page_size) = browse_params(&query);
    let (games, total) = repo.browse(&q, page, page_size).await;
    let items: Vec<GameDto> = games.iter().map(GameDto::from).collect();
    HttpResponse::Ok().json(PagedList {
        items,
        total,
        page,
        page_size,
    })
}

#[get("/browse")]
pub async fn browse_games_handler(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    browse_games_handler_impl::<GameRepositoryImpl>(query, repo).await
}

pub async fn create_game_handler_impl<R>(
    game_dto: web::Json<GameDto>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    if let Err(e) = game_dto.validate() {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "validation_failed",
            "details": e.to_string(),
        }));
    }
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    match usecase.create_game(game_dto.into_inner()).await {
        Ok(game) => {
            let game_dto = GameDto::from(&game);
            HttpResponse::Created().json(game_dto)
        }
        Err(e) => HttpResponse::BadRequest().body(e),
    }
}

#[post("")]
pub async fn create_game_handler(
    game_dto: web::Json<GameDto>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    create_game_handler_impl::<GameRepositoryImpl>(game_dto, repo).await
}

pub async fn update_game_handler_impl<R>(
    path: web::Path<String>,
    game_dto: web::Json<GameDto>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    if let Err(e) = game_dto.validate() {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": "validation_failed",
            "details": e.to_string(),
        }));
    }
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let param = path.into_inner();
    let id = canonical_id_from_http_path_param("game", &param);
    match usecase.update_game(&id, game_dto.into_inner()).await {
        Ok(game) => {
            let game_dto = GameDto::from(&game);
            HttpResponse::Ok().json(game_dto)
        }
        Err(e) => {
            if e.contains("not found") {
                HttpResponse::NotFound().body(e)
            } else {
                HttpResponse::BadRequest().body(e)
            }
        }
    }
}

#[put("/{id}")]
pub async fn update_game_handler(
    path: web::Path<String>,
    game_dto: web::Json<GameDto>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    update_game_handler_impl::<GameRepositoryImpl>(path, game_dto, repo).await
}

pub async fn delete_game_handler_impl<R>(
    path: web::Path<String>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let param = path.into_inner();
    let id = canonical_id_from_http_path_param("game", &param);
    match usecase.delete_game(&id).await {
        Ok(_) => HttpResponse::NoContent().finish(),
        Err(e) => {
            if e.contains("not found") {
                HttpResponse::NotFound().body(e)
            } else {
                HttpResponse::InternalServerError().body(e)
            }
        }
    }
}

#[delete("/{id}")]
pub async fn delete_game_handler(
    path: web::Path<String>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    delete_game_handler_impl::<GameRepositoryImpl>(path, repo).await
}

pub async fn search_games_handler_impl<R>(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let empty_string = String::new();
    let search_query = query.get("query").unwrap_or(&empty_string);

    if search_query.is_empty() {
        return HttpResponse::BadRequest().body("Query parameter is required");
    }

    match usecase.search_games_dto(search_query).await {
        Ok(game_dtos) => HttpResponse::Ok().json(game_dtos),
        Err(e) => HttpResponse::InternalServerError().body(e),
    }
}

#[get("/search")]
pub async fn search_games_handler(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    search_games_handler_impl::<GameRepositoryImpl>(query, repo).await
}

// DB-only alias for clarity
#[get("/db_search")]
pub async fn search_games_db_handler(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    let empty_string = String::new();
    let search_query = query.get("query").unwrap_or(&empty_string);
    if search_query.is_empty() {
        return HttpResponse::BadRequest().body("Query parameter is required");
    }
    let game_dtos = repo.search_db_only_dto(search_query).await;
    HttpResponse::Ok().json(game_dtos)
}

// Enhanced analytics endpoints
pub async fn get_game_recommendations_handler_impl<R>(
    path: web::Path<String>,
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let player_id = path.into_inner();
    let id = if player_id.contains('/') {
        player_id
    } else {
        format!("player/{}", player_id)
    };

    let limit = query
        .get("limit")
        .and_then(|l| l.parse::<i32>().ok())
        .unwrap_or(5);

    match usecase.get_game_recommendations(&id, limit).await {
        Ok(recommendations) => HttpResponse::Ok().json(recommendations),
        Err(e) => HttpResponse::InternalServerError().body(e),
    }
}

#[get("/games/recommendations/{player_id:.*}")]
pub async fn get_game_recommendations_handler(
    path: web::Path<String>,
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    get_game_recommendations_handler_impl::<GameRepositoryImpl>(path, query, repo).await
}

pub async fn get_similar_games_handler_impl<R>(
    path: web::Path<String>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let game_id = path.into_inner();
    let id = canonical_id_from_http_path_param("game", &game_id);

    match usecase.find_duplicate_games(&id).await {
        Ok(games) => {
            let game_dtos: Vec<GameDto> = games.iter().map(GameDto::from).collect();
            HttpResponse::Ok().json(game_dtos)
        }
        Err(e) => {
            if e.contains("not found") {
                json_error(actix_web::http::StatusCode::NOT_FOUND, e)
            } else {
                json_error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR, e)
            }
        }
    }
}

/// Catalog duplicates for merge: same BGG id or same name. Path is `/api/games/similar/{id}`.
#[get("/similar/{game_id}")]
pub async fn get_similar_games_handler(
    path: web::Path<String>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    get_similar_games_handler_impl::<GameRepositoryImpl>(path, repo).await
}

/// Same duplicate lookup, kept at the analytics-enhanced path used by older clients.
#[get("/games/similar/{game_id}")]
pub async fn get_similar_games_analytics_handler(
    path: web::Path<String>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    get_similar_games_handler_impl::<GameRepositoryImpl>(path, repo).await
}

pub async fn merge_games_handler_impl<R>(
    body: web::Json<MergeGamesRequest>,
    repo: web::Data<R>,
    ratings: Option<web::Data<RatingsUsecase>>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    if let Err(e) = body.validate() {
        return json_error(
            actix_web::http::StatusCode::BAD_REQUEST,
            format!("validation_failed: {}", e),
        );
    }
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };
    let source_id = canonical_id_from_http_path_param("game", &body.source_game_id);
    let target_id = canonical_id_from_http_path_param("game", &body.target_game_id);
    match usecase.merge_games(&source_id, &target_id).await {
        Ok(game) => {
            if let Some(ratings) = ratings {
                if let Err(e) = ratings
                    .rebuild_after_game_merge(&source_id, &target_id)
                    .await
                {
                    log::error!(
                        "Game merge succeeded but ratings rebuild failed for {} -> {}: {}",
                        source_id,
                        target_id,
                        e
                    );
                }
            }
            HttpResponse::Ok().json(GameDto::from(&game))
        }
        Err(e) => {
            if e.contains("not found") {
                json_error(actix_web::http::StatusCode::NOT_FOUND, e)
            } else {
                json_error(actix_web::http::StatusCode::BAD_REQUEST, e)
            }
        }
    }
}

#[put("/merge")]
pub async fn merge_games_handler(
    body: web::Json<MergeGamesRequest>,
    repo: web::Data<GameRepositoryImpl>,
    ratings: Option<web::Data<RatingsUsecase>>,
) -> impl Responder {
    merge_games_handler_impl::<GameRepositoryImpl>(body, repo, ratings).await
}

pub async fn get_popular_games_handler_impl<R>(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<R>,
) -> impl Responder
where
    R: GameRepository + Clone + 'static,
{
    let usecase = GameUseCaseImpl {
        repo: repo.get_ref().clone(),
    };

    let limit = query
        .get("limit")
        .and_then(|l| l.parse::<i32>().ok())
        .unwrap_or(10);

    match usecase.get_popular_games(limit).await {
        Ok(popular_games) => HttpResponse::Ok().json(popular_games),
        Err(e) => HttpResponse::InternalServerError().body(e),
    }
}

#[get("/games/popular")]
pub async fn get_popular_games_handler(
    query: web::Query<std::collections::HashMap<String, String>>,
    repo: web::Data<GameRepositoryImpl>,
) -> impl Responder {
    get_popular_games_handler_impl::<GameRepositoryImpl>(query, repo).await
}
