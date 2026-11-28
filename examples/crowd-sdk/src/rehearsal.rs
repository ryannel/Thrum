//! The four input scripts and the retained trace's witnesses.

use std::num::NonZeroUsize;
use thrum::{TestGame, prelude::*};

use crate::rules::{self, Rotor, Run, Steer};

const DIRECTIONS: [(i32, i32); 4] = [(0, 1), (0, -1), (-1, 0), (1, 0)];
const LAYERS: [Layer; 4] = [rules::HEROES, rules::ENEMIES, rules::SHOTS, rules::GEMS];

/// The number of prefab names the crowd declares.
pub const PREFAB_NAMES: usize = 5;
/// The SDK's capacity for a game that omits an override.
pub const DEFAULT_MAX_ENTITIES: u32 = Game::DEFAULT_MAX_ENTITIES;

/// Movement, rule outcomes and index work witnessed in the run.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Witnesses {
    /// Net millimetres moved along each player's own input direction.
    pub movement: [i64; 4],
    /// Confirmed swept hits.
    pub hits: u32,
    /// Enemies retired after their hits.
    pub deaths: u32,
    /// Dropped gems collected.
    pub gems: u32,
    /// Gems collected on the tick when they were dropped.
    pub same_tick_gems: u32,
    /// Heroes replaced by the spawn rule.
    pub respawns: u32,
    /// Degrees turned by the rotor.
    pub rotation_degrees: u32,
    /// Linked prefab names before the game description was read.
    pub prefabs: usize,
    /// Attempts the scripted rule refused with the prior world retained.
    pub refusals: u32,
}

/// A trace row before it is serialized for a host.
pub struct Trace {
    /// Timeline fold in admitted tick order.
    pub fold: u64,
    /// Committed digests at selected ticks.
    pub checkpoints: Vec<(u32, u64)>,
    /// A committed digest per tick.
    pub timeline: Vec<u64>,
    /// Behaviour witnessed by the run.
    pub witnesses: Witnesses,
    /// Ticks rewound and checked against their original digests.
    pub rewinds: u32,
}

/// An arena stepped by the retained input script.
pub struct Rehearsal {
    /// The running SDK instance.
    pub game: TestGame,
    players: [Player; 4],
    rotor: Entity,
    witnesses: Witnesses,
}

impl Rehearsal {
    /// Build the declared arena and reserve one seat per input script.
    ///
    /// # Errors
    /// An arena description or player reservation was refused.
    pub fn new(bodies: u32) -> Result<Self> {
        Self::start(Prefab::registered_names(), crate::crowd(bodies))
    }

    /// Make the same scene with an explicit capacity for the cost calibration.
    ///
    /// # Errors
    /// The arena cannot fit or its description or players are refused.
    pub fn with_capacity(bodies: u32, capacity: u32) -> Result<Self> {
        Self::start(
            Prefab::registered_names(),
            crate::with_capacity(bodies, capacity),
        )
    }

    fn start(prefabs: usize, description: Game) -> Result<Self> {
        let mut game = description
            .test_setup()
            .history_ticks(NonZeroUsize::new(8).expect("costs and conformance rewind eight"))
            .start()?;
        let rotor = game.single::<With<Rotor>>()?;
        let players = [Player::FIRST, game.join()?, game.join()?, game.join()?];
        Ok(Self {
            game,
            players,
            rotor,
            witnesses: Witnesses {
                prefabs,
                ..Witnesses::default()
            },
        })
    }

    /// Read the grid-build counts in heroes, enemies, shots and gems order.
    pub fn layer_builds(&self) -> [u64; 4] {
        LAYERS.map(|layer| self.game.space_layer_builds(layer))
    }

    /// Advance a regular tick using this rehearsal's input script.
    ///
    /// # Errors
    /// An expected admission or refusal diverged.
    pub fn advance_regular(&mut self, tick: u32) -> Result {
        self.advance(tick, TestGame::step)
    }

    fn positions(&self) -> [Option<(Entity, Vec2)>; 4] {
        self.players.map(|player| {
            let entity = self.game.character(player).ok()?;
            Some((entity, self.game.get::<Transform2d>(entity).ok()?.position))
        })
    }

    /// Drive one tick, allowing a measure to wrap just the admitted SDK step.
    ///
    /// # Errors
    /// A rule or the refusal probe failed to produce the asserted result.
    pub fn advance(&mut self, tick: u32, step: impl FnOnce(&mut TestGame) -> Result) -> Result {
        for (player, direction) in self.players.into_iter().zip(DIRECTIONS) {
            self.game.player(player).steer(Steer::WALK, direction);
        }
        let before = self.positions();
        if [17, 61, 109].contains(&tick) {
            let digest = self.game.digest();
            let metrics = self.game.resource::<Run>()?;
            let angle = self.game.get::<Transform2d>(self.rotor)?;
            self.game.hold(Steer::REFUSE);
            let result = self.game.step();
            self.game.release(Steer::REFUSE);
            if result
                .as_ref()
                .err()
                .is_none_or(|error| !error.to_string().contains("crowd refusal probe"))
                || self.game.digest() != digest
                || self.positions() != before
                || self.game.get::<Transform2d>(self.rotor)? != angle
                || self.game.resource::<Run>()? != metrics
            {
                return Err(Error::invalid(
                    "crowd refusal",
                    format!("tick {tick} did not retain its prior components and resources"),
                ));
            }
            self.witnesses.refusals += 1;
        }
        step(&mut self.game)?;
        for (seat, (current, old)) in self.positions().into_iter().zip(before).enumerate() {
            if let (Some((current, at)), Some((old, from))) = (current, old)
                && current == old
            {
                let (x, y) = DIRECTIONS[seat];
                let delta = at - from;
                let along = delta.x * Num::from(x) + delta.y * Num::from(y);
                self.witnesses.movement[seat] +=
                    i64::from((along * Num::from(1000)).round().to_i32());
            }
        }
        Ok(())
    }

    /// Capture the cumulative in-world and fixture-side witnesses.
    ///
    /// # Errors
    /// The arena is missing its run resource.
    pub fn witnesses(&self) -> Result<Witnesses> {
        let run = self.game.resource::<Run>()?;
        Ok(Witnesses {
            hits: run.hits,
            deaths: run.deaths,
            gems: run.gems,
            same_tick_gems: run.same_tick_gems,
            respawns: run.respawns,
            rotation_degrees: run.rotation_degrees,
            ..self.witnesses
        })
    }
}

/// Run the scripted arena and optionally replay a slice from the end.
///
/// # Errors
/// The arena refused a regular tick or retained replay diverged.
pub fn trace(bodies: u32, ticks: u32, straight: bool) -> Result<Trace> {
    let mut rehearsal = Rehearsal::new(bodies)?;
    let mut timeline = Vec::new();
    let mut checkpoints = Vec::new();
    let mut fold = 0xcbf2_9ce4_8422_2325_u64;
    for tick in 1..=ticks {
        rehearsal.advance_regular(tick)?;
        let digest = rehearsal.game.digest();
        for byte in digest.to_le_bytes() {
            fold = (fold ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        timeline.push(digest);
        if tick == 1 || tick % 24 == 0 || tick == ticks {
            checkpoints.push((tick, digest));
        }
    }
    let witnesses = rehearsal.witnesses()?;
    let rewinds = if straight { 0 } else { ticks.min(8) };
    rehearsal.game.rewind(rewinds as usize)?;
    for &expected in &timeline[timeline.len() - rewinds as usize..] {
        if !rehearsal.game.replay_next()? || rehearsal.game.digest() != expected {
            return Err(Error::invalid(
                "crowd replay",
                "the retained digest changed",
            ));
        }
    }
    Ok(Trace {
        fold,
        checkpoints,
        timeline,
        witnesses,
        rewinds,
    })
}
