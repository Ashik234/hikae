/// Half-life of a frecency score: 7 days, in milliseconds.
pub const HALF_LIFE_MS: i64 = 7 * 24 * 3600 * 1000;

/// Decay `score` by the time elapsed since `at_ms`. `None` means no decay.
/// A `now_ms` earlier than `at_ms` (clock went backwards) counts as zero elapsed.
pub fn decayed(score: f64, at_ms: Option<i64>, now_ms: i64) -> f64 {
    match at_ms {
        None => score,
        Some(at) => {
            let elapsed = (now_ms - at).max(0);
            score * 0.5f64.powf(elapsed as f64 / HALF_LIFE_MS as f64)
        }
    }
}

/// Record one new use: decay the existing score, then add 1.0.
pub fn bump(score: f64, at_ms: Option<i64>, now_ms: i64) -> f64 {
    decayed(score, at_ms, now_ms) + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 3600 * 1000;

    #[test]
    fn first_bump_is_one() {
        assert_eq!(bump(0.0, None, 1_000), 1.0);
    }

    #[test]
    fn bump_after_one_half_life() {
        assert!((bump(1.0, Some(0), 7 * DAY) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn decays_by_quarter_after_two_half_lives() {
        assert!((decayed(2.0, Some(0), 14 * DAY) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn no_negative_elapsed_growth() {
        // clock went backwards
        assert_eq!(decayed(2.0, Some(10 * DAY), 0), 2.0);
    }
}
