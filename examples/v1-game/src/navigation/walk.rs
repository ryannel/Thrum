//! The navigation selection running in the proving ground: the reference
//! walker ticked on the world lane, and the navigation overlay fed each tick
//! with the mesh, the tile grid, the held path and what is solid.

use std::sync::Arc;

use thrum_core::profile::Number;
use thrum_nav::OverlayGeometry;
use thrum_nav_overlay::{NavOverlay, OverlayFeed, OverlaySolid, OverlayStyle};
use valley_walk_3d::{ValleyWalk, WalkLevels, WalkSettings};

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

/// The walker and the overlay's feed, owned by the world lane.
pub struct NavWalkDriver {
    valley: Arc<NavValley>,
    walk: ValleyWalk,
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
            walk,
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
        if self.ticks > SET_OFF && !self.walk.arrived() {
            let valley = Arc::clone(&self.valley);
            let levels = WalkLevels {
                open: valley.level(false),
                closed: valley.level(true),
                gate: valley.gate().bounds(),
            };
            let report = self
                .walk
                .tick(levels, |jobs, build| jobs.iter_mut().for_each(build));
            changed = !report.usable.is_empty() || report.gate_closed || report.asked.is_some();
        }
        changed
    }

    fn publish(&mut self, mesh_changed: bool) {
        let mesh = self.walk.mesh();
        let revision = (
            mesh.state().usable(),
            mesh.state().queue().len(),
            self.walk.gate_closed(),
        );
        if mesh_changed || self.shown_revision != Some(revision) {
            let geometry: OverlayGeometry = mesh.overlay(SHOWN.0, SHOWN.1, self.walk.path());
            self.feed.set(&geometry);
            self.shown_revision = Some(revision);
        }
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
        if self.walk.gate_closed() {
            let gate = self.valley.gate();
            solids.push(OverlaySolid::Box {
                center: gate.center,
                half_edges: gate.half_edges,
                colour: LOG,
            });
        }
        solids.push(OverlaySolid::Capsule {
            base: self.walk.foot(),
            height: agent.height,
            radius: agent.radius,
            colour: WALKER,
        });
        self.feed.set_solids(&solids);
    }

    /// Where the walker stands, its ticks and whether it arrived, for a capture's record.
    #[must_use]
    pub fn record(&self) -> serde_json::Value {
        let foot = self.walk.foot();
        let real = |n: Number| f32::from_bits(n.to_bits());
        serde_json::json!({
            "tick": self.ticks,
            "walk_ticks": self.walk.ticks(),
            "foot": [real(foot.x), real(foot.y), real(foot.z)],
            "gate_closed": self.walk.gate_closed(),
            "arrived": self.walk.arrived(),
            "usable_tiles": self.walk.mesh().state().usable(),
        })
    }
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
    let depths = valley.river_depths().map_err(|e| e.to_string())?;
    let selection = NavValley::assemble(
        valley.ground_piece(),
        &valley.bank_boulders(),
        depths.as_ref(),
        &walker(),
    )?;
    let overlay = NavOverlay::new(OverlayStyle::default());
    let mut driver = NavWalkDriver::new(Arc::new(selection), overlay.feed());
    driver.advance(from);
    Ok((driver, overlay))
}
