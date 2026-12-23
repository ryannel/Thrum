//! The scripted run, its rewinds with a corrected input, and what the run saw.

use std::num::NonZeroUsize;

use thrum::{TestGame, prelude::*};

use crate::rules::{Run, Walk};

/// The ticks of history a rewind steps back through.
const HISTORY: NonZeroUsize = NonZeroUsize::new(8).unwrap();

/// The way the player holds: a new one each second, and another in the eight ticks a rewind
/// steps again.
fn held(tick: u32, corrected: bool) -> Num {
    const WAYS: [f32; 6] = [1.0, 0.5, -1.0, 0.0, -0.5, 1.0];
    if corrected && tick % 120 == 113 {
        return num(-0.9);
    }
    num(WAYS[(tick / 60 % 6) as usize])
}

/// A run's digests and what it saw.
pub struct Trace {
    /// Fold over the corrected timeline in tick order.
    pub fold: u64,
    /// Corrected digests every 120 ticks, and the first and last.
    pub checkpoints: Vec<(u32, u64)>,
    /// One corrected digest per tick.
    pub timeline: Vec<u64>,
    /// Counts by name, each more than nothing in a full run.
    pub witnesses: [(&'static str, u32); 12],
    /// What must never happen, by name: a tick inside something solid or under the ground, a walk
    /// that stops on open ground, and a barrier climbed without a jump.
    pub faults: [(&'static str, u32); 3],
    /// Rewinds performed.
    pub rewinds: u32,
    /// Rewinds whose digests differ from the ones they replaced.
    pub changed_rewinds: u32,
}

/// Start the yard with eight ticks of history.
///
/// # Errors
/// The description was refused.
pub fn start(walkers: u32) -> Result<TestGame> {
    crate::course(walkers)
        .test_setup()
        .history_ticks(HISTORY)
        .start()
}

/// Step one tick with the way the player holds in it.
///
/// # Errors
/// The tick was refused.
pub fn step(game: &mut TestGame, tick: u32, corrected: bool) -> Result<u64> {
    game.player(Player::FIRST)
        .steer(Walk::X, held(tick, corrected));
    game.step()?;
    Ok(game.digest())
}

/// Run the yard. A straight run holds the corrected way from its start and never rewinds;
/// otherwise every 120 ticks the last eight are rewound and stepped again with it, and their
/// digests replace the ones they superseded.
///
/// # Errors
/// A tick was refused.
pub fn trace(walkers: u32, ticks: u32, straight: bool) -> Result<Trace> {
    let mut game = start(walkers)?;
    let mut timeline = Vec::new();
    let (mut rewinds, mut changed_rewinds) = (0, 0);
    for tick in 1..=ticks {
        timeline.push(step(&mut game, tick, straight)?);
        if !straight && tick % 120 == 0 {
            game.rewind(HISTORY.get())?;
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
        witnesses: [
            ("floors", run.floors),
            ("walls", run.walls),
            ("ceilings", run.ceilings),
            ("climbs", run.climbs),
            ("jumps", run.jumps),
            ("carried", run.carried),
            ("hills", run.hills),
            ("high", run.high),
            ("sheltered", run.sheltered),
            ("inside_room", run.inside_room),
            ("gate_moves", run.gate_moves),
            ("barred", run.barred),
        ],
        faults: [
            ("sunk", run.sunk),
            ("stuck", run.stuck),
            ("overstepped", run.overstepped),
        ],
        rewinds,
        changed_rewinds,
    })
}
