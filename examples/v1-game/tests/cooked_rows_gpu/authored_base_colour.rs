//! Submitted pixels and identity from one publication, including device takeover.

use super::{Scratch, Stats};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use glam::{Mat4, Vec3};
use thrum_asset::{
    AssetError, AssetStore, ContentHash, DevClient, Fetch, FetchReply, Head, ProductBytes, Profile,
};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedSource, FaultProbe, LoaderDrain, RemoteFeed, rows::CookedRows,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};
use thrum_core::{
    WorldEpoch,
    sim::{SnapshotId, WorldAdvance, WorldPublication},
};
use thrum_render::{
    abi::{InstanceRecord, MaterialRecord},
    capabilities::DeviceCapabilities,
    contribution::{
        ContributionCandidate, ContributionFrame, ContributionPasses, SceneContribution,
        SceneContributions, SceneSurface, SecondaryView, SecondaryViewRequest, SecondaryViewSlot,
        ViewAir,
    },
    extract::{ExtractReport, RenderExtractor, SourceTick},
    present::SurfaceProfile,
    runtime::{
        CaptureLimits, FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource,
        SurfaceOutput,
    },
    synthetic::{
        CaptureSource, CullMode, FrameLighting, PhotometricEnvironment, SyntheticMeshChoice,
        SyntheticScene, SyntheticView,
    },
};
use thrum_test_support::{readback, wait};

const EXTENT: [u32; 2] = [128, 128];
const SURFACE: SurfaceProfile = SurfaceProfile {
    format: wgpu::TextureFormat::Bgra8Unorm,
    extent: EXTENT,
};
const LIGHT: FrameLighting = FrameLighting::Photometric(PhotometricEnvironment {
    toward_sun: [0.0, 1.0, 0.0],
    sun_lux: 20_000.0,
    sun_colour: [1.0; 3],
    ambient_lux: [1800.0; 3],
    background_radiance: [0.0; 3],
});
const TICK: SourceTick = SourceTick {
    tick: 0,
    epoch: 1,
    timeline: 1,
};
const ROW_X: [f32; 2] = [-1.25, 1.25];
const PATTERNS: [[[u8; 3]; 2]; 3] = [
    [[224, 18, 18], [18, 224, 18]],
    [[18, 18, 224], [224, 18, 18]],
    [[18, 224, 18], [18, 18, 224]],
];

struct World;
impl FrameWorld for World {
    type Page = SourceTick;
    fn source(&self) -> SourceTick {
        TICK
    }
    fn has_current_page(&self) -> bool {
        true
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, _: Duration) -> Result<WorldAdvance, FrameError> {
        Ok(WorldAdvance {
            tick: 0,
            overload: None,
            completed_ticks: 0,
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
                tick: 0,
            },
            timeline: 1,
            page: TICK,
        })
    }
    fn presentation_alpha_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn display_phase_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn is_interpolating(&self) -> bool {
        false
    }
    fn tick_due_time(&self) -> Option<Duration> {
        None
    }
}

struct Camera(SyntheticView);
impl SceneSource<SourceTick> for Camera {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |sink| {
            for (slot, x) in (0_u32..).zip(ROW_X) {
                sink.push(slot, 1, u128::from(slot) + 1, [f64::from(x), 0.0, 0.0], 0);
            }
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
            lighting: LIGHT,
        })
    }
}

type SecondaryColour = Arc<Mutex<Option<wgpu::Texture>>>;
struct Observe {
    request: SecondaryViewRequest,
    slot: Option<SecondaryView>,
    texture: SecondaryColour,
    refuse_rays: Option<Arc<AtomicBool>>,
}

impl Observe {
    fn attach(&mut self, slot: SecondaryView) {
        *self.texture.lock().expect("secondary observation lock") =
            Some(slot.colour().texture().clone());
        self.slot = Some(slot);
    }
}
impl SceneContribution for Observe {
    fn supports_candidate_preparation(&self) -> bool {
        true
    }
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<ContributionCandidate, FrameError> {
        if surface.ray_demand
            && self
                .refuse_rays
                .as_ref()
                .is_some_and(|refusal| refusal.load(Ordering::Relaxed))
        {
            return Err(FrameError::InvalidState("fixture refuses ray preparation"));
        }
        let slot = surface.secondary_views[0].clone();
        Ok(ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            move |observer: &mut Self| observer.attach(slot),
        ))
    }
    fn secondary_view_slots(&self) -> Vec<SecondaryViewSlot> {
        vec![SecondaryViewSlot::new(1.0).expect("secondary slot")]
    }
    fn secondary_views_enabled(&self) -> bool {
        true
    }
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }
    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        self.attach(surface.secondary_views[0].clone());
        Ok(())
    }
    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {
        self.slot
            .as_ref()
            .expect("secondary observer prepared")
            .request(&self.request)
            .expect("same-camera view");
    }
}

fn camera() -> SyntheticView {
    SyntheticView::perspective(
        [0.0, 5.0, 4.0],
        [0.0; 3],
        [0.0, 1.0, 0.0],
        0.86,
        1.0,
        0.05,
        32.0,
    )
    .expect("fixture camera")
}

fn paint(config: &CookConfig, pattern: usize, alpha: u8) {
    paint_extent(config, pattern, alpha, [32, 32]);
}

fn paint_extent(config: &CookConfig, pattern: usize, alpha: u8, [width, height]: [u32; 2]) {
    image::RgbaImage::from_fn(width, height, |x, _| {
        let [r, g, b] = PATTERNS[pattern][usize::from(x >= width / 2)];
        image::Rgba([r, g, b, alpha])
    })
    .save(config.source.join("pattern.png"))
    .expect("pattern PNG");
}

fn publish(cook: &mut Cooker, config: &CookConfig) -> Head {
    assert_eq!(cook.cook_all().expect("publish edit").failed, []);
    AssetStore::new(&config.store)
        .read_head()
        .expect("read HEAD")
        .expect("published HEAD")
}

fn drawable(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("row proof drawable"),
            size: wgpu::Extent3d {
                width: EXTENT[0],
                height: EXTENT[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SURFACE.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

struct Fixture {
    host: FrameHost<World, Camera>,
    stats: Stats,
    rows: CookedRows,
    secondary: SecondaryColour,
    clock: Duration,
    drawable: wgpu::TextureView,
}

#[derive(Debug, PartialEq, Eq)]
struct Pixels {
    main: Vec<u8>,
    secondary: Vec<u8>,
}

impl Fixture {
    async fn new(source: CookedSource, caps: &DeviceCapabilities, queue: &wgpu::Queue) -> Self {
        Self::with_config(source, caps, queue, |_| {}).await
    }

    async fn with_config(
        source: CookedSource,
        caps: &DeviceCapabilities,
        queue: &wgpu::Queue,
        configure: impl FnOnce(&mut CookedConfig),
    ) -> Self {
        Self::with_observer(source, caps, queue, None, configure).await
    }

    async fn with_observer(
        source: CookedSource,
        caps: &DeviceCapabilities,
        queue: &wgpu::Queue,
        refuse_rays: Option<Arc<AtomicBool>>,
        configure: impl FnOnce(&mut CookedConfig),
    ) -> Self {
        let device = caps.site();
        let names = vec!["bound".into(), "plain".into()];
        let limit = device.limits().max_storage_buffer_binding_size;
        let rows = match &source {
            CookedSource::Store(store) => {
                CookedRows::from_store(&AssetStore::new(store), names, limit)
            }
            CookedSource::Remote(feed) => CookedRows::from_generation(
                &feed.generation().expect("fetched generation"),
                names,
                limit,
            ),
        }
        .expect("prepare cooked fixture rows")
        .with_base_colours(vec![Some("pattern".into()), None])
        .expect("declare the base-colour layout");
        let mut scene = SyntheticScene::grid(2).expect("two-slot fixture scene");
        scene.view = camera();
        scene.ray_structure = refuse_rays.is_some();
        scene.instances = vec![
            InstanceRecord::identity(0, 0),
            InstanceRecord::identity(1, 0),
        ];
        scene.materials = vec![MaterialRecord {
            base_rgba: [0.65, 0.8, 0.9, 1.0],
            ..Default::default()
        }];
        scene.meshes = Some(rows.selection(vec![
            SyntheticMeshChoice::Mesh(0),
            SyntheticMeshChoice::Mesh(1),
        ]));
        scene.camera_culling = CullMode::Frustum;
        let mut host = FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: EXTENT,
                surface: Some(SURFACE),
            },
            World,
            Camera(scene.view),
            scene,
            1.0,
        )
        .await
        .expect("row host");
        let mut cooked = CookedConfig::new(source, vec![]);
        cooked.rows = Some(rows.clone());
        cooked.poll_interval = Duration::from_millis(1);
        configure(&mut cooked);
        let assets = CookedAssets::new(cooked).expect("prepare cooked assets");
        let stats = assets.stats();
        let secondary = SecondaryColour::default();
        host.set_scene_contribution(Box::new(SceneContributions::new(vec![
            Box::new(Observe {
                request: SecondaryViewRequest::new(&camera(), EXTENT, None, ViewAir::Camera)
                    .expect("prepare same-camera secondary request"),
                slot: None,
                texture: Arc::clone(&secondary),
                refuse_rays,
            }),
            Box::new(assets),
        ])))
        .expect("attach scene contributions");
        Self::tap(&mut host, caps.generation());
        Self {
            host,
            stats,
            rows,
            secondary,
            clock: Duration::ZERO,
            drawable: drawable(device),
        }
    }

    fn tap(host: &mut FrameHost<World, Camera>, generation: u64) {
        host.enable_submitted_capture_from(
            generation,
            CaptureLimits::default(),
            CaptureSource::SceneLinear,
        )
        .expect("submitted scene-linear tap");
    }

    #[cfg(target_os = "macos")]
    async fn publish_visual(&mut self, revision: u8) {
        let mut candidate = self
            .host
            .visual_prepare_inputs()
            .prepare(LIGHT, 1.0, Some([revision; 32]))
            .await
            .expect("prepare same-device visual replacement");
        assert!(
            self.host
                .publish_visual(&mut candidate)
                .expect("publish visual")
        );
        let generation = self.host.device_capabilities().generation();
        self.host.disable_submitted_capture();
        Self::tap(&mut self.host, generation);
    }

    fn identity(&self) -> Option<(u64, ContentHash)> {
        let stats = self.stats.lock().expect("read cooked identity");
        assert_eq!(stats.drawn.is_some(), stats.drawn_manifest_hash.is_some());
        stats.drawn.zip(stats.drawn_manifest_hash)
    }

    fn frame(&mut self, queue: &wgpu::Queue) -> Pixels {
        self.clock += Duration::from_millis(16);
        let report = self
            .host
            .drive(
                self.clock,
                Some(&SurfaceOutput {
                    view: &self.drawable,
                    extent: EXTENT,
                }),
            )
            .expect("submit fixture frame");
        assert!(report.submitted);
        let device = wgpu::Device::clone(self.host.device_capabilities().site());
        let image = wait::until(
            "submitted scene-linear frame",
            Duration::from_secs(10),
            || {
                device
                    .poll(wgpu::PollType::Poll)
                    .expect("progress submitted image");
                self.host
                    .try_submitted_image()
                    .expect("read submitted image")
            },
        );
        let sample = wait::until("complete capture frame", Duration::from_secs(10), || {
            self.host
                .poll_completed()
                .expect("read completed frame report")
        });
        assert_eq!(image.sample.submission_order, sample.submission_order);
        let main = image.rgba.clone();
        self.host.recycle_submitted_image(image);
        let texture = self
            .secondary
            .lock()
            .expect("secondary observation lock")
            .clone()
            .expect("secondary colour");
        let secondary = readback::texture(&device, queue, &texture, readback::Mip::default(), ..);
        Pixels { main, secondary }
    }

    fn settle(&mut self, queue: &wgpu::Queue, head: Head) -> Pixels {
        wait::until(
            "draw the requested row publication",
            Duration::from_secs(10),
            || {
                let frame = self.frame(queue);
                {
                    let stats = self.stats.lock().expect("check cook errors");
                    assert!(stats.errors.is_empty(), "{:?}", stats.errors);
                }
                (self.identity() == Some(identity(head))).then_some(frame)
            },
        )
    }
}

fn identity(head: Head) -> (u64, ContentHash) {
    (head.generation, head.manifest)
}

fn pixel(view: &[u8], x: f32, y: f32, z: f32) -> [half::f16; 3] {
    let clip =
        Mat4::from_cols_array_2d(&camera().view_proj_columns()) * Vec3::new(x, y, z).extend(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "known visible fixture point"
    )]
    let (x, y) = (
        ((0.5 + 0.5 * clip.x / clip.w) * EXTENT[0] as f32) as usize,
        ((0.5 - 0.5 * clip.y / clip.w) * EXTENT[1] as f32) as usize,
    );
    let at = (y * EXTENT[0] as usize + x) * 8;
    std::array::from_fn(|i| {
        half::f16::from_le_bytes(
            view[at + i * 2..at + i * 2 + 2]
                .try_into()
                .expect("two-byte half-float channel"),
        )
    })
}

#[expect(
    clippy::print_stderr,
    reason = "nextest evidence retains submitted texel observations"
)]
fn check_pattern(pixels: &Pixels, pattern: usize) {
    for (x, expected) in [-0.5_f32, 0.5].into_iter().zip(PATTERNS[pattern]) {
        let main = pixel(&pixels.main, ROW_X[0] + x, 0.0, 0.0);
        let secondary = pixel(&pixels.secondary, ROW_X[0] + x, 0.0, 0.0);
        for (main, secondary) in main.into_iter().zip(secondary) {
            assert!(
                main.to_bits().abs_diff(secondary.to_bits()) <= 1,
                "same-camera stored-half step at {x}: {main} vs {secondary}"
            );
        }
        let channel = expected
            .iter()
            .position(|v| *v == 224)
            .expect("one dominant channel per fixture texel");
        for measured in [main, secondary] {
            assert!(
                measured[channel].to_f32() > 0.01,
                "row visible at {x}: {measured:?}"
            );
            for i in [0, 1, 2].into_iter().filter(|i| *i != channel) {
                assert!(
                    measured[channel].to_f32() > 4.0 * measured[i].to_f32(),
                    "pattern {pattern} at {x}: {measured:?} vs {expected:?}"
                );
            }
        }
        eprintln!(
            "pattern {pattern}, u={}, main={main:?}, secondary={secondary:?}",
            x.midpoint(1.0)
        );
    }
}

fn check_unbound(pixels: &Pixels) {
    for view in [&pixels.main, &pixels.secondary] {
        let plain = pixel(view, ROW_X[1], 0.0, 0.0).map(half::f16::to_f32);
        assert!(
            plain.iter().all(|c| *c > 0.25),
            "unbound row uses the default group: {plain:?}"
        );
    }
}

fn unchanged_right(old: &Pixels, new: &Pixels) {
    check_unbound(old);
    for (old, new) in [(&old.main, &new.main), (&old.secondary, &new.secondary)] {
        for (old, new) in old
            .as_chunks::<{ EXTENT[0] as usize * 8 }>()
            .0
            .iter()
            .zip(new.as_chunks::<{ EXTENT[0] as usize * 8 }>().0)
        {
            assert_eq!(old[old.len() / 2..], new[new.len() / 2..], "unbound half");
        }
    }
}

fn cook_fixture(scratch: &Scratch) -> (CookConfig, Cooker, Head) {
    let config = CookConfig {
        source: scratch.path().join("source"),
        store: scratch.path().join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    };
    std::fs::create_dir_all(&config.source).expect("create fixture source folder");
    for name in ["bound", "plain"] {
        demo::write_grid_gltf(&config.source, name, 2, 0.0).expect("write UV grid");
    }
    paint(&config, 0, 255);
    let mut cooker = Cooker::open(config.clone()).expect("open fixture cooker");
    let first = publish(&mut cooker, &config);
    (config, cooker, first)
}

#[test]
fn switch_refusal_and_device_replacement() {
    let _one_at_a_time = super::CASES
        .lock()
        .expect("serialize in-process cooked row tests");
    let Some(gpu) = thrum_test_support::gpu("authored row base colour", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let profile = thrum_test_support::Profile::Portable;
    let (device, queue) = gpu.device(profile, &thrum_test_support::Restriction::default());
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let scratch = Scratch::new("authored-base-colour");
    let (config, mut cooker, first) = cook_fixture(&scratch);
    pollster::block_on(async {
        let mut live = Fixture::new(config.store.clone().into(), &caps, &queue).await;
        let old = live.settle(&queue, first);
        check_pattern(&old, 0);
        let replacement_gpu = gpu.fresh_adapter();
        let (replacement, new_queue) =
            replacement_gpu.device(profile, &thrum_test_support::Restriction::default());
        let next_caps = DeviceCapabilities::capture(&replacement_gpu.adapter, &replacement, 2);
        let mut stale = live
            .host
            .device_prepare_inputs()
            .expect("snapshot first publication")
            .prepare(&next_caps, &new_queue, Some(SURFACE))
            .await
            .expect("prepare stale-device control");

        paint(&config, 1, 255);
        let second = publish(&mut cooker, &config);
        let geometry_bytes = live.rows.updates().report().submitted_bytes;
        let second_pixels = wait::until("texture-only switch", Duration::from_secs(10), || {
            let pixels = live.frame(&queue);
            if live.identity() == Some(identity(second)) {
                return Some(pixels);
            }
            assert_eq!(live.identity(), Some(identity(first)));
            assert!(
                pixels == old,
                "texture-only edit must retain all-old pixels until submission"
            );
            None
        });
        assert_eq!(live.rows.updates().report().submitted_bytes, geometry_bytes);
        check_pattern(&second_pixels, 1);
        unchanged_right(&old, &second_pixels);
        let error = live
            .host
            .publish_device(&mut stale)
            .expect_err("stale texture-only snapshot");
        assert!(
            error.to_string().contains("stale mesh row publication"),
            "{error}"
        );
        assert!(
            live.frame(&queue) == second_pixels,
            "active pixels must retain the second pattern"
        );
        assert_eq!(live.identity(), Some(identity(second)));
        drop(stale);

        // HEAD can already point at a refused generation when we restore. The replacement
        // must resolve the committed manifest, not the current HEAD or a default binding.
        paint(&config, 2, 120);
        let refused = publish(&mut cooker, &config);
        wait::until(
            "refuse nonopaque row texture",
            Duration::from_secs(10),
            || {
                assert!(
                    live.frame(&queue) == second_pixels,
                    "active pixels must retain the second pattern"
                );
                assert_eq!(live.identity(), Some(identity(second)));
                live.stats
                    .lock()
                    .expect("read loader refusal")
                    .errors
                    .iter()
                    .any(|error| {
                        error.contains(&format!("generation {}", refused.generation))
                            && error.contains("opaque sRGB")
                    })
                    .then_some(())
            },
        );
        let mut fresh_device = live
            .host
            .device_prepare_inputs()
            .expect("snapshot active publication")
            .prepare(&next_caps, &new_queue, Some(SURFACE))
            .await
            .expect("prepare fresh replacement");
        live.host
            .publish_device(&mut fresh_device)
            .expect("fresh device takes over");
        live.drawable = drawable(&replacement);
        live.host.disable_submitted_capture();
        Fixture::tap(&mut live.host, next_caps.generation());
        wait::until(
            "first recovered frame showing the row",
            Duration::from_secs(10),
            || {
                let pixels = live.frame(&new_queue);
                // Find the first visible frame by its pixel, not the residency report.
                let hidden = [&pixels.main, &pixels.secondary].into_iter().all(|view| {
                    pixel(view, ROW_X[0] - 0.5, 0.0, 0.0)
                        .iter()
                        .all(|c| c.to_f32() < 0.01)
                });
                if hidden {
                    assert_eq!(live.identity(), None);
                    return None;
                }
                check_pattern(&pixels, 1);
                assert!(
                    pixels == second_pixels,
                    "first recovered visible frame must match pre-loss pixels"
                );
                assert_eq!(live.identity(), Some(identity(second)));
                Some(())
            },
        );

        paint(&config, 2, 255);
        demo::write_grid_gltf(&config.source, "bound", 6, 0.55).expect("write displaced mesh");
        let coupled = publish(&mut cooker, &config);
        let mut fresh = Fixture::new(config.store.clone().into(), &next_caps, &new_queue).await;
        let new_pixels = fresh.settle(&new_queue, coupled);
        assert!(
            new_pixels != second_pixels,
            "coupled publication must visibly change"
        );
        let mut discarded = false;
        let rows = live.rows.updates();
        wait::until(
            "coupled switch after discard",
            Duration::from_secs(10),
            || {
                if rows.status(coupled.generation)
                    == Some(thrum_render::synthetic::mesh_rows::MeshRowStatus::Ready)
                    && !discarded
                {
                    live.clock += Duration::from_millis(16);
                    live.host
                        .advance(live.clock)
                        .expect("advance discarded switch frame")
                        .encode_scene()
                        .expect("record discarded switch frame")
                        .skip();
                    assert_eq!(live.identity(), Some(identity(second)));
                    assert_eq!(
                        rows.status(coupled.generation),
                        Some(thrum_render::synthetic::mesh_rows::MeshRowStatus::Ready)
                    );
                    discarded = true;
                }
                let pixels = live.frame(&new_queue);
                match live.identity() {
                    Some(observed) if observed == identity(coupled) => {
                        assert!(pixels == new_pixels, "all-new pair");
                        Some(())
                    }
                    observed => {
                        assert_eq!(observed, Some(identity(second)));
                        assert!(pixels == second_pixels, "all-old pair");
                        None
                    }
                }
            },
        );
        assert!(discarded);
        eprintln!(
            "Metal: {:?} -> {:?}; refused {:?}; recovered {:?}; coupled retry {:?}",
            identity(first),
            identity(second),
            identity(refused),
            identity(second),
            identity(coupled)
        );
    });
}

// Feed the real dev-client resolution and content verification with CAS
// replies from the fixture, independent of both a listening socket and mmap.
struct StoreReplies(AssetStore);
impl Fetch for StoreReplies {
    fn get(&self, url: &str) -> impl Future<Output = Result<FetchReply, AssetError>> + use<> {
        let path = url.strip_prefix("http://fixture").expect("fixture origin");
        let bytes = if path.starts_with("/head") {
            std::fs::read(self.0.head_path())
        } else {
            let hash = ContentHash::from_hex(path.strip_prefix("/cas/").expect("fixture CAS path"))
                .expect("content address in fixture URL");
            std::fs::read(self.0.product_path(&hash))
        };
        std::future::ready(
            bytes
                .map(|bytes| FetchReply {
                    status: 200,
                    body: ProductBytes::copy_from(&bytes),
                })
                .map_err(AssetError::from),
        )
    }
}

#[test]
fn fetched_products_use_the_same_bucket_reader() {
    let _one_at_a_time = super::CASES
        .lock()
        .expect("serialize in-process cooked row tests");
    let Some(gpu) = thrum_test_support::gpu("fetched row base colour", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let (device, queue) = gpu.device(
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    );
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let scratch = Scratch::new("fetched-base-colour");
    let (config, mut cooker, first) = cook_fixture(&scratch);
    pollster::block_on(async {
        let mut client = DevClient::new(
            StoreReplies(AssetStore::new(&config.store)),
            "http://fixture",
        )
        .expect("open fixture client");
        client.retain_portable_texture("pattern");
        let feed = RemoteFeed::new(
            client
                .poll()
                .await
                .expect("fetch initial generation")
                .expect("initial generation"),
        );
        let mut live = Fixture::new(CookedSource::Remote(feed.clone()), &caps, &queue).await;
        let first_pixels = live.settle(&queue, first);
        check_pattern(&first_pixels, 0);
        paint(&config, 1, 255);
        let second = publish(&mut cooker, &config);
        feed.publish(
            client
                .poll()
                .await
                .expect("fetch edited generation")
                .expect("edited generation"),
        );
        let second_pixels = live.settle(&queue, second);
        check_pattern(&second_pixels, 1);
        unchanged_right(&first_pixels, &second_pixels);
        assert!(
            live.stats
                .lock()
                .expect("read fetched swap observations")
                .swaps
                .iter()
                .all(|swap| !swap.mapped)
        );
    });
}

#[test]
fn refused_restore_admission_releases_both_sources() {
    check_refused_restore(false);
}

#[test]
fn failed_restore_fill_releases_both_sources() {
    check_refused_restore(true);
}

#[expect(
    clippy::print_stderr,
    reason = "nextest evidence retains each refused and recovered publication identity"
)]
fn check_refused_restore(fail_fill: bool) {
    let _one_at_a_time = super::CASES
        .lock()
        .expect("serialize in-process cooked row tests");
    let Some(gpu) = thrum_test_support::gpu("refused row restore", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let portable = thrum_test_support::Profile::Portable;
    let profile = if fail_fill {
        portable
    } else {
        thrum_test_support::Profile::Native
    };
    let (device, queue) = gpu.device(profile, &thrum_test_support::Restriction::default());
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let next_gpu = gpu.fresh_adapter();
    let (replacement, next_queue) =
        next_gpu.device(portable, &thrum_test_support::Restriction::default());
    let next_caps = DeviceCapabilities::capture(&next_gpu.adapter, &replacement, 2);
    pollster::block_on(async {
        for fetched in [false, true] {
            let scratch = Scratch::new("refused-row-restore");
            let drain = LoaderDrain::default();
            let (config, mut cooker, small) = cook_fixture(&scratch);
            let first = if fail_fill {
                small
            } else {
                let limit = replacement.limits().max_texture_dimension_2d;
                let width = limit + limit / 2;
                assert!(device.limits().max_texture_dimension_2d >= width);
                paint_extent(&config, 0, 255, [width, 8]);
                publish(&mut cooker, &config)
            };
            let mut client = DevClient::new(
                StoreReplies(AssetStore::new(&config.store)),
                "http://fixture",
            )
            .expect("open fixture client");
            client.retain_portable_texture("pattern");
            let feed = RemoteFeed::new(
                client
                    .poll()
                    .await
                    .expect("fetch initial generation")
                    .expect("initial fetched head"),
            );
            let source = if fetched {
                CookedSource::Remote(feed.clone())
            } else {
                config.store.clone().into()
            };
            let fault = FaultProbe::default();
            let mut live = Fixture::with_config(source.clone(), &caps, &queue, |cooked| {
                cooked.fault = Some(fault.clone());
                drain.track(cooked);
            })
            .await;
            let old = live.settle(&queue, first);
            check_pattern(&old, 0);
            let mut candidate = live
                .host
                .device_prepare_inputs()
                .expect("snapshot publication to restore")
                .prepare(&next_caps, &next_queue, Some(SURFACE))
                .await
                .expect("prepare replacement");

            // The admission case starts with the edit already available, so the restore must
            // yield without needing a second feed or HEAD event. For the one-shot fill fault,
            // keep HEAD unchanged until the replacement reports it, so the old loader cannot
            // consume the fault by staging the edit before it retires.
            let fixed = if fail_fill {
                fault.fail_next_fill();
                None
            } else {
                Some(publish_correction(&config, &mut cooker, &mut client, &feed).await)
            };
            live.host.publish_device(&mut candidate).expect("take over");
            live.drawable = drawable(&replacement);
            live.host.disable_submitted_capture();
            Fixture::tap(&mut live.host, 2);
            let reason = if fail_fill {
                "injected fill failure"
            } else {
                "extent exceeds this device's texture limit"
            };
            let fixed = if let Some(fixed) = fixed {
                fixed
            } else {
                wait::until(
                    "restore refusal before the next edit",
                    Duration::from_secs(3),
                    || {
                        let frame = live.frame(&next_queue);
                        assert_eq!(bound_visibility(&frame), [false, false]);
                        check_unbound(&frame);
                        assert_eq!(live.identity(), None);
                        live.stats
                            .lock()
                            .expect("read restore refusal")
                            .errors
                            .iter()
                            .any(|error| error.contains(reason))
                            .then_some(())
                    },
                );
                publish_correction(&config, &mut cooker, &mut client, &feed).await
            };
            let mut control = Fixture::with_config(source, &next_caps, &next_queue, |cooked| {
                drain.track(cooked);
            })
            .await;
            let expected = control.settle(&next_queue, fixed);
            let recovered = wait::until(
                "first frame drawing the correction after restore refusal",
                Duration::from_secs(3),
                || {
                    let pixels = live.frame(&next_queue);
                    check_unbound(&pixels);
                    if bound_visibility(&pixels) == [false, false] {
                        assert_eq!(live.identity(), None);
                        return None;
                    }
                    check_pattern(&pixels, 1);
                    assert_eq!(live.identity(), Some(identity(fixed)));
                    Some(pixels)
                },
            );
            assert!(recovered == expected, "both views match the fresh host");
            let stats = live.stats.lock().expect("read replacement observations");
            assert_eq!(stats.drawn_device_generation, Some(2));
            assert_eq!(stats.errors.len(), 1, "{:?}", stats.errors);
            assert!(stats.errors[0].contains(reason), "{:?}", stats.errors);
            eprintln!(
                "fetched={fetched}: refused {:?} ({}) and drew {:?} on the replacement",
                identity(first),
                stats.errors[0],
                identity(fixed)
            );
        }
    });
}

async fn publish_correction(
    config: &CookConfig,
    cooker: &mut Cooker,
    client: &mut DevClient<StoreReplies>,
    feed: &RemoteFeed,
) -> Head {
    paint(config, 1, 255);
    let fixed = publish(cooker, config);
    feed.publish(
        client
            .poll()
            .await
            .expect("fetch corrected generation")
            .expect("fetched correction"),
    );
    fixed
}

fn bound_visibility(pixels: &Pixels) -> [bool; 2] {
    [&pixels.main, &pixels.secondary].map(|view| {
        pixel(view, ROW_X[0] - 0.5, 0.0, 0.0)
            .iter()
            .any(|c| c.to_f32() >= 0.01)
    })
}

#[cfg(target_os = "macos")]
#[test]
fn same_device_ray_retry_keeps_submitted_pixels_and_identity_together() {
    use thrum_render::capabilities::HardwareRequest;

    let _one_at_a_time = super::CASES
        .lock()
        .expect("serialize in-process cooked row tests");
    let Some(gpu) = thrum_test_support::gpu("cooked row ray retry", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    if !gpu
        .adapter
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
    {
        thrum_test_support::skip("cooked row ray retry", "Metal adapter has no ray queries");
        return;
    }
    let ray_query = HardwareRequest::parse("ray-query").expect("request ray query");
    let (_device, queue, caps) = gpu
        .device_with_hardware(
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
            1,
            &ray_query,
        )
        .expect("Metal ray device");
    let caps = caps
        .with_recipe_override("apple-tile")
        .expect("Apple Tile recipe");
    pollster::block_on(async {
        for fetched in [false, true] {
            let scratch = Scratch::new("authored-base-colour-ray-retry");
            let drain = LoaderDrain::default();
            let (config, mut cooker, head) = cook_fixture(&scratch);
            let source = if fetched {
                let mut client = DevClient::new(
                    StoreReplies(AssetStore::new(&config.store)),
                    "http://fixture",
                )
                .expect("open fixture client");
                client.retain_portable_texture("pattern");
                CookedSource::Remote(RemoteFeed::new(
                    client
                        .poll()
                        .await
                        .expect("fetch initial generation")
                        .expect("initial fetched head"),
                ))
            } else {
                config.store.clone().into()
            };
            let refuse_rays = Arc::new(AtomicBool::new(true));
            let mut live = Fixture::with_observer(
                source,
                &caps,
                &queue,
                Some(Arc::clone(&refuse_rays)),
                |cooked| {
                    drain.track(cooked);
                },
            )
            .await;
            let maps = live.settle(&queue, head);
            check_pattern(&maps, 0);
            assert!(
                live.host.ray_structure_instances().is_none(),
                "initial Maps fallback"
            );

            refuse_rays.store(false, Ordering::Relaxed);
            live.publish_visual(3).await;
            check_pattern(&wait_for_ray_row(&mut live, &queue, head, fetched), 0);

            // Going the other way retains the set. It must not clear the identity or
            // blank the bound row merely because the renderer retires the ray arena.
            refuse_rays.store(true, Ordering::Relaxed);
            live.publish_visual(4).await;
            let frame = live.frame(&queue);
            assert!(
                live.host.ray_structure_instances().is_none(),
                "Maps fallback restored"
            );
            assert_eq!(live.identity(), Some(identity(head)));
            check_pattern(&frame, 0);
            assert!(frame == maps, "retiring rays retained both submitted views");

            if !fetched {
                refuse_rays.store(false, Ordering::Relaxed);
                let mut stale = live
                    .host
                    .visual_prepare_inputs()
                    .prepare(LIGHT, 1.0, Some([5; 32]))
                    .await
                    .expect("prepare a ray arena with the old geometry");
                paint(&config, 1, 255);
                demo::write_grid_gltf(&config.source, "bound", 6, 0.55)
                    .expect("write displaced geometry");
                let edited = publish(&mut cooker, &config);
                assert!(
                    live.settle(&queue, edited) != maps,
                    "coupled edits change the visible row"
                );
                assert!(
                    live.host
                        .publish_visual(&mut stale)
                        .expect("refresh stale ray arena")
                );
                live.host.disable_submitted_capture();
                Fixture::tap(&mut live.host, caps.generation());
                let recovered = wait_for_ray_row(&mut live, &queue, edited, fetched);
                let mut control = Fixture::with_observer(
                    config.store.into(),
                    &caps,
                    &queue,
                    Some(refuse_rays),
                    |cooked| drain.track(cooked),
                )
                .await;
                let expected = control.settle(&queue, edited);
                assert!(
                    recovered == expected,
                    "new identity drew the new geometry in both views"
                );
            }
        }
    });
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stderr,
    reason = "nextest evidence retains visibility and identity of every retry submission"
)]
fn wait_for_ray_row(live: &mut Fixture, queue: &wgpu::Queue, head: Head, fetched: bool) -> Pixels {
    let mut submissions = 0;
    wait::until(
        "first visible row after same-device ray retry",
        Duration::from_secs(3),
        || {
            let pixels = live.frame(queue);
            submissions += 1;
            assert!(
                live.host.ray_structure_instances().is_some(),
                "ray retry accepted"
            );
            check_unbound(&pixels);
            let visible = bound_visibility(&pixels);
            let drawn = live.identity();
            eprintln!(
                "fetched={fetched} ray submit {submissions}: visible={visible:?}, drawn={drawn:?}"
            );
            if visible == [false, false] {
                assert_eq!(drawn, None, "loading cannot report a drawn publication");
                return None;
            }
            assert_eq!(visible, [true, true]);
            assert_eq!(
                drawn,
                Some(identity(head)),
                "first visible row has its drawn identity"
            );
            Some(pixels)
        },
    )
}
