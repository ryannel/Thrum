//! Record CPU-side work as it is submitted. The GPU clock receipts use
//! the timing feed's own identity, independently of the queue of poses.
use crate::support::Fixture;
use serde_json::{Value, json};
use thrum_render::runtime::{FrameSample, SceneSource};

pub(super) fn submitted(
    f: &Fixture,
    weather: Option<&thrum_clouds::WeatherInput>,
    publication: Option<water_scene::clouds::Published>,
) -> Value {
    let clock = f.host.last_submitted_clock().expect("display time");
    let display = f
        .host
        .source()
        .frame(
            f.endpoint(clock.tick),
            clock.presentation_alpha,
            f.extent,
            None,
        )
        .expect("presented camera")
        .view;
    let water = f.report.lock().expect("water receipt");
    let wet = water.water_seconds.map(|time| {
        let mirrors = water
            .submitted_mirrors
            .unwrap_or_default()
            .map(|view| view.map(|v| (v.level, v.extent)));
        json!({"time":time,"flow_update":water.flow_bands_ran,"age":water.submitted_flow_age,
          "depth":water.river_depth.map(|d|format!("{d:?}")),
          "history":water.submitted_surface_history_valid,"topology":water.submitted_surface_indices, "indices":water.drawn_surface_indices,
          "wind":water.submitted_wind_bands,"ground":water.surface_reads_ground_band,
          "mirrors":mirrors,"kernel":water.kernel_path})
    });
    let air = weather.map(|w| {
        let sky = w.sky_products().expect("submitted cloud layer");
        let work: std::collections::BTreeMap<_, _> =
            w.cost_work().expect("work requested").into_iter().collect();
        let columns = w
            .weather_columns()
            .map(|t| [t.width(), t.height(), t.depth_or_array_layers()]);
        let published=publication.expect("weather clock");
        json!({"clock":published.clock,"coverage":published.coverage,"mist":published.mist,
           "history":sky.history_valid,
           "stride":sky.refresh_stride,"actual_stride":sky.trace_stride,
           "active":sky.active_extent,"submitted":sky.submitted_frames,
           "upload":sky.upload_bytes,"ground":w.ground_condensate_products().is_some(),"columns":columns,
           "work":work})
    });
    json!({"submission":clock.submission_order,"generation":f.caps.generation(),
        "tick":clock.tick,"observation_ns":clock.observation.as_nanos(),
        "alpha":clock.presentation_alpha,"eye":display.camera_position(),
        "projection":display.view_proj_columns(),"water":wet,"weather":air})
}

pub(super) fn delayed(sample: &FrameSample) -> Value {
    let gpu = sample.gpu_pass_ns.as_ref();
    let identity = gpu.and_then(thrum_render::timing::SceneGpuTimings::frame);
    let absent = gpu.map(|t| {
        t.not_run_passes()
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>()
    });
    json!({
        "generation":identity.map(|i|i.device_generation),
        "submission":identity.map(|i|i.submission_order),
        "host_submission":sample.submission_order,
        "tick":sample.tick,"alpha":sample.presentation_alpha,"observation_ns":sample.observation.as_nanos(),
        "render_extent":sample.render_extent,"history":sample.history_identity,"jitter":sample.jitter_phase,
        "lead_ns":sample.presentation_lead.as_nanos(),"queued_ticks":sample.queued_ticks,
        "cpu":{"prepare_ns":sample.upload_cpu.as_nanos(),"encode_submit_ns":sample.encode_cpu.as_nanos(),
            "ticks_ns":sample.tick_cpu.as_nanos(),"extract_ns":sample.extract_cpu.as_nanos(),
            "render_ns":sample.render_cpu.as_nanos(),"wall_ns":sample.wall.as_nanos()},
        "requested":sample.timing_requested,"fault":sample.timing_fault,
        "span_ns":gpu.and_then(thrum_render::timing::SceneGpuTimings::timed_pass_span_nanoseconds),
        "passes_ns":gpu.map(thrum_render::timing::SceneGpuTimings::values),
        "absent":absent,"present_ns":sample.gpu_present_ns,
    })
}

/// This copy deliberately waits for this frame. Its duration is never
/// compared against the timing arms, which each have two slots in flight.
pub(super) fn fragments(
    f: &Fixture,
    tap: &thrum_water::RiverWorkTap,
    output: &mut impl std::io::Write,
) -> Value {
    let buffer = tap.submitted().expect("submitted river counters");
    let data = thrum_test_support::readback::buffer(&f.device, &f.queue, &buffer, ..);
    let words = bytemuck::cast_slice::<u8, u32>(&data);
    let (bins, mask) = thrum_water::RiverWorkTap::reduce(words, f.extent).expect("counter size");
    output
        .write_all(bytemuck::cast_slice(mask))
        .expect("write coverage");
    json!({"bins":bins,"distinct":mask.iter().map(|w|w.count_ones()).sum::<u32>()})
}
