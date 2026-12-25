use crate::bgg_catalog::repository::search_bgg_catalog;
use crate::cache::{CacheKeys, CacheTTL, RedisCache};
use crate::db::Db;
use crate::surreal_helpers::{
    record_id_from_field, record_id_from_row, record_id_to_key, select_one_by_record_id_scoped,
};
use crate::third_party::BGGService;
use shared::dto::contest::effective_duration_minutes;
use shared::dto::game::{GameDto, GamePlayFactsDto};
use shared::models::game::Game;
use std::collections::HashSet;
use std::sync::Arc;

fn count_from_rows(rows: &[serde_json::Value]) -> u64 {
    rows.first()
        .and_then(|row| row.get("c").or_else(|| row.get("count")))
        .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|n| n.max(0) as u64)))
        .unwrap_or(0)
}

fn value_to_game(v: &serde_json::Value) -> Option<Game> {
    let id = record_id_from_row(v, None)?;
    Some(Game {
        id,
        rev: v
            .get("_rev")
            .or_else(|| v.get("rev"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        name: v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        year_published: v
            .get("year_published")
            .and_then(|x| x.as_i64())
            .map(|n| n as i32),
        bgg_id: v.get("bgg_id").and_then(|x| x.as_i64()).map(|n| n as i32),
        description: v
            .get("description")
            .and_then(|x| x.as_str())
            .map(String::from),
        source: shared::models::game::GameSource::Database,
    })
}

#[derive(Clone)]
pub struct GameRepositoryImpl {
    pub db: Db,
    pub bgg_service: Option<BGGService>,
    pub cache: Option<Arc<RedisCache>>,
    /// When set (e.g. in integration tests), ensure NS/DB scope is set on the connection that executes each query.
    pub ns: Option<String>,
    pub db_name: Option<String>,
}

#[async_trait::async_trait]
pub trait GameRepository: Send + Sync {
    async fn find_by_id(&self, id: &str) -> Option<Game>;
    async fn find_all(&self) -> Vec<Game>;
    async fn search(&self, query: &str) -> Vec<Game>;
    async fn search_dto(&self, query: &str) -> Vec<GameDto>;
    async fn search_db_only(&self, query: &str) -> Vec<Game>;
    async fn search_db_only_dto(&self, query: &str) -> Vec<GameDto>;
    /// Local catalog browse. Empty `query` lists games by name.
    async fn browse(&self, query: &str, page: u32, page_size: u32) -> (Vec<Game>, u64) {
        let page = page.max(1);
        let page_size = page_size.clamp(1, 100);
        let mut all = if query.trim().is_empty() {
            self.find_all().await
        } else {
            self.search_db_only(query).await
        };
        all.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let total = all.len() as u64;
        let start = ((page - 1) * page_size) as usize;
        let items = all
            .into_iter()
            .skip(start)
            .take(page_size as usize)
            .collect();
        (items, total)
    }
    async fn get_game_recommendations(
        &self,
        player_id: &str,
        limit: i32,
    ) -> Result<Vec<serde_json::Value>, String>;
    async fn get_similar_games(
        &self,
        game_id: &str,
        limit: i32,
    ) -> Result<Vec<serde_json::Value>, String>;
    async fn get_popular_games(&self, limit: i32) -> Result<Vec<serde_json::Value>, String>;
    async fn create(&self, game: Game) -> Result<Game, String>;
    async fn update(&self, game: Game) -> Result<Game, String>;
    async fn delete(&self, id: &str) -> Result<(), String>;
    /// Other catalog games with the same BGG id or the same name.
    async fn find_duplicates(&self, game_id: &str) -> Result<Vec<Game>, String>;
    /// Move contest links from `source_id` onto `target_id`, then delete the source game.
    async fn merge_into(&self, source_id: &str, target_id: &str) -> Result<Game, String>;
    /// Published player count and play time, plus average duration from approved club contests.
    async fn play_facts(&self, id: &str) -> Result<GamePlayFactsDto, String>;
}

fn json_opt_i32(v: &serde_json::Value, key: &str) -> Option<i32> {
    v.get(key).and_then(|n| {
        n.as_i64()
            .or_else(|| n.as_u64().map(|u| u as i64))
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| *n > 0)
    })
}

fn contest_minutes_from_row(row: &serde_json::Value) -> Option<i32> {
    let stored = json_opt_i32(row, "duration_minutes");
    let start = row
        .get("start")
        .and_then(|v| v.as_str())
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
    let stop = row
        .get("stop")
        .and_then(|v| v.as_str())
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
    let mins = match (start, stop) {
        (Some(start), Some(stop)) => effective_duration_minutes(stored, start, stop),
        _ => stored.unwrap_or(0),
    };
    (mins > 0).then_some(mins)
}

fn play_facts_from_row(row: &serde_json::Value) -> GamePlayFactsDto {
    GamePlayFactsDto {
        min_players: json_opt_i32(row, "min_players"),
        max_players: json_opt_i32(row, "max_players"),
        min_play_minutes: json_opt_i32(row, "min_play_minutes"),
        max_play_minutes: json_opt_i32(row, "max_play_minutes"),
        club_contest_count: 0,
        club_avg_duration_minutes: None,
        club_avg_players: None,
    }
}

impl GameRepositoryImpl {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            bgg_service: None,
            cache: None,
            ns: None,
            db_name: None,
        }
    }

    pub fn new_with_bgg(db: Db, bgg_service: BGGService) -> Self {
        Self {
            db,
            bgg_service: Some(bgg_service),
            cache: None,
            ns: None,
            db_name: None,
        }
    }

    pub fn new_with_cache(db: Db, cache: Arc<RedisCache>) -> Self {
        Self {
            db,
            bgg_service: None,
            cache: Some(cache),
            ns: None,
            db_name: None,
        }
    }

    pub fn new_with_bgg_and_cache(db: Db, bgg_service: BGGService, cache: Arc<RedisCache>) -> Self {
        Self {
            db,
            bgg_service: Some(bgg_service),
            cache: Some(cache),
            ns: None,
            db_name: None,
        }
    }

    /// For integration tests: ensure each query runs with the given NS/DB (scope isn't reliably persisted across WS connections).
    pub fn new_with_scope(db: Db, ns: String, db_name: String) -> Self {
        Self {
            db,
            bgg_service: None,
            cache: None,
            ns: Some(ns),
            db_name: Some(db_name),
        }
    }

    /// For production: BGG + cache + per-query NS/DB scope so reads/writes hit the expected database.
    pub fn new_with_bgg_and_cache_and_scope(
        db: Db,
        bgg_service: BGGService,
        cache: Arc<RedisCache>,
        ns: String,
        db_name: String,
    ) -> Self {
        Self {
            db,
            bgg_service: Some(bgg_service),
            cache: Some(cache),
            ns: Some(ns),
            db_name: Some(db_name),
        }
    }

    async fn ensure_scope(&self) {
        if let (Some(ref ns), Some(ref db_name)) = (&self.ns, &self.db_name) {
            let _ = self.db.use_ns(ns).use_db(db_name).await;
        }
    }

    fn query_with_scope(&self, core: &str) -> String {
        if let (Some(ref ns), Some(ref db_name)) = (&self.ns, &self.db_name) {
            let ns_ok = ns.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            let db_ok = db_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
            if ns_ok && db_ok {
                return format!("USE NS {}; USE DB {}; {}", ns, db_name, core);
            }
        }
        core.to_string()
    }

    fn scope_result_index(&self) -> usize {
        if self.ns.is_some() && self.db_name.is_some() {
            2
        } else {
            0
        }
    }

    fn bgg_ids_in_results(results: &[Game]) -> HashSet<i32> {
        results.iter().filter_map(|g| g.bgg_id).collect()
    }

    /// After DB search: fill from `bgg_catalog`, then live BGG API, up to 20 total.
    pub async fn search_fill_catalog_then_bgg(
        &self,
        query: &str,
        mut results: Vec<Game>,
    ) -> Vec<Game> {
        const MAX_RESULTS: usize = 20;
        if results.len() >= MAX_RESULTS {
            return results;
        }

        let mut taken = Self::bgg_ids_in_results(&results);

        self.ensure_scope().await;
        let remaining = MAX_RESULTS - results.len();
        let catalog_games = search_bgg_catalog(&self.db, query, remaining, &taken).await;
        let catalog_n = catalog_games.len();
        for g in catalog_games {
            if let Some(id) = g.bgg_id {
                taken.insert(id);
            }
            results.push(g);
        }

        log::debug!(
            "game_search tiers: bgg_catalog_added={} query_len={}",
            catalog_n,
            query.trim().len()
        );

        if results.len() < MAX_RESULTS && self.bgg_service.is_some() {
            if let Some(ref bgg_service) = self.bgg_service {
                if let Ok(bgg_results) = bgg_service.search_games(query).await {
                    for game in bgg_results {
                        if results.len() >= MAX_RESULTS {
                            break;
                        }
                        if let Some(id) = game.bgg_id {
                            if taken.contains(&id) {
                                continue;
                            }
                            taken.insert(id);
                        }
                        results.push(Game {
                            id: game.id,
                            rev: game.rev,
                            name: game.name,
                            year_published: game.year_published,
                            bgg_id: game.bgg_id,
                            description: game.description,
                            source: shared::models::game::GameSource::BGG,
                        });
                    }
                }
            }
        }
        results
    }

    async fn update_game_doc_by_key(
        &self,
        key: &str,
        doc: &serde_json::Value,
    ) -> Result<(), String> {
        self.ensure_scope().await;
        // Migration compatibility: depending on how the DB was imported, record id keys may be UUID-typed
        // (type::uuid("...")) or plain string keys. Try UUID first when possible, then string-key fallback.
        if uuid::Uuid::parse_str(key).is_ok() {
            let _ =
                self.db
                    .query(self.query_with_scope(
                        "UPDATE type::record('game', type::uuid($key)) MERGE $doc",
                    ))
                    .bind(("key", key.to_string()))
                    .bind(("doc", doc.clone()))
                    .await;
        }
        let res = self
            .db
            .query(self.query_with_scope("UPDATE type::record('game', $key) MERGE $doc"))
            .bind(("key", key.to_string()))
            .bind(("doc", doc.clone()))
            .await;
        res.map(|_| ())
            .map_err(|e| format!("Failed to update game: {}", e))
    }

    async fn delete_game_by_key(&self, key: &str) -> Result<(), String> {
        self.ensure_scope().await;
        if uuid::Uuid::parse_str(key).is_ok() {
            let _ = self
                .db
                .query(self.query_with_scope("DELETE type::record('game', type::uuid($key))"))
                .bind(("key", key.to_string()))
                .await;
        }
        let res = self
            .db
            .query(self.query_with_scope("DELETE type::record('game', $key)"))
            .bind(("key", key.to_string()))
            .await;
        res.map(|_| ())
            .map_err(|e| format!("Failed to delete game: {}", e))
    }

    async fn load_played_with_for_game(
        &self,
        game_key: &str,
    ) -> Result<Vec<(String, String)>, String> {
        self.ensure_scope().await;
        let sql = if uuid::Uuid::parse_str(game_key).is_ok() {
            "SELECT id, `in` FROM played_with WHERE `out` = type::record('game', type::uuid($key)) OR `out` = type::record('game', $key)"
        } else {
            "SELECT id, `in` FROM played_with WHERE `out` = type::record('game', $key)"
        };
        let mut res = self
            .db
            .query(sql)
            .bind(("key", game_key.to_string()))
            .await
            .map_err(|e| format!("Failed to load contest links for game: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        let mut edges = Vec::new();
        for row in rows {
            let edge_id = record_id_from_row(&row, None)
                .ok_or_else(|| "Contest link is missing an id".to_string())?;
            let contest_id = record_id_from_field(&row, "in")
                .ok_or_else(|| "Contest link is missing a contest id".to_string())?;
            edges.push((edge_id, contest_id));
        }
        Ok(edges)
    }

    async fn contest_has_game(&self, contest_key: &str, game_key: &str) -> Result<bool, String> {
        self.ensure_scope().await;
        let contest_match = if uuid::Uuid::parse_str(contest_key).is_ok() {
            "(`in` = type::record('contest', type::uuid($contest_key)) OR `in` = type::record('contest', $contest_key))"
        } else {
            "`in` = type::record('contest', $contest_key)"
        };
        let game_match = if uuid::Uuid::parse_str(game_key).is_ok() {
            "(`out` = type::record('game', type::uuid($game_key)) OR `out` = type::record('game', $game_key))"
        } else {
            "`out` = type::record('game', $game_key)"
        };
        let sql =
            format!("SELECT id FROM played_with WHERE {contest_match} AND {game_match} LIMIT 1");
        let mut res = self
            .db
            .query(sql)
            .bind(("contest_key", contest_key.to_string()))
            .bind(("game_key", game_key.to_string()))
            .await
            .map_err(|e| format!("Failed to check contest game link: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        Ok(!rows.is_empty())
    }

    async fn delete_played_with_edge(&self, edge_id: &str) -> Result<(), String> {
        let edge_key = record_id_to_key(edge_id, "played_with");
        if edge_key.is_empty() {
            return Err("Invalid contest link id".to_string());
        }
        self.ensure_scope().await;
        self.db
            .query("DELETE type::record('played_with', $key)")
            .bind(("key", edge_key))
            .await
            .map_err(|e| format!("Failed to delete contest link: {}", e))?;
        Ok(())
    }

    async fn repoint_played_with_edge(
        &self,
        edge_id: &str,
        target_key: &str,
    ) -> Result<(), String> {
        let edge_key = record_id_to_key(edge_id, "played_with");
        if edge_key.is_empty() {
            return Err("Invalid contest link id".to_string());
        }
        self.ensure_scope().await;
        let sql = if uuid::Uuid::parse_str(target_key).is_ok() {
            "UPDATE type::record('played_with', $edge_key) SET `out` = type::record('game', type::uuid($target_key))"
        } else {
            "UPDATE type::record('played_with', $edge_key) SET `out` = type::record('game', $target_key)"
        };
        self.db
            .query(sql)
            .bind(("edge_key", edge_key))
            .bind(("target_key", target_key.to_string()))
            .await
            .map_err(|e| format!("Failed to move contest link: {}", e))?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl GameRepository for GameRepositoryImpl {
    async fn find_by_id(&self, id: &str) -> Option<Game> {
        if let Some(ref cache) = self.cache {
            let cache_key = CacheKeys::game(id);
            if let Ok(Some(cached_game)) = cache.get::<Game>(&cache_key).await {
                log::debug!("Cache hit for game: {}", id);
                return Some(cached_game);
            }
        }

        let game = select_one_by_record_id_scoped(
            &self.db,
            "game",
            id,
            self.ns.as_deref(),
            self.db_name.as_deref(),
        )
        .await
        .and_then(|v| value_to_game(&v));
        if let Some(ref g) = game {
            if let Some(ref cache) = self.cache {
                let _ = cache
                    .set_with_ttl(&CacheKeys::game(id), g, CacheTTL::game())
                    .await;
            }
        }
        game
    }

    async fn find_all(&self) -> Vec<Game> {
        if let Some(ref cache) = self.cache {
            let cache_key = CacheKeys::game_list();
            if let Ok(Some(cached_games)) = cache.get::<Vec<Game>>(&cache_key).await {
                log::debug!("Cache hit for game list");
                return cached_games;
            }
        }

        self.ensure_scope().await;
        let mut res = match self.db.query("SELECT * FROM game").await {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        let games: Vec<Game> = rows.into_iter().filter_map(|v| value_to_game(&v)).collect();
        if let Some(ref cache) = self.cache {
            let _ = cache
                .set_with_ttl(&CacheKeys::game_list(), &games, CacheTTL::game_list())
                .await;
        }
        games
    }

    async fn browse(&self, query: &str, page: u32, page_size: u32) -> (Vec<Game>, u64) {
        let page = page.max(1);
        let page_size = page_size.clamp(1, 100);
        let start = ((page - 1) * page_size) as i64;
        let limit = page_size as i64;
        let q = query.trim().to_string();

        self.ensure_scope().await;

        let (count_sql, list_sql) = if q.is_empty() {
            (
                "SELECT count() AS c FROM game GROUP ALL".to_string(),
                "SELECT * FROM game ORDER BY name ASC LIMIT $limit START $start".to_string(),
            )
        } else {
            let filter = "string::contains(string::lowercase(name), string::lowercase($q)) \
                 OR (description != NONE AND string::contains(string::lowercase(description), string::lowercase($q))) \
                 OR (year_published != NONE AND string::contains(string::concat('', year_published), $q))";
            (
                format!("SELECT count() AS c FROM game WHERE {filter} GROUP ALL"),
                format!(
                    "SELECT * FROM game WHERE {filter} ORDER BY name ASC LIMIT $limit START $start"
                ),
            )
        };

        let total = match self.db.query(&count_sql).bind(("q", q.clone())).await {
            Ok(mut res) => {
                let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
                count_from_rows(&rows)
            }
            Err(e) => {
                log::error!("Failed to count games for browse: {}", e);
                0
            }
        };

        let mut res = match self
            .db
            .query(&list_sql)
            .bind(("q", q))
            .bind(("limit", limit))
            .bind(("start", start))
            .await
        {
            Ok(r) => r,
            Err(e) => {
                log::error!("Failed to browse games: {}", e);
                return (Vec::new(), total);
            }
        };
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        let games: Vec<Game> = rows.into_iter().filter_map(|v| value_to_game(&v)).collect();
        (games, total)
    }

    async fn search(&self, query: &str) -> Vec<Game> {
        if let Some(ref cache) = self.cache {
            let cache_key = CacheKeys::game_search(query);
            if let Ok(Some(cached_games)) = cache.get::<Vec<Game>>(&cache_key).await {
                log::debug!("Cache hit for game search: {}", query);
                return cached_games;
            }
        }

        let max_results = 20i64;
        let mut results = Vec::new();
        let q_owned = query.to_string();

        self.ensure_scope().await;
        let mut res = match self.db
            .query("SELECT * FROM game WHERE string::contains(string::lowercase(name), string::lowercase($q)) LIMIT $limit")
            .bind(("q", q_owned.clone()))
            .bind(("limit", max_results))
            .await
        {
            Ok(r) => r,
            Err(e) => {
                log::error!("Failed to search games by name: {}", e);
                return self.search_fill_catalog_then_bgg(query, results).await;
            }
        };
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        results.extend(rows.into_iter().filter_map(|v| value_to_game(&v)));

        if results.len() < max_results as usize {
            let remaining = max_results - results.len() as i64;
            let mut res2 = match self.db
                .query("SELECT * FROM game WHERE description != NONE AND string::contains(string::lowercase(description), string::lowercase($q)) LIMIT $limit")
                .bind(("q", q_owned.clone()))
                .bind(("limit", remaining))
                .await
            {
                Ok(r) => r,
                Err(_) => return self.search_fill_catalog_then_bgg(query, results).await,
            };
            let rows2: Vec<serde_json::Value> = res2.take(0).unwrap_or_default();
            for v in rows2 {
                if let Some(g) = value_to_game(&v) {
                    if !results.iter().any(|x| x.id == g.id) {
                        results.push(g);
                    }
                }
            }
        }

        let out = self.search_fill_catalog_then_bgg(query, results).await;
        if let Some(ref cache) = self.cache {
            let _ = cache
                .set_with_ttl(
                    &CacheKeys::game_search(query),
                    &out,
                    CacheTTL::game_search(),
                )
                .await;
        }
        out
    }

    async fn get_game_recommendations(
        &self,
        player_id: &str,
        limit: i32,
    ) -> Result<Vec<serde_json::Value>, String> {
        log::info!("🔍 Getting game recommendations for player: {}", player_id);
        self.ensure_scope().await;
        let player_key = record_id_to_key(player_id, "player");
        if player_key.is_empty() {
            return Err("Invalid player id".to_string());
        }
        let lim = limit.clamp(1, 50) as i64;
        let sql = self.query_with_scope(
            r#"SELECT string::replace(string::concat(pw.out), '`', '') AS game_id,
                      g.name AS game_name,
                      count() AS play_count
               FROM played_with pw
               JOIN game g ON pw.out = g.id
               WHERE pw.out NOT IN (
                   SELECT VALUE sub.out
                   FROM resulted_in sub_ri
                   JOIN played_with sub ON sub_ri.in = sub.in
                   WHERE sub_ri.out = type::record('player', $player_key)
               )
               GROUP BY pw.out, g.name
               ORDER BY play_count DESC
               LIMIT $lim"#,
        );
        let mut res = self
            .db
            .query(&sql)
            .bind(("player_key", player_key))
            .bind(("lim", lim))
            .await
            .map_err(|e| format!("game recommendations: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        Ok(rows
            .into_iter()
            .map(|row| {
                let name = row
                    .get("game_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown game");
                let score = row
                    .get("play_count")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as f64;
                serde_json::json!({
                    "game_id": row.get("game_id").cloned().unwrap_or(serde_json::Value::Null),
                    "game_name": name,
                    "name": name,
                    "reason": "Popular on STG — you have not logged a contest with this game yet",
                    "score": score,
                })
            })
            .collect())
    }

    async fn get_similar_games(
        &self,
        game_id: &str,
        limit: i32,
    ) -> Result<Vec<serde_json::Value>, String> {
        log::info!("🔍 Getting similar games for game: {}", game_id);
        self.ensure_scope().await;
        let game_key = record_id_to_key(game_id, "game");
        if game_key.is_empty() {
            return Err("Invalid game id".to_string());
        }
        let lim = limit.clamp(1, 50) as i64;
        let sql = if uuid::Uuid::parse_str(&game_key).is_ok() {
            self.query_with_scope(
                r#"SELECT string::replace(string::concat(pw2.out), '`', '') AS game_id,
                          g.name AS game_name,
                          count() AS co_occurrence
                   FROM played_with pw1
                   JOIN played_with pw2 ON pw1.in = pw2.in AND pw1.out != pw2.out
                   JOIN game g ON pw2.out = g.id
                   WHERE pw1.out = type::record('game', type::uuid($game_key))
                   GROUP BY pw2.out, g.name
                   ORDER BY co_occurrence DESC
                   LIMIT $lim"#,
            )
        } else {
            self.query_with_scope(
                r#"SELECT string::replace(string::concat(pw2.out), '`', '') AS game_id,
                          g.name AS game_name,
                          count() AS co_occurrence
                   FROM played_with pw1
                   JOIN played_with pw2 ON pw1.in = pw2.in AND pw1.out != pw2.out
                   JOIN game g ON pw2.out = g.id
                   WHERE pw1.out = type::record('game', $game_key)
                   GROUP BY pw2.out, g.name
                   ORDER BY co_occurrence DESC
                   LIMIT $lim"#,
            )
        };
        let mut res = self
            .db
            .query(&sql)
            .bind(("game_key", game_key))
            .bind(("lim", lim))
            .await
            .map_err(|e| format!("similar games: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        Ok(rows
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "game_id": row.get("game_id").cloned().unwrap_or(serde_json::Value::Null),
                    "game_name": row.get("game_name").cloned().unwrap_or(serde_json::json!("Unknown game")),
                    "similarity_score": row.get("co_occurrence").cloned().unwrap_or(serde_json::json!(0)),
                })
            })
            .collect())
    }

    async fn get_popular_games(&self, limit: i32) -> Result<Vec<serde_json::Value>, String> {
        log::info!("🔍 Getting popular games");
        self.ensure_scope().await;
        let lim = limit.clamp(1, 50) as i64;
        let sql = self.query_with_scope(
            r#"SELECT string::replace(string::concat(pw.out), '`', '') AS game_id,
                      g.name AS game_name,
                      count() AS play_count
               FROM played_with pw
               JOIN game g ON pw.out = g.id
               GROUP BY pw.out, g.name
               ORDER BY play_count DESC
               LIMIT $lim"#,
        );
        let mut res = self
            .db
            .query(&sql)
            .bind(("lim", lim))
            .await
            .map_err(|e| format!("popular games: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        Ok(rows
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "game_id": row.get("game_id").cloned().unwrap_or(serde_json::Value::Null),
                    "game_name": row.get("game_name").cloned().unwrap_or(serde_json::json!("Unknown game")),
                    "play_count": row.get("play_count").cloned().unwrap_or(serde_json::json!(0)),
                })
            })
            .collect())
    }

    async fn search_dto(&self, query: &str) -> Vec<GameDto> {
        self.search(query)
            .await
            .into_iter()
            .map(|g| GameDto::from(&g))
            .collect()
    }

    async fn search_db_only(&self, query: &str) -> Vec<Game> {
        let q_owned = query.to_string();
        let mut res = match self.db
            .query("SELECT * FROM game WHERE string::contains(string::lowercase(name), string::lowercase($q)) LIMIT 20")
            .bind(("q", q_owned.clone()))
            .await
        {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        let mut results: Vec<Game> = rows.into_iter().filter_map(|v| value_to_game(&v)).collect();
        if results.len() < 20 {
            let mut res2 = match self.db
                .query("SELECT * FROM game WHERE description != NONE AND string::contains(string::lowercase(description), string::lowercase($q)) LIMIT $limit")
                .bind(("q", q_owned))
                .bind(("limit", 20 - results.len() as i64))
                .await
            {
                Ok(r) => r,
                Err(_) => return results,
            };
            let rows2: Vec<serde_json::Value> = res2.take(0).unwrap_or_default();
            for v in rows2 {
                if let Some(g) = value_to_game(&v) {
                    if !results.iter().any(|x| x.id == g.id) {
                        results.push(g);
                    }
                }
            }
        }
        results
    }

    async fn search_db_only_dto(&self, query: &str) -> Vec<GameDto> {
        self.search_db_only(query)
            .await
            .into_iter()
            .map(|g| GameDto::from(&g))
            .collect()
    }

    async fn create(&self, game: Game) -> Result<Game, String> {
        self.ensure_scope().await;
        if let Some(bgg_id) = game.bgg_id {
            if let Ok(mut res) = self
                .db
                .query(self.query_with_scope("SELECT * FROM game WHERE bgg_id = $bgg_id LIMIT 1"))
                .bind(("bgg_id", bgg_id))
                .await
            {
                let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
                if let Some(v) = rows.into_iter().next() {
                    if let Some(existing) = value_to_game(&v) {
                        return Ok(existing);
                    }
                }
            }
        }

        // Use UUID-typed record ids when possible; backend is compatible with string-key migrations too.
        let key = uuid::Uuid::new_v4().to_string();
        // For option<T> fields, omit when None so Surreal gets NONE (not NULL) under SCHEMAFULL.
        let mut doc = serde_json::Map::new();
        doc.insert("name".to_string(), serde_json::Value::String(game.name));
        if let Some(v) = game.year_published {
            doc.insert("year_published".to_string(), serde_json::Value::from(v));
        }
        if let Some(v) = game.bgg_id {
            doc.insert("bgg_id".to_string(), serde_json::Value::from(v));
        }
        if let Some(v) = game.description {
            doc.insert("description".to_string(), serde_json::Value::String(v));
        }
        let doc = serde_json::Value::Object(doc);
        self.ensure_scope().await;
        let mut res =
            self.db
                .query(self.query_with_scope(
                    "CREATE type::record('game', $key) CONTENT $doc RETURN AFTER",
                ))
                .bind(("key", key.clone()))
                .bind(("doc", doc))
                .await
                .map_err(|e| format!("Failed to create game: {}", e))?;
        let rows: Vec<serde_json::Value> = res
            .take(self.scope_result_index())
            .map_err(|e| format!("Failed to parse created game: {}", e))?;
        let created_game = rows
            .into_iter()
            .next()
            .and_then(|v| value_to_game(&v))
            .ok_or_else(|| "Game CREATE returned no record".to_string())?;
        if let Some(ref cache) = self.cache {
            let _ = cache.delete(&CacheKeys::game(&created_game.id)).await;
            let _ = cache.delete(&CacheKeys::game_list()).await;
            let _ = cache.invalidate_pattern("games:search:").await;
        }
        Ok(created_game)
    }

    async fn update(&self, game: Game) -> Result<Game, String> {
        let key = game
            .id
            .trim_start_matches("game/")
            .trim_start_matches("game:")
            .to_string();
        self.ensure_scope().await;
        // Omit option fields when None (avoid NULL under SCHEMAFULL option<T>).
        let mut doc = serde_json::Map::new();
        doc.insert(
            "name".to_string(),
            serde_json::Value::String(game.name.clone()),
        );
        if let Some(v) = game.year_published {
            doc.insert("year_published".to_string(), serde_json::Value::from(v));
        }
        if let Some(v) = game.bgg_id {
            doc.insert("bgg_id".to_string(), serde_json::Value::from(v));
        }
        if let Some(ref v) = game.description {
            doc.insert(
                "description".to_string(),
                serde_json::Value::String(v.clone()),
            );
        }
        let doc = serde_json::Value::Object(doc);
        self.update_game_doc_by_key(&key, &doc).await?;
        if let Some(ref cache) = self.cache {
            let _ = cache.delete(&CacheKeys::game(&game.id)).await;
            let _ = cache.delete(&CacheKeys::game_list()).await;
            let _ = cache.invalidate_pattern("games:search:").await;
        }
        Ok(game)
    }

    async fn delete(&self, id: &str) -> Result<(), String> {
        let key = id
            .trim_start_matches("game/")
            .trim_start_matches("game:")
            .to_string();
        self.ensure_scope().await;
        self.delete_game_by_key(&key).await?;
        if let Some(ref cache) = self.cache {
            let _ = cache.delete(&CacheKeys::game(id)).await;
            let _ = cache.delete(&CacheKeys::game_list()).await;
            let _ = cache.invalidate_pattern("games:search:").await;
        }
        Ok(())
    }

    async fn find_duplicates(&self, game_id: &str) -> Result<Vec<Game>, String> {
        let game = self
            .find_by_id(game_id)
            .await
            .ok_or_else(|| "Game not found".to_string())?;
        self.ensure_scope().await;
        let mut res = self
            .db
            .query(
                "SELECT * FROM game WHERE string::lowercase(name) = string::lowercase($name) OR ($bgg_id != NONE AND bgg_id = $bgg_id)",
            )
            .bind(("name", game.name.clone()))
            .bind(("bgg_id", game.bgg_id))
            .await
            .map_err(|e| format!("Failed to find duplicate games: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        let source_key = record_id_to_key(&game.id, "game");
        Ok(rows
            .into_iter()
            .filter_map(|v| value_to_game(&v))
            .filter(|candidate| record_id_to_key(&candidate.id, "game") != source_key)
            .collect())
    }

    async fn merge_into(&self, source_id: &str, target_id: &str) -> Result<Game, String> {
        let source = self
            .find_by_id(source_id)
            .await
            .ok_or_else(|| "Source game not found".to_string())?;
        let target = self
            .find_by_id(target_id)
            .await
            .ok_or_else(|| "Target game not found".to_string())?;
        let source_key = record_id_to_key(&source.id, "game");
        let target_key = record_id_to_key(&target.id, "game");
        if source_key.is_empty() || target_key.is_empty() {
            return Err("Invalid game id".to_string());
        }
        if source_key == target_key {
            return Err("Cannot merge a game into itself".to_string());
        }

        let edges = self.load_played_with_for_game(&source_key).await?;
        for (edge_id, contest_id) in edges {
            let contest_key = record_id_to_key(&contest_id, "contest");
            if contest_key.is_empty() {
                return Err("Contest link is missing a contest id".to_string());
            }
            if self.contest_has_game(&contest_key, &target_key).await? {
                self.delete_played_with_edge(&edge_id).await?;
            } else {
                self.repoint_played_with_edge(&edge_id, &target_key).await?;
            }
        }

        self.delete(&source.id).await?;
        if let Some(ref cache) = self.cache {
            let _ = cache.delete(&CacheKeys::game(&target.id)).await;
            let _ = cache.delete(&CacheKeys::game_list()).await;
            let _ = cache.invalidate_pattern("games:search:").await;
        }
        self.find_by_id(&target.id)
            .await
            .ok_or_else(|| "Target game not found after merge".to_string())
    }

    async fn play_facts(&self, id: &str) -> Result<GamePlayFactsDto, String> {
        GameRepositoryImpl::play_facts(self, id).await
    }
}

impl GameRepositoryImpl {
    async fn load_game_play_row(&self, key: &str) -> Result<Option<serde_json::Value>, String> {
        self.ensure_scope().await;
        let sql = if uuid::Uuid::parse_str(key).is_ok() {
            "SELECT bgg_id, min_players, max_players, min_play_minutes, max_play_minutes, play_facts_fetched_at FROM type::record('game', type::uuid($key))"
        } else {
            "SELECT bgg_id, min_players, max_players, min_play_minutes, max_play_minutes, play_facts_fetched_at FROM type::record('game', $key)"
        };
        let mut res = self
            .db
            .query(sql)
            .bind(("key", key.to_string()))
            .await
            .map_err(|e| format!("Failed to load game play facts: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        if rows.is_empty() && uuid::Uuid::parse_str(key).is_ok() {
            let mut fallback = self
                .db
                .query("SELECT bgg_id, min_players, max_players, min_play_minutes, max_play_minutes, play_facts_fetched_at FROM type::record('game', $key)")
                .bind(("key", key.to_string()))
                .await
                .map_err(|e| format!("Failed to load game play facts: {}", e))?;
            let fallback_rows: Vec<serde_json::Value> = fallback.take(0).unwrap_or_default();
            return Ok(fallback_rows.into_iter().next());
        }
        Ok(rows.into_iter().next())
    }

    async fn store_bgg_play_facts(
        &self,
        key: &str,
        facts: &crate::third_party::bgg::games::BggPlayFacts,
    ) -> Result<(), String> {
        let mut doc = serde_json::Map::new();
        if let Some(v) = facts.min_players {
            doc.insert("min_players".to_string(), serde_json::Value::from(v));
        }
        if let Some(v) = facts.max_players {
            doc.insert("max_players".to_string(), serde_json::Value::from(v));
        }
        if let Some(v) = facts.min_play_minutes {
            doc.insert("min_play_minutes".to_string(), serde_json::Value::from(v));
        }
        if let Some(v) = facts.max_play_minutes {
            doc.insert("max_play_minutes".to_string(), serde_json::Value::from(v));
        }
        self.update_game_doc_by_key(key, &serde_json::Value::Object(doc))
            .await?;
        self.ensure_scope().await;
        let sql = if uuid::Uuid::parse_str(key).is_ok() {
            "UPDATE type::record('game', type::uuid($key)) SET play_facts_fetched_at = time::now()"
        } else {
            "UPDATE type::record('game', $key) SET play_facts_fetched_at = time::now()"
        };
        self.db
            .query(sql)
            .bind(("key", key.to_string()))
            .await
            .map_err(|e| format!("Failed to mark play facts fetched: {}", e))?;
        if uuid::Uuid::parse_str(key).is_ok() {
            let _ = self
                .db
                .query("UPDATE type::record('game', $key) SET play_facts_fetched_at = time::now()")
                .bind(("key", key.to_string()))
                .await;
        }
        Ok(())
    }

    async fn club_duration_for_game(
        &self,
        key: &str,
    ) -> Result<(u32, Option<i32>, Option<f64>), String> {
        self.ensure_scope().await;
        let sql = if uuid::Uuid::parse_str(key).is_ok() {
            "SELECT id, duration_minutes, start, stop FROM contest WHERE id IN (SELECT VALUE `in` FROM played_with WHERE `out` = type::record('game', type::uuid($key)) OR `out` = type::record('game', $key)) AND (moderation_status = 'approved' OR moderation_status = NONE)"
        } else {
            "SELECT id, duration_minutes, start, stop FROM contest WHERE id IN (SELECT VALUE `in` FROM played_with WHERE `out` = type::record('game', $key)) AND (moderation_status = 'approved' OR moderation_status = NONE)"
        };
        let mut res = self
            .db
            .query(sql)
            .bind(("key", key.to_string()))
            .await
            .map_err(|e| format!("Failed to load club duration: {}", e))?;
        let rows: Vec<serde_json::Value> = res.take(0).unwrap_or_default();
        let durations: Vec<i32> = rows.iter().filter_map(contest_minutes_from_row).collect();
        let count = durations.len() as u32;
        let avg = if durations.is_empty() {
            None
        } else {
            let sum: i64 = durations.iter().map(|n| *n as i64).sum();
            Some(((sum as f64) / (durations.len() as f64)).round() as i32)
        };

        let contest_ids: Vec<surrealdb::types::RecordId> = rows
            .iter()
            .filter_map(|row| {
                crate::surreal_helpers::record_id_from_row(row, Some("contest")).map(|id| {
                    let key = record_id_to_key(&id, "contest");
                    surrealdb::types::RecordId::new("contest", key.as_str())
                })
            })
            .collect();
        let avg_players = if contest_ids.is_empty() {
            None
        } else {
            let mut player_res = self
                .db
                .query("SELECT `in` AS contest_id, count() AS n FROM resulted_in WHERE `in` IN $ids GROUP BY `in`")
                .bind(("ids", contest_ids))
                .await
                .map_err(|e| format!("Failed to load club table size: {}", e))?;
            let player_rows: Vec<serde_json::Value> = player_res.take(0).unwrap_or_default();
            let sizes: Vec<f64> = player_rows
                .iter()
                .filter_map(|row| {
                    row.get("n")
                        .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64)))
                        .filter(|n| *n > 0.0)
                })
                .collect();
            if sizes.is_empty() {
                None
            } else {
                Some(sizes.iter().sum::<f64>() / sizes.len() as f64)
            }
        };
        Ok((count, avg, avg_players))
    }

    pub async fn play_facts(&self, id: &str) -> Result<GamePlayFactsDto, String> {
        let game = self
            .find_by_id(id)
            .await
            .ok_or_else(|| "Game not found".to_string())?;
        let key = record_id_to_key(&game.id, "game");
        let row = self.load_game_play_row(&key).await?;
        let mut facts = row.as_ref().map(play_facts_from_row).unwrap_or_default();

        let already_fetched = row
            .as_ref()
            .and_then(|row| row.get("play_facts_fetched_at"))
            .is_some_and(|v| !v.is_null());
        let missing_published = facts.min_players.is_none()
            && facts.max_players.is_none()
            && facts.min_play_minutes.is_none()
            && facts.max_play_minutes.is_none();

        if missing_published && !already_fetched {
            if let (Some(bgg_id), Some(bgg)) = (game.bgg_id, self.bgg_service.as_ref()) {
                match bgg.fetch_play_facts(bgg_id).await {
                    Ok(published) => {
                        if let Err(e) = self.store_bgg_play_facts(&key, &published).await {
                            log::warn!("Failed to cache BGG play facts for {}: {}", game.id, e);
                        }
                        facts.min_players = published.min_players;
                        facts.max_players = published.max_players;
                        facts.min_play_minutes = published.min_play_minutes;
                        facts.max_play_minutes = published.max_play_minutes;
                    }
                    Err(e) => {
                        log::warn!("BGG play facts unavailable for {} ({}): {}", game.name, bgg_id, e);
                    }
                }
            }
        }

        let (count, avg, avg_players) = self.club_duration_for_game(&key).await?;
        facts.club_contest_count = count;
        facts.club_avg_duration_minutes = avg;
        facts.club_avg_players = avg_players;
        Ok(facts)
    }
}
