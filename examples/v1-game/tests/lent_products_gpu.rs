//! CONTENT-LOOP leases exercised through the game's ordinary frame host.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thrum_asset::{AssetStore, Ktx2, Profile};
use thrum_asset_gpu::{
    COPY_UNIT, CookedAssets, CookedConfig, CookedStats, Drawn, LeaseRequest, LoaderDrain,
    ProductLease, STAGING_CHUNKS, await_drawn,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};
use thrum_render::runtime::{FrameConfig, FrameHost, SurfaceOutput};
use thrum_render::{capabilities::DeviceCapabilities, contribution::SceneContributions};
use thrum_test_support::Scratch;
use v1_game::{
    GameHost, GameScene, GameSetup, GameWorld,
    lent::{LentDiagnostic, LentWitness},
};

type Host = FrameHost<GameWorld, GameScene>;

/// Under `cargo test` every case of this file shares one process, and a dozen game hosts at once
/// exhaust the device, so the cases this file splits by format take turns here. `./dev check`
/// runs each test in a process of its own, where nothing else takes this lock.
static CASES: Mutex<()> = Mutex::new(());

fn presenting() -> FrameConfig {
    FrameConfig {
        surface: Some(thrum_render::present::SurfaceProfile {
            format: wgpu::TextureFormat::Bgra8Unorm,
            extent: [640, 360],
        }),
        render_extent: [640, 360],
    }
}

/// The side of a cloud volume, in texels. One takes a little over one copy unit in either format, and the
/// twelve several times what the staging ring holds. The second, uncompressed, takes several copies, each of
/// some slices.
const fn cloud_side(compressed: bool, index: u32) -> u32 {
    if compressed || index == 1 { 128 } else { 64 }
}

fn fixture(root: &std::path::Path, compressed: bool) -> CookConfig {
    let source = root.join("source");
    std::fs::create_dir_all(source.join("meshes")).expect("source");
    demo::write_grid_gltf(&source.join("meshes"), "terrain", 8, 0.25).expect("mesh");
    demo::write_checker_png(&source.join("foam.linear.png"), 32, [200, 40, 20]).expect("texture");
    for index in 0..12 {
        demo::write_cloud_volume(
            &source.join(format!("cloud{index}.tvol")),
            cloud_side(compressed, index),
            index + 1,
        )
        .expect("volume");
    }
    CookConfig {
        source,
        store: root.join("store"),
        profiles: vec![Profile::Portable, Profile::DesktopBc],
        quality: Quality::Fast,
        durability: Durability::Process,
    }
}

fn config(cook: &CookConfig) -> CookedConfig {
    let mut config = CookedConfig::new(cook.store.clone(), vec![]);
    config.upload_budget = COPY_UNIT;
    config.texture_preference = Some(vec![Profile::Portable]);
    config.poll_interval = Duration::from_millis(1);
    config.leased = (0..12)
        .map(|index| LeaseRequest {
            name: format!("cloud{index}"),
            dimension: wgpu::TextureDimension::D3,
        })
        .collect();
    config.leased.push(LeaseRequest {
        name: "foam".into(),
        dimension: wgpu::TextureDimension::D2,
    });
    config
}

async fn gpu(
    test_gpu: &thrum_test_support::Gpu,
    generation: u64,
    compressed: bool,
) -> (wgpu::Device, wgpu::Queue, DeviceCapabilities) {
    let adapter = test_gpu.adapter.clone();
    let features = if compressed {
        DeviceCapabilities::requested_content_features(&adapter)
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = {
        let restriction = thrum_render::capabilities::DeviceRestriction {
            limits: Some(wgpu::Limits::default()),
            features: Some(features),
            ..Default::default()
        };
        let opened = thrum_render::capabilities::DeviceRecipe {
            restriction: Some(&restriction),
            ..Default::default()
        }
        .open_admitted(&test_gpu.instance, &test_gpu.adapter)
        .await
        .expect("admitted GPU test device");
        (opened.device, opened.queue)
    };
    let capabilities = DeviceCapabilities::capture(&adapter, &device, generation);
    (device, queue, capabilities)
}

fn finish(host: &mut Host, device: &wgpu::Device) {
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU complete");
    while host.poll_completed().expect("retire").is_some() {}
}

fn frame(host: &mut Host, device: &wgpu::Device, clock: &mut Duration) {
    *clock += Duration::from_millis(16);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lent test drawable"),
        size: wgpu::Extent3d {
            width: 640,
            height: 360,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    host.drive(
        *clock,
        Some(&SurfaceOutput {
            view: &view,
            extent: [640, 360],
        }),
    )
    .expect("frame");
    finish(host, device);
}

fn until(
    lease: &ProductLease,
    host: &mut Host,
    device: &wgpu::Device,
    clock: &mut Duration,
    predicate: impl Fn() -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !predicate() {
        assert!(Instant::now() < deadline, "publication timed out");
        // Discard every upload recording, including the one carrying the last copy. None
        // may offer an unsubmitted set; the following ordinary frame re-records its copies.
        let before = lease.offered();
        *clock += Duration::from_millis(16);
        host.advance(*clock)
            .expect("advance discard")
            .encode_scene()
            .expect("encode discard")
            .skip();
        let after = lease.offered();
        assert!(
            match (&before, &after) {
                (None, None) => true,
                (Some(before), Some(after)) => Arc::ptr_eq(before, after),
                _ => false,
            },
            "discarded last-copy recording must keep the previous offer"
        );
        frame(host, device, clock);
    }
}

fn read(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer) -> Vec<u8> {
    let target = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &target, 0, buffer.size());
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    target.map_async(wgpu::MapMode::Read, .., move |result| {
        tx.send(result).expect("map result");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("map completion");
    rx.recv().expect("callback").expect("map");
    target.get_mapped_range(..).expect("mapped").to_vec()
}

fn assert_texels(
    cook: &CookConfig,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    witness: &Mutex<LentWitness>,
    compressed: bool,
) {
    let witness = witness.lock().expect("witness");
    let set = witness.offered.as_ref().expect("sampled set");
    assert_eq!(set.products.len(), 13);
    let store = AssetStore::new(&cook.store);
    let head = store.read_head().expect("HEAD").expect("published");
    let manifest = store.load_manifest(&head).expect("manifest");
    for (product, output) in set.products.iter().zip(&witness.outputs) {
        let portable = manifest
            .resolve(&product.name, &[Profile::Portable])
            .expect("portable");
        assert_eq!(product.portable_hash, portable.product);
        let reference =
            Ktx2::open(store.map(&product.portable_hash).expect("map product")).expect("ktx");
        let actual = read(device, queue, output);
        let volume = product.texture.dimension() == wgpu::TextureDimension::D3;
        if volume && compressed {
            assert_eq!(product.profile, Profile::DesktopBc);
        }
        let mut offset = 0;
        for (mip, level) in reference.levels().iter().enumerate() {
            let bytes = reference.level_data(level);
            let size = bytes.len() * if volume { 4 } else { 1 };
            let decoded = &actual[offset..offset + size];
            if volume && compressed {
                if mip == 0 {
                    let mse = decoded
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(bytes)
                        .map(|(a, b)| (f64::from(a[0]) - f64::from(*b)).powi(2))
                        .sum::<f64>()
                        / bytes.len() as f64;
                    let db = 10.0 * (255.0 * 255.0 / mse).log10();
                    assert!(db >= 30.0, "{}: {db} dB", product.name);
                }
            } else if volume {
                assert!(
                    decoded
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(bytes)
                        .all(|(a, b)| a[0] == *b),
                    "{} mip {mip}",
                    product.name
                );
            } else {
                assert_eq!(decoded, bytes, "{} mip {mip}", product.name);
            }
            offset += size;
        }
        assert_eq!(offset, actual.len());
    }
}

fn attach(
    host: &mut Host,
    mut config: CookedConfig,
    consumer_first: bool,
    loaders: &LoaderDrain,
) -> (
    ProductLease,
    Arc<Mutex<CookedStats>>,
    Arc<Mutex<LentWitness>>,
) {
    loaders.track(&mut config);
    let assets = CookedAssets::new(config).expect("assets");
    let lease = assets.lease();
    let stats = assets.stats();
    let (consumer, witness) = LentDiagnostic::new(lease.clone());
    let entries: Vec<Box<dyn thrum_render::contribution::SceneContribution>> = if consumer_first {
        vec![Box::new(consumer), Box::new(assets)]
    } else {
        vec![Box::new(assets), Box::new(consumer)]
    };
    host.set_game_contribution(Box::new(SceneContributions::new(entries)))
        .expect("attach");
    (lease, stats, witness)
}

fn assert_edit_upload(
    cook: &CookConfig,
    edited: &thrum_asset_gpu::LentProduct,
    stats: &CookedStats,
) {
    let product = Ktx2::open(
        AssetStore::new(&cook.store)
            .map(&edited.hash)
            .expect("edited product"),
    )
    .expect("edited KTX2");
    let expected: u64 = product
        .levels()
        .iter()
        .map(|level| {
            u64::from(
                level
                    .bytes_per_row(product.format())
                    .next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT),
            ) * u64::from(level.rows_per_image(product.format()))
                * u64::from(level.depth)
        })
        .sum();
    assert_eq!(
        stats.swaps.last().expect("swap").uploaded_bytes,
        expected,
        "only the edited product's padded rows are uploaded"
    );
}

/// Exercise the same fetched-generation preparation path Chrome uses, with verified store
/// bytes supplied by a deterministic transport instead of a server.
struct StoreFetch(std::path::PathBuf);

impl thrum_asset::Fetch for StoreFetch {
    fn get(
        &self,
        url: &str,
    ) -> impl Future<Output = Result<thrum_asset::FetchReply, thrum_asset::AssetError>> + use<>
    {
        let path = url.strip_prefix("http://fixture/").expect("fixture origin");
        let path = if path.starts_with("head") {
            self.0.join("HEAD")
        } else {
            let hash = path.strip_prefix("cas/").expect("CAS path");
            self.0.join("cas").join(&hash[..2]).join(hash)
        };
        std::future::ready(std::fs::read(path).map_err(Into::into).map(|bytes| {
            thrum_asset::FetchReply {
                status: 200,
                body: thrum_asset::ProductBytes::copy_from(&bytes),
            }
        }))
    }
}

// Overlapping edits reuse the ready publication: each texture format, source and attach order
// is one test, so the runner spreads them over the cores.
#[test]
fn overlapping_edits_reuse_the_ready_publication_uncompressed_native_assets_first() {
    overlapping_edits_case(false, false, false);
}

#[test]
fn overlapping_edits_reuse_the_ready_publication_uncompressed_native_consumer_first() {
    overlapping_edits_case(false, false, true);
}

#[test]
fn overlapping_edits_reuse_the_ready_publication_uncompressed_remote_assets_first() {
    overlapping_edits_case(false, true, false);
}

#[test]
fn overlapping_edits_reuse_the_ready_publication_uncompressed_remote_consumer_first() {
    overlapping_edits_case(false, true, true);
}

#[test]
fn overlapping_edits_reuse_the_ready_publication_compressed_native_assets_first() {
    overlapping_edits_case(true, false, false);
}

#[test]
fn overlapping_edits_reuse_the_ready_publication_compressed_native_consumer_first() {
    overlapping_edits_case(true, false, true);
}

#[test]
fn overlapping_edits_reuse_the_ready_publication_compressed_remote_assets_first() {
    overlapping_edits_case(true, true, false);
}

#[test]
fn overlapping_edits_reuse_the_ready_publication_compressed_remote_consumer_first() {
    overlapping_edits_case(true, true, true);
}

fn overlapping_edits_case(compressed: bool, remote: bool, consumer_first: bool) {
    let _turn = CASES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(test_gpu) =
        thrum_test_support::gpu("overlapping_edits_case", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let root = Scratch::with_runner_cleanup("lent-overlap");
    let loaders = LoaderDrain::default();
    let cook = fixture(root.path(), compressed);
    let mut cooker = Cooker::open(cook.clone()).expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook").failed, []);
    pollster::block_on(async {
        let mut client =
            thrum_asset::DevClient::new(StoreFetch(cook.store.clone()), "http://fixture")
                .expect("client");
        if compressed {
            client.prefer(
                thrum_asset::ProductKind::Volume,
                &[Profile::DesktopBc, Profile::Portable],
            );
        }
        let feed =
            thrum_asset_gpu::RemoteFeed::new(client.poll().await.expect("fetch").expect("head"));
        let mut configured = config(&cook);
        if remote {
            configured.source = thrum_asset_gpu::CookedSource::Remote(feed.clone());
        }
        let (device, queue, caps) = gpu(&test_gpu, 1, compressed).await;
        let mut host = GameSetup::default()
            .prepare(&device, &queue, &caps, presenting())
            .await
            .expect("host");
        let (lease, stats, witness) = attach(&mut host, configured, consumer_first, &loaders);
        let mut clock = Duration::ZERO;
        until(&lease, &mut host, &device, &mut clock, || {
            stats.lock().expect("stats").drawn == Some(1)
        });
        let pipelines = host.pipeline_creation_count();
        for (index, seed) in [(0, 98), (1, 99)] {
            demo::write_cloud_volume(
                &cook.source.join(format!("cloud{index}.tvol")),
                cloud_side(compressed, index),
                seed,
            )
            .expect("edit");
            assert_eq!(cooker.cook_all().expect("recook").failed, []);
            if remote {
                feed.publish(client.poll().await.expect("fetch edit").expect("new head"));
            }
            if index == 0 {
                until(&lease, &mut host, &device, &mut clock, || {
                    lease.offered().is_some_and(|set| set.generation == 2)
                });
            }
        }
        assert_eq!(stats.lock().expect("stats").drawn, Some(1));
        let ready = lease.offered().expect("ready generation 2");
        // Prepare generation 3 while generation 2 is protected, but has not switched.
        // Remote preparation happens inside this discarded recording; native preparation
        // runs independently and must be observed before the switch is submitted.
        clock += Duration::from_millis(16);
        host.advance(clock)
            .expect("advance")
            .encode_scene()
            .expect("discard switch")
            .skip();
        let deadline = Instant::now() + Duration::from_secs(30);
        while stats.lock().expect("stats").staged != Some(3) {
            assert!(Instant::now() < deadline, "newer HEAD not prepared");
            std::thread::park_timeout(Duration::from_millis(1));
        }
        host.capture_pixels().expect("capture generation 2 switch");
        assert_eq!(stats.lock().expect("stats").drawn, Some(2));
        assert_edit_upload(&cook, &ready.products[0], &stats.lock().expect("stats"));
        until(&lease, &mut host, &device, &mut clock, || {
            lease.offered().is_some_and(|set| set.generation == 3)
        });
        host.capture_pixels().expect("capture generation 3 switch");
        frame(&mut host, &device, &mut clock);
        let next = lease.offered().expect("generation 3");
        for (index, (a, b)) in ready.products.iter().zip(&next.products).enumerate() {
            assert_eq!(
                a.serial == b.serial,
                a.view == b.view,
                "serial follows view"
            );
            if index == 1 {
                assert_ne!(a.hash, b.hash);
                assert_ne!(a.texture, b.texture);
            } else {
                assert_eq!(a.hash, b.hash);
                assert_eq!(a.texture, b.texture);
                assert_eq!(a.view, b.view);
                assert_eq!(a.serial, b.serial);
            }
        }
        assert_edit_upload(&cook, &next.products[1], &stats.lock().expect("stats"));
        assert_eq!(host.pipeline_creation_count(), pipelines);
        assert_eq!(
            witness
                .lock()
                .expect("witness")
                .changed
                .iter()
                .filter(|changed| **changed)
                .count(),
            1
        );
        assert_texels(&cook, &device, &queue, &witness, compressed);
        frame(&mut host, &device, &mut clock);
        assert!(
            witness
                .lock()
                .expect("witness")
                .changed
                .iter()
                .all(|changed| !changed)
        );
    });
}

// Leased texels through commit, edit, capture, discard and recovery: each texture format and
// attach order is one test, so the runner spreads them over the cores.
#[test]
fn leased_texels_commit_edit_capture_discard_and_recovery_uncompressed_assets_first() {
    leased_texels_case(false, false);
}

#[test]
fn leased_texels_commit_edit_capture_discard_and_recovery_uncompressed_consumer_first() {
    leased_texels_case(false, true);
}

#[test]
fn leased_texels_commit_edit_capture_discard_and_recovery_compressed_assets_first() {
    leased_texels_case(true, false);
}

#[test]
fn leased_texels_commit_edit_capture_discard_and_recovery_compressed_consumer_first() {
    leased_texels_case(true, true);
}

fn leased_texels_case(compressed: bool, consumer_first: bool) {
    let _turn = CASES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(test_gpu) = thrum_test_support::gpu(
        "leased_texels_commit_edit_capture_discard_and_recovery",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    let root = Scratch::with_runner_cleanup("lent-texels");
    let loaders = LoaderDrain::default();
    let cook = fixture(root.path(), compressed);
    let mut cooker = Cooker::open(cook.clone()).expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook").failed, []);
    pollster::block_on(async {
        let (device, queue, capabilities) = gpu(&test_gpu, 1, compressed).await;
        let mut host = GameSetup::default()
            .prepare(&device, &queue, &capabilities, presenting())
            .await
            .expect("host");
        let (lease, stats, witness) = attach(&mut host, config(&cook), consumer_first, &loaders);
        let mut clock = Duration::ZERO;
        assert!(lease.offered().is_none());
        until(&lease, &mut host, &device, &mut clock, || {
            lease.offered().is_some()
        });
        assert_eq!(
            stats.lock().expect("stats").drawn,
            None,
            "last-copy frame still shows old set"
        );
        clock += Duration::from_millis(16);
        host.advance(clock)
            .expect("advance")
            .encode_scene()
            .expect("encode switch")
            .skip();
        assert_eq!(
            stats.lock().expect("stats").drawn,
            None,
            "discard commits nothing"
        );
        host.capture_pixels().expect("capture switch");
        assert_eq!(stats.lock().expect("stats").drawn, Some(1));
        assert!(
            witness
                .lock()
                .expect("witness")
                .invalidations
                .iter()
                .all(|n| *n == 0)
        );
        frame(&mut host, &device, &mut clock);
        assert!(
            witness
                .lock()
                .expect("witness")
                .changed
                .iter()
                .all(|changed| *changed)
        );
        assert_texels(&cook, &device, &queue, &witness, compressed);
        frame(&mut host, &device, &mut clock);
        assert!(
            witness
                .lock()
                .expect("witness")
                .changed
                .iter()
                .all(|changed| !changed)
        );
        let old = lease.offered().expect("old");
        let pipelines = host.pipeline_creation_count();
        let bind_groups = witness.lock().expect("witness").bind_groups_created;
        demo::write_cloud_volume(
            &cook.source.join("cloud0.tvol"),
            cloud_side(compressed, 0),
            98,
        )
        .expect("edit");
        assert_eq!(cooker.cook_all().expect("recook").failed, []);
        until(&lease, &mut host, &device, &mut clock, || {
            lease.offered().is_some_and(|set| set.generation == 2)
        });
        clock += Duration::from_millis(16);
        host.advance(clock)
            .expect("advance")
            .encode_scene()
            .expect("edited switch")
            .skip();
        assert_eq!(stats.lock().expect("stats").drawn, Some(1));
        host.capture_pixels().expect("edited capture");
        frame(&mut host, &device, &mut clock);
        assert_eq!(
            witness.lock().expect("witness").changed,
            [
                true, false, false, false, false, false, false, false, false, false, false, false,
                false
            ]
        );
        let edited = lease.offered().expect("edited");
        assert_edit_upload(&cook, &edited.products[0], &stats.lock().expect("stats"));
        assert_eq!(
            witness.lock().expect("witness").bind_groups_created,
            bind_groups + u64::from(edited.products[0].texture.mip_level_count())
        );
        assert_eq!(
            host.pipeline_creation_count(),
            pipelines,
            "an edit creates no pipeline"
        );
        for (a, b) in old.products.iter().zip(&edited.products).skip(1) {
            assert_eq!(a.hash, b.hash);
            assert_eq!(a.serial, b.serial);
            assert_eq!(a.texture, b.texture);
            assert_eq!(a.view, b.view);
        }
        assert_ne!(old.products[0].hash, edited.products[0].hash);
        assert_texels(&cook, &device, &queue, &witness, compressed);
        frame(&mut host, &device, &mut clock);
        assert!(
            witness
                .lock()
                .expect("witness")
                .changed
                .iter()
                .all(|changed| !changed)
        );
        // No rendered frame between these publications: the staging ring cannot
        // hold all twelve volumes, so generation 3 is superseded while uploading.
        for (generation, seed) in [(3, 77), (4, 88)] {
            for index in 0..12 {
                demo::write_cloud_volume(
                    &cook.source.join(format!("cloud{index}.tvol")),
                    cloud_side(compressed, index),
                    seed + index,
                )
                .expect("superseding edit");
            }
            assert_eq!(cooker.cook_all().expect("superseding cook").failed, []);
            let deadline = Instant::now() + Duration::from_secs(30);
            while stats.lock().expect("stats").staged != Some(generation) {
                assert!(
                    Instant::now() < deadline,
                    "loader never posts newer generation"
                );
                std::thread::park_timeout(Duration::from_millis(1));
            }
        }
        until(&lease, &mut host, &device, &mut clock, || {
            stats.lock().expect("stats").drawn == Some(4)
        });
        assert!(
            !stats
                .lock()
                .expect("stats")
                .swaps
                .iter()
                .any(|swap| swap.generation == 3)
        );
        {
            let stats = stats.lock().expect("stats");
            assert_eq!(stats.swaps.len(), 3);
            assert!(stats.swaps[1].uploaded_bytes < stats.swaps[0].uploaded_bytes / 10);
            assert!(stats.max_frame_copy_bytes <= COPY_UNIT);
            assert!(stats.staging_peak_bytes <= COPY_UNIT * STAGING_CHUNKS);
        }
        let (new_device, new_queue, new_capabilities) =
            gpu(&test_gpu.fresh_adapter(), 2, compressed).await;
        let mut candidate = host
            .device_prepare_inputs()
            .expect("inputs")
            .prepare(&new_capabilities, &new_queue, presenting().surface)
            .await
            .expect("replacement");
        device.destroy();
        host.publish_device(&mut candidate).expect("publish device");
        assert!(lease.offered().is_none());
        assert!(witness.lock().expect("witness").offered.is_none());
        until(&lease, &mut host, &new_device, &mut clock, || {
            stats.lock().expect("stats").drawn_device_generation == Some(2)
        });
        frame(&mut host, &new_device, &mut clock);
        assert!(
            lease
                .offered()
                .expect("restaged")
                .products
                .iter()
                .all(|product| product.device_generation == 2)
        );
        assert_texels(&cook, &new_device, &new_queue, &witness, compressed);
    });
}

#[test]
fn placement_and_lease_switch_together_in_both_contribution_orders() {
    let Some(test_gpu) = thrum_test_support::gpu(
        "placement_and_lease_switch_together_in_both_contribution_orders",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    for consumer_first in [false, true] {
        let root = Scratch::with_runner_cleanup("lent-coupled");
        let loaders = LoaderDrain::default();
        let source = root.join("source");
        std::fs::create_dir_all(source.join("meshes")).expect("source");
        std::fs::create_dir_all(source.join("textures")).expect("source");
        demo::write_grid_gltf(&source.join("meshes"), "terrain", 64, 0.25).expect("mesh");
        demo::write_checker_png(
            &source.join("textures/checker.linear.png"),
            1024,
            [200, 40, 20],
        )
        .expect("texture");
        let cook = CookConfig {
            source,
            store: root.join("store"),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        };
        let mut cooker = Cooker::open(cook.clone()).expect("cooker");
        assert_eq!(cooker.cook_all().expect("cook").failed, []);
        let configured = || {
            let mut config = v1_game::cooked::cooked_config(cook.store.clone());
            config.volume = None;
            config.meshes[0].texture = "textures/checker".into();
            config.upload_budget = COPY_UNIT;
            config.leased.push(LeaseRequest {
                name: "textures/checker".into(),
                dimension: wgpu::TextureDimension::D2,
            });
            config
        };
        pollster::block_on(async {
            let (device, queue, caps) = gpu(&test_gpu, 1, false).await;
            let mut host = GameSetup::default()
                .prepare(&device, &queue, &caps, presenting())
                .await
                .expect("host");
            host.world_mut().pause().expect("pause");
            let (lease, stats, witness) = attach(&mut host, configured(), consumer_first, &loaders);
            await_drawn(&mut host, &stats, Drawn::Generation(1))
                .unwrap_or_else(|error| panic!("first load: {error}"));
            let old_pixels = host.capture_pixels().expect("first capture");
            let old_words = read(
                &device,
                &queue,
                &witness.lock().expect("witness").outputs[0],
            );
            demo::write_checker_png(
                &cook.source.join("textures/checker.linear.png"),
                1024,
                [20, 200, 100],
            )
            .expect("edit shared texture");
            assert_eq!(cooker.cook_all().expect("cook edit").failed, []);
            let mut frames = Vec::new();
            let mut discarded = false;
            let mut clock = Duration::ZERO;
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                if !discarded && lease.offered().is_some_and(|set| set.generation == 2) {
                    clock += Duration::from_millis(16);
                    host.advance(clock)
                        .expect("advance switch")
                        .encode_scene()
                        .expect("record switch")
                        .skip();
                    assert_eq!(stats.lock().expect("stats").drawn, Some(1));
                    discarded = true;
                }
                let pixels = host.capture_pixels().expect("edit frame");
                let words = read(
                    &device,
                    &queue,
                    &witness.lock().expect("witness").outputs[0],
                );
                frames.push((pixels, words));
                if stats.lock().expect("stats").drawn == Some(2) {
                    frames.push((
                        host.capture_pixels().expect("after switch"),
                        read(
                            &device,
                            &queue,
                            &witness.lock().expect("witness").outputs[0],
                        ),
                    ));
                    break;
                }
                assert!(Instant::now() < deadline, "edit never switches");
            }
            assert!(discarded, "switch recording was discarded");
            let mut fresh = GameSetup::default()
                .prepare(&device, &queue, &caps, presenting())
                .await
                .expect("fresh host");
            fresh.world_mut().pause().expect("pause reference");
            let (_, fresh_stats, fresh_witness) =
                attach(&mut fresh, configured(), consumer_first, &loaders);
            await_drawn(&mut fresh, &fresh_stats, Drawn::Generation(2))
                .unwrap_or_else(|error| panic!("new reference never loads: {error}"));
            let new_pixels = fresh.capture_pixels().expect("new reference");
            let new_words = read(
                &device,
                &queue,
                &fresh_witness.lock().expect("witness").outputs[0],
            );
            assert_ne!(
                old_pixels, new_pixels,
                "placement visibly samples the edited texture"
            );
            assert_ne!(
                old_words, new_words,
                "consumer visibly samples the edited texture"
            );
            for (index, (pixels, words)) in frames.iter().enumerate() {
                assert!(
                    (pixels == &old_pixels && words == &old_words)
                        || (pixels == &new_pixels && words == &new_words),
                    "frame {index}: mixed readers or partial publication"
                );
            }
            let stats = stats.lock().expect("shared upload stats");
            assert!(stats.max_frame_copy_bytes <= COPY_UNIT);
            assert!(stats.staging_peak_bytes <= COPY_UNIT * STAGING_CHUNKS);
        });
    }
}
