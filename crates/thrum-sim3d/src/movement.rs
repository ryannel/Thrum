use thrum_core::profile::{Number, StateEncode};

use crate::{
    ColliderIndex, FixedLevel, MAX_HALF_GAP_MOTION, PrimitiveId, QueryError, Shape, SweepGap,
    Vector3, n, sweep::validate_motions,
};

mod path;
mod scene;
mod slide;

use path::Path;
use scene::Scene;
use slide::{Foot, Planes, clip, slide, try_snap};

/// Maximum length of a requested kinematic motion, in world units.
pub const MAX_MOVE_MOTION: i32 = MAX_HALF_GAP_MOTION;

/// Denominator of the resting skin, twice the contact tolerance.
pub const MOVE_SKIN_DENOMINATOR: i32 = crate::CONTACT_TOLERANCE_DENOMINATOR / 2;

/// Maximum number of returned contacts. Initial contacts take precedence.
pub const MAX_MOVE_CONTACTS: usize = 16;

/// Maximum number of returned path legs, including a final rest.
pub const MAX_MOVE_LEGS: usize = 12;

/// A collider index to meet during a move, with an optional self exclusion.
#[derive(Clone, Copy)]
pub struct MoveIndex<'a> {
    /// Index of one layer.
    pub index: &'a ColliderIndex,
    /// Slots excluded from this index only, such as the mover's own parts.
    pub omit: &'a [u32],
}

/// Fixed and indexed collision to meet during a move.
#[derive(Clone, Copy, Default)]
pub struct MoveScene<'a> {
    /// Fixed level and selected layers, if any.
    pub fixed: Option<(&'a FixedLevel, u64)>,
    /// Indexes in the order used to break contact ties.
    pub indexes: &'a [MoveIndex<'a>],
}

/// Up, slope limit and optional ground following distances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSettings {
    /// Unit up direction.
    pub up: Vector3,
    /// Cosine of the steepest walkable slope, from zero through one.
    pub slope_limit: Number,
    /// Maximum stair rise, from the floor the step begins on. Zero disables climbing. Within it a
    /// rounded mover also stands on the rim of a walkable face, however steep the contact, so it
    /// rolls over a stair's edge. A higher rim is a wall, however shallow the contact.
    pub step_height: Number,
    /// Maximum downward floor search. Zero disables snapping. With it, a mover that begins on a
    /// floor and does not rise spends no motion pressing into that floor: the snap holds it there.
    pub snap_distance: Number,
}

impl Default for MoveSettings {
    fn default() -> Self {
        Self {
            up: Vector3::AXES[1],
            slope_limit: n(3) / n(4),
            step_height: Number::ZERO,
            snap_distance: Number::ZERO,
        }
    }
}

/// Identity of the struck primitive. Fixed primitives precede indexes on ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MoveTarget {
    /// A fixed piece and, for a mesh or heightfield, its triangle.
    Fixed(PrimitiveId),
    /// A collider supplied through an index.
    Indexed {
        /// Position in the supplied index slice.
        index: usize,
        /// Slot within that index.
        slot: u32,
    },
}

/// Surface class relative to the move's up direction and slope limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// A walkable surface facing up.
    Floor,
    /// A surface facing down within the slope limit.
    Ceiling,
    /// A surface outside both slope cones.
    Wall,
}

/// A surface found along the move or within the skin of its final pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSurface {
    /// Identity of the struck primitive.
    pub target: MoveTarget,
    /// Surface class.
    pub class: Surface,
    /// Outward unit normal.
    pub normal: Vector3,
    /// Witness point on the struck shape.
    pub point: Vector3,
}

/// A contact on the accepted path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveContact {
    /// Struck surface.
    pub surface: MoveSurface,
    /// Initial penetration beyond the contact tolerance, or zero.
    pub depth: Number,
    /// Mover position when the contact was taken.
    pub mover_position: Vector3,
    /// Share of the tick at that position.
    pub fraction: Number,
    /// Motion still available before clipping at this contact.
    pub motion_left: Vector3,
}

/// Straight movement over a share of the tick. Only the last leg can be a rest.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MoveLeg {
    /// Position at the start of the leg.
    pub start: Vector3,
    /// Position at the end of the leg.
    pub end: Vector3,
    /// Share of the tick at the start.
    pub start_time: Number,
    /// Share of the tick at the end.
    pub end_time: Number,
}

/// Surfaces within the skin of the final shape, ordered by proximity then identity within each class.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MoveResting {
    /// Closest walkable surface.
    pub floor: Option<MoveSurface>,
    /// Closest wall.
    pub wall: Option<MoveSurface>,
    /// Closest ceiling.
    pub ceiling: Option<MoveSurface>,
}

/// Result of one kinematic tick. Positions use the centre of a sphere or cuboid
/// and the first endpoint of a capsule, matching the shape's translation anchor.
#[derive(Debug, Clone)]
pub struct MoveResult {
    /// Final position of the mover's anchor.
    pub end: Vector3,
    /// Whether contact or a domain limit curtailed the requested motion.
    pub blocked: bool,
    /// Supplied velocity after contact constraints.
    pub velocity: Vector3,
    /// Surfaces within the skin of the final shape.
    pub resting: MoveResting,
    /// Exact pair tests, including discarded trials. A pair a cheap bound parts is not one.
    pub pair_tests: usize,
    path: Path,
    planes: Planes,
    settings: MoveSettings,
}

impl MoveResult {
    /// Accepted path, including a rest if time remains.
    pub fn legs(&self) -> &[MoveLeg] {
        self.path.legs()
    }

    /// Remove what the move's contacts stopped from a velocity. A floor stops a fall and never
    /// lifts, so a walker that reaches the top of a slope does not leave it.
    pub fn slide(&self, velocity: Vector3) -> Vector3 {
        self.planes.stop(velocity, self.settings)
    }

    /// Contacts in time order, with fixed and index identities breaking initial ties.
    pub fn contacts(&self) -> impl ExactSizeIterator<Item = &MoveContact> {
        self.path.contacts()
    }
}

impl MoveSettings {
    fn validate(self, velocity: Vector3) -> Result<(), QueryError> {
        if !self.up.is_finite()
            || !velocity.is_finite()
            || ![self.slope_limit, self.step_height, self.snap_distance]
                .iter()
                .all(StateEncode::is_finite)
        {
            return Err(QueryError::NonFinite);
        }
        if (self.up.length() - Number::ONE).abs() > Number::ONE / n(1 << 20) {
            return Err(QueryError::MoveUpNotUnit);
        }
        if self.slope_limit < Number::ZERO || self.slope_limit > Number::ONE {
            return Err(QueryError::MoveSlopeOutsideRange);
        }
        if self.step_height < Number::ZERO || self.snap_distance < Number::ZERO {
            return Err(QueryError::MoveDistanceNegative);
        }
        Ok(())
    }

    fn classify(self, normal: Vector3) -> Surface {
        let cosine = self.up.dot(normal);
        if cosine >= self.slope_limit {
            Surface::Floor
        } else if -cosine >= self.slope_limit {
            Surface::Ceiling
        } else {
            Surface::Wall
        }
    }

    fn horizontal(self, motion: Vector3) -> Vector3 {
        motion - self.up * motion.dot(self.up)
    }
}

fn skin() -> Number {
    Number::ONE / n(MOVE_SKIN_DENOMINATOR)
}

fn ride() -> Number {
    SweepGap::Tolerance.units() * n(3) / n(4)
}

/// Sweep, slide and optionally follow the ground over one kinematic tick.
///
/// A floor that has risen into the mover's foot, by no more than a stair, lifts it: the move ends
/// on top of that floor. Nothing else pushes a mover out of what it begins inside.
///
/// The move owns no world state. Translate the supplied shape by the difference
/// between its original anchor and the returned end to use its final pose.
///
/// # Errors
/// Returns the faulty shape, motion, velocity or settings input.
pub fn move_shape(
    mover: Shape,
    motion: Vector3,
    velocity: Vector3,
    sources: MoveScene<'_>,
    settings: MoveSettings,
) -> Result<MoveResult, QueryError> {
    mover.validate()?;
    validate_motions(mover, motion, None, SweepGap::HalfTolerance)?;
    settings.validate(velocity)?;
    let scene = Scene::new(sources, settings, mover);
    let start = mover.reference();
    let grounded = scene.resting(start).floor.is_some();
    let held = grounded
        && settings.snap_distance > Number::ZERO
        && motion.dot(settings.up) <= Number::ZERO
        && velocity.dot(settings.up) <= Number::ZERO;
    let motion = if held {
        settings.horizontal(motion)
    } else {
        motion
    };
    let mut path = Path::new(start);
    scene.initial_contacts(&mut path, motion);
    let mut step = None;
    let foot = if grounded { Foot::Ground } else { Foot::Air };
    let mut state = slide(&scene, &mut path, motion, foot, &mut step);
    if let Some(step) = step {
        state.try_step(&scene, &mut path, &step);
    }
    if grounded
        && motion.dot(settings.up) <= Number::ZERO
        && velocity.dot(settings.up) <= Number::ZERO
    {
        try_snap(&scene, &mut path);
    }
    let end = scene.stand(path.position());
    path.travel(end, path.time());
    let resting = scene.resting(end);
    let mut planes = state.planes;
    for surface in [resting.floor, resting.wall, resting.ceiling]
        .into_iter()
        .flatten()
    {
        planes.push(surface, grounded, settings);
    }
    path.finish();
    Ok(MoveResult {
        end,
        blocked: state.blocked,
        velocity: clip(velocity, &planes, settings),
        resting,
        pair_tests: scene.pair_tests(),
        path,
        planes,
        settings,
    })
}
