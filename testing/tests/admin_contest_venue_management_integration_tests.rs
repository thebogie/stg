//! Integration tests: admin contest and venue management.

use actix_web::{test, web, App};
use anyhow::Result;
use chrono::{Duration, FixedOffset, Utc};
use serde_json::json;
use shared::dto::contest::ContestDto;
use shared::dto::venue::VenueDto;
use testing::app_setup;
use testing::create_authenticated_user;
use testing::TestEnvironment;

struct AdminEmailsGuard {
    previous: Option<String>,
}

impl AdminEmailsGuard {
    fn set_to(email: &str) -> Self {
        let previous = std::env::var("ADMIN_EMAILS").ok();
        std::env::set_var("ADMIN_EMAILS", email);
        Self { previous }
    }
}

impl Drop for AdminEmailsGuard {
    fn drop(&mut self) {
        match &self.previous {
            Some(v) => std::env::set_var("ADMIN_EMAILS", v),
            None => std::env::remove_var("ADMIN_EMAILS"),
        }
    }
}

#[tokio::test]
#[serial_test::serial]
async fn admin_can_search_and_update_contest_and_venue() -> Result<()> {
    let env = TestEnvironment::new().await?;
    env.wait_for_ready().await?;
    let app_data = app_setup::setup_test_app_data(&env).await?;

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let admin_email = format!("admin_cv_mgmt_{}@example.com", ts);
    let user_email = format!("user_cv_mgmt_{}@example.com", ts);
    let _admin_guard = AdminEmailsGuard::set_to(&admin_email);

    let app = test::init_service(
        App::new()
            .wrap(backend::middleware::Logger::new())
            .wrap(backend::middleware::cors_middleware())
            .app_data(actix_web::web::JsonConfig::default().limit(256 * 1024))
            .app_data(app_data.redis_data.clone())
            .app_data(app_data.db.clone())
            .app_data(app_data.player_repo.clone())
            .app_data(app_data.venue_repo.clone())
            .app_data(app_data.game_repo.clone())
            .app_data(app_data.contest_repo.clone())
            .app_data(app_data.session_store.clone())
            .service(
                web::scope("/api/players")
                    .service(backend::player::controller::register_handler_prod)
                    .service(backend::player::controller::login_handler_prod),
            )
            .service(
                web::scope("/api/venues")
                    .wrap(backend::auth::AuthMiddleware {
                        redis: app_data.redis_arc.clone(),
                    })
                    .service(backend::venue::controller::create_venue_handler),
            )
            .service(
                web::scope("/api/games")
                    .wrap(backend::auth::AuthMiddleware {
                        redis: app_data.redis_arc.clone(),
                    })
                    .service(backend::game::controller::create_game_handler),
            )
            .service(
                web::scope("/api/contests")
                    .wrap(backend::auth::AuthMiddleware {
                        redis: app_data.redis_arc.clone(),
                    })
                    .app_data(app_data.player_repo.clone())
                    .service(backend::contest::controller::create_contest_handler)
                    .service(backend::contest::controller::get_contest_handler),
            )
            .configure(|cfg| {
                backend::admin::controller::configure_routes(
                    cfg,
                    app_data.redis_arc.clone(),
                    "/api",
                    app_data.player_repo_arc.clone(),
                    app_data.contest_repo.clone(),
                    app_data.venue_repo.clone(),
                    app_data.db.clone(),
                );
            }),
    )
    .await;

    let admin_session = create_authenticated_user!(app, admin_email.as_str(), "admincvmgmt");
    let user_session = create_authenticated_user!(app, user_email.as_str(), "usercvmgmt");

    let forbidden = test::TestRequest::get()
        .uri("/api/admin/contests/search?q=overnight")
        .insert_header(("Authorization", format!("Bearer {}", user_session)))
        .to_request();
    let forbidden_resp = test::call_service(&app, forbidden).await;
    assert_eq!(
        forbidden_resp.status(),
        actix_web::http::StatusCode::UNAUTHORIZED,
        "non-admin contest search"
    );

    let start: chrono::DateTime<FixedOffset> = Utc::now().into();
    let stop: chrono::DateTime<FixedOffset> = start + Duration::hours(4);
    let contest_name = format!("Admin overnight {}", ts % 100_000);
    let create_req = test::TestRequest::post()
        .uri("/api/contests")
        .insert_header(("Authorization", format!("Bearer {}", admin_session)))
        .set_json(&json!({
            "name": contest_name,
            "start": start.to_rfc3339(),
            "stop": stop.to_rfc3339(),
            "duration_minutes": 240,
            "venue": {
                "displayName": format!("Admin Venue {}", ts % 100_000),
                "formattedAddress": "10 Admin St",
                "place_id": format!("admin_place_{}", ts),
                "lat": 41.88,
                "lng": -87.63,
                "timezone": "America/Chicago",
                "source": "database"
            },
            "games": [{
                "name": format!("Admin Game {}", ts % 100_000),
                "year_published": 2021,
                "source": "database"
            }],
            "outcomes": []
        }))
        .to_request();
    let create_resp = test::call_service(&app, create_req).await;
    assert!(
        create_resp.status().is_success(),
        "create contest: {}",
        create_resp.status()
    );
    let created: ContestDto = test::read_body_json(create_resp).await;
    let contest_key = created
        .id
        .trim_start_matches("contest/")
        .trim_start_matches("contest:")
        .to_string();

    let search_req = test::TestRequest::get()
        .uri(&format!(
            "/api/admin/contests/search?q={}",
            urlencoding::encode(&contest_name)
        ))
        .insert_header(("Authorization", format!("Bearer {}", admin_session)))
        .to_request();
    let search_resp = test::call_service(&app, search_req).await;
    assert!(search_resp.status().is_success(), "admin contest search");
    let search_body: serde_json::Value = test::read_body_json(search_resp).await;
    let contests = search_body["contests"].as_array().cloned().unwrap_or_default();
    assert!(
        contests.iter().any(|c| c["_id"].as_str() == Some(created.id.as_str())
            || c["_id"].as_str() == Some(&format!("contest/{}", contest_key))),
        "search should find created contest: {:?}",
        search_body
    );

    let update_req = test::TestRequest::put()
        .uri(&format!("/api/admin/contests/{}", contest_key))
        .insert_header(("Authorization", format!("Bearer {}", admin_session)))
        .set_json(&json!({
            "name": format!("{} edited", contest_name),
            "duration_minutes": 195
        }))
        .to_request();
    let update_resp = test::call_service(&app, update_req).await;
    assert!(
        update_resp.status().is_success(),
        "admin contest update: {}",
        update_resp.status()
    );
    let updated: ContestDto = test::read_body_json(update_resp).await;
    assert_eq!(updated.duration_minutes, Some(195));
    assert!(updated.name.ends_with("edited"));
    assert_eq!(updated.games.len(), created.games.len());

    let too_long = test::TestRequest::put()
        .uri(&format!("/api/admin/contests/{}", contest_key))
        .insert_header(("Authorization", format!("Bearer {}", admin_session)))
        .set_json(&json!({ "duration_minutes": 999 }))
        .to_request();
    let too_long_resp = test::call_service(&app, too_long).await;
    assert!(
        too_long_resp.status().is_client_error(),
        "duration longer than elapsed should be rejected, got {}",
        too_long_resp.status()
    );

    let venue_name = created.venue.display_name.clone();
    let venue_search = test::TestRequest::get()
        .uri(&format!(
            "/api/admin/venues/search?q={}",
            urlencoding::encode(&venue_name)
        ))
        .insert_header(("Authorization", format!("Bearer {}", admin_session)))
        .to_request();
    let venue_search_resp = test::call_service(&app, venue_search).await;
    assert!(venue_search_resp.status().is_success(), "admin venue search");
    let venue_body: serde_json::Value = test::read_body_json(venue_search_resp).await;
    let venues = venue_body["venues"].as_array().cloned().unwrap_or_default();
    assert!(
        venues.iter().any(|v| v["displayName"].as_str() == Some(venue_name.as_str())),
        "venue search should find created venue: {:?}",
        venue_body
    );

    let venue_key = created
        .venue
        .id
        .trim_start_matches("venue/")
        .trim_start_matches("venue:")
        .to_string();
    let mut venue_update = created.venue.clone();
    venue_update.display_name = format!("{} edited", venue_name);
    venue_update.timezone = "America/Denver".to_string();
    let venue_put = test::TestRequest::put()
        .uri(&format!("/api/admin/venues/{}", venue_key))
        .insert_header(("Authorization", format!("Bearer {}", admin_session)))
        .set_json(&venue_update)
        .to_request();
    let venue_put_resp = test::call_service(&app, venue_put).await;
    assert!(
        venue_put_resp.status().is_success(),
        "admin venue update: {}",
        venue_put_resp.status()
    );
    let updated_venue: VenueDto = test::read_body_json(venue_put_resp).await;
    assert_eq!(updated_venue.display_name, format!("{} edited", venue_name));
    assert_eq!(updated_venue.timezone, "America/Denver");

    Ok(())
}
