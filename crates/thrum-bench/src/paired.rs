//! Paired timing: which of two versions draws faster, from frames they drew in turns.
//!
//! Two versions draw the same frames in turns, so the machine's load falls on both. The gap is the
//! median of the paired differences in whole-frame GPU time. What a run can resolve comes from the
//! first version timed against a second copy of itself, never from an assumed noise. How the
//! programs are driven is in [`exchange`] and [`run`]; this module holds only the arithmetic.

pub mod exchange;
pub mod report;
pub mod run;

use std::fmt;

use serde::{Deserialize, Serialize};

/// Neighbouring pairs resampled together, because load on a shared machine comes in stretches.
pub const STRETCH_PAIRS: usize = 10;
/// Resamples behind an interval.
const RESAMPLES: usize = 2000;
/// Values left out at each end of the sorted resamples for a 95% interval.
const TAIL: usize = 50;
/// Fewest pairs an interval is given for: two stretches say nothing about how stretches vary.
pub const FEWEST_PAIRS: usize = 3 * STRETCH_PAIRS;
/// Largest difference between two poses that still counts as the same pose, in the pose's own
/// units (metres, radians or matrix entries) relative to its size, for rounding in two builds.
const POSE_TOLERANCE: f64 = 1.0e-4;

/// One completed frame of one version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_field_names,
    reason = "`frame` is the exchange's word for the frame number"
)]
pub struct Frame {
    /// Frame number on the walk.
    pub frame: u32,
    /// The camera the frame was drawn from: any numbers that fix it, in the same order in both
    /// versions.
    pub pose: Vec<f64>,
    /// Output size in pixels.
    pub output: [u32; 2],
    /// Size the scene was drawn at before reconstruction, in pixels.
    pub drawn: [u32; 2],
    /// Whole-frame GPU time from the GPU's own clock, in milliseconds.
    pub gpu_ms: f64,
    /// Processor time the render owner took for the frame, in milliseconds.
    pub cpu_ms: f64,
    /// Draw calls by the program's own names for them. A program that counts none leaves it empty.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub draw_calls: std::collections::BTreeMap<String, u64>,
}

/// The frames both versions drew in one launch of the two programs, in the order drawn.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Launch {
    /// The first version's frames, then the second's.
    pub frames: [Vec<Frame>; 2],
}

/// Two named versions and every launch in which they took turns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turns {
    /// The first version's name, then the second's.
    pub versions: [String; 2],
    /// Launches in the order run.
    pub launches: Vec<Launch>,
}

/// Why two versions' frames cannot be compared.
#[derive(Clone, Debug, PartialEq)]
pub enum PairedError {
    /// The versions drew a different number of frames in one launch.
    FrameCount {
        /// The versions' names.
        versions: [String; 2],
        /// Frames each drew.
        frames: [usize; 2],
    },
    /// A pair holds two different frame numbers.
    FrameNumber {
        /// The versions' names.
        versions: [String; 2],
        /// The frame each drew.
        frames: [u32; 2],
    },
    /// The versions drew a frame from different cameras.
    Pose {
        /// The versions' names.
        versions: [String; 2],
        /// The frame.
        frame: u32,
    },
    /// The versions drew a frame at different sizes.
    Size {
        /// The versions' names.
        versions: [String; 2],
        /// The frame.
        frame: u32,
        /// Each version's output size and drawn size.
        sizes: [[[u32; 2]; 2]; 2],
    },
    /// A frame's time is not a positive number.
    Time {
        /// The version's name.
        version: String,
        /// The frame.
        frame: u32,
    },
    /// Too few pairs for an interval.
    TooFewPairs {
        /// The versions' names.
        versions: [String; 2],
        /// Pairs drawn.
        pairs: usize,
    },
}

impl fmt::Display for PairedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrameCount {
                versions: [a, b],
                frames: [m, n],
            } => write!(
                f,
                "refused, different number of frames: `{a}` drew {m} and `{b}` drew {n}"
            ),
            Self::FrameNumber {
                versions: [a, b],
                frames: [m, n],
            } => write!(
                f,
                "refused, different frame: `{a}` drew frame {m} against frame {n} of `{b}`"
            ),
            Self::Pose {
                versions: [a, b],
                frame,
            } => write!(
                f,
                "refused, different pose: `{a}` and `{b}` drew frame {frame} from different cameras"
            ),
            Self::Size {
                versions: [a, b],
                frame,
                sizes: [m, n],
            } => write!(
                f,
                "refused, different size: frame {frame} is {:?} drawn at {:?} in `{a}` and {:?} drawn at {:?} in `{b}`",
                m[0], m[1], n[0], n[1]
            ),
            Self::Time { version, frame } => write!(
                f,
                "refused, no usable time: frame {frame} of `{version}` has no positive GPU time"
            ),
            Self::TooFewPairs {
                versions: [a, b],
                pairs,
            } => write!(
                f,
                "refused, too few pairs: `{a}` and `{b}` drew {pairs}, and an interval needs {FEWEST_PAIRS}"
            ),
        }
    }
}

impl std::error::Error for PairedError {}

/// A median with its 95% confidence interval, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    /// The median.
    pub median: f64,
    /// Lower end of the 95% interval of the median.
    pub low: f64,
    /// Upper end of the 95% interval of the median.
    pub high: f64,
}

impl Interval {
    /// The end that lies further from zero, as a distance.
    #[must_use]
    pub fn reach(self) -> f64 {
        self.low.abs().max(self.high.abs())
    }
}

/// What a run says about the second version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The second version draws faster than the first.
    Faster,
    /// The second version draws slower than the first.
    Slower,
    /// The run cannot tell the two apart. This is neither "no difference" nor a win.
    CannotTell,
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Faster => "faster",
            Self::Slower => "slower",
            Self::CannotTell => "cannot tell",
        })
    }
}

/// One version's own middle frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnTime {
    /// Median whole-frame GPU time in milliseconds.
    pub gpu_ms: f64,
    /// Median processor time in milliseconds.
    pub cpu_ms: f64,
}

/// The gap between two versions, before it is held against what the run can resolve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gap {
    /// Second minus first, over the paired differences.
    pub interval: Interval,
    /// Each version's own times. Their difference is not the gap.
    pub own: [OwnTime; 2],
    /// Pairs counted. No pair is left out for being slow.
    pub pairs: usize,
}

/// The answer to one comparison.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// What the run says about the second version.
    pub answer: Answer,
    /// The gap between the two versions.
    pub gap: Gap,
    /// The first version against a second copy of itself.
    pub copy: Gap,
    /// The smallest gap this run can resolve, in milliseconds.
    pub resolves_ms: f64,
}

impl Turns {
    /// The gap between the two versions, second minus first.
    ///
    /// # Errors
    /// Refuses launches whose frames do not match, and fewer than [`FEWEST_PAIRS`] pairs.
    pub fn gap(&self) -> Result<Gap, PairedError> {
        let mut launches = Vec::with_capacity(self.launches.len());
        for launch in &self.launches {
            launches.push(self.differences(launch)?);
        }
        let pairs = launches.iter().map(Vec::len).sum();
        if pairs < FEWEST_PAIRS {
            return Err(PairedError::TooFewPairs {
                versions: self.versions.clone(),
                pairs,
            });
        }
        let own = [0, 1].map(|side| {
            let own = |time: fn(&Frame) -> f64| {
                let frames = self.launches.iter().flat_map(|launch| &launch.frames[side]);
                median(&mut frames.map(time).collect::<Vec<_>>())
            };
            OwnTime {
                gpu_ms: own(|frame| frame.gpu_ms),
                cpu_ms: own(|frame| frame.cpu_ms),
            }
        });
        Ok(Gap {
            interval: median_interval(&launches),
            own,
            pairs,
        })
    }

    fn differences(&self, launch: &Launch) -> Result<Vec<f64>, PairedError> {
        let versions = || self.versions.clone();
        let [first, second] = &launch.frames;
        if first.len() != second.len() {
            return Err(PairedError::FrameCount {
                versions: versions(),
                frames: [first.len(), second.len()],
            });
        }
        first
            .iter()
            .zip(second)
            .map(|(a, b)| {
                if a.frame != b.frame {
                    return Err(PairedError::FrameNumber {
                        versions: versions(),
                        frames: [a.frame, b.frame],
                    });
                }
                if !same_pose(&a.pose, &b.pose) {
                    return Err(PairedError::Pose {
                        versions: versions(),
                        frame: a.frame,
                    });
                }
                if (a.output, a.drawn) != (b.output, b.drawn) {
                    return Err(PairedError::Size {
                        versions: versions(),
                        frame: a.frame,
                        sizes: [[a.output, a.drawn], [b.output, b.drawn]],
                    });
                }
                for (side, frame) in [a, b].into_iter().enumerate() {
                    if !(frame.gpu_ms.is_finite() && frame.gpu_ms > 0.0 && frame.cpu_ms.is_finite())
                    {
                        return Err(PairedError::Time {
                            version: self.versions[side].clone(),
                            frame: frame.frame,
                        });
                    }
                }
                Ok(b.gpu_ms - a.gpu_ms)
            })
            .collect()
    }
}

/// Hold the gap between two versions against the first version timed against its own copy.
///
/// The second version is faster or slower only when the whole interval of the gap lies further
/// from zero than either end of the copy's interval. Anything else is [`Answer::CannotTell`].
///
/// # Errors
/// See [`Turns::gap`].
pub fn compare(versions: &Turns, copy: &Turns) -> Result<Finding, PairedError> {
    let gap = versions.gap()?;
    let copy = copy.gap()?;
    let resolves_ms = copy.interval.reach();
    let answer = if gap.interval.low > resolves_ms {
        Answer::Slower
    } else if gap.interval.high < -resolves_ms {
        Answer::Faster
    } else {
        Answer::CannotTell
    };
    Ok(Finding {
        answer,
        gap,
        copy,
        resolves_ms,
    })
}

fn same_pose(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a - b).abs() <= POSE_TOLERANCE * a.abs().max(b.abs()).max(1.0))
}

/// The median, reordering `values`. An even count gives the mean of the middle two, so negating
/// every value negates the median exactly.
fn median(values: &mut [f64]) -> f64 {
    let middle = values.len() / 2;
    let odd = values.len() % 2 == 1;
    let (below, &mut upper, _) = values.select_nth_unstable_by(middle, f64::total_cmp);
    if odd {
        return upper;
    }
    let lower = below.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    f64::midpoint(lower, upper)
}

/// The median of every launch's differences together, with the interval from resampling stretches
/// of neighbouring pairs. A stretch never joins two launches; it wraps round within its own.
fn median_interval(launches: &[Vec<f64>]) -> Interval {
    let mut pool: Vec<f64> = launches.concat();
    let centre = median(&mut pool);
    // A fixed seed: the same frames always give the same interval.
    let mut draws = Draws(0x7468_7275_6d20_7061);
    let mut medians: Vec<f64> = (0..RESAMPLES)
        .map(|_| {
            pool.clear();
            for launch in launches.iter().filter(|launch| !launch.is_empty()) {
                let end = pool.len() + launch.len();
                while pool.len() < end {
                    let start = draws.below(launch.len());
                    let stretch = STRETCH_PAIRS.min(end - pool.len());
                    pool.extend((0..stretch).map(|k| launch[(start + k) % launch.len()]));
                }
            }
            median(&mut pool)
        })
        .collect();
    medians.sort_by(f64::total_cmp);
    Interval {
        median: centre,
        low: medians[TAIL],
        high: medians[RESAMPLES - 1 - TAIL],
    }
}

/// `SplitMix64`: enough randomness to pick where a stretch starts.
struct Draws(u64);

impl Draws {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the remainder is below a slice length"
    )]
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) % count as u64) as usize
    }
}
