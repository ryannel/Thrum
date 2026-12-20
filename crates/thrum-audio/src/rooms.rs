//! Game-side queries and the compact state passed to the pull.
use crate::SAMPLE_RATE;

/// Optional two-room acoustics. Distances use the same units as placement.
#[derive(Clone, Copy, Debug)]
pub struct RoomConfig {
    /// Maximum complete set of openings to consider.
    pub candidates: usize,
    /// Distance travelled in one second.
    pub speed: f32,
    /// Maximum extra propagation time in mix frames (up to one second).
    pub delay_frames: u32,
    /// Fraction of the placed signal sent to the room, from zero to one.
    pub send: f32,
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            candidates: 8,
            speed: 343.,
            delay_frames: 1024,
            send: 0.5,
        }
    }
}

impl RoomConfig {
    /// Calculate on the game side, including when forwarding the result to
    /// the Chrome page handle from a separate game module.
    pub fn path(self, scene: &impl RoomScene, source: [f32; 3], listener: [f32; 3]) -> RoomPath {
        if !source.into_iter().chain(listener).all(f32::is_finite) {
            return RoomPath::Unknown;
        }
        query(scene, self.candidates, source, listener).unwrap_or(RoomPath::Unknown)
    }

    pub(crate) fn valid(self, emitters: usize) -> bool {
        self.speed.is_finite()
            && self.speed > 0.
            && self.delay_frames <= SAMPLE_RATE
            && (0.0..=1.0).contains(&self.send)
            && emitters <= isize::MAX as usize / ((self.delay_frames as usize + 2) * 4 + 128)
    }
}

/// One committed scene revision. Return None for missing coverage, incomplete
/// openings or a failed segment query. True means the whole segment is clear.
pub trait RoomScene {
    /// Complete set of candidate points joining the covered rooms.
    fn openings(&self) -> Option<&[[f32; 3]]>;
    /// First-hit query in the same revision, including both endpoints.
    fn clear(&self, from: [f32; 3], to: [f32; 3]) -> Option<bool>;
}

/// Propagation result. Length includes the direct distance, even for transmission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RoomPath {
    /// Unobstructed.
    Direct(f64),
    /// Shortest clear pair of legs.
    Opening(f64),
    /// Through the wall.
    Occluded(f64),
    /// Unavailable or disabled. Play with distance alone.
    Unknown,
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn query(
    scene: &impl RoomScene,
    limit: usize,
    source: [f32; 3],
    listener: [f32; 3],
) -> Option<RoomPath> {
    let points = scene.openings()?;
    if points.len() > limit || !points.iter().flatten().all(|x| x.is_finite()) {
        return None;
    }
    let direct = distance(source, listener);
    if scene.clear(source, listener)? {
        return Some(RoomPath::Direct(direct));
    }
    let mut shortest = f64::INFINITY;
    for &p in points {
        if scene.clear(source, p)? && scene.clear(p, listener)? {
            shortest = shortest.min(distance(source, p) + distance(p, listener));
        }
    }
    Some(if shortest.is_finite() {
        RoomPath::Opening(shortest)
    } else {
        RoomPath::Occluded(direct)
    })
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Path {
    #[default]
    Dry,
    Direct,
    Opening(u32),
    Wall,
}

impl Path {
    pub(crate) fn new(
        result: RoomPath,
        config: RoomConfig,
        source: [f32; 3],
        listener: [f32; 3],
    ) -> Self {
        match result {
            RoomPath::Direct(_) => Self::Direct,
            RoomPath::Occluded(_) => Self::Wall,
            RoomPath::Unknown => Self::Dry,
            RoomPath::Opening(length) => {
                let extra = length - distance(source, listener);
                let frames = extra * f64::from(SAMPLE_RATE) / f64::from(config.speed);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "nonnegative rounded frames capped by configured capacity"
                )]
                let delay = frames.round().clamp(0., f64::from(config.delay_frames)) as u32;
                Self::Opening(delay)
            }
        }
    }
}
