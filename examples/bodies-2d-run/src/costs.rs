//! Times a tick's step on the cost worlds. Times never decide success; they are baselines
//! and tripwires.
use bodies_2d::CostWorld;
use serde_json::json;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

fn percentile(values: &mut [f64], share: usize) -> f64 {
    values.sort_by(f64::total_cmp);
    values[(values.len() - 1) * share / 100]
}

/// Time `samples` ticks of `world` after `warmup`, with the bodies each tick solved.
fn time(world: &mut CostWorld, warmup: u32, samples: u32) -> serde_json::Value {
    for _ in 0..warmup {
        world.tick();
    }
    let mut times = Vec::new();
    let (mut solved, mut awake_low, mut awake_high, mut asleep) = (0, usize::MAX, 0, 0);
    for _ in 0..samples {
        let start = Instant::now();
        let stats = world.tick();
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        solved += stats.solved;
        awake_low = awake_low.min(stats.awake);
        awake_high = awake_high.max(stats.awake);
        asleep = asleep.max(stats.asleep);
    }
    let median = percentile(&mut times, 50);
    json!({ "warmup_ticks": warmup, "samples": samples, "tick_median_ms": median,
        "tick_p90_ms": percentile(&mut times, 90), "tick_max_ms": percentile(&mut times, 100),
        "contacts_solved_per_tick": solved as f64 / f64::from(samples),
        "awake_least": awake_low, "awake_most": awake_high, "asleep_most": asleep,
        "clock_tripwire": median > 1000.0 / 60.0 })
}

/// Time a tick of `count` awake circles in a box, or of the settled pile of 2,000.
///
/// # Panics
/// If the pile does not sleep within 5,000 ticks.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn bodies_costs(count: u32, settled: bool) -> String {
    let (mut world, warmup, kind) = if settled {
        let mut world = CostWorld::pile();
        world.settle(5_000).expect("the pile sleeps");
        (world, 0, "settled")
    } else {
        (CostWorld::awake(count), 30, "awake")
    };
    let mut row = time(&mut world, warmup, 120);
    row["kind"] = json!(kind);
    row["bodies"] = json!(world.dynamic());
    row.to_string()
}
