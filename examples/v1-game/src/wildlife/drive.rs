//! The wildlife selection running in the proving ground: the herd and the
//! flock ticked on the world lane, drawn as stand-in solids through the
//! navigation overlay, with the stand's posts and the fallen log.

use std::sync::Arc;

use thrum_core::profile::Number;
use thrum_nav_overlay::{NavOverlay, OverlayFeed, OverlaySolid, OverlayStyle};
use thrum_sim3d::Vector3;

use super::{FlockPlan, HerdPlan, Wildlife, num};
use crate::navigation::{NavValley, NavValleyError, walker};

const POST: [f32; 4] = [0.30, 0.22, 0.15, 1.0];
const LOG: [f32; 4] = [0.36, 0.25, 0.16, 1.0];
/// A deer's coat, its pale rump and a bird's dark back.
const COAT: [f32; 4] = [0.58, 0.40, 0.24, 1.0];
const RUMP: [f32; 4] = [0.86, 0.80, 0.70, 1.0];
const BIRD: [f32; 4] = [0.10, 0.10, 0.12, 1.0];
const WALKER_COAT: [f32; 4] = [0.78, 0.16, 0.16, 1.0];
const WALKER_HEAD: [f32; 4] = [0.92, 0.82, 0.72, 1.0];

/// The herd and the flock, and the overlay's feed, owned by the world lane.
pub struct WildlifeDriver {
    valley: Arc<NavValley>,
    wildlife: Wildlife,
    feed: OverlayFeed,
}

impl WildlifeDriver {
    /// The proving ground's herd and flock over the selection, feeding `feed`.
    #[must_use]
    pub fn new(valley: Arc<NavValley>, feed: OverlayFeed) -> Self {
        let wildlife = Wildlife::with_turns(&valley, HerdPlan::drinking(), FlockPlan::circling());
        let driver = Self {
            valley,
            wildlife,
            feed,
        };
        driver.feed.set_visible(true);
        driver.publish();
        driver
    }

    /// The proving ground's wildlife selection with NPC WP5's valley walker, feeding `feed`.
    #[must_use]
    pub fn with_walker(valley: Arc<NavValley>, feed: OverlayFeed) -> Self {
        let wildlife = Wildlife::with_walker(&valley, HerdPlan::walker(), FlockPlan::circling());
        let driver = Self {
            valley,
            wildlife,
            feed,
        };
        driver.feed.set_visible(true);
        driver.publish();
        driver
    }

    /// One world tick.
    pub fn tick(&mut self) {
        self.wildlife.tick(&self.valley);
        self.publish();
    }

    /// Run `ticks` world ticks at once, so a capture can open part way
    /// through the crossing; the overlay is fed once, at the end.
    pub fn advance(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.wildlife.tick(&self.valley);
        }
        self.publish();
    }

    /// The herd and the flock.
    #[must_use]
    pub fn wildlife(&self) -> &Wildlife {
        &self.wildlife
    }

    fn publish(&self) {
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
        let herd = self.wildlife.herd();
        if herd.gate_closed() {
            let log = self.valley.gate();
            solids.push(OverlaySolid::Box {
                center: log.center,
                half_edges: log.half_edges,
                colour: LOG,
            });
        }
        for animal in herd.animals() {
            animal_solids(animal.foot, animal.facing, &mut solids);
        }
        for bird in self.wildlife.flock().birds() {
            let sitting = bird.perch.filter(|_| bird.perched).map(|p| p.facing);
            bird_solids(bird.position, bird.velocity, sitting, &mut solids);
        }
        if let Some(walker) = self.wildlife.walker()
            && walker.active()
        {
            walker_solids(walker.foot(), walker.facing(), &mut solids);
        }
        self.feed.set_solids(&solids);
    }

    /// Where the herd and the flock are, for a capture's record.
    #[must_use]
    pub fn record(&self) -> serde_json::Value {
        let real = |n: Number| f32::from_bits(n.to_bits());
        let herd = self.wildlife.herd();
        let feet: Vec<[f32; 3]> = herd
            .animals()
            .iter()
            .map(|a| [real(a.foot.x), real(a.foot.y), real(a.foot.z)])
            .collect();
        serde_json::json!({
            "tick": herd.ticks(),
            "log_closed": herd.gate_closed(),
            "standing": herd.animals().iter().filter(|a| a.standing).count(),
            "herd": feet,
            "birds": self.wildlife.flock().birds().len(),
            "perched": self.wildlife.flock().birds().iter().filter(|b| b.perched).count(),
            "options": self.wildlife.turns().map(|t| t.deer_options().collect::<Vec<_>>()),
            "drank": self.wildlife.turns().map(|t| t.thirst().map(|n| n.turns).collect::<Vec<_>>()),
            "walker_active": self.wildlife.walker().map(super::ValleyWalker::active),
            "walker_alarmed": self.wildlife.walker().map(super::ValleyWalker::alarmed),
            "fleeing": herd.animals().iter().filter(|a| a.pace_scale > Number::ONE).count(),
            "digest": format!("{:016x}", self.wildlife.digest()),
        })
    }
}

/// A box with its middle at `center` and these half edges.
fn block(center: Vector3, half_edges: [Vector3; 3], colour: [f32; 4]) -> OverlaySolid {
    OverlaySolid::Box {
        center,
        half_edges,
        colour,
    }
}

/// A stand-in animal the size of a roe deer, about a metre nose to tail, so
/// it fits the walker's body of half a metre's radius: a body, a pale rump,
/// a neck and head, and four legs, turned to its facing.
fn animal_solids(foot: Vector3, facing: Vector3, out: &mut Vec<OverlaySolid>) {
    let forward = Vector3::new(facing.x, Number::ZERO, facing.z);
    let side = Vector3::new(-facing.z, Number::ZERO, facing.x);
    let up = Vector3::AXES[1];
    let at = |ahead: f32, high: f32, aside: f32| {
        foot + forward * num(ahead) + up * num(high) + side * num(aside)
    };
    let half = |a: f32, h: f32, s: f32| [forward * num(a), up * num(h), side * num(s)];
    out.push(block(at(0.0, 0.6, 0.0), half(0.34, 0.14, 0.12), COAT));
    out.push(block(at(-0.36, 0.62, 0.0), half(0.03, 0.1, 0.1), RUMP));
    out.push(block(at(0.33, 0.8, 0.0), half(0.07, 0.15, 0.05), COAT));
    out.push(block(at(0.41, 0.95, 0.0), half(0.09, 0.05, 0.05), COAT));
    for (ahead, aside) in [(0.27, 0.08), (0.27, -0.08), (-0.27, 0.08), (-0.27, -0.08)] {
        out.push(block(
            at(ahead, 0.24, aside),
            half(0.025, 0.24, 0.025),
            COAT,
        ));
    }
}

/// A stand-in bird: a body along its flight and wings across it, folded
/// along its body when it sits on a perch facing `sitting`.
fn bird_solids(
    position: Vector3,
    velocity: Vector3,
    sitting: Option<Vector3>,
    out: &mut Vec<OverlaySolid>,
) {
    let speed = velocity.length();
    let forward = if let Some(facing) = sitting {
        facing
    } else if speed > Number::ZERO {
        velocity / speed
    } else {
        Vector3::AXES[0]
    };
    let level = Vector3::new(forward.z, Number::ZERO, -forward.x);
    let side = if level.length() > Number::ZERO {
        level / level.length()
    } else {
        Vector3::AXES[2]
    };
    let up = side.cross(forward);
    let half = |a: f32, h: f32, s: f32| [forward * num(a), up * num(h), side * num(s)];
    if sitting.is_some() {
        // Sitting upright on the post's top, wings folded.
        out.push(block(
            position + up * num(0.12),
            half(0.14, 0.12, 0.09),
            BIRD,
        ));
        out.push(block(
            position + up * num(0.28) + forward * num(0.08),
            half(0.06, 0.05, 0.05),
            BIRD,
        ));
        return;
    }
    out.push(block(position, half(0.28, 0.07, 0.07), BIRD));
    out.push(block(
        position + forward * num(0.04),
        half(0.1, 0.02, 0.55),
        BIRD,
    ));
}

/// A stand-in human walker (red coat, pale head, ~1.75 m tall) clearly distinct from the deer.
fn walker_solids(foot: Vector3, facing: Vector3, out: &mut Vec<OverlaySolid>) {
    let forward = Vector3::new(facing.x, Number::ZERO, facing.z);
    let side = Vector3::new(-facing.z, Number::ZERO, facing.x);
    let up = Vector3::AXES[1];
    let at = |ahead: f32, high: f32, aside: f32| {
        foot + forward * num(ahead) + up * num(high) + side * num(aside)
    };
    let half = |a: f32, h: f32, s: f32| [forward * num(a), up * num(h), side * num(s)];
    out.push(block(
        at(0.0, 1.15, 0.0),
        half(0.18, 0.38, 0.24),
        WALKER_COAT,
    ));
    out.push(block(
        at(0.0, 1.68, 0.0),
        half(0.14, 0.14, 0.14),
        WALKER_HEAD,
    ));
    for aside in [-0.11, 0.11] {
        out.push(block(
            at(0.0, 0.42, aside),
            half(0.08, 0.42, 0.08),
            WALKER_COAT,
        ));
    }
}

/// Assemble the navigation selection over the valley, start the herd and
/// the flock, run them `from` ticks on, and return the overlay to add to
/// the scene.
///
/// # Errors
/// Refuses a valley without a solved river or a selection that cannot be assembled.
pub fn prepare(
    valley: &crate::ForestValley,
    from: u64,
) -> Result<(WildlifeDriver, NavOverlay), NavValleyError> {
    let depths = valley.river_depths().map_err(|e| e.to_string())?;
    let selection = NavValley::assemble(
        valley.ground_piece(),
        &valley.bank_boulders(),
        depths.as_ref(),
        &walker(),
    )?;
    let overlay = NavOverlay::new(OverlayStyle::default());
    let mut driver = WildlifeDriver::new(Arc::new(selection), overlay.feed());
    driver.advance(from);
    Ok((driver, overlay))
}

/// Assemble the wildlife selection with NPC WP5's valley walker, run `from` ticks on, and return
/// the overlay to add to the scene.
///
/// # Errors
/// Refuses a valley without a solved river or a selection that cannot be assembled.
pub fn prepare_walker(
    valley: &crate::ForestValley,
    from: u64,
) -> Result<(WildlifeDriver, NavOverlay), NavValleyError> {
    let depths = valley.river_depths().map_err(|e| e.to_string())?;
    let selection = NavValley::assemble(
        valley.ground_piece(),
        &valley.bank_boulders(),
        depths.as_ref(),
        &walker(),
    )?;
    let overlay = NavOverlay::new(OverlayStyle::default());
    let mut driver = WildlifeDriver::with_walker(Arc::new(selection), overlay.feed());
    driver.advance(from);
    Ok((driver, overlay))
}
