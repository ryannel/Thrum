//! Body-following interaction waves. The GPU owns height and potential, and the
//! renderer and body query sample the same committed endpoint buffers.
mod entry;
mod gpu;
mod regions;
mod static_dent;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

pub use entry::Entry;
use thrum_water_model::Impulse;

const GRID_WIDTH: u32 = 256;
const SIDE: usize = GRID_WIDTH as usize;
const CELLS: usize = SIDE * SIDE;
const GRID_CELLS: u32 = GRID_WIDTH * GRID_WIDTH;
const NEAR: usize = 0;
const FAR: usize = 1;
const FINE: usize = 2;
const CELL_METRES: [f32; 3] = [0.25, 2.0, 0.02];
const FINE_TICKS: u64 = 2;
const GRAVITY: f32 = 9.81;
/// Density of the fluid carrying interaction waves, in kilograms per cubic metre.
pub const DENSITY: f32 = 1025.0;
const MAX_TICKS: u64 = 8;

/// Registered budget for interaction wave sources and regional solves.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Number of body reactions admitted per tick.
    pub bodies: u32,
    /// Number of impulses admitted per tick.
    pub impulses: u32,
    /// Number of region, depth and carriage current combinations solved by each level.
    pub solves: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            bodies: 16,
            impulses: 32,
            solves: 16,
        }
    }
}

/// A Gaussian pressure footprint, with its scales along the hull axes.
#[derive(Clone, Copy, Debug)]
pub struct BodyPressure {
    /// Stable body ID, shared with the query.
    pub id: u32,
    /// World x/z, metres.
    pub place: [f64; 2],
    /// Forward-axis angle from world x toward world z, radians.
    pub heading: f64,
    /// Longitudinal and lateral standard deviations, metres.
    pub footprint: [f64; 2],
    /// Vertical reaction returned by the game's water force, newtons.
    pub force: f64,
}

/// A uniformly loaded rectangular bottom. Each edge is spread by a
/// unit-area triangular filter, retaining the reaction at every width.
#[derive(Clone, Copy, Debug)]
pub struct Waterplane {
    /// Stable query body ID.
    pub id: u32,
    /// Centre on the sea in world x/z metres.
    pub place: [f64; 2],
    /// Angle from world x toward world z, radians.
    pub heading: f64,
    /// Loaded half length and half beam, metres.
    pub half_extent: [f64; 2],
    /// Radius of the edge transition on each axis, metres. Must be positive.
    pub spread: f64,
    /// Total vertical reaction, newtons.
    pub force: f64,
}

#[derive(Default)]
struct Page {
    follow: Option<u32>,
    bodies: Vec<BodyPressure>,
    planes: BTreeMap<u32, f64>,
    refused_bodies: u64,
}

// Both lobes of an entry are one source for capacity, regional
// admission and projection. A rejected source cannot leave a lone lobe.
#[derive(Clone, Copy)]
struct Kick {
    impulse: Impulse,
    couple: Option<[f32; 2]>,
}

#[derive(Default)]
struct ImpulsePage {
    impulses: Vec<Kick>,
    impulse_ids: BTreeSet<u64>,
    refused_impulses: u64,
}

#[derive(Default)]
struct Pages {
    bodies: BTreeMap<u64, Page>,
    impulses: BTreeMap<u64, ImpulsePage>,
    retired_through: Option<u64>,
}

impl Pages {
    fn retire_impulses(&mut self, tick: u64, reseek: bool) {
        if reseek {
            self.impulses.clear();
        } else {
            while self
                .impulses
                .first_key_value()
                .is_some_and(|(&first, _)| first <= tick)
            {
                self.impulses.pop_first();
            }
        }
        self.retired_through = Some(tick);
    }
}

/// Tick pages of forces and impulses. Posting the same tick replaces its page
/// of body reactions and keeps one impulse per stable ID.
#[derive(Clone)]
pub struct Mailbox {
    limits: Limits,
    fine: bool,
    pages: Arc<Mutex<Pages>>,
}

impl Mailbox {
    pub(super) fn new(limits: Limits, fine: bool) -> Self {
        Self {
            limits,
            fine,
            pages: Arc::default(),
        }
    }

    /// Post the reactions for this tick and optionally name the body the windows follow.
    /// # Panics
    /// Panics if another thread poisoned the mailbox.
    pub fn post_bodies(&self, tick: u64, follow: Option<u32>, bodies: Vec<BodyPressure>) {
        self.post_loads(tick, follow, bodies, &[]);
    }

    /// Post all reactions together, mixing rounded loads and rectangular
    /// waterplanes. IDs and limits are shared. The first valid load wins.
    /// # Panics
    /// Panics if another thread poisoned the mailbox.
    pub fn post_loads(
        &self,
        tick: u64,
        follow: Option<u32>,
        mut bodies: Vec<BodyPressure>,
        planes: &[Waterplane],
    ) {
        let mut edges = BTreeMap::new();
        let valid = |body: &BodyPressure| {
            body.place.iter().all(|v| v.is_finite())
                && body.heading.is_finite()
                && body.force.is_finite()
                && body.footprint.iter().all(|v| v.is_finite() && *v > 0.0)
        };
        bodies.retain(valid);
        for &plane in planes {
            let body = BodyPressure {
                id: plane.id,
                place: plane.place,
                heading: plane.heading,
                footprint: plane.half_extent,
                force: plane.force,
            };
            if plane.spread.is_finite()
                && plane.spread > 0.0
                && valid(&body)
                && !bodies.iter().any(|b| b.id == body.id)
            {
                edges.insert(body.id, plane.spread);
                bodies.push(body);
            }
        }
        bodies.sort_by_key(|body| body.id);
        bodies.dedup_by_key(|body| body.id);
        let mut pages = self.pages.lock().expect("water interaction mailbox");
        let page = pages.bodies.entry(tick).or_default();
        page.follow = follow;
        page.refused_bodies = bodies.len().saturating_sub(self.limits.bodies as usize) as u64;
        bodies.truncate(self.limits.bodies as usize);
        page.planes = edges;
        page.bodies = bodies;
        while pages.bodies.len() > 32 {
            pages.bodies.pop_first();
        }
    }

    /// The places and footprints of the bodies posted for the newest tick at or before
    /// `tick` (or the oldest page kept, when every page is later).
    /// # Panics
    /// Panics if another thread poisoned the mailbox.
    pub(super) fn bodies_at(&self, tick: u64) -> Vec<BodyPressure> {
        let pages = self.pages.lock().expect("water interaction mailbox");
        pages
            .bodies
            .range(..=tick)
            .next_back()
            .or_else(|| pages.bodies.first_key_value())
            .map_or_else(Vec::new, |(_, page)| page.bodies.clone())
    }

    /// Post a vertical impulse for its named tick. Pending impulses remain
    /// queued until submission reaches that tick. Retired ticks ignore late posts.
    /// # Panics
    /// Panics if another thread poisoned the mailbox.
    pub fn post_impulse(&self, impulse: Impulse) {
        self.post_kick(Kick {
            impulse,
            couple: None,
        });
    }

    fn post_kick(&self, kick: Kick) {
        let impulse = kick.impulse;
        if !impulse.place.iter().all(|v| v.is_finite())
            || !impulse.vertical.is_finite()
            || !impulse.radius.is_finite()
            || impulse.radius <= 0.0
        {
            return;
        }
        let mut pages = self.pages.lock().expect("water interaction mailbox");
        if pages
            .retired_through
            .is_some_and(|tick| impulse.tick <= tick)
        {
            return;
        }
        let page = pages.impulses.entry(impulse.tick).or_default();
        if page.impulse_ids.insert(impulse.id) {
            let index = page
                .impulses
                .partition_point(|entry| entry.impulse.id < impulse.id);
            page.impulses.insert(index, kick);
            if page.impulses.len() > self.limits.impulses as usize {
                page.impulses.pop();
                page.refused_impulses += 1;
            }
        }
    }
}

/// Submitted interaction state and cumulative omissions for diagnostics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    /// Previous and current endpoint ticks.
    pub endpoints: Option<[u64; 2]>,
    /// Number of submitted full resets.
    pub resets: u64,
    /// Number of omitted ticks due to the catch-up bound.
    pub dropped_ticks: u64,
    /// Reactions refused by the body capacity.
    pub refused_bodies: u64,
    /// Impulses refused by the impulse capacity.
    pub refused_impulses: u64,
    /// Sources whose region did not fit the solve budget, by level.
    pub refused_regions: [u64; 2],
    /// Number of wet regions in each window at the latest step.
    pub regions: [u32; 2],
    /// Number of active depth and carriage solves in each window at the latest step.
    pub solves: [u32; 2],
    /// Nonempty regional pressure sums for near, far and fine at this step.
    pub source_sums: [u32; 3],
    /// Subsequent depth or current solves that read those same sums.
    pub source_reuses: [u32; 3],
    /// Latest carriage ladder work in the near and far windows.
    pub carriage: [CarriageReport; 2],
    /// Latest CPU time spent sampling and labelling the windows, milliseconds.
    pub labelling_ms: f64,
    /// Latest fine-level work and cumulative omissions, when the profile enables it.
    pub fine: Option<FineReport>,
}

/// Carriage reductions and the largest residual current error at a window level.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarriageReport {
    /// Carriage currents omitted in regions that otherwise fit the solve budget.
    pub dropped: u32,
    /// Largest distance, in m/s, from a wet cell's current to its admitted span.
    pub maximum_error: f64,
}

/// Fine interaction work and capacity counters.
#[derive(Clone, Copy, Debug, Default)]
pub struct FineReport {
    /// Wet regions in the fine window.
    pub regions: u32,
    /// Region, depth and carriage solves across both substeps of the latest advanced frame.
    pub solves: u32,
    /// Carriage reductions across both substeps.
    pub carriage: CarriageReport,
    /// Number of ticks advanced on the latest submitted tick frame.
    pub steps: u32,
    /// Cumulative ticks omitted by the fine level's two-step bound.
    pub dropped_ticks: u64,
    /// Cumulative fine sources whose region exceeded the solve budget.
    pub refused_regions: u64,
}

/// Submitted world-space placement and packing for one interaction endpoint.
#[derive(Clone, Copy, Debug)]
pub struct Endpoint {
    /// Source tick stamped on this bank.
    pub tick: u64,
    /// World x/z of cell zero, for the near and far levels.
    pub origins: [[f32; 2]; 2],
    /// Offset in pairs of height and potential, for the near and far levels.
    pub offsets: [usize; 2],
    /// Fine-level endpoint shown at this end of the interpolation interval.
    pub fine: Option<FineEndpoint>,
}

/// Submitted world-space placement and packing for one fine endpoint.
#[derive(Clone, Copy, Debug)]
pub struct FineEndpoint {
    /// Source tick stamped on this plane.
    pub tick: u64,
    /// World x/z of its cell zero, in metres.
    pub origin: [f32; 2],
    /// Offset in pairs of height and potential.
    pub offset: usize,
}

/// Opt-in diagnostic access to the two committed endpoints.
#[derive(Clone)]
pub struct Witness {
    /// Previous and current submitted banks.
    pub endpoints: [Endpoint; 2],
    /// Packed row-major `[height, potential]` pairs in GPU memory.
    pub buffer: wgpu::Buffer,
}

impl Witness {
    /// Width and height of each level in cells.
    pub const SIDE: usize = SIDE;
    /// Metres per cell in each level.
    pub const CELL_METRES: [f32; 2] = [CELL_METRES[NEAR], CELL_METRES[FAR]];
    /// Metres per cell on the fine level.
    pub const FINE_CELL_METRES: f32 = CELL_METRES[FINE];
}

/// Optional witness receiver, updated only when the interaction state commits.
#[derive(Clone, Default)]
pub struct WitnessTap(pub(super) Arc<Mutex<Option<Witness>>>);

impl WitnessTap {
    /// Return the metadata and buffer of the latest submitted state.
    /// Copy it before the next frame is submitted to keep a snapshot.
    /// # Panics
    /// Panics if the witness lock was poisoned.
    pub fn latest(&self) -> Option<Witness> {
        self.0.lock().expect("interaction witness").clone()
    }
}

pub(crate) use gpu::{Interaction, SampleSettings};
