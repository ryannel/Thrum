//! NAVIGATION WP7 in the proving ground's navigation selection: the marsh,
//! a fence with one gap, a nav gate across the gap whose leaf stops a body,
//! and two walkers of one nav agent, the keeper and the stray, that hold
//! routes between the same two places and differ by query filter alone.

use thrum_core::{StableId, profile::Number};
use thrum_nav::{
    AreaBox, Demand, Interest, NavBox, NavFilter, NavGate, NavLevel, NavMesh, Next, NoStore,
    RouteRequest,
};
use thrum_sim3d::{FixedLevel, MoveScene, PieceBuilder, Shape, Vector3, move_shape};

use super::{NavValley, NavValleyError, SolidBox, num, real, turned_box, walker};

/// The marsh's nav area.
pub const MARSH_AREA: u8 = 4;
/// The nav gate across the fence's gap.
pub const FENCE_GATE: u16 = 1;
/// The collision layer of the gate's leaf: the walkers' nav agent does not walk it.
pub const LEAF_LAYER: u8 = 1;
/// The keeper: skirts the marsh, opens nav gates.
pub const KEEPER: StableId = StableId(7_001);
/// The stray: wades the marsh, opens no nav gate.
pub const STRAY: StableId = StableId(7_002);
/// Per-tick allowance of the route pass, in polygons visited.
pub const ROUTE_ALLOWANCE: u64 = 4_096;
/// Per-tick allowance of tiles on demand, in admitted cost.
pub const TILE_ALLOWANCE: u64 = 12_000;
/// Ticks before the walkers are given their routes, so tiles round them are ready.
pub const SET_OFF: u64 = 120;
/// Distance a walker moves in a tick: 1.5 m/s at 60 ticks a second.
const STRIDE: f32 = 0.025;
/// Ticks the keeper stands at the gate's stop unlatching it before it opens:
/// three quarters of a second.
const UNLATCH: u64 = 45;
/// The keeper's rule shuts the gate again once it is this far past it.
const SHUT_BEHIND: f32 = 3.0;

/// The two places both walkers go between, either side of the marsh.
pub const FROM: [f32; 2] = [-12.0, -14.0];
/// See [`FROM`].
pub const TO: [f32; 2] = [26.0, -28.0];
/// Where the keeper's goal moves to, once, while it walks: 7 m south of [`TO`].
const MOVED_TO: [f32; 2] = [27.0, -35.0];
/// The keeper's rule moves its goal once it is this far past the gate.
const MOVE_PAST: f32 = 4.0;
/// The marsh's lowest and highest x and z. It lies across the stray's
/// straight way from [`FROM`] to the fence's north end, and deep enough north
/// to south that the keeper's way to the gap skirts its south edge.
const MARSH: [[f32; 2]; 2] = [[0.0, -22.0], [12.0, -6.0]];
/// The fence runs along this x from far south, where the valley floor goes
/// on past the navigation crop, to its north end: the way round its north
/// end is the short one.
const FENCE_X: f32 = 18.0;
const FENCE_SOUTH: f32 = -64.0;
const FENCE_NORTH: f32 = -13.75;
const FENCE_HALF_THICKNESS: f32 = 0.15;
const FENCE_HEIGHT: f32 = 1.2;
/// The gap's lowest and highest z.
const GAP: [f32; 2] = [-22.25, -19.75];
/// The gate box's half width across the fence.
const GATE_HALF_WIDTH: f32 = 0.5;

/// The selection's WP7 additions over its ground, boulders and posts.
pub struct RouteValley {
    shut: FixedLevel,
    open: FixedLevel,
    river: Vec<NavBox>,
    marsh: [AreaBox; 1],
    gates: [NavGate; 1],
    fence: Vec<SolidBox>,
    leaf: SolidBox,
    from: Vector3,
    to: Vector3,
    moved_to: Vector3,
}

impl RouteValley {
    /// Add the marsh, the fence and the nav gate to the selection's level
    /// with its log lying open.
    ///
    /// # Errors
    /// Refuses a piece off the ground or a box the builder refuses.
    pub fn assemble(selection: &NavValley) -> Result<Self, NavValleyError> {
        let bare = selection.fixed(false);
        let height = |x: f32, z: f32| -> Result<f32, NavValleyError> {
            bare.ground_height(num(x), num(z), 1)
                .map_err(|error| format!("route selection height: {error:?}"))?
                .map(real)
                .ok_or_else(|| format!("route selection: no ground at ({x}, {z})").into())
        };
        // Lowest and highest ground under a rectangle's corners and middle.
        let span = |x: [f32; 2], z: [f32; 2]| -> Result<(f32, f32), NavValleyError> {
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for (px, pz) in [
                (x[0], z[0]),
                (x[1], z[0]),
                (x[0], z[1]),
                (x[1], z[1]),
                (f32::midpoint(x[0], x[1]), f32::midpoint(z[0], z[1])),
            ] {
                // The navigation crop ends at z = -40: south of it the fence is
                // seated on the ground at its edge, which the valley floor
                // there keeps within a few tenths of a metre.
                let h = height(px, pz.max(-39.5))?;
                low = low.min(h);
                high = high.max(h);
            }
            Ok((low, high))
        };
        let mut builder = PieceBuilder::default();
        let mut pieces = bare.pieces().to_vec();
        let mut fence = Vec::new();
        let mut segment = |z0: f32, z1: f32| -> Result<(), NavValleyError> {
            let x = [
                FENCE_X - FENCE_HALF_THICKNESS,
                FENCE_X + FENCE_HALF_THICKNESS,
            ];
            let (low, high) = span(x, [z0, z1])?;
            let bottom = low - 0.5;
            let top = high + FENCE_HEIGHT;
            let solid = turned_box(
                Vector3::new(
                    num(FENCE_X),
                    num(f32::midpoint(bottom, top)),
                    num(f32::midpoint(z0, z1)),
                ),
                [
                    num(FENCE_HALF_THICKNESS),
                    num((top - bottom) / 2.0),
                    num((z1 - z0) / 2.0),
                ],
                0.0,
            );
            pieces.push(solid.piece(&mut builder)?);
            fence.push(solid);
            Ok(())
        };
        // Lengths of two metres or less, each seated on its own ground.
        for (start, end) in [(FENCE_SOUTH, GAP[0]), (GAP[1], FENCE_NORTH)] {
            let count = ((end - start) / 2.0).ceil().max(1.0);
            let length = (end - start) / count;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a few lengths"
            )]
            for k in 0..count as u32 {
                #[expect(clippy::cast_precision_loss, reason = "a few lengths")]
                let z0 = start + k as f32 * length;
                segment(
                    z0,
                    if k + 1 == count as u32 {
                        end
                    } else {
                        z0 + length
                    },
                )?;
            }
        }
        let open = FixedLevel::assemble(&pieces);

        let gate_x = [FENCE_X - GATE_HALF_WIDTH, FENCE_X + GATE_HALF_WIDTH];
        let (low, high) = span(gate_x, GAP)?;
        let (bottom, top) = (low - 0.5, high + 2.0);
        let center = Vector3::new(
            num(FENCE_X),
            num(f32::midpoint(bottom, top)),
            num(f32::midpoint(GAP[0], GAP[1])),
        );
        let gate = NavGate {
            id: FENCE_GATE,
            center,
            size: Vector3::new(
                num(2.0 * GATE_HALF_WIDTH),
                num(top - bottom),
                num(GAP[1] - GAP[0]),
            ),
            kind: 1,
            lock: 0,
            open: false,
        };
        // The leaf: a board across the gap, wholly inside the gate's box.
        let leaf = turned_box(
            center,
            [
                num(0.1),
                num((top - bottom) / 2.0 - 0.05),
                num((GAP[1] - GAP[0]) / 2.0 - 0.05),
            ],
            0.0,
        );
        let (leaf_min, leaf_max) = leaf.bounds();
        if !gate.holds(leaf_min, leaf_max) {
            return Err("route selection: the leaf reaches out of its gate".into());
        }
        pieces.push(
            builder
                .solid_box(LEAF_LAYER, leaf.center, leaf.half_edges)
                .map_err(|error| format!("route selection leaf refused: {error:?}"))?,
        );
        let shut = FixedLevel::assemble(&pieces);

        let (marsh_low, marsh_high) = span([MARSH[0][0], MARSH[1][0]], [MARSH[0][1], MARSH[1][1]])?;
        let marsh = AreaBox {
            min: Vector3::new(num(MARSH[0][0]), num(marsh_low - 4.0), num(MARSH[0][1])),
            max: Vector3::new(num(MARSH[1][0]), num(marsh_high + 4.0), num(MARSH[1][1])),
            area: MARSH_AREA,
        };
        let place = |p: [f32; 2]| -> Result<Vector3, NavValleyError> {
            Ok(Vector3::new(num(p[0]), num(height(p[0], p[1])?), num(p[1])))
        };
        Ok(Self {
            shut,
            open,
            river: selection.closed_to_walkers().to_vec(),
            marsh: [marsh],
            gates: [gate],
            fence,
            leaf,
            from: place(FROM)?,
            to: place(TO)?,
            moved_to: place(MOVED_TO)?,
        })
    }

    /// The level a nav build reads. The leaf is the gate's, so the level's
    /// tiles are the same with it standing or moved.
    #[must_use]
    pub fn level(&self, gate_open: bool) -> NavLevel<'_> {
        NavLevel::new(self.fixed(gate_open))
            .with_nav_boxes(&self.river)
            .with_area_boxes(&self.marsh)
            .with_gates(&self.gates)
    }

    /// The fixed collision, with the leaf standing across the gap or moved away.
    #[must_use]
    pub fn fixed(&self, gate_open: bool) -> &FixedLevel {
        if gate_open { &self.open } else { &self.shut }
    }

    /// The marsh's area box.
    #[must_use]
    pub fn marsh(&self) -> AreaBox {
        self.marsh[0]
    }

    /// The nav gate across the gap.
    #[must_use]
    pub fn gate(&self) -> NavGate {
        self.gates[0]
    }

    /// The fence's lengths.
    #[must_use]
    pub fn fence(&self) -> &[SolidBox] {
        &self.fence
    }

    /// The gate's leaf.
    #[must_use]
    pub fn leaf(&self) -> SolidBox {
        self.leaf
    }

    /// Where both walkers start, on the ground.
    #[must_use]
    pub fn from(&self) -> Vector3 {
        self.from
    }

    /// Where both walkers go, on the ground.
    #[must_use]
    pub fn to(&self) -> Vector3 {
        self.to
    }

    /// Where the keeper's goal moves to while it walks, on the ground.
    #[must_use]
    pub fn moved_to(&self) -> Vector3 {
        self.moved_to
    }
}

/// The keeper's query filter: the marsh costs eight times plain ground and
/// it may open nav gates.
#[must_use]
pub fn keeper_filter() -> NavFilter {
    NavFilter::new()
        .cost(MARSH_AREA, Number::from_i32(8))
        .opens_gates(Number::ONE)
}

/// The stray's query filter: the default, which takes the marsh at a cost
/// of one and opens no nav gate.
#[must_use]
pub fn stray_filter() -> NavFilter {
    NavFilter::new()
}

/// One walker of the selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RouteWalker {
    /// The character.
    pub id: StableId,
    /// Where it stands.
    pub foot: Vector3,
    /// Its route's last step.
    pub next: Option<Next>,
}

/// What a run of the walkers has seen, for a capture's record and the tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RouteCounts {
    /// Ticks the keeper stood at the gate's stop.
    pub at_gate: u64,
    /// Times the keeper's rule opened the gate.
    pub opened: u64,
    /// Times the keeper's rule shut it behind it.
    pub shut: u64,
    /// Searches the route pass served.
    pub served: u64,
    /// The tick the keeper's rule moved its goal, if it has.
    pub goal_moved: Option<u64>,
}

/// The keeper and the stray on one mesh with tiles on demand, ticked by
/// their rules.
pub struct RouteWalkers {
    mesh: NavMesh,
    walkers: Vec<RouteWalker>,
    gate_open: bool,
    ticks: u64,
    counts: RouteCounts,
}

impl RouteWalkers {
    /// The given walkers standing at the selection's start, routes not yet set.
    #[must_use]
    pub fn new(valley: &RouteValley, ids: &[StableId]) -> Self {
        // Start a step up and let the move's ground snap set the foot down,
        // for the ground under the body's width is not level.
        let start = valley.from() + Vector3::new(Number::ZERO, walker().step_height, Number::ZERO);
        Self {
            mesh: NavMesh::new(walker()),
            walkers: ids
                .iter()
                .map(|&id| RouteWalker {
                    id,
                    foot: start,
                    next: None,
                })
                .collect(),
            gate_open: false,
            ticks: 0,
            counts: RouteCounts::default(),
        }
    }

    /// One tick: tiles round the walkers, the route pass, then each walker's rule.
    pub fn tick(&mut self, valley: &RouteValley) {
        self.ticks += 1;
        let agent = walker();
        let level = valley.level(self.gate_open);
        let interests: Vec<Interest> = [valley.from(), valley.to()]
            .into_iter()
            .chain(self.walkers.iter().map(|w| w.foot))
            .map(|at| Interest {
                at,
                radius: Number::from_i32(20),
            })
            .collect();
        let demand = Demand {
            allowance: TILE_ALLOWANCE,
            margin: agent.tile_size() / Number::from_i32(2),
        };
        self.mesh.step(level, &interests, demand);
        self.mesh.ready(level, &NoStore, |jobs, build| {
            jobs.iter_mut().for_each(build);
        });
        if self.ticks == SET_OFF {
            for walker in &self.walkers {
                let filter = if walker.id == KEEPER {
                    keeper_filter()
                } else {
                    stray_filter()
                };
                let request = RouteRequest::to(valley.to(), agent.radius / Number::from_i32(2))
                    .with_filter(filter)
                    .with_search_limit(65_536);
                self.mesh.set_route(walker.id, request);
            }
        }
        if self.ticks < SET_OFF {
            return;
        }
        let feet: Vec<(StableId, Vector3)> = self.walkers.iter().map(|w| (w.id, w.foot)).collect();
        let place = |id: StableId| feet.iter().find(|(w, _)| *w == id).map(|(_, f)| *f);
        let report = self.mesh.route_pass(&place, ROUTE_ALLOWANCE, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
        self.counts.served += u64::try_from(report.served).unwrap_or(u64::MAX);
        let gate = valley.gate();
        let mut open = self.gate_open;
        for walker in &mut self.walkers {
            let next = self.mesh.next_step(walker.id);
            walker.next = next;
            match next {
                Some(Next::Corner { at, .. }) => {
                    walker.foot = step_toward(valley.fixed(open), walker.foot, at);
                }
                // The keeper's rule: at the gate's stop, unlatch it, then open
                // it and move the leaf.
                Some(Next::Gate { gate: id, .. }) if id == FENCE_GATE && walker.id == KEEPER => {
                    self.counts.at_gate += 1;
                    if !open && self.counts.at_gate >= UNLATCH {
                        open = true;
                        self.counts.opened += 1;
                    }
                }
                _ => {}
            }
        }
        // A little past the gate, the keeper's rule moves its goal, once.
        if self.counts.goal_moved.is_none()
            && self
                .walkers
                .iter()
                .any(|w| w.id == KEEPER && real(w.foot.x) > real(gate.center.x) + MOVE_PAST)
        {
            self.mesh.set_route_goal(KEEPER, valley.moved_to());
            self.counts.goal_moved = Some(self.ticks);
        }
        // Once the keeper is well past, its rule shuts the gate behind it.
        if open
            && self
                .walkers
                .iter()
                .any(|w| w.id == KEEPER && real(w.foot.x) > real(gate.center.x) + SHUT_BEHIND)
        {
            open = false;
            self.counts.shut += 1;
        }
        if open != self.gate_open {
            self.set_gate(valley, open);
        }
    }

    fn set_gate(&mut self, valley: &RouteValley, open: bool) {
        self.gate_open = open;
        self.mesh.set_gate_open(FENCE_GATE, open);
        // The leaf moved: the level's change touches no tile, for the leaf is the gate's.
        let (min, max) = valley.leaf().bounds();
        let touched = self.mesh.piece_changed(valley.level(open), min, max);
        debug_assert!(touched.is_empty(), "the leaf changed tiles {touched:?}");
    }

    /// Shut or open the gate by a rule from outside, as a test does.
    pub fn force_gate(&mut self, valley: &RouteValley, open: bool) {
        self.set_gate(valley, open);
    }

    /// The mesh the walkers share.
    #[must_use]
    pub fn mesh(&self) -> &NavMesh {
        &self.mesh
    }

    /// The walkers, in the order given.
    #[must_use]
    pub fn walkers(&self) -> &[RouteWalker] {
        &self.walkers
    }

    /// Whether the gate is open.
    #[must_use]
    pub fn gate_open(&self) -> bool {
        self.gate_open
    }

    /// Ticks run.
    #[must_use]
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// What the run has seen.
    #[must_use]
    pub fn counts(&self) -> RouteCounts {
        self.counts
    }

    /// Whether every walker's route gave Arrived.
    #[must_use]
    pub fn arrived(&self) -> bool {
        self.walkers.iter().all(|w| w.next == Some(Next::Arrived))
    }
}

fn body(foot: Vector3) -> (Shape, Number) {
    let agent = walker();
    let lift = agent.radius + Number::ONE / Number::from_i32(64);
    let shape = Shape::Capsule {
        ends: [
            foot + Vector3::new(Number::ZERO, lift, Number::ZERO),
            foot + Vector3::new(Number::ZERO, agent.height - agent.radius, Number::ZERO),
        ],
        radius: agent.radius,
    };
    (shape, lift)
}

fn anchor(shape: Shape) -> Vector3 {
    match shape {
        Shape::Capsule { ends, .. } => ends[0],
        _ => Vector3::ZERO,
    }
}

/// One tick of SIM-3D's kinematic move towards `target`, colliding with the
/// ground's layer and the leaf's, then down to the ground if it left it.
fn step_toward(level: &FixedLevel, foot: Vector3, target: Vector3) -> Vector3 {
    let agent = walker();
    let stride = num(STRIDE);
    let offset = Vector3::new(target.x - foot.x, Number::ZERO, target.z - foot.z);
    let distance = offset.length();
    if distance <= Number::ZERO {
        return foot;
    }
    let motion = offset * (stride.min(distance) / distance);
    let (shape, lift) = body(foot);
    let scene = MoveScene {
        fixed: Some((level, agent.layers | (1 << LEAF_LAYER))),
        indexes: &[],
    };
    let settings = agent.move_settings();
    let Ok(moved) = move_shape(shape, motion, motion, scene, settings) else {
        return foot;
    };
    let mut end = moved.end;
    if moved.resting.floor.is_none() {
        let fall = Vector3::new(Number::ZERO, -stride * Number::from_i32(4), Number::ZERO);
        if let Ok(fallen) = move_shape(
            shape.translated(end - anchor(shape)),
            fall,
            fall,
            scene,
            settings,
        ) {
            end = fallen.end;
        }
    }
    end - Vector3::new(Number::ZERO, lift, Number::ZERO)
}
