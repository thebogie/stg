use chrono::{DateTime, Utc};
use serde_json::Value;
use shared::dto::ratings::{
    PlayerRatingDto, PlayerRatingHistoryPointDto, RatingLeaderboardEntryDto, RatingPredictDto,
    RatingPredictPlayerDto, RatingScope,
};
use shared::{Result, SharedError};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use super::base_game::{resolve_contest_base_game, BaseGameResolution};
use super::openskill::{
    inflate_sigma_for_inactivity, predict_draw, predict_win, rate_ffa, Rating, SIGMA,
};
use super::repository::{datetime_field, RatingsRepository};

#[derive(Clone)]
pub struct RatingsUsecase {
    repo: RatingsRepository,
    rebuild_status: Arc<Mutex<RatingsRebuildStatus>>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RatingsRebuildStatus {
    pub running: bool,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub current_period: Option<String>,
    pub processed_periods: u32,
    pub total_periods: u32,
    pub last_error: Option<String>,
    pub last_completed_run: Option<super::repository::RatingsRebuildRun>,
}

#[derive(Clone)]
struct PlayerGameState {
    rating: Rating,
    games_played: i32,
    last_played_at: Option<String>,
}

impl RatingsUsecase {
    pub fn new(repo: RatingsRepository) -> Self {
        Self {
            repo,
            rebuild_status: Arc::new(Mutex::new(RatingsRebuildStatus {
                running: false,
                started_at: None,
                finished_at: None,
                current_period: None,
                processed_periods: 0,
                total_periods: 0,
                last_error: None,
                last_completed_run: None,
            })),
        }
    }

    pub fn rebuild_status(&self) -> RatingsRebuildStatus {
        self.rebuild_status.lock().unwrap().clone()
    }

    pub async fn rebuild_status_with_last_completed(&self) -> RatingsRebuildStatus {
        let mut st = self.rebuild_status();
        if let Ok(last) = self.repo.get_last_completed_rebuild_run().await {
            st.last_completed_run = last;
        }
        st
    }

    pub async fn recalculate_all_historical_ratings(&self) -> Result<()> {
        let started_at = Utc::now().to_rfc3339();
        let mut run_id: Option<String> = None;
        {
            let mut st = self.rebuild_status.lock().unwrap();
            if st.running {
                return Err(SharedError::BadRequest(
                    "Ratings rebuild already running".into(),
                ));
            }
            st.running = true;
            st.started_at = Some(started_at.clone());
            st.finished_at = None;
            st.current_period = None;
            st.processed_periods = 0;
            st.total_periods = 0;
            st.last_error = None;
        }

        let result: Result<()> = async {
            match self.repo.create_rebuild_run(&started_at).await {
                Ok(id) => run_id = Some(id),
                Err(e) => log::warn!("Unable to persist rebuild run start: {}", e),
            }

            self.repo.clear_all_ratings().await?;
            let contests = self.repo.get_approved_contests_sorted().await?;
            let total = contests.len() as u32;
            {
                let mut st = self.rebuild_status.lock().unwrap();
                st.total_periods = total;
            }

            let mut states: HashMap<(String, String), PlayerGameState> = HashMap::new();
            for (idx, contest) in contests.iter().enumerate() {
                let cid = contest_id(contest);
                {
                    let mut st = self.rebuild_status.lock().unwrap();
                    st.current_period = Some(cid.clone());
                    st.processed_periods = idx as u32;
                }
                if let Some(rid) = run_id.as_deref() {
                    let _ = self
                        .repo
                        .update_rebuild_run_progress(rid, Some(&cid), idx as u32, total, None)
                        .await;
                }
                if let Err(e) = self.apply_contest_in_memory(contest, &mut states, true).await {
                    log::warn!("Skipping contest {} during rebuild: {}", cid, e);
                }
            }

            let now = Utc::now().to_rfc3339();
            for ((player_id, scope_id), state) in states {
                let inflated = inflate_state(&state, None);
                self.repo
                    .upsert_latest_openskill(
                        &player_id,
                        &scope_id,
                        inflated.mu,
                        inflated.sigma,
                        inflated.ordinal(),
                        inflated.display_rating(),
                        state.games_played,
                        state.last_played_at.as_deref().unwrap_or(&now),
                        &now,
                    )
                    .await?;
            }
            Ok(())
        }
        .await;

        let finished_at = Utc::now().to_rfc3339();
        {
            let mut st = self.rebuild_status.lock().unwrap();
            st.running = false;
            st.finished_at = Some(finished_at.clone());
            st.current_period = None;
            if result.is_ok() {
                st.processed_periods = st.total_periods;
            }
            if let Err(ref e) = result {
                st.last_error = Some(e.to_string());
            }
        }
        if let Some(rid) = run_id.as_deref() {
            let st = self.rebuild_status.lock().unwrap().clone();
            let _ = self
                .repo
                .finish_rebuild_run(rid, &finished_at, st.last_error.as_deref())
                .await;
        }
        result
    }

    pub async fn recompute_month(&self, _period: Option<String>) -> Result<()> {
        self.recalculate_all_historical_ratings().await
    }

    pub async fn recompute_month_with_history(&self, period: Option<String>) -> Result<()> {
        self.recompute_month(period).await
    }

    pub async fn on_contest_approved(&self, contest_id: &str) -> Result<()> {
        if self.repo.contest_already_rated(contest_id).await? {
            return Ok(());
        }
        let Some((start, status)) = self.repo.get_contest_start_and_status(contest_id).await? else {
            return Ok(());
        };
        if !is_approved_status(&status) {
            return Ok(());
        }
        let games = self.repo.get_contest_games(contest_id).await?;
        match resolve_contest_base_game(&self.repo.db, &games).await? {
            BaseGameResolution::Skip { reason } => {
                log::info!("Contest {} skipped for ratings: {}", contest_id, reason);
                Ok(())
            }
            BaseGameResolution::Game { scope_id } => {
                if self
                    .repo
                    .has_later_rated_contest(&scope_id, &start, contest_id)
                    .await?
                {
                    self.rebuild_game(&scope_id).await
                } else {
                    self.apply_contest_from_db(contest_id, &scope_id, &start)
                        .await
                }
            }
        }
    }

    pub async fn on_contest_removed_from_ratings(&self, contest_id: &str) -> Result<()> {
        let games = self.repo.get_contest_games(contest_id).await.unwrap_or_default();
        match resolve_contest_base_game(&self.repo.db, &games).await {
            Ok(BaseGameResolution::Game { scope_id }) => self.rebuild_game(&scope_id).await,
            _ => {
                // Contest edges may already be gone; rebuild every game that still has this contest in history.
                self.rebuild_games_for_contest_history(contest_id).await
            }
        }
    }

    pub async fn on_approved_contest_edited(
        &self,
        contest_id: &str,
        previous_scope: Option<String>,
    ) -> Result<()> {
        if let Some(scope) = previous_scope {
            self.rebuild_game(&scope).await?;
        }
        let games = self.repo.get_contest_games(contest_id).await?;
        if let Ok(BaseGameResolution::Game { scope_id }) =
            resolve_contest_base_game(&self.repo.db, &games).await
        {
            self.rebuild_game(&scope_id).await?;
        }
        Ok(())
    }

    pub async fn resolve_contest_scope(&self, contest_id: &str) -> Result<Option<String>> {
        let games = self.repo.get_contest_games(contest_id).await?;
        match resolve_contest_base_game(&self.repo.db, &games).await? {
            BaseGameResolution::Game { scope_id } => Ok(Some(scope_id)),
            BaseGameResolution::Skip { .. } => Ok(None),
        }
    }

    /// After two catalog games are merged, drop ratings for the removed game and rebuild the survivor.
    pub async fn rebuild_after_game_merge(&self, source_id: &str, target_id: &str) -> Result<()> {
        self.repo.clear_game_ratings(source_id).await?;
        self.rebuild_game(target_id).await
    }

    pub async fn rebuild_game(&self, scope_id: &str) -> Result<()> {
        self.repo.clear_game_ratings(scope_id).await?;
        let contests = self.repo.get_approved_contests_sorted().await?;
        let mut states: HashMap<(String, String), PlayerGameState> = HashMap::new();
        for contest in &contests {
            let cid = contest_id(contest);
            let games = self.repo.get_contest_games(&cid).await?;
            match resolve_contest_base_game(&self.repo.db, &games).await? {
                BaseGameResolution::Game { scope_id: sid } if sid == scope_id => {
                    if let Err(e) = self.apply_contest_in_memory(contest, &mut states, true).await {
                        log::warn!("Skipping contest {} while rebuilding {}: {}", cid, scope_id, e);
                    }
                }
                _ => {}
            }
        }
        let now = Utc::now().to_rfc3339();
        for ((player_id, sid), state) in states {
            if sid != scope_id {
                continue;
            }
            self.repo
                .upsert_latest_openskill(
                    &player_id,
                    &sid,
                    state.rating.mu,
                    state.rating.sigma,
                    state.rating.ordinal(),
                    state.rating.display_rating(),
                    state.games_played,
                    state.last_played_at.as_deref().unwrap_or(&now),
                    &now,
                )
                .await?;
        }
        Ok(())
    }

    async fn rebuild_games_for_contest_history(&self, contest_id: &str) -> Result<()> {
        let mut res = self
            .repo
            .db
            .query("SELECT scope_id FROM rating_history WHERE contest_id = $contest_id")
            .bind(("contest_id", contest_id.to_string()))
            .await
            .map_err(|e| SharedError::Database(format!("Failed to find rated scopes: {}", e)))?;
        let rows: Vec<Value> = res.take(0).unwrap_or_default();
        let mut scopes = HashSet::new();
        for row in rows {
            if let Some(sid) = row.get("scope_id").and_then(|v| v.as_str()) {
                scopes.insert(sid.to_string());
            }
        }
        for scope in scopes {
            self.rebuild_game(&scope).await?;
        }
        Ok(())
    }

    async fn apply_contest_from_db(
        &self,
        contest_id: &str,
        scope_id: &str,
        start: &str,
    ) -> Result<()> {
        let results = self.repo.get_contest_results(contest_id).await?;
        let placed: Vec<(String, usize)> = results
            .into_iter()
            .filter_map(|(pid, place)| place.filter(|p| *p > 0).map(|p| (pid, p as usize)))
            .collect();
        if placed.len() < 2 {
            log::info!("Contest {} skipped: fewer than 2 placed players", contest_id);
            return Ok(());
        }

        let mut ratings = Vec::new();
        let mut ranks = Vec::new();
        let mut priors = Vec::new();
        for (pid, place) in &placed {
            let prior = self.load_player_game_state(pid, scope_id).await?;
            let inflated = inflate_rating(prior.rating, prior.last_played_at.as_deref(), Some(start));
            ratings.push(inflated);
            ranks.push(*place);
            priors.push(prior);
        }
        let updated = rate_ffa(&ratings, &ranks);
        let now = Utc::now().to_rfc3339();
        for (i, (pid, _)) in placed.iter().enumerate() {
            let games_played = priors[i].games_played.saturating_add(1);
            let next = updated[i];
            self.repo
                .insert_history_openskill(
                    pid,
                    scope_id,
                    contest_id,
                    start,
                    next.mu,
                    next.sigma,
                    next.ordinal(),
                    next.display_rating(),
                    &now,
                )
                .await?;
            self.repo
                .upsert_latest_openskill(
                    pid,
                    scope_id,
                    next.mu,
                    next.sigma,
                    next.ordinal(),
                    next.display_rating(),
                    games_played,
                    start,
                    &now,
                )
                .await?;
        }
        Ok(())
    }

    async fn apply_contest_in_memory(
        &self,
        contest: &Value,
        states: &mut HashMap<(String, String), PlayerGameState>,
        write_history: bool,
    ) -> Result<()> {
        let cid = contest_id(contest);
        let start = datetime_field(contest, "start").unwrap_or_else(|| Utc::now().to_rfc3339());
        let games = self.repo.get_contest_games(&cid).await?;
        let scope_id = match resolve_contest_base_game(&self.repo.db, &games).await? {
            BaseGameResolution::Game { scope_id } => scope_id,
            BaseGameResolution::Skip { reason } => {
                log::info!("Contest {} skipped for ratings: {}", cid, reason);
                return Ok(());
            }
        };
        let results = self.repo.get_contest_results(&cid).await?;
        let placed: Vec<(String, usize)> = results
            .into_iter()
            .filter_map(|(pid, place)| place.filter(|p| *p > 0).map(|p| (pid, p as usize)))
            .collect();
        if placed.len() < 2 {
            return Ok(());
        }

        let mut ratings = Vec::new();
        let mut ranks = Vec::new();
        for (pid, place) in &placed {
            let key = (pid.clone(), scope_id.clone());
            let prior = states.get(&key).cloned().unwrap_or(PlayerGameState {
                rating: Rating::default(),
                games_played: 0,
                last_played_at: None,
            });
            ratings.push(inflate_rating(
                prior.rating,
                prior.last_played_at.as_deref(),
                Some(&start),
            ));
            ranks.push(*place);
        }
        let updated = rate_ffa(&ratings, &ranks);
        let now = Utc::now().to_rfc3339();
        for (i, (pid, _)) in placed.iter().enumerate() {
            let key = (pid.clone(), scope_id.clone());
            let games_played = states
                .get(&key)
                .map(|s| s.games_played)
                .unwrap_or(0)
                .saturating_add(1);
            let next = updated[i];
            if write_history {
                self.repo
                    .insert_history_openskill(
                        pid,
                        &scope_id,
                        &cid,
                        &start,
                        next.mu,
                        next.sigma,
                        next.ordinal(),
                        next.display_rating(),
                        &now,
                    )
                    .await?;
            }
            states.insert(
                key,
                PlayerGameState {
                    rating: next,
                    games_played,
                    last_played_at: Some(start.clone()),
                },
            );
        }
        Ok(())
    }

    async fn load_player_game_state(
        &self,
        player_id: &str,
        scope_id: &str,
    ) -> Result<PlayerGameState> {
        if let Some(row) = self
            .repo
            .get_latest_rating("game", Some(scope_id), player_id)
            .await?
        {
            let mu = row.get("mu").and_then(|v| v.as_f64()).unwrap_or(Rating::default().mu);
            let sigma = row
                .get("sigma")
                .and_then(|v| v.as_f64())
                .unwrap_or(SIGMA);
            let games_played = row.get("games_played").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let last_played_at = datetime_field(&row, "last_played_at");
            Ok(PlayerGameState {
                rating: Rating::new(mu, sigma),
                games_played,
                last_played_at,
            })
        } else {
            Ok(PlayerGameState {
                rating: Rating::default(),
                games_played: 0,
                last_played_at: None,
            })
        }
    }

    pub async fn get_leaderboard(
        &self,
        scope: RatingScope,
        min_games: i32,
        limit: i32,
    ) -> Result<Vec<RatingLeaderboardEntryDto>> {
        let rows = self.leaderboard_rows(scope, min_games, limit).await?;
        let mut out = Vec::new();
        for v in rows {
            out.push(RatingLeaderboardEntryDto {
                player_id: v
                    .get("player_id")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                handle: v
                    .get("handle")
                    .or_else(|| v.get("player_handle"))
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string()),
                rating: v.get("rating").and_then(|x| x.as_f64()).unwrap_or(1500.0),
                rd: v.get("sigma").and_then(|x| x.as_f64()).unwrap_or(SIGMA),
                mu: v.get("mu").and_then(|x| x.as_f64()).unwrap_or(25.0),
                sigma: v.get("sigma").and_then(|x| x.as_f64()).unwrap_or(SIGMA),
                ordinal: v.get("ordinal").and_then(|x| x.as_f64()).unwrap_or(0.0),
                percentile: v.get("percentile").and_then(|x| x.as_f64()),
                games_played: v.get("games_played").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                last_active: v
                    .get("last_active")
                    .or_else(|| v.get("last_played_at"))
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string()),
                contest_id: None,
            });
        }
        Ok(out)
    }

    pub async fn get_simple_leaderboard(
        &self,
        scope: RatingScope,
        min_games: i32,
        limit: i32,
    ) -> Result<Vec<Value>> {
        self.leaderboard_rows(scope, min_games, limit).await
    }

    pub async fn get_leaderboard_with_contest_data(
        &self,
        scope: RatingScope,
        min_games: i32,
        limit: i32,
    ) -> Result<Vec<Value>> {
        self.leaderboard_rows(scope, min_games, limit).await
    }

    async fn leaderboard_rows(
        &self,
        scope: RatingScope,
        min_games: i32,
        limit: i32,
    ) -> Result<Vec<Value>> {
        match scope {
            RatingScope::Game(gid) => {
                let mut rows = self
                    .repo
                    .get_leaderboard("game", Some(&gid), min_games, limit.max(500))
                    .await?;
                for row in &mut rows {
                    inflate_leaderboard_row(row);
                }
                rows.sort_by(|a, b| {
                    let oa = a.get("ordinal").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let ob = b.get("ordinal").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    ob.partial_cmp(&oa).unwrap_or(std::cmp::Ordering::Equal)
                });
                rows.truncate(limit.max(0) as usize);
                Ok(rows)
            }
            RatingScope::Global => self.overall_leaderboard(min_games, limit).await,
        }
    }

    async fn overall_leaderboard(&self, min_games: i32, limit: i32) -> Result<Vec<Value>> {
        let rows = self.repo.get_all_game_latest_ratings().await?;
        let mut by_game: HashMap<String, Vec<(String, f64, i32)>> = HashMap::new();
        let mut games_played: HashMap<String, i32> = HashMap::new();
        for row in rows {
            let player_id = row
                .get("player_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let scope_id = row
                .get("scope_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if player_id.is_empty() || scope_id.is_empty() {
                continue;
            }
            let gp = row.get("games_played").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            if gp < min_games {
                continue;
            }
            let mut inflated = row.clone();
            inflate_leaderboard_row(&mut inflated);
            let ordinal = inflated
                .get("ordinal")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            by_game
                .entry(scope_id)
                .or_default()
                .push((player_id.clone(), ordinal, gp));
            *games_played.entry(player_id).or_insert(0) += gp;
        }

        let mut percentiles: HashMap<String, Vec<f64>> = HashMap::new();
        for players in by_game.values_mut() {
            players.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let n = players.len() as f64;
            if n <= 0.0 {
                continue;
            }
            for (idx, (pid, _, _)) in players.iter().enumerate() {
                let pct = if n == 1.0 {
                    1.0
                } else {
                    1.0 - (idx as f64) / (n - 1.0)
                };
                percentiles.entry(pid.clone()).or_default().push(pct);
            }
        }

        let mut out = Vec::new();
        for (player_id, pcts) in percentiles {
            let avg = pcts.iter().sum::<f64>() / pcts.len() as f64;
            let handle = self.player_handle(&player_id).await;
            out.push(serde_json::json!({
                "player_id": player_id,
                "handle": handle,
                "player_handle": handle,
                "rating": 1500.0 + (avg - 0.5) * 400.0,
                "percentile": avg,
                "ordinal": avg,
                "games_played": games_played.get(&player_id).copied().unwrap_or(0),
                "mu": 25.0,
                "sigma": SIGMA,
                "rd": SIGMA,
            }));
        }
        out.sort_by(|a, b| {
            let pa = a.get("percentile").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let pb = b.get("percentile").and_then(|v| v.as_f64()).unwrap_or(0.0);
            pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)
        });
        out.truncate(limit.max(0) as usize);
        Ok(out)
    }

    async fn player_handle(&self, player_id: &str) -> Option<String> {
        let key = player_id
            .trim_start_matches("player/")
            .trim_start_matches("player:");
        let rows = self.repo.debug_player_document(key).await.ok()?;
        rows.into_iter().next().and_then(|p| {
            p.get("handle")
                .or_else(|| p.get("firstname"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
    }

    pub async fn get_player_ratings(&self, player_id: &str) -> Result<Vec<PlayerRatingDto>> {
        let rows = self.repo.get_player_latest_ratings(player_id).await?;
        let mut out = Vec::new();
        for mut v in rows {
            let scope_type = v
                .get("scope_type")
                .and_then(|x| x.as_str())
                .unwrap_or("game");
            if scope_type != "game" {
                continue;
            }
            inflate_leaderboard_row(&mut v);
            let sid = v
                .get("scope_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let game_name = self.repo.get_game_name(&sid).await.ok().flatten();
            out.push(PlayerRatingDto {
                player_id: player_id.to_string(),
                scope: RatingScope::Game(sid),
                rating: v.get("rating").and_then(|x| x.as_f64()).unwrap_or(1500.0),
                rd: v.get("sigma").and_then(|x| x.as_f64()).unwrap_or(SIGMA),
                volatility: 0.0,
                mu: v.get("mu").and_then(|x| x.as_f64()).unwrap_or(25.0),
                sigma: v.get("sigma").and_then(|x| x.as_f64()).unwrap_or(SIGMA),
                ordinal: v.get("ordinal").and_then(|x| x.as_f64()).unwrap_or(0.0),
                games_played: v.get("games_played").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                last_period_end: datetime_field(&v, "last_played_at"),
                last_played_at: datetime_field(&v, "last_played_at"),
                game_name,
                updated_at: datetime_field(&v, "updated_at").unwrap_or_default(),
            });
        }
        out.sort_by(|a, b| {
            b.ordinal
                .partial_cmp(&a.ordinal)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(out)
    }

    pub async fn get_player_rating_history(
        &self,
        player_id: &str,
        scope: RatingScope,
    ) -> Result<Vec<PlayerRatingHistoryPointDto>> {
        let rows = match scope.clone() {
            RatingScope::Game(gid) => {
                self.repo
                    .get_rating_history(player_id, "game", Some(&gid), 500)
                    .await?
            }
            RatingScope::Global => {
                let ratings = self.repo.get_player_latest_ratings(player_id).await?;
                let mut all = Vec::new();
                for r in ratings {
                    if r.get("scope_type").and_then(|v| v.as_str()) != Some("game") {
                        continue;
                    }
                    if let Some(sid) = r.get("scope_id").and_then(|v| v.as_str()) {
                        let mut hist = self
                            .repo
                            .get_rating_history(player_id, "game", Some(sid), 500)
                            .await?;
                        all.append(&mut hist);
                    }
                }
                all
            }
        };
        let mut out = Vec::new();
        for v in rows {
            let sid = v
                .get("scope_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let period = datetime_field(&v, "contest_start")
                .or_else(|| datetime_field(&v, "period_end"))
                .unwrap_or_default();
            out.push(PlayerRatingHistoryPointDto {
                player_id: player_id.to_string(),
                scope: if sid.is_empty() {
                    scope.clone()
                } else {
                    RatingScope::Game(sid)
                },
                period_end: period,
                rating: v.get("rating").and_then(|x| x.as_f64()).unwrap_or(1500.0),
                rd: v.get("sigma").and_then(|x| x.as_f64()).unwrap_or(SIGMA),
                volatility: 0.0,
                mu: v.get("mu").and_then(|x| x.as_f64()).unwrap_or(25.0),
                sigma: v.get("sigma").and_then(|x| x.as_f64()).unwrap_or(SIGMA),
                ordinal: v.get("ordinal").and_then(|x| x.as_f64()).unwrap_or(0.0),
                period_games: 1,
                wins: 0,
                losses: 0,
                draws: 0,
                contest_id: v
                    .get("contest_id")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string()),
            });
        }
        out.sort_by(|a, b| a.period_end.cmp(&b.period_end));
        Ok(out)
    }

    pub async fn predict(&self, game_id: &str, player_ids: &[String]) -> Result<RatingPredictDto> {
        if player_ids.len() < 2 {
            return Err(SharedError::BadRequest(
                "predict requires at least two player_ids".into(),
            ));
        }
        let scope_id = super::base_game::normalize_game_id(game_id);
        let mut ratings = Vec::new();
        let mut players = Vec::new();
        for pid in player_ids {
            let state = self.load_player_game_state(pid, &scope_id).await?;
            let inflated = inflate_state(&state, None);
            let low = state.games_played == 0;
            ratings.push(inflated);
            players.push((pid.clone(), inflated, low));
        }
        let wins = predict_win(&ratings);
        let draw = predict_draw(&ratings);
        Ok(RatingPredictDto {
            game_id: scope_id,
            draw_probability: draw,
            players: players
                .into_iter()
                .enumerate()
                .map(|(i, (player_id, rating, low_confidence))| RatingPredictPlayerDto {
                    player_id,
                    win_probability: wins.get(i).copied().unwrap_or(0.0),
                    mu: rating.mu,
                    sigma: rating.sigma,
                    rating: rating.display_rating(),
                    low_confidence,
                })
                .collect(),
        })
    }

    pub async fn debug_player_ids(&self) -> Result<Vec<serde_json::Value>> {
        self.repo.debug_player_ids().await
    }

    pub async fn debug_collections(&self) -> Result<Vec<Value>> {
        self.repo.debug_collections().await
    }

    pub async fn debug_resulted_in_vs_players(&self) -> Result<Vec<Value>> {
        self.repo.debug_resulted_in_vs_players().await
    }

    pub async fn debug_player_period_activity(&self, email: &str, period: &str) -> Result<Value> {
        Ok(serde_json::json!({
            "email": email,
            "period": period,
            "note": "OpenSkill ratings update when a contest is approved; monthly Glicko debug is retired."
        }))
    }

    pub async fn get_player_id_by_email(&self, email: &str) -> Result<Option<String>> {
        self.repo.get_player_id_by_email(email).await
    }
}

fn contest_id(contest: &Value) -> String {
    contest
        .get("id")
        .or_else(|| contest.get("_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .replace("contest:", "contest/")
}

fn is_approved_status(status: &str) -> bool {
    status.is_empty() || status == "approved"
}

fn parse_dt(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
                .ok()
                .map(|ndt| DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc))
        })
}

fn days_between(earlier: &str, later: Option<&str>) -> f64 {
    let Some(start) = parse_dt(earlier) else {
        return 0.0;
    };
    let end = later
        .and_then(parse_dt)
        .unwrap_or_else(Utc::now);
    (end - start).num_seconds().max(0) as f64 / 86400.0
}

fn inflate_rating(rating: Rating, last_played_at: Option<&str>, as_of: Option<&str>) -> Rating {
    let Some(last) = last_played_at else {
        return rating;
    };
    let days = days_between(last, as_of);
    Rating::new(rating.mu, inflate_sigma_for_inactivity(rating.sigma, days))
}

fn inflate_state(state: &PlayerGameState, as_of: Option<&str>) -> Rating {
    inflate_rating(state.rating, state.last_played_at.as_deref(), as_of)
}

fn inflate_leaderboard_row(row: &mut Value) {
    let mu = row.get("mu").and_then(|v| v.as_f64()).unwrap_or(25.0);
    let sigma = row.get("sigma").and_then(|v| v.as_f64()).unwrap_or(SIGMA);
    let last = datetime_field(row, "last_played_at");
    let inflated = inflate_rating(Rating::new(mu, sigma), last.as_deref(), None);
    if let Some(obj) = row.as_object_mut() {
        obj.insert("mu".into(), serde_json::json!(inflated.mu));
        obj.insert("sigma".into(), serde_json::json!(inflated.sigma));
        obj.insert("ordinal".into(), serde_json::json!(inflated.ordinal()));
        obj.insert("rating".into(), serde_json::json!(inflated.display_rating()));
        obj.insert("rd".into(), serde_json::json!(inflated.sigma));
        if let Some(last) = last {
            obj.insert("last_active".into(), Value::String(last));
        }
    }
}
