//! A fixed small 3D host. The state and evidence use only the public
//! contribution interface and the renderer's submitted colour tap.
use glam::Vec3;
use std::time::Duration;
use thrum_core::{
    WorldEpoch,
    sim::{SnapshotId, WorldAdvance, WorldPublication},
};
use thrum_particles::{Emitter, Particles, Report, Source};
use thrum_render::{
    atmosphere::AtmosphereFrame,
    capabilities::DeviceCapabilities,
    contribution::{SceneContribution, SceneContributions},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    present::SurfaceProfile,
    runtime::{
        FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource, SurfaceOutput,
    },
    synthetic::{FrameLighting, OUTPUT_FORMAT, SyntheticScene, SyntheticView},
};
use thrum_test_support::{Gpu, Profile, Restriction, wait};

const SIZE: [u32; 2] = [128, 96];
const PROFILE: SurfaceProfile = SurfaceProfile {
    format: OUTPUT_FORMAT,
    extent: SIZE,
};
pub(super) const DT: Duration = Duration::from_nanos(16_666_667);

#[derive(Default)]
pub(super) struct Clock {
    tick: u64,
    pub(super) phase: Option<f32>,
}
impl FrameWorld for Clock {
    type Page = SourceTick;
    fn source(&self) -> SourceTick {
        SourceTick {
            tick: self.tick,
            timeline: 1,
            epoch: 1,
        }
    }
    fn has_current_page(&self) -> bool {
        true
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, now: Duration) -> Result<WorldAdvance, FrameError> {
        let tick = u64::try_from(now.as_nanos() / DT.as_nanos()).expect("short run");
        let completed_ticks = u32::try_from(tick - self.tick).expect("bounded advance");
        self.tick = tick;
        Ok(WorldAdvance {
            tick,
            completed_ticks,
            overload: None,
            queued_ticks: 0,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            recovered_publication: false,
            tick_cpu: Duration::ZERO,
        })
    }
    fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
        Ok(WorldPublication {
            id: SnapshotId {
                epoch: WorldEpoch(1),
                tick: self.tick,
            },
            timeline: 1,
            page: self.source(),
        })
    }
    fn presentation_alpha_at(&self, _: Duration) -> f32 {
        self.phase.unwrap_or(1.0).min(1.0)
    }
    fn display_phase_at(&self, _: Duration) -> f32 {
        self.phase.unwrap_or(1.0)
    }
    fn is_interpolating(&self) -> bool {
        self.phase.is_some()
    }
    fn tick_due_time(&self) -> Option<Duration> {
        None
    }
}

pub(super) struct Camera(SyntheticView);

pub(super) fn day() -> FrameLighting {
    FrameLighting::Atmosphere(
        AtmosphereFrame::new([0.3, 0.93, 0.2], 100_000.0, [1.0; 3], 55.0, 1).expect("daylight"),
    )
}
impl SceneSource<SourceTick> for Camera {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |sink| {
            sink.push(0, 1, 1, [0.0, -0.5, -1.0], 0);
        })
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: self.0,
            lighting: day(),
        })
    }
}

struct Jet;
impl Source for Jet {
    fn births(&self, tick: SourceTick, out: &mut Emitter<'_>) {
        let mut b = super::launch(15);
        b.position = Vec3::new(0.0, 1.3, 0.0);
        b.position_spread = Vec3::new(0.24, 0.17, 0.03);
        b.velocity = Vec3::new(1.2, 3.8, 0.0);
        b.velocity_spread = Vec3::splat(1.3);
        b.cause = tick.tick + 40;
        assert!(out.post(b));
    }
}

pub(super) fn particle_member(active: bool) -> Particles {
    let mut drop = super::kind(450);
    drop.lifetime = thrum_particles::Spread::fixed(0.5);
    drop.appearance.radius = [0.082, 0.028];
    let kinds = [drop];
    Particles::new(if active { &kinds } else { &[] }, Jet).expect("valid particle kinds")
}

fn target(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("particle test surface"),
            size: wgpu::Extent3d {
                width: SIZE[0],
                height: SIZE[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OUTPUT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

pub(super) struct Fixture {
    pub(super) host: FrameHost<Clock, Camera>,
    pub(super) device: wgpu::Device,
    target: wgpu::TextureView,
}

impl Fixture {
    pub(super) fn portable(gpu: &Gpu) -> Self {
        let (device, queue) = gpu.device(Profile::Portable, &Restriction::default());
        let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
        Self::new(&device, &queue, &caps, false)
    }

    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        caps: &DeviceCapabilities,
        rays: bool,
    ) -> Self {
        let mut scene = SyntheticScene::grid(1).expect("one entity");
        scene.sun_shadows = true;
        scene.ray_structure = rays;
        let view = SyntheticView::perspective(
            [0.0, 1.4, 4.0],
            [0.0, 1.5, 0.0],
            [0.0, 1.0, 0.0],
            0.92,
            4.0 / 3.0,
            0.1,
            200.0,
        )
        .expect("camera");
        scene.view = view;
        let mut host = pollster::block_on(FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: SIZE,
                surface: Some(PROFILE),
            },
            Clock::default(),
            Camera(view),
            scene,
            1.0,
        ))
        .expect("frame host");
        host.enable_submitted_capture(1).expect("initial tap");
        Self {
            host,
            target: target(device),
            device: device.clone(),
        }
    }

    pub(super) fn attach(
        &mut self,
        member: Particles,
        other: Option<Box<dyn SceneContribution>>,
    ) -> Report {
        let report = member.report();
        let mut list: Vec<Box<dyn SceneContribution>> = vec![Box::new(member)];
        list.extend(other);
        self.host
            .attach_scene_contribution(Box::new(SceneContributions::new(list)))
            .expect("particle list");
        report
    }

    pub(super) fn discard(&mut self, tick: u32) {
        drop(
            self.host
                .advance(DT * tick)
                .expect("advance")
                .encode_scene()
                .expect("record discard"),
        );
    }

    pub(super) fn draw(&mut self, tick: u32) -> Vec<u8> {
        let output = SurfaceOutput {
            view: &self.target,
            extent: SIZE,
        };
        assert!(
            self.host
                .drive(DT * tick, Some(&output))
                .expect("draw")
                .submitted
        );
        let image = wait::until("submitted particles", Duration::from_secs(12), || {
            self.device
                .poll(wgpu::PollType::Poll)
                .expect("GPU progress");
            self.host.try_submitted_image().expect("submitted tap")
        });
        assert_eq!(image.rgba.len(), (SIZE[0] * SIZE[1] * 4) as usize);
        image.rgba
    }

    pub(super) fn replace(&mut self, gpu: &Gpu) {
        let next = gpu.fresh_adapter();
        let (device, queue) = next.device(Profile::Portable, &Restriction::default());
        let caps = DeviceCapabilities::capture(&next.adapter, &device, 2);
        let mut prepared = pollster::block_on(
            self.host
                .device_prepare_inputs()
                .expect("device inputs")
                .prepare(&caps, &queue, Some(PROFILE)),
        )
        .expect("replacement device");
        self.host.disable_submitted_capture();
        self.host
            .publish_device(&mut prepared)
            .expect("install replacement");
        self.target = target(&device);
        self.device = device;
        self.host
            .enable_submitted_capture(2)
            .expect("replacement tap");
    }
}

pub(super) fn same(a: &[u8], b: &[u8], what: &str) {
    assert_eq!(a.len(), b.len());
    let changed = a.iter().zip(b).filter(|(x, y)| x != y).count();
    assert_eq!(changed, 0, "{what}");
}
