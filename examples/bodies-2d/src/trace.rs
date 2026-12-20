use crate::Simulation;
use thrum_core::{
    ActorId, Origin, PeerId,
    profile::{Digest, StateEncode},
    sim::InputFrame,
};

/// Compact corrected timeline and witnesses from one trace execution.
#[derive(Clone, Debug, Default)]
pub struct TraceResult {
    /// One endpoint digest per tick, replaced when replay supersedes it.
    pub timeline: Vec<u64>,
    /// Fold over the corrected timeline only.
    pub fold: u64,
    /// Digests every 120 ticks.
    pub checkpoints: Vec<(u64, u64)>,
    /// Rewinds performed.
    pub rewinds: u64,
    /// Rewinds whose replay changed a digest.
    pub changed_rewinds: u64,
    /// Bodies poured.
    pub poured: u64,
    /// Pairs that began to touch.
    pub begins: u64,
    /// Ticks a pair pressed above the report threshold.
    pub presses: u64,
    /// Pairs that stopped touching.
    pub ends: u64,
    /// Pairs the paddle began to touch.
    pub pushes: u64,
    /// Bodies struck by a rule.
    pub strikes: u64,
    /// Largest impulse one pair exchanged in a tick, in millionths.
    pub hardest: u64,
    /// Touching pairs at the end.
    pub touching: u64,
    /// Contacts begun with a capsule in the pair.
    pub capsule_contacts: u64,
    /// Contacts begun with a convex polygon in the pair.
    pub polygon_contacts: u64,
    /// Contacts begun above 100 units a second.
    pub fast_contacts: u64,
    /// Bodies that fell asleep.
    pub slept: u64,
    /// Dynamic bodies asleep at the end.
    pub asleep: u64,
}

/// The paddle's control steps through eight values a second; a correction replaces it
/// eight ticks before each 120-tick boundary.
pub fn frames(tick: u64, corrected: bool) -> InputFrame<()> {
    const AXES: [f32; 8] = [0.1, 0.5, -0.5, -0.0, 0.3, -0.7, 1.0, -1.0];
    let phase = (tick / 60) % 8;
    let mut axes = [AXES[phase as usize], 0.0, 0.0];
    if corrected && tick % 120 == 113 {
        axes[0] = -0.9;
    }
    InputFrame::new(
        Origin {
            peer: PeerId(0),
            connection_epoch: 1,
            sequence: tick,
        },
        ActorId(0),
        tick,
        axes,
    )
}

/// Step the recorded trace through the engine's runtime and sparse history. A straight
/// run has its corrected frames from the start and never rewinds.
///
/// # Panics
/// If the recorded trace cannot commit or the engine's history invariants fail.
pub fn run_trace(simulation: &mut Simulation, ticks: u64, straight: bool) -> TraceResult {
    let mut result = TraceResult::default();
    for tick in 1..=ticks {
        simulation
            .history
            .step(
                &mut simulation.runtime,
                &mut simulation.game,
                &mut simulation.candidate,
                &frames(tick, straight),
            )
            .expect("trace tick");
        result.timeline.push(simulation.digest());
        if !straight && tick % 120 == 0 {
            let start = tick - 8;
            simulation
                .history
                .rewind(&mut simulation.runtime, &mut simulation.game, 8)
                .expect("eight-tick rewind");
            let corrected = frames(start + 1, true);
            simulation
                .history
                .amend_future(
                    &simulation.runtime,
                    &simulation.game,
                    start + 1,
                    |_| Ok(corrected),
                    |record, correction| *record = correction,
                )
                .expect("correct input frame");
            let mut changed = false;
            while simulation
                .history
                .replay_next(
                    &mut simulation.runtime,
                    &mut simulation.game,
                    &mut simulation.candidate,
                )
                .expect("replay")
            {
                let position =
                    usize::try_from(simulation.runtime.tick() - 1).expect("timeline index");
                let digest = simulation.digest();
                changed |= result.timeline[position] != digest;
                result.timeline[position] = digest;
            }
            result.rewinds += 1;
            result.changed_rewinds += u64::from(changed);
        }
    }
    let resources = &simulation.game.resources;
    result.poured = u64::from(resources.poured);
    result.begins = resources.begins;
    result.presses = resources.presses;
    result.ends = resources.ends;
    result.pushes = resources.pushes;
    result.strikes = resources.strikes;
    result.hardest = resources.hardest;
    result.touching = resources.contacts.touching() as u64;
    result.capsule_contacts = resources.capsule_contacts;
    result.polygon_contacts = resources.polygon_contacts;
    result.fast_contacts = resources.fast_contacts;
    result.slept = resources.slept;
    result.asleep = simulation
        .bodies()
        .iter()
        .filter(|entry| entry.body.is_asleep())
        .count() as u64;
    let mut fold = Digest::default();
    for (index, &digest) in result.timeline.iter().enumerate() {
        digest.encode(&mut fold);
        let tick = index as u64 + 1;
        if tick.is_multiple_of(120) {
            result.checkpoints.push((tick, digest));
        }
    }
    result.fold = fold.finish();
    result
}
