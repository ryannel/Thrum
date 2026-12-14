//! NAVIGATION WP4.8 in the proving ground's navigation selection: a solid
//! platform on the valley floor whose top is joined to nothing, and three nav
//! links (a two-way jump over the deep river, a two-way ladder up onto the
//! platform, and a one-way drop down from the platform to the ground on
//! another side).

use thrum_core::{StableId, profile::Number};
use thrum_nav::{
    Demand, Interest, NavBox, NavLevel, NavLink, NavMesh, Next, NoStore, RouteRequest,
};
use thrum_sim3d::{FixedLevel, MoveScene, PieceBuilder, Shape, Vector3, move_shape};

use super::{NavValley, NavValleyError, SolidBox, num, real, turned_box, walker};

/// Link ids.
pub const JUMP_LINK: u32 = 1;
/// Ladder link id.
pub const LADDER_LINK: u32 = 2;
/// One-way drop link id.
pub const DROP_LINK: u32 = 3;

/// Link kinds.
pub const KIND_JUMP: u32 = 1;
/// Ladder link kind.
pub const KIND_LADDER: u32 = 2;
/// Drop link kind.
pub const KIND_DROP: u32 = 3;

/// The link walker's entity identity.
pub const LINK_WALKER: StableId = StableId(4_001);
/// Per-tick allowance of tiles on demand, in admitted cost.
pub const LINK_TILE_ALLOWANCE: u64 = 16_000;
/// Per-tick allowance of the route pass.
pub const LINK_ROUTE_ALLOWANCE: u64 = 4_096;
/// Ticks before the walker sets off, so tiles round the river and platform are ready.
pub const LINK_SET_OFF: u64 = 90;
/// Distance the walker moves in one tick: 2.4 m/s at 60 ticks/s.
const STRIDE: f32 = 0.04;
/// Ticks spent crossing one link so the crossing reads cleanly in realtime capture.
const CROSS_TICKS: u64 = 45;

/// Near bank start (east of the deep river channel).
pub const NEAR_BANK: [f32; 2] = [-8.0, -3.0];
/// Jump link east end on the near bank beside the deep river channel.
pub const JUMP_EAST: [f32; 2] = [-13.0, -3.0];
/// Jump link west end on the far bank across the deep river channel.
pub const JUMP_WEST: [f32; 2] = [-31.5, -3.0];
/// Platform centre on the west valley floor, half-size 2.5 m (5 m x 5 m top).
pub const PLATFORM_CENTER: [f32; 2] = [-37.0, -3.0];
const PLATFORM_HALF: f32 = 2.5;
const PLATFORM_HEIGHT: f32 = 2.2;
/// Ladder link foot on the ground east of the platform.
pub const LADDER_FOOT: [f32; 2] = [-33.5, -3.0];
/// Ladder link top on the platform's east side.
pub const LADDER_TOP: [f32; 2] = [-35.5, -3.0];
/// Drop link start on the platform's south side.
pub const DROP_TOP: [f32; 2] = [-37.0, -4.5];
/// Drop link landing on the ground south of the platform.
pub const DROP_GROUND: [f32; 2] = [-37.0, -7.0];
/// Final ground goal south of the platform after dropping down.
pub const AFTER_DROP: [f32; 2] = [-37.0, -11.0];

/// The selection's WP4 additions: the solid platform and the three nav links.
pub struct LinkValley {
    fixed: FixedLevel,
    river: Vec<NavBox>,
    platform: SolidBox,
    links: [NavLink; 3],
    near_bank: Vector3,
    platform_top: Vector3,
    after_drop: Vector3,
}

impl LinkValley {
    /// Add the solid platform and the three nav links to the selection's level
    /// with its fallen-log gate open.
    ///
    /// # Errors
    /// Refuses a point off the ground or a box the builder refuses.
    pub fn assemble(selection: &NavValley) -> Result<Self, NavValleyError> {
        let bare = selection.fixed(false);
        let height = |x: f32, z: f32| -> Result<f32, NavValleyError> {
            bare.ground_height(num(x), num(z), 1)
                .map_err(|error| format!("link selection height: {error:?}"))?
                .map(real)
                .ok_or_else(|| format!("link selection: no ground at ({x}, {z})").into())
        };
        let point = |xz: [f32; 2]| -> Result<Vector3, NavValleyError> {
            Ok(Vector3::new(
                num(xz[0]),
                num(height(xz[0], xz[1])?),
                num(xz[1]),
            ))
        };

        // Seat the platform into the lowest ground under its footprint and raise
        // its walkable top PLATFORM_HEIGHT above the highest ground under it.
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        for (dx, dz) in [
            (-1.0, -1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (1.0, 1.0),
            (0.0, 0.0),
        ] {
            let h = height(
                PLATFORM_CENTER[0] + dx * PLATFORM_HALF,
                PLATFORM_CENTER[1] + dz * PLATFORM_HALF,
            )?;
            low = low.min(h);
            high = high.max(h);
        }
        let bottom = low - 1.0;
        let top = high + PLATFORM_HEIGHT;
        let platform = turned_box(
            Vector3::new(
                num(PLATFORM_CENTER[0]),
                num(f32::midpoint(bottom, top)),
                num(PLATFORM_CENTER[1]),
            ),
            [
                num(PLATFORM_HALF),
                num((top - bottom) * 0.5),
                num(PLATFORM_HALF),
            ],
            0.0,
        );

        let mut builder = PieceBuilder::default();
        let mut pieces = bare.pieces().to_vec();
        pieces.push(platform.piece(&mut builder)?);
        let fixed = FixedLevel::assemble(&pieces);

        let jump_start = point(JUMP_EAST)?;
        let jump_end = point(JUMP_WEST)?;
        let ladder_start = point(LADDER_FOOT)?;
        let ladder_end = Vector3::new(num(LADDER_TOP[0]), num(top), num(LADDER_TOP[1]));
        let drop_start = Vector3::new(num(DROP_TOP[0]), num(top), num(DROP_TOP[1]));
        let drop_end = point(DROP_GROUND)?;

        let links = [
            NavLink::two_way(JUMP_LINK, jump_start, jump_end, KIND_JUMP),
            NavLink::two_way(LADDER_LINK, ladder_start, ladder_end, KIND_LADDER),
            NavLink::one_way(DROP_LINK, drop_start, drop_end, KIND_DROP),
        ];

        Ok(Self {
            fixed,
            river: selection.river.clone(),
            platform,
            links,
            near_bank: point(NEAR_BANK)?,
            platform_top: Vector3::new(num(PLATFORM_CENTER[0]), num(top), num(PLATFORM_CENTER[1])),
            after_drop: point(AFTER_DROP)?,
        })
    }

    /// The fixed level with the solid platform added.
    #[must_use]
    pub fn fixed(&self) -> &FixedLevel {
        &self.fixed
    }

    /// The navigation level with the deep river closed and the three nav links.
    #[must_use]
    pub fn level(&self) -> NavLevel<'_> {
        NavLevel::new(&self.fixed)
            .with_nav_boxes(&self.river)
            .with_links(&self.links)
    }

    /// The solid platform box.
    #[must_use]
    pub fn platform(&self) -> SolidBox {
        self.platform
    }

    /// The three declared nav links.
    #[must_use]
    pub fn links(&self) -> &[NavLink; 3] {
        &self.links
    }

    /// Starting foot position on the near bank.
    #[must_use]
    pub fn near_bank(&self) -> Vector3 {
        self.near_bank
    }

    /// Centre of the platform's top.
    #[must_use]
    pub fn platform_top(&self) -> Vector3 {
        self.platform_top
    }

    /// Final goal on the ground south of the platform.
    #[must_use]
    pub fn after_drop(&self) -> Vector3 {
        self.after_drop
    }
}

#[derive(Debug, Clone, Copy)]
struct ActiveCrossing {
    kind: u32,
    near: Vector3,
    far: Vector3,
    ticks: u64,
}

/// Counts observed during the valley link walk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkWalkCounts {
    /// Jump links crossed.
    pub jumps: usize,
    /// Ladder links crossed.
    pub ladders: usize,
    /// Drop links crossed.
    pub drops: usize,
}

/// The walker driven by a route over [`LinkValley`].
pub struct LinkWalker {
    mesh: NavMesh,
    foot: Vector3,
    next: Option<Next>,
    crossing: Option<ActiveCrossing>,
    leg: u8,
    ticks: u64,
    jump_open: bool,
    counts: LinkWalkCounts,
}

impl LinkWalker {
    /// Place the walker on the near bank, optionally with the jump link closed.
    #[must_use]
    pub fn new(valley: &LinkValley, jump_open: bool) -> Self {
        let mut mesh = NavMesh::new(walker());
        mesh.declare_links(valley.level());
        if !jump_open {
            mesh.set_link_open(JUMP_LINK, false);
        }
        Self {
            mesh,
            foot: valley.near_bank(),
            next: None,
            crossing: None,
            leg: 0,
            ticks: 0,
            jump_open,
            counts: LinkWalkCounts::default(),
        }
    }

    /// Advance one tick.
    pub fn tick(&mut self, valley: &LinkValley) {
        self.ticks += 1;
        let level = valley.level();
        let interests = [
            Interest {
                at: self.foot,
                radius: num(28.0),
            },
            Interest {
                at: valley.platform_top(),
                radius: num(20.0),
            },
        ];
        let demand = Demand {
            allowance: LINK_TILE_ALLOWANCE,
            margin: num(16.0),
        };
        self.mesh.step(level, &interests, demand);
        self.mesh.ready(level, &NoStore, |jobs, build| {
            jobs.iter_mut().for_each(build);
        });
        if !self.jump_open {
            self.mesh.set_link_open(JUMP_LINK, false);
        }
        if self.ticks == LINK_SET_OFF {
            self.mesh.set_route(
                LINK_WALKER,
                RouteRequest::to(valley.platform_top(), num(0.6)),
            );
        }

        let foot = self.foot;
        self.mesh.route_pass(
            &|id| (id == LINK_WALKER).then_some(foot),
            LINK_ROUTE_ALLOWANCE,
            |jobs, run| {
                jobs.iter_mut().for_each(run);
            },
        );
        let next = self.mesh.next_step(LINK_WALKER);
        self.next = next;

        if let Some(mut crossing) = self.crossing {
            crossing.ticks += 1;
            let frac = (crossing.ticks as f32 / CROSS_TICKS as f32).min(1.0);
            let arc = match crossing.kind {
                KIND_JUMP => 1.8 * 4.0 * frac * (1.0 - frac),
                KIND_DROP => 0.4 * 4.0 * frac * (1.0 - frac),
                _ => 0.0,
            };
            let t = num(frac);
            let p = crossing.near + (crossing.far - crossing.near) * t;
            self.foot = Vector3::new(p.x, p.y + num(arc), p.z);
            if crossing.ticks >= CROSS_TICKS {
                self.foot = crossing.far;
                match crossing.kind {
                    KIND_JUMP => self.counts.jumps += 1,
                    KIND_LADDER => self.counts.ladders += 1,
                    KIND_DROP => self.counts.drops += 1,
                    _ => {}
                }
                self.crossing = None;
            } else {
                self.crossing = Some(crossing);
            }
            return;
        }

        match next {
            Some(Next::Corner { at, .. }) => {
                self.foot = move_toward(valley.fixed(), self.foot, at);
            }
            Some(Next::Link {
                kind, near, far, ..
            }) => {
                self.crossing = Some(ActiveCrossing {
                    kind,
                    near,
                    far,
                    ticks: 0,
                });
            }
            Some(Next::Arrived) => {
                if self.leg == 0 {
                    self.leg = 1;
                    self.mesh
                        .set_route(LINK_WALKER, RouteRequest::to(valley.after_drop(), num(0.6)));
                } else {
                    self.leg = 2;
                }
            }
            _ => {}
        }
    }

    /// The nav mesh.
    #[must_use]
    pub fn mesh(&self) -> &NavMesh {
        &self.mesh
    }

    /// Current foot position.
    #[must_use]
    pub fn foot(&self) -> Vector3 {
        self.foot
    }

    /// Current next step.
    #[must_use]
    pub fn next(&self) -> Option<Next> {
        self.next
    }

    /// Whether both legs (to platform top, then down to ground) have finished.
    #[must_use]
    pub fn arrived(&self) -> bool {
        self.leg >= 2
    }

    /// Crossing counts.
    #[must_use]
    pub fn counts(&self) -> LinkWalkCounts {
        self.counts
    }
}

fn move_toward(fixed: &FixedLevel, foot: Vector3, target: Vector3) -> Vector3 {
    let agent = walker();
    let dx = target.x - foot.x;
    let dz = target.z - foot.z;
    let dist = (dx * dx + dz * dz).sqrt();
    if dist <= Number::ZERO {
        return foot;
    }
    let stride = num(STRIDE);
    let step = Vector3::new(dx, Number::ZERO, dz) * (stride.min(dist) / dist);
    let up = Vector3::new(Number::ZERO, Number::ONE, Number::ZERO);
    let low = foot + up * agent.radius;
    let high = foot + up * (agent.height - agent.radius);
    let shape = Shape::Capsule {
        ends: [low, high],
        radius: agent.radius,
    };
    let scene = MoveScene {
        fixed: Some((fixed, agent.layers)),
        indexes: &[],
    };
    let settings = agent.move_settings();
    let Ok(moved) = move_shape(shape, step, step, scene, settings) else {
        return foot;
    };
    let mut end = moved.end;
    if moved.resting.floor.is_none() {
        let fall = -up * num(1.0);
        let dropped = shape.translated(end - low);
        if let Ok(settled) = move_shape(dropped, fall, fall, scene, settings) {
            end = settled.end;
        }
    }
    end - up * agent.radius
}
