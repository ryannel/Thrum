//! Shared helpers read pixels from the actual submitted presentation target.

use std::time::Duration;

use thrum_core::sim::{WorldLifecycle, WorldLifecycleReply};
use thrum_render::{
    capabilities::{DeviceProfile, DeviceRecipe, DeviceRestriction, OpenedDevice},
    runtime::{FrameSample, SurfaceOutput},
};
use thrum_test_support::{clock::ResidentClock, progress::Pending};

use super::super::{Runtime as ThreadedFrameHost, WorldClient, WorldControls, thread_world};

pub(super) const TICK: Duration = Duration::from_nanos(16_666_667);

pub(super) fn resident(
    host: ThreadedFrameHost,
    clock: &ResidentClock,
) -> (ThreadedFrameHost, WorldControls) {
    thread_world(host, |driver| {
        WorldClient::start_with_clock(driver, clock.reader(), || {})
    })
    .expect("resident world")
}

pub(super) async fn device(gpu: &thrum_test_support::Gpu, timing: bool) -> OpenedDevice {
    let restriction = DeviceRestriction {
        features: Some(wgpu::Features::empty()),
        ..Default::default()
    };
    DeviceRecipe {
        profile: DeviceProfile::Portable,
        restriction: (!timing).then_some(&restriction),
        ..Default::default()
    }
    .open_admitted(&gpu.instance, &gpu.adapter)
    .await
    .expect("test GPU device")
}

pub(super) fn transition(
    host: &mut ThreadedFrameHost,
    controls: &WorldControls,
    request: WorldLifecycle,
) -> WorldLifecycleReply {
    let pending = Pending::new(
        "world lifecycle acknowledgement",
        format_args!("{request:?}, last observed tick {}", host.world().tick()),
    );
    controls
        .request_lifecycle(request)
        .expect("accept lifecycle");
    let reply = pending.until(|_| {
        // GPU completion and world acknowledgement are independent services.
        while host
            .poll_completed()
            .expect("retire submitted GPU work")
            .is_some()
        {}
        controls.poll_lifecycle_reply().expect("healthy world")
    });
    assert_eq!(reply.request, request);
    reply
}

pub(super) fn draw(
    host: &mut ThreadedFrameHost,
    observation: Duration,
    tick: u64,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: &wgpu::Texture,
) -> (Vec<u8>, FrameSample) {
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let output = SurfaceOutput {
        view: &view,
        extent: [640, 360],
    };
    let identity = format!("tick {tick}");
    Pending::new("submit current world", &identity).until(|_| {
        while host
            .poll_completed()
            .expect("drain prior reports")
            .is_some()
        {}
        if host.pending_frames() != 0 {
            return None;
        }
        // A lane poll may see a busy publication lock. Observe the acknowledged
        // tick before permitting any submission of the expected world.
        if host.world().tick() != tick {
            let observation = host
                .advance_without_rendering(observation)
                .expect("observe resident publication");
            assert!(
                observation.overload.is_none(),
                "clock refusal: {observation:?}"
            );
            if observation.tick != tick {
                return None;
            }
        }
        let report = host
            .drive(observation, Some(&output))
            .expect("draw current world");
        assert!(report.overload.is_none(), "clock refusal: {report:?}");
        if !report.submitted {
            return None;
        }
        assert!(
            report.surface_presented,
            "submitted without surface: {report:?}"
        );
        Some(())
    });
    // Copy the actual submitted blit target, not a separate diagnostic render.
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("submitted pause frame"),
        size: 640 * 360 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(640 * 4),
                rows_per_image: Some(360),
            },
        },
        target.size(),
    );
    let (send, receive) = std::sync::mpsc::channel();
    encoder.map_buffer_on_submit(&readback, wgpu::MapMode::Read, .., move |result| {
        send.send(result).expect("readback receiver alive");
    });
    let submission = queue.submit([encoder.finish()]);
    Pending::new(
        "copy submitted pause frame",
        format_args!("tick {tick}, copy {submission:?}"),
    )
    .mapped(device, receive);
    let sample = Pending::new("retire pause frame", identity)
        .wait(|_| host.poll_completed())
        .expect("retire original pause frame");
    assert_eq!(sample.tick, tick);
    assert_eq!(host.pending_frames(), 0);
    let mapped = readback
        .slice(..)
        .get_mapped_range()
        .expect("submitted pixels");
    let pixels: Vec<_> = mapped
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect();
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[..3] != [0; 3])
    );
    (pixels, sample)
}

pub(super) fn retain(name: &str, pixels: &[u8]) {
    if let Some(path) = std::env::var_os("THRUM_LIFECYCLE_CAPTURE_DIR") {
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&path).expect("explicit capture directory");
        assert_eq!(pixels.len(), 640 * 360 * 4);
        let mut ppm = b"P6\n640 360\n255\n".to_vec();
        for pixel in pixels.as_chunks::<4>().0 {
            ppm.extend_from_slice(&pixel[..3]);
        }
        std::fs::write(path.join(format!("{name}.ppm")), ppm).expect("retain capture");
    }
}
