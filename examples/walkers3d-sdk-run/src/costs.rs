//! What entering a scene, its ground after a reload of the code, and a tick of everybody who walks
//! cost. The times are for people to read. They decide nothing.

use std::cell::Cell;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use serde_json::{Value, json};
use thrum::prelude::*;

thread_local! {
    static STARTED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// How long the walkers' step took in the last tick, in milliseconds.
    static TOOK: Cell<f64> = const { Cell::new(0.0) };
}

fn before() {
    STARTED.set(Some(Instant::now()));
}

fn after() {
    let took = STARTED.take().map_or(0.0, since);
    TOOK.set(took);
}

fn since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// The least of some times, their median and nine tenths of the way up.
fn spread(mut times: Vec<f64>) -> Value {
    times.sort_by(f64::total_cmp);
    let at = |tenths: usize| (times[(times.len() - 1) * tenths / 10] * 1000.0).round() / 1000.0;
    json!({ "least": at(0), "median": at(5), "most": at(10), "nine_tenths": at(9) })
}

/// Ticks by which the ground of the town is made and its ways are known.
const SETTLED: u32 = 1_200;

/// Time a scene with so many people: entering it, entering it once its ground is known, the first
/// `ticks` ticks, in which the rest of a big level's ground is made and the first ways are found, as
/// many once that is done, and taking its world over in newly built code.
///
/// # Panics
/// The game was refused.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn costs(people: u32, ticks: u32) -> String {
    let game = || walkers3d_sdk::timed(people, before, after);
    let enter = || {
        let start = Instant::now();
        let mut game = game().test().expect("the scene");
        game.step().expect("the first tick");
        (since(start), game)
    };
    Walkers3d::__forget_ground();
    let (entry, mut running) = enter();
    let (again, _) = enter();
    let run = |running: &mut thrum::TestGame, ticks: u32| {
        let (mut steps, mut whole) = (Vec::new(), Vec::new());
        for _ in 0..ticks {
            let start = Instant::now();
            running.step().expect("a tick");
            whole.push(since(start));
            steps.push(TOOK.get());
        }
        (spread(steps), spread(whole))
    };
    let (first, _) = run(&mut running, ticks);
    running
        .step_ticks(SETTLED.saturating_sub(ticks).into())
        .expect("the ticks between");
    let (steps, whole) = run(&mut running, ticks);
    // New code starts with nothing made but what it is handed.
    let handoff = running.__take_reload_handoff().expect("a handoff");
    Walkers3d::__forget_ground();
    let start = Instant::now();
    let (mut after_reload, kept, ..) = game().__start_for_reload(&handoff).expect("a reload");
    after_reload.step().expect("a tick");
    let reload = since(start);
    json!({
        "people": people, "kept": kept,
        "entry_ms": entry, "entry_again_ms": again, "reload_ms": reload,
        "first_steps_ms": first, "step_ms": steps, "tick_ms": whole,
    })
    .to_string()
}
