//! Shared SurrealDB client type for the backend.
//! Use this type everywhere instead of the concrete engine type.
//!
//! **Query convention:** When deserializing into `Vec<serde_json::Value>` (or plain `Value`),
//! record IDs must be selected as strings or deserialization can fail with "invalid type: enum".
//! Use `string::concat(id) AS id` (or equivalent for other record refs) in SELECT. See
//! `docs/SURREALDB_QUERY_CONVENTIONS.md`.

use anyhow::Context;
use surrealdb::engine::remote::ws::Client;
use surrealdb::engine::remote::ws::Ws;
use surrealdb::Surreal;

use crate::config::DatabaseConfig;
use crate::observability::events::{
    log_db_connect, log_db_connect_failure, log_db_connect_success, url_host_for_log,
};

/// SurrealDB client (WebSocket). Use for all repository and health code.
pub type Db = Surreal<Client>;

/// Root sign-in + `USE NS` / `USE DB` — same as the `backend` server binary.
pub async fn connect_surreal(database: &DatabaseConfig) -> anyhow::Result<Db> {
    let ws_url = database
        .url
        .replace("http://", "ws://")
        .replace("https://", "wss://");
    let url_host = url_host_for_log(&ws_url);

    let mut last_err: Option<anyhow::Error> = None;
    for attempt in 1..=30u32 {
        log_db_connect(&url_host, attempt);

        let connected: anyhow::Result<Db> = async {
            let db: Db = if let Some(u) = url::Url::parse(&ws_url).ok() {
                let host = u.host_str().unwrap_or_default();
                let port = u.port().unwrap_or(50001);
                if let Ok(ip) = host.parse::<std::net::IpAddr>() {
                    let addr = std::net::SocketAddr::new(ip, port);
                    Surreal::new::<Ws>(addr)
                        .await
                        .with_context(|| format!("connect SurrealDB at {}", addr))?
                } else {
                    // Some environments have flaky hostname handling in the WS client.
                    // Resolve the hostname ourselves and connect via SocketAddr.
                    let mut addrs = tokio::net::lookup_host((host, port))
                        .await
                        .with_context(|| format!("resolve SurrealDB host {}", host))?;
                    let addr = addrs
                        .next()
                        .with_context(|| format!("no addresses for SurrealDB host {}", host))?;
                    Surreal::new::<Ws>(addr)
                        .await
                        .with_context(|| format!("connect SurrealDB at {}", addr))?
                }
            } else {
                Surreal::new::<Ws>(ws_url.as_str())
                    .await
                    .context("connect SurrealDB")?
            };

            db.signin(surrealdb::opt::auth::Root {
                username: database.root_username.clone(),
                password: database.root_password.clone(),
            })
            .await
            .context("SurrealDB root signin")?;

            db.use_ns(&database.ns)
                .use_db(&database.name)
                .await
                .context("SurrealDB USE NS/DB")?;

            ensure_contest_moderation_schema(&db)
                .await
                .context("contest moderation schema bootstrap")?;

            ensure_sell_listing_schema(&db)
                .await
                .context("sell listing schema bootstrap")?;

            ensure_game_play_facts_schema(&db)
                .await
                .context("game play facts schema bootstrap")?;

            Ok(db)
        }
        .await;

        match connected {
            Ok(db) => {
                log_db_connect_success(&url_host);
                return Ok(db);
            }
            Err(e) => {
                log_db_connect_failure(&url_host, attempt, &e.to_string());
                last_err = Some(e);
                if attempt < 30 {
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
            }
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("connect SurrealDB: unknown error")))
}

/// Ensures `contest` exists and has moderation columns for SCHEMAFULL writes (`CREATE` sets `moderation_status`).
/// Idempotent (`IF NOT EXISTS`); aligns with `deploy/migrations/20260322_contest_moderation_schema.surql`.
/// One statement per query (SurrealDB Rust SDK / project conventions).
pub async fn ensure_contest_moderation_schema(db: &Db) -> anyhow::Result<()> {
    db.query("DEFINE TABLE IF NOT EXISTS contest SCHEMAFULL")
        .await
        .context("DEFINE TABLE contest")?;
    db.query("DEFINE FIELD IF NOT EXISTS moderation_status ON contest TYPE option<string>")
        .await
        .context("DEFINE FIELD moderation_status ON contest")?;
    db.query("DEFINE FIELD IF NOT EXISTS moderated_at ON contest TYPE option<datetime>")
        .await
        .context("DEFINE FIELD moderated_at ON contest")?;
    db.query("DEFINE FIELD IF NOT EXISTS moderated_by ON contest TYPE option<record<player>>")
        .await
        .context("DEFINE FIELD moderated_by ON contest")?;
    db.query("DEFINE FIELD IF NOT EXISTS moderation_note ON contest TYPE option<string>")
        .await
        .context("DEFINE FIELD moderation_note ON contest")?;
    db.query("DEFINE FIELD IF NOT EXISTS duration_minutes ON contest TYPE option<int>")
        .await
        .context("DEFINE FIELD duration_minutes ON contest")?;
    Ok(())
}

/// Cached BGG player count and play time for game pages. Idempotent.
pub async fn ensure_game_play_facts_schema(db: &Db) -> anyhow::Result<()> {
    db.query("DEFINE FIELD IF NOT EXISTS min_players ON game TYPE option<int>")
        .await
        .context("DEFINE FIELD min_players ON game")?;
    db.query("DEFINE FIELD IF NOT EXISTS max_players ON game TYPE option<int>")
        .await
        .context("DEFINE FIELD max_players ON game")?;
    db.query("DEFINE FIELD IF NOT EXISTS min_play_minutes ON game TYPE option<int>")
        .await
        .context("DEFINE FIELD min_play_minutes ON game")?;
    db.query("DEFINE FIELD IF NOT EXISTS max_play_minutes ON game TYPE option<int>")
        .await
        .context("DEFINE FIELD max_play_minutes ON game")?;
    db.query("DEFINE FIELD IF NOT EXISTS play_facts_fetched_at ON game TYPE option<datetime>")
        .await
        .context("DEFINE FIELD play_facts_fetched_at ON game")?;
    Ok(())
}

/// Ensures sell_listing tables exist for the Sell a Game workflow.
pub async fn ensure_sell_listing_schema(db: &Db) -> anyhow::Result<()> {
    db.query("DEFINE TABLE IF NOT EXISTS sell_listing SCHEMALESS")
        .await
        .context("DEFINE TABLE sell_listing")?;
    db.query("DEFINE TABLE IF NOT EXISTS sell_listing_photo SCHEMALESS")
        .await
        .context("DEFINE TABLE sell_listing_photo")?;
    db.query("DEFINE TABLE IF NOT EXISTS sell_preferences SCHEMALESS")
        .await
        .context("DEFINE TABLE sell_preferences")?;
    Ok(())
}
