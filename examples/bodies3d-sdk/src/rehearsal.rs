//! The scripted run, its rewinds with a corrected input, and what the run saw.

use std::num::NonZeroUsize;

use thrum::{TestGame, prelude::*};

use crate::rules::{Run, Walk};

/// The walk the player holds, a new value each second; a correction replaces it eight ticks
/// before each 120-tick boundary.
fn walk(tick: u32, corrected: bool) -> Num {
    const AXES: [f32; 6] = [1.0, 1.0, 0.5, -1.0, -1.0, 0.0];
    if corrected && tick % 120 == 113 {
        return num(-0.9);
    }
    num(AXES[((tick / 60) % 6) as usize])
}

/// What the run saw, every count more than nothing in a full run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Witnesses {
    /// Pairs that began to touch.
    pub contacts_begun: u32,
    /// Ticks a pair pressed above the report threshold.
    pub contacts_pressed: u32,
    /// Times something came through the doorway.
    pub entered: u32,
    /// Ticks the character stood where the first crates were.
    pub push_ticks: u32,
    /// Ticks the lift held its load off the ground.
    pub lift_ticks: u32,
    /// Ticks the ball was where it stood on the ferry.
    pub ride_ticks: u32,
    /// Times a stacked crate fell asleep.
    pub slept: u32,
    /// Times a stacked crate was woken.
    pub woken: u32,
}

/// One run.
pub struct Trace {
    /// Fold over the corrected timeline in tick order.
    pub fold: u64,
    /// Corrected digests every 120 ticks, and the first and last.
    pub checkpoints: Vec<(u32, u64)>,
    /// One corrected digest per tick.
    pub timeline: Vec<u64>,
    /// Behaviour witnessed by the run.
    pub witnesses: Witnesses,
    /// Rewinds performed.
    pub rewinds: u32,
    /// Rewinds whose re-stepped digests differ from the ones they replaced.
    pub changed_rewinds: u32,
}

/// The ticks of history a rewind steps back through.
const HISTORY: NonZeroUsize = NonZeroUsize::new(8).unwrap();

fn step(game: &mut TestGame, tick: u32, corrected: bool) -> Result<u64> {
    game.player(Player::FIRST)
        .steer(Walk::X, walk(tick, corrected));
    game.step()?;
    Ok(game.digest())
}

/// Run the yard. A straight run holds the corrected walk from its start and never rewinds;
/// otherwise every 120 ticks the last eight are rewound and stepped again with the corrected
/// walk, and their digests replace the ones they superseded.
///
/// # Errors
/// A tick was refused.
pub fn trace(loose: u32, ticks: u32, straight: bool) -> Result<Trace> {
    let mut game = crate::yard(loose)
        .test_setup()
        .history_ticks(HISTORY)
        .start()?;
    let mut timeline = Vec::new();
    let mut rewinds = 0;
    let mut changed_rewinds = 0;
    for tick in 1..=ticks {
        timeline.push(step(&mut game, tick, straight)?);
        if !straight && tick % 120 == 0 {
            game.rewind(8)?;
            let mut changed = false;
            for again in tick - 7..=tick {
                let digest = step(&mut game, again, true)?;
                let slot = &mut timeline[(again - 1) as usize];
                changed |= *slot != digest;
                *slot = digest;
            }
            rewinds += 1;
            changed_rewinds += u32::from(changed);
        }
    }
    let mut fold = 0xcbf2_9ce4_8422_2325_u64;
    for byte in timeline.iter().flat_map(|digest| digest.to_le_bytes()) {
        fold = (fold ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    let checkpoints = (1..=ticks)
        .filter(|&tick| tick == 1 || tick % 120 == 0 || tick == ticks)
        .map(|tick| (tick, timeline[(tick - 1) as usize]))
        .collect();
    let run: Run = game.resource()?;
    Ok(Trace {
        fold,
        checkpoints,
        timeline,
        witnesses: Witnesses {
            contacts_begun: run.begun,
            contacts_pressed: run.pressed,
            entered: run.entered,
            push_ticks: run.pushed,
            lift_ticks: run.carried,
            ride_ticks: run.rode,
            slept: run.slept,
            woken: run.woken,
        },
        rewinds,
        changed_rewinds,
    })
}

/// How many of a game's bodies the step moves, and how many of them sleep.
///
/// # Errors
/// The rule was refused.
pub fn awake_and_asleep(game: &mut TestGame) -> Result<(usize, usize)> {
    game.run(|bodies: Query<'_, &Body3d>| {
        let asleep = bodies.iter().filter(|body| body.asleep()).count();
        (bodies.iter().count() - asleep, asleep)
    })
}
