//! VEGETATION WP9: the CPU half of the two-sided orbit proof. It picks the tracked interior
//! points of the card in each submitted image and judges a foliage trace against its rigid
//! control, refusing empty, black, flat and jumping traces. The device half in `two_sided.rs`
//! renders the images; the CPU cases here run in `./dev check`.

/// A card point tracked by triangle coordinates: `s` across the card (−X to +X on the front),
/// `t` up it, both in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CardPoint {
    pub(super) s: f32,
    pub(super) t: f32,
}

/// The tracked points: a grid well inside the card, so a silhouette pixel is never sampled.
pub(super) fn card_points() -> Vec<CardPoint> {
    let steps = [0.12, 0.23, 0.34, 0.45, 0.5, 0.55, 0.66, 0.77, 0.88];
    steps
        .iter()
        .flat_map(|&t| steps.iter().map(move |&s| CardPoint { s, t }))
        .collect()
}

/// One submitted image: tightly packed RGBA8 rows, top row first.
pub(super) struct Image<'a> {
    pub(super) side: u32,
    pub(super) rgba: &'a [u8],
}

impl Image<'_> {
    fn pixel(&self, x: i64, y: i64) -> Option<[u8; 3]> {
        let side = i64::from(self.side);
        if !(0..side).contains(&x) || !(0..side).contains(&y) {
            return None;
        }
        let at = usize::try_from((y * side + x) * 4).ok()?;
        Some([self.rgba[at], self.rgba[at + 1], self.rgba[at + 2]])
    }
}

/// The background is a blue sky and the card is white under white light, so a card pixel has
/// red at least close to its blue. A black card pixel is still covered.
pub(super) fn covered(rgb: [u8; 3]) -> bool {
    !(rgb[0] <= 2 && rgb[1] <= 2 && rgb[2] >= 12)
}

/// The pixel a world point falls in, from column-major `view_proj`, or `None` behind the eye.
pub(super) fn project(view_proj: &[[f32; 4]; 4], world: [f32; 3], side: u32) -> Option<[i64; 2]> {
    let clip: [f32; 4] = std::array::from_fn(|row| {
        view_proj[0][row] * world[0]
            + view_proj[1][row] * world[1]
            + view_proj[2][row] * world[2]
            + view_proj[3][row]
    });
    if clip[3] <= 1e-4 {
        return None;
    }
    let side = side as f32;
    let x = (clip[0] / clip[3] * 0.5 + 0.5) * side;
    let y = (0.5 - clip[1] / clip[3] * 0.5) * side;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a pixel index in a small image"
    )]
    Some([x.floor() as i64, y.floor() as i64])
}

/// The colour at a projected point when it and its eight neighbours are covered in every image
/// given, so silhouettes, holes and the instant of zero projected area are excluded.
pub(super) fn interior(images: &[Image<'_>], at: [i64; 2]) -> Option<[u8; 3]> {
    for image in images {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if !covered(image.pixel(at[0] + dx, at[1] + dy)?) {
                    return None;
                }
            }
        }
    }
    images[0].pixel(at[0], at[1])
}

/// One tracked point at one orbit pose: the foliage and control colours, and the uncorrected
/// cosine between the oriented interpolated normal and the view direction.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    pub(super) pose: usize,
    pub(super) point: usize,
    pub(super) cosine: f32,
    pub(super) actual: [u8; 3],
    pub(super) control: [u8; 3],
}

/// Tolerances for output rounding: a channel level in 8-bit steps, and an adjacent change of
/// the three channels' sum.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tolerance {
    pub(super) level: u8,
    pub(super) change: i32,
}

pub(super) const TOLERANCE: Tolerance = Tolerance {
    level: 4,
    change: 12,
};

/// What a passing trace showed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Summary {
    pub(super) compared: usize,
    pub(super) negative: usize,
    pub(super) changes: usize,
    pub(super) darkest: u8,
    pub(super) control_spread: u8,
    pub(super) largest_level: u8,
    pub(super) largest_change: i32,
}

#[derive(Debug, PartialEq)]
pub(super) enum Fault {
    /// Too few compared interior samples, or none with a negative uncorrected cosine.
    Empty { compared: usize, negative: usize },
    /// A covered interior sample read black.
    Black { pose: usize, point: usize },
    /// The control barely varies, so a flat replacement could not be told apart.
    Flat { spread: u8 },
    /// A level differs from the control by more than output rounding.
    Level {
        pose: usize,
        point: usize,
        actual: [u8; 3],
        control: [u8; 3],
    },
    /// A change between adjacent poses differs from the control's change at the same point.
    Jump {
        pose: usize,
        point: usize,
        actual: i32,
        control: i32,
    },
}

fn luma(rgb: [u8; 3]) -> i32 {
    i32::from(rgb[0]) + i32::from(rgb[1]) + i32::from(rgb[2])
}

/// Judge one face of one foliage mode. Samples are ordered by pose; adjacent means consecutive
/// pose indices at the same point, which are the fine steps of the orbit.
pub(super) fn judge(
    samples: &[Sample],
    least: usize,
    tolerance: Tolerance,
) -> Result<Summary, Fault> {
    let negative = samples.iter().filter(|s| s.cosine < 0.0).count();
    if samples.len() < least || negative < least / 8 || negative == 0 {
        return Err(Fault::Empty {
            compared: samples.len(),
            negative,
        });
    }
    let mut summary = Summary {
        compared: samples.len(),
        negative,
        darkest: u8::MAX,
        ..Summary::default()
    };
    for s in samples {
        if s.actual.iter().all(|&c| c <= 2) {
            return Err(Fault::Black {
                pose: s.pose,
                point: s.point,
            });
        }
        summary.darkest = summary.darkest.min(*s.actual.iter().max().expect("rgb"));
        let level = (0..3)
            .map(|c| s.actual[c].abs_diff(s.control[c]))
            .max()
            .expect("rgb");
        summary.largest_level = summary.largest_level.max(level);
        if level > tolerance.level {
            return Err(Fault::Level {
                pose: s.pose,
                point: s.point,
                actual: s.actual,
                control: s.control,
            });
        }
    }
    let lumas: Vec<_> = samples.iter().map(|s| luma(s.control)).collect();
    let spread = lumas.iter().max().expect("samples") - lumas.iter().min().expect("samples");
    summary.control_spread = u8::try_from(spread / 3).unwrap_or(u8::MAX);
    if summary.control_spread < 24 {
        return Err(Fault::Flat {
            spread: summary.control_spread,
        });
    }
    let mut last = std::collections::HashMap::new();
    for s in samples {
        if let Some(previous) = last.insert(s.point, *s)
            && previous.pose + 1 == s.pose
        {
            let actual = luma(s.actual) - luma(previous.actual);
            let control = luma(s.control) - luma(previous.control);
            summary.changes += 1;
            summary.largest_change = summary.largest_change.max((actual - control).abs());
            if (actual - control).abs() > tolerance.change {
                return Err(Fault::Jump {
                    pose: s.pose,
                    point: s.point,
                    actual,
                    control,
                });
            }
        }
    }
    if summary.changes < least / 4 {
        return Err(Fault::Empty {
            compared: summary.changes,
            negative,
        });
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lit gradient across the card that brightens smoothly with the pose.
    fn smooth(pose: usize, point: usize) -> [u8; 3] {
        let v = u8::try_from(40 + point * 2 + pose).expect("level");
        [v; 3]
    }

    fn trace(actual: impl Fn(usize, usize) -> [u8; 3]) -> Vec<Sample> {
        (0..40)
            .flat_map(|pose| {
                let actual = &actual;
                (0..30).map(move |point| Sample {
                    pose,
                    point,
                    cosine: if point < 6 { -0.05 } else { 0.4 },
                    actual: actual(pose, point),
                    control: smooth(pose, point),
                })
            })
            .collect()
    }

    #[test]
    fn a_matched_smooth_trace_passes_within_output_rounding() {
        let summary = judge(
            &trace(|pose, point| {
                let [v, ..] = smooth(pose, point);
                [v + u8::from(point % 3 == 0) * 2; 3]
            }),
            100,
            TOLERANCE,
        )
        .expect("matched");
        assert_eq!(summary.compared, 1200);
        assert_eq!(summary.negative, 240);
        assert!(summary.changes > 1000 && summary.largest_level == 2);
    }

    #[test]
    fn empty_black_flat_and_jumping_traces_are_refused() {
        assert!(matches!(
            judge(&[], 100, TOLERANCE),
            Err(Fault::Empty { compared: 0, .. })
        ));
        // Interior samples whose uncorrected cosine never went negative miss the horizon.
        let positive: Vec<_> = trace(smooth)
            .into_iter()
            .map(|s| Sample { cosine: 0.3, ..s })
            .collect();
        assert!(matches!(
            judge(&positive, 100, TOLERANCE),
            Err(Fault::Empty { negative: 0, .. })
        ));
        // The old exclusion: past the horizon the direct and environment terms drop to zero.
        assert!(matches!(
            judge(
                &trace(|pose, point| if point < 6 {
                    [0; 3]
                } else {
                    smooth(pose, point)
                }),
                100,
                TOLERANCE
            ),
            Err(Fault::Black { .. })
        ));
        // A flat replacement under a flat control cannot show a slope at all.
        let flat: Vec<_> = trace(|_, _| [90; 3])
            .into_iter()
            .map(|s| Sample {
                control: [90; 3],
                ..s
            })
            .collect();
        assert!(matches!(
            judge(&flat, 100, TOLERANCE),
            Err(Fault::Flat { .. })
        ));
        // A flat replacement under a varying control differs in level.
        assert!(matches!(
            judge(&trace(|_, _| [90; 3]), 100, TOLERANCE),
            Err(Fault::Level { .. })
        ));
    }

    #[test]
    fn a_sign_flip_between_adjacent_poses_is_a_jump_even_within_level_tolerance() {
        // Within the level tolerance at every sample, but reversing in one step.
        let jumping = trace(|pose, point| {
            let [v, ..] = smooth(pose, point);
            [if pose % 2 == 0 { v + 4 } else { v - 4 }; 3]
        });
        assert!(matches!(
            judge(&jumping, 100, TOLERANCE),
            Err(Fault::Jump { .. })
        ));
    }

    #[test]
    fn tracked_points_exclude_the_silhouette_background_and_points_behind_the_eye() {
        let side = 8;
        let mut rgba = vec![0_u8; 8 * 8 * 4];
        // Sky everywhere, the card in columns 2..6 and rows 1..7.
        for y in 0..8 {
            for x in 0..8 {
                let at = (y * 8 + x) * 4;
                let card = (2..6).contains(&x) && (1..7).contains(&y);
                rgba[at..at + 4].copy_from_slice(if card {
                    &[120, 120, 120, 255]
                } else {
                    &[0, 0, 40, 255]
                });
            }
        }
        let image = Image { side, rgba: &rgba };
        assert_eq!(interior(&[image], [3, 3]), Some([120; 3]));
        let image = Image { side, rgba: &rgba };
        assert_eq!(interior(&[image], [2, 3]), None, "silhouette column");
        let image = Image { side, rgba: &rgba };
        assert_eq!(interior(&[image], [0, 0]), None, "sky");
        // A black card pixel still counts as covered.
        let mut black = rgba.clone();
        black[(3 * 8 + 3) * 4..(3 * 8 + 3) * 4 + 3].copy_from_slice(&[0, 0, 0]);
        let image = Image { side, rgba: &black };
        assert_eq!(interior(&[image], [3, 3]), Some([0; 3]));
        // Identity projection: a point behind the clip plane is not projected.
        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        assert_eq!(project(&identity, [0.0, 0.0, 0.0], 8), Some([4, 4]));
        let mut behind = identity;
        behind[3][3] = -1.0;
        assert_eq!(project(&behind, [0.0, 0.0, 0.0], 8), None);
        assert_eq!(card_points().len(), 81);
    }
}
