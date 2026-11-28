use std::time::Instant;

use crowd_2d::{Simulation, frames};
use crowd_sdk::rehearsal::Rehearsal;
use serde_json::json;
use thrum_test_support::allocations;

const WARMUP: u32 = 32;
const END: u32 = 104;

pub(super) fn measure(
    count: u32,
    capacity: Option<u32>,
) -> Result<String, Box<dyn std::error::Error>> {
    let mut run = match capacity {
        Some(capacity) => Rehearsal::with_capacity(count, capacity)?,
        None => Rehearsal::new(count)?,
    };
    for tick in 1..=WARMUP {
        run.advance_regular(tick)?;
    }
    let before = run.witnesses()?;
    let mut times = Vec::with_capacity(72);
    let mut builds = Vec::with_capacity(72);
    let mut calls = Vec::with_capacity(72);
    for tick in (WARMUP + 1)..=END {
        let old = run.layer_builds();
        run.advance(tick, |game| {
            let start = Instant::now();
            let (committed, count) = allocations::count_process(|| game.step());
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            calls.push(count.count);
            committed
        })?;
        let new = run.layer_builds();
        builds.push(std::array::from_fn::<_, 4, _>(|i| new[i] - old[i]));
    }
    let after = run.witnesses()?;
    let expected = run.game.digest();
    let start = Instant::now();
    run.game.rewind(8)?;
    let rewind = start.elapsed().as_secs_f64() * 1000.0;
    let start = Instant::now();
    while run.game.replay_next()? {}
    let replay = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(run.game.digest(), expected);
    times.sort_unstable_by(f64::total_cmp);
    let movement: [i64; 4] =
        std::array::from_fn(|seat| after.movement[seat] - before.movement[seat]);
    Ok(json!({
        "bodies": count, "warmup_ticks": WARMUP, "samples": times.len(), "capacity": capacity.unwrap_or(count + 128),
        "default_capacity": crowd_sdk::rehearsal::DEFAULT_MAX_ENTITIES,
        "tick_median_ms": times[times.len() / 2],
        "rewind_eight_ms": rewind, "replay_eight_ms": replay,
        "allocation_calls_per_tick": calls, "allocation_scope": "process including rule workers",
        "movement_mm": movement, "hits": after.hits - before.hits,
        "deaths": after.deaths - before.deaths, "respawns": after.respawns - before.respawns,
        "layer_order": ["heroes", "enemies", "shots", "gems"], "layer_builds_per_tick": builds,
    }).to_string())
}

pub(super) fn reference(count: u32) -> Result<String, Box<dyn std::error::Error>> {
    let mut run = Simulation::new(count, 1);
    let mut times = Vec::with_capacity((END - WARMUP) as usize);
    let mut calls = Vec::with_capacity(times.capacity());
    let mut neighbours = 0;
    let mut hits_before = 0;
    for tick in 1..=END {
        let input = frames(u64::from(tick), true);
        if tick <= WARMUP {
            run.history
                .step(&mut run.runtime, &mut run.game, &mut run.candidate, &input)?;
            hits_before = run.game.resources.hits;
        } else {
            let start = Instant::now();
            let (committed, count) = allocations::count_process(|| {
                run.history
                    .step(&mut run.runtime, &mut run.game, &mut run.candidate, &input)
            });
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            calls.push(count.count);
            committed?;
            neighbours += run.candidate.neighbours;
        }
    }
    let expected = run.digest();
    let start = Instant::now();
    run.history.rewind(&mut run.runtime, &mut run.game, 8)?;
    let rewind = start.elapsed().as_secs_f64() * 1000.0;
    let start = Instant::now();
    while run
        .history
        .replay_next(&mut run.runtime, &mut run.game, &mut run.candidate)?
    {}
    let replay = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(run.digest(), expected);
    times.sort_unstable_by(f64::total_cmp);
    Ok(json!({
        "bodies": count, "warmup_ticks": WARMUP, "samples": times.len(),
        "tick_median_ms": times[times.len() / 2],
        "rewind_eight_ms": rewind, "replay_eight_ms": replay,
        "allocation_calls_per_tick": calls, "allocation_scope": "process including rule workers",
        "hits": run.game.resources.hits - hits_before, "neighbours": neighbours,
    })
    .to_string())
}
