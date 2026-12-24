//! Line up two takes at one moment of their turns.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    identity::TakeId,
    take::{FrameRecord, Take},
};

/// The view a submission was drawn with, so two pictures can be known to frame the same thing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum CameraDescriptor {
    /// A 2D view.
    #[serde(rename = "2d")]
    Flat {
        /// World point at the middle of the view.
        centre: [f64; 2],
        /// Pixels one world unit covers.
        pixels_per_unit: f64,
    },
    /// A 3D view.
    #[serde(rename = "3d")]
    Solid {
        /// Where the camera is.
        eye: [f64; 3],
        /// The way it looks.
        forward: [f64; 3],
        /// The way that is up in the picture.
        up: [f64; 3],
        /// Its vertical field of view, in degrees.
        fov: f64,
    },
}

/// One side of a comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// The first take.
    Before,
    /// The second take.
    After,
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Before => "before",
            Self::After => "after",
        })
    }
}

/// Why two takes are not a matched before and after at a moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Unpaired {
    /// One take has no frame at that offset and fraction.
    NoFrame(Side),
    /// The frames interpolate from different ticks of the turn.
    OlderTick([i128; 2]),
    /// The frames come from different named views.
    View([String; 2]),
    /// The pictures have different sizes.
    Extent([[u32; 2]; 2]),
    /// One frame recorded no camera, so nothing shows that the framing matches.
    NoCamera(Side),
    /// The cameras look at different points.
    CameraCentre([[f64; 2]; 2]),
    /// The cameras draw at different scales.
    CameraScale([f64; 2]),
    /// One picture is of a 2D scene and the other of a 3D one.
    CameraKind,
    /// The 3D cameras are in different places.
    CameraPlace([[f64; 3]; 2]),
    /// The 3D cameras look different ways, or lean differently.
    CameraDirection([[f64; 3]; 2]),
    /// The 3D cameras have different fields of view.
    CameraFov([f64; 2]),
}

impl Unpaired {
    /// Stable name for tools.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NoFrame(_) => "missing-frame",
            Self::OlderTick(_) => "older-tick-differs",
            Self::View(_) => "view-differs",
            Self::Extent(_) => "extent-differs",
            Self::NoCamera(_) => "camera-missing",
            Self::CameraCentre(_) => "camera-centre-differs",
            Self::CameraScale(_) => "camera-scale-differs",
            Self::CameraKind => "camera-kind-differs",
            Self::CameraPlace(_) => "camera-place-differs",
            Self::CameraDirection(_) => "camera-direction-differs",
            Self::CameraFov(_) => "camera-fov-differs",
        }
    }
}

impl fmt::Display for Unpaired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFrame(side) => {
                write!(
                    f,
                    "the {side} take has no frame at this offset and fraction"
                )
            }
            Self::OlderTick([a, b]) => write!(
                f,
                "the frames blend from different ticks: offset {a} before, {b} after"
            ),
            Self::View([a, b]) => write!(f, "the views differ: {a} before, {b} after"),
            Self::Extent([[aw, ah], [bw, bh]]) => write!(
                f,
                "the picture sizes differ: {aw} × {ah} before, {bw} × {bh} after"
            ),
            Self::NoCamera(side) => write!(f, "the {side} frame recorded no camera"),
            Self::CameraCentre([[ax, ay], [bx, by]]) => {
                let [ax, ay, bx, by] = [ax, ay, bx, by].map(|value| short(*value));
                write!(
                    f,
                    "the camera centres differ: ({ax}, {ay}) before, ({bx}, {by}) after"
                )
            }
            Self::CameraScale([a, b]) => {
                let [a, b] = [a, b].map(|value| short(*value));
                write!(
                    f,
                    "the camera scales differ: {a} pixels per unit before, {b} after"
                )
            }
            Self::CameraKind => f.write_str("one scene is 2D and the other 3D"),
            Self::CameraPlace([a, b]) => write!(
                f,
                "the cameras are in different places: {} before, {} after",
                point(a),
                point(b)
            ),
            Self::CameraDirection([a, b]) => write!(
                f,
                "the cameras look different ways: {} before, {} after",
                point(a),
                point(b)
            ),
            Self::CameraFov([a, b]) => {
                let [a, b] = [a, b].map(|value| short(*value));
                write!(
                    f,
                    "the fields of view differ: {a} degrees before, {b} after"
                )
            }
        }
    }
}

/// A camera's number as a person writes it. The engine's are single precision, whose extra digits
/// say nothing.
fn short(value: f64) -> f64 {
    (value * 1e4).round() / 1e4
}

fn point(at: &[f64; 3]) -> String {
    let [x, y, z] = at.map(short);
    format!("({x}, {y}, {z})")
}

/// One side's frame in a comparison.
#[derive(Clone, Debug, PartialEq)]
pub struct ComparedFrame {
    /// Take that holds the frame.
    pub take: TakeId,
    /// The frame's record.
    pub frame: FrameRecord,
}

/// Two takes at one offset and fraction of their turns.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    /// The first take's frame there, if it has one.
    pub before: Option<ComparedFrame>,
    /// The second take's frame there, if it has one.
    pub after: Option<ComparedFrame>,
    /// Why the two are not a matched pair. `None` means they are paired.
    pub unpaired: Option<Unpaired>,
    /// Whether the pictures differ. Known only for a pair whose frames both had a picture.
    pub pixels_changed: Option<bool>,
}

/// Compare two takes at a turn offset and fraction.
///
/// Offsets count from each take's own start tick, so a turn that began a tick later still lines
/// up. Two submissions of one paused tick are told apart by their cameras and extents: a matching
/// pair is found if there is one.
#[must_use]
pub fn compare(before: &Take, after: &Take, offset: u64, fraction: f64) -> Comparison {
    let left: Vec<_> = at(before, offset, fraction).collect();
    line_up(before, &left, after, offset, fraction)
}

/// Compare one frame of a take with another take at the same offset and fraction.
#[must_use]
pub fn compare_frame(before: &Take, frame: &FrameRecord, after: &Take) -> Comparison {
    let offset = frame.newer_tick.saturating_sub(before.start_state.tick);
    line_up(before, &[frame], after, offset, frame.fraction)
}

fn at(take: &Take, offset: u64, fraction: f64) -> impl Iterator<Item = &FrameRecord> {
    take.captures.iter().filter(move |frame| {
        frame.newer_tick.checked_sub(take.start_state.tick) == Some(offset)
            && frame.fraction.to_bits() == fraction.to_bits()
    })
}

fn line_up(
    before: &Take,
    left: &[&FrameRecord],
    after: &Take,
    offset: u64,
    fraction: f64,
) -> Comparison {
    let right: Vec<_> = at(after, offset, fraction).collect();
    let starts = [before.start_state.tick, after.start_state.tick];
    let pair = left
        .iter()
        .flat_map(|a| right.iter().map(move |b| (a, b)))
        .find(|(a, b)| difference(a, b, starts).is_none());
    let (a, b) = pair.map_or_else(
        || (left.first().copied(), right.first().copied()),
        |(a, b)| (Some(*a), Some(*b)),
    );
    let unpaired = match (a, b) {
        (None, _) => Some(Unpaired::NoFrame(Side::Before)),
        (_, None) => Some(Unpaired::NoFrame(Side::After)),
        (Some(a), Some(b)) => difference(a, b, starts),
    };
    let pixels_changed = match (a, b) {
        (Some(a), Some(b)) if unpaired.is_none() => a
            .picture
            .as_ref()
            .zip(b.picture.as_ref())
            .map(|(a, b)| a.hash != b.hash),
        _ => None,
    };
    let side = |take: &Take, frame: Option<&FrameRecord>| {
        frame.map(|frame| ComparedFrame {
            take: take.id,
            frame: frame.clone(),
        })
    };
    Comparison {
        before: side(before, a),
        after: side(after, b),
        unpaired,
        pixels_changed,
    }
}

#[expect(
    clippy::float_cmp,
    reason = "a camera that moved at all frames another picture"
)]
fn difference(a: &FrameRecord, b: &FrameRecord, starts: [u64; 2]) -> Option<Unpaired> {
    // A frame drawn while its turn's first tick was committing blends from the tick before it.
    let older = [(a, starts[0]), (b, starts[1])]
        .map(|(frame, start)| i128::from(frame.older_tick) - i128::from(start));
    if older[0] != older[1] {
        return Some(Unpaired::OlderTick(older));
    }
    if a.view != b.view {
        return Some(Unpaired::View([a.view.clone(), b.view.clone()]));
    }
    if a.extent != b.extent {
        return Some(Unpaired::Extent([a.extent, b.extent]));
    }
    let Some(before) = a.camera else {
        return Some(Unpaired::NoCamera(Side::Before));
    };
    let Some(after) = b.camera else {
        return Some(Unpaired::NoCamera(Side::After));
    };
    match (before, after) {
        (
            CameraDescriptor::Flat {
                centre: a_centre,
                pixels_per_unit: a_scale,
            },
            CameraDescriptor::Flat {
                centre: b_centre,
                pixels_per_unit: b_scale,
            },
        ) => {
            if a_centre != b_centre {
                return Some(Unpaired::CameraCentre([a_centre, b_centre]));
            }
            (a_scale != b_scale).then_some(Unpaired::CameraScale([a_scale, b_scale]))
        }
        (
            CameraDescriptor::Solid {
                eye: a_eye,
                forward: a_forward,
                up: a_up,
                fov: a_fov,
            },
            CameraDescriptor::Solid {
                eye: b_eye,
                forward: b_forward,
                up: b_up,
                fov: b_fov,
            },
        ) => {
            if a_eye != b_eye {
                return Some(Unpaired::CameraPlace([a_eye, b_eye]));
            }
            if a_forward != b_forward {
                return Some(Unpaired::CameraDirection([a_forward, b_forward]));
            }
            if a_up != b_up {
                return Some(Unpaired::CameraDirection([a_up, b_up]));
            }
            (a_fov != b_fov).then_some(Unpaired::CameraFov([a_fov, b_fov]))
        }
        _ => Some(Unpaired::CameraKind),
    }
}
