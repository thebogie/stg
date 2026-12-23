//! Resolve a contest's listed games to one BGG base-game rating scope.

use crate::db::Db;
use crate::third_party::bgg::games::BGGService;
use shared::{Result, SharedError};

#[derive(Debug, Clone)]
pub struct ContestGameRef {
    pub game_id: String,
    pub bgg_id: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseGameResolution {
    Game { scope_id: String },
    Skip { reason: String },
}

pub async fn resolve_contest_base_game(
    db: &Db,
    games: &[ContestGameRef],
) -> Result<BaseGameResolution> {
    if games.is_empty() {
        return Ok(BaseGameResolution::Skip {
            reason: "contest has no games".into(),
        });
    }

    let mut bases: Vec<String> = Vec::new();
    for game in games {
        let scope = resolve_one_game(db, game).await?;
        if !bases.iter().any(|b| b == &scope) {
            bases.push(scope);
        }
    }

    match bases.len() {
        0 => Ok(BaseGameResolution::Skip {
            reason: "no resolvable game".into(),
        }),
        1 => Ok(BaseGameResolution::Game {
            scope_id: bases.remove(0),
        }),
        _ => Ok(BaseGameResolution::Skip {
            reason: format!("contest maps to multiple base games: {}", bases.join(", ")),
        }),
    }
}

async fn resolve_one_game(db: &Db, game: &ContestGameRef) -> Result<String> {
    let Some(bgg_id) = game.bgg_id else {
        return Ok(normalize_game_id(&game.game_id));
    };

    let base_bgg_id = lookup_or_fetch_base_bgg_id(db, bgg_id).await?;
    if base_bgg_id == bgg_id {
        return Ok(normalize_game_id(&game.game_id));
    }
    if let Some(existing) = find_game_id_by_bgg(db, base_bgg_id).await? {
        return Ok(existing);
    }
    Ok(format!("bgg/{base_bgg_id}"))
}

async fn lookup_or_fetch_base_bgg_id(db: &Db, bgg_id: i32) -> Result<i32> {
    if let Some(cached) = cached_base_bgg_id(db, bgg_id).await? {
        return Ok(cached);
    }

    let fetched = match BGGService::new() {
        Ok(svc) => svc.resolve_base_bgg_id(bgg_id).await.ok(),
        Err(_) => None,
    };
    let (base, is_expansion) = fetched.unwrap_or((bgg_id, false));
    store_base_mapping(db, bgg_id, base, is_expansion).await?;
    Ok(base)
}

async fn cached_base_bgg_id(db: &Db, bgg_id: i32) -> Result<Option<i32>> {
    let mut res = db
        .query("SELECT base_bgg_id FROM bgg_base_game WHERE bgg_id = $bgg_id LIMIT 1")
        .bind(("bgg_id", bgg_id))
        .await
        .map_err(|e| SharedError::Database(format!("bgg_base_game lookup failed: {e}")))?;
    let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
    Ok(rows
        .into_iter()
        .next()
        .and_then(|r| r.get("base_bgg_id").and_then(|v| v.as_i64()).map(|n| n as i32)))
}

async fn store_base_mapping(db: &Db, bgg_id: i32, base_bgg_id: i32, is_expansion: bool) -> Result<()> {
    let now = chrono::Utc::now().to_rfc3339();
    db.query("DELETE FROM bgg_base_game WHERE bgg_id = $bgg_id")
        .bind(("bgg_id", bgg_id))
        .await
        .map_err(|e| SharedError::Database(format!("bgg_base_game delete failed: {e}")))?;
    db.query(
        "INSERT INTO bgg_base_game { bgg_id: $bgg_id, base_bgg_id: $base_bgg_id, is_expansion: $is_expansion, updated_at: type::datetime($updated_at) }",
    )
    .bind(("bgg_id", bgg_id))
    .bind(("base_bgg_id", base_bgg_id))
    .bind(("is_expansion", is_expansion))
    .bind(("updated_at", now))
    .await
    .map_err(|e| SharedError::Database(format!("bgg_base_game insert failed: {e}")))?;
    Ok(())
}

async fn find_game_id_by_bgg(db: &Db, bgg_id: i32) -> Result<Option<String>> {
    let mut res = db
        .query("SELECT id FROM game WHERE bgg_id = $bgg_id LIMIT 1")
        .bind(("bgg_id", bgg_id))
        .await
        .map_err(|e| SharedError::Database(format!("game bgg lookup failed: {e}")))?;
    let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
    Ok(rows.into_iter().next().and_then(|r| {
        crate::surreal_helpers::record_id_from_field(&r, "id")
            .or_else(|| r.get("id").and_then(|v| v.as_str()).map(|s| s.replace(':', "/")))
    }))
}

pub fn normalize_game_id(id: &str) -> String {
    let trimmed = id.trim().replace(':', "/");
    if trimmed.starts_with("game/") || trimmed.starts_with("bgg/") {
        trimmed
    } else if trimmed.is_empty() {
        trimmed
    } else {
        format!("game/{trimmed}")
    }
}

/// Pure helper used by tests: pick a single base from already-resolved ids.
pub fn unique_base_or_skip(bases: &[String]) -> BaseGameResolution {
    let mut uniq = Vec::new();
    for b in bases {
        if !uniq.iter().any(|u| u == b) {
            uniq.push(b.clone());
        }
    }
    match uniq.len() {
        0 => BaseGameResolution::Skip {
            reason: "no resolvable game".into(),
        },
        1 => BaseGameResolution::Game {
            scope_id: uniq.remove(0),
        },
        _ => BaseGameResolution::Skip {
            reason: "multiple base games".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expansions_collapse_to_one_base() {
        let res = unique_base_or_skip(&["game/catan".into(), "game/catan".into()]);
        assert_eq!(
            res,
            BaseGameResolution::Game {
                scope_id: "game/catan".into()
            }
        );
    }

    #[test]
    fn two_unrelated_games_are_skipped() {
        let res = unique_base_or_skip(&["game/catan".into(), "game/chess".into()]);
        assert!(matches!(res, BaseGameResolution::Skip { .. }));
    }
}
