use super::*;
use proptest::prelude::*;

#[test]
fn golden_rounding_vectors() {
    for (weight, units) in [
        (-0.0, 0),
        (f32::MIN_POSITIVE, 0),
        (0.00499, 0),
        (0.005, 1),
        (1.005, 101),
        (2.675, 268),
        (99.995, 10_000),
        (100.0, 10_000),
    ] {
        assert_eq!(quantize(weight), units);
    }
    assert_eq!(contribution(1, 1), 1);
    assert_eq!(contribution(1, 2), 0);
    assert_eq!(contribution(10_000, 14), 1);
    assert_eq!(contribution(10_000, 15), 0);
    assert_eq!(contribution(10_000, usize::MAX), 0);
}

#[test]
fn checked_policy_and_inclusive_boundaries() {
    let policy = ScorePolicy::default();
    for (n, band) in [
        (0, RiskBand::Low),
        (2499, RiskBand::Low),
        (2500, RiskBand::Medium),
        (5999, RiskBand::Medium),
        (6000, RiskBand::High),
        (10000, RiskBand::High),
    ] {
        let score = FixedScore::try_from(n).unwrap();
        assert_eq!(policy.band(score), band);
        assert_eq!(serde_json::to_value(score).unwrap(), n);
    }
    assert!(ScorePolicy::new(0, 10000).is_ok());
    assert!(ScorePolicy::new(100, 100).is_err());
    assert!(ScorePolicy::new(999, 10001).is_err());
    assert!(serde_json::from_str::<FixedScore>("10001").is_err());
    assert!(serde_json::from_str::<FixedScore>("0.5").is_err());
    assert!(serde_json::from_str::<ScorePolicy>(
        r#"{"medium_hundredths":50,"high_hundredths":49}"#
    )
    .is_err());
    let json = serde_json::to_string(&policy).unwrap();
    assert_eq!(serde_json::from_str::<ScorePolicy>(&json).unwrap(), policy);
}

proptest! {
    #[test]
    fn sums_never_wrap(initial in any::<u64>(), increment in any::<u64>()) {
        let mut total = initial;
        let result = add(&mut total, increment);
        let exact = u128::from(initial) + u128::from(increment);
        if exact > u128::from(u64::MAX) {
            prop_assert!(matches!(result, Err(ScanError::Resource(_))));
            prop_assert_eq!(total, initial);
        } else {
            prop_assert!(result.is_ok());
            prop_assert_eq!(u128::from(total), exact);
        }
    }

    #[test]
    fn every_hundredth_survives_conversion(units in 0u16..=MAX) {
        prop_assert_eq!(quantize(f32::from(units) / 100.), units);
    }

    #[test]
    fn arbitrary_family_order_matches_exhaustive_rounding(
        mut weights in prop::collection::vec(0u16..=MAX, 0..256),
        extra in 1u16..=MAX,
    ) {
        let mut state = FamilyState::default();
        for &weight in &weights {
            state.record(weight).unwrap();
        }
        let totals = state.finish().unwrap();
        prop_assert_eq!(totals.occurrences, weights.len() as u64);
        prop_assert_eq!(totals.raw_hundredths, weights.iter().copied().map(u64::from).sum::<u64>());
        weights.sort_unstable_by(|a, b| b.cmp(a));
        // Independent oracle, using exact dyadic fractions for bounded input.
        let expected = weights.iter().enumerate()
            .map(|(i, &w)| (f64::from(w) * 0.5f64.powi(i as i32)).round() as u64)
            .sum::<u64>();
        prop_assert_eq!(totals.adjusted_hundredths, expected);
        let mut increased = FamilyState::default();
        for weight in weights.into_iter().rev().chain([extra]) {
            increased.record(weight).unwrap();
        }
        prop_assert!(increased.finish().unwrap().adjusted_hundredths >= expected);
    }
}
