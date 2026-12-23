use backend::ratings::openskill::{
    inflate_sigma_for_inactivity, predict_draw, predict_win, rate_ffa, Rating, SIGMA,
};

#[test]
fn openskill_two_player_updates_and_predicts() {
    let out = rate_ffa(&[Rating::default(), Rating::default()], &[1, 2]);
    assert!(out[0].mu > out[1].mu);
    let wins = predict_win(&out);
    assert!(wins[0] > 0.5);
    let draw = predict_draw(&out);
    assert!(draw > 0.0 && draw < 1.0);
}

#[test]
fn openskill_ties_and_inactivity() {
    let tied = rate_ffa(
        &[Rating::default(), Rating::default(), Rating::default()],
        &[1, 1, 3],
    );
    assert!((tied[0].mu - tied[1].mu).abs() < 1e-12);
    let grown = inflate_sigma_for_inactivity(3.0, 20.0);
    assert!(grown > 3.0);
    assert!(inflate_sigma_for_inactivity(8.0, 1000.0) <= SIGMA + 1e-12);
}

#[test]
fn solo_contest_is_noop() {
    let p = Rating::default();
    assert_eq!(rate_ffa(&[p], &[1]), vec![p]);
}
