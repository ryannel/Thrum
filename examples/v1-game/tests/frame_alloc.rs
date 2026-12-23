//! Metal allocation measurements for the active serial and threaded frame paths.
#![cfg(not(target_arch = "wasm32"))]

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use thrum_render::present::SurfaceProfile;
use thrum_render::runtime::SurfaceOutput;
use thrum_test_support::allocations;
use v1_game::{GameHost, GameSetup};

// Two seconds of warm frames at 60 Hz, as its sibling reports 100 render callbacks. It was 600,
// and each frame waits for the device, so beside other GPU tests the run took over ten seconds;
// the per-frame assertion and the reported medians and maxima are the same over 120.
const MEASURED_FRAMES: usize = 120;
static METAL_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn late_surface_submit_reports_main_thread_allocation_cost() {
    let _metal_guard = METAL_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    pollster::block_on(async {
        let Some(test_gpu) = thrum_test_support::gpu(
            "late_surface_submit_reports_main_thread_allocation_cost",
            None,
        ) else {
            return;
        };
        let (device, queue) = test_gpu.portable(None);
        let extent = [640, 360];
        let mut host = GameSetup::default()
            .prepare_on(
                &device,
                &queue,
                thrum_render::runtime::FrameConfig {
                    render_extent: extent,
                    surface: Some(SurfaceProfile {
                        format: wgpu::TextureFormat::Bgra8Unorm,
                        extent,
                    }),
                },
            )
            .await
            .expect("prepared V1 scene");
        let surface = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("late submission allocation target"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = surface.create_view(&wgpu::TextureViewDescriptor::default());
        let output = SurfaceOutput {
            view: &view,
            extent,
        };
        let mut submit_allocations = Vec::with_capacity(MEASURED_FRAMES);
        let mut bytes = Vec::with_capacity(MEASURED_FRAMES);
        let mut advance_allocations = Vec::with_capacity(MEASURED_FRAMES);
        let mut encode_allocations = Vec::with_capacity(MEASURED_FRAMES);
        for tick in 1..=MEASURED_FRAMES as u64 + 1 {
            let (advanced, advance) = allocations::count(|| {
                host.advance(Duration::from_nanos(tick * 16_666_667))
                    .expect("admitted tick")
            });
            let (encoded, encode) = allocations::count(|| {
                advanced
                    .encode_scene()
                    .expect("encoded scene before drawable")
            });
            let (report, submit) = allocations::count(|| {
                encoded
                    .submit(Some(&output))
                    .expect("late present submits once")
            });
            assert!(report.submitted && report.surface_presented);
            if tick > 1 {
                submit_allocations.push(submit.count);
                bytes.push(submit.bytes);
                advance_allocations.push(advance.count);
                encode_allocations.push(encode.count);
            }
            let wait = || {
                device
                    .poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(Duration::from_secs(10)),
                    })
                    .expect("GPU completion")
            };
            wait();
            assert!(
                host.poll_completed()
                    .expect("submit the later resolve")
                    .is_none()
            );
            wait();
            let (completed, publish) = allocations::count(|| host.poll_completed());
            let sample = completed
                .expect("poll mapped timestamps")
                .expect("completed frame");
            let timing = sample.gpu_pass_ns.as_ref().expect("valid GPU timestamps");
            let identity = timing.frame().expect("timestamp identity");
            assert_eq!(identity.submission_order, sample.submission_order);
            // wgpu's first mapped view grows its internal range list once.
            if tick > 1 {
                assert_eq!(
                    (publish.count, publish.bytes),
                    (0, 0),
                    "publish timing for submission {}",
                    sample.submission_order
                );
            }
        }
        let max = |values: &[u64]| values.iter().copied().max().expect("measured frames");
        println!(
            "G3b late-surface submit {MEASURED_FRAMES} warm frames: advance alloc median/max={}/{}; scene encode alloc median/max={}/{}; submit alloc median/max={}/{}, bytes median/max={}/{}; completed timing publication allocs=0",
            median(&advance_allocations),
            max(&advance_allocations),
            median(&encode_allocations),
            max(&encode_allocations),
            median(&submit_allocations),
            max(&submit_allocations),
            median(&bytes),
            max(&bytes),
        );
    });
}

#[test]
fn autonomous_world_and_render_callback_report_warm_allocations() {
    let _metal_guard = METAL_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    pollster::block_on(async {
        let Some(test_gpu) = thrum_test_support::gpu(
            "autonomous_world_and_render_callback_report_warm_allocations",
            None,
        ) else {
            return;
        };
        let (device, queue) = test_gpu.portable(None);
        let extent = [640, 360];
        let host = GameSetup::default()
            .prepare_on(
                &device,
                &queue,
                thrum_render::runtime::FrameConfig {
                    render_extent: extent,
                    surface: Some(SurfaceProfile {
                        format: wgpu::TextureFormat::Bgra8Unorm,
                        extent,
                    }),
                },
            )
            .await
            .expect("prepared V1 scene");
        let world_wakes = Arc::new(AtomicU64::new(0));
        let world_allocations = Arc::new(AtomicU64::new(0));
        let world_bytes = Arc::new(AtomicU64::new(0));
        let wake_count = Arc::clone(&world_wakes);
        let allocation_count = Arc::clone(&world_allocations);
        let byte_count = Arc::clone(&world_bytes);
        let origin = Instant::now();
        let (mut render, _controls) = host
            .into_threaded(origin, move || {
                let completed = wake_count.fetch_add(1, Ordering::AcqRel) + 1;
                if completed == 5 {
                    allocations::count_from_here();
                }
                if completed > 5 {
                    let counted = allocations::so_far();
                    allocation_count.store(counted.count, Ordering::Release);
                    byte_count.store(counted.bytes, Ordering::Release);
                }
            })
            .expect("resident world");
        let surface = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("threaded allocation target"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = surface.create_view(&wgpu::TextureViewDescriptor::default());
        let output = SurfaceOutput {
            view: &view,
            extent,
        };
        let mut render_allocations = Vec::with_capacity(100);
        let mut render_bytes = Vec::with_capacity(100);
        let mut submitted = 0;
        let mut callbacks = 0;
        let mut previous_display = 0_u32;
        let mut coalesced_displays = 0_u32;
        let period = Duration::from_nanos(8_333_333);
        let deadline = Instant::now() + Duration::from_secs(60);
        // Allocation sampling needs actual warm submissions, independently of
        // GPU throughput. The timing benchmark retains its fixed callback row.
        while render_allocations.len() < 100 && Instant::now() < deadline {
            callbacks += 1;
            // Coalesce expired forecasts like the live display link. Setup
            // and driver stalls must not turn 120 callbacks into a burst.
            let display = u32::try_from(origin.elapsed().as_nanos() / period.as_nanos())
                .expect("bounded allocation sample")
                + 1;
            coalesced_displays += display.saturating_sub(previous_display + 1);
            previous_display = display;
            let target = origin + period.saturating_mul(display);
            if let Some(delay) = target.checked_duration_since(Instant::now()) {
                std::thread::sleep(delay);
            }
            let (report, counted) = allocations::count(|| {
                let advanced = render
                    .advance(origin.elapsed())
                    .expect("threaded world observation");
                let report = if advanced.can_acquire_serial() {
                    advanced
                        .encode_scene()
                        .expect("threaded scene recording")
                        .submit(Some(&output))
                        .expect("threaded scene and presentation submit")
                } else {
                    advanced.submit(None).expect("threaded render callback")
                };
                while render.poll_completed().expect("GPU progress").is_some() {}
                report
            });
            submitted += usize::from(report.submitted);
            if submitted > 20 && report.submitted {
                render_allocations.push(counted.count);
                render_bytes.push(counted.bytes);
            }
        }
        assert_eq!(
            render_allocations.len(),
            100,
            "allocation batch did not finish within 60s; submitted={submitted}/{callbacks} callbacks"
        );
        assert!(world_wakes.load(Ordering::Acquire) >= 10);
        let max = |values: &[u64]| values.iter().copied().max().expect("measured frames");
        println!(
            "G3b threaded 100 warm submissions: submitted={submitted}/{callbacks} callbacks, coalesced_displays={coalesced_displays}, sampled_submitted={}; render allocations median/max={}/{}, bytes median/max={}/{}; world allocations/bytes after wake 5={}/{}",
            render_allocations.len(),
            median(&render_allocations),
            max(&render_allocations),
            median(&render_bytes),
            max(&render_bytes),
            world_allocations.load(Ordering::Acquire),
            world_bytes.load(Ordering::Acquire),
        );
    });
}

fn median(values: &[u64]) -> u64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}
