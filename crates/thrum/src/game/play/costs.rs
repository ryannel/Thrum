//! The cost record of a picture: the CPU to prepare it (the frame functions, the SDK's picture and
//! the renderer's preparation), each pass's GPU time by name, its sprite pass's and a lit scene's
//! light pass's GPU times and their counts, read from a completed frame. The Mac recorder
//! (`mac/costs.rs`) and the page's `window.thrum.costs` write the same row, so RENDER-2D's cost
//! account reads one shape from both targets.

use thrum_render::{runtime::FrameSample, timing::SceneGpuTimings};

/// One completed picture's identity, timings and sprite counts.
pub(super) fn row(frame: &FrameSample) -> serde_json::Value {
    let stats = frame.sprites;
    let timing = frame.gpu_pass_ns.as_ref();
    serde_json::json!({
        "tick": frame.tick,
        "submission": frame.submission_order,
        "new_tick": frame.completed_ticks > 0,
        "alpha": frame.presentation_alpha,
        "extent": frame.render_extent,
        "render_cpu_ns": frame.render_cpu.as_nanos(),
        "extract_cpu_ns": frame.extract_cpu.as_nanos(),
        "upload_cpu_ns": frame.upload_cpu.as_nanos(),
        "encode_cpu_ns": frame.encode_cpu.as_nanos(),
        "frame_cpu_ns": frame.wall.as_nanos(),
        "tick_cpu_ns": frame.tick_cpu.as_nanos(),
        "solids": frame.camera_culling.map(|counts| serde_json::json!({
            "held": counts.active, "drawn": counts.drawn,
            "casters": counts.casters, "sun_layers": counts.sun_layers,
        })),
        "sprite_gpu_ns": timing.and_then(|timing| timing.get("sprites")),
        "light_gpu_ns": timing.and_then(|timing| timing.get("sprite lights")),
        "frame_gpu_ns": timing.and_then(SceneGpuTimings::timed_pass_span_nanoseconds),
        "pass_ns": timing.map(|timing| {
            timing
                .passes()
                .iter()
                .map(|pass| (pass.name.to_string(), pass.nanoseconds.into()))
                .collect::<serde_json::Map<_, _>>()
        }),
        // Passes overlap on a tile GPU, so their times add up to more than the frame's. Where each
        // began and ended says what the frame waited for.
        "pass_from_to_ns": timing.map(|timing| {
            timing
                .passes()
                .iter()
                .zip(timing.pass_endpoints())
                .map(|(pass, at)| {
                    (pass.name.to_string(), serde_json::json!([at.begin, at.end]))
                })
                .collect::<serde_json::Map<_, _>>()
        }),
        "timing_submission": timing
            .and_then(SceneGpuTimings::frame)
            .map(|timed| timed.submission_order),
        "timing_requested": frame.timing_requested,
        "timing_fault": frame.timing_fault,
        "world_rows": stats.map(|s| s.world_rows),
        "frame_rows": stats.map(|s| s.frame_rows),
        "appearance_changes": stats.map(|s| s.appearance_changes),
        "dropped_appearance_changes": stats.map(|s| s.dropped_appearance_changes),
        "pending_sheet_rows": stats.map(|s| s.pending_sheet_rows),
        "missing_frame_rows": stats.map(|s| s.missing_frame_rows),
        "draws": stats.map(|s| s.draws),
        "lights": stats.map(|s| s.lights),
        "dropped_lights": stats.map(|s| s.dropped_lights),
        "lights_out_of_view": stats.map(|s| s.lights_out_of_view),
        "light_pixels": stats.map(|s| s.light_pixels),
        "light_draws": stats.map(|s| s.light_draws),
        "light_buffer": stats.map(|s| s.light_buffer),
        "shaded_pixels": stats.map(|s| s.shaded_pixels),
        "order_cpu_ns": stats.map(|s| s.order_cpu.as_nanos()),
        "world_upload_rows": stats.map(|s| s.world_upload_rows),
        "world_upload_bytes": stats.map(|s| s.world_upload_bytes),
        "upload_bytes": frame.uploaded_bytes,
        "dropped_presentation": frame.dropped_presentation,
    })
}
