//! NPC WP3's wildlife selection: a herd that crosses the valley from the
//! ridge to the riverbank on NAVIGATION's routes, and a flock that circles
//! above the stand of posts, which stands in for trees.
//!
//! It is built on the navigation selection and changes none of its pieces:
//! the herd reads that selection's level, with the fallen log open or
//! closed, builds its own navigation mesh over it for the walker's nav
//! agent, and asks NAVIGATION for every path. Each member holds a route and
//! walks to the corner that route gives; the selection follows no path in
//! code of its own. `thrum-npc`'s neighbour pass, steering terms and
//! avoidance turn that corner into an intent, avoidance reads NAVIGATION's
//! boundary edges as its edge source, and SIM-3D's kinematic move carries
//! each body. What [`crate::ForestValley::collision`] returns never changes.
//!
//! With NPC WP4's turns, once the herd stands on the bank its members take
//! turns at three drinking spots at the water's edge, and the flock at
//! perches on the stand's western posts (see [`Turns`]).

mod drive;
mod flock;
mod herd;
mod turns;
mod walker;

pub use drive::{WildlifeDriver, prepare, prepare_walker};
pub use flock::{Bird, Flock, FlockCounts, FlockPlan};
pub use herd::{Animal, Errand, Herd, HerdCounts, HerdPlan, NavEdges, Phase};
pub use turns::{Need, TurnCounts, Turns};
pub use walker::{ValleyWalker, WALKER_START_TICK, WalkerCounts};

use thrum_core::profile::{Digest, Number, StateEncode};
use thrum_sim3d::{FixedLevel, Vector3};

use crate::navigation::NavValley;

/// The selection's tick: the proving ground's world lane runs at 60 a second.
pub fn dt() -> Number {
    Number::ONE / Number::from_i32(60)
}

fn n(value: i32) -> Number {
    Number::from_i32(value)
}

fn num(value: f32) -> Number {
    Number::literal(value)
}

fn flat(value: Vector3) -> Vector3 {
    Vector3::new(value.x, Number::ZERO, value.z)
}

/// Distance between two points across the ground.
pub fn across(a: Vector3, b: Vector3) -> Number {
    flat(b - a).length()
}

/// Highest ground under a point of a fixed level, if the point is inside
/// the level's query domain and over ground.
fn ground(level: &FixedLevel, x: Number, z: Number) -> Option<Number> {
    level.ground_height(x, z, 1).ok().flatten()
}

/// The herd and the flock of the proving ground's valley, stepped together.
pub struct Wildlife {
    herd: Herd,
    flock: Flock,
    turns: Option<Turns>,
    walker: Option<ValleyWalker>,
}

impl Wildlife {
    /// A herd on the ridge bound for the riverbank and a flock circling the
    /// stand, over the navigation selection.
    #[must_use]
    pub fn new(valley: &NavValley, herd: HerdPlan, flock: FlockPlan) -> Self {
        Self {
            herd: Herd::new(valley, herd),
            flock: Flock::new(valley, flock),
            turns: None,
            walker: None,
        }
    }

    /// The herd and the flock, taking turns at the herd's drinking spots
    /// and at perches on the stand's posts once on the bank (NPC WP4).
    ///
    /// # Panics
    /// If the herd's plan has no drinking spots.
    #[must_use]
    pub fn with_turns(valley: &NavValley, herd: HerdPlan, flock: FlockPlan) -> Self {
        let mut wildlife = Self::new(valley, herd, flock);
        wildlife.turns = Some(Turns::new(&wildlife.herd, &wildlife.flock, valley.posts()));
        wildlife
    }

    /// The herd and the flock with turns plus NPC WP5's valley walker, senses and fleeing rules.
    ///
    /// # Panics
    /// If the herd's plan has no drinking spots.
    #[must_use]
    pub fn with_walker(valley: &NavValley, herd: HerdPlan, flock: FlockPlan) -> Self {
        let mut wildlife = Self::with_turns(valley, herd, flock);
        wildlife.walker = Some(ValleyWalker::new(valley, &wildlife.herd));
        wildlife
    }

    /// One tick of the herd, then of the flock.
    pub fn tick(&mut self, valley: &NavValley) {
        self.tick_marked(valley, &mut |_| {});
    }

    /// One tick, calling `mark` as each pass begins and when the tick is
    /// over, for a cost record's clock.
    pub fn tick_marked(&mut self, valley: &NavValley, mark: &mut dyn FnMut(Phase)) {
        if let Some(walker) = self.walker.as_mut() {
            walker.tick(valley, &mut self.herd);
        }
        self.herd.tick(valley, mark);
        mark(Phase::Flock);
        self.flock.tick(valley.fixed(self.herd.gate_closed()));
        let alarmed = self.walker.as_ref().is_some_and(ValleyWalker::alarmed);
        if !alarmed && let Some(turns) = self.turns.as_mut() {
            turns.tick(&mut self.herd, &mut self.flock);
        }
        mark(Phase::Done);
    }

    /// The herd.
    #[must_use]
    pub fn herd(&self) -> &Herd {
        &self.herd
    }

    /// The flock.
    #[must_use]
    pub fn flock(&self) -> &Flock {
        &self.flock
    }

    /// The turns at the drinking spots and perches, if the selection has them.
    #[must_use]
    pub fn turns(&self) -> Option<&Turns> {
        self.turns.as_ref()
    }

    /// The valley walker, if the selection has it (NPC WP5).
    #[must_use]
    pub fn walker(&self) -> Option<&ValleyWalker> {
        self.walker.as_ref()
    }

    /// The herd, to run it alone.
    pub fn herd_mut(&mut self) -> &mut Herd {
        &mut self.herd
    }

    /// The digest of the selection's world state: every body, every route,
    /// the navigation mesh's state and whether the log has fallen.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut digest = Digest::default();
        self.herd.encode(&mut digest);
        self.flock.encode(&mut digest);
        if let Some(turns) = &self.turns {
            turns.encode(&mut digest);
        }
        if let Some(walker) = &self.walker {
            walker.encode(&mut digest);
        }
        digest.finish()
    }
}
