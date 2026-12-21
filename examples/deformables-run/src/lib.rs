//! Cross-target conformance and cost runner for `thrum-deformables`.

use std::fmt::Write;
use std::hint::black_box;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use serde_json::{Value, json};
use thrum_core::WorldEpoch;
use thrum_core::profile::Number as N;
use thrum_deformables::{
    ConstraintKind, DEFAULT_SUBSTEPS, DeformableGame, DeformableWorld, FixtureTick, ParticleId,
    StepConfig,
    fixtures::{
        BLOCK_CELLS, BLOCK_PRESS_TICKS, FIXTURE_TICKS, STRAND_PARTICLES, block_config,
        block_level_for_tick, block_thickness, build_block, build_block_sized, build_patch,
        build_patch_sized, build_strand, build_strand_sized, patch_config, strand_config,
        total_volume,
    },
};
use thrum_sim3d::{FixedLevel, FixedPrimitive, Vector3 as V};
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

/// Print the 15-row WP1.1 sub-step tick-end peak error table across `1, 2, 4, 8, 16` sub-steps.
///
/// # Panics
/// If any fixture fails to construct or step.
#[must_use]
pub fn run_wp1_table() -> String {
    let mut out = String::new();
    let rest_len = N::from_i32(31) / N::from_i32(4);
    for substeps in [1_u32, 2, 4, 8, 16] {
        let (mut w, level) = build_strand(false).expect("strand");
        let cfg = strand_config(substeps);
        let (mut ps, mut mbc, mut pp) = (N::ZERO, N::ONE, N::ZERO);
        for _ in 0..FIXTURE_TICKS {
            let m = w.step(cfg, Some(&level)).expect("step");
            ps = ps.max(m.max_stretch_error);
            mbc = mbc.min(m.min_bend_cos);
            pp = pp.max(m.max_penetration);
        }
        let mut end_len = N::ZERO;
        for i in 1..u64::try_from(STRAND_PARTICLES).expect("fits") {
            let a = w.particle(ParticleId(i)).expect("a").position;
            let b = w.particle(ParticleId(i + 1)).expect("b").position;
            end_len = end_len + (b - a).length();
        }
        let len_err = (end_len - rest_len).abs() / rest_len;
        writeln!(
            out,
            "strand substeps={substeps} peak_stretch={ps:?} min_bend_cos={mbc:?} peak_pen={pp:?} end_len_err={len_err:?}"
        )
        .expect("write");
    }

    let sphere_center = V::new(N::literal(1.7), N::literal(2.7), N::literal(-0.7));
    for substeps in [1_u32, 2, 4, 8, 16] {
        let (mut w, level) = build_patch(false).expect("patch");
        let mut planes = Vec::new();
        let big = V::new(N::from_i32(100), N::from_i32(100), N::from_i32(100));
        level.visit_primitives(-big, big, 1, |id, prim| {
            if id.piece == 0
                && let FixedPrimitive::Triangle([a, b, c]) = prim
            {
                let raw = (b - a).cross(c - a);
                let len = raw.length();
                if len > N::ZERO {
                    let mut nrm = raw / len;
                    if nrm.dot(a - sphere_center) < N::ZERO {
                        nrm = -nrm;
                    }
                    planes.push((nrm, nrm.dot(a)));
                }
            }
        });
        let cfg = patch_config(substeps);
        let (mut ps, mut mbc, mut pp, mut psp) = (N::ZERO, N::ONE, N::ZERO, N::ZERO);
        for _ in 0..FIXTURE_TICKS {
            let m = w.step(cfg, Some(&level)).expect("step");
            ps = ps.max(m.max_stretch_error);
            mbc = mbc.min(m.min_bend_cos);
            pp = pp.max(m.max_penetration);
            for p in w.particles() {
                let mut so = N::from_i32(-1_000_000);
                for &(nrm, off) in &planes {
                    so = so.max(nrm.dot(p.position) - off);
                }
                psp = psp.max((p.radius - so).max(N::ZERO));
            }
        }
        let mut end_ratio = N::ZERO;
        for c in w.constraints() {
            if let ConstraintKind::Distance {
                particles,
                rest_length,
                ..
            } = c.kind
            {
                let a = w.particle(particles[0]).expect("a").position;
                let b = w.particle(particles[1]).expect("b").position;
                end_ratio = end_ratio.max((b - a).length() / rest_length);
            }
        }
        writeln!(
            out,
            "patch substeps={substeps} peak_stretch={ps:?} min_bend_cos={mbc:?} peak_pen={pp:?} peak_sphere_pen={psp:?} end_max_ratio={end_ratio:?}"
        )
        .expect("write");
    }

    for substeps in [1_u32, 2, 4, 8, 16] {
        let mut w = build_block(false).expect("block");
        let cfg = block_config(substeps);
        let (mut ps, mut pv, mut pp, mut t120, mut cx120) =
            (N::ZERO, N::ZERO, N::ZERO, N::ZERO, N::ZERO);
        for tick in 1..=FIXTURE_TICKS {
            let level = block_level_for_tick(tick);
            let m = w.step(cfg, Some(&level)).expect("step");
            ps = ps.max(m.max_stretch_error);
            pv = pv.max(m.max_volume_error);
            pp = pp.max(m.max_penetration);
            if tick == BLOCK_PRESS_TICKS {
                t120 = block_thickness(&w, BLOCK_CELLS);
                cx120 = w.particle(ParticleId(5)).expect("corner").position.x;
            }
        }
        let t600 = block_thickness(&w, BLOCK_CELLS);
        let v600 = total_volume(&w);
        writeln!(
            out,
            "block substeps={substeps} peak_stretch={ps:?} peak_vol_err={pv:?} peak_pen={pp:?} thick120={t120:?} corner_x120={cx120:?} thick600={t600:?} vol600={v600:?}"
        )
        .expect("write");
    }
    out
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
