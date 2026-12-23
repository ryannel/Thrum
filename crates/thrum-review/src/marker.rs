use std::{fmt, str::FromStr};

use crate::{
    ReviewError,
    identity::{ProjectId, TakeId},
    store::TakeStore,
    take::{FrameRecord, PictureStatus, Take},
};

/// The most characters a marker has.
pub const MAX_MARKER_LEN: usize = 160;

/// Marker version this crate writes and reads.
pub(crate) const VERSION: u32 = 1;

const PREFIX: &str = "thrum";

/// Steps a point's share is kept in. A click on any pixel of an extent up to this size survives
/// the round trip.
const POINT_STEPS: u32 = 100_000;

/// One line of plain text that names one retained frame, and optionally a point in it.
///
/// It reads `thrum1:<project>:<take>:f<frame>:t<tick>:<fraction>`, with `:<x>,<y>` after it when
/// it has a point. A frame has exactly one marker, so equal text means the same frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    /// Project whose store holds the take.
    pub project: ProjectId,
    /// Take that holds the frame.
    pub take: TakeId,
    /// Index of the frame record within the take.
    pub frame_index: u32,
    /// Newer committed tick the frame drew.
    pub tick: u64,
    /// Interpolation fraction the frame drew, from 0 through 1.
    pub fraction: f64,
    /// Point in the frame, if one was picked.
    pub point: Option<MarkerPoint>,
}

impl Marker {
    /// Name one frame of an opened take.
    ///
    /// # Errors
    /// Returns [`ReviewError::MarkerFrameMissing`] if the take has no such frame, or
    /// [`ReviewError::MarkerTooLong`] if the text would pass [`MAX_MARKER_LEN`].
    pub fn for_frame(
        take: &Take,
        frame_index: u32,
        point: Option<MarkerPoint>,
    ) -> Result<Self, ReviewError> {
        let (frame, _) = frame_of(take, frame_index)?;
        let marker = Self {
            project: take.project_id.clone(),
            take: take.id,
            frame_index,
            tick: frame.newer_tick,
            fraction: frame.fraction,
            point,
        };
        let length = marker.to_string().len();
        if length > MAX_MARKER_LEN {
            return Err(ReviewError::MarkerTooLong { length });
        }
        Ok(marker)
    }
}

impl fmt::Display for Marker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{PREFIX}{VERSION}:{}:{}:f{}:t{}:{}",
            self.project,
            self.take,
            self.frame_index,
            self.tick,
            shortest(self.fraction)
        )?;
        if let Some(point) = self.point {
            write!(f, ":{point}")?;
        }
        Ok(())
    }
}

/// The shorter of the two texts that read back as exactly `value`.
fn shortest(value: f64) -> String {
    let plain = value.to_string();
    let scientific = format!("{value:e}");
    if scientific.len() < plain.len() {
        scientific
    } else {
        plain
    }
}

impl FromStr for Marker {
    type Err = ReviewError;

    /// Read a marker. White space around it is ignored, because a paste often brings some.
    fn from_str(text: &str) -> Result<Self, ReviewError> {
        let text = text.trim();
        let mut fields = text.split(':');
        let version = fields
            .next()
            .and_then(|head| head.strip_prefix(PREFIX))
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| malformed(format!("it does not start with `{PREFIX}{VERSION}:`")))?;
        // Refuse the version before the rest, which another version may write differently.
        if version != VERSION.to_string() {
            return Err(ReviewError::UnsupportedMarkerVersion {
                version: version.to_owned(),
            });
        }
        if text.len() > MAX_MARKER_LEN {
            return Err(malformed(format!(
                "it has {} characters, over the limit of {MAX_MARKER_LEN}",
                text.len()
            )));
        }
        let mut field = |name: &str| {
            fields
                .next()
                .ok_or_else(|| malformed(format!("it ends before its {name}")))
        };
        let project = ProjectId::parse(field("project")?)
            .map_err(|_| malformed("its project is not a project identifier"))?;
        let take = TakeId::from_hex(field("take")?)
            .ok_or_else(|| malformed("its take is not 64 lowercase hexadecimal digits"))?;
        let frame_index = field("frame")?
            .strip_prefix('f')
            .and_then(|digits| digits.parse().ok())
            .ok_or_else(|| malformed("its frame is not `f` and a frame index"))?;
        let tick = field("tick")?
            .strip_prefix('t')
            .and_then(|digits| digits.parse().ok())
            .ok_or_else(|| malformed("its tick is not `t` and a tick number"))?;
        let fraction = field("fraction")?
            .parse()
            .ok()
            .filter(|value: &f64| value.is_sign_positive() && *value <= 1.0)
            .ok_or_else(|| malformed("its fraction is not a number from 0 through 1"))?;
        let point = fields.next().map(MarkerPoint::from_str).transpose()?;
        if fields.next().is_some() {
            return Err(malformed("it goes on after its point"));
        }
        let marker = Self {
            project,
            take,
            frame_index,
            tick,
            fraction,
            point,
        };
        // One frame has one text, so markers can be compared and searched for as text.
        if marker.to_string() != text {
            return Err(malformed(format!(
                "a number is not in its shortest form; expected `{marker}`"
            )));
        }
        Ok(marker)
    }
}

fn malformed(reason: impl Into<String>) -> ReviewError {
    ReviewError::MalformedMarker {
        reason: reason.into(),
    }
}

/// A point in a frame as a share of its width and height, from the top left.
///
/// Held in steps of 1/100,000, so the point read back from a marker is the one written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkerPoint {
    x: u32,
    y: u32,
}

impl MarkerPoint {
    /// The nearest point a marker can hold to `x` of the width and `y` of the height.
    ///
    /// # Errors
    /// Returns [`ReviewError::MalformedMarker`] unless both are from 0 through 1.
    pub fn new(x: f64, y: f64) -> Result<Self, ReviewError> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the share is checked to be from 0 through 1"
        )]
        let steps = |share: f64| {
            (0.0..=1.0)
                .contains(&share)
                .then(|| (share * f64::from(POINT_STEPS)).round() as u32)
                .ok_or_else(|| malformed("a point's x and y are shares from 0 through 1"))
        };
        Ok(Self {
            x: steps(x)?,
            y: steps(y)?,
        })
    }

    /// The point as shares `[x, y]` of the frame.
    #[must_use]
    pub fn share(self) -> [f64; 2] {
        [self.x, self.y].map(|steps| f64::from(steps) / f64::from(POINT_STEPS))
    }

    /// The pixel `[x, y]` the point falls in, in a frame of `extent`.
    #[must_use]
    pub fn pixel(self, extent: [u32; 2]) -> [u32; 2] {
        let along = |steps: u32, size: u32| {
            let pixel = u64::from(steps) * u64::from(size) / u64::from(POINT_STEPS);
            // The far edge belongs to the last pixel.
            u32::try_from(pixel)
                .unwrap_or(u32::MAX)
                .min(size.saturating_sub(1))
        };
        [along(self.x, extent[0]), along(self.y, extent[1])]
    }
}

impl fmt::Display for MarkerPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x, y] = self.share();
        write!(f, "{x},{y}")
    }
}

impl FromStr for MarkerPoint {
    type Err = ReviewError;

    fn from_str(text: &str) -> Result<Self, ReviewError> {
        let (x, y) = text
            .split_once(',')
            .and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)))
            .ok_or_else(|| malformed("a point is written `x,y`"))?;
        Self::new(x, y)
    }
}

/// A marker's point in the frame it was picked in.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedPoint {
    /// Shares `[x, y]` of the frame.
    pub share: [f64; 2],
    /// Pixel `[x, y]` of the recorded extent.
    pub pixel: [u32; 2],
    /// Name of the object drawn there, when one is known. A take records none yet, so a point
    /// over the sky and a point over a ship both have `None`.
    pub object: Option<String>,
}

/// The one frame a marker names, as its take recorded it.
#[derive(Clone, Debug)]
pub struct ResolvedMarker {
    /// Marker that was resolved.
    pub marker: Marker,
    /// Verified take that holds the frame.
    pub take: Take,
    /// The frame's record, which outlives its picture.
    pub frame: FrameRecord,
    /// Whether the frame's picture is still kept.
    pub picture: PictureStatus,
    /// The marker's point in the frame's own extent.
    pub point: Option<ResolvedPoint>,
}

impl TakeStore {
    /// Find the frame a marker names, using only this store.
    ///
    /// # Errors
    /// Returns [`ReviewError::ForeignProject`] for another project's marker, before any take is
    /// looked for, [`ReviewError::TakeNotFound`] if the take is not kept here, and
    /// [`ReviewError::MarkerFrameMissing`] or [`ReviewError::MarkerTimeMismatch`] if the take does
    /// not hold the marked frame. No other frame is ever offered in its place. A take that fails
    /// verification is refused as [`TakeStore::open_take`] refuses it.
    pub fn resolve(&self, marker: &Marker) -> Result<ResolvedMarker, ReviewError> {
        if marker.project != *self.project_id() {
            return Err(ReviewError::ForeignProject {
                expected: self.project_id().clone(),
                actual: marker.project.clone(),
            });
        }
        let take = self.open_take(marker.take)?;
        let (frame, picture) = frame_of(&take, marker.frame_index)?;
        let (frame, picture) = (frame.clone(), picture.clone());
        let marked = (marker.tick, marker.fraction);
        let recorded = (frame.newer_tick, frame.fraction);
        if marked != recorded {
            return Err(ReviewError::MarkerTimeMismatch {
                frame_index: marker.frame_index,
                marked,
                recorded,
            });
        }
        let point = marker.point.map(|point| ResolvedPoint {
            share: point.share(),
            pixel: point.pixel(frame.extent),
            object: None,
        });
        Ok(ResolvedMarker {
            marker: marker.clone(),
            take,
            frame,
            picture,
            point,
        })
    }
}

fn frame_of(take: &Take, frame_index: u32) -> Result<(&FrameRecord, &PictureStatus), ReviewError> {
    take.captures
        .iter()
        .zip(&take.picture_statuses)
        .find(|(frame, _)| frame.frame_index == frame_index)
        .ok_or(ReviewError::MarkerFrameMissing {
            take: take.id,
            frame_index,
            frame_count: take.captures.len(),
        })
}
