//! The herd: ground characters that each hold a NAVIGATION route, steer to
//! the corner it gives with the flock terms beside it, and take avoidance's
//! answer as the final word, against each other and against the mesh's
//! boundary edges.

use std::sync::atomic::{AtomicU64, Ordering};

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateEncode, Vector, random},
    sim::Executor,
};
use thrum_nav::{Demand, Interest, NavMesh, Next, NoStore, RouteRequest, TileBuilder};
use thrum_npc::{
    AvoidCounts, AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Edge, EdgeKind, EdgeSource,
    GatherCounts, Group, Limits, NeighbourPass, Weighted, arrive, combine, keep_apart,
    keep_together, match_heading, seek,
};
use thrum_sim3d::{Collider, ColliderIndex, FixedLevel, MoveScene, Shape, Vector3, move_shape};

use super::{across, dt, flat, n, num};
use crate::navigation::{NavValley, walker};

/// Per-tick allowance of the route pass, in polygons the served searches visit.
pub(super) const ROUTE_ALLOWANCE: u64 = 8_000;
/// Per-tick allowance of tiles on demand, in admitted cost.
const TILE_ALLOWANCE: u64 = 12_000;
/// How near a route's goal, across the ground, counts as arrived.
const ARRIVAL: f32 = 0.35;
/// Least distance between two places on the bank: room for a third body to
/// walk between two standing, with a body's width to spare.
const PLACE_SPACING: f32 = 2.5;
/// Least clearance across the ground between a place and a bank boulder, so a
/// member standing at its place never narrows a way between boulders: room
/// for a body to walk between them.
const PLACE_CLEARANCE: f32 = 1.75;
/// A member held up within this distance of its place stands where it is.
const NEAR_PLACE: f32 = 2.0;
/// Least distance across the ground between a place and a drinking spot: room for a member to
/// walk up to the spot and stand at it between the places either side.
const SPOT_CLEARANCE: f32 = 3.0;
/// How far back from the waterline a drinking spot stands: a body's radius, so the head reaches
/// over the water.
const SPOT_BACK: f32 = 0.5;
/// Share of its walking speed a member steps down the bank or back up it at.
const STEP_PACE: f32 = 0.75;
/// How near the approach a member on its way to a spot below the mesh starts its step down: from
/// its waiting place beside the approach too.
const APPROACH_REACH: f32 = 2.2;

/// How near a held-up walker a member standing in its way steps aside for it.
const MAKE_WAY_NEAR: f32 = 1.6;
/// How far aside it steps, the first of these with room.
const MAKE_WAY_STEP: [f32; 3] = [1.5, 2.0, 1.0];
/// How far along a held-up walker's way, and how far either side of it, a member stepping aside
/// keeps clear.
const MAKE_WAY_PATH: f32 = 3.0;
const MAKE_WAY_CLEAR: f32 = 1.1;
/// How far from where it would step the mesh may give the place it steps to.
const MAKE_WAY_SNAP: f32 = 0.5;
/// Least room between a member stepping aside and any other where it stands.
const MAKE_WAY_SPACING: f32 = 1.2;
/// Half the width of the lane kept clear of places inland from each drinking spot, so a member
/// walks to the water past no one standing.
const LANE: f32 = 1.5;
/// Least distance between two members where the herd starts.
const START_SPACING: f32 = 1.5;
/// How far off the mesh a held-up walker stands to count as pushed off it.
const STRANDED: f32 = 0.5;
/// Below this speed an arrived member stands.
const STANDING_SPEED: f32 = 0.25;
/// Below this speed a walking member counts as held up.
const HELD_SPEED: f32 = 0.4;
/// A member held up this many ticks in a row asks its route again: avoidance
/// can push a body past a corner's reach, and the corner after it may lie
/// beyond an obstacle.
const HELD_TICKS: u16 = 45;
/// Stable ids of the herd's members start here.
const FIRST_ID: u64 = 8_001;

/// A pass of the herd's tick, for a cost record's clock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    /// Tiles on demand and the route pass: the path questions.
    Paths,
    /// The neighbour pass.
    Neighbours,
    /// Steering.
    Steering,
    /// Avoidance.
    Avoidance,
    /// The movement rule.
    Walk,
    /// The flock's tick.
    Flock,
    /// The tick is over.
    Done,
}

/// Where the herd starts and goes, and how many.
#[derive(Clone, Copy, Debug)]
pub struct HerdPlan {
    /// Members.
    pub count: u32,
    /// Middle of where the herd starts, across the ground.
    pub start: [f32; 2],
    /// How far from that middle members may start.
    pub start_reach: f32,
    /// The bank goal, at the water's edge, across the ground.
    pub goal: [f32; 2],
    /// The way from the water inland, across the ground, as a unit vector.
    pub inland: [f32; 2],
    /// Half the length of the bank the herd spreads along, either side of
    /// the goal, and how far inland from the goal it spreads.
    pub bank: [f32; 2],
    /// The herd's rule drops the fallen log across the gate once a member is
    /// this near its middle across the ground; none never drops it.
    pub log_near: Option<f32>,
    /// Ticks the herd stands before its routes are set.
    pub set_off: u64,
    /// The keyed random function's seed for starts, paces and weights.
    pub seed: u64,
    /// Drinking spots at the water's edge, each this far along the bank from the goal; the
    /// bank's places keep clear of them. None for the crossing alone.
    pub drinking: &'static [f32],
}

impl HerdPlan {
    /// The proving ground's crossing: 32 animals from the ridge to the
    /// riverbank. They start on the ridge's western slope, at the top of the
    /// stand, where the mesh joins the slope to the valley; the crest itself
    /// is too steep for the walker and its pockets are cut off.
    #[must_use]
    pub fn crossing() -> Self {
        Self {
            count: 32,
            start: [29.0, 12.0],
            start_reach: 6.0,
            goal: crate::navigation::RIVERBANK,
            inland: [1.0, 0.0],
            bank: [22.0, 9.0],
            log_near: Some(9.0),
            set_off: 90,
            seed: 0x4845_5244_0003,
            drinking: &[],
        }
    }

    /// The crossing, with three drinking spots on the bank where the herd takes turns (NPC WP4).
    #[must_use]
    pub fn drinking() -> Self {
        Self {
            drinking: &[-7.0, 0.0, 7.0],
            ..Self::crossing()
        }
    }

    /// The herd settled along the riverbank with three drinking spots, ready for NPC WP5's walker
    /// approaching from the north-east behind boulders [10] and [9].
    #[must_use]
    pub fn walker() -> Self {
        Self {
            count: 18,
            start: [-7.0, -3.0],
            start_reach: 7.0,
            bank: [13.0, 11.0],
            log_near: None,
            set_off: 10,
            ..Self::drinking()
        }
    }
}

/// Where a member is sent instead of its place: a spot it walks to and stands at, facing a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Errand {
    /// Where it stands.
    pub at: Vector3,
    /// The way it faces there, across the ground.
    pub facing: Vector3,
    /// Where its route ends, on the mesh, if the spot lies off it: it steps
    /// straight between the two.
    pub approach: Option<Vector3>,
}

/// A member's own pace and weights, drawn once.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tuning {
    speed: Number,
    /// Route, keep apart, match heading, keep together.
    weights: [Number; 4],
}

/// One member of the herd.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animal {
    /// The character.
    pub id: StableId,
    /// Where its feet stand.
    pub foot: Vector3,
    /// Its committed velocity across the ground.
    pub velocity: Vector3,
    /// The way it faces, across the ground.
    pub facing: Vector3,
    /// Its route's next step this tick, if it holds a route.
    pub next: Option<Next>,
    /// The place on the bank it was given, if it has one.
    pub place: Option<Vector3>,
    /// Whether it has come to rest at its place.
    pub standing: bool,
    /// What its route term steered to this tick: the corner its route gave,
    /// or its place once arrived.
    pub steered_to: Option<Vector3>,
    /// The velocity steering wanted this tick, across the ground.
    pub wanted: Vector3,
    /// The velocity avoidance gave this tick, which the movement rule moved it by.
    pub intent: Vector3,
    /// Ticks in a row it has been held up while walking to a corner.
    pub held: u16,
    /// Whether it has reached the bank and taken its place there.
    pub on_bank: bool,
    /// Where it is sent instead of its place, if anywhere.
    pub errand: Option<Errand>,
    /// The approach it steps back up to from a spot off the mesh, before it
    /// walks its route back to its place.
    pub backing: Option<Vector3>,
    /// Whether it has reached its errand's approach and steps down to the spot.
    pub down: bool,
    /// Multiplier on walking speed (1.0 normally, 2.0 while bolting).
    pub pace_scale: Number,
    tuning: Tuning,
}

impl Animal {
    /// Where it is going or stands: its errand's spot, else its place.
    #[must_use]
    pub fn target(&self) -> Option<Vector3> {
        self.errand.map(|e| e.at).or(self.place)
    }

    /// Where it steps straight to, off the mesh and outside avoidance, if
    /// anywhere: back up to the approach it came down from, or, its route
    /// over, down from the approach to its spot.
    #[must_use]
    pub fn stepping(&self) -> Option<Vector3> {
        if self.standing {
            return None;
        }
        self.backing
            .or_else(|| self.errand.filter(|_| self.down).map(|e| e.at))
    }
}

/// What one tick of the herd did, and what the run has seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HerdCounts {
    /// This tick's neighbour pass.
    pub gather: GatherCounts,
    /// This tick's avoidance.
    pub avoid: AvoidCounts,
    /// Edges NAVIGATION's boundary-edge query gave avoidance this tick.
    pub edges_read: u64,
    /// Boundary-edge questions asked this tick.
    pub edge_questions: u64,
    /// Searches the route pass served this tick.
    pub paths_served: u64,
    /// Of those, searches for a path gone stale.
    pub stale_served: u64,
    /// Next-step questions asked of routes this tick.
    pub next_questions: u64,
    /// Polygons this tick's searches visited.
    pub polygons_visited: u64,
    /// The tick the log fell, if it has.
    pub log_fell: Option<u64>,
    /// Stale searches served since the log fell.
    pub stale_after_log: u64,
    /// Routes asked again by members held up, over the run.
    pub asked_again: u64,
    /// Members held up short of their places that stood where they were, over
    /// the run.
    pub stood_short: u64,
    /// Members standing in a held-up walker's way that stepped aside for it, over the run.
    pub made_way: u64,
    /// Walks not taken because they would carry a body off the mesh, over the run.
    pub kept_on: u64,
    /// Held-up walkers off the mesh that stepped back onto it, over the run.
    pub stepped_back: u64,
}

/// A place on the bank, checked against the mesh when first offered.
#[derive(Clone, Copy, Debug)]
struct Place {
    at: Vector3,
    /// How far along the bank from the goal, and how far inland.
    along: Number,
    depth: Number,
    taken: bool,
}

/// The herd, its navigation mesh and its passes' scratch.
pub struct Herd {
    plan: HerdPlan,
    mesh: NavMesh,
    animals: Vec<Animal>,
    places: Vec<Place>,
    goal: Vector3,
    along: Vector3,
    drinking: Vec<Errand>,
    log_closed: bool,
    ticks: u64,
    counts: HerdCounts,
    colliders: Vec<Collider>,
    members: Vec<(u32, Vector3)>,
    index: ColliderIndex,
    pass: NeighbourPass,
    avoidance: AvoidancePass,
    avoiders: Vec<Avoider>,
    requests: Vec<AvoidRequest>,
    heights: Vec<(u64, Number)>,
    walker: Option<(Vector3, Vector3)>,
    walker_index: ColliderIndex,
}

fn key(point: Vector) -> u64 {
    (u64::from(point.x.to_bits()) << 32) | u64::from(point.y.to_bits())
}

fn plane(value: Vector3) -> Vector {
    Vector {
        x: value.x,
        y: value.z,
    }
}

/// NAVIGATION's boundary-edge query as avoidance's edge source, connected
/// as boundary edges. The query wants a height, which avoidance's plane does
/// not carry: each body's foot height is looked up by its place.
pub struct NavEdges<'a> {
    mesh: &'a NavMesh,
    heights: &'a [(u64, Number)],
    edges: AtomicU64,
    questions: AtomicU64,
}

impl<'a> NavEdges<'a> {
    /// The mesh's boundary edges, asked at the given bodies' heights.
    #[must_use]
    pub fn new(mesh: &'a NavMesh, heights: &'a [(u64, Number)]) -> Self {
        Self {
            mesh,
            heights,
            edges: AtomicU64::new(0),
            questions: AtomicU64::new(0),
        }
    }

    /// Edges given and questions asked so far.
    #[must_use]
    pub fn read(&self) -> (u64, u64) {
        (
            self.edges.load(Ordering::Relaxed),
            self.questions.load(Ordering::Relaxed),
        )
    }
}

impl EdgeSource for NavEdges<'_> {
    fn kind(&self) -> EdgeKind {
        EdgeKind::Boundary
    }

    fn edges_near(&self, point: Vector, reach: Number, out: &mut Vec<Edge>) {
        out.clear();
        let Ok(at) = self.heights.binary_search_by_key(&key(point), |&(k, _)| k) else {
            return;
        };
        let position = Vector3::new(point.x, self.heights[at].1, point.y);
        // A centre the kinematic move's slide has carried past the mesh's
        // edge would be held on that far side, as avoidance keeps a centre on
        // the side of an edge it stands: off the mesh it reads none, and its
        // route's corner, which is on the mesh, brings it back.
        let off = self
            .mesh
            .nearest_point(position)
            .is_none_or(|on| across(on.at, position) > Number::ONE / n(1 << 10));
        self.questions.fetch_add(1, Ordering::Relaxed);
        if off {
            return;
        }
        let mut found = Vec::new();
        self.mesh.boundary_edges(position, reach, &mut found);
        self.edges
            .fetch_add(u64::try_from(found.len()).unwrap_or(0), Ordering::Relaxed);
        out.extend(found.into_iter().map(|[a, b]| Edge {
            a: plane(a),
            b: plane(b),
        }));
    }
}

/// A point `reach` or less from `middle`, drawn by the keyed random function.
fn scatter(seed: u64, entity: u128, attempt: u32, middle: Vector3, reach: f32) -> Vector3 {
    let draw = |stream: u32| random(seed, 0, entity, attempt * 2 + stream) * n(2) - Number::ONE;
    let (dx, dz) = (draw(0), draw(1));
    Vector3::new(
        middle.x + dx * num(reach),
        middle.y,
        middle.z + dz * num(reach),
    )
}

fn body(foot: Vector3) -> (Shape, Number) {
    let agent = walker();
    let lift = agent.radius + Number::ONE / n(64);
    let shape = Shape::Sphere {
        center: foot + Vector3::new(Number::ZERO, lift, Number::ZERO),
        radius: agent.radius,
    };
    (shape, lift)
}

fn anchor(shape: Shape) -> Vector3 {
    match shape {
        Shape::Sphere { center, .. } => center,
        _ => Vector3::ZERO,
    }
}

/// Whether `at` is clear of a walker's way: more than a body and a bit from the line it walks for
/// the next few metres from `foot` along `heading`.
fn clear_of_path(foot: Vector3, heading: Vector3, at: Vector3) -> bool {
    let off = flat(at - foot);
    let ahead = off.dot(heading).clamp(Number::ZERO, num(MAKE_WAY_PATH));
    (off - heading * ahead).length() >= num(MAKE_WAY_CLEAR)
}

/// A walk that keeps to the mesh: the kinematic slide can carry a body pressed at the mesh's edge
/// down a bank, beyond the mesh's reach, where no route starts and it would be stranded. A move
/// from where the mesh reaches to where it does not is not taken.
fn walk_on_mesh(
    mesh: &NavMesh,
    level: &FixedLevel,
    start: Vector3,
    motion: Vector3,
    drinking: &[Errand],
    counts: &mut HerdCounts,
) -> Vector3 {
    let end = walk(level, start, motion);
    // A slide can reach the water even within snapping distance of the mesh.
    // Only the holder steps down. Keep ordinary walkers a body away.
    let diameter = walker().radius * n(2);
    if drinking.iter().any(|spot| across(end, spot.at) < diameter)
        || (mesh.nearest_point(end).is_none() && mesh.nearest_point(start).is_some())
    {
        counts.kept_on += 1;
        start
    } else {
        end
    }
}

/// A held-up walker pushed off the mesh, down the bank where no walk climbs, steps straight back
/// onto the mesh, as a drinker climbs back from its spot. True if it did.
fn step_back_on(mesh: &mut NavMesh, animal: &mut Animal, counts: &mut HerdCounts) -> bool {
    let Some(on) = mesh.nearest_point(animal.foot) else {
        return false;
    };
    if across(on.at, animal.foot) <= num(STRANDED) {
        return false;
    }
    animal.backing = Some(on.at);
    mesh.clear_route(animal.id);
    counts.stepped_back += 1;
    true
}

/// One tick of SIM-3D's kinematic move by `motion`, then down to the ground if the body left it.
fn walk(level: &FixedLevel, foot: Vector3, motion: Vector3) -> Vector3 {
    let agent = walker();
    let (shape, lift) = body(foot);
    let scene = MoveScene {
        fixed: Some((level, agent.layers)),
        indexes: &[],
    };
    let settings = agent.move_settings();
    let Ok(mut moved) = move_shape(shape, motion, motion / dt(), scene, settings) else {
        return foot;
    };
    // On a tilted floor SIM-3D's slide turns a level move aside along the
    // floor's slope, and where the body rests on the crease between two floor
    // triangles it can refuse the move outright. The same move laid along the
    // floor, rising with it so avoidance's answer across the ground is kept,
    // or a part of it where the whole is refused, is taken instead when it
    // keeps nearer that answer.
    let drift = |end: Vector3| across(end - anchor(shape), motion);
    let wanted = flat(motion).length();
    if let Some(floor) = moved.resting.floor
        && drift(moved.end) > wanted / n(100)
    {
        let normal = floor.normal;
        let rise = -(normal.x * motion.x + normal.z * motion.z) / normal.y;
        let along = Vector3::new(motion.x, rise, motion.z);
        for part in [1, 2, 4, 8] {
            let step = along / n(part);
            let Ok(retried) = move_shape(shape, step, along / dt(), scene, settings) else {
                continue;
            };
            if retried.end != anchor(shape) {
                if drift(retried.end) < drift(moved.end) {
                    moved = retried;
                }
                break;
            }
        }
    }
    let mut end = moved.end;
    if moved.resting.floor.is_none() {
        let fall = Vector3::new(Number::ZERO, -agent.step_height, Number::ZERO);
        if let Ok(fallen) = move_shape(
            shape.translated(end - anchor(shape)),
            fall,
            fall / dt(),
            scene,
            settings,
        ) {
            end = fallen.end;
        }
    }
    end - Vector3::new(Number::ZERO, lift, Number::ZERO)
}

/// A member's arrivals: at the approach it steps down, back on the mesh it takes its route on,
/// and still at its place or spot it stands.
///
/// `climbing` holds the approaches members are backing up to: one waits at such an approach
/// until the climber has passed.
fn arrive_or_stand(mesh: &mut NavMesh, animal: &mut Animal, speed: Number, climbing: &[Vector3]) {
    let arrived = matches!(animal.next, Some(Next::Arrived | Next::NoWay { .. }));
    let at_approach = animal
        .errand
        .and_then(|e| e.approach)
        .is_some_and(|approach| {
            (arrived || across(animal.foot, approach) <= num(APPROACH_REACH))
                && !climbing.contains(&approach)
        });
    if !animal.down && animal.backing.is_none() && at_approach {
        // At the approach: the route is over, and it steps down to the spot. The approach is
        // on the mesh's edge, which avoidance keeps a body's centre back from, so near it is
        // there.
        animal.down = true;
        mesh.clear_route(animal.id);
        return;
    }
    if let Some(approach) = animal.backing
        && across(animal.foot, approach) <= num(ARRIVAL)
    {
        // Back on the mesh: its route to its next spot, or back to its place.
        animal.backing = None;
        let goal = animal
            .errand
            .map(|e| e.approach.unwrap_or(e.at))
            .or(animal.place);
        if let Some(goal) = goal {
            mesh.set_route(animal.id, request(goal));
        }
        return;
    }
    let there = animal
        .errand
        .is_none_or(|e| e.approach.is_none() || across(animal.foot, e.at) <= num(0.3));
    if (arrived || animal.down)
        && there
        && animal.backing.is_none()
        && animal.target().is_some()
        && speed < num(STANDING_SPEED)
    {
        animal.standing = true;
        animal.velocity = Vector3::ZERO;
        mesh.clear_route(animal.id);
    }
}

/// One tick of a step down the bank to a spot or back up it. The bank below the mesh is too
/// steep to walk, so the step is a set move rather than SIM-3D's: straight towards `to` by at
/// most `reach`, never past it, on the ground beneath.
fn step(level: &FixedLevel, foot: Vector3, to: Vector3, reach: Number) -> Vector3 {
    let gap = flat(to - foot);
    let length = gap.length();
    let at = if length <= reach || length == Number::ZERO {
        Vector3::new(to.x, foot.y, to.z)
    } else {
        foot + gap * (reach / length)
    };
    let y = super::ground(level, at.x, at.z).unwrap_or(foot.y);
    Vector3::new(at.x, y, at.z)
}

/// Share of the way a body turns towards its heading each tick: the body
/// follows its velocity's direction over about a sixth of a second, so the
/// tick-to-tick sway avoidance leaves in a velocity never shows as a shake.
const FACING_FOLLOW: f32 = 0.1;

/// A facing turned part of the way towards `heading`, both level unit vectors.
fn turn_towards(facing: Vector3, heading: Vector3) -> Vector3 {
    let mut mixed = facing * (Number::ONE - num(FACING_FOLLOW)) + heading * num(FACING_FOLLOW);
    if mixed.length() < Number::ONE / n(2) {
        // Turning right round: swing through the side rather than shrink.
        let side = Vector3::new(-facing.z, Number::ZERO, facing.x);
        mixed = facing + side * num(FACING_FOLLOW * 2.0);
    }
    mixed / mixed.length()
}

/// A drinking spot `u` along the bank from the goal: its approach, the first
/// point inland on the mesh and joined to the goal, and its place, half a
/// metre back from the waterline straight down the bank from the approach,
/// with no rise between them and no more than six metres apart. The water's
/// level is that of the first deep river piece, `(min, max)` with a metre
/// over the level, straight down the bank.
fn drinking_spot(
    mesh: &NavMesh,
    fixed: &FixedLevel,
    goal: Vector3,
    river: &[(Vector3, Vector3)],
    (along, inland): (Vector3, Vector3),
    u: Number,
) -> Option<Errand> {
    let approach = (0..40).find_map(|step| {
        let flat_at = goal + along * u + inland * (n(step) / n(4));
        let y = super::ground(fixed, flat_at.x, flat_at.z)?;
        let candidate = Vector3::new(flat_at.x, y, flat_at.z);
        let point = mesh.nearest_point(candidate)?;
        (across(point.at, candidate) <= Number::ONE / n(100) && mesh.reachable(candidate, goal))
            .then_some(Vector3::new(point.at.x, y, point.at.z))
    })?;
    let water = (1..=40).find_map(|step| {
        let p = approach - inland * (n(step) / n(4));
        river
            .iter()
            .find(|(min, max)| p.x >= min.x && p.x <= max.x && p.z >= min.z && p.z <= max.z)
            .map(|(_, max)| max.y - Number::ONE)
    })?;
    let mut last = approach.y;
    for step in 1..=24 {
        let flat_at = approach - inland * (n(step) / n(4));
        let y = super::ground(fixed, flat_at.x, flat_at.z)?;
        if y > last + n(1) / n(20) {
            // A boulder or a rise between the approach and the water.
            return None;
        }
        last = y;
        if y <= water {
            let back = flat_at + inland * num(SPOT_BACK);
            let y = super::ground(fixed, back.x, back.z)?;
            return Some(Errand {
                at: Vector3::new(back.x, y, back.z),
                facing: -inland,
                approach: Some(approach),
            });
        }
    }
    None
}

/// Frees the place at `held`, if one is.
fn give_back(places: &mut [Place], held: Option<Vector3>) {
    if let Some(held) = held
        && let Some(old) = places.iter_mut().find(|p| p.at == held)
    {
        old.taken = false;
    }
}

/// The herd's rule for a member held up: within reach of its own place it
/// stands where it is, as a deer that has reached the water stops where the
/// herd lets it; on the bank short of its place it follows the bank's rule;
/// anywhere else it asks its route again. True if it stood.
fn held_up(
    places: &mut [Place],
    mesh: &mut NavMesh,
    (goal, drinking): (Vector3, &[Errand]),
    animal: &mut Animal,
    counts: &mut HerdCounts,
) -> bool {
    // Sent to a spot, or held up beside one or in the lane to one: it asks
    // its way again, and never stands where others walk to the water.
    let beside = in_the_way(drinking, animal.foot);
    if let Some(to) = animal
        .errand
        .map(|e| e.approach.unwrap_or(e.at))
        .or(animal.place.filter(|_| beside))
    {
        mesh.set_route(animal.id, request(to));
        counts.asked_again += 1;
        return false;
    }
    let near = animal
        .place
        .is_some_and(|at| across(animal.foot, at) <= num(NEAR_PLACE));
    if near {
        animal.standing = true;
        animal.velocity = Vector3::ZERO;
        mesh.clear_route(animal.id);
        counts.stood_short += 1;
        return true;
    }
    if animal.on_bank {
        return hold_on_bank(places, mesh, animal, counts);
    }
    mesh.set_route(animal.id, request(animal.place.unwrap_or(goal)));
    counts.asked_again += 1;
    false
}

/// Whether `foot` stands beside a drinking spot's approach or in the lane kept clear inland of
/// it, where the herd walks to the water.
fn in_the_way(drinking: &[Errand], foot: Vector3) -> bool {
    drinking.iter().any(|d| {
        let at = d.approach.unwrap_or(d.at);
        let along = Vector3::new(-d.facing.z, Number::ZERO, d.facing.x);
        let off = foot - at;
        across(at, foot) < num(SPOT_CLEARANCE)
            || (off.dot(along).abs() < num(LANE) && off.dot(d.facing) < Number::ZERO)
    })
}

/// The herd's rule for a member held up on the bank short of its place,
/// members standing between: it walks to a free place nearer it, or with
/// none nearer it stands where the herd has let it come, which becomes its
/// place. True if it stood.
fn hold_on_bank(
    places: &mut [Place],
    mesh: &mut NavMesh,
    animal: &mut Animal,
    counts: &mut HerdCounts,
) -> bool {
    let current = animal.place.map_or(n(1_000), |at| across(animal.foot, at));
    let nearer = places
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.taken)
        .map(|(k, p)| (across(animal.foot, p.at), k))
        .filter(|&(d, _)| d < current)
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    give_back(places, animal.place);
    if let Some((_, k)) = nearer {
        places[k].taken = true;
        animal.place = Some(places[k].at);
        mesh.set_route(animal.id, request(places[k].at));
        counts.asked_again += 1;
        false
    } else {
        animal.place = Some(animal.foot);
        animal.standing = true;
        animal.velocity = Vector3::ZERO;
        mesh.clear_route(animal.id);
        counts.stood_short += 1;
        true
    }
}

/// Distance across the ground from `point` to the footprint of `solid`.
fn clearance(solid: &crate::navigation::SolidBox, point: Vector3) -> Number {
    let local = point - solid.center;
    let mut outside = [Number::ZERO; 2];
    for (k, edge) in [solid.half_edges[0], solid.half_edges[2]]
        .into_iter()
        .enumerate()
    {
        let edge = flat(edge);
        let half = edge.length();
        let along = local.dot(edge) / half;
        outside[k] = (along.abs() - half).max(Number::ZERO);
    }
    (outside[0] * outside[0] + outside[1] * outside[1]).sqrt()
}

/// How far from the goal the bank's places may lie, and a little more.
fn bank_reach(plan: &HerdPlan) -> Number {
    num(plan.bank[0]).max(num(plan.bank[1])) + n(4)
}

/// A member's route to a place on the bank, or to the bank goal.
fn request(goal: Vector3) -> RouteRequest {
    RouteRequest::to(goal, num(ARRIVAL)).with_search_limit(65_536)
}

fn group() -> Group {
    Group {
        radius: n(5),
        count: 8,
    }
}

fn settings() -> AvoidSettings {
    AvoidSettings::new(n(2), Number::ONE, dt()).expect("avoidance settings")
}

fn limits(tuning: Tuning) -> Limits {
    Limits::new(tuning.speed, n(3), Number::ONE / n(2), dt()).expect("herd limits")
}

impl Herd {
    /// The herd standing where the plan starts it, on the selection's mesh
    /// with the log open, its tiles round the start built.
    ///
    /// # Panics
    /// Panics if the plan's start has no room on the mesh, joined to the
    /// bank, for every member a body and a half apart, or if its bank has
    /// fewer places than members.
    #[must_use]
    pub fn new(valley: &NavValley, plan: HerdPlan) -> Self {
        let agent = walker();
        let level = valley.level(false);
        let fixed = valley.fixed(false);
        let on_ground = |p: [f32; 2]| {
            let (x, z) = (num(p[0]), num(p[1]));
            Vector3::new(x, super::ground(fixed, x, z).unwrap_or(Number::ZERO), z)
        };
        let start = on_ground(plan.start);
        let goal = on_ground(plan.goal);
        let mut mesh = NavMesh::new(agent);
        // Build the tiles round the start before the first tick, so every
        // member starts on the mesh.
        // Build every tile between the start and the bank first, so each
        // member starts where the mesh joins it to the bank.
        let middle = (start + goal) / n(2);
        let interests = [
            Interest {
                at: middle,
                radius: across(start, goal) / n(2) + num(plan.start_reach) + n(8),
            },
            Interest {
                at: start,
                radius: num(plan.start_reach) + n(4),
            },
            Interest {
                at: goal,
                radius: bank_reach(&plan),
            },
        ];
        let demand = Demand {
            allowance: TILE_ALLOWANCE,
            margin: agent.tile_size() / n(2),
        };
        mesh.step(level, &interests, demand);
        mesh.build_pending(level, &mut TileBuilder::default());
        let mut animals: Vec<Animal> = Vec::new();
        for i in 0..plan.count {
            let id = StableId(u128::from(FIRST_ID + u64::from(i)));
            let draw =
                |stream: u32| random(plan.seed, 0, id.0, 1_000 + stream) - Number::ONE / n(2);
            let tuning = Tuning {
                // Walking pace 1.3 m/s, each its own within a fifth of that.
                speed: num(1.3) + draw(0) * num(0.5),
                weights: [1, 2, 3, 4]
                    .map(|stream| Number::ONE + draw(stream) * (Number::ONE / n(2))),
            };
            let mut foot = None;
            for attempt in 0..1024 {
                let flat_at = scatter(plan.seed, id.0, attempt, start, plan.start_reach);
                let Some(y) = super::ground(fixed, flat_at.x, flat_at.z) else {
                    continue;
                };
                let candidate = Vector3::new(flat_at.x, y, flat_at.z);
                let Some(point) = mesh.nearest_point(candidate) else {
                    continue;
                };
                // On the mesh, joined to the bank rather than on a pocket
                // of the slope cut off from it, and apart.
                if across(point.at, candidate) > Number::ONE / n(100)
                    || !mesh.reachable(candidate, goal)
                    || animals
                        .iter()
                        .any(|a| across(a.foot, point.at) < num(START_SPACING))
                {
                    continue;
                }
                foot = Some(candidate);
                break;
            }
            let foot = foot.expect("room for the herd where it starts");
            // Facing the bank goal at the start.
            let facing = flat(goal - foot);
            let facing = facing / facing.length();
            animals.push(Animal {
                id,
                foot,
                velocity: Vector3::ZERO,
                facing,
                next: None,
                place: None,
                standing: false,
                steered_to: None,
                wanted: Vector3::ZERO,
                intent: Vector3::ZERO,
                held: 0,
                on_bank: false,
                errand: None,
                backing: None,
                down: false,
                pace_scale: Number::ONE,
                tuning,
            });
        }
        // Places on the bank: on the mesh, apart, between the water's edge and inland.
        let inland = Vector3::new(num(plan.inland[0]), Number::ZERO, num(plan.inland[1]));
        let along = Vector3::new(-inland.z, Number::ZERO, inland.x);
        // Drinking spots at the water's edge, facing the water, each with its
        // approach: the bank down to the water is steeper than the walker's
        // mesh, so a member walks its route to the approach on the mesh and
        // steps down from it to the spot.
        let river: Vec<(Vector3, Vector3)> = valley
            .closed_to_walkers()
            .iter()
            .filter(|b| b.max.y - b.min.y > n(2))
            .map(|b| (b.min, b.max))
            .collect();
        let drinking: Vec<Errand> = plan
            .drinking
            .iter()
            .map(|&u| {
                [0, 2, -2, 4, -4, 6, -6]
                    .into_iter()
                    .find_map(|shift| {
                        drinking_spot(
                            &mesh,
                            fixed,
                            goal,
                            &river,
                            (along, inland),
                            num(u) + n(shift),
                        )
                    })
                    .expect("a drinking spot with a clear way down to the water")
            })
            .collect();
        let mut places: Vec<Place> = Vec::new();
        for attempt in 0..(plan.count * 256) {
            let id = u128::from(attempt);
            let draw = |stream: u32| random(plan.seed ^ 0x5041_4345, 0, id, stream);
            let u = (draw(0) * n(2) - Number::ONE) * num(plan.bank[0]);
            let v = draw(1) * num(plan.bank[1]);
            let flat_at = goal + along * u + inland * v;
            let Some(y) = super::ground(fixed, flat_at.x, flat_at.z) else {
                continue;
            };
            let candidate = Vector3::new(flat_at.x, y, flat_at.z);
            if places
                .iter()
                .any(|p| across(p.at, candidate) < num(PLACE_SPACING))
                || drinking.iter().any(|d| {
                    // Clear of the spot, and of a lane inland from it.
                    let at = d.approach.unwrap_or(d.at);
                    across(at, candidate) < num(SPOT_CLEARANCE)
                        || (candidate - at).dot(along).abs() < num(LANE)
                })
            {
                continue;
            }
            if valley
                .boulders()
                .iter()
                .any(|b| clearance(b, candidate) < num(PLACE_CLEARANCE))
            {
                continue;
            }
            let Some(point) = mesh.nearest_point(candidate) else {
                continue;
            };
            if across(point.at, candidate) > Number::ONE / n(100)
                || !mesh.reachable(candidate, goal)
            {
                continue;
            }
            places.push(Place {
                at: Vector3::new(point.at.x, y, point.at.z),
                along: u,
                depth: v,
                taken: false,
            });
        }
        assert!(
            places.len() >= animals.len(),
            "a place on the bank for each member"
        );
        Self {
            plan,
            mesh,
            animals,
            places,
            goal,
            along,
            drinking,
            log_closed: false,
            ticks: 0,
            counts: HerdCounts::default(),
            colliders: Vec::new(),
            members: Vec::new(),
            index: ColliderIndex::default(),
            pass: NeighbourPass::default(),
            avoidance: AvoidancePass::default(),
            avoiders: Vec::new(),
            requests: Vec::new(),
            heights: Vec::new(),
            walker: None,
            walker_index: ColliderIndex::default(),
        }
    }

    /// One tick: the log's rule, tiles and the route pass, places on the
    /// bank, the neighbour pass, steering, avoidance, then the movement rule.
    /// `mark` is called as each pass begins, for a cost record's clock.
    ///
    /// # Panics
    /// Panics on a herd of more than `u32::MAX` members, or if avoidance
    /// refuses the herd's requests.
    pub fn tick(&mut self, valley: &NavValley, mark: &mut dyn FnMut(Phase)) {
        self.ticks += 1;
        let tick = self.ticks;
        let agent = walker();
        let executor = Executor::serial();
        mark(Phase::Paths);
        self.log_rule(valley);
        let level = valley.level(self.log_closed);
        let mut interests: Vec<Interest> = vec![Interest {
            at: self.goal,
            radius: bank_reach(&self.plan),
        }];
        interests.extend(
            self.animals
                .iter()
                .filter(|a| !a.standing)
                .map(|a| Interest {
                    at: a.foot,
                    radius: n(16),
                }),
        );
        let demand = Demand {
            allowance: TILE_ALLOWANCE,
            margin: agent.tile_size() / n(2),
        };
        self.mesh.step(level, &interests, demand);
        self.mesh.ready(level, &NoStore, |jobs, build| {
            jobs.iter_mut().for_each(build);
        });
        if tick == self.plan.set_off {
            self.give_places();
        }
        if tick > self.plan.set_off {
            self.take_bank_places();
        }
        let feet: Vec<(StableId, Vector3)> = self
            .animals
            .iter()
            .filter(|a| !a.standing)
            .map(|a| (a.id, a.foot))
            .collect();
        let place = |id: StableId| {
            feet.binary_search_by_key(&id, |&(w, _)| w)
                .ok()
                .map(|at| feet[at].1)
        };
        let report = self.mesh.route_pass(&place, ROUTE_ALLOWANCE, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
        let mut counts = HerdCounts {
            log_fell: self.counts.log_fell,
            stale_after_log: self.counts.stale_after_log,
            asked_again: self.counts.asked_again,
            stood_short: self.counts.stood_short,
            made_way: self.counts.made_way,
            kept_on: self.counts.kept_on,
            stepped_back: self.counts.stepped_back,
            paths_served: u64::try_from(report.served).unwrap_or(u64::MAX),
            stale_served: u64::try_from(report.stale).unwrap_or(u64::MAX),
            polygons_visited: u64::try_from(report.visited).unwrap_or(u64::MAX),
            ..HerdCounts::default()
        };
        if counts.log_fell.is_some() {
            counts.stale_after_log += counts.stale_served;
        }
        for animal in &mut self.animals {
            if animal.standing {
                animal.next = None;
                continue;
            }
            animal.next = self.mesh.next_step(animal.id);
            counts.next_questions += u64::from(animal.next.is_some());
        }

        mark(Phase::Neighbours);
        let radius = agent.radius;
        counts.gather = self.gather_neighbours(radius, executor);

        mark(Phase::Steering);
        self.avoiders.clear();
        for (order, animal) in self.animals.iter().enumerate() {
            let remaining = match animal.next {
                Some(Next::Corner { at, .. }) => across(animal.foot, at),
                _ => Number::ZERO,
            };
            self.avoiders.push(Avoider {
                position: plane(animal.foot),
                velocity: plane(animal.velocity),
                radius,
                avoids: !animal.standing && animal.stepping().is_none(),
                priority: 0,
                order: u32::try_from(order).expect("a small herd"),
                remaining,
            });
        }
        self.steer_all();

        mark(Phase::Avoidance);
        self.heights.clear();
        self.heights
            .extend(self.animals.iter().map(|a| (key(plane(a.foot)), a.foot.y)));
        self.heights.sort_by_key(|&(k, _)| k);
        let source = NavEdges::new(&self.mesh, &self.heights);
        let avoiders = &self.avoiders;
        let walker_avoider = self.walker.map(|(w_foot, w_vel)| Avoider {
            position: plane(w_foot),
            velocity: plane(w_vel),
            radius,
            avoids: false,
            priority: 1,
            order: u32::MAX,
            remaining: Number::ZERO,
        });
        counts.avoid = self
            .avoidance
            .solve(
                &self.requests,
                &self.pass,
                |entry| {
                    if entry.layer == 1 {
                        walker_avoider.expect("walker avoider")
                    } else {
                        avoiders[entry.slot as usize]
                    }
                },
                &source,
                settings(),
                executor,
            )
            .expect("avoidance");
        (counts.edges_read, counts.edge_questions) = source.read();

        mark(Phase::Walk);
        let fixed = valley.fixed(self.log_closed);
        let climbing: Vec<Vector3> = self.animals.iter().filter_map(|a| a.backing).collect();
        let mut blocked = Vec::new();
        for (i, animal) in self.animals.iter_mut().enumerate() {
            if animal.standing {
                animal.velocity = Vector3::ZERO;
                if let Some(errand) = animal.errand {
                    // At its spot it turns to face the way the spot faces.
                    animal.facing = turn_towards(animal.facing, errand.facing);
                }
                continue;
            }
            let answer = self.avoidance.answer(i).velocity;
            let wanted = self.requests[i].wanted;
            let stepping = animal.stepping();
            let velocity = if stepping.is_some() {
                Vector3::new(wanted.x, Number::ZERO, wanted.y)
            } else {
                Vector3::new(answer.x, Number::ZERO, answer.y)
            };
            animal.wanted = Vector3::new(wanted.x, Number::ZERO, wanted.y);
            animal.intent = velocity;
            let start = animal.foot;
            let end = if let Some(to) = stepping {
                step(fixed, start, to, velocity.length() * dt())
            } else if velocity.length() > Number::ZERO {
                walk_on_mesh(
                    &self.mesh,
                    fixed,
                    start,
                    velocity * dt(),
                    &self.drinking,
                    &mut counts,
                )
            } else {
                start
            };
            animal.foot = end;
            animal.velocity = flat(end - start) / dt();
            let speed = animal.velocity.length();
            if speed > num(0.2) {
                animal.facing = turn_towards(animal.facing, animal.velocity / speed);
            }
            let walking = matches!(animal.next, Some(Next::Corner { .. }));
            animal.held = if walking && speed < num(HELD_SPEED) {
                animal.held + 1
            } else {
                0
            };
            if animal.held >= HELD_TICKS {
                animal.held = 0;
                if step_back_on(&mut self.mesh, animal, &mut counts) {
                    continue;
                }
                blocked.push(i);
                if held_up(
                    &mut self.places,
                    &mut self.mesh,
                    (self.goal, &self.drinking),
                    animal,
                    &mut counts,
                ) {
                    continue;
                }
            }
            arrive_or_stand(&mut self.mesh, animal, speed, &climbing);
        }
        for i in blocked {
            self.make_way(i, &mut counts);
        }
        self.counts = counts;
    }

    /// The herd's rule for a walker held up by members standing in its way: of those standing
    /// near and ahead of it at no spot, the nearest with room beside where it stands steps there,
    /// off the way to the water. A route knows nothing of members standing, and avoidance can only hold a walker
    /// back from them.
    fn make_way(&mut self, i: usize, counts: &mut HerdCounts) {
        let me = self.animals[i];
        if me.standing || me.stepping().is_some() {
            return;
        }
        let heading = match me.next {
            Some(Next::Corner { at, .. }) => flat(at - me.foot),
            _ => me.wanted,
        };
        let Some(heading) = (heading.length() > Number::ZERO).then(|| heading / heading.length())
        else {
            return;
        };
        // Those standing at no spot, near and ahead of it, nearest first: the first with room
        // beside where it stands steps there.
        let mut ahead: Vec<usize> = (0..self.animals.len())
            .filter(|&j| {
                let a = &self.animals[j];
                j != i
                    && a.standing
                    && a.errand.is_none()
                    && across(a.foot, me.foot) < num(MAKE_WAY_NEAR)
                    && flat(a.foot - me.foot).dot(heading) > Number::ZERO
            })
            .collect();
        ahead.sort_by(|&a, &b| {
            across(self.animals[a].foot, me.foot)
                .partial_cmp(&across(self.animals[b].foot, me.foot))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let side = Vector3::new(-heading.z, Number::ZERO, heading.x);
        let room = |j: usize| {
            let other = self.animals[j];
            // Away from the walker's line first, then the other way.
            let away = if flat(other.foot - me.foot).dot(side) < Number::ZERO {
                -side
            } else {
                side
            };
            [away, -away].into_iter().find_map(|side| {
                MAKE_WAY_STEP.iter().find_map(|&step| {
                    let wanted = other.foot + side * num(step);
                    let at = self
                        .mesh
                        .nearest_point(wanted)
                        .map(|p| p.at)
                        .filter(|&at| across(at, wanted) <= num(MAKE_WAY_SNAP))?;
                    let clear =
                        !in_the_way(&self.drinking, at)
                            && clear_of_path(me.foot, heading, at)
                            && self.animals.iter().enumerate().all(|(k, a)| {
                                k == j || across(a.foot, at) >= num(MAKE_WAY_SPACING)
                            });
                    clear.then_some(at)
                })
            })
        };
        let Some((j, aside)) = ahead.into_iter().find_map(|j| room(j).map(|at| (j, at))) else {
            return;
        };
        let other = self.animals[j];
        give_back(&mut self.places, other.place);
        let other = &mut self.animals[j];
        other.place = Some(aside);
        other.standing = false;
        other.held = 0;
        self.mesh.set_route(other.id, request(aside));
        counts.made_way += 1;
    }

    /// The herd's rule for the log: it falls once a member is near it and none stands under it.
    fn log_rule(&mut self, valley: &NavValley) {
        let Some(log_near) = self.plan.log_near else {
            return;
        };
        if self.log_closed || self.ticks < self.plan.set_off {
            return;
        }
        let log = valley.gate();
        let near = self
            .animals
            .iter()
            .any(|a| across(a.foot, log.center) < num(log_near));
        let (min, max) = log.bounds();
        let margin = walker().radius * n(2);
        let under = self.animals.iter().any(|a| {
            a.foot.x > min.x - margin
                && a.foot.x < max.x + margin
                && a.foot.z > min.z - margin
                && a.foot.z < max.z + margin
        });
        if near && !under {
            self.log_closed = true;
            self.counts.log_fell = Some(self.ticks);
            self.mesh.piece_changed(valley.level(true), min, max);
            // Rebuild the tiles under the log at once, so no member is
            // ever without a mesh beneath it.
            self.mesh
                .build_pending(valley.level(true), &mut TileBuilder::default());
        }
    }

    /// The herd's rule for the bank, as it sets off: nearest the goal first,
    /// each member takes the free place nearest the water and nearest its own
    /// way along the bank, so the herd spreads along the water's edge and
    /// members bound for the back do not pass those standing at the front.
    fn give_places(&mut self) {
        let mut order: Vec<usize> = (0..self.animals.len()).collect();
        order.sort_by(|&a, &b| {
            let (pa, pb) = (self.animals[a].foot, self.animals[b].foot);
            across(pa, self.goal)
                .partial_cmp(&across(pb, self.goal))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        for i in order {
            let foot = self.animals[i].foot;
            let way = (foot - self.goal).dot(self.along);
            let mut best: Option<(Number, usize)> = None;
            for (p, place) in self.places.iter().enumerate() {
                if place.taken {
                    continue;
                }
                let score = place.depth * n(2) + (place.along - way).abs() / n(2);
                if best.is_none_or(|(b, _)| score < b) {
                    best = Some((score, p));
                }
            }
            let at = best.map_or(self.goal, |(_, p)| {
                self.places[p].taken = true;
                self.places[p].at
            });
            self.animals[i].place = Some(at);
            self.mesh.set_route(self.animals[i].id, request(at));
        }
    }

    /// The herd's rule on reaching the bank: in entity order, a member that
    /// first comes within the bank gives back the place it set off for and
    /// takes the free place nearest the water and nearest its own way along
    /// the bank now, so the first to arrive fill the water's edge and those
    /// after never walk through members already standing.
    fn take_bank_places(&mut self) {
        let inland = Vector3::new(self.along.z, Number::ZERO, -self.along.x);
        for i in 0..self.animals.len() {
            let animal = &self.animals[i];
            if animal.on_bank || animal.standing {
                continue;
            }
            let off = animal.foot - self.goal;
            let (way, depth) = (off.dot(self.along), off.dot(inland));
            if way.abs() > num(self.plan.bank[0]) + n(2) || depth > num(self.plan.bank[1]) + n(2) {
                continue;
            }
            give_back(&mut self.places, animal.place);
            let mut best: Option<(Number, usize)> = None;
            for (p, place) in self.places.iter().enumerate() {
                if place.taken {
                    continue;
                }
                let score = place.depth * n(2) + (place.along - way).abs() / n(2);
                if best.is_none_or(|(b, _)| score < b) {
                    best = Some((score, p));
                }
            }
            let at = best.map_or(self.goal, |(_, p)| {
                self.places[p].taken = true;
                self.places[p].at
            });
            let animal = &mut self.animals[i];
            animal.on_bank = true;
            animal.held = 0;
            if animal.place != Some(at) {
                animal.place = Some(at);
                self.mesh.set_route(animal.id, request(at));
            }
        }
    }

    /// Every member's corner this tick and the velocity steering wants for it, as avoidance's
    /// requests.
    fn steer_all(&mut self) {
        for animal in &mut self.animals {
            animal.steered_to = match animal.next {
                Some(Next::Corner { at, .. }) => Some(at),
                Some(Next::Arrived | Next::NoWay { .. }) => {
                    Some(animal.target().unwrap_or(animal.foot))
                }
                _ => None,
            };
        }
        self.requests.clear();
        for (i, animal) in self.animals.iter().enumerate() {
            let wanted = self.steer(i, animal);
            let max_speed = animal.tuning.speed * animal.pace_scale;
            self.requests.push(AvoidRequest {
                me: self.avoiders[i],
                wanted: plane(wanted),
                speed: max_speed,
            });
        }
    }

    fn gather_neighbours(&mut self, radius: Number, executor: Executor) -> GatherCounts {
        self.colliders.clear();
        self.members.clear();
        for (slot, animal) in self.animals.iter().enumerate() {
            let slot = u32::try_from(slot).expect("a small herd");
            self.colliders.push(Collider {
                slot,
                shape: Shape::Sphere {
                    center: animal.foot,
                    radius,
                },
            });
            self.members.push((slot, animal.foot));
        }
        self.index.build(&self.colliders).expect("herd index");
        if let Some((walker_foot, _)) = self.walker {
            let walker_col = [Collider {
                slot: 0,
                shape: Shape::Sphere {
                    center: walker_foot,
                    radius,
                },
            }];
            self.walker_index
                .build(&walker_col)
                .expect("walker layer index");
            self.pass
                .gather_3d_layers(
                    group(),
                    &self.index,
                    &[&self.walker_index],
                    &self.members,
                    executor,
                )
                .expect("neighbour pass with walker layer")
        } else {
            self.pass
                .gather_3d(group(), &self.index, &self.members, executor)
                .expect("neighbour pass")
        }
    }

    /// One member's wanted velocity from committed state and its neighbour list.
    fn steer(&self, i: usize, me: &Animal) -> Vector3 {
        if me.standing {
            return Vector3::ZERO;
        }
        let mut tuning = me.tuning;
        tuning.speed = tuning.speed * me.pace_scale;
        let speed = tuning.speed;
        if let Some(to) = me.stepping() {
            // A careful step down the bank or back up it.
            let target = Vector3::new(to.x, me.foot.y, to.z);
            let wanted = flat(arrive(
                me.foot,
                target,
                speed * num(STEP_PACE),
                Number::ONE,
                dt(),
            ));
            return flat(limits(tuning).apply(me.velocity, wanted));
        }
        let list = self.pass.list(i);
        let places = list
            .iter()
            .filter(|e| e.layer == 0)
            .map(|e| self.animals[e.slot as usize].foot);
        let moving = list
            .iter()
            .filter(|e| e.layer == 0)
            .map(|e| &self.animals[e.slot as usize])
            .filter(|a| !a.standing)
            .map(|a| a.foot);
        let velocities = list
            .iter()
            .filter(|e| e.layer == 0)
            .map(|e| self.animals[e.slot as usize].velocity);
        let [route, apart, heading, together] = tuning.weights;
        let (toward, walking) = match me.next {
            Some(Next::Corner { at, last }) => {
                let target = Vector3::new(at.x, me.foot.y, at.z);
                let velocity = if last {
                    arrive(me.foot, target, speed, Number::ONE, dt())
                } else {
                    seek(me.foot, target, speed)
                };
                (velocity, true)
            }
            Some(Next::Arrived | Next::NoWay { .. }) => {
                let at = me.target().unwrap_or(me.foot);
                let target = Vector3::new(at.x, me.foot.y, at.z);
                (arrive(me.foot, target, speed, Number::ONE, dt()), false)
            }
            // A route with no corner this tick, or none yet: the character stands.
            _ => (Vector3::ZERO, false),
        };
        let mut terms = vec![
            Weighted {
                weight: route,
                velocity: toward,
            },
            Weighted {
                weight: apart,
                // Apart from those on the move only: avoidance keeps a body out of one standing,
                // and a pull away from it would stall a walker whose route passes beside it.
                velocity: keep_apart(me.foot, moving, num(1.6), speed),
            },
        ];
        if walking {
            terms.push(Weighted {
                weight: heading / n(4),
                velocity: match_heading(velocities),
            });
            terms.push(Weighted {
                weight: together / n(5),
                velocity: keep_together(me.foot, places, n(6), speed),
            });
        }
        let wanted = flat(combine(&terms));
        flat(limits(tuning).apply(me.velocity, wanted))
    }

    /// Send a member standing on the bank to a spot instead of its place: it walks there on
    /// its route and stands at it, facing the spot's way.
    ///
    /// One sent while off the mesh first backs up to the approach it came down from.
    pub fn send(&mut self, i: usize, errand: Errand) {
        let animal = &mut self.animals[i];
        if animal.errand.is_some_and(|e| e.at == errand.at) {
            return;
        }
        let off = animal.backing.or_else(|| {
            animal
                .errand
                .filter(|_| animal.down)
                .and_then(|e| e.approach)
        });
        animal.errand = Some(errand);
        animal.standing = false;
        animal.held = 0;
        animal.down = false;
        animal.backing = off;
        if off.is_some() {
            self.mesh.clear_route(animal.id);
        } else {
            self.mesh
                .set_route(animal.id, request(errand.approach.unwrap_or(errand.at)));
        }
    }

    /// Send a member back from its spot to its place on the bank.
    pub fn send_back(&mut self, i: usize) {
        let animal = &mut self.animals[i];
        let Some(errand) = animal.errand.take() else {
            return;
        };
        animal.standing = false;
        animal.held = 0;
        // Off the mesh: first back up to the approach it came down from.
        let off = animal
            .backing
            .or_else(|| errand.approach.filter(|_| animal.down));
        animal.down = false;
        animal.backing = off;
        if off.is_some() {
            self.mesh.clear_route(animal.id);
        } else if let Some(place) = animal.place {
            self.mesh.set_route(animal.id, request(place));
        }
    }

    /// Set or clear the optional valley walker on layer 1 so the herd avoids it.
    pub fn set_walker(&mut self, walker: Option<(Vector3, Vector3)>) {
        self.walker = walker;
    }

    /// Set whether member `i` is currently bolting (faster flee pace).
    pub fn set_fleeing(&mut self, i: usize, fleeing: bool) {
        if let Some(animal) = self.animals.get_mut(i) {
            animal.pace_scale = if fleeing { num(2.0) } else { Number::ONE };
        }
    }

    /// The drinking spots on the bank, if the plan has any.
    #[must_use]
    pub fn drinking_spots(&self) -> &[Errand] {
        &self.drinking
    }

    /// The members.
    #[must_use]
    pub fn animals(&self) -> &[Animal] {
        &self.animals
    }

    /// Every member's body radius: the radius of the nav agent the herd's mesh is built for.
    pub fn radius(&self) -> Number {
        self.mesh.agent().radius
    }

    /// The herd's navigation mesh, which holds every member's route.
    #[must_use]
    pub fn mesh(&self) -> &NavMesh {
        &self.mesh
    }

    /// How many places the bank offers.
    #[must_use]
    pub fn places(&self) -> usize {
        self.places.len()
    }

    /// Whether the log has fallen.
    #[must_use]
    pub fn gate_closed(&self) -> bool {
        self.log_closed
    }

    /// The bank goal.
    #[must_use]
    pub fn goal(&self) -> Vector3 {
        self.goal
    }

    /// Ticks run.
    #[must_use]
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// What the last tick did.
    #[must_use]
    pub fn counts(&self) -> HerdCounts {
        self.counts
    }

    /// Whether every member stands at its place on the bank.
    #[must_use]
    pub fn settled(&self) -> bool {
        self.animals.iter().all(|a| a.standing)
    }
}

impl StateEncode for Herd {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.ticks.encode(digest);
        self.log_closed.encode(digest);
        for animal in &self.animals {
            animal.id.0.encode(digest);
            [animal.foot.x, animal.foot.y, animal.foot.z].encode(digest);
            [animal.velocity.x, animal.velocity.z].encode(digest);
            [animal.facing.x, animal.facing.z].encode(digest);
            animal.standing.encode(digest);
            animal.held.encode(digest);
            animal.on_bank.encode(digest);
            animal.down.encode(digest);
            animal
                .errand
                .map_or([Number::ZERO; 3], |e| [e.at.x, e.at.y, e.at.z])
                .encode(digest);
            animal
                .backing
                .map_or([Number::ZERO; 3], |b| [b.x, b.y, b.z])
                .encode(digest);
            animal
                .place
                .map_or([Number::ZERO; 3], |p| [p.x, p.y, p.z])
                .encode(digest);
        }
        self.mesh.state().encode(digest);
    }
}
