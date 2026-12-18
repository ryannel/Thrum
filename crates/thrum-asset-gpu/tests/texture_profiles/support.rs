//! A small cooked store with every texture reader, devices opened through the engine recipe and
//! a host whose cooked contribution, lease and entity row can be observed.

use std::{
    collections::HashSet,
    fs,
    future::{Future, ready},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::static_scene::{Source, World};
use thrum_asset::{
    AssetError, AssetStore, ContentHash, DevClient, Fetch, FetchReply, Head, ProductBytes,
    Profile, ProfileChoice, RemoteGeneration,
};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedSource, CookedStats, LeaseRequest,
    MeshPlacement, ProductLease, RemoteFeed, draw_endpoint, rows::CookedRows,
};
use thrum_cook::{Cas, CookConfig, Cooker, Durability, Quality, demo};
use thrum_render::{
    abi::{InstanceRecord, MaterialRecord},
    capabilities::{DeviceProfile, DeviceRecipe, DeviceRestriction},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameHost},
    synthetic::{SyntheticMeshChoice, SyntheticScene, SyntheticView},
};
use thrum_test_support::{Gpu, Opened, Scratch, target, wait};

pub(super) const MESH: &str = "meshes/rock";
pub(super) const ROW_MESH: &str = "meshes/row";
pub(super) const BASE: &str = "textures/base";
pub(super) const DETAIL: &str = "textures/detail";
pub(super) const ROW: &str = "textures/row";
pub(super) const LEAF: &str = "textures/leaf";
pub(super) const UPLOAD_BUDGET: u64 = 16 * 1024;
pub(super) const LIMIT: Duration = Duration::from_secs(10);

pub(super) type Host = FrameHost<World, Source>;

/// One cook of every reader's products in all three profiles.
pub(super) struct Fixture {
    _scratch: Scratch,
    pub(super) store: AssetStore,
    pub(super) cas: Cas,
    pub(super) original: Head,
    pub(super) tampered: Tampered,
    next: u64,
}

impl Fixture {
    pub(super) fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        let source = scratch.join("source");
        fs::create_dir_all(source.join("meshes")).expect("mesh directory");
        fs::create_dir_all(source.join("textures")).expect("texture directory");
        demo::write_grid_gltf(&source.join("meshes"), "rock", 1, 0.0).expect("mesh");
        demo::write_grid_gltf(&source.join("meshes"), "row", 1, 0.1).expect("row mesh");
        for (file, colour) in [
            ("base.png", [220, 49, 25]),
            ("detail.linear.png", [148, 112, 253]),
            ("row.png", [40, 180, 90]),
            ("leaf.png", [30, 90, 200]),
        ] {
            demo::write_checker_png(&source.join("textures").join(file), 64, colour)
                .expect("texture");
        }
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
        Self {
            _scratch: scratch,
            store,
            cas,
            original,
            tampered: Tampered::default(),
            next: original.generation + 1,
        }
    }

    /// Publish the original manifest without the named variants (`None`: every variant of the
    /// name) as the next generation.
    pub(super) fn publish_without(&mut self, removed: &[(&str, Option<Profile>)]) -> Head {
        let manifest = self.store.map(&self.original.manifest).expect("manifest");
        let bytes = without_records(&manifest, self.next, removed);
        self.publish_manifest(&bytes)
    }

    /// Publish the original manifest with `name`'s `profile` product replaced by `bytes`.
    pub(super) fn publish_replaced(&mut self, name: &str, profile: Profile, bytes: &[u8]) -> Head {
        let hash = self.cas.put(bytes).expect("replacement product");
        let manifest = self.store.map(&self.original.manifest).expect("manifest");
        let mut manifest = without_records(&manifest, self.next, &[]);
        let index = records(&manifest)
            .position(|(record_name, record_profile, _)| {
                record_name == name && record_profile == profile
            })
            .expect("record to replace");
        let offset = entries_offset(&manifest) + index * RECORD;
        manifest[offset + 8..offset + 40].copy_from_slice(hash.as_bytes());
        manifest[offset + 40..offset + 48].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
        self.publish_manifest(&manifest)
    }

    /// Publish the original products again as the next generation.
    pub(super) fn republish(&mut self) -> Head {
        self.publish_without(&[])
    }

    fn publish_manifest(&mut self, bytes: &[u8]) -> Head {
        let head = Head {
            generation: self.next,
            manifest: self.cas.put(bytes).expect("manifest"),
            ..self.original
        };
        self.store.load_manifest(&head).expect("valid manifest");
        self.cas.publish(&head).expect("publish");
        self.next += 1;
        head
    }

    pub(super) fn hash(&self, head: Head, name: &str, profiles: &[Profile]) -> Option<ContentHash> {
        self.store
            .load_manifest(&head)
            .expect("manifest")
            .resolve(name, profiles)
            .map(|entry| entry.product)
    }

    pub(super) fn client(&self) -> DevClient<Served> {
        DevClient::new(
            Served(self.store.clone(), Arc::clone(&self.tampered)),
            "https://fixture.test",
        )
        .expect("client")
    }
}

const HEADER: usize = 64;
const SECTION: usize = 32;
const RECORD: usize = 64;

fn section(manifest: &[u8], tag: &[u8; 4]) -> (usize, usize) {
    let count = u32::from_le_bytes(manifest[12..16].try_into().expect("count")) as usize;
    (0..count)
        .map(|index| &manifest[HEADER + index * SECTION..HEADER + (index + 1) * SECTION])
        .find(|section| &section[..4] == tag)
        .map(|section| {
            let offset = u64::from_le_bytes(section[8..16].try_into().expect("offset"));
            let count = u64::from_le_bytes(section[16..24].try_into().expect("count"));
            (offset as usize, count as usize)
        })
        .expect("manifest section")
}

fn entries_offset(manifest: &[u8]) -> usize {
    section(manifest, b"ENTR").0
}

/// Each record's name, profile and byte range, in manifest order.
fn records(manifest: &[u8]) -> impl Iterator<Item = (String, Profile, usize)> + '_ {
    let (offset, count) = section(manifest, b"ENTR");
    let (strings, _) = section(manifest, b"STRS");
    (0..count).map(move |index| {
        let record = &manifest[offset + index * RECORD..offset + (index + 1) * RECORD];
        let name_offset = u32::from_le_bytes(record[48..52].try_into().expect("name")) as usize;
        let name_len = u16::from_le_bytes(record[52..54].try_into().expect("len")) as usize;
        let name = String::from_utf8(
            manifest[strings + name_offset..strings + name_offset + name_len].to_vec(),
        )
        .expect("name");
        (name, Profile::from_code(record[55]).expect("profile"), offset + index * RECORD)
    })
}

/// The manifest at `generation` with the removed records taken out of its entry section.
fn without_records(manifest: &[u8], generation: u64, removed: &[(&str, Option<Profile>)]) -> Vec<u8> {
    let kept: Vec<Vec<u8>> = records(manifest)
        .filter(|(name, profile, _)| {
            !removed
                .iter()
                .any(|(gone, only)| gone == name && only.is_none_or(|only| only == *profile))
        })
        .map(|(_, _, offset)| manifest[offset..offset + RECORD].to_vec())
        .collect();
    let mut out = manifest.to_vec();
    let (offset, _) = section(manifest, b"ENTR");
    let count_field = (0..)
        .map(|index| HEADER + index * SECTION)
        .find(|start| &manifest[*start..*start + 4] == b"ENTR")
        .expect("entry section")
        + 16;
    out[count_field..count_field + 8].copy_from_slice(&(kept.len() as u64).to_le_bytes());
    for (index, record) in kept.iter().enumerate() {
        out[offset + index * RECORD..offset + (index + 1) * RECORD].copy_from_slice(record);
    }
    let (meta, _) = section(manifest, b"META");
    out[meta..meta + 8].copy_from_slice(&generation.to_le_bytes());
    out[meta + 8..meta + 12].copy_from_slice(&(kept.len() as u32).to_le_bytes());
    out
}

/// The dev server, answering from the store's files.
pub(super) struct Served(pub(super) AssetStore, pub(super) Tampered);

/// Products the server answers with altered bytes.
pub(super) type Tampered = Arc<Mutex<HashSet<ContentHash>>>;

impl Fetch for Served {
    fn get(&self, url: &str) -> impl Future<Output = Result<FetchReply, AssetError>> + use<> {
        let mut tampered = false;
        let path = if let Some(hash) = url.split_once("/cas/").map(|(_, hash)| hash) {
            let hash = ContentHash::from_hex(hash).expect("content address");
            tampered = self.1.lock().expect("tampered").contains(&hash);
            self.0.product_path(&hash)
        } else {
            self.0.head_path()
        };
        let mut bytes = fs::read(path).expect("served bytes");
        if tampered {
            bytes[0] ^= 0xff;
        }
        ready(Ok(FetchReply {
            status: 200,
            body: ProductBytes::copy_from(&bytes),
        }))
    }
}

pub(super) fn poll(client: &mut DevClient<Served>) -> RemoteGeneration {
    pollster::block_on(client.poll())
        .expect("verified fetch")
        .expect("a publication")
}

/// Admit the Metal adapter.
pub(super) fn gate(test: &str) -> Option<Gpu> {
    thrum_test_support::gpu(test, Some(wgpu::Backend::Metal))
}

/// A device as the browser shell requests it: portable, optionally opted into compression,
/// with `removed` compression families taken away.
pub(super) fn open(
    gpu: &Gpu,
    generation: u64,
    compressed_textures: bool,
    removed: wgpu::Features,
) -> Opened {
    let restriction = DeviceRestriction {
        remove_features: removed,
        ..Default::default()
    };
    recipe_open(
        gpu,
        &DeviceRecipe {
            profile: DeviceProfile::Portable,
            generation,
            restriction: Some(&restriction),
            compressed_textures,
            ..Default::default()
        },
    )
}

pub(super) fn recipe_open(gpu: &Gpu, recipe: &DeviceRecipe<'_>) -> Opened {
    let fresh = gpu.fresh_adapter();
    let mut admitted = Some(fresh.adapter.clone());
    let opened = pollster::block_on(recipe.open_from(
        async || match admitted.take() {
            Some(adapter) => Ok(adapter),
            None => {
                fresh
                    .instance
                    .request_adapter(&wgpu::RequestAdapterOptions::default())
                    .await
            }
        },
        |_| {},
        |_| {},
    ))
    .expect("recipe device");
    Opened {
        gpu: fresh,
        device: opened.device,
        queue: opened.queue,
        capabilities: opened.capabilities,
    }
}

pub(super) fn choice(opened: &Opened, preference: Option<&[Profile]>) -> ProfileChoice {
    thrum_asset_gpu::profile_choice(
        opened.capabilities.generation(),
        opened.device.features(),
        preference,
    )
}

/// Readers of every texture kind: a placement with base colour and detail, a lease and,
/// optionally, an entity row with an authored base colour.
pub(super) fn config(source: CookedSource, preference: Option<&[Profile]>) -> CookedConfig {
    let mut config = CookedConfig::new(
        source,
        vec![
            MeshPlacement::new(MESH, BASE)
                .at([0.0, 0.0, 0.0])
                .on_ground()
                .detail_normal(DETAIL),
        ],
    );
    config.draw_path = CookedDrawPath::Direct;
    config.upload_budget = UPLOAD_BUDGET;
    config.poll_interval = Duration::from_millis(1);
    config.texture_preference = preference.map(<[Profile]>::to_vec);
    config.leased = vec![LeaseRequest {
        name: LEAF.into(),
        dimension: wgpu::TextureDimension::D2,
    }];
    config
}

pub(super) struct Running {
    pub(super) host: Host,
    pub(super) stats: Arc<Mutex<CookedStats>>,
    pub(super) lease: ProductLease,
}

/// A host drawing `cooked`, with `rows` (when given) as its one entity row.
pub(super) fn host(opened: &Opened, mut cooked: CookedConfig, rows: Option<CookedRows>) -> Running {
    let extent = [target::SIZE; 2];
    let view = SyntheticView::perspective(
        [0.4, 1.7, 5.0],
        [0.0, 0.75, 0.0],
        [0.0, 1.0, 0.0],
        0.92,
        1.0,
        0.1,
        30.0,
    )
    .expect("camera");
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = view;
    if let Some(rows) = rows {
        scene.instances = vec![InstanceRecord::identity(0, 0)];
        scene.materials = vec![MaterialRecord {
            base_rgba: [0.65, 0.8, 0.9, 1.0],
            ..Default::default()
        }];
        scene.meshes = Some(rows.selection(vec![SyntheticMeshChoice::Mesh(0)]));
        cooked.rows = Some(rows);
    } else {
        scene.instances[0].deactivate();
    }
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
        Source(view),
        scene,
        1.0,
    ))
    .expect("host");
    let assets = CookedAssets::new(cooked).expect("assets");
    let stats = assets.stats();
    let lease = assets.lease();
    host.set_scene_contribution(Box::new(assets))
        .expect("attach");
    Running { host, stats, lease }
}

/// The entity row reading `ROW` from the source's current publication.
pub(super) fn rows(opened: &Opened, source: &CookedSource) -> CookedRows {
    let limit = opened.device.limits().max_storage_buffer_binding_size;
    let names = vec![ROW_MESH.to_owned()];
    match source {
        CookedSource::Store(store) => CookedRows::from_store(&AssetStore::new(store), names, limit),
        CookedSource::Remote(feed) => {
            CookedRows::from_generation(&feed.generation().expect("fetched"), names, limit)
        }
    }
    .expect("row")
    .with_base_colours(vec![Some(ROW.into())])
    .expect("row base colour")
}

impl Running {
    pub(super) fn stats(&self) -> std::sync::MutexGuard<'_, CookedStats> {
        self.stats.lock().expect("stats")
    }

    /// Draw until the device generation draws publication `generation`.
    pub(super) fn until_drawn(&mut self, device: u64, generation: u64) {
        wait::until("drawn on the device", LIMIT, || {
            draw_endpoint(&mut self.host).expect("submission");
            let stats = self.stats();
            assert!(
                stats.errors.is_empty(),
                "no loader failure: {:?}",
                stats.errors
            );
            (stats.drawn_device_generation == Some(device) && stats.drawn == Some(generation))
                .then_some(())
        });
    }

    /// Draw until the loader reports a failure for `generation`, and return its text.
    pub(super) fn until_failed(&mut self, generation: u64) -> String {
        let prefix = format!("generation {generation}: ");
        wait::until("loader failure", LIMIT, || {
            draw_endpoint(&mut self.host).expect("submission");
            self.stats()
                .errors
                .iter()
                .find_map(|error| error.strip_prefix(&prefix).map(str::to_owned))
        })
    }

    /// Draw until `generation` is drawn on `device`, after earlier refused publications.
    pub(super) fn until_drawn_after_failures(&mut self, device: u64, generation: u64) {
        wait::until("drawn after refusals", LIMIT, || {
            draw_endpoint(&mut self.host).expect("submission");
            let stats = self.stats();
            (stats.drawn_device_generation == Some(device) && stats.drawn == Some(generation))
                .then_some(())
        });
    }

    pub(super) fn frames(&mut self, count: usize) {
        for _ in 0..count {
            draw_endpoint(&mut self.host).expect("submission");
        }
    }
}

/// Hashes a generation holds.
pub(super) fn fetched(generation: &RemoteGeneration, candidates: &[ContentHash]) -> HashSet<ContentHash> {
    candidates
        .iter()
        .copied()
        .filter(|hash| generation.product(hash).is_some())
        .collect()
}

pub(super) fn store_path(fixture: &Fixture) -> PathBuf {
    fixture.store.root().to_path_buf()
}

pub(super) fn remote(generation: RemoteGeneration) -> (RemoteFeed, CookedSource) {
    let feed = RemoteFeed::new(generation);
    (feed.clone(), CookedSource::Remote(feed))
}
