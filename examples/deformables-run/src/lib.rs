//! Cross-target conformance and cost runner for `thrum-deformables`.

use std::fmt::Write;
use std::hint::black_box;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use serde_json::{Value, json};
use thrum_core::WorldEpoch;
use thrum_deformables::{
    DEFAULT_SUBSTEPS, DeformableGame, DeformableWorld, FixtureTick, StepConfig,
    fixtures::{
        FIXTURE_TICKS, block_config, block_level_for_tick, build_block, build_block_sized,
        build_patch, build_patch_sized, build_strand, build_strand_sized, patch_config,
        strand_config,
    },
};
use thrum_sim3d::FixedLevel;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

fn step_fixture(
    name: &str,
    world: DeformableWorld,
    config: StepConfig,
    static_level: Option<FixedLevel>,
    stage_builder: Option<fn(u32) -> FixedLevel>,
    output: &mut String,
) {
    let (mut runtime, mut game, mut candidate) =
        DeformableGame::new_runtime(WorldEpoch(1), world, config, static_level, stage_builder)
            .expect("fixture runtime");
    runtime.publish_initial(&mut game, &mut candidate);

    for tick in 1..=FIXTURE_TICKS {
        game.current_tick = FixtureTick {
            dt: config.dt,
            level_stage: tick,
        };
        game.sync_level(tick);
        runtime
            .step(&mut game, &mut candidate)
            .expect("fixture step");
        let digest = runtime
            .world_digest(&game.world, |_, _| {})
            .expect("fixture digest");
        writeln!(output, "{name} {tick} {digest:016x}").expect("writing to String");
    }
}

/// Step all three WP1 authoritative fixtures for 600 ticks and return one digest line per tick.
///
/// # Panics
/// If any fixture fails to construct or step.
#[must_use]
pub fn run_wp1_fixtures() -> String {
    let mut output = String::with_capacity(64 * 1024);

    let (strand_world, strand_level) = build_strand(false).expect("strand fixture");
    step_fixture(
        "strand",
        strand_world,
        strand_config(DEFAULT_SUBSTEPS),
        Some(strand_level),
        None,
        &mut output,
    );

    let (patch_world, patch_level) = build_patch(false).expect("patch fixture");
    step_fixture(
        "patch",
        patch_world,
        patch_config(DEFAULT_SUBSTEPS),
        Some(patch_level),
        None,
        &mut output,
    );

    let block_world = build_block(false).expect("block fixture");
    step_fixture(
        "block",
        block_world,
        block_config(DEFAULT_SUBSTEPS),
        None,
        Some(block_level_for_tick),
        &mut output,
    );

    output
}

fn measure_one(
    fixture: &str,
    target_particles: usize,
    mut world: DeformableWorld,
    config: StepConfig,
    warmup_ticks: u32,
    level_for_tick: impl Fn(u32) -> FixedLevel,
) -> Value {
    let particles = world.particles().len();
    let constraints = world.constraints().len();

    // Warm up into active motion / contact so scratch buffers are sized and contacts are exercised.
    for tick in 1..=warmup_ticks {
        let level = level_for_tick(tick);
        let _ = black_box(world.step(config, Some(&level)).expect("warmup step"));
    }

    // Time one representative tick at default sub-steps.
    let timed_level = level_for_tick(warmup_ticks + 1);
    let start = Instant::now();
    let metrics = black_box(world.step(config, Some(&timed_level)).expect("timed step"));
    let tick_ms = start.elapsed().as_secs_f64() * 1000.0;

    json!({
        "fixture": fixture,
        "target_particles": target_particles,
        "particles": particles,
        "constraints": constraints,
        "substeps": config.substeps,
        "particles_visited": metrics.particles_visited,
        "constraints_visited": metrics.constraints_visited,
        "contacts_visited": metrics.contacts_visited,
        "tick_ms": tick_ms,
    })
}

/// Measure tick cost at ~1,000 and ~10,000 particles for all three fixture kinds at `DEFAULT_SUBSTEPS`.
///
/// # Panics
/// If any fixture fails to construct or step.
#[must_use]
pub fn run_wp1_costs() -> String {
    let mut rows = Vec::with_capacity(6);

    for target in [1_000_usize, 10_000] {
        let (world, level) = build_strand_sized(target, false).expect("sized strand");
        rows.push(measure_one(
            "strand",
            target,
            world,
            strand_config(DEFAULT_SUBSTEPS),
            1,
            |_| FixedLevel::assemble(level.pieces()),
        ));
    }

    for (target, side) in [(1_000_usize, 32_usize), (10_000, 100)] {
        let (world, level) = build_patch_sized(side, false).expect("sized patch");
        rows.push(measure_one(
            "patch",
            target,
            world,
            patch_config(DEFAULT_SUBSTEPS),
            40,
            |_| FixedLevel::assemble(level.pieces()),
        ));
    }

    for (target, cells) in [(1_000_usize, 9_usize), (10_000, 21)] {
        let world = build_block_sized(cells, false).expect("sized block");
        rows.push(measure_one(
            "block",
            target,
            world,
            block_config(DEFAULT_SUBSTEPS),
            1,
            block_level_for_tick,
        ));
    }

    json!(rows).to_string()
}

/// Execute the WP1 conformance run in Chrome and return a JSON-encoded string.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn run() -> String {
    serde_json::to_string(&run_wp1_fixtures()).expect("string encodes to JSON")
}

/// Execute the WP1 cost baseline in Chrome and return a JSON array string.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn costs() -> String {
    run_wp1_costs()
}
