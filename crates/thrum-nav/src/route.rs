//! Mechanism 11's routes: a character's standing wish to reach a place, held
//! in the nav state under the entity, and the route pass that follows each
//! route, rations its searches and gives its next step.
//!
//! Nav links come in WP4, which adds a Link step beside a gate's: a link is
//! two corners in a row of the held path, and the step is given once the
//! character stands at the near end.

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader},
};
use thrum_sim3d::Vector3;

use crate::{NavFilter, NavMesh, NavPath, PathOutcome, PolyRef, TileStatus, n};

/// Default per-tick allowance in polygons visited plus coarse nodes settled.
pub const DEFAULT_ROUTE_ALLOWANCE: u64 = 8_000;

/// A route's search work limit when the game gives none, in polygon visits plus coarse settlements.
pub const DEFAULT_SEARCH_LIMIT: u32 = 4_096;

/// What the game asks of a route.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteRequest {
    /// Where to go.
    pub goal: Vector3,
    /// How near the goal, across the ground, counts as arrived.
    pub arrival: Number,
    /// How far the goal may move before the route searches again.
    pub tolerance: Number,
    /// Who may go where.
    pub filter: NavFilter,
    /// The most polygon visits and coarse settlements combined for one search.
    pub search_limit: u32,
}

impl RouteRequest {
    /// A route to a goal under the default filter, searching again once the
    /// goal moves by more than the arrival distance.
    pub fn to(goal: Vector3, arrival: Number) -> Self {
        Self {
            goal,
            arrival,
            tolerance: arrival,
            filter: NavFilter::new(),
            search_limit: DEFAULT_SEARCH_LIMIT,
        }
    }

    /// The same request under a filter.
    #[must_use]
    pub fn with_filter(self, filter: NavFilter) -> Self {
        Self { filter, ..self }
    }

    /// The same request with another goal tolerance.
    #[must_use]
    pub fn with_tolerance(self, tolerance: Number) -> Self {
        Self { tolerance, ..self }
    }

    /// The same request with another search work limit.
    #[must_use]
    pub fn with_search_limit(self, search_limit: u32) -> Self {
        Self {
            search_limit,
            ..self
        }
    }
}

/// What a character does now, which is all a game reads of its route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Next {
    /// Walk to this point. `last` says no corner follows it.
    Corner {
        /// The point.
        at: Vector3,
        /// Whether it ends the path.
        last: bool,
    },
    /// The character stands at the gate stop of a shut nav gate next on its
    /// path. The game opens it.
    Gate {
        /// The gate.
        gate: u16,
        /// The gate stop it stands at.
        stop: Vector3,
    },
    /// The character stands at a nav link's near end and the link is next on
    /// its path, and on every tick from then until it stands within
    /// nearest-point reach of the far end. The game makes the move.
    Link {
        /// The link's identity.
        link: u32,
        /// The link's kind, the game's number.
        kind: u32,
        /// The near end, as attached on the mesh.
        near: Vector3,
        /// The far end, as attached on the mesh.
        far: Vector3,
    },
    /// The character is within the arrival distance of the goal.
    Arrived,
    /// Waiting for a search or for a tile. No corner this tick.
    Searching,
    /// A finished search found the goal cannot be reached under the filter,
    /// or the route is at rest short of a goal inside the built tiles. The
    /// character stands at the reachable point nearest the goal that its
    /// searches found.
    NoWay {
        /// That point.
        nearest: Vector3,
    },
}

/// A nav gate a held path enters, measured against the path's own corners,
/// which hold no gate stop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Crossing {
    gate: u16,
    generation: u32,
    stop: Vector3,
    /// The first corner after the stop.
    index: u32,
    /// The first polygon of the gate's ground in the corridor.
    entry: u32,
}

/// A nav link a held path crosses, measured against the path's own corners,
/// which hold no gate stop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HeldLink {
    link: u32,
    generation: u32,
    kind: u32,
    near: Vector3,
    far: Vector3,
    /// Index in `held.corners` of the far end (`index - 1` is the near end).
    index: u32,
    /// Index in `held.corridor` of the far polygon.
    entry: u32,
}

/// The path a route holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Held {
    /// The goal it was found for.
    goal: Vector3,
    corridor: Vec<PolyRef>,
    /// Corners from the start to the end, with no gate stop.
    corners: Vec<Vector3>,
    outcome: PathOutcome,
    generations: Vec<([i32; 2], u32)>,
    crossings: Vec<Crossing>,
    links: Vec<HeldLink>,
    /// Whether a usable tile has come, been rebuilt or gone absent since the
    /// search that found the path.
    mesh_changed: bool,
}

impl Held {
    fn new(goal: Vector3, path: NavPath) -> Self {
        let mut corners = path.corners;
        let mut crossings = Vec::with_capacity(path.crossings.len());
        let mut removed_at = Vec::new();
        let mut removed = 0;
        for crossing in &path.crossings {
            let mut index = crossing.corner - removed;
            if crossing.in_corners {
                let pos = index - 1;
                corners.remove(pos);
                removed_at.push(crossing.corner - 1);
                removed += 1;
                index -= 1;
            }
            crossings.push(Crossing {
                gate: crossing.gate,
                generation: crossing.generation,
                stop: crossing.stop,
                index: count(index),
                entry: count(crossing.entry),
            });
        }
        let links = path
            .links
            .iter()
            .map(|step| {
                let shift = removed_at.iter().filter(|&&pos| pos < step.corner).count();
                HeldLink {
                    link: step.link,
                    generation: step.generation,
                    kind: step.kind,
                    near: step.near,
                    far: step.far,
                    index: count(step.corner - shift),
                    entry: count(step.entry),
                }
            })
            .collect();
        Self {
            goal,
            corridor: path.corridor,
            corners,
            outcome: path.outcome,
            generations: path.generations,
            crossings,
            links,
            mesh_changed: false,
        }
    }
}

/// A route as the nav state holds it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Route {
    request: RouteRequest,
    suspended: bool,
    held: Option<Held>,
    /// The next of the held path's corners to walk to.
    progress: u32,
    /// The held path's crossings the character has passed.
    passed: u32,
    next: Next,
}

/// A route as a caller reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteView {
    /// What the game asked.
    pub request: RouteRequest,
    /// The step given on the last route pass.
    pub next: Next,
    /// Whether the host has suspended it.
    pub suspended: bool,
    /// How the held path's search ended, if it holds one.
    pub outcome: Option<PathOutcome>,
    /// The points left to walk to on the held path, gate stops of shut gates
    /// included, as far as where a stale path stops.
    pub corners_left: Vec<Vector3>,
}

/// What one route pass did. The counts are the same on every machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutePassReport {
    /// Searches run, including any completed by the serial fallback.
    pub run: usize,
    /// Searches served.
    pub served: usize,
    /// The routes served, in the order served.
    pub served_routes: Vec<StableId>,
    /// Searches served for a route whose held path had gone stale.
    pub stale: usize,
    /// Routes that wanted a search and were left waiting for their turn.
    pub waiting: usize,
    /// Polygons the served searches visited.
    pub visited: usize,
    /// Coarse nodes settled by the served searches.
    pub coarse: usize,
}

/// One search the route pass may serve. Its result is a pure function of
/// the committed mesh and the route, so it may run on any worker.
#[derive(Debug)]
pub struct RouteSearch {
    /// The character.
    pub id: StableId,
    start: Vector3,
    goal: Vector3,
    limit: u32,
    filter: NavFilter,
    path: Option<NavPath>,
    ran: bool,
}

/// Where a stale held path stops: a point on the stretch before corner
/// `index`, at a fraction `t` along it.
#[derive(Debug, Clone, Copy)]
struct Cut {
    index: u32,
    t: Number,
    point: Vector3,
}

/// One point of the effective way ahead.
#[derive(Debug, Clone, Copy)]
enum Ahead {
    Corner(u32),
    Stop(u32),
    Cut,
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn flat(a: Vector3, b: Vector3) -> Number {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

/// The fraction along the stretch from `a` to `b` nearest `p` on the ground.
fn fraction(a: Vector3, b: Vector3, p: Vector3) -> Number {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let length = dx * dx + dz * dz;
    if length == Number::ZERO {
        return Number::ONE;
    }
    (((p.x - a.x) * dx + (p.z - a.z) * dz) / length).clamp(Number::ZERO, Number::ONE)
}

/// The fraction at which the stretch from `a` to `b`, from `from` on, first
/// enters a square on the ground.
fn entry(
    a: Vector3,
    b: Vector3,
    from: Number,
    low: [Number; 2],
    high: [Number; 2],
) -> Option<Number> {
    let (mut t0, mut t1) = (from, Number::ONE);
    for (start, delta, lo, hi) in [
        (a.x, b.x - a.x, low[0], high[0]),
        (a.z, b.z - a.z, low[1], high[1]),
    ] {
        if delta == Number::ZERO {
            if start < lo || start > hi {
                return None;
            }
            continue;
        }
        let (mut s0, mut s1) = ((lo - start) / delta, (hi - start) / delta);
        if s0 > s1 {
            std::mem::swap(&mut s0, &mut s1);
        }
        t0 = t0.max(s0);
        t1 = t1.min(s1);
    }
    (t0 <= t1).then_some(t0)
}

impl crate::NavState {
    /// Every incomplete held path may be searched again after a usable tile
    /// changes (mechanism 11's route at rest).
    pub(crate) fn usable_tiles_changed(&mut self) {
        for route in self.routes.values_mut() {
            if let Some(held) = &mut route.held
                && held.outcome == PathOutcome::Incomplete
            {
                held.mesh_changed = true;
            }
        }
    }
}

impl NavMesh {
    /// Decode has no tile geometry. Once ready, discard a contradicted
    /// path and its step together, keeping the request for normal service.
    pub(crate) fn check_restored_routes(&mut self) {
        let mut routes = std::mem::take(&mut self.state.routes);
        for route in routes.values_mut() {
            if let Some(held) = &route.held
                && !self.valid_entries(held, route.progress, route.passed)
            {
                route.held = None;
                route.next = Next::Searching;
                route.progress = 0;
                route.passed = 0;
            }
        }
        self.state.routes = routes;
    }

    fn valid_entries(&self, held: &Held, progress: u32, passed: u32) -> bool {
        // Stale tiles may have disappeared or changed polygon numbering.
        // Leave those transitions to cut, but check the rest of the path.
        let current = |poly: PolyRef| {
            let slot = held
                .generations
                .binary_search_by_key(&poly.tile, |g| g.0)
                .ok()?;
            if self.generation(poly.tile)? != held.generations[slot].1 {
                return None;
            }
            self.tile(poly.tile)
        };
        let mut seen = 0;
        for (i, pair) in held.corridor.windows(2).enumerate() {
            let (from, to) = (pair[0], pair[1]);
            let crossing = held
                .crossings
                .get(seen)
                .filter(|c| c.entry as usize == i + 1);
            let previous = &held.crossings[..seen];
            seen += usize::from(crossing.is_some());
            if held.links.iter().any(|l| l.entry as usize == i + 1) {
                continue;
            }
            let (Some(a), Some(b)) = (current(from), current(to)) else {
                continue;
            };
            let (Some(a), Some(b)) = (
                a.polygons.get(usize::from(from.poly)),
                b.polygons.get(usize::from(to.poly)),
            ) else {
                return false;
            };
            let gate = b.gate.filter(|_| a.gate != b.gate);
            if gate != crossing.map(|c| c.gate) {
                return false;
            }
            if let Some(c) = crossing {
                let Some((l, r)) = self.portal(from, to) else {
                    return false;
                };
                if !self.matches_entry(held, previous, c, l, r) {
                    return false;
                }
                if (seen <= passed as usize || c.index < progress)
                    && self
                        .state
                        .gate(c.gate)
                        .is_some_and(|g| !g.open && g.generation == c.generation)
                {
                    return false;
                }
            }
        }
        true
    }

    fn matches_entry(
        &self,
        held: &Held,
        previous: &[Crossing],
        crossing: &Crossing,
        l: Vector3,
        r: Vector3,
    ) -> bool {
        let segment = previous.last().map_or(0, |p| p.index as usize - 1);
        let matches = |start| {
            let (j, point) = crate::query::gate_stop(&held.corners, segment, start, l, r);
            j + 1 == crossing.index as usize && point == crossing.stop
        };
        // Held::new removed inserted stops. A gate whose generation changed
        // since service might have been either open or shut at search time.
        for prior in previous
            .iter()
            .rev()
            .take_while(|p| p.index as usize == segment + 1)
        {
            if let Some(gate) = self.state.gate(prior.gate)
                && gate.generation == prior.generation
            {
                if !gate.open {
                    return matches(prior.stop);
                }
            } else if matches(prior.stop) {
                return true;
            }
        }
        matches(held.corners[segment])
    }

    /// Set a character's route, replacing any it had. It gives Searching
    /// until the route pass has served its first search.
    pub fn set_route(&mut self, id: StableId, request: RouteRequest) {
        self.state.routes.insert(
            id,
            Route {
                request,
                suspended: false,
                held: None,
                progress: 0,
                passed: 0,
                next: Next::Searching,
            },
        );
    }

    /// Move a character's goal. The route searches again only once the goal
    /// lies further than its tolerance from the goal its path was found for.
    pub fn set_route_goal(&mut self, id: StableId, goal: Vector3) -> bool {
        self.state
            .routes
            .get_mut(&id)
            .map(|route| route.request.goal = goal)
            .is_some()
    }

    /// Clear a character's route, leaving nothing of it in the nav state.
    pub fn clear_route(&mut self, id: StableId) -> bool {
        let found = self.state.routes.remove(&id).is_some();
        if self.state.routes.is_empty() {
            self.state.cursor = None;
        }
        found
    }

    /// Suspend or resume a route. A suspended route is not advanced and asks
    /// for no search.
    pub fn suspend_route(&mut self, id: StableId, suspended: bool) -> bool {
        self.state
            .routes
            .get_mut(&id)
            .map(|route| route.suspended = suspended)
            .is_some()
    }

    /// A character's route.
    pub fn route(&self, id: StableId) -> Option<RouteView> {
        let route = self.state.routes.get(&id)?;
        Some(RouteView {
            request: route.request.clone(),
            next: route.next,
            suspended: route.suspended,
            outcome: route.held.as_ref().map(|held| held.outcome),
            corners_left: self.corners_left(route),
        })
    }

    /// A character's next step, as the last route pass gave it.
    pub fn next_step(&self, id: StableId) -> Option<Next> {
        self.state.routes.get(&id).map(|route| route.next)
    }

    /// Run the route pass over every route in entity order. `place` gives
    /// each character's committed place; a character with none is passed
    /// over as a suspended route is. Each route that is not suspended is
    /// moved along its held path and given its next step, from the path it
    /// held when the pass began. Then searches are served round robin in
    /// entity order, from the route after the last one served, while the
    /// sum of polygons visited and coarse nodes settled is below `allowance`. A
    /// path served now is followed from the next pass. `run` executes the
    /// searches, side by side if it likes; the results are taken in order.
    pub fn route_pass<R>(
        &mut self,
        place: &dyn Fn(StableId) -> Option<Vector3>,
        allowance: u64,
        mut run: R,
    ) -> RoutePassReport
    where
        R: FnMut(&mut [RouteSearch], &(dyn Fn(&mut RouteSearch) + Sync)),
    {
        let mut steps = Vec::with_capacity(self.state.routes.len());
        let mut wanting = Vec::new();
        for (&id, route) in &self.state.routes {
            if route.suspended {
                continue;
            }
            let Some(at) = place(id) else { continue };
            let (next, progress, passed, wants) = self.advance(route, at);
            steps.push((id, next, progress, passed));
            if wants {
                let stale = route.held.as_ref().is_some_and(|held| {
                    self.route_cut(route, held, Some(at))
                        .is_some_and(|(_, ready)| ready)
                });
                wanting.push((id, at, stale));
            }
        }
        for (id, next, progress, passed) in steps {
            if let Some(route) = self.state.routes.get_mut(&id) {
                route.next = next;
                route.progress = progress;
                route.passed = passed;
            }
        }
        // Round robin: from the first route after the last one served.
        let split = self.state.cursor.map_or(0, |cursor| {
            wanting.partition_point(|(id, _, _)| *id <= cursor)
        });
        wanting.rotate_left(split);
        let mut report = RoutePassReport::default();
        let mut spent = 0u64;
        let mut at = 0;
        let mut served = Vec::new();
        while at < wanting.len() && spent < allowance {
            // Reserve every preceding job's worst case. Only the last
            // job may cross the allowance. Reclaim unused work after the
            // group finishes, keeping at most eight searches in flight.
            let mut remaining = allowance - spent;
            let mut end = at;
            for &(id, _, _) in wanting[at..].iter().take(8) {
                let limit = u64::from(self.state.routes[&id].request.search_limit);
                end += 1;
                remaining = remaining.saturating_sub(limit.min(self.total_search_bound()));
                if remaining == 0 {
                    break;
                }
            }
            let mut jobs: Vec<RouteSearch> = wanting[at..end]
                .iter()
                .map(|&(id, start, _)| {
                    let request = &self.state.routes[&id].request;
                    RouteSearch {
                        id,
                        start,
                        goal: request.goal,
                        limit: request.search_limit,
                        filter: request.filter.clone(),
                        path: None,
                        ran: false,
                    }
                })
                .collect();
            let mesh = &*self;
            run(&mut jobs, &|job: &mut RouteSearch| {
                if !job.ran {
                    job.path = mesh.route_search(job);
                    job.ran = true;
                }
            });
            for mut job in jobs {
                let path = if job.ran {
                    job.path.take()
                } else {
                    self.route_search(&job)
                };
                report.run += 1;
                if let Some(path) = &path {
                    let cost = path.visited as u64 + path.coarse as u64;
                    spent = spent.saturating_add(cost);
                    report.visited += path.visited;
                    report.coarse += path.coarse;
                }
                report.served += 1;
                report.stale += usize::from(wanting[at].2);
                report.served_routes.push(job.id);
                served.push((job.id, job.goal, path));
                at += 1;
            }
        }
        report.waiting = wanting.len() - report.served;
        for (id, goal, path) in served {
            self.state.cursor = Some(id);
            if let Some(route) = self.state.routes.get_mut(&id) {
                route.held = path.map(|path| Held::new(goal, path));
                route.progress = 1;
                route.passed = 0;
            }
        }
        report
    }

    fn route_search(&self, job: &RouteSearch) -> Option<NavPath> {
        let limit = usize::try_from(job.limit).unwrap_or(usize::MAX);
        self.path_with(
            job.start,
            job.goal,
            limit,
            crate::query::SearchMode::Route,
            &job.filter,
        )
    }

    /// Where a stale held path stops, if it is stale, and whether the
    /// change that made it stale has settled so a search may serve it.
    fn link_cut(link: &HeldLink, progress: u32) -> Cut {
        if progress >= link.index || link.index <= 1 {
            Cut {
                index: link.index.max(1),
                t: Number::ZERO,
                point: link.near,
            }
        } else {
            Cut {
                index: link.index - 1,
                t: Number::ONE,
                point: link.near,
            }
        }
    }

    fn cut(&self, held: &Held, at: Vector3, progress: u32) -> Option<(Cut, bool)> {
        let mut best: Option<(Cut, bool)> = None;
        let mut take = |cut: Cut, ready: bool| {
            if best.is_none_or(|(b, _)| (cut.index, cut.t) < (b.index, b.t)) {
                best = Some((cut, ready));
            }
        };
        let changed = |tile: [i32; 2], generation: u32| {
            self.generation(tile) != Some(generation) || self.loaded(tile).is_none()
        };
        // Most ticks no tile of the path has changed: look at its tiles
        // once before looking along its corridor.
        let stale: Vec<[i32; 2]> = held
            .generations
            .iter()
            .filter(|&&(tile, generation)| changed(tile, generation))
            .map(|&(tile, _)| tile)
            .collect();
        if let Some(k) = (!stale.is_empty())
            .then(|| {
                held.corridor
                    .iter()
                    .position(|poly| stale.contains(&poly.tile))
            })
            .flatten()
        {
            let ready = held.generations.iter().all(|&(tile, generation)| {
                !changed(tile, generation)
                    || self.state.slots.get(&tile).is_none_or(|slot| {
                        slot.status == TileStatus::Usable && self.loaded(tile).is_some()
                    })
            });
            let tile = held.corridor[k].tile;
            let size = self.agent.tile_size();
            let low = [n(tile[0]) * size, n(tile[1]) * size];
            let high = [low[0] + size, low[1] + size];
            let inside = at.x >= low[0] && at.x <= high[0] && at.z >= low[1] && at.z <= high[1];
            let last = held.corners.len().saturating_sub(1);
            let first = usize::try_from(progress.max(1))
                .unwrap_or(1)
                .min(last.max(1));
            let mut cut = None;
            if inside || held.corners.len() < 2 {
                cut = Some(Cut {
                    index: count(first),
                    t: Number::ZERO,
                    point: at,
                });
            } else {
                for j in first - 1..last {
                    let step = count(j + 1);
                    if let Some(hl) = held.links.iter().find(|hl| hl.index == step) {
                        // A link segment (near -> far) is off-mesh, never walkable
                        // ground. Never intersect its chord with a tile square; if
                        // the link lands in the stale tile, stop at its near end.
                        if self.agent.tile_of(hl.far.x, hl.far.z) == tile {
                            cut = Some(Self::link_cut(hl, progress));
                            break;
                        }
                        continue;
                    }
                    let (a, b) = (held.corners[j], held.corners[j + 1]);
                    let from = if j + 1 == first {
                        fraction(a, b, at)
                    } else {
                        Number::ZERO
                    };
                    if let Some(t) = entry(a, b, from, low, high) {
                        cut = Some(Cut {
                            index: step,
                            t,
                            point: a + (b - a) * t,
                        });
                        break;
                    }
                }
            }
            if let Some(cut) = cut {
                take(cut, ready);
            }
        }
        best
    }

    /// The first crossing whose gate now refuses the route's filter after a
    /// change since the path was found.
    fn refused_crossing(&self, route: &Route, held: &Held) -> Option<usize> {
        held.crossings
            .iter()
            .position(|crossing| match self.state.gates.get(&crossing.gate) {
                Some(state) if state.generation == crossing.generation => false,
                Some(state) => route
                    .request
                    .filter
                    .crosses(state.open, state.lock)
                    .is_none(),
                None => true,
            })
    }

    /// The way ahead of a held path from a corner on: each corner, the gate
    /// stop of each crossing not yet passed whose gate is shut, and the
    /// point where a stale path stops, in order.
    fn ahead(
        &self,
        held: &Held,
        progress: u32,
        passed: u32,
        cut: Option<Cut>,
    ) -> Vec<(Ahead, Vector3)> {
        let mut out = Vec::new();
        let last = held.corners.len().saturating_sub(1);
        let start = usize::try_from(progress).unwrap_or(0).min(last);
        for i in start..=last {
            let index = count(i);
            let mut here: Vec<(Number, Ahead, Vector3)> = Vec::new();
            for (c, crossing) in held.crossings.iter().enumerate().skip(passed as usize) {
                if crossing.index != index || i == 0 {
                    continue;
                }
                let shut = self
                    .state
                    .gates
                    .get(&crossing.gate)
                    .is_some_and(|g| !g.open);
                if shut {
                    let t = fraction(held.corners[i - 1], held.corners[i], crossing.stop);
                    here.push((t, Ahead::Stop(count(c)), crossing.stop));
                }
            }
            let cut_here = cut.filter(|cut| cut.index == index);
            if let Some(cut) = cut_here {
                here.push((cut.t, Ahead::Cut, cut.point));
            }
            here.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            for (_, what, point) in here {
                out.push((what, point));
                if matches!(what, Ahead::Cut) {
                    return out;
                }
            }
            out.push((Ahead::Corner(index), held.corners[i]));
        }
        out
    }

    fn corners_left(&self, route: &Route) -> Vec<Vector3> {
        let Some(held) = &route.held else {
            return Vec::new();
        };
        let cut = self.route_cut(route, held, None).map(|(cut, _)| cut);
        self.ahead(held, route.progress, route.passed, cut)
            .into_iter()
            .map(|(_, point)| point)
            .collect()
    }

    /// The stop of a stale held path, from a changed tile or a gate that now
    /// refuses the route's filter, whichever comes first.
    fn route_cut(&self, route: &Route, held: &Held, at: Option<Vector3>) -> Option<(Cut, bool)> {
        let at = at.unwrap_or_else(|| {
            let i = usize::try_from(route.progress)
                .unwrap_or(0)
                .saturating_sub(1);
            held.corners.get(i).copied().unwrap_or(held.goal)
        });
        let mut best = self.cut(held, at, route.progress);
        if let Some(c) = self.refused_crossing(route, held) {
            let crossing = held.crossings[c];
            let i = crossing.index as usize;
            let t = if i == 0 {
                Number::ZERO
            } else {
                fraction(held.corners[i - 1], held.corners[i], crossing.stop)
            };
            let cut = Cut {
                index: crossing.index,
                t,
                point: crossing.stop,
            };
            if best.is_none_or(|(b, _)| (cut.index, cut.t) < (b.index, b.t)) {
                best = Some((cut, true));
            }
        }
        for link in &held.links {
            if link.index < route.progress {
                continue;
            }
            let link_changed = self
                .state
                .links
                .get(&link.link)
                .is_none_or(|l| !l.open || l.generation != link.generation)
                || route.request.filter.refuses_link(link.kind);
            let tile_stale = |p: Vector3| {
                let tile = self.agent.tile_of(p.x, p.z);
                self.loaded(tile).is_none()
                    || held
                        .generations
                        .iter()
                        .find(|&&(t, _)| t == tile)
                        .is_some_and(|&(_, generation)| self.generation(tile) != Some(generation))
            };
            let unattached = !self.attached_links.iter().any(|al| al.id == link.link)
                || tile_stale(link.near)
                || tile_stale(link.far);
            if link_changed || unattached {
                let ready = link_changed
                    || [link.near, link.far].into_iter().all(|p| {
                        let tile = self.agent.tile_of(p.x, p.z);
                        self.state.slots.get(&tile).is_none_or(|slot| {
                            slot.status == TileStatus::Usable && self.loaded(tile).is_some()
                        })
                    });
                let cut = Self::link_cut(link, route.progress);
                if best.is_none_or(|(b, _)| (cut.index, cut.t) < (b.index, b.t)) {
                    best = Some((cut, ready));
                }
                break;
            }
        }
        best
    }

    /// The nearest point of a route's goal, where a walker at `from` can go
    /// straight to it under the route's filter without passing a shut nav
    /// gate, which a route must stop at and give Nav gate for.
    fn straight_to_goal(&self, from: Vector3, request: &RouteRequest) -> Option<Vector3> {
        let goal = self.nearest_point(request.goal)?.at;
        self.straight_walk_unstopped(from, goal, &request.filter)
            .then_some(goal)
    }

    fn at_link_far_end(&self, at: Vector3, hl: &HeldLink) -> bool {
        let reach_far = self.agent.height;
        let near_d = (at - hl.near).dot(at - hl.near);
        let far_d = (at - hl.far).dot(at - hl.far);
        flat(at, hl.far) <= reach_far
            && (at.y - hl.far.y).abs() <= reach_far
            && far_d < near_d
            && self.nearest_point(at).is_some()
    }

    fn link_step(
        &self,
        at: Vector3,
        hl: &HeldLink,
        index: u32,
        progress: u32,
        passed: u32,
        wants: bool,
    ) -> (Next, u32, u32, bool) {
        let stands_near =
            flat(at, hl.near) <= self.agent.radius && (at.y - hl.near.y).abs() <= self.agent.height;
        if stands_near {
            (
                Next::Link {
                    link: hl.link,
                    kind: hl.kind,
                    near: hl.near,
                    far: hl.far,
                },
                index,
                passed,
                false,
            )
        } else {
            (
                Next::Corner {
                    at: hl.near,
                    last: false,
                },
                progress,
                passed,
                wants,
            )
        }
    }

    fn advance_passed_crossings(
        &self,
        held: &Held,
        at: Vector3,
        progress: u32,
        mut passed: u32,
    ) -> u32 {
        // Crossings behind the character are passed: those before its next
        // corner, and those of open gates whose stop it has walked by.
        while let Some(crossing) = held.crossings.get(passed as usize) {
            let behind = crossing.index < progress;
            let walked_by = crossing.index == progress
                && progress >= 1
                && self.state.gates.get(&crossing.gate).is_some_and(|g| g.open)
                && {
                    let i = progress as usize;
                    let (a, b) = (held.corners[i - 1], held.corners[i]);
                    fraction(a, b, at) >= fraction(a, b, crossing.stop)
                };
            if behind || walked_by {
                passed += 1;
            } else {
                break;
            }
        }
        passed
    }

    /// Move a route along its held path from the character's committed
    /// place: its next step, its progress and crossings passed, and whether
    /// it wants a search.
    fn advance(&self, route: &Route, at: Vector3) -> (Next, u32, u32, bool) {
        let request = &route.request;
        let Some(held) = &route.held else {
            return (Next::Searching, 0, 0, true);
        };
        let moved = (request.goal - held.goal).length() > request.tolerance;
        let mut progress = route.progress;
        let mut finished_last_link = false;
        if let Next::Link { link, .. } = route.next
            && let Some(hl) = held
                .links
                .iter()
                .find(|hl| hl.index == progress && hl.link == link)
        {
            if !self.at_link_far_end(at, hl) {
                return (route.next, progress, route.passed, false);
            }
            let last = count(held.corners.len().saturating_sub(1));
            if progress < last {
                progress += 1;
            } else {
                finished_last_link = true;
            }
        }
        if flat(at, request.goal) <= request.arrival
            && (at.y - request.goal.y).abs() <= self.agent.height
        {
            return (Next::Arrived, progress, route.passed, false);
        }
        let mut wants = moved;
        let cut = self.route_cut(route, held, Some(at));
        if let Some((_, ready)) = cut {
            wants |= ready;
        }
        let cut = cut.map(|(cut, _)| cut);
        let reach = self.agent.radius;
        let last = count(held.corners.len().saturating_sub(1));
        // A goal moved within the tolerance keeps the held path, but its last
        // corner was found for the old goal. On the last stretch the
        // character walks straight to the goal as it is now wherever that way
        // is open under the filter, with no search. Only where it is refused
        // from both the character and the held end does a last corner beyond
        // the arrival distance ask for a search early, so the character need
        // not stand at the old end waiting for one.
        let goal_moved = held.goal != request.goal;
        let direct = if goal_moved && progress >= last {
            self.straight_to_goal(at, request)
        } else {
            None
        };
        let end_misses_goal = goal_moved
            && held
                .corners
                .last()
                .is_some_and(|end| flat(*end, request.goal) > request.arrival);
        // A route at rest asks for no search (mechanism 11): a search is a
        // function of its start, its goal, its filter and the mesh, so one
        // asked again from where the held path's search began, for a goal
        // within the tolerance, gives the answer the route holds. An
        // incomplete path rests only while the usable tiles have stayed the
        // same since its search. A finished search that found no way
        // keeps its answer while the goal stays within the tolerance,
        // wherever the character stands: the goal is still in ground it
        // cannot reach. A stale path is not at rest, through `wants` above.
        let began_here =
            || held.corners.first().copied() == self.nearest_point(at).map(|point| point.at);
        let rests = || {
            !moved
                && match held.outcome {
                    PathOutcome::NoWay => true,
                    PathOutcome::Incomplete => !held.mesh_changed && began_here(),
                    PathOutcome::Complete => began_here(),
                }
        };
        if end_misses_goal
            && progress >= last
            && direct.is_none()
            && held
                .corners
                .last()
                .is_none_or(|end| self.straight_to_goal(*end, request).is_none())
            && !rests()
        {
            wants = true;
        }
        let passed = self.advance_passed_crossings(held, at, progress, route.passed);
        let ahead = self.ahead(held, progress, passed, cut);
        for (what, point) in ahead {
            let stands = flat(at, point) <= reach
                && (held.links.is_empty() || (at.y - point.y).abs() <= self.agent.height);
            match what {
                Ahead::Stop(c) => {
                    let crossing = held.crossings[c as usize];
                    let next = if stands {
                        Next::Gate {
                            gate: crossing.gate,
                            stop: crossing.stop,
                        }
                    } else {
                        Next::Corner {
                            at: point,
                            last: false,
                        }
                    };
                    return (next, progress, passed, wants);
                }
                Ahead::Cut => {
                    let next = if stands {
                        Next::Searching
                    } else {
                        Next::Corner {
                            at: point,
                            last: false,
                        }
                    };
                    return (next, progress, passed, wants);
                }
                Ahead::Corner(i) if i < last => {
                    if let Some(hl) = held.links.iter().find(|hl| hl.index == i) {
                        if self.at_link_far_end(at, hl) {
                            progress = i + 1;
                            continue;
                        }
                        return self.link_step(at, hl, i, progress, passed, wants);
                    }
                    if stands {
                        progress = i + 1;
                        continue;
                    }
                    return (
                        Next::Corner {
                            at: point,
                            last: false,
                        },
                        progress,
                        passed,
                        wants,
                    );
                }
                Ahead::Corner(i) => {
                    if !finished_last_link
                        && let Some(hl) = held.links.iter().find(|hl| hl.index == i)
                        && !self.at_link_far_end(at, hl)
                    {
                        return self.link_step(at, hl, i, progress, passed, wants);
                    }
                    if let Some(goal) = direct {
                        // The goal's nearest point, reached in a straight
                        // walk. Standing there is arriving, as it is at the
                        // end of the goal's own path, which a search would
                        // give from here and need not be asked for.
                        return if flat(at, goal) <= request.arrival {
                            (Next::Arrived, progress, passed, wants)
                        } else {
                            (
                                Next::Corner {
                                    at: goal,
                                    last: true,
                                },
                                progress,
                                passed,
                                wants,
                            )
                        };
                    }
                    if !stands {
                        return (
                            Next::Corner {
                                at: point,
                                last: true,
                            },
                            progress,
                            passed,
                            wants,
                        );
                    }
                    return match held.outcome {
                        // A path found for a goal since moved: the character
                        // has not arrived at the goal as it is now, and a
                        // finished search has not been asked about it, so it
                        // asks for the goal's own path.
                        _ if goal_moved && !rests() => (Next::Searching, progress, passed, true),
                        PathOutcome::Complete => {
                            // The goal's own path: its last corner is the
                            // goal's nearest point, the goal itself when the
                            // goal lies on the mesh.
                            if flat(at, point) <= request.arrival {
                                (Next::Arrived, progress, passed, wants)
                            } else {
                                (
                                    Next::Corner {
                                        at: point,
                                        last: true,
                                    },
                                    progress,
                                    passed,
                                    wants,
                                )
                            }
                        }
                        // At rest at the end of an incomplete path: waiting
                        // for a tile when the goal lies beyond the built
                        // tiles, and otherwise as near as the searches go.
                        PathOutcome::Incomplete if rests() => {
                            let tile = self.agent.tile_of(request.goal.x, request.goal.z);
                            let beyond = self.loaded(tile).is_none()
                                && self.nearest_point(request.goal).is_none();
                            let next = if beyond {
                                Next::Searching
                            } else {
                                Next::NoWay { nearest: point }
                            };
                            (next, progress, passed, wants)
                        }
                        PathOutcome::Incomplete => (Next::Searching, progress, passed, true),
                        PathOutcome::NoWay => {
                            (Next::NoWay { nearest: point }, progress, passed, wants)
                        }
                    };
                }
            }
        }
        (Next::Searching, progress, passed, true)
    }
}

fn encode_vector(value: Vector3, digest: &mut Digest<'_>) {
    [value.x, value.y, value.z].encode(digest);
}

fn decode_vector(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
    let [x, y, z] = <[Number; 3]>::decode(reader)?;
    Ok(Vector3::new(x, y, z))
}

fn finite(value: Vector3) -> bool {
    [value.x, value.y, value.z].is_finite()
}

fn decode_count(reader: &mut StateReader<'_>, each: usize) -> Result<usize, StateDecodeError> {
    let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
    reader.charge_allocation(count.saturating_mul(each))?;
    Ok(count)
}

fn outcome_code(outcome: PathOutcome) -> u8 {
    match outcome {
        PathOutcome::Complete => 0,
        PathOutcome::Incomplete => 1,
        PathOutcome::NoWay => 2,
    }
}

impl StateEncode for Next {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Corner { at, last } => {
                0u8.encode(digest);
                encode_vector(at, digest);
                last.encode(digest);
            }
            Self::Gate { gate, stop } => {
                1u8.encode(digest);
                gate.encode(digest);
                encode_vector(stop, digest);
            }
            Self::Arrived => 2u8.encode(digest),
            Self::Searching => 3u8.encode(digest),
            Self::NoWay { nearest } => {
                4u8.encode(digest);
                encode_vector(nearest, digest);
            }
            Self::Link {
                link,
                kind,
                near,
                far,
            } => {
                5u8.encode(digest);
                link.encode(digest);
                kind.encode(digest);
                encode_vector(near, digest);
                encode_vector(far, digest);
            }
        }
    }

    fn is_finite(&self) -> bool {
        match *self {
            Self::Corner { at, .. } => finite(at),
            Self::Gate { stop, .. } => finite(stop),
            Self::NoWay { nearest } => finite(nearest),
            Self::Link { near, far, .. } => finite(near) && finite(far),
            Self::Arrived | Self::Searching => true,
        }
    }
}

impl StateDecode for Next {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Corner {
                at: decode_vector(reader)?,
                last: bool::decode(reader)?,
            },
            1 => Self::Gate {
                gate: u16::decode(reader)?,
                stop: decode_vector(reader)?,
            },
            2 => Self::Arrived,
            3 => Self::Searching,
            4 => Self::NoWay {
                nearest: decode_vector(reader)?,
            },
            5 => Self::Link {
                link: u32::decode(reader)?,
                kind: u32::decode(reader)?,
                near: decode_vector(reader)?,
                far: decode_vector(reader)?,
            },
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl StateEncode for Held {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vector(self.goal, digest);
        (self.corridor.len() as u64).encode(digest);
        for poly in &self.corridor {
            poly.tile.encode(digest);
            poly.poly.encode(digest);
        }
        (self.corners.len() as u64).encode(digest);
        for corner in &self.corners {
            encode_vector(*corner, digest);
        }
        outcome_code(self.outcome).encode(digest);
        (self.generations.len() as u64).encode(digest);
        for (tile, generation) in &self.generations {
            tile.encode(digest);
            generation.encode(digest);
        }
        (self.crossings.len() as u64).encode(digest);
        for crossing in &self.crossings {
            crossing.gate.encode(digest);
            crossing.generation.encode(digest);
            encode_vector(crossing.stop, digest);
            crossing.index.encode(digest);
            crossing.entry.encode(digest);
        }
        let flags = u8::from(self.mesh_changed) | if self.links.is_empty() { 0 } else { 2 };
        flags.encode(digest);
        if !self.links.is_empty() {
            (self.links.len() as u64).encode(digest);
            for link in &self.links {
                link.link.encode(digest);
                link.generation.encode(digest);
                link.kind.encode(digest);
                encode_vector(link.near, digest);
                encode_vector(link.far, digest);
                link.index.encode(digest);
                link.entry.encode(digest);
            }
        }
    }

    fn is_finite(&self) -> bool {
        finite(self.goal)
            && self.corners.iter().all(|c| finite(*c))
            && self.crossings.iter().all(|c| finite(c.stop))
            && self.links.iter().all(|l| finite(l.near) && finite(l.far))
    }
}

// Removing inserted stops leaves the original stretch. Each coordinate
// must allow the same interpolation fraction on that stretch. Allow for
// binary32 rounding in subtraction, scaling and addition, including stops
// interpolated from an earlier stop on the same stretch.
fn on_stretch(a: Vector3, b: Vector3, stop: Vector3) -> bool {
    let (mut low, mut high) = (Number::ZERO, Number::ONE);
    for (start, end, value) in [(a.x, b.x, stop.x), (a.y, b.y, stop.y), (a.z, b.z, stop.z)] {
        let scale = start.abs().max(end.abs()).max(Number::ONE);
        let slack = scale / n(1 << 20);
        let delta = end - start;
        let offset = value - start;
        if !delta.is_finite() || !offset.is_finite() {
            return false;
        }
        if delta == Number::ZERO {
            if offset.abs() > slack {
                return false;
            }
        } else {
            let left = (offset - slack) / delta;
            let right = (offset + slack) / delta;
            low = low.max(left.min(right));
            high = high.min(left.max(right));
        }
    }
    low <= high
}

impl StateDecode for Held {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let goal = decode_vector(reader)?;
        let count = decode_count(reader, size_of::<PolyRef>())?;
        let mut corridor = Vec::with_capacity(count);
        for _ in 0..count {
            corridor.push(PolyRef {
                tile: <[i32; 2]>::decode(reader)?,
                poly: u16::decode(reader)?,
            });
        }
        // The search always holds the start's polygon and the funnel always
        // gives the start and the end, so a path with an empty corridor or
        // fewer than two corners is not one the engine could have made.
        if corridor.is_empty() {
            return Err(StateDecodeError::Invalid);
        }
        let count = decode_count(reader, size_of::<Vector3>())?;
        let mut corners = Vec::with_capacity(count);
        for _ in 0..count {
            corners.push(decode_vector(reader)?);
        }
        if corners.len() < 2 {
            return Err(StateDecodeError::Invalid);
        }
        let outcome = match u8::decode(reader)? {
            0 => PathOutcome::Complete,
            1 => PathOutcome::Incomplete,
            2 => PathOutcome::NoWay,
            _ => return Err(StateDecodeError::Invalid),
        };
        let count = decode_count(reader, size_of::<([i32; 2], u32)>())?;
        // cut relies on every corridor tile being watched. The generation
        // values may be stale, but the keys must still match the path.
        reader.charge_allocation(corridor.len().saturating_mul(size_of::<[i32; 2]>()))?;
        let tiles = crate::query::corridor_tiles(&corridor);
        if count != tiles.len() {
            return Err(StateDecodeError::Invalid);
        }
        let mut generations = Vec::with_capacity(count);
        for tile in tiles {
            if <[i32; 2]>::decode(reader)? != tile {
                return Err(StateDecodeError::Invalid);
            }
            generations.push((tile, u32::decode(reader)?));
        }
        let count = decode_count(reader, size_of::<Crossing>())?;
        let mut crossings: Vec<Crossing> = Vec::with_capacity(count);
        for _ in 0..count {
            let crossing = Crossing {
                gate: u16::decode(reader)?,
                generation: u32::decode(reader)?,
                stop: decode_vector(reader)?,
                index: u32::decode(reader)?,
                entry: u32::decode(reader)?,
            };
            // Each crossing enters a new corridor polygon. Several can lie
            // on one stretch, whose end is always after the start corner.
            let end = crossing.index as usize;
            if !(1..corners.len()).contains(&end)
                || !on_stretch(corners[end - 1], corners[end], crossing.stop)
                || !(1..corridor.len()).contains(&(crossing.entry as usize))
                || crossings
                    .last()
                    .is_some_and(|prev| crossing.entry <= prev.entry || crossing.index < prev.index)
            {
                return Err(StateDecodeError::Invalid);
            }
            crossings.push(crossing);
        }
        let flags = u8::decode(reader)?;
        if flags > 3 {
            return Err(StateDecodeError::Invalid);
        }
        let mesh_changed = flags & 1 != 0;
        let has_links = flags & 2 != 0;
        let mut links: Vec<HeldLink> = Vec::new();
        if has_links {
            let count = decode_count(reader, size_of::<HeldLink>())?;
            if count == 0 {
                return Err(StateDecodeError::Invalid);
            }
            links.reserve(count);
            for _ in 0..count {
                let link = HeldLink {
                    link: u32::decode(reader)?,
                    generation: u32::decode(reader)?,
                    kind: u32::decode(reader)?,
                    near: decode_vector(reader)?,
                    far: decode_vector(reader)?,
                    index: u32::decode(reader)?,
                    entry: u32::decode(reader)?,
                };
                if !(1..corners.len()).contains(&(link.index as usize))
                    || !(1..corridor.len()).contains(&(link.entry as usize))
                    || links
                        .last()
                        .is_some_and(|prev| link.entry <= prev.entry || link.index <= prev.index)
                {
                    return Err(StateDecodeError::Invalid);
                }
                links.push(link);
            }
        }
        Ok(Self {
            goal,
            corridor,
            corners,
            outcome,
            generations,
            crossings,
            links,
            mesh_changed,
        })
    }
}

impl StateEncode for Route {
    fn encode(&self, digest: &mut Digest<'_>) {
        let request = &self.request;
        encode_vector(request.goal, digest);
        request.arrival.encode(digest);
        request.tolerance.encode(digest);
        request.filter.encode(digest);
        request.search_limit.encode(digest);
        self.suspended.encode(digest);
        self.held.is_some().encode(digest);
        if let Some(held) = &self.held {
            held.encode(digest);
        }
        self.progress.encode(digest);
        self.passed.encode(digest);
        self.next.encode(digest);
    }

    fn is_finite(&self) -> bool {
        let request = &self.request;
        finite(request.goal)
            && [request.arrival, request.tolerance].is_finite()
            && request.filter.is_finite()
            && self.held.as_ref().is_none_or(StateEncode::is_finite)
            && self.next.is_finite()
    }
}

impl StateDecode for Route {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let request = RouteRequest {
            goal: decode_vector(reader)?,
            arrival: Number::decode(reader)?,
            tolerance: Number::decode(reader)?,
            filter: NavFilter::decode(reader)?,
            search_limit: u32::decode(reader)?,
        };
        let suspended = bool::decode(reader)?;
        let held = if bool::decode(reader)? {
            Some(Held::decode(reader)?)
        } else {
            None
        };
        let progress = u32::decode(reader)?;
        let passed = u32::decode(reader)?;
        let next = Next::decode(reader)?;
        if let Some(held) = &held {
            if !(1..held.corners.len()).contains(&(progress as usize))
                || passed as usize > held.crossings.len()
            {
                return Err(StateDecodeError::Invalid);
            }
            let (behind, ahead) = held.crossings.split_at(passed as usize);
            if behind.last().is_some_and(|c| c.index > progress) {
                return Err(StateDecodeError::Invalid);
            }
            // A newly served path retains the previous step for one tick,
            // but always resets progress and passed. Otherwise a Gate step
            // must still have its stop ahead on the current stretch.
            if (progress > 1 || passed > 0)
                && let Next::Gate { gate, stop } = next
                && !ahead
                    .iter()
                    .any(|c| c.index == progress && c.gate == gate && c.stop == stop)
            {
                return Err(StateDecodeError::Invalid);
            }
        } else if passed != 0 || progress > 1 {
            return Err(StateDecodeError::Invalid);
        }
        Ok(Self {
            request,
            suspended,
            held,
            progress,
            passed,
            next,
        })
    }
}
