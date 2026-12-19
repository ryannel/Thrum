//! COOKED-DRAW WP7.2 on Metal: the submitted generation's sampled texture total equals the sum of
//! independently derived mip bytes of every distinct texture its draws bind.
//!
//! A generated store holds one product per role at its own authored size. Expected bytes come
//! from those sizes and each resident product's format, never from the engine's count.

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use super::support::{LIMIT, UPLOAD_BUDGET, gate, open};
use crate::static_scene::World;
use thrum_asset::{AssetStore, ContentHash, Head, Ktx2, Profile};
use thrum_asset_gpu::{
    AnimationSample, CookedAssets, CookedConfig, CookedDrawPath, CookedStats, CrownImpostorBatch,
    CrownView, CrownViewTable, FoliageBatch, FoliageInstance, LeaseRequest, MeshPlacement,
    ProductLease, SkinnedPlacement, VolumePlacement, draw_endpoint, rows::CookedRows,
};
use thrum_cook::{
    Cas, CookConfig, Cooker, Durability, Quality,
    demo::{self, ManifestEdit},
};
use thrum_render::{
    abi::{InstanceRecord, MaterialRecord},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{
        FrameLighting, PhotometricEnvironment, SyntheticMeshChoice, SyntheticScene, SyntheticView,
    },
};
use thrum_test_support::{Scratch, target, wait};

const MESH: &str = "meshes/rock";
const ROW_MESH: &str = "meshes/row";
const BASE: &str = "textures/base";
const DETAIL: &str = "textures/detail";
const SKIN: &str = "textures/skin";
const ROW: &str = "textures/row";
const LEAF: &str = "textures/leaf";
const MASK: &str = "textures/mask";
const MASK2: &str = "textures/mask2";
const SMALL: &str = "textures/mask_small";
const CROWN: &str = "textures/crown";
const CROWN_DATA: &str = "textures/crown_data";
const UNUSED: &str = "textures/unused";
const VOLUME: &str = "volumes/cloud";

/// Each texture's file, authored square size and colour. Odd sizes leave partial blocks.
const TEXTURES: [(&str, &str, u32, [u8; 3]); 12] = [
    (BASE, "base.png", 64, [220, 49, 25]),
    (DETAIL, "detail.linear.png", 64, [148, 112, 253]),
    (SKIN, "skin.png", 32, [200, 160, 40]),
    (ROW, "row.png", 48, [40, 180, 90]),
    (LEAF, "leaf.png", 32, [30, 90, 200]),
    (MASK, "mask.linear.png", 16, [255, 255, 0]),
    (MASK2, "mask2.linear.png", 20, [200, 200, 0]),
    (SMALL, "mask_small.linear.png", 12, [120, 120, 0]),
    (CROWN, "crown.png", 128, [60, 120, 50]),
    (CROWN_DATA, "crown_data.linear.png", 64, [128, 128, 255]),
    (UNUSED, "unused.png", 40, [10, 10, 10]),
    // Placeholder row so the table stays one type; the volume is written separately.
    (VOLUME, "", 8, [0, 0, 0]),
];
/// The three 1×1 RGBA8 material defaults.
const DEFAULTS: u64 = 12;

fn authored(name: &str) -> u32 {
    TEXTURES
        .iter()
        .find(|(entry, ..)| *entry == name)
        .expect("authored texture")
        .2
}

/// A camera the test can turn away from the scene between frames.
#[derive(Clone)]
struct Camera(Arc<Mutex<SyntheticView>>);

impl SceneSource<SourceTick> for Camera {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |_| {})
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: *self.0.lock().expect("camera"),
            lighting: FrameLighting::Photometric(PhotometricEnvironment {
                toward_sun: [0.0, 0.8, 0.6],
                sun_lux: 50_000.0,
                sun_colour: [1.0; 3],
                ambient_lux: [1500.0; 3],
                background_radiance: [0.1; 3],
            }),
        })
    }
}

fn view(eye: [f32; 3], target: [f32; 3]) -> SyntheticView {
    SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 0.92, 1.0, 0.1, 60.0).expect("camera")
}

fn plants(first: u64, x: f32) -> Vec<FoliageInstance> {
    (0..3)
        .map(|index| FoliageInstance {
            id: first + index,
            root: [x, 0.0, -1.0 - index as f32],
            scale: 0.4,
            yaw_degrees: 30.0 * index as f32,
        })
        .collect()
}

fn crown(species: &str, id: u64, x: f32) -> CrownImpostorBatch {
    let table = CrownViewTable::new(
        [0.0, 1.0, 0.0],
        [128, 128],
        vec![CrownView {
            direction: [0.0, 0.0, 1.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            extent_m: [2.0, 2.0],
            depth_m: [-1.0, 1.0],
            tile: [0, 0, 128, 128],
        }],
        vec![[0, 0, 0]],
    )
    .expect("view table");
    CrownImpostorBatch {
        species: species.into(),
        colour_atlas: CROWN.into(),
        data_atlas: CROWN_DATA.into(),
        view_table: Arc::new(table),
        instances: vec![FoliageInstance {
            id,
            root: [x, 0.0, -6.0],
            scale: 1.0,
            yaw_degrees: 0.0,
        }],
        max_proj_px: 1.0e6,
        hysteresis_px: 0.0,
        transition_band_px: (0.0, 0.0),
        colour_factor: [1.0; 4],
        roughness: 0.8,
        wind: [0.0, 0.0],
        casts_shadows: false,
    }
}

struct Store {
    _scratch: Scratch,
    assets: AssetStore,
    cas: Cas,
    original: Head,
}

fn cook() -> Store {
    let scratch = Scratch::new("cooked-draw-wp7-residency");
    let source = scratch.join("source");
    for folder in ["meshes", "textures", "volumes"] {
        fs::create_dir_all(source.join(folder)).expect("source folder");
    }
    demo::write_grid_gltf(&source.join("meshes"), "rock", 1, 0.0).expect("mesh");
    demo::write_grid_gltf(&source.join("meshes"), "row", 1, 0.1).expect("row mesh");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fauna/strip.thanim"),
        source.join("strip.thanim"),
    )
    .expect("skinned fixture");
    for (_, file, size, colour) in TEXTURES.iter().filter(|(_, file, ..)| !file.is_empty()) {
        demo::write_checker_png(&source.join("textures").join(file), *size, *colour)
            .expect("texture");
    }
    demo::write_cloud_volume(&source.join("volumes/cloud.tvol"), authored(VOLUME), 1)
        .expect("volume");
    let store = AssetStore::new(scratch.join("store"));
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: store.root().to_path_buf(),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook").failed, []);
    drop(cooker);
    let original = store.read_head().expect("HEAD").expect("published");
    let cas = Cas::open(store.root(), Durability::Process).expect("store");
    Store {
        _scratch: scratch,
        assets: store,
        cas,
        original,
    }
}

impl Store {
    /// The product `name` resolves to for `choice`, its bytes derived from the authored size.
    fn expected(&self, head: &Head, name: &str, choice: &[Profile]) -> (ContentHash, u64) {
        let manifest = self.assets.load_manifest(head).expect("manifest");
        let entry = manifest.resolve(name, choice).expect("resolved product");
        let product = Ktx2::open(self.assets.map(&entry.product).expect("mapped")).expect("ktx2");
        let size = authored(name);
        let depth = if product.is_3d() { size } else { 1 };
        let layers = product.array_layers().max(1);
        let levels = u32::try_from(product.levels().len()).expect("levels");
        // A full chain down to one texel, at the authored size.
        assert_eq!(levels, 32 - size.leading_zeros(), "{name}: full mip chain");
        assert_eq!(
            (product.levels()[0].width, product.levels()[0].height),
            (size, size),
            "{name}: authored extent"
        );
        let format = product.format();
        let (block_width, block_height) = format.block_dimensions();
        let block = u64::from(format.block_bytes());
        let bytes = (0..levels)
            .map(|level| {
                let side = (size >> level).max(1);
                let deep = (depth >> level).max(1);
                u64::from(side.div_ceil(block_width))
                    * u64::from(side.div_ceil(block_height))
                    * u64::from(deep)
                    * u64::from(layers)
                    * block
            })
            .sum();
        (entry.product, bytes)
    }

    fn publish(
        &self,
        generation: u64,
        edit: impl Fn(&thrum_asset::ManifestEntry<'_>) -> ManifestEdit,
    ) -> Head {
        demo::publish_edited(&self.cas, &self.original, generation, edit)
            .expect("edited publication")
    }
}

fn config(store: &Path, opened: &thrum_test_support::Opened) -> CookedConfig {
    let mut config = CookedConfig::new(
        store.to_path_buf(),
        vec![
            MeshPlacement::new(MESH, BASE)
                .at([0.0, 0.0, -2.0])
                .on_ground()
                .detail_normal(DETAIL),
            // Two foliage batches share one mask, a third has its own, and a fourth's mask is
            // the rigid placement's base colour product.
            MeshPlacement::new(MESH, LEAF).foliage(FoliageBatch {
                wind_mask: MASK.into(),
                wind: [0.0, 0.0],
                cutout: false,
                instances: plants(0x7_0100, -1.5),
            }),
            MeshPlacement::new(MESH, LEAF).foliage(FoliageBatch {
                wind_mask: MASK.into(),
                wind: [0.0, 0.0],
                cutout: false,
                instances: plants(0x7_0200, -0.5),
            }),
            MeshPlacement::new(MESH, LEAF).foliage(FoliageBatch {
                wind_mask: MASK2.into(),
                wind: [0.0, 0.0],
                cutout: false,
                instances: plants(0x7_0300, 0.5),
            }),
            MeshPlacement::new(MESH, LEAF).foliage(FoliageBatch {
                wind_mask: BASE.into(),
                wind: [0.0, 0.0],
                cutout: false,
                instances: plants(0x7_0400, 1.5),
            }),
        ],
    );
    let rest = Arc::new(Mutex::new(AnimationSample::default()));
    config.skinned = vec![
        SkinnedPlacement::new(
            MeshPlacement::new("strip/skin", SKIN)
                .at([1.2, 0.0, -1.0])
                .detail_normal(DETAIL),
            "strip/skeleton",
            "strip/clip",
        )
        .driven_by(move |_| *rest.lock().expect("pose")),
    ];
    config.crown_impostors = vec![crown("near", 0x7_1000, -2.0), crown("far", 0x7_1001, 2.0)];
    config.volume = Some(VolumePlacement {
        name: VOLUME.into(),
        transform: glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::splat(2.0),
            glam::Quat::IDENTITY,
            glam::Vec3::new(-1.0, 2.0, -4.0),
        )
        .to_cols_array_2d(),
        extinction: 2.0,
        steps: 8,
        light_steps: 2,
    });
    // An unrelated lease is resident but bound by no draw.
    config.leased = vec![LeaseRequest {
        name: UNUSED.into(),
        dimension: wgpu::TextureDimension::D2,
    }];
    config.draw_path = CookedDrawPath::Direct;
    config.upload_budget = UPLOAD_BUDGET * 64;
    config.poll_interval = Duration::from_millis(1);
    let limit = opened.device.limits().max_storage_buffer_binding_size;
    config.rows = Some(
        CookedRows::from_store(&AssetStore::new(store), vec![ROW_MESH.to_owned()], limit)
            .expect("row")
            .with_base_colours(vec![Some(ROW.into())])
            .expect("row base colour"),
    );
    config
}

struct Running {
    host: FrameHost<World, Camera>,
    camera: Camera,
    stats: Arc<Mutex<CookedStats>>,
    lease: ProductLease,
}

fn host(opened: &thrum_test_support::Opened, mut cooked: CookedConfig) -> Running {
    let extent = [target::SIZE; 2];
    let facing = view([0.0, 2.0, 4.0], [0.0, 0.5, -2.0]);
    let camera = Camera(Arc::new(Mutex::new(facing)));
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = facing;
    let rows = cooked.rows.take().expect("rows");
    scene.instances = vec![InstanceRecord::identity(0, 0)];
    scene.materials = vec![MaterialRecord {
        base_rgba: [0.65, 0.8, 0.9, 1.0],
        ..Default::default()
    }];
    scene.meshes = Some(rows.selection(vec![SyntheticMeshChoice::Mesh(0)]));
    cooked.rows = Some(rows);
    let mut host = pollster::block_on(FrameHost::new(
        &opened.capabilities,
        &opened.queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(SurfaceProfile {
                format: wgpu::TextureFormat::Bgra8Unorm,
                extent,
            }),
        },
        World,
        camera.clone(),
        scene,
        1.0,
    ))
    .expect("host");
    let assets = CookedAssets::new(cooked).expect("assets");
    let stats = assets.stats();
    let lease = assets.lease();
    host.set_scene_contribution(Box::new(assets))
        .expect("attach");
    Running {
        host,
        camera,
        stats,
        lease,
    }
}

impl Running {
    fn stats(&self) -> std::sync::MutexGuard<'_, CookedStats> {
        self.stats.lock().expect("stats")
    }

    fn until(&mut self, what: &str, done: impl Fn(&CookedStats) -> bool) {
        wait::until(what, LIMIT * 3, || {
            draw_endpoint(&mut self.host).expect("submission");
            done(&self.stats()).then_some(())
        });
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            draw_endpoint(&mut self.host).expect("submission");
        }
    }
}

/// Expected bytes per distinct product for `head` under the live choice, with every role that
/// binds it, and the crown atlas pair's own bytes.
fn expected(
    fixture: &Store,
    head: &Head,
    choice: &[Profile],
    mask2: &str,
) -> (BTreeMap<ContentHash, (u64, Vec<&'static str>)>, u64) {
    let mut distinct: BTreeMap<ContentHash, (u64, Vec<&'static str>)> = BTreeMap::new();
    let roles: [(&'static str, &str); 13] = [
        ("rigid colour", BASE),
        ("rigid detail", DETAIL),
        ("skinned colour", SKIN),
        ("skinned detail", DETAIL),
        ("row colour", ROW),
        ("foliage colour", LEAF),
        ("shared mask", MASK),
        ("distinct mask", mask2),
        ("aliased mask", BASE),
        ("crown colour atlas", CROWN),
        ("crown data atlas", CROWN_DATA),
        ("volume", VOLUME),
        // Bound in both crown batches: listed again to show it counts once.
        ("second crown colour atlas", CROWN),
    ];
    for (role, name) in roles {
        let (hash, bytes) = fixture.expected(head, name, choice);
        distinct
            .entry(hash)
            .or_insert((bytes, Vec::new()))
            .1
            .push(role);
    }
    let atlas =
        fixture.expected(head, CROWN, choice).1 + fixture.expected(head, CROWN_DATA, choice).1;
    (distinct, atlas)
}

fn sum(distinct: &BTreeMap<ContentHash, (u64, Vec<&'static str>)>) -> u64 {
    DEFAULTS + distinct.values().map(|(bytes, _)| bytes).sum::<u64>()
}

/// The submitted total against independent sums, across culling, a discarded edit and a
/// replacement, on the device's preferred texture choice.
pub(super) fn draw_residency_matches_independent_sums_on_metal() {
    let Some(gpu) = gate("cooked draw residency") else {
        return;
    };
    let fixture = cook();
    let opened = open(&gpu, 1, true, wgpu::Features::empty());
    let mut running = host(&opened, config(fixture.assets.root(), &opened));
    let original = fixture.original;
    running.until("first generation drawn", |stats| {
        assert!(stats.errors.is_empty(), "{:?}", stats.errors);
        stats.drawn == Some(original.generation) && stats.foliage_draws.is_some()
    });
    running.frames(4);
    let choice = running
        .stats()
        .profile_choice
        .clone()
        .expect("live choice")
        .textures()
        .to_vec();
    let (distinct, atlas) = expected(&fixture, &original, &choice, MASK2);
    let total = sum(&distinct);
    let unused = fixture.expected(&original, UNUSED, &choice);
    eprintln!("residency: choice {choice:?}");
    for (hash, (bytes, roles)) in &distinct {
        eprintln!(
            "residency: {} {bytes} bytes bound as {roles:?}",
            &hash.to_hex()[..12]
        );
    }
    eprintln!(
        "residency: unused lease {} bytes excluded; expected total {total}",
        unused.1
    );
    {
        let stats = running.stats();
        // The draws really bind what the expectation names.
        assert_eq!(
            stats.drawn_placements[0].base_colour,
            fixture.expected(&original, BASE, &choice).0
        );
        let lent = running.lease.offered().expect("offered leases");
        let named = |name: &str| {
            lent.products
                .iter()
                .find(|product| product.name == name)
                .map(|product| product.hash)
        };
        for name in [MASK, MASK2, BASE, CROWN, CROWN_DATA, UNUSED] {
            assert_eq!(
                named(name),
                Some(fixture.expected(&original, name, &choice).0),
                "{name} lease"
            );
        }
        let draws = stats.foliage_draws.as_ref().expect("foliage draws");
        assert!(draws.forward >= 4 && draws.impostor_draws >= 1, "{draws:?}");
        assert_eq!(draws.resident_atlas_bytes, atlas, "crown atlas breakdown");
        assert!(stats.indexed_direct_draws >= 1);
        assert_eq!(
            stats.draw_residency.sampled_textures, total,
            "submitted total"
        );
        eprintln!(
            "residency: generation {} drawn: total {} = expected {total}; atlas breakdown {atlas}; {} forward foliage, {} impostor and {} rigid draws",
            original.generation,
            stats.draw_residency.sampled_textures,
            draws.forward,
            draws.impostor_draws,
            stats.indexed_direct_draws
        );
    }

    // Culling: everything leaves the main view; the bound set and its total do not change.
    *running.camera.0.lock().expect("camera") = view([0.0, 2.0, 4.0], [0.0, 2.0, 30.0]);
    running.frames(6);
    {
        let stats = running.stats();
        let draws = stats.foliage_draws.as_ref().expect("foliage draws");
        assert_eq!(
            (
                stats.indexed_direct_draws,
                draws.forward,
                draws.impostor_draws
            ),
            (0, 0, 0),
            "everything culled"
        );
        assert_eq!(stats.draw_residency.sampled_textures, total, "culled total");
        eprintln!("residency: culled frames keep {total}");
    }
    *running.camera.0.lock().expect("camera") = view([0.0, 2.0, 4.0], [0.0, 0.5, -2.0]);

    // A discarded edit: a publication missing the distinct mask fails and keeps the drawn total.
    let failing = fixture.publish(original.generation + 1, |entry| {
        if entry.name == MASK2 {
            ManifestEdit::Drop
        } else {
            ManifestEdit::Keep
        }
    });
    let prefix = format!("generation {}: ", failing.generation);
    running.until("discarded edit", |stats| {
        stats.errors.iter().any(|error| error.starts_with(&prefix))
    });
    running.frames(4);
    {
        let stats = running.stats();
        assert_eq!(stats.drawn, Some(original.generation));
        assert_eq!(
            stats.draw_residency.sampled_textures, total,
            "discarded edit total"
        );
        eprintln!(
            "residency: discarded generation {} keeps {total}",
            failing.generation
        );
    }

    // A replacement: the distinct mask becomes the smaller product. Its old bytes leave once.
    let small = fixture.expected(&original, SMALL, &choice);
    let replacement = fixture.publish(failing.generation + 1, |entry| {
        if entry.name == MASK2 {
            let manifest = fixture.assets.load_manifest(&original).expect("manifest");
            let swapped = manifest
                .resolve(SMALL, &[entry.profile])
                .expect("small variant");
            ManifestEdit::Replace(
                fs::read(fixture.assets.product_path(&swapped.product)).expect("small bytes"),
            )
        } else {
            ManifestEdit::Keep
        }
    });
    running.until("replacement drawn", |stats| {
        stats.drawn == Some(replacement.generation)
    });
    running.frames(4);
    let old_mask = fixture.expected(&original, MASK2, &choice).1;
    let replaced = total - old_mask + small.1;
    // The replacement's bytes from its own manifest, the mask now at the small product's size.
    let replaced_independent: u64 = {
        let mut distinct = expected(&fixture, &replacement, &choice, BASE).0;
        // `BASE` stood in for the replaced mask above; add the swapped product's own bytes.
        distinct.insert(small.0, (small.1, vec!["distinct mask"]));
        sum(&distinct)
    };
    let stats = running.stats();
    assert_eq!(replaced, replaced_independent);
    assert_eq!(
        stats.draw_residency.sampled_textures, replaced,
        "replacement total"
    );
    assert!(
        stats.errors.iter().all(|error| error.starts_with(&prefix)),
        "{:?}",
        stats.errors
    );
    eprintln!(
        "residency: replacement generation {} total {} = {total} - {old_mask} + {}",
        replacement.generation, stats.draw_residency.sampled_textures, small.1
    );
}
