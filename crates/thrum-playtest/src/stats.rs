use serde::{Deserialize, Serialize};

use crate::protocol::Better;

/// The fewest seeds played both ways that can settle which way is better. A difference that never
/// varied has an interval of no width, which says nothing after two or three seeds.
pub const LEAST_PAIRS: usize = 8;

/// How one number was spread over the plays that had it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    /// Plays that had the number.
    pub plays: usize,
    /// The average.
    pub mean: f64,
    /// The standard deviation.
    pub deviation: f64,
    /// The smallest.
    pub min: f64,
    /// Half the plays were at or under this.
    pub median: f64,
    /// Nine plays in ten were at or under this.
    pub p90: f64,
    /// The largest.
    pub max: f64,
}

impl Spread {
    /// The spread of `values`, or `None` when no play had one.
    #[must_use]
    pub fn of(values: impl IntoIterator<Item = f64>) -> Option<Self> {
        let mut sorted: Vec<f64> = values.into_iter().filter(|v| v.is_finite()).collect();
        sorted.sort_by(f64::total_cmp);
        let (first, last) = (*sorted.first()?, *sorted.last()?);
        let mean = sorted.iter().sum::<f64>() / count(sorted.len());
        Some(Self {
            plays: sorted.len(),
            mean,
            deviation: variance(&sorted, mean).sqrt(),
            min: first,
            median: percentile(&sorted, 0.5),
            p90: percentile(&sorted, 0.9),
            max: last,
        })
    }
}

/// How often a goal was reached, with the range the true share is in 19 times out of 20.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proportion {
    /// Plays that reached it.
    pub reached: usize,
    /// Plays that could have.
    pub plays: usize,
    /// The share that did, from 0 to 1.
    pub share: f64,
    /// The low end of the 95% interval (Wilson's).
    pub low: f64,
    /// The high end.
    pub high: f64,
}

impl Proportion {
    /// The share `reached` is of `plays`, or `None` of no plays.
    #[must_use]
    pub fn of(reached: usize, plays: usize) -> Option<Self> {
        if plays == 0 {
            return None;
        }
        let (n, share) = (count(plays), count(reached) / count(plays));
        let z2 = Z * Z;
        let middle = (share + z2 / (2.0 * n)) / (1.0 + z2 / n);
        let half = Z / (1.0 + z2 / n) * (share * (1.0 - share) / n + z2 / (4.0 * n * n)).sqrt();
        Some(Self {
            reached,
            plays,
            share,
            low: (middle - half).max(0.0),
            high: (middle + half).min(1.0),
        })
    }
}

/// How far one number moved from one variant to another, seed by seed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Seeds that gave the number under both.
    pub pairs: usize,
    /// The average change from the first variant to the second.
    pub difference: f64,
    /// The low end of the change's 95% interval (paired Student's t).
    pub low: f64,
    /// The high end.
    pub high: f64,
}

/// One number under two variants, compared seed by seed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    /// The change from the first variant to the second.
    #[serde(flatten)]
    pub by: Change,
    /// Whether the second variant is better, when the plays settle it.
    pub better: Option<bool>,
    /// Why they do not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsettled: Option<String>,
}

/// Compare a number under two variants over the seeds that gave it under both. `None` when no seed
/// did.
#[must_use]
pub fn compare(
    pairs: impl IntoIterator<Item = (f64, f64)>,
    better: Option<Better>,
) -> Option<Comparison> {
    let changes: Vec<f64> = pairs
        .into_iter()
        .map(|(first, second)| second - first)
        .filter(|change| change.is_finite())
        .collect();
    if changes.is_empty() {
        return None;
    }
    let pairs = changes.len();
    let difference = changes.iter().sum::<f64>() / count(pairs);
    let error = (variance(&changes, difference) / count(pairs)).sqrt();
    // One seed has no spread, and so no interval either.
    let half = if pairs < 2 || error == 0.0 {
        0.0
    } else {
        student_t_975(pairs - 1) * error
    };
    let (low, high) = (difference - half, difference + half);
    let settled = match better {
        _ if pairs < LEAST_PAIRS => Err(format!(
            "{pairs} seeds are too few to tell; play at least {LEAST_PAIRS}"
        )),
        _ if low <= 0.0 && high >= 0.0 => Err("no difference shown".to_owned()),
        None => Err("the scenario does not say which way is better".to_owned()),
        Some(Better::More) => Ok(low > 0.0),
        Some(Better::Less) => Ok(high < 0.0),
    };
    Some(Comparison {
        by: Change {
            pairs,
            difference,
            low,
            high,
        },
        better: settled.as_ref().ok().copied(),
        unsettled: settled.err(),
    })
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a playtest counts plays, far below what f64 holds exactly"
)]
const fn count(plays: usize) -> f64 {
    plays as f64
}

fn variance(values: &[f64], mean: f64) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let squares: f64 = values.iter().map(|value| (value - mean).powi(2)).sum();
    squares / count(values.len() - 1)
}

/// The value a share `p` of the sorted, non-empty values is at or under, between neighbours.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a position is within the slice"
)]
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let position = p * count(sorted.len() - 1);
    let (low, high) = (
        sorted[position.floor() as usize],
        sorted[position.ceil() as usize],
    );
    position.fract().mul_add(high - low, low)
}

/// The two-sided 95% point of the normal distribution.
const Z: f64 = 1.959_963_984_540_054;

/// The two-sided 95% point of Student's t with `df` degrees of freedom.
fn student_t_975(df: usize) -> f64 {
    const TABLE: [f64; 30] = [
        12.706_205, 4.302_653, 3.182_446, 2.776_445, 2.570_582, 2.446_912, 2.364_624, 2.306_004,
        2.262_157, 2.228_139, 2.200_985, 2.178_813, 2.160_369, 2.144_787, 2.131_450, 2.119_905,
        2.109_816, 2.100_922, 2.093_024, 2.085_963, 2.079_614, 2.073_873, 2.068_658, 2.063_899,
        2.059_539, 2.055_529, 2.051_831, 2.048_407, 2.045_230, 2.042_272,
    ];
    if let Some(&value) = df.checked_sub(1).and_then(|index| TABLE.get(index)) {
        return value;
    }
    // The Cornish-Fisher expansion, within 1e-5 beyond the table.
    let v = count(df);
    let z2 = Z * Z;
    let g1 = (z2 + 1.0) * Z / 4.0;
    let g2 = ((5.0 * z2 + 16.0) * z2 + 3.0) * Z / 96.0;
    let g3 = (((3.0 * z2 + 19.0) * z2 + 17.0) * z2 - 15.0) * Z / 384.0;
    Z + g1 / v + g2 / (v * v) + g3 / (v * v * v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(found: f64, expected: f64) {
        assert!((found - expected).abs() < 1e-3, "{found} is not {expected}");
    }

    #[test]
    fn a_spread_and_a_share_match_hand_worked_figures() {
        let spread = Spread::of([4.0, 1.0, 3.0, 2.0, 10.0]).unwrap();
        close(spread.mean, 4.0);
        close(spread.deviation, 3.5355);
        close(spread.median, 3.0);
        close(spread.p90, 7.6);
        assert_eq!((spread.min, spread.max, spread.plays), (1.0, 10.0, 5));
        assert!(Spread::of([]).is_none());

        // Wilson's interval for 8 of 10.
        let share = Proportion::of(8, 10).unwrap();
        close(share.low, 0.4902);
        close(share.high, 0.9433);
        assert!(Proportion::of(0, 0).is_none());
    }

    #[test]
    fn a_comparison_pairs_seeds_and_names_the_better_way_only_when_it_is_settled() {
        let noisy: Vec<_> = (0..10)
            .map(|n| (f64::from(n), f64::from(n) + 1.0 + f64::from(n % 2)))
            .collect();
        let found = compare(noisy.clone(), Some(Better::More)).unwrap();
        close(found.by.difference, 1.5);
        // 2.262157 times the paired standard error, 0.527046 / sqrt(10).
        close(found.by.high - found.by.difference, 0.3770);
        assert_eq!(found.better, Some(true));
        assert_eq!(
            compare(noisy.clone(), Some(Better::Less)).unwrap().better,
            Some(false)
        );
        assert!(
            compare(noisy, None)
                .unwrap()
                .unsettled
                .unwrap()
                .contains("which way")
        );

        let level = (0..10).map(|n| (0.0, if n % 2 == 0 { 1.0 } else { -1.0 }));
        assert_eq!(
            compare(level, Some(Better::More))
                .unwrap()
                .unsettled
                .as_deref(),
            Some("no difference shown")
        );
        // Three equal changes have no spread, and still settle nothing.
        let few = compare([(0.0, 1.0); 3], Some(Better::More)).unwrap();
        assert_eq!(few.better, None);
        assert!(few.unsettled.unwrap().contains("too few"));
        assert_eq!(
            compare([(0.0, 1.0); 8], Some(Better::More)).unwrap().better,
            Some(true)
        );
        assert!(compare([], None).is_none());
    }

    #[test]
    fn the_t_point_carries_on_from_its_table() {
        close(student_t_975(1), 12.7062);
        close(student_t_975(31), 2.0395);
        close(student_t_975(100), 1.9840);
        close(student_t_975(1_000), 1.9623);
    }
}
