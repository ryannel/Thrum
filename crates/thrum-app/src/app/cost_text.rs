//! What a run's frames cost, in words: the profiler's window title and the report's cost line.

use thrum_render::runtime::FrameSample;

pub(super) fn profiler_title(
    title: &str,
    sample: &FrameSample,
    world_status: &str,
    gpu_status: &str,
) -> String {
    let gpu = sample.gpu_pass_ns.as_ref().map_or_else(
        || if sample.timing_requested { "GPU timestamps unavailable" } else { "GPU timing off" }.to_owned(),
        |passes| {
            let present = sample.gpu_present_ns.unwrap_or(0.0) / 1e6;
            format!(
                "GPU shadow near/far {:.3}/{:.3}, cluster {:.3}, forward {:.3}, history {:.3}, display {:.3}, atmosphere compute {:.3}, present {:.3} ms",
                passes.shadow_near() / 1e6,
                passes.shadow_far() / 1e6,
                passes.clusters() / 1e6,
                passes.forward() / 1e6,
                passes.history() / 1e6,
                passes.tone() / 1e6,
                passes.atmosphere() / 1e6,
                present,
            )
        },
    );
    // The renderer's culling mode and its read-back draw counts, which
    // Direct does not have.
    let culling = sample.camera_culling.map_or_else(
        || format!(" | {:?} culling", sample.culling_mode),
        |counts| {
            format!(
                " | {:?} culling drew {} (prepass {}) of {}",
                counts.mode, counts.drawn, counts.prepass, counts.active
            )
        },
    );
    format!(
        "{title} | {world_status}{gpu_status} | tick {} ({} updates, view age {}) | CPU tick {:.3}, extract {:.3}, upload {:.3}, encode {:.3} ms | {gpu}{culling}",
        sample.tick,
        sample.completed_ticks,
        sample.visual_age_ticks,
        sample.tick_cpu.as_secs_f64() * 1e3,
        sample.extract_cpu.as_secs_f64() * 1e3,
        sample.upload_cpu.as_secs_f64() * 1e3,
        sample.encode_cpu.as_secs_f64() * 1e3,
    )
}

/// What one committed update and one presented frame cost: the simulation CPU of the frames
/// that ran updates divided by their update count (so frames that only drew, and catch-up
/// frames, don't skew it), and each frame's drive wall, render-owner CPU and extraction CPU.
pub(super) fn frame_cost(presented: &[&FrameSample]) -> String {
    let updating: Vec<f64> = presented
        .iter()
        .filter(|sample| sample.completed_ticks > 0)
        .map(|sample| sample.tick_cpu.as_secs_f64() * 1e6 / f64::from(sample.completed_ticks))
        .collect();
    let per_update = percentile(&updating, |value| *value);
    let wall = percentile(presented, |sample| sample.wall.as_secs_f64() * 1e3);
    let render = percentile(presented, |sample| sample.render_cpu.as_secs_f64() * 1e3);
    let extract = percentile(presented, |sample| sample.extract_cpu.as_secs_f64() * 1e6);
    format!(
        "tick CPU per update p50/p95={:.3}/{:.3} us over {} updating frames; frame wall p50/p95={:.3}/{:.3} ms; render CPU p50/p95={:.3}/{:.3} ms; extract CPU p50/p95={:.3}/{:.3} us",
        per_update.0,
        per_update.1,
        updating.len(),
        wall.0,
        wall.1,
        render.0,
        render.1,
        extract.0,
        extract.1,
    )
}

/// The p50 and p95 of `items`, or NaN for both when there are none, so a report over a run
/// that recorded no sample of one kind prints `NaN` instead of indexing an empty vector.
pub(super) fn percentile<T>(items: &[T], value: impl Fn(&T) -> f64) -> (f64, f64) {
    let mut sorted: Vec<_> = items.iter().map(value).collect();
    sorted.sort_by(f64::total_cmp);
    if sorted.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    (sorted[sorted.len() / 2], sorted[sorted.len() * 95 / 100])
}

#[cfg(test)]
mod tests {
    use super::percentile;

    #[test]
    fn percentiles_of_no_samples_are_nan_not_a_panic() {
        let none: [f64; 0] = [];
        let (p50, p95) = percentile(&none, |value| *value);
        assert!(p50.is_nan() && p95.is_nan());
        assert_eq!(percentile(&[3.0, 1.0, 2.0], |value| *value), (2.0, 3.0));
    }
}
