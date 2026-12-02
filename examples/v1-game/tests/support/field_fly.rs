use std::time::Duration;

mod failure;

use thrum_render::runtime::{FrameConfig, FrameHost};
use thrum_render::{capabilities::DeviceCapabilities, synthetic::CullMode};
use thrum_test_support::progress::Pending;
use v1_game::{GameContent, GameScene, GameSetup, GameWorld};

const TICK_NS: u64 = 16_666_667;
/// Ticks 1 to 1,930 of the 3,600-tick loop: three snap turns and the first
/// quarter-loop cut (tick 1801). The next turn starts at tick 2101.
/// Unoptimised builds (`./dev check`) stop after the first snap turn, since
/// they drive both hosts about seven times slower.
const LAST_TICK: u64 = if cfg!(debug_assertions) { 460 } else { 1_930 };
/// Snap-turn starts and ends, and the cut, with their neighbours.
const EVENTS: [u64; 7] = [301, 421, 901, 1021, 1501, 1621, 1801];

fn sampled(tick: u64, full: bool) -> bool {
    full || tick % 30 == 1
        || EVENTS
            .iter()
            .any(|event| (event.saturating_sub(1)..=event + 1).contains(&tick))
}

fn capture(host: &mut FrameHost<GameWorld, GameScene>, tick: u64) -> Vec<u8> {
    let mode = host.camera_culling();
    let wait = Pending::new("field capture", format_args!("tick {tick}, {mode:?}"));
    let mut capture = host.begin_capture().expect("submit field capture");
    assert_eq!(capture.tick(), tick, "capture the scheduled endpoint");
    wait.wait(|_| host.try_finish_capture(&mut capture))
        .expect("field capture pixels")
}

fn write_ppm(path: &std::path::Path, rgba: &[u8], extent: [u32; 2]) {
    let mut ppm = format!("P6\n{} {}\n255\n", extent[0], extent[1]).into_bytes();
    for pixel in rgba.as_chunks::<4>().0 {
        ppm.extend_from_slice(&pixel[..3]);
    }
    std::fs::write(path, ppm).expect("write field frame");
}

pub(super) fn fly(test: &str, field_meshes: bool, with_occlusion: bool) {
    let Some(gpu) = thrum_test_support::gpu(test, None) else {
        return;
    };
    let tick = std::cell::Cell::new(0);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        fly_inner(&gpu, field_meshes, with_occlusion, &tick);
    }));
    if let Err(payload) = result {
        failure::panic_record(field_meshes, with_occlusion, tick.get(), &*payload);
        std::panic::resume_unwind(payload);
    }
}

#[expect(
    clippy::print_stderr,
    reason = "the flythrough reports its culling counts"
)]
fn fly_inner(
    gpu: &thrum_test_support::Gpu,
    field_meshes: bool,
    with_occlusion: bool,
    progress: &std::cell::Cell<u64>,
) {
    let full = std::env::var_os("THRUM_FIELD_FULL_PATH").is_some();
    let sequence = std::env::var_os("THRUM_FIELD_SEQUENCE").map(std::path::PathBuf::from);
    let adapter = gpu.adapter.get_info();
    eprintln!("field adapter: {} ({:?})", adapter.name, adapter.backend);
    let culled: &[(CullMode, &str)] = if field_meshes {
        &[
            (CullMode::Frustum, "meshes-frustum"),
            (CullMode::Occlusion, "meshes-occlusion"),
        ]
    } else {
        &[
            (CullMode::Frustum, "frustum"),
            (CullMode::Occlusion, "occlusion"),
        ]
    };
    let culled: Vec<_> = culled
        .iter()
        .copied()
        .filter(|(mode, _)| with_occlusion || *mode != CullMode::Occlusion)
        .collect();
    if let Some(directory) = &sequence {
        for (_, mode) in &culled {
            std::fs::create_dir_all(directory.join(mode)).expect("sequence directory");
        }
    }
    pollster::block_on(async {
        let (device, queue) = gpu.portable(None);
        let capabilities = DeviceCapabilities::capture(
            &gpu.adapter,
            &device,
            thrum_render::capabilities::FIRST_DEVICE_GENERATION,
        );
        let mut hosts = Vec::new();
        let modes = std::iter::once(CullMode::Direct).chain(culled.iter().map(|(mode, _)| *mode));
        for camera_culling in modes {
            hosts.push(
                GameSetup {
                    sprite_scale: None,
                    sprite_rows: None,
                    cooked_mesh_rows: v1_game::MeshRowSource::Code,
                    clouds: v1_game::CloudSelection::Off,
                    cloud_weather: v1_game::clouds::initial_state().parameters(),
                    reconstruction: thrum_render::synthetic::Reconstruction::Off,
                    display_overlay: thrum_render::synthetic::DisplayOverlay::Off,
                    diagnostic_clouds: false,
                    content: GameContent::Field,
                    exit_entities: v1_game::ExitEntities::Draw,
                    camera_culling,
                    valley_stars: false,
                    route_overlay: v1_game::RouteOverlay::Off,
                    field_meshes,
                    ..GameSetup::default()
                }
                .prepare(
                    &device,
                    &queue,
                    &capabilities,
                    FrameConfig::offscreen([640, 360]),
                )
                .await
                .expect("prepared field"),
            );
            // The renderer itself, not the setup, must run the asked mode.
            assert_eq!(
                hosts
                    .last()
                    .map(FrameHost::<GameWorld, GameScene>::camera_culling),
                Some(camera_culling)
            );
        }
        // The Frustum host's read-back draw counts: the fewest drawn and the
        // active slots then, so the comparison cannot pass unculled.
        let mut fewest: Option<(u32, u32)> = None;
        // Counts never hold a frame, so one may retire before its count.
        let mut uncounted = 0;
        // Ticks where both culled hosts were counted, and of those, where
        // Occlusion drew at most half of Frustum's list.
        let (mut paired, mut halved) = (0_u32, 0_u32);
        let extent = [640, 360];
        let mut compared = 0;
        let mut observed = vec![failure::FrameObservation::default(); hosts.len()];
        for tick in 1..=LAST_TICK {
            progress.set(tick);
            let now = Duration::from_nanos(tick * TICK_NS + 1);
            let (mut frustum_drawn, mut occlusion_drawn) = (None, None);
            for (index, host) in hosts.iter_mut().enumerate() {
                let mode = host.camera_culling();
                let retirement = Pending::new(
                    "field frame retirement",
                    format_args!("tick {tick}, {mode:?}"),
                );
                let report = host.drive(now, None).expect("field tick");
                assert_eq!(report.tick, tick, "one tick per callback");
                assert!(report.submitted, "every tick submits, so history matches");
                // Retire this host's only outstanding frame before any further drive.
                let sample = retirement
                    .wait(|_| host.poll_completed())
                    .expect("field frame retirement");
                assert_eq!(sample.tick, tick, "retired the submitted field tick");
                assert_eq!(sample.observation, now, "retired this callback's frame");
                observed[index] = failure::FrameObservation::from(&sample);
                match (mode, sample.camera_culling) {
                    (CullMode::Direct, None) => {}
                    (CullMode::Frustum, Some(counts)) => {
                        assert_eq!(counts.mode, CullMode::Frustum);
                        assert!(counts.drawn <= counts.active, "tick {tick}: {counts:?}");
                        if fewest.is_none_or(|(drawn, _)| counts.drawn < drawn) {
                            fewest = Some((counts.drawn, counts.active));
                        }
                        frustum_drawn = Some(counts.drawn);
                    }
                    (CullMode::Occlusion, Some(counts)) => {
                        assert_eq!(counts.mode, CullMode::Occlusion);
                        assert!(counts.drawn <= counts.active, "tick {tick}: {counts:?}");
                        occlusion_drawn = Some(counts.drawn);
                    }
                    (CullMode::Frustum | CullMode::Occlusion, None) => uncounted += 1,
                    (mode, counts) => panic!("tick {tick}: {mode:?} reported {counts:?}"),
                }
            }
            // The final list is the frustum list minus slots behind real
            // depth, so it can never exceed it.
            if let (Some(frustum), Some(occlusion)) = (frustum_drawn, occlusion_drawn) {
                assert!(
                    occlusion <= frustum,
                    "tick {tick}: Occlusion drew {occlusion} > Frustum {frustum}"
                );
                paired += 1;
                halved += u32::from(occlusion * 2 <= frustum);
            }
            if !sampled(tick, full) {
                continue;
            }
            let direct = capture(&mut hosts[0], tick);
            assert_eq!(direct.len(), (extent[0] * extent[1] * 4) as usize);
            let near_event = EVENTS.iter().any(|event| tick.abs_diff(*event) <= 40);
            for index in 1..hosts.len() {
                let mode = culled[index - 1].1;
                let culled = capture(&mut hosts[index], tick);
                if direct != culled {
                    let differing = direct
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(culled.as_chunks::<4>().0)
                        .filter(|(a, b)| a != b)
                        .count();
                    failure::pixels(mode, tick, &direct, &culled, extent)
                        .expect("retain exact oracle failure pixels");
                    let direct_repeat = capture(&mut hosts[0], tick);
                    let culled_repeat = capture(&mut hosts[index], tick);
                    failure::pixels(
                        &format!("{mode}-repeat"),
                        tick,
                        &direct_repeat,
                        &culled_repeat,
                        extent,
                    )
                    .expect("retain repeat oracle pixels");
                    failure::context(
                        mode,
                        tick,
                        &observed,
                        direct == direct_repeat,
                        culled == culled_repeat,
                    )
                    .expect("retain oracle frame context");
                    panic!("{mode} differs from Direct at tick {tick}: {differing} pixels");
                }
                if let Some(directory) = sequence.as_ref().filter(|_| near_event) {
                    let path = directory.join(mode).join(format!("{tick:05}.ppm"));
                    write_ppm(&path, &culled, extent);
                }
            }
            compared += 1;
        }
        let expected = if cfg!(debug_assertions) { 20 } else { 75 };
        assert!(compared >= expected, "{compared} frames compared");
        let (drawn, active) = fewest.expect("Frustum counts");
        eprintln!(
            "{LAST_TICK} ticks retired in each mode; {compared} frames compared; \
             Frustum drew {drawn} of {active} at its fewest; \
             {uncounted} culled frames retired before their count; Occlusion drew at most half \
             of Frustum on {halved} of {paired} paired ticks"
        );
        // It hides work: equality cannot pass unculled.
        assert!(
            !with_occlusion
                || (paired > 0
                    && if field_meshes {
                        halved > 0
                    } else {
                        halved * 10 >= paired * 9
                    }),
            "Occlusion halved Frustum's list on only {halved} of {paired} ticks"
        );
        assert!(
            drawn > 0 && drawn * 2 < active,
            "Frustum drew {drawn} of {active} at its fewest"
        );
    });
}
