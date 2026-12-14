//! The navigation selection running in the proving ground: the reference
//! walker ticked on the world lane, and the navigation overlay fed each tick
//! with the mesh, the tile grid, the held path and what is solid.

use std::sync::{Arc, Mutex, PoisonError};

use thrum_core::profile::Number;
use thrum_nav::{Next, NoStore, OverlayGeometry, TileStore};
use thrum_nav_overlay::{NavOverlay, OverlayFeed, OverlaySolid, OverlayStyle};
use thrum_sim3d::Vector3;
use valley_walk_3d::{ValleyWalk, WalkLevels, WalkSettings};

use super::links::{LINK_WALKER, LinkValley, LinkWalker};
use super::routes::{KEEPER, RouteValley, RouteWalkers, STRAY};
use super::store::{CookedTiles, WalkLog};
use super::{NavValley, walker};

/// Per-tick allowance of the selection, in admitted cost; see the cost record.
pub const ALLOWANCE: u64 = 12_000;
/// Ticks the walker stands on the ridge before it sets off, so a capture's
/// first held frames show it at the start.
const SET_OFF: u64 = 120;
/// The tiles the overlay shows: the selection's ground from the far west bank
/// past the ridge, so the far valley shows unbuilt.
const SHOWN: ([i32; 2], [i32; 2]) = ([-6, -5], [7, 5]);

const POST: [f32; 4] = [0.30, 0.22, 0.15, 1.0];
const LOG: [f32; 4] = [0.36, 0.25, 0.16, 1.0];
const WALKER: [f32; 4] = [0.95, 0.55, 0.12, 1.0];
const FENCE: [f32; 4] = [0.42, 0.32, 0.20, 1.0];
/// The marsh's rails: orange, apart from every other overlay colour.
const MARSH: [f32; 4] = [1.00, 0.50, 0.05, 1.0];
/// The gate's frame: green while open, red while shut.
const GATE_OPEN: [f32; 4] = [0.15, 0.80, 0.25, 1.0];
const GATE_SHUT: [f32; 4] = [0.85, 0.12, 0.10, 1.0];
const LEAF: [f32; 4] = [0.55, 0.40, 0.25, 1.0];
/// The keeper and its route: blue. The stray and its route: magenta.
const KEEPER_COLOUR: [f32; 4] = [0.10, 0.35, 1.00, 1.0];
const STRAY_COLOUR: [f32; 4] = [0.95, 0.15, 0.80, 1.0];
/// Each route's next step, as a badge over its walker's head: white while it
/// walks to a corner, yellow while it stands at a shut nav gate, green once
/// arrived, black while it waits for a search, red for no way. White is lit
/// to a light grey, so no other badge is grey.
const STATUS_CORNER: [f32; 4] = [1.00, 1.00, 1.00, 1.0];
const STATUS_GATE: [f32; 4] = [1.00, 0.85, 0.05, 1.0];
const STATUS_ARRIVED: [f32; 4] = [0.10, 0.85, 0.20, 1.0];
const STATUS_SEARCHING: [f32; 4] = [0.03, 0.03, 0.03, 1.0];
const STATUS_NO_WAY: [f32; 4] = [0.90, 0.05, 0.05, 1.0];
/// The tiles the overlay shows of the route selection.
const ROUTES_SHOWN: ([i32; 2], [i32; 2]) = ([-3, -5], [4, -1]);
/// The tiles the overlay shows of the link selection (east bank, river, west bank and platform).
const LINKS_SHOWN: ([i32; 2], [i32; 2]) = ([-6, -3], [0, 2]);
const PLATFORM_COLOUR: [f32; 4] = [0.48, 0.42, 0.34, 1.0];

/// What the selection runs: the reference walker of WP2, WP7's keeper and stray,
/// or WP4's link walker across the river and platform.
enum Run {
    Reference(Box<ValleyWalk>),
    Routes {
        routes: Arc<RouteValley>,
        walkers: Box<RouteWalkers>,
    },
    Links {
        links: Arc<LinkValley>,
        walker: Box<LinkWalker>,
        jump_open: bool,
    },
}

/// The walker and the overlay's feed, owned by the world lane.
pub struct NavWalkDriver {
    valley: Arc<NavValley>,
    run: Run,
    /// The cooked tiles the reference walker reads, if a store is connected.
    store: Option<Arc<CookedTiles>>,
    log: Arc<Mutex<WalkLog>>,
    feed: OverlayFeed,
    ticks: u64,
    shown_revision: Option<(usize, usize, bool)>,
}

impl NavWalkDriver {
    /// A walker on the selection's ridge bound for its riverbank, feeding `feed`.
    #[must_use]
    pub fn new(valley: Arc<NavValley>, feed: OverlayFeed) -> Self {
        let agent = walker();
        let walk = ValleyWalk::new(
            agent,
            valley.ridge(),
            valley.riverbank(),
            WalkSettings::walking(&agent, ALLOWANCE),
        );
        let mut driver = Self {
            valley,
            run: Run::Reference(Box::new(walk)),
            store: None,
            log: Arc::default(),
            feed,
            ticks: 0,
            shown_revision: None,
        };
        driver.feed.set_visible(true);
        driver.publish(true);
        driver
    }

    /// The keeper and the stray on the selection with its marsh, fence and
    /// nav gate, feeding `feed`.
    #[must_use]
    pub fn routes(valley: Arc<NavValley>, routes: Arc<RouteValley>, feed: OverlayFeed) -> Self {
        let walkers = RouteWalkers::new(&routes, &[KEEPER, STRAY]);
        let mut driver = Self {
            valley,
            run: Run::Routes {
                routes,
                walkers: Box::new(walkers),
            },
            store: None,
            log: Arc::default(),
            feed,
            ticks: 0,
            shown_revision: None,
        };
        driver.feed.set_visible(true);
        driver.publish(true);
        driver
    }

    /// The link walker on the selection with its platform and three nav links,
    /// feeding `feed`.
    #[must_use]
    pub fn links(
        valley: Arc<NavValley>,
        links: Arc<LinkValley>,
        jump_open: bool,
        feed: OverlayFeed,
    ) -> Self {
        let walker = LinkWalker::new(&links, jump_open);
        let mut driver = Self {
            valley,
            run: Run::Links {
                links,
                walker: Box::new(walker),
                jump_open,
            },
            store: None,
            log: Arc::default(),
            feed,
            ticks: 0,
            shown_revision: None,
        };
        driver.feed.set_visible(true);
        driver.publish(true);
        driver
    }

    /// One world tick.
    pub fn tick(&mut self) {
        let changed = self.step();
        self.publish(changed);
    }

    /// Run `ticks` world ticks at once, so a capture can open part way through
    /// the walk; the overlay is fed once, at the end.
    pub fn advance(&mut self, ticks: u64) {
        let mut changed = false;
        for _ in 0..ticks {
            changed |= self.step();
        }
        self.publish(changed);
    }

    fn step(&mut self) -> bool {
        self.ticks += 1;
        let mut changed = false;
        let walk = match &mut self.run {
            Run::Reference(walk) => walk,
            Run::Routes { routes, walkers } => {
                walkers.tick(routes);
                return true;
            }
            Run::Links { links, walker, .. } => {
                walker.tick(links);
                return true;
            }
        };
        if self.ticks > SET_OFF && !walk.arrived() {
            let valley = Arc::clone(&self.valley);
            let levels = WalkLevels {
                open: valley.level(false),
                closed: valley.level(true),
                gate: valley.gate().bounds(),
            };
            let store: &dyn TileStore = match &self.store {
                Some(store) => store.as_ref(),
                None => &NoStore,
            };
            let report = self
                .log
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .tick(walk, levels, store);
            changed = !report.usable.is_empty() || report.gate_closed || report.asked.is_some();
        }
        changed
    }

    fn publish(&mut self, mesh_changed: bool) {
        let walk = match &self.run {
            Run::Reference(walk) => walk,
            Run::Routes { routes, .. } => {
                let routes = Arc::clone(routes);
                self.publish_routes(&routes);
                return;
            }
            Run::Links { links, .. } => {
                let links = Arc::clone(links);
                self.publish_links(&links);
                return;
            }
        };
        let mesh = walk.mesh();
        let revision = (
            mesh.state().usable(),
            mesh.state().queue().len(),
            walk.gate_closed(),
        );
        if mesh_changed || self.shown_revision != Some(revision) {
            let geometry: OverlayGeometry = mesh.overlay(SHOWN.0, SHOWN.1, walk.path());
            self.feed.set(&geometry);
            self.shown_revision = Some(revision);
        }
        let gate_closed = walk.gate_closed();
        let foot = walk.foot();
        let agent = walker();
        let mut solids: Vec<OverlaySolid> = self
            .valley
            .posts()
            .iter()
            .map(|post| OverlaySolid::Box {
                center: post.center,
                half_edges: post.half_edges,
                colour: POST,
            })
            .collect();
        if gate_closed {
            let gate = self.valley.gate();
            solids.push(OverlaySolid::Box {
                center: gate.center,
                half_edges: gate.half_edges,
                colour: LOG,
            });
        }
        solids.push(OverlaySolid::Capsule {
            base: foot,
            height: agent.height,
            radius: agent.radius,
            colour: WALKER,
        });
        self.feed.set_solids(&solids);
    }

    /// The link selection's overlay: the mesh, tiles, all three nav links, the
    /// walker's active route path, the solid platform and the walker capsule.
    fn publish_links(&mut self, links: &LinkValley) {
        let Run::Links {
            walker: lw,
            jump_open,
            ..
        } = &self.run
        else {
            return;
        };
        let mesh = lw.mesh();
        let geometry = mesh.overlay_with(
            links.level(),
            LINKS_SHOWN.0,
            LINKS_SHOWN.1,
            None,
            &[LINK_WALKER],
        );
        let revision = (
            mesh.state().usable(),
            mesh.state().queue().len(),
            *jump_open,
        );
        if self.shown_revision != Some(revision) {
            self.feed.set_mesh(&geometry.polygons, &geometry.portals);
            self.feed.set_tiles(&geometry.tiles);
            self.shown_revision = Some(revision);
        }
        let mut path_corners = Vec::new();
        if let Some(route) = geometry.routes.first()
            && !route.corners.is_empty()
        {
            path_corners.push(lw.foot());
            path_corners.extend_from_slice(&route.corners);
        }
        self.feed.set_path(&path_corners);
        self.feed.set_links(&geometry.links);
        let platform = links.platform();
        let agent = walker();
        let solids = vec![
            OverlaySolid::Box {
                center: platform.center,
                half_edges: platform.half_edges,
                colour: PLATFORM_COLOUR,
            },
            OverlaySolid::Capsule {
                base: lw.foot(),
                height: agent.height,
                radius: agent.radius,
                colour: WALKER,
            },
        ];
        self.feed.set_solids(&solids);
    }

    /// The route selection's overlay: the mesh and the tiles; each route in
    /// its walker's colour, the marsh's edge, the gate's frame in its state,
    /// its leaf, the fence and both walkers as solids.
    fn publish_routes(&mut self, routes: &RouteValley) {
        let Run::Routes { walkers, .. } = &self.run else {
            return;
        };
        let mesh = walkers.mesh();
        let geometry = mesh.overlay_with(
            routes.level(walkers.gate_open()),
            ROUTES_SHOWN.0,
            ROUTES_SHOWN.1,
            None,
            &[KEEPER, STRAY],
        );
        let revision = (
            mesh.state().usable(),
            mesh.state().queue().len(),
            walkers.gate_open(),
        );
        if self.shown_revision != Some(revision) {
            self.feed.set_mesh(&geometry.polygons, &geometry.portals);
            self.feed.set_tiles(&geometry.tiles);
            self.shown_revision = Some(revision);
        }
        let route = |id| geometry.routes.iter().find(|r| r.id == id);
        let route_of = |id| route(id).map_or_default(|r| r.corners.clone());
        let feet: Vec<(thrum_core::StableId, Vector3)> =
            walkers.walkers().iter().map(|w| (w.id, w.foot)).collect();
        let with_foot = |id, corners: Vec<Vector3>| {
            let mut line: Vec<Vector3> = feet
                .iter()
                .filter(|(w, _)| *w == id)
                .map(|(_, f)| *f)
                .collect();
            line.extend(corners);
            line
        };
        // Neither route is the overlay's one path: each is drawn in its walker's colour below.
        self.feed.set_path(&[]);
        let n = Number::from_i32;
        let mut solids: Vec<OverlaySolid> = routes
            .fence()
            .iter()
            .map(|length| OverlaySolid::Box {
                center: length.center,
                half_edges: length.half_edges,
                colour: FENCE,
            })
            .collect();
        // The marsh's edge: four low rails on its box.
        let marsh = routes.marsh();
        let lift = n(1) / n(10);
        let height_at = |x: Number, z: Number| {
            routes
                .fixed(true)
                .ground_height(x, z, 1)
                .ok()
                .flatten()
                .unwrap_or(Number::ZERO)
        };
        let corners = [
            Vector3::new(marsh.min.x, Number::ZERO, marsh.min.z),
            Vector3::new(marsh.max.x, Number::ZERO, marsh.min.z),
            Vector3::new(marsh.max.x, Number::ZERO, marsh.max.z),
            Vector3::new(marsh.min.x, Number::ZERO, marsh.max.z),
        ];
        let mut rail = Vec::new();
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            for k in 0..12 {
                let t0 = n(k) / n(12);
                let t1 = n(k + 1) / n(12);
                let mut p = a + (b - a) * t0;
                let mut q = a + (b - a) * t1;
                p.y = height_at(p.x, p.z) + lift;
                q.y = height_at(q.x, q.z) + lift;
                rail.push((p, q));
            }
        }
        for (p, q) in rail {
            solids.push(bar(p, q, n(1) / n(5), MARSH));
        }
        // The gate's frame in its state, and its leaf while shut.
        let gate = routes.gate();
        let open = walkers.gate_open();
        let frame = if open { GATE_OPEN } else { GATE_SHUT };
        let (low, high) = (gate.min(), gate.max());
        let ground = height_at(gate.center.x, gate.center.z);
        for z in [low.z, high.z] {
            let post = Vector3::new(gate.center.x, ground, z);
            solids.push(OverlaySolid::Box {
                center: post + Vector3::new(Number::ZERO, n(1), Number::ZERO),
                half_edges: [
                    Vector3::new(n(1) / n(8), Number::ZERO, Number::ZERO),
                    Vector3::new(Number::ZERO, n(1), Number::ZERO),
                    Vector3::new(Number::ZERO, Number::ZERO, n(1) / n(8)),
                ],
                colour: frame,
            });
        }
        let top = ground + n(2);
        solids.push(bar(
            Vector3::new(gate.center.x, top, low.z),
            Vector3::new(gate.center.x, top, high.z),
            n(1) / n(8),
            frame,
        ));
        // A plate over the frame in the gate's state, wide enough to read from above.
        solids.push(OverlaySolid::Box {
            center: Vector3::new(gate.center.x, top + n(1) / n(4), gate.center.z),
            half_edges: [
                Vector3::new(n(3) / n(4), Number::ZERO, Number::ZERO),
                Vector3::new(Number::ZERO, n(1) / n(16), Number::ZERO),
                Vector3::new(Number::ZERO, Number::ZERO, (high.z - low.z) / n(2)),
            ],
            colour: frame,
        });
        if !open {
            let leaf = routes.leaf();
            solids.push(OverlaySolid::Box {
                center: leaf.center,
                half_edges: leaf.half_edges,
                colour: LEAF,
            });
        }
        // Each route as a ribbon of bars a little above the ground, from
        // its walker's foot through the corners left.
        for (id, colour) in [(KEEPER, KEEPER_COLOUR), (STRAY, STRAY_COLOUR)] {
            let line = with_foot(id, route_of(id));
            for pair in line.windows(2) {
                let up = Vector3::new(Number::ZERO, n(1) / n(4), Number::ZERO);
                solids.push(bar(pair[0] + up, pair[1] + up, n(1) / n(10), colour));
            }
        }
        let agent = walker();
        // Each route's goal: a post in its walker's colour, so a goal that
        // moves is seen to move. Each route's next step: a badge over its
        // walker's head, from the overlay geometry's own status.
        for (id, colour) in [(KEEPER, KEEPER_COLOUR), (STRAY, STRAY_COLOUR)] {
            let Some(route) = route(id) else { continue };
            if let Some(goal) = route.goal {
                solids.push(bar(
                    goal,
                    goal + Vector3::new(Number::ZERO, n(3), Number::ZERO),
                    n(1) / n(5),
                    colour,
                ));
            }
            let badge = match route.next {
                Some(Next::Corner { .. }) => STATUS_CORNER,
                Some(Next::Gate { .. }) => STATUS_GATE,
                Some(Next::Link { .. }) => STATUS_GATE,
                Some(Next::Arrived) => STATUS_ARRIVED,
                Some(Next::NoWay { .. }) => STATUS_NO_WAY,
                Some(Next::Searching) | None => STATUS_SEARCHING,
            };
            if let Some((_, foot)) = feet.iter().find(|(w, _)| *w == id) {
                let over =
                    *foot + Vector3::new(Number::ZERO, agent.height + n(1) / n(2), Number::ZERO);
                solids.push(OverlaySolid::Box {
                    center: over,
                    half_edges: [
                        Vector3::new(n(1) / n(2), Number::ZERO, Number::ZERO),
                        Vector3::new(Number::ZERO, n(1) / n(10), Number::ZERO),
                        Vector3::new(Number::ZERO, Number::ZERO, n(1) / n(2)),
                    ],
                    colour: badge,
                });
            }
        }
        for (id, foot) in &feet {
            solids.push(OverlaySolid::Capsule {
                base: *foot,
                height: agent.height,
                radius: agent.radius,
                colour: if *id == KEEPER {
                    KEEPER_COLOUR
                } else {
                    STRAY_COLOUR
                },
            });
        }
        self.feed.set_solids(&solids);
    }

    /// Where the walker stands, its ticks and whether it arrived, for a capture's record.
    #[must_use]
    pub fn record(&self) -> serde_json::Value {
        let real = |n: Number| f32::from_bits(n.to_bits());
        let walk = match &self.run {
            Run::Reference(walk) => walk,
            Run::Routes { walkers, .. } => {
                let counts = walkers.counts();
                let each: Vec<serde_json::Value> = walkers
                    .walkers()
                    .iter()
                    .map(|w| {
                        serde_json::json!({
                            "id": if w.id == KEEPER { "keeper" } else { "stray" },
                            "foot": [real(w.foot.x), real(w.foot.y), real(w.foot.z)],
                            "next": format!("{:?}", w.next.map(|n| match n {
                                Next::Corner { .. } => "corner",
                                Next::Gate { .. } => "gate",
                                Next::Link { .. } => "link",
                                Next::Arrived => "arrived",
                                Next::Searching => "searching",
                                Next::NoWay { .. } => "no way",
                            })),
                        })
                    })
                    .collect();
                return serde_json::json!({
                    "tick": self.ticks,
                    "walkers": each,
                    "gate_open": walkers.gate_open(),
                    "opened": counts.opened,
                    "shut": counts.shut,
                    "served": counts.served,
                    "arrived": walkers.arrived(),
                    "usable_tiles": walkers.mesh().state().usable(),
                });
            }
            Run::Links {
                walker: lw,
                jump_open,
                ..
            } => {
                let foot = lw.foot();
                let counts = lw.counts();
                return serde_json::json!({
                    "tick": self.ticks,
                    "foot": [real(foot.x), real(foot.y), real(foot.z)],
                    "jump_open": jump_open,
                    "jumps": counts.jumps,
                    "ladders": counts.ladders,
                    "drops": counts.drops,
                    "arrived": lw.arrived(),
                    "usable_tiles": lw.mesh().state().usable(),
                });
            }
        };
        let foot = walk.foot();
        serde_json::json!({
            "tick": self.ticks,
            "walk_ticks": walk.ticks(),
            "foot": [real(foot.x), real(foot.y), real(foot.z)],
            "gate_closed": walk.gate_closed(),
            "arrived": walk.arrived(),
            "usable_tiles": walk.mesh().state().usable(),
        })
    }
}

/// The navigation selection over the valley.
///
/// # Errors
/// Refuses a valley without a solved river or a selection that cannot be assembled.
pub fn selection(valley: &crate::ForestValley) -> Result<NavValley, super::NavValleyError> {
    let depths = valley.river_depths().map_err(|e| e.to_string())?;
    NavValley::assemble(
        valley.ground_piece(),
        &valley.bank_boulders(),
        depths.as_ref(),
        &walker(),
    )
}

/// Assemble the selection over the valley, start its walker, run it `from`
/// ticks on, and return the overlay to add to the scene.
///
/// # Errors
/// Refuses a valley without a solved river or a selection that cannot be assembled.
pub fn prepare(
    valley: &crate::ForestValley,
    from: u64,
) -> Result<(NavWalkDriver, NavOverlay), super::NavValleyError> {
    prepare_with_store(valley, from, None).map(|(driver, overlay, _)| (driver, overlay))
}

/// [`prepare`], with the walker reading its tiles from a cooked store when
/// one is given. The probe gives the walk's store record.
///
/// # Errors
/// As [`prepare`].
pub fn prepare_with_store(
    valley: &crate::ForestValley,
    from: u64,
    store: Option<CookedTiles>,
) -> Result<(NavWalkDriver, NavOverlay, NavStoreProbe), super::NavValleyError> {
    let selection = Arc::new(selection(valley)?);
    let overlay = NavOverlay::new(OverlayStyle::default());
    let mut driver = NavWalkDriver::new(Arc::clone(&selection), overlay.feed());
    driver.store = store.map(Arc::new);
    let probe = NavStoreProbe {
        valley: selection,
        store: driver.store.clone(),
        log: Arc::clone(&driver.log),
    };
    driver.advance(from);
    Ok((driver, overlay, probe))
}

/// A view of the reference walker's tiles, kept beside the driver once the
/// world lane owns it.
pub struct NavStoreProbe {
    valley: Arc<NavValley>,
    store: Option<Arc<CookedTiles>>,
    log: Arc<Mutex<WalkLog>>,
}

impl NavStoreProbe {
    /// The walk's store record so far: tiles taken, built and refused, and
    /// each tile's digest.
    #[must_use]
    pub fn record(&self) -> serde_json::Value {
        let log = self
            .log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let reach = WalkSettings::walking(&walker(), ALLOWANCE).radius;
        log.record(&self.valley, reach, self.store.as_deref())
    }
}

fn bar(a: Vector3, b: Vector3, half: Number, colour: [f32; 4]) -> OverlaySolid {
    let along = (b - a) * (Number::ONE / Number::from_i32(2));
    let length = along.length();
    let (side, up) = if length > Number::ZERO {
        let flat = Vector3::new(along.x, Number::ZERO, along.z);
        let flat_length = flat.length();
        let side = if flat_length > Number::ZERO {
            Vector3::new(-flat.z, Number::ZERO, flat.x) * (half / flat_length)
        } else {
            Vector3::new(half, Number::ZERO, Number::ZERO)
        };
        (side, Vector3::new(Number::ZERO, half, Number::ZERO))
    } else {
        (
            Vector3::new(half, Number::ZERO, Number::ZERO),
            Vector3::new(Number::ZERO, half, Number::ZERO),
        )
    };
    let along = if length > Number::ZERO {
        along
    } else {
        Vector3::new(Number::ZERO, Number::ZERO, half)
    };
    OverlaySolid::Box {
        center: (a + b) * (Number::ONE / Number::from_i32(2)),
        half_edges: [along, up, side],
        colour,
    }
}

/// Assemble the selection with its platform and three nav links over the
/// valley, start the link walker, run it `from` ticks on, and return the
/// overlay to add to the scene.
///
/// # Errors
/// Refuses a valley without a solved river or a selection that cannot be assembled.
pub fn prepare_links(
    valley: &crate::ForestValley,
    from: u64,
    jump_open: bool,
) -> Result<(NavWalkDriver, NavOverlay), super::NavValleyError> {
    let selection = selection(valley)?;
    let links = LinkValley::assemble(&selection)?;
    let overlay = NavOverlay::new(OverlayStyle::default());
    let mut driver = NavWalkDriver::links(
        Arc::new(selection),
        Arc::new(links),
        jump_open,
        overlay.feed(),
    );
    driver.advance(from);
    Ok((driver, overlay))
}

/// Assemble the selection with its marsh, fence and nav gate over the
/// valley, start the keeper and the stray, run them `from` ticks on, and
/// return the overlay to add to the scene.
///
/// # Errors
/// Refuses a valley without a solved river or a selection that cannot be assembled.
pub fn prepare_routes(
    valley: &crate::ForestValley,
    from: u64,
) -> Result<(NavWalkDriver, NavOverlay), super::NavValleyError> {
    let selection = selection(valley)?;
    let routes = RouteValley::assemble(&selection)?;
    let overlay = NavOverlay::new(OverlayStyle::default());
    let mut driver = NavWalkDriver::routes(Arc::new(selection), Arc::new(routes), overlay.feed());
    driver.advance(from);
    Ok((driver, overlay))
}
