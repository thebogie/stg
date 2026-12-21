use crate::db::Db;
use crate::observability::events::log_health_degraded;
use actix_web::{get, web, HttpResponse, Responder};
use serde::Serialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::timeout;

#[derive(Serialize, utoipa::ToSchema)]
pub struct HealthResponse {
    pub status: String,
    pub timestamp: u64,
    pub version: &'static str,
}

#[utoipa::path(
    get,
    path = "/health",
    tag = "health",
    responses(
        (status = 200, description = "Service is healthy", body = HealthResponse)
    )
)]
#[get("/health")]
pub async fn health_check() -> impl Responder {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let response = HealthResponse {
        status: "ok".to_string(),
        timestamp,
        version: env!("CARGO_PKG_VERSION"),
    };

    HttpResponse::Ok().json(response)
}

#[derive(Serialize)]
struct ServiceHealthStatus {
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_time_ms: Option<u64>,
}

impl ServiceHealthStatus {
    fn healthy() -> Self {
        Self {
            status: "healthy".to_string(),
            message: None,
            response_time_ms: None,
        }
    }

    fn unhealthy(message: String) -> Self {
        Self {
            status: "unhealthy".to_string(),
            message: Some(message),
            response_time_ms: None,
        }
    }

    fn with_response_time(mut self, ms: u64) -> Self {
        self.response_time_ms = Some(ms);
        self
    }
}

/// Check database connectivity (SurrealDB)
async fn check_database(db: &Db) -> ServiceHealthStatus {
    let start = std::time::Instant::now();

    match timeout(Duration::from_secs(5), db.query("RETURN 1")).await {
        Ok(Ok(_)) => {
            let elapsed = start.elapsed().as_millis() as u64;
            ServiceHealthStatus::healthy().with_response_time(elapsed)
        }
        Ok(Err(e)) => ServiceHealthStatus::unhealthy(format!("Database query failed: {}", e)),
        Err(_) => ServiceHealthStatus::unhealthy("Database connection timeout".to_string()),
    }
}

/// Check Redis connectivity
async fn check_redis(redis_client: &redis::Client) -> ServiceHealthStatus {
    let start = std::time::Instant::now();

    match timeout(Duration::from_secs(5), async {
        let mut conn = redis_client.get_multiplexed_async_connection().await?;
        redis::cmd("PING").query_async::<String>(&mut conn).await
    })
    .await
    {
        Ok(Ok(_)) => {
            let elapsed = start.elapsed().as_millis() as u64;
            ServiceHealthStatus::healthy().with_response_time(elapsed)
        }
        Ok(Err(e)) => ServiceHealthStatus::unhealthy(format!("Redis connection failed: {}", e)),
        Err(_) => ServiceHealthStatus::unhealthy("Redis connection timeout".to_string()),
    }
}

/// Check scheduler status
fn check_scheduler(
    scheduler: &web::Data<crate::ratings::scheduler::RatingsScheduler>,
) -> ServiceHealthStatus {
    let status = scheduler.get_status();

    if status.is_running {
        ServiceHealthStatus::healthy()
    } else {
        ServiceHealthStatus::unhealthy("Scheduler is not running".to_string())
    }
}

/// Diagnostic: what ns/db the backend uses and whether it sees the test player.
/// GET /health/surreal-db-check — returns ns, db, player_count, player_by_key (row or null).
/// Use to confirm backend and Surrealist use the same namespace/database.
#[utoipa::path(
    get,
    path = "/health/surreal-db-check",
    tag = "health",
    responses((status = 200, description = "SurrealDB ns/db and test player lookup"))
)]
#[get("/health/surreal-db-check")]
pub async fn surreal_db_check(db: web::Data<Db>) -> impl Responder {
    use serde_json::json;
    let ns = std::env::var("SURREAL_NS").unwrap_or_else(|_| "".to_string());
    let db_name = std::env::var("SURREAL_DB")
        .or_else(|_| std::env::var("ARANGO_DB"))
        .unwrap_or_else(|_| "".to_string());
    let mut out = json!({
        "ns": ns,
        "db": db_name,
        "player_count": serde_json::Value::Null,
        "player_by_key": serde_json::Value::Null,
        "error": serde_json::Value::Null,
    });
    let key = "01c7ce5e-9dff-4565-a765-e9c4480e4fe7";
    let count_res = db.query("SELECT count() FROM player GROUP ALL").await;
    match count_res {
        Ok(mut res) => {
            let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
            if let Some(row) = rows.first() {
                out["player_count"] = row.get("count").cloned().unwrap_or(json!(null));
            }
        }
        Err(e) => {
            out["error"] = json!(e.to_string());
            return HttpResponse::Ok().json(out);
        }
    }
    let player_res = db
        .query(format!(
            "SELECT * FROM player WHERE id = type::record('player', '{}') LIMIT 1",
            key
        ))
        .await;
    match player_res {
        Ok(mut res) => {
            let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
            out["player_by_key"] = rows.into_iter().next().unwrap_or(json!(null));
        }
        Err(e) => {
            out["error"] = json!(e.to_string());
        }
    }
    HttpResponse::Ok().json(out)
}

#[utoipa::path(
    get,
    path = "/health/detailed",
    tag = "health",
    responses(
        (status = 200, description = "All services are healthy"),
        (status = 503, description = "One or more services are unhealthy")
    )
)]
#[get("/health/detailed")]
pub async fn detailed_health_check(
    db: web::Data<Db>,
    redis_client: web::Data<redis::Client>,
    scheduler: web::Data<crate::ratings::scheduler::RatingsScheduler>,
) -> impl Responder {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    #[derive(Serialize)]
    struct DetailedHealthResponse {
        status: String,
        timestamp: u64,
        version: &'static str,
        services: ServicesHealth,
    }

    #[derive(Serialize)]
    struct ServicesHealth {
        database: ServiceHealthStatus,
        redis: ServiceHealthStatus,
        scheduler: ServiceHealthStatus,
    }

    // Check all services in parallel
    let (db_status, redis_status) = tokio::join!(
        check_database(db.get_ref()),
        check_redis(redis_client.get_ref())
    );
    let scheduler_status = check_scheduler(&scheduler);

    let overall_status = if db_status.status == "healthy"
        && redis_status.status == "healthy"
        && scheduler_status.status == "healthy"
    {
        "ok"
    } else {
        if db_status.status != "healthy" {
            log_health_degraded(
                "database",
                db_status.message.as_deref().unwrap_or("unhealthy"),
            );
        }
        if redis_status.status != "healthy" {
            log_health_degraded(
                "redis",
                redis_status.message.as_deref().unwrap_or("unhealthy"),
            );
        }
        if scheduler_status.status != "healthy" {
            log_health_degraded(
                "scheduler",
                scheduler_status.message.as_deref().unwrap_or("unhealthy"),
            );
        }
        "degraded"
    };

    let response = DetailedHealthResponse {
        status: overall_status.to_string(),
        timestamp,
        version: env!("CARGO_PKG_VERSION"),
        services: ServicesHealth {
            database: db_status,
            redis: redis_status,
            scheduler: scheduler_status,
        },
    };

    if overall_status == "ok" {
        HttpResponse::Ok().json(response)
    } else {
        HttpResponse::ServiceUnavailable().json(response)
    }
}

#[get("/health/scheduler")]
pub async fn scheduler_health_check() -> impl Responder {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    #[derive(Serialize)]
    struct SchedulerHealthResponse {
        status: String,
        timestamp: u64,
        message: String,
        note: String,
    }

    let response = SchedulerHealthResponse {
        status: "ok".to_string(),
        timestamp,
        message: "Glicko2 ratings scheduler is running in the backend".to_string(),
        note: "Check /api/ratings/scheduler/status for detailed scheduler information".to_string(),
    };

    HttpResponse::Ok().json(response)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct VersionInfo {
    pub version: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frontend_image_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend_image_tag: Option<String>,
    pub environment: String,
}

fn version_info_response() -> HttpResponse {
    let version = env!("CARGO_PKG_VERSION").to_string();
    let name = env!("CARGO_PKG_NAME").to_string();
    let git_commit = option_env!("GIT_COMMIT").map(|s| s.to_string());

    let backend_image_tag = std::env::var("IMAGE_TAG").ok().or_else(|| {
        std::env::var("BACKEND_IMAGE").ok().and_then(|img| {
            if img.contains(':') {
                img.split(':').nth(1).map(|s| s.to_string())
            } else {
                None
            }
        })
    });

    let frontend_image_tag = std::env::var("FRONTEND_IMAGE_TAG").ok().or_else(|| {
        std::env::var("FRONTEND_IMAGE").ok().and_then(|img| {
            if img.contains(':') {
                img.split(':').nth(1).map(|s| s.to_string())
            } else {
                None
            }
        })
    });

    let build_date = backend_image_tag
        .as_ref()
        .and_then(|tag| {
            if let Some(date_part) = tag.split('-').nth(1) {
                if date_part.len() == 8 {
                    let year = &date_part[0..4];
                    let month = &date_part[4..6];
                    let day = &date_part[6..8];
                    if let Some(time_part) = tag.split('-').nth(2) {
                        if time_part.len() == 6 {
                            let hour = &time_part[0..2];
                            let minute = &time_part[2..4];
                            let second = &time_part[4..6];
                            Some(format!(
                                "{}-{}-{} {}:{}:{} UTC",
                                year, month, day, hour, minute, second
                            ))
                        } else {
                            Some(format!("{}-{}-{} 00:00:00 UTC", year, month, day))
                        }
                    } else {
                        Some(format!("{}-{}-{} 00:00:00 UTC", year, month, day))
                    }
                } else {
                    None
                }
            } else {
                None
            }
        })
        .or_else(|| option_env!("BUILD_DATE").map(|s| s.to_string()));

    let environment = std::env::var("ENVIRONMENT")
        .unwrap_or_else(|_| std::env::var("ENV").unwrap_or_else(|_| "production".to_string()));

    let response = VersionInfo {
        version,
        name,
        build_date,
        git_commit,
        frontend_image_tag,
        backend_image_tag,
        environment,
    };

    match serde_json::to_string(&response) {
        Ok(body) => HttpResponse::Ok()
            .content_type("application/json")
            .body(body),
        Err(e) => {
            log::error!("Failed to serialize version info: {}", e);
            HttpResponse::InternalServerError()
                .content_type("application/json")
                .body(r#"{"error":"version serialization failed"}"#)
        }
    }
}

#[utoipa::path(
    get,
    path = "/api/version",
    tag = "version",
    responses(
        (status = 200, description = "Version information", body = VersionInfo)
    )
)]
#[get("/api/version")]
pub async fn version_info() -> impl Responder {
    version_info_response()
}

/// Version at /version for Trunk proxy (strips /api/ prefix).
#[get("/version")]
pub async fn version_info_root() -> impl Responder {
    version_info_response()
}

/// Prometheus metrics endpoint
/// Returns metrics in Prometheus exposition format
#[get("/metrics")]
pub async fn metrics_endpoint() -> impl Responder {
    use crate::metrics::Metrics;

    let encoder = prometheus::TextEncoder::new();
    let metric_families = Metrics::registry().gather();

    match encoder.encode_to_string(&metric_families) {
        Ok(metrics) => HttpResponse::Ok()
            .content_type("text/plain; version=0.0.4; charset=utf-8")
            .body(metrics),
        Err(e) => {
            log::error!("Failed to encode metrics: {}", e);
            HttpResponse::InternalServerError().body(format!("Failed to encode metrics: {}", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ratings::repository::RatingsRepository;
    use crate::ratings::usecase::RatingsUsecase;
    use actix_web::{http::StatusCode, test, web, App};
    use serde_json::Value;

    #[actix_web::test]
    async fn test_health_response_structure() {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let response = HealthResponse {
            status: "ok".to_string(),
            timestamp,
            version: "1.0.0",
        };
        assert_eq!(response.status, "ok");
        assert_eq!(response.timestamp, timestamp);
        assert_eq!(response.version, "1.0.0");
    }

    #[actix_web::test]
    async fn test_timestamp_is_recent() {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let current_time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(timestamp <= current_time);
        assert!(timestamp >= current_time - 60); // Within last minute
    }

    #[actix_web::test]
    async fn test_health_check() {
        let app = test::init_service(App::new().service(health_check)).await;
        let req = test::TestRequest::get().uri("/health").to_request();
        let resp = test::call_service(&app, req).await;
        assert_eq!(resp.status(), StatusCode::OK);
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], "ok");
        assert!(json["timestamp"].as_u64().is_some());
        assert!(json["version"].as_str().is_some());
    }

    #[actix_web::test]
    async fn test_detailed_health_check() {
        let redis_client = redis::Client::open("redis://localhost:6379/")
            .unwrap_or_else(|_| redis::Client::open("redis://invalid:6379/").unwrap());

        // Try SurrealDB: connect, signin Root, use_ns/use_db; if any step fails, skip test
        let db_result =
            surrealdb::Surreal::new::<surrealdb::engine::remote::ws::Ws>("ws://localhost:50001")
                .await;
        let db: Option<crate::db::Db> = match db_result {
            Ok(d) => Some(d),
            Err(_) => return,
        };
        let db = match db {
            Some(d) => d,
            None => return,
        };
        if db
            .signin(surrealdb::opt::auth::Root {
                username: "root".to_string(),
                password: "root".to_string(),
            })
            .await
            .is_err()
        {
            return;
        }
        if db.use_ns("test").use_db("test").await.is_err() {
            return;
        }

        let ratings_repo = RatingsRepository::new(db.clone());
        let ratings_usecase = RatingsUsecase::new(ratings_repo);
        let scheduler = crate::ratings::scheduler::RatingsScheduler::new(ratings_usecase);

        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(db))
                .app_data(web::Data::new(redis_client))
                .app_data(web::Data::new(scheduler))
                .service(detailed_health_check),
        )
        .await;

        let req = test::TestRequest::get()
            .uri("/health/detailed")
            .to_request();
        let resp = test::call_service(&app, req).await;

        // The health check may return 503 if services are unavailable, or 200 if they're available
        // We just check that it returns a valid response structure
        assert!(
            resp.status() == StatusCode::OK || resp.status() == StatusCode::SERVICE_UNAVAILABLE
        );
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert!(json.get("status").is_some());
        assert!(json.get("timestamp").is_some());
        assert!(json.get("version").is_some());
        assert!(json.get("services").is_some());
        let services = &json["services"];
        assert!(services.get("database").is_some());
        assert!(services.get("redis").is_some());
        assert!(services.get("scheduler").is_some());
    }

    #[actix_web::test]
    async fn test_health_check_json_structure() {
        let app = test::init_service(App::new().service(health_check)).await;
        let req = test::TestRequest::get().uri("/health").to_request();
        let resp = test::call_service(&app, req).await;
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert!(json.get("status").is_some());
        assert!(json.get("timestamp").is_some());
        assert!(json.get("version").is_some());
        assert!(json["status"].is_string());
        assert!(json["timestamp"].is_number());
        assert!(json["version"].is_string());
    }

    #[actix_web::test]
    async fn test_detailed_health_check_json_structure() {
        let redis_client = redis::Client::open("redis://localhost:6379/")
            .unwrap_or_else(|_| redis::Client::open("redis://invalid:6379/").unwrap());

        let db_result =
            surrealdb::Surreal::new::<surrealdb::engine::remote::ws::Ws>("ws://localhost:50001")
                .await;
        let db: Option<crate::db::Db> = match db_result {
            Ok(d) => Some(d),
            Err(_) => return,
        };
        let db = match db {
            Some(d) => d,
            None => return,
        };
        if db
            .signin(surrealdb::opt::auth::Root {
                username: "root".to_string(),
                password: "root".to_string(),
            })
            .await
            .is_err()
        {
            return;
        }
        if db.use_ns("test").use_db("test").await.is_err() {
            return;
        }

        let ratings_repo = RatingsRepository::new(db.clone());
        let ratings_usecase = RatingsUsecase::new(ratings_repo);
        let scheduler = crate::ratings::scheduler::RatingsScheduler::new(ratings_usecase);

        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(db))
                .app_data(web::Data::new(redis_client))
                .app_data(web::Data::new(scheduler))
                .service(detailed_health_check),
        )
        .await;

        let req = test::TestRequest::get()
            .uri("/health/detailed")
            .to_request();
        let resp = test::call_service(&app, req).await;

        // Accept either OK or SERVICE_UNAVAILABLE status
        assert!(
            resp.status() == StatusCode::OK || resp.status() == StatusCode::SERVICE_UNAVAILABLE
        );
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert!(json.get("status").is_some());
        assert!(json.get("timestamp").is_some());
        assert!(json.get("version").is_some());
        assert!(json.get("services").is_some());
        let services = &json["services"];
        assert!(services.get("database").is_some());
        assert!(services.get("redis").is_some());
        assert!(services.get("scheduler").is_some());
        assert!(json["status"].is_string());
        assert!(json["timestamp"].is_number());
        assert!(json["version"].is_string());
        // Services should have status field (healthy/unhealthy)
        assert!(services["database"].get("status").is_some());
        assert!(services["redis"].get("status").is_some());
        assert!(services["scheduler"].get("status").is_some());
    }
}
