//! The scripted run, its rewinds with a corrected input, and the trace's witnesses.

use std::num::NonZeroUsize;
use thrum::{TestGame, prelude::*};

use crate::rules::{Run, Walk};

/// The walk the player holds, a new value each second, out to the crate and back over eight
/// seconds; a correction replaces it eight
/// ticks before each 120-tick boundary.
pub fn walk(tick: u32, corrected: bool) -> Num {
    const AXES: [f32; 8] = [1.0, 1.0, 0.5, -1.0, -1.0, -0.5, 0.0, 0.0];
    if corrected && tick % 120 == 113 {
        return num(-0.9);
    }
    num(AXES[((tick / 60) % 8) as usize])
}

/// What the run saw, every count more than nothing in a full run.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Witnesses {
    /// Pairs that began to touch.
    pub contacts_begun: u32,
    /// Ticks a pair pressed above the report threshold.
    pub contacts_pressed: u32,
    /// Rocks shattered by the rule.
    pub shattered: u32,
    /// Original rocks shattered per starting size (small, medium, large).
    pub shattered_by_tier: [u32; 3],
    /// Ticks the character pushed a crate.
    pub push_ticks: u32,
    /// Ticks the lift carried a crate.
    pub lift_ticks: u32,
    /// Times a crate of the pile fell asleep.
    pub slept: u32,
    /// Times a crate of the pile was woken.
    pub woken: u32,
    /// Rocks in the field at the end.
    pub rocks: u32,
    /// The largest impulse one pair exchanged in a tick, in thousandths.
    pub hardest: u32,
}

/// A trace row before it is serialized for a host.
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

fn step(game: &mut TestGame, tick: u32, corrected: bool) -> Result<u64> {
    game.player(Player::FIRST)
        .steer(Walk::X, walk(tick, corrected));
    game.step()?;
    Ok(game.digest())
}

/// The ticks of history a rewind steps back through.
const HISTORY: NonZeroUsize = NonZeroUsize::new(8).unwrap();

/// Start the field with eight ticks of history to rewind through.
///
/// # Errors
/// The description was refused.
pub fn start(rocks: u32) -> Result<TestGame> {
    crate::bodies(rocks)
        .test_setup()
        .history_ticks(HISTORY)
        .start()
}

/// Run the scripted field. A straight run holds the corrected walk from its start and never
/// rewinds; otherwise every 120 ticks the last eight are rewound and stepped again with the
/// corrected walk, and their digests replace the ones they superseded.
///
/// # Errors
/// A tick was refused.
pub fn trace(rocks: u32, ticks: u32, straight: bool) -> Result<Trace> {
    let mut game = start(rocks)?;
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
    for digest in &timeline {
        for byte in digest.to_le_bytes() {
            fold = (fold ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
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
            contacts_begun: run.contacts_begun,
            contacts_pressed: run.contacts_pressed,
            shattered: run.shattered,
            shattered_by_tier: run.shattered_by_tier,
            push_ticks: run.push_ticks,
            lift_ticks: run.lift_ticks,
            slept: run.slept,
            woken: run.woken,
            rocks: run.rocks,
            hardest: (run.hardest * 1000).round().to_i32().unsigned_abs(),
        },
        rewinds,
        changed_rewinds,
    })
}
