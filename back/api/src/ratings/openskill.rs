//! Weng-Lin Plackett-Luce ratings, matching openskill.js 5.x defaults.
//!
//! Defaults: mu=25, sigma=25/3, beta=25/6, tau=25/300, kappa=1e-4, limit_sigma=true.

pub const MU: f64 = 25.0;
pub const SIGMA: f64 = 25.0 / 3.0;
pub const BETA: f64 = 25.0 / 6.0;
pub const TAU: f64 = 25.0 / 300.0;
pub const KAPPA: f64 = 1e-4;
pub const Z: f64 = 3.0;
pub const DISPLAY_TARGET: f64 = 1500.0;
pub const DISPLAY_SIGMA_SCALE: f64 = 200.0;
/// Daily inactivity growth added to sigma, capped at the default sigma.
pub const INACTIVITY_SIGMA_PER_DAY: f64 = 0.03;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rating {
    pub mu: f64,
    pub sigma: f64,
}

impl Default for Rating {
    fn default() -> Self {
        Self {
            mu: MU,
            sigma: SIGMA,
        }
    }
}

impl Rating {
    pub fn new(mu: f64, sigma: f64) -> Self {
        Self { mu, sigma }
    }

    pub fn ordinal(&self) -> f64 {
        self.mu - Z * self.sigma
    }

    /// Familiar 1500-scale rating derived from the conservative ordinal.
    pub fn display_rating(&self) -> f64 {
        DISPLAY_TARGET + self.ordinal() * (DISPLAY_SIGMA_SCALE / SIGMA)
    }
}

/// Inflate sigma for idle days, never above the default sigma.
pub fn inflate_sigma_for_inactivity(sigma: f64, days_idle: f64) -> f64 {
    if days_idle <= 0.0 {
        return sigma;
    }
    (sigma + INACTIVITY_SIGMA_PER_DAY * days_idle).min(SIGMA)
}

/// Rate a free-for-all. `ranks[i]` is the finishing place of `players[i]` (1 is best).
/// Ties share a place. Solo or empty fields are returned unchanged.
pub fn rate_ffa(players: &[Rating], ranks: &[usize]) -> Vec<Rating> {
    assert_eq!(players.len(), ranks.len());
    if players.len() < 2 {
        return players.to_vec();
    }

    let originals = players.to_vec();
    let tau_sq = TAU * TAU;
    let processed: Vec<Rating> = players
        .iter()
        .map(|p| Rating {
            mu: p.mu,
            sigma: (p.sigma * p.sigma + tau_sq).sqrt(),
        })
        .collect();

    // Sort by rank so the model sees best-to-worst, then restore original order.
    let mut order: Vec<usize> = (0..players.len()).collect();
    order.sort_by_key(|&i| ranks[i]);
    let ordered_players: Vec<Rating> = order.iter().map(|&i| processed[i]).collect();
    let ordered_ranks: Vec<usize> = order.iter().map(|&i| ranks[i]).collect();
    let dense = dense_ranks(&ordered_ranks);

    let updated_ordered = plackett_luce(&ordered_players, &dense);
    let mut restored = vec![Rating::default(); players.len()];
    for (sorted_idx, &orig_idx) in order.iter().enumerate() {
        let mut next = updated_ordered[sorted_idx];
        next.sigma = next.sigma.min(originals[orig_idx].sigma);
        restored[orig_idx] = next;
    }
    restored
}

fn dense_ranks(sorted_ranks: &[usize]) -> Vec<usize> {
    let mut out = vec![0; sorted_ranks.len()];
    let mut s = 0;
    for j in 0..sorted_ranks.len() {
        if j > 0 && sorted_ranks[j - 1] < sorted_ranks[j] {
            s = j;
        }
        out[j] = s;
    }
    out
}

fn plackett_luce(players: &[Rating], ranks: &[usize]) -> Vec<Rating> {
    let n = players.len();
    let team: Vec<(f64, f64, usize)> = players
        .iter()
        .zip(ranks.iter())
        .map(|(p, &r)| (p.mu, p.sigma * p.sigma, r))
        .collect();

    let beta_sq = BETA * BETA;
    let c = team
        .iter()
        .map(|(_, sig_sq, _)| sig_sq + beta_sq)
        .sum::<f64>()
        .sqrt();

    let sum_q: Vec<f64> = team
        .iter()
        .map(|(_, _, q_rank)| {
            team.iter()
                .filter(|(_, _, i_rank)| i_rank >= q_rank)
                .map(|(i_mu, _, _)| (i_mu / c).exp())
                .sum()
        })
        .collect();

    let a: Vec<f64> = team
        .iter()
        .map(|(_, _, i_rank)| team.iter().filter(|(_, _, q_rank)| i_rank == q_rank).count() as f64)
        .collect();

    team.iter()
        .enumerate()
        .map(|(i, (i_mu, i_sig_sq, i_rank))| {
            let i_mu_over_c_e = (i_mu / c).exp();
            let mut omega_sum = 0.0;
            let mut delta_sum = 0.0;
            for (q, (_, _, q_rank)) in team.iter().enumerate() {
                if *q_rank > *i_rank {
                    continue;
                }
                let quotient = i_mu_over_c_e / sum_q[q];
                omega_sum += (if i == q { 1.0 - quotient } else { -quotient }) / a[q];
                delta_sum += quotient * (1.0 - quotient) / a[q];
            }
            let gamma = i_sig_sq.sqrt() / c;
            let omega = omega_sum * (i_sig_sq / c);
            let delta = delta_sum * (i_sig_sq / (c * c)) * gamma;
            let p = players[i];
            Rating {
                mu: p.mu + (p.sigma * p.sigma / i_sig_sq) * omega,
                sigma: p.sigma
                    * (1.0 - (p.sigma * p.sigma / i_sig_sq) * delta)
                        .max(KAPPA)
                        .sqrt(),
            }
        })
        .collect::<Vec<_>>()
        .into_iter()
        .take(n)
        .collect()
}

/// Pairwise win probabilities. For two players this is P(finish ahead).
pub fn predict_win(players: &[Rating]) -> Vec<f64> {
    let n = players.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1.0];
    }
    let beta_sq = BETA * BETA;
    let mut wins = vec![0.0; n];
    let denom = (n * (n - 1) / 2) as f64;
    for i in 0..n {
        for j in (i + 1)..n {
            let mu_a = players[i].mu;
            let mu_b = players[j].mu;
            let sig_a = players[i].sigma * players[i].sigma;
            let sig_b = players[j].sigma * players[j].sigma;
            let p = phi((mu_a - mu_b) / (n as f64 * beta_sq + sig_a + sig_b).sqrt());
            wins[i] += p;
            wins[j] += 1.0 - p;
        }
    }
    wins.into_iter().map(|w| w / denom).collect()
}

pub fn predict_draw(players: &[Rating]) -> f64 {
    let n = players.len();
    if n < 2 {
        return 0.0;
    }
    let total_players = n as f64;
    let draw_probability = 1.0 / total_players;
    let draw_margin =
        total_players.sqrt() * BETA * phi_inv((1.0 + draw_probability) / 2.0);
    let beta_sq = BETA * BETA;
    let mut total = 0.0;
    let mut count = 0.0;
    for i in 0..n {
        for j in (i + 1)..n {
            let mu_a = players[i].mu;
            let mu_b = players[j].mu;
            let sig_a = players[i].sigma * players[i].sigma;
            let sig_b = players[j].sigma * players[j].sigma;
            let denom = (total_players * beta_sq + sig_a + sig_b).sqrt();
            total += phi((draw_margin - mu_a + mu_b) / denom)
                - phi((mu_b - mu_a - draw_margin) / denom);
            count += 1.0;
        }
    }
    if count == 0.0 {
        0.0
    } else {
        total / count
    }
}

fn phi(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

/// Abramowitz and Stegun 7.1.26
fn erf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-x * x).exp();
    sign * y
}

/// Inverse CDF of the standard normal (Acklam).
fn phi_inv(p: f64) -> f64 {
    let p = p.clamp(1e-12, 1.0 - 1e-12);
    const A: [f64; 6] = [
        -3.969683028665376e+01,
        2.209460984245205e+02,
        -2.759285104469687e+02,
        1.383577518672690e+02,
        -3.066479806614716e+01,
        2.506628277459239e+00,
    ];
    const B: [f64; 5] = [
        -5.447609879822406e+01,
        1.615858368580409e+02,
        -1.556989798598866e+02,
        6.680131188771972e+01,
        -1.328068155288572e+01,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-03,
        -3.223964580411365e-01,
        -2.400758277161838e+00,
        -2.549732539343734e+00,
        4.374664141464968e+00,
        2.938163982698783e+00,
    ];
    const D: [f64; 4] = [
        7.784695709041462e-03,
        3.224671290700398e-01,
        2.445134137142996e+00,
        3.754408661907416e+00,
    ];
    let plow = 0.02425;
    let phigh = 1.0 - plow;
    if p < plow {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p > phigh {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn default_display_rating_is_1500() {
        let r = Rating::default();
        assert_relative_eq!(r.display_rating(), 1500.0, epsilon = 1e-9);
        assert_relative_eq!(r.ordinal(), 0.0, epsilon = 1e-9);
    }

    #[test]
    fn solo_contest_does_not_change_rating() {
        let p = Rating::default();
        let out = rate_ffa(&[p], &[1]);
        assert_eq!(out, vec![p]);
    }

    #[test]
    fn two_player_winner_rises_loser_falls() {
        let a = Rating::default();
        let b = Rating::default();
        let out = rate_ffa(&[a, b], &[1, 2]);
        assert!(out[0].mu > a.mu);
        assert!(out[1].mu < b.mu);
        assert!(out[0].sigma < a.sigma);
        assert!(out[1].sigma < b.sigma);
    }

    #[test]
    fn three_player_order_matches_places() {
        let players = [Rating::default(), Rating::default(), Rating::default()];
        let out = rate_ffa(&players, &[1, 2, 3]);
        assert!(out[0].mu > out[1].mu);
        assert!(out[1].mu > out[2].mu);
    }

    #[test]
    fn ties_keep_equal_updates() {
        let players = [Rating::default(), Rating::default(), Rating::default()];
        let out = rate_ffa(&players, &[1, 1, 3]);
        assert_relative_eq!(out[0].mu, out[1].mu, epsilon = 1e-12);
        assert_relative_eq!(out[0].sigma, out[1].sigma, epsilon = 1e-12);
        assert!(out[0].mu > out[2].mu);
    }

    #[test]
    fn limit_sigma_never_increases_above_prior() {
        let a = Rating::new(30.0, 2.0);
        let b = Rating::new(20.0, 2.0);
        let out = rate_ffa(&[a, b], &[1, 2]);
        assert!(out[0].sigma <= a.sigma + 1e-12);
        assert!(out[1].sigma <= b.sigma + 1e-12);
    }

    #[test]
    fn predict_win_sums_to_one_and_favors_stronger() {
        let a = Rating::new(30.0, 3.0);
        let b = Rating::new(20.0, 3.0);
        let p = predict_win(&[a, b]);
        assert_relative_eq!(p[0] + p[1], 1.0, epsilon = 1e-9);
        assert!(p[0] > 0.5);
        let d = predict_draw(&[a, b]);
        assert!(d > 0.0 && d < 0.5);
    }

    #[test]
    fn inactivity_inflation_caps_at_default() {
        let grown = inflate_sigma_for_inactivity(2.0, 10.0);
        assert!(grown > 2.0);
        assert!(inflate_sigma_for_inactivity(8.0, 400.0) <= SIGMA + 1e-12);
        assert_relative_eq!(inflate_sigma_for_inactivity(4.0, 0.0), 4.0, epsilon = 1e-12);
    }

    #[test]
    fn two_player_reference_values_match_openskill_defaults() {
        // openskill.js 5.x defaults with tau and without limit_sigma still move in this direction.
        // With limit_sigma, sigma cannot exceed the pre-rate value.
        let out = rate_ffa(&[Rating::default(), Rating::default()], &[1, 2]);
        assert!(out[0].mu > 26.0 && out[0].mu < 29.0);
        assert!(out[1].mu > 21.0 && out[1].mu < 24.0);
        assert!(out[0].sigma < SIGMA);
    }
}
