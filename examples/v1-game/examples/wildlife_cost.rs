//! NPC WP3.4's cost run: the proving ground's wildlife crossing, timed pass
//! by pass for every tick, with the counts the herd's tick reports. Run in
//! release by `scripts/npc_conformance.py costs --work-package WP3`, which
//! adds the source revision and the machine's load. A record, not a claim
//! about speed.

#![expect(clippy::print_stdout, reason = "a command-line tool prints its record")]
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a run's few thousand ticks and their quantile positions fit a usize"
)]

use std::time::Instant;

use v1_game::navigation::ValleyCrop;
use v1_game::wildlife::{FlockPlan, HerdPlan, Phase, Wildlife};

/// Ticks the run times: the herd sets off, crosses, and has stood along the bank.
const TICKS: u64 = 3_900;

/// The passes the record times, in the tick's order.
const PASSES: [(Phase, &str); 6] = [
    (Phase::Paths, "paths"),
    (Phase::Neighbours, "neighbours"),
    (Phase::Steering, "steering"),
    (Phase::Avoidance, "avoidance"),
    (Phase::Walk, "walk"),
    (Phase::Flock, "flock"),
];

fn index(phase: Phase) -> Option<usize> {
    PASSES.iter().position(|(p, _)| *p == phase)
}

fn summary(mut values: Vec<f64>) -> serde_json::Value {
    values.sort_by(f64::total_cmp);
    let total: f64 = values.iter().sum();
    let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
    serde_json::json!({
        "total": total,
        "mean": total / values.len() as f64,
        "p50": at(0.5),
        "p95": at(0.95),
        "max": at(1.0),
    })
}

fn main() {
    let crop = ValleyCrop::read(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/navigation"
    )))
    .expect("valley crop");
    let valley = crop.selection().expect("navigation selection");
    let mut wildlife = Wildlife::new(&valley, HerdPlan::crossing(), FlockPlan::circling());
    let mut ms: Vec<Vec<f64>> = vec![Vec::with_capacity(TICKS as usize); PASSES.len()];
    let mut counts: [Vec<f64>; 4] = Default::default();
    let mut totals = [0_u64; 4];
    let mut tick_ms = Vec::with_capacity(TICKS as usize);
    for _ in 0..TICKS {
        let mut spent = [0.0_f64; PASSES.len()];
        let mut last: Option<(Phase, Instant)> = None;
        let started = Instant::now();
        wildlife.tick_marked(&valley, &mut |phase| {
            let now = Instant::now();
            if let Some((was, then)) = last
                && let Some(i) = index(was)
            {
                spent[i] += (now - then).as_secs_f64() * 1e3;
            }
            last = Some((phase, now));
        });
        tick_ms.push(started.elapsed().as_secs_f64() * 1e3);
        for (row, value) in ms.iter_mut().zip(spent) {
            row.push(value);
        }
        let herd = wildlife.herd().counts();
        let these = [
            herd.gather.neighbours,
            herd.edges_read,
            herd.paths_served,
            herd.next_questions,
        ];
        for ((series, total), value) in counts.iter_mut().zip(&mut totals).zip(these) {
            series.push(value as f64);
            *total += value;
        }
    }
    let herd = wildlife.herd();
    let rows: Vec<serde_json::Value> = PASSES
        .iter()
        .zip(ms)
        .map(|((_, name), values)| serde_json::json!({"pass": name, "ms": summary(values)}))
        .collect();
    let names = [
        "neighbours_read",
        "edges_read",
        "paths_asked",
        "next_corner_questions",
    ];
    let count_rows: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .zip(counts.into_iter().zip(totals))
        .map(|(name, (series, total))| {
            (
                (*name).to_owned(),
                serde_json::json!({"total": total, "per_tick": summary(series)}),
            )
        })
        .collect();
    let report = serde_json::json!({
        "ticks": TICKS,
        "herd": herd.animals().len(),
        "birds": wildlife.flock().birds().len(),
        "settled": herd.animals().iter().filter(|a| a.standing).count(),
        "log_fell": herd.counts().log_fell,
        "tick_ms": summary(tick_ms),
        "rows": rows,
        "counts": count_rows,
        "scope": "ms per crossing tick of each pass, over every tick of the run; paths is the log's rule, \
                  tiles on demand, the route pass and the next-corner questions; paths_asked counts the \
                  searches NAVIGATION's route pass served",
    });
    println!("{report}");
}
