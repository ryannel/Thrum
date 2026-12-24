use thrum_core::profile::Number;

use crate::{
    QueryError, Shape, Vector3,
    apart::apart,
    n,
    pair::{Pair, pair},
    predicates::{squared_gap, two_sum},
};

/// Maximum length of either motion or their difference for a half-gap sweep.
pub const MAX_HALF_GAP_MOTION: i32 = 4_096;

/// The denominator of the contact tolerance, expressed as its exact reciprocal.
pub const CONTACT_TOLERANCE_DENOMINATOR: i32 = 64;

/// Gap to stop within in a collision sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepGap {
    /// The contact tolerance.
    Tolerance,
    /// Half the contact tolerance, used by the kinematic move.
    HalfTolerance,
}

impl SweepGap {
    /// The requested gap in world units.
    pub fn units(self) -> Number {
        let denominator = match self {
            Self::Tolerance => CONTACT_TOLERANCE_DENOMINATOR,
            Self::HalfTolerance => CONTACT_TOLERANCE_DENOMINATOR * 2,
        };
        Number::ONE / n(denominator)
    }
}

/// Where the mover first stands within the requested gap of the struck shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SweepHit {
    /// Fraction of the supplied motions from zero through one.
    pub fraction: Number,
    /// World-space point on the struck shape at the reported fraction.
    pub point: Vector3,
    /// Unit direction from the struck shape toward the mover.
    pub normal: Vector3,
    /// Initial depth when it exceeds the contact tolerance, or zero.
    pub depth: Number,
}

/// Sweep the mover along a motion against a stationary shape.
///
/// # Errors
/// Returns the input fault for invalid shapes or motion.
pub fn sweep(
    mover: Shape,
    motion: Vector3,
    struck: Shape,
    gap: SweepGap,
) -> Result<Option<SweepHit>, QueryError> {
    sweep_two(mover, motion, struck, Vector3::ZERO, gap)
}

/// Sweep the mover and the struck shape along their respective motions.
///
/// Both shapes are placed using their own motions, and the returned point is
/// on the struck shape at that fraction. Where a patch is equally near the
/// mover, the first witness in stored vertex order, then edge order, wins.
///
/// # Errors
/// Returns the input fault for invalid shapes or either motion.
pub fn sweep_two(
    mover: Shape,
    motion: Vector3,
    struck: Shape,
    struck_motion: Vector3,
    gap: SweepGap,
) -> Result<Option<SweepHit>, QueryError> {
    mover.validate()?;
    struck.validate()?;
    validate_motions(mover, motion, Some((struck, struck_motion)), gap)?;
    Ok(sweep_validated(mover, motion, struck, struck_motion, gap))
}

pub(crate) fn validate_motions(
    mover: Shape,
    motion: Vector3,
    struck: Option<(Shape, Vector3)>,
    gap: SweepGap,
) -> Result<(), QueryError> {
    if matches!(mover, Shape::Triangle { .. }) {
        return Err(QueryError::TriangleMover);
    }
    let struck_motion = struck.map_or(Vector3::ZERO, |(_, motion)| motion);
    if !motion.is_finite() || !struck_motion.is_finite() {
        return Err(QueryError::NonFinite);
    }
    mover.validate_motion_end(motion)?;
    if let Some((shape, displacement)) = struck {
        shape.validate_motion_end(displacement)?;
    }
    if gap == SweepGap::HalfTolerance
        && [
            (motion, Vector3::ZERO),
            (struck_motion, Vector3::ZERO),
            (motion, struck_motion),
        ]
        .into_iter()
        .any(|(first, second)| exceeds_half_gap_limit(first, second))
    {
        return Err(QueryError::HalfGapMotionTooLong);
    }

    Ok(())
}

pub(crate) fn sweep_validated(
    mover: Shape,
    motion: Vector3,
    struck: Shape,
    struck_motion: Vector3,
    gap: SweepGap,
) -> Option<SweepHit> {
    let search = Search {
        mover,
        motion,
        struck,
        struck_motion,
        relative_motion: motion - struck_motion,
        gap: gap.units(),
    };
    if apart(mover, search.relative_motion, struck, search.gap) {
        debug_assert!(search.find().is_none(), "{mover:?} meets {struck:?}");
        return None;
    }
    search.find()
}

/// The fraction at which the mover comes within the gap, where a sweep of the same motion hits.
pub(crate) fn approach(
    mover: Shape,
    motion: Vector3,
    struck: Shape,
    gap: SweepGap,
) -> Option<Number> {
    let hit = sweep_validated(mover, motion, struck, Vector3::ZERO, gap)?;
    let mut fraction = hit.fraction;
    if fraction == Number::ZERO {
        return Some(fraction);
    }
    // The gap closes ever more slowly on the way to a convex shape, so each step after the first
    // comes nearer from the clear side and none passes the place.
    for _ in 0..4 {
        let contact = pair(mover.translated(motion * fraction), struck);
        let closing = -contact.normal.dot(motion);
        if closing <= Number::ZERO {
            break;
        }
        fraction =
            (fraction + (contact.gap - gap.units()) / closing).clamp(Number::ZERO, hit.fraction);
    }
    Some(fraction)
}

fn exceeds_half_gap_limit(first: Vector3, second: Vector3) -> bool {
    let limit = n(MAX_HALF_GAP_MOTION);
    let length = (first - second).length();
    let margin = Number::ONE / n(128);
    if (length - limit).abs() > margin {
        return length > limit;
    }
    // If a component is exactly at the limit, even a transverse component
    // whose square underflows makes the motion too long.
    let components = [
        (first.x, second.x),
        (first.y, second.y),
        (first.z, second.z),
    ];
    for (index, (a, b)) in components.into_iter().enumerate() {
        let (head, tail) = two_sum(a, -b);
        if head.abs() == limit && tail == Number::ZERO {
            return components
                .into_iter()
                .enumerate()
                .any(|(other, (a, b))| other != index && a != b);
        }
    }
    squared_gap(first, second, limit) > Number::ZERO
}

struct Search {
    mover: Shape,
    motion: Vector3,
    struck: Shape,
    struck_motion: Vector3,
    relative_motion: Vector3,
    gap: Number,
}

struct Sample {
    fraction: Number,
    first: Shape,
    second: Shape,
    contact: Pair,
}

impl Sample {
    fn hit(self) -> SweepHit {
        let depth = if self.contact.depth > SweepGap::Tolerance.units() {
            self.contact.depth
        } else {
            Number::ZERO
        };
        SweepHit {
            fraction: self.fraction,
            point: self.contact.surface(self.first, self.second),
            normal: self.contact.normal,
            depth,
        }
    }
}

impl Search {
    fn sample(&self, fraction: Number) -> Sample {
        // Place both shapes exactly as a caller does before testing the gap.
        let first = self.mover.translated(self.motion * fraction);
        let second = self.struck.translated(self.struck_motion * fraction);
        let contact = pair(first, second);
        Sample {
            fraction,
            first,
            second,
            contact,
        }
    }

    fn closing(&self, sample: &Sample) -> Number {
        -sample.contact.normal.dot(self.relative_motion)
    }

    fn find(&self) -> Option<SweepHit> {
        let mut clear = self.sample(Number::ZERO);
        if clear.contact.gap <= self.gap {
            return Some(clear.hit());
        }

        for _ in 0..12 {
            let speed = self.closing(&clear);
            if speed <= Number::ZERO {
                return None;
            }
            let next = (clear.fraction + clear.contact.gap / speed).min(Number::ONE);
            if next == clear.fraction {
                break;
            }
            let sample = self.sample(next);
            if sample.contact.gap == Number::ZERO {
                return self.refine(clear.fraction, sample.fraction, None);
            }
            if self.closing(&sample) >= Number::ZERO && sample.contact.gap <= self.gap {
                return Some(sample.hit());
            }
            if self.closing(&sample) <= Number::ZERO {
                return self.find_minimum(clear.fraction, next);
            }
            if next == Number::ONE {
                return None;
            }
            clear = sample;
        }
        self.find_minimum(clear.fraction, Number::ONE)
    }

    fn find_minimum(&self, mut low: Number, mut high: Number) -> Option<SweepHit> {
        // Distance to the convex hull difference along a line decreases to a
        // minimum, then increases. The normal tells which side we are on.
        let end = self.sample(high);
        if end.contact.gap == Number::ZERO {
            return self.refine(low, high, None);
        }
        let mut near =
            (end.contact.gap <= self.gap && self.closing(&end) >= Number::ZERO).then_some(end);
        for _ in 0..32 {
            let middle = midpoint(low, high);
            if middle == low || middle == high {
                break;
            }
            let sample = self.sample(middle);
            if sample.contact.gap == Number::ZERO {
                return self.refine(low, middle, None);
            }
            let closing = self.closing(&sample);
            if closing > Number::ZERO && sample.contact.gap > self.gap {
                low = middle;
            } else {
                high = middle;
                // A nearby place on the retreating side is only an upper bound.
                if sample.contact.gap <= self.gap && closing >= Number::ZERO {
                    near = Some(sample);
                }
            }
        }
        near.map(Sample::hit)
    }

    fn refine(
        &self,
        mut low: Number,
        mut high: Number,
        mut near: Option<Sample>,
    ) -> Option<SweepHit> {
        // A reported hit is always a tested clear sample. The upper endpoint
        // is already overlapping and rules out any witness on the far side.
        for _ in 0..32 {
            let middle = midpoint(low, high);
            if middle == low || middle == high {
                break;
            }
            let sample = self.sample(middle);
            if sample.contact.gap > self.gap {
                low = middle;
            } else {
                high = middle;
                if sample.contact.gap > Number::ZERO {
                    near = Some(sample);
                }
            }
        }
        near.map(Sample::hit)
    }
}

fn midpoint(low: Number, high: Number) -> Number {
    low + (high - low) / n(2)
}
