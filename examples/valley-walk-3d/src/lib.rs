//! The reference walker of the proving ground's navigation selection: a
//! capsule that wants its nav agent's tiles round itself each tick, readies
//! them, holds a long path to its goal, replaces the path when a tile it
//! crosses changes or more tiles become usable, and takes one kinematic move
//! along it. A rule closes the fallen-log gate once the walker comes near it.

use thrum_core::profile::Number as N;
use thrum_nav::{
    BuildJob, Demand, Interest, NavAgent, NavLevel, NavMesh, NavPath, NextCorner, NoStore,
    PathOutcome, TileStore,
};
use thrum_sim3d::{FixedLevel, MoveScene, Shape, Vector3 as V, move_shape};

/// The level the walker reads, with the gate open and closed.
#[derive(Clone, Copy)]
pub struct WalkLevels<'a> {
    /// The gate open.
    pub open: NavLevel<'a>,
    /// The gate closed.
    pub closed: NavLevel<'a>,
    /// Lowest and highest corners of the gate's bounds.
    pub gate: (V, V),
}

impl WalkLevels<'_> {
    fn level(&self, closed: bool) -> NavLevel<'_> {
        if closed { self.closed } else { self.open }
    }

    fn fixed(&self, closed: bool) -> &FixedLevel {
        self.level(closed).fixed
    }
}

/// How the walker walks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WalkSettings {
    /// Distance moved in one tick.
    pub stride: N,
    /// How far round the walker its tiles are wanted.
    pub radius: N,
    /// The nav state's per-tick allowance and keep margin.
    pub demand: Demand,
    /// The gate closes once the walker is this near its middle across the
    /// ground. Zero never closes it.
    pub gate_trigger: N,
    /// Search work limit of one path question.
    pub search_limit: usize,
}

impl WalkSettings {
    /// Walking pace, 1.5 m/s at 60 ticks a second, with tiles wanted 24 m
    /// round and the gate closing when the walker is 14 m from it.
    #[must_use]
    pub fn walking(agent: &NavAgent, allowance: u64) -> Self {
        Self {
            stride: N::from_i32(1) / N::from_i32(40),
            radius: N::from_i32(24),
            demand: Demand {
                allowance,
                margin: agent.tile_size() / N::from_i32(2),
            },
            gate_trigger: N::from_i32(14),
            search_limit: 16_384,
        }
    }

    /// The same at running pace, 4 m/s.
    #[must_use]
    pub fn running(agent: &NavAgent, allowance: u64) -> Self {
        Self {
            stride: N::from_i32(1) / N::from_i32(15),
            ..Self::walking(agent, allowance)
        }
    }
}

/// Why the walker asked for a new path this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// It had none.
    New,
    /// A tile its path crosses changed or was dropped.
    Stale,
    /// Its path was incomplete and more tiles became usable.
    Extend,
}

/// What one tick did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WalkTick {
    /// Tiles that became usable.
    pub usable: Vec<[i32; 2]>,
    /// Tiles whose bytes were built.
    pub built: usize,
    /// Tiles whose bytes were taken from the tile store.
    pub stored: usize,
    /// Tiles whose store bytes were refused and built instead.
    pub refused: usize,
    /// Tiles still queued after the step.
    pub queued: usize,
    /// Why a path was asked for, if one was.
    pub asked: Option<Ask>,
    /// Polygons the path question visited.
    pub visited: usize,
    /// Whether the gate closed on this tick.
    pub gate_closed: bool,
    /// Whether the walker stood still short of its goal for want of tiles.
    pub waited: bool,
    /// Whether it stands at its goal.
    pub arrived: bool,
}

/// The walker, its nav agent's tiles and its held path.
pub struct ValleyWalk {
    mesh: NavMesh,
    settings: WalkSettings,
    foot: V,
    goal: V,
    path: Option<NavPath>,
    gate_closed: bool,
    arrived: bool,
    ticks: u64,
}

fn flat(a: V, b: V) -> N {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    (dx * dx + dz * dz).sqrt()
}

impl ValleyWalk {
    /// A walker standing at `foot` that goes to `goal`.
    #[must_use]
    pub fn new(agent: NavAgent, foot: V, goal: V, settings: WalkSettings) -> Self {
        Self {
            mesh: NavMesh::new(agent),
            settings,
            foot,
            goal,
            path: None,
            gate_closed: false,
            arrived: false,
            ticks: 0,
        }
    }

    /// Where the walker stands.
    #[must_use]
    pub fn foot(&self) -> V {
        self.foot
    }

    /// Where it goes.
    #[must_use]
    pub fn goal(&self) -> V {
        self.goal
    }

    /// The path it holds.
    #[must_use]
    pub fn path(&self) -> Option<&NavPath> {
        self.path.as_ref()
    }

    /// Its nav agent's tiles.
    #[must_use]
    pub fn mesh(&self) -> &NavMesh {
        &self.mesh
    }

    /// Whether the gate is closed.
    #[must_use]
    pub fn gate_closed(&self) -> bool {
        self.gate_closed
    }

    /// Whether the walker stands at its goal.
    #[must_use]
    pub fn arrived(&self) -> bool {
        self.arrived
    }

    /// Ticks taken.
    #[must_use]
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// One tick with no tile store. `run` executes the tile builds, side by
    /// side if it likes.
    pub fn tick<R>(&mut self, levels: WalkLevels<'_>, run: R) -> WalkTick
    where
        R: FnOnce(&mut [BuildJob], &(dyn Fn(&mut BuildJob) + Sync)),
    {
        self.tick_with_store(levels, &NoStore, run)
    }

    /// One tick, asking `store` for each queued tile's bytes and taking what
    /// it holds before building. A store changes no answer of the walk.
    pub fn tick_with_store<R>(
        &mut self,
        levels: WalkLevels<'_>,
        store: &dyn TileStore,
        run: R,
    ) -> WalkTick
    where
        R: FnOnce(&mut [BuildJob], &(dyn Fn(&mut BuildJob) + Sync)),
    {
        self.ticks += 1;
        let mut out = WalkTick::default();
        if !self.gate_closed
            && self.settings.gate_trigger > N::ZERO
            && flat(self.foot, (levels.gate.0 + levels.gate.1) / N::from_i32(2))
                <= self.settings.gate_trigger
        {
            self.gate_closed = true;
            out.gate_closed = true;
            self.mesh.level_changed(levels.gate.0, levels.gate.1);
        }
        let level = levels.level(self.gate_closed);
        let interest = Interest {
            at: self.foot,
            radius: self.settings.radius,
        };
        let report = self
            .mesh
            .step_with_store(level, &[interest], self.settings.demand, store);
        out.usable = report.usable;
        out.queued = report.queued.len();
        let counts = self.mesh.ready(level, store, run);
        out.built = counts.built;
        out.stored = counts.stored;
        out.refused = counts.refused;
        self.plan(&mut out);
        let before = self.foot;
        self.walk(levels.fixed(self.gate_closed));
        out.arrived = self.arrived;
        out.waited = !self.arrived && self.foot == before;
        out
    }

    fn reach(&self) -> N {
        self.mesh.agent().radius / N::from_i32(4)
    }

    fn plan(&mut self, out: &mut WalkTick) {
        let ask = match &self.path {
            None => Some(Ask::New),
            Some(path) => match self.mesh.next_corner(path, self.foot, self.reach()) {
                Err(_) => Some(Ask::Stale),
                Ok(_) if path.outcome != PathOutcome::Complete && !out.usable.is_empty() => {
                    Some(Ask::Extend)
                }
                Ok(_) => None,
            },
        };
        let Some(ask) = ask else { return };
        out.asked = Some(ask);
        self.path = self
            .mesh
            .long_path(self.foot, self.goal, self.settings.search_limit);
        out.visited = self.path.as_ref().map_or(0, |p| p.visited);
    }

    fn walk(&mut self, fixed: &FixedLevel) {
        let Some(path) = &self.path else { return };
        let agent = *self.mesh.agent();
        let at = match self.mesh.next_corner(path, self.foot, self.reach()) {
            Ok(NextCorner::Corner { at, .. }) => at,
            Ok(NextCorner::Link { far, .. }) => far,
            Ok(NextCorner::Arrived) => {
                self.arrived = path.outcome == PathOutcome::Complete;
                return;
            }
            Err(_) => return,
        };
        let foot = self.foot;
        let offset = V::new(at.x - foot.x, N::ZERO, at.z - foot.z);
        let distance = offset.length();
        if distance <= N::ZERO {
            return;
        }
        let motion = offset * (self.settings.stride.min(distance) / distance);
        let lift = agent.radius + N::from_i32(1) / N::from_i32(64);
        let up = V::AXES[1];
        let bottom = foot + up * lift;
        let shape = Shape::Capsule {
            ends: [bottom, foot + up * (agent.height - agent.radius)],
            radius: agent.radius,
        };
        let scene = MoveScene {
            fixed: Some((fixed, agent.layers)),
            indexes: &[],
        };
        let settings = agent.move_settings();
        let Ok(moved) = move_shape(shape, motion, motion, scene, settings) else {
            return;
        };
        let mut end = moved.end;
        if moved.resting.floor.is_none() {
            // Off the ground beyond the move's snap: fall up to a metre.
            let fall = -up;
            let shape = shape.translated(end - bottom);
            if let Ok(fallen) = move_shape(shape, fall, fall, scene, settings) {
                end = fallen.end;
            }
        }
        self.foot = foot + (end - bottom);
    }
}
