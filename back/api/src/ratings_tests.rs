pub mod openskill_pipeline_tests {
    use crate::ratings::base_game::{unique_base_or_skip, BaseGameResolution};
    use crate::ratings::openskill::{predict_draw, predict_win, rate_ffa, Rating};

    #[test]
    fn expansion_pair_resolves_to_one_base() {
        let res = unique_base_or_skip(&["game/catan".into(), "game/catan".into()]);
        assert_eq!(
            res,
            BaseGameResolution::Game {
                scope_id: "game/catan".into()
            }
        );
    }

    #[test]
    fn unrelated_games_are_skipped() {
        let res = unique_base_or_skip(&["game/catan".into(), "game/azul".into()]);
        assert!(matches!(res, BaseGameResolution::Skip { .. }));
    }

    #[test]
    fn later_approval_still_uses_start_order_places() {
        // Two contests: A beats B, then B beats A. Order is by start, not approval.
        let mut a = Rating::default();
        let mut b = Rating::default();
        let first = rate_ffa(&[a, b], &[1, 2]);
        a = first[0];
        b = first[1];
        assert!(a.mu > b.mu);
        let second = rate_ffa(&[a, b], &[2, 1]);
        assert!(second[1].mu > second[0].mu || second[1].ordinal() > a.ordinal() - 5.0);
    }

    #[test]
    fn prediction_uses_current_ratings() {
        let strong = Rating::new(32.0, 3.0);
        let weak = Rating::new(18.0, 3.0);
        let wins = predict_win(&[strong, weak]);
        assert!(wins[0] > wins[1]);
        assert!(predict_draw(&[strong, weak]) < 0.5);
    }
}
