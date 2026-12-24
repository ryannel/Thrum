//! Loader thread: watch `HEAD`, map and validate products, create destinations, stage bytes.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use thrum_asset::layout::VertexAttributes;
use thrum_asset::{
    AssetError, ContentHash, FontProduct, Head, Ktx2, Ktx2Format, ManifestEntry, MeshProduct,
    ProductBytes, ProductKind, Profile, RemoteGeneration, SheetProduct,
};
#[cfg(not(target_arch = "wasm32"))]
use thrum_asset::{AssetStore, HeadWatcher, Manifest};

#[cfg(not(target_arch = "wasm32"))]
use crate::CookedSource;
use crate::mesh_upload::MeshUpload;
use crate::skin::resident::Resident as SkinResident;
use thrum_animation::cloth::Garment;
use thrum_asset::animation::{Clip, ClothRig, LocomotionSet, Skeleton, Skin, SkinnedProduct};

type SkinHashes = Vec<ContentHash>;
#[cfg(not(target_arch = "wasm32"))]
use crate::staging::Progress;
use crate::staging::{Bytes, Filler, Records, StagedUpload, StagingPlan, StagingRing};
use crate::{CookedConfig, CookedStats, PlacementProducts, wgpu_format};

mod model;
mod placement;

pub(crate) use model::{ResidentMaterial, ResidentModel};
use placement::{DetailUpload, OpenedLook, OpenedPlacement};

/// Product bytes from a mapped store or a fetched generation.
#[derive(Clone, Copy)]
enum Source<'a> {
    #[cfg(not(target_arch = "wasm32"))]
    Store(&'a AssetStore, &'a Manifest),
    Remote(&'a RemoteGeneration),
}

impl<'a> Source<'a> {
    fn portable_hash(self, name: &str) -> Option<ContentHash> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Store(_, manifest) => manifest.resolve(name, &[Profile::Portable]),
            Self::Remote(generation) => generation.manifest().resolve(name, &[Profile::Portable]),
        }
        .map(|entry| entry.product)
    }
    fn resolve(self, name: &str, preferences: &[Profile]) -> Option<ManifestEntry<'a>> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Store(_, manifest) => manifest.resolve(name, preferences),
            Self::Remote(generation) => generation.resolve(name, preferences),
        }
    }

    fn map(self, hash: &ContentHash) -> Result<ProductBytes, AssetError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Store(store, _) => store.map(hash),
            Self::Remote(generation) => generation
                .product(hash)
                .ok_or(AssetError::Malformed("product not fetched")),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn store_manifest(store: &AssetStore, head: &Head) -> Result<Manifest, String> {
    store.load_manifest(head).map_err(|error| error.to_string())
}

impl GpuMesh {
    /// The attributes a draw reads: a model wearing its `own` materials may use texture coordinates
    /// that textures named by a caller do not.
    pub(crate) fn attributes_for(&self, own: bool) -> &wgpu::Buffer {
        match &self.material_attributes {
            Some(attributes) if own => attributes,
            _ => &self.attributes,
        }
    }
}

/// A mesh resident on the GPU, with one indexed draw per meshlet.
#[derive(Clone)]
pub(crate) struct GpuMesh {
    pub(crate) ray_mesh: Option<crate::ray_mesh::RayMesh>,
    pub(crate) mapped: bool,
    pub(crate) positions: wgpu::Buffer,
    pub(crate) attributes: wgpu::Buffer,
    /// The attributes a placement of the model's own materials draws with, when their texture
    /// coordinates are not those in `attributes`.
    pub(crate) material_attributes: Option<wgpu::Buffer>,
    /// Meshlet triangles expanded to global vertex indices, meshlet after meshlet.
    pub(crate) indices: wgpu::Buffer,
    /// Per meshlet: first index and index count.
    pub(crate) ranges: Option<wgpu::Buffer>,
    /// Per meshlet culling bounds.
    pub(crate) bounds: Option<wgpu::Buffer>,
    pub(crate) mesh_stage_streams: Option<[wgpu::Buffer; 3]>,
    pub(crate) mesh_stage_exclusion: Option<&'static str>,
    pub(crate) meshlet_count: u32,
    pub(crate) index_count: u32,
    pub(crate) caster_box: Option<(glam::Vec3, glam::Vec3)>,
    /// Points whose lowest one, once placed, is the mesh's lowest point: every vertex of a
    /// mesh of at most [`REST_VERTEX_LIMIT`] vertices, else the corners of `caster_box`.
    pub(crate) rest_points: Arc<[glam::Vec3]>,
}

/// Meshes up to this many vertices keep a CPU copy of their positions (at most 768 KiB) so a
/// resting placement touches the ground exactly; larger ones rest on their bounding box, which
/// can leave a turned mesh slightly above the ground.
pub(crate) const REST_VERTEX_LIMIT: usize = 65_536;

/// A sampled 2D texture or 3D volume.
pub(crate) struct GpuTexture {
    pub(crate) mapped: bool,
    pub(crate) texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) sheet: Option<Arc<SheetProduct>>,
    pub(crate) font: Option<Arc<FontProduct>>,
    pub(crate) bytes: u64,
    pub(crate) mean_linear_rgb: Option<[f32; 3]>,
}

/// What a scene asks of the store besides its placements. A set prepared for another demand is
/// prepared again from the same publication.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Demand {
    pub(crate) font_scale: u32,
    /// The models of [`CookedConfig::instances`] to hold, by index, in order.
    pub(crate) models: Arc<[usize]>,
}

/// Every product one publication draws.
#[derive(Clone)]
pub(crate) struct ResidentSet {
    pub(crate) rows: Vec<(
        ContentHash,
        thrum_render::synthetic::mesh_rows::MeshRowGeometry,
    )>,
    pub(crate) row_base_colours: Vec<Option<RowBaseColour>>,
    pub(crate) remote_generation: Option<Arc<RemoteGeneration>>,
    pub(crate) head: Head,
    pub(crate) demand: Demand,
    pub(crate) leased: Vec<(ContentHash, ContentHash, Profile, Arc<GpuTexture>)>,
    pub(crate) generation: u64,
    pub(crate) meshes: Vec<ResidentPlacement>,
    pub(crate) skins: Vec<ResidentSkin>,
    pub(crate) volume: Option<(ContentHash, Arc<GpuTexture>)>,
    pub(crate) texture_profile: Option<Profile>,
    pub(crate) volume_profile: Option<Profile>,
    pub(crate) staged_mesh_table_bytes: u64,
}

#[derive(Clone)]
pub(crate) struct ResidentSkin {
    hashes: SkinHashes,
    products: PlacementProducts,
    pub(crate) skin: Arc<SkinResident>,
    pub(crate) look: ResidentLook,
}

#[derive(Clone)]
pub(crate) struct ResidentPlacement {
    products: PlacementProducts,
    pub(crate) mesh: Arc<GpuMesh>,
    pub(crate) look: ResidentLook,
}

/// What a resident placement wears.
#[derive(Clone)]
pub(crate) enum ResidentLook {
    /// The textures its caller named.
    Named {
        base_colour: Arc<GpuTexture>,
        detail: Option<ResidentDetail>,
        occlusion: Option<ResidentDetail>,
    },
    /// The model's own materials.
    Model(ResidentModel),
}

impl ResidentLook {
    /// Every texture this look samples.
    pub(crate) fn textures(&self) -> impl Iterator<Item = &Arc<GpuTexture>> {
        let base = match self {
            Self::Named { base_colour, .. } => Some(base_colour),
            Self::Model(_) => None,
        };
        base.into_iter().chain(self.maps())
    }

    /// Every texture besides a caller's base colour.
    pub(crate) fn maps(&self) -> impl Iterator<Item = &Arc<GpuTexture>> {
        let (details, model) = match self {
            Self::Named {
                detail, occlusion, ..
            } => ([detail.as_ref(), occlusion.as_ref()], None),
            Self::Model(model) => ([None, None], Some(model)),
        };
        details
            .into_iter()
            .flatten()
            .map(|detail| &detail.texture)
            .chain(model.into_iter().flat_map(ResidentModel::textures))
    }

    fn colour_format(&self) -> wgpu::TextureFormat {
        match self {
            Self::Named { base_colour, .. } => base_colour.texture.format(),
            Self::Model(model) => model.colour_format(),
        }
    }

    /// Keep these textures for a later publication that names the same `products`.
    fn confirm(&self, products: &PlacementProducts, next: &mut Confirmed) {
        let mut keep = |hash: ContentHash, detail: &ResidentDetail| {
            next.textures.insert(hash, Arc::clone(&detail.texture));
            next.details.insert(hash, detail.clone());
        };
        match self {
            Self::Named {
                base_colour,
                detail,
                occlusion,
            } => {
                for (product, detail) in [
                    (products.detail_normal, detail),
                    (products.occlusion_texture, occlusion),
                ] {
                    if let (Some((hash, _)), Some(detail)) = (product, detail) {
                        keep(hash, detail);
                    }
                }
                next.textures
                    .insert(products.base_colour, Arc::clone(base_colour));
            }
            Self::Model(model) => {
                for (hash, map) in model.products() {
                    keep(*hash, map);
                }
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct ResidentDetail {
    pub(crate) texture: Arc<GpuTexture>,
    pub(crate) array_view: wgpu::TextureView,
}

#[derive(Clone)]
pub(crate) struct RowBaseColour {
    hash: ContentHash,
    opaque: ContentHash,
    pub(crate) texture: Arc<GpuTexture>,
    pub(crate) array_view: wgpu::TextureView,
    pub(crate) mean_linear_rgb: Option<[f32; 3]>,
}

impl ResidentSet {
    /// Retain the published raster resources when switching off ray demand.
    pub(crate) fn without_ray_meshes(&self) -> Self {
        let mut set = self.clone();
        let mut raster_meshes = HashMap::new();
        for placed in &mut set.meshes {
            let mesh = &mut placed.mesh;
            if mesh.ray_mesh.is_some() {
                *mesh = Arc::clone(raster_meshes.entry(Arc::as_ptr(mesh)).or_insert_with(|| {
                    Arc::new(GpuMesh {
                        ray_mesh: None,
                        ..(**mesh).clone()
                    })
                }));
            }
        }
        set
    }

    pub(crate) fn report_mesh_storage(&self, config: &CookedConfig, stats: &mut CookedStats) {
        stats.mesh_stage_exclusions.clear();
        stats.mesh_buffer_bytes = 0;
        stats.mesh_stage_bytes = 0;
        stats.mesh_stage_vertex_streams = 0;
        #[cfg(feature = "draw-probe")]
        stats.ray_mesh_storage.clear();
        let mut counted = HashSet::new();
        for (placed, placement) in self.meshes.iter().zip(config.held(&self.demand.models).0) {
            let mesh = &placed.mesh;
            if !counted.insert(Arc::as_ptr(mesh)) {
                continue;
            }
            #[cfg(feature = "draw-probe")]
            stats.ray_mesh_storage.push((
                placement.mesh.clone(),
                [
                    mesh.positions.usage(),
                    mesh.attributes.usage(),
                    mesh.indices.usage(),
                ],
                mesh.ray_mesh.is_some(),
            ));
            if let Some(reason) = mesh.mesh_stage_exclusion {
                stats
                    .mesh_stage_exclusions
                    .push((placement.mesh.clone(), reason));
            }
            let stage_bytes = mesh
                .mesh_stage_streams
                .iter()
                .flatten()
                .map(wgpu::Buffer::size)
                .sum::<u64>();
            stats.mesh_stage_bytes += stage_bytes;
            stats.mesh_stage_vertex_streams += [&mesh.positions, &mesh.attributes]
                .into_iter()
                .filter(|buffer| buffer.usage().contains(wgpu::BufferUsages::STORAGE))
                .count();
            stats.mesh_buffer_bytes += mesh.positions.size()
                + mesh.attributes.size()
                + mesh
                    .material_attributes
                    .as_ref()
                    .map_or(0, wgpu::Buffer::size)
                + mesh.indices.size()
                + mesh.ranges.as_ref().map_or(0, wgpu::Buffer::size)
                + mesh.bounds.as_ref().map_or(0, wgpu::Buffer::size)
                + stage_bytes;
        }
    }

    /// Every resident mesh, texture, volume and lease originated in a file mapping.
    pub(crate) fn all_mapped(&self) -> bool {
        self.meshes.iter().all(|placed| {
            placed.mesh.mapped && placed.look.textures().all(|texture| texture.mapped)
        }) && self.volume.as_ref().is_none_or(|(_, volume)| volume.mapped)
            && self.leased.iter().all(|(_, _, _, texture)| texture.mapped)
            && self
                .row_base_colours
                .iter()
                .flatten()
                .all(|binding| binding.texture.mapped)
    }

    /// Resident format of each placement's base colour, rigid then skinned, in placement order.
    pub(crate) fn base_colour_formats(&self) -> Vec<wgpu::TextureFormat> {
        let rigid = self.meshes.iter().map(|placed| &placed.look);
        let skinned = self.skins.iter().map(|skin| &skin.look);
        rigid
            .chain(skinned)
            .map(ResidentLook::colour_format)
            .collect()
    }

    /// Each entity row's base colour product and resident format, in row order.
    pub(crate) fn row_base_colour_report(&self) -> Vec<Option<(ContentHash, wgpu::TextureFormat)>> {
        self.row_base_colours
            .iter()
            .map(|binding| {
                binding
                    .as_ref()
                    .map(|binding| (binding.hash, binding.texture.texture.format()))
            })
            .collect()
    }

    /// Bytes of every distinct texture the set holds: what models wear, and what rows, sprites and
    /// fonts lease.
    pub(crate) fn texture_bytes(&self) -> u64 {
        let mut counted = HashSet::new();
        self.meshes
            .iter()
            .flat_map(|placed| placed.look.textures())
            .chain(self.skins.iter().flat_map(|skin| skin.look.textures()))
            .chain(self.leased.iter().map(|(_, _, _, texture)| texture))
            .chain(
                self.row_base_colours
                    .iter()
                    .flatten()
                    .map(|bound| &bound.texture),
            )
            .chain(self.volume.iter().map(|(_, volume)| volume))
            .filter(|texture| counted.insert(Arc::as_ptr(texture)))
            .map(|texture| texture.bytes)
            .sum()
    }

    /// Bytes of the distinct base-colour and detail textures the rigid placements sample.
    pub(crate) fn sampled_texture_bytes(&self) -> u64 {
        let mut counted = HashSet::new();
        self.meshes
            .iter()
            .flat_map(|placed| placed.look.textures())
            .filter(|texture| counted.insert(Arc::as_ptr(texture)))
            .map(|texture| texture.bytes)
            .sum()
    }

    pub(crate) fn report_placement_products(&self, stats: &mut CookedStats) {
        stats.drawn_placements.clear();
        stats
            .drawn_placements
            .extend(self.meshes.iter().map(|placed| placed.products));
        stats
            .drawn_placements
            .extend(self.skins.iter().map(|placed| placed.products));
        let mut counted = HashSet::new();
        stats.resident_detail_bytes = self
            .meshes
            .iter()
            .flat_map(|placed| placed.look.maps())
            .chain(self.skins.iter().flat_map(|placed| placed.look.maps()))
            .filter(|texture| counted.insert(Arc::as_ptr(texture)))
            .map(|texture| texture.bytes)
            .sum();
    }
}

/// A set whose destinations exist but whose bytes are still in staging.
pub(crate) struct PendingSet {
    /// Drawn generation whose resources this upload reuses.
    pub(crate) base_head: Option<Head>,
    pub(crate) base_demand: Demand,
    pub(crate) set: ResidentSet,
    pub(crate) upload: StagedUpload,
    pub(crate) head_seen: Instant,
    pub(crate) staged: Instant,
    /// Only the priority restore carries this ticket. Any terminal refusal releases its priority.
    pub(crate) restore: Option<RestoreAttempt>,
}

impl PendingSet {
    /// Whether it was planned against what is drawn now, whose resources it reuses.
    pub(crate) fn extends(&self, drawn: Option<&ResidentSet>) -> bool {
        self.base_head == drawn.map(|drawn| drawn.head)
            && self.base_demand == drawn.map_or_else(Demand::default, |drawn| drawn.demand.clone())
    }
}

/// One device's attempt to restore the previous device's drawn publication.
#[derive(Clone)]
pub(crate) struct RestoreAttempt {
    pub(crate) head: Head,
    refused: Arc<AtomicBool>,
}

impl RestoreAttempt {
    pub(crate) fn new(head: Head) -> Self {
        Self {
            head,
            refused: Arc::default(),
        }
    }

    pub(crate) fn refuse(&self) {
        self.refused.store(true, Ordering::Release);
    }

    pub(crate) fn refused(&self) -> bool {
        self.refused.load(Ordering::Acquire)
    }
}

/// Resources by product hash, only for sets the render thread has confirmed resident.
#[derive(Default)]
pub(crate) struct Confirmed {
    rows: HashMap<ContentHash, thrum_render::synthetic::mesh_rows::MeshRowGeometry>,
    pub(crate) head: Option<Head>,
    pub(crate) demand: Demand,
    fonts: HashMap<ContentHash, Arc<GpuTexture>>,
    row_base_colours: HashMap<ContentHash, RowBaseColour>,
    meshes: HashMap<ContentHash, Arc<GpuMesh>>,
    skins: HashMap<SkinHashes, Arc<SkinResident>>,
    textures: HashMap<ContentHash, Arc<GpuTexture>>,
    details: HashMap<ContentHash, ResidentDetail>,
}

pub(crate) struct Loader {
    pub(crate) ray_demand: bool,
    pub(crate) ray_hit_radiance_demand: bool,
    #[cfg(all(feature = "draw-probe", target_os = "macos"))]
    pub(crate) ray_build_probe: Option<thrum_render::synthetic::RayBuildProbe>,
    pub(crate) indirect: bool,
    pub(crate) mesh_stage_limits: Option<wgpu::Limits>,
    pub(crate) device: wgpu::Device,
    /// This device generation's bounded staging.
    pub(crate) ring: StagingRing,
    pub(crate) config: CookedConfig,
    /// The one profile choice of this device generation, shared with download clients.
    pub(crate) choice: thrum_asset::ProfileChoice,
    pub(crate) stats: Arc<Mutex<CookedStats>>,
}

/// Products a set needs, before upload.
struct Opened {
    leased: Vec<(ContentHash, ContentHash, Profile, Option<OpenedTexture>)>,
    meshes: Vec<OpenedPlacement>,
    details: HashMap<ContentHash, Option<Ktx2>>,
    volume: Option<(ContentHash, Option<OpenedTexture>)>,
}

enum OpenedTexture {
    Image(Ktx2),
    Sheet(Arc<SheetProduct>),
    Font(Arc<FontProduct>, Arc<SheetProduct>),
}

impl OpenedTexture {
    fn texture(&self) -> &Ktx2 {
        match self {
            Self::Image(texture) => texture,
            Self::Sheet(sheet) | Self::Font(_, sheet) => sheet.texture(),
        }
    }
}

/// Newest-value hand-over from the loader to the render thread.
#[derive(Default)]
pub(crate) struct Mailbox(Mutex<Option<Result<PendingSet, ()>>>);

impl Mailbox {
    /// Replace any untaken set; the superseded one (staging and destinations) drops here, on the
    /// loader thread, outside the lock.
    fn post(&self, set: PendingSet) {
        let superseded = self
            .0
            .lock()
            .map_or_else(|_| None, |mut slot| slot.replace(Ok(set)));
        drop(superseded);
    }

    /// Take the newest set without blocking; a contended slot is tried again next frame.
    pub(crate) fn take(&self) -> Option<Result<PendingSet, ()>> {
        self.0.try_lock().ok().and_then(|mut slot| slot.take())
    }

    fn refuse(&self) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(Err(()));
        }
    }
}

/// Apply a loader observation unless the loader was retired. Retirement ([`retire`]) sets `stop`
/// under the same lock, so a retired loader that finishes preparing after its replacement started
/// can never overwrite the replacement's observations.
fn report(stats: &Mutex<CookedStats>, stop: &AtomicBool, update: impl FnOnce(&mut CookedStats)) {
    if let Ok(mut stats) = stats.lock()
        && !stop.load(Ordering::Relaxed)
    {
        update(&mut stats);
    }
}

/// Retire a loader: after this returns it publishes no observation.
pub(crate) fn retire(stats: &Mutex<CookedStats>, stop: &AtomicBool) {
    let _guard = stats.lock();
    stop.store(true, Ordering::Relaxed);
}

impl Loader {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn run(
        self,
        mailbox: &Mailbox,
        resident: &Receiver<Arc<ResidentSet>>,
        stop: &AtomicBool,
        mut confirmed: Confirmed,
        mut restore: Option<RestoreAttempt>,
    ) {
        let CookedSource::Store(store) = &self.config.source else {
            return;
        };
        let mut watcher = HeadWatcher::new(AssetStore::new(store));
        let mut latest = None;
        let restore_seen = Instant::now();
        let mut demand = self.config.demand();
        // The newest posted upload still being filled. HEAD is polled between bounded fill
        // slices, so a newer publication supersedes it instead of waiting for it to finish.
        let mut filling: Option<Filler> = None;
        let mut restore_demand = None;
        let mut refused_restore = None;
        #[cfg(feature = "staging-probe")]
        let mut filling_publication = None;
        while !stop.load(Ordering::Relaxed) {
            let requested = self.config.demand();
            let mut prepare = requested != demand;
            demand = requested;
            while let Ok(set) = resident.try_recv() {
                confirmed = Self::confirm(&set);
                // A newer HEAD may have been prepared behind this publication while it
                // waited to switch. Replan against the resources that actually won.
                prepare = true;
            }
            let head = match self.config.pinned {
                Some(head) => Ok(latest.is_none().then_some(head)),
                None => watcher.poll(),
            };
            match head {
                Ok(Some(head)) => {
                    latest = Some((head, Instant::now()));
                    prepare = true;
                }
                Ok(None) => {}
                Err(error) => self.fail(stop, &error.to_string()),
            }
            if let Some(attempt) = &restore {
                if attempt.refused() {
                    refused_restore = Some(attempt.head);
                    restore = None;
                    // HEAD may already have advanced while the restore had priority.
                    prepare = true;
                } else if Some(attempt.head) == confirmed.head {
                    restore = None;
                } else {
                    // New HEADs cannot supersede the first complete frame on this device.
                    prepare = restore_demand.as_ref() != Some(&demand);
                }
            }
            if let Some((head, seen)) = restore
                .as_ref()
                .map(|attempt| (attempt.head, restore_seen))
                .or(latest)
                && prepare
                && Some(head) != refused_restore
                && (Some(head) != confirmed.head || demand != confirmed.demand)
            {
                if restore.is_some() {
                    restore_demand = Some(demand.clone());
                }
                let store = watcher.store();
                let prepared = store_manifest(store, &head).and_then(|manifest| {
                    self.prepare(Source::Store(store, &manifest), &head, &demand, &confirmed)
                });
                match prepared {
                    Ok((set, upload, filler)) => {
                        report(&self.stats, stop, |stats| {
                            stats.staged = Some(head.generation);
                        });
                        let pending = PendingSet {
                            base_head: confirmed.head,
                            base_demand: confirmed.demand.clone(),
                            set,
                            upload,
                            head_seen: seen,
                            staged: Instant::now(),
                            restore: restore.clone(),
                        };
                        mailbox.post(pending);
                        filling = Some(filler);
                        #[cfg(feature = "staging-probe")]
                        {
                            filling_publication =
                                Some((head.generation, confirmed.head.map(|base| base.generation)));
                        }
                    }
                    Err(error) => {
                        mailbox.refuse();
                        filling = None;
                        self.fail(stop, &format!("generation {}: {error}", head.generation));
                        if let Some(attempt) = &restore {
                            attempt.refuse();
                            continue;
                        }
                    }
                }
            }
            // Fill the bounded staging as the render thread frees it, for at most one poll
            // interval before looking at HEAD again.
            let Some(filler) = filling.as_mut() else {
                std::thread::park_timeout(self.config.poll_interval);
                continue;
            };
            let progress = filler.fill_until(stop, Instant::now() + self.config.poll_interval);
            // Done is reached after the final filled chunk is queued and its lock released.
            #[cfg(feature = "staging-probe")]
            if progress == Progress::Done {
                report(&self.stats, stop, |stats| {
                    stats.filled_staging = filling_publication;
                });
            }
            match progress {
                Progress::Waiting => {}
                Progress::Failed(reason) => {
                    self.fail(stop, &reason);
                    filling = None;
                    if let Some(attempt) = &restore {
                        attempt.refuse();
                    }
                }
                Progress::Done | Progress::Stopped => filling = None,
            }
        }
    }

    /// Prepare a fetched generation on this thread and post it, as the loader thread would.
    /// Products of `confirmed` (the drawn set) are reused rather than staged again. The caller
    /// fills the returned staging without waiting, as chunks free up.
    pub(crate) fn prepare_remote(
        &self,
        generation: &Arc<RemoteGeneration>,
        demand: &Demand,
        confirmed: &Confirmed,
        mailbox: &Mailbox,
        stop: &AtomicBool,
        restore: Option<RestoreAttempt>,
    ) -> Option<Filler> {
        let head = generation.head();
        if self.config.pinned.is_some_and(|pinned| pinned != head) {
            self.fail(
                stop,
                "fetched generation does not match the pinned publication",
            );
            return None;
        }
        let seen = Instant::now();
        match self.prepare(Source::Remote(generation), &head, demand, confirmed) {
            Ok((mut set, upload, filler)) => {
                if !set.row_base_colours.is_empty() || !set.skins.is_empty() {
                    set.remote_generation = Some(Arc::clone(generation));
                }
                report(&self.stats, stop, |stats| {
                    stats.staged = Some(head.generation);
                });
                mailbox.post(PendingSet {
                    base_head: confirmed.head,
                    base_demand: confirmed.demand.clone(),
                    set,
                    upload,
                    head_seen: seen,
                    staged: Instant::now(),
                    restore,
                });
                Some(filler)
            }
            Err(error) => {
                mailbox.refuse();
                self.fail(stop, &format!("generation {}: {error}", head.generation));
                if let Some(attempt) = restore {
                    attempt.refuse();
                }
                None
            }
        }
    }

    /// A typed refusal for a logical name no tried profile supplied. The loader's report keeps
    /// it, typed, beside the failure text.
    pub(crate) fn unavailable(
        &self,
        reader: &'static str,
        name: &str,
        attempts: &[Profile],
    ) -> AssetError {
        let unavailable = thrum_asset::Unavailable {
            reader,
            name: name.to_owned(),
            attempts: attempts.to_vec(),
        };
        if let Ok(mut stats) = self.stats.lock() {
            stats.unavailable = Some(unavailable.clone());
        }
        AssetError::Unavailable(unavailable)
    }

    /// Note a fetched generation refused because it was chosen for another device generation
    /// or another profile choice. It never publishes, and is not a loader failure.
    pub(crate) fn refuse_choice(&self, choice: Option<&thrum_asset::ProfileChoice>) {
        if let Ok(mut stats) = self.stats.lock() {
            stats
                .refused_choices
                .push(choice.map(thrum_asset::ProfileChoice::generation));
        }
    }

    /// Record a failure once: a repeating error (an unreadable HEAD polled every interval) is
    /// kept as one entry, and the list stays bounded.
    pub(crate) fn fail(&self, stop: &AtomicBool, reason: &str) {
        const MAX_ERRORS: usize = 64;
        report(&self.stats, stop, |stats| {
            if stats.errors.last().is_some_and(|last| last == reason) {
                return;
            }
            if stats.errors.len() == MAX_ERRORS {
                stats.errors.remove(0);
            }
            stats.errors.push(reason.to_owned());
            stats.failures += 1;
        });
    }

    /// Keep exactly the resources the newest resident set uses; older ones retire when the
    /// render thread drops its last reference after their final submission.
    pub(crate) fn confirm(set: &ResidentSet) -> Confirmed {
        let mut next = Confirmed {
            rows: set.rows.iter().cloned().collect(),
            head: Some(set.head),
            demand: set.demand.clone(),
            ..Confirmed::default()
        };
        for placed in &set.meshes {
            next.meshes
                .insert(placed.products.mesh, Arc::clone(&placed.mesh));
            placed.look.confirm(&placed.products, &mut next);
        }
        if let Some((hash, volume)) = &set.volume {
            next.textures.insert(*hash, Arc::clone(volume));
        }
        for placed in &set.skins {
            next.skins
                .insert(placed.hashes.clone(), Arc::clone(&placed.skin));
            placed.look.confirm(&placed.products, &mut next);
        }
        for binding in set.row_base_colours.iter().flatten() {
            next.textures
                .insert(binding.hash, Arc::clone(&binding.texture));
            next.row_base_colours.insert(binding.hash, binding.clone());
        }
        for (hash, _, _, texture) in &set.leased {
            let cache = if texture.font.is_some() {
                &mut next.fonts
            } else {
                &mut next.textures
            };
            cache.insert(*hash, Arc::clone(texture));
        }
        next
    }

    fn open_texture(
        &self,
        source: Source<'_>,
        confirmed: &Confirmed,
        hash: &ContentHash,
        kind: ProductKind,
    ) -> Result<Option<OpenedTexture>, AssetError> {
        let volume = kind == ProductKind::Volume;
        let sheet = kind == ProductKind::SpriteSheet;
        let wrong_kind = || AssetError::Malformed("texture dimension does not match its use");
        if let Some(texture) = confirmed.textures.get(hash) {
            let dimension = if volume {
                wgpu::TextureDimension::D3
            } else {
                wgpu::TextureDimension::D2
            };
            if texture.texture.dimension() != dimension || texture.sheet.is_some() != sheet {
                return Err(wrong_kind());
            }
            return Ok(None);
        }
        let bytes = source.map(hash)?;
        let opened = if sheet {
            OpenedTexture::Sheet(Arc::new(SheetProduct::open(bytes)?))
        } else {
            OpenedTexture::Image(Ktx2::open(bytes)?)
        };
        self.check_texture(opened.texture(), volume, sheet)?;
        Ok(Some(opened))
    }

    fn open_font(
        &self,
        source: Source<'_>,
        confirmed: &Confirmed,
        hash: &ContentHash,
        scale: u32,
    ) -> Result<Option<OpenedTexture>, AssetError> {
        let old = confirmed.fonts.get(hash);
        if let Some(texture) = old
            && (scale == confirmed.demand.font_scale
                || texture
                    .font
                    .as_ref()
                    .is_some_and(|font| font.sizes()[0].pixel == 1))
        {
            return Ok(None);
        }
        let font = old
            .and_then(|texture| texture.font.clone())
            .map_or_else(|| FontProduct::open(source.map(hash)?).map(Arc::new), Ok)?;
        let sheet_scale = if font.sizes()[0].pixel == 1 { 1 } else { scale };
        let sheet = font.sheet(sheet_scale).cloned().ok_or_else(|| {
            AssetError::Io(std::io::Error::other(format!(
                "font scale {scale} was not cooked"
            )))
        })?;
        let opened = OpenedTexture::Font(font, sheet);
        self.check_texture(opened.texture(), false, true)?;
        Ok(Some(opened))
    }

    fn check_texture(&self, product: &Ktx2, volume: bool, sheet: bool) -> Result<(), AssetError> {
        let wrong_kind = || AssetError::Malformed("texture dimension does not match its use");
        if product.is_3d() != volume || (!sheet && product.array_layers() > 1) {
            return Err(wrong_kind());
        }
        let base = product.levels()[0];
        let limits = self.device.limits();
        let limit = if volume {
            limits.max_texture_dimension_3d
        } else {
            limits.max_texture_dimension_2d
        };
        if base.width.max(base.height).max(base.depth) > limit {
            return Err(AssetError::UnsupportedTexture(
                "extent exceeds this device's texture limit",
            ));
        }
        if product.array_layers() > limits.max_texture_array_layers {
            return Err(AssetError::UnsupportedTexture(
                "sheet page count exceeds this device's texture array limit",
            ));
        }
        if !self
            .device
            .features()
            .contains(wgpu_format(product.format()).required_features())
        {
            return Err(AssetError::UnsupportedTexture(
                "format not enabled on this device",
            ));
        }
        Ok(())
    }

    fn open(
        &self,
        source: Source<'_>,
        demand: &Demand,
        confirmed: &Confirmed,
    ) -> Result<(Opened, Option<Profile>, Option<Profile>), AssetError> {
        let mut opened = Opened {
            leased: Vec::new(),
            meshes: Vec::new(),
            details: HashMap::new(),
            volume: None,
        };
        let mut texture_profile = None;
        let mut seen_meshes = HashSet::new();
        let mut seen_textures = HashSet::new();
        let pinned = self.config.pinned.is_some();
        for placement in self.config.held(&demand.models).0 {
            let mesh = source
                .resolve(&placement.mesh, &[Profile::Portable])
                .ok_or_else(|| self.unavailable("mesh", &placement.mesh, &[Profile::Portable]))?
                .product;
            if placement.own_materials {
                let product = MeshProduct::open(source.map(&mesh)?)?;
                let model = self
                    .open_model(
                        source,
                        &placement.mesh,
                        &product.materials()?,
                        product.submeshes(),
                        [product.indices().len(), product.meshlets().len()],
                        confirmed,
                        &mut opened.details,
                    )
                    .map_err(|error| named_failure("model", &placement.mesh, error))?;
                texture_profile = model.profile.or(texture_profile);
                let resident =
                    confirmed.meshes.contains_key(&mesh) || (pinned && !seen_meshes.insert(mesh));
                opened.meshes.push(OpenedPlacement {
                    products: PlacementProducts::of_model(mesh),
                    mesh: (!resident).then_some(product),
                    look: OpenedLook::Model(model),
                });
                continue;
            }
            let texture = source
                .resolve(&placement.texture, self.choice.textures())
                .ok_or_else(|| {
                    self.unavailable("base colour", &placement.texture, self.choice.textures())
                })?;
            texture_profile = Some(texture.profile);
            let mesh_product =
                if confirmed.meshes.contains_key(&mesh) || (pinned && !seen_meshes.insert(mesh)) {
                    None
                } else {
                    let product = MeshProduct::open(source.map(&mesh)?)?;
                    Some(product)
                };
            let texture_product = if pinned && !seen_textures.insert(texture.product) {
                None
            } else {
                self.open_texture(source, confirmed, &texture.product, ProductKind::Texture)?
            };
            let detail_normal = placement
                .detail_normal
                .as_deref()
                .map(|name| {
                    self.open_detail(source, name, confirmed, &mut opened.details)
                        .map_err(|error| named_failure("detail normal", name, error))
                })
                .transpose()?;
            let occlusion_texture = placement
                .occlusion_texture
                .as_deref()
                .map(|name| {
                    let details = &mut opened.details;
                    self.open_map(source, "occlusion", false, name, confirmed, details)
                        .map_err(|error| named_failure("occlusion texture", name, error))
                })
                .transpose()?;
            let mean_rgb = if self.ray_hit_radiance_demand {
                if let Some(existing) = confirmed.textures.get(&texture.product) {
                    existing.mean_linear_rgb
                } else {
                    let from_opened = texture_product
                        .as_ref()
                        .and_then(|opened| mean_linear_rgb_from_ktx(opened.texture()));
                    if from_opened.is_some() {
                        from_opened
                    } else if let Some(portable) =
                        source.resolve(&placement.texture, &[Profile::Portable])
                    {
                        Ktx2::open(source.map(&portable.product)?)
                            .ok()
                            .and_then(|ktx| mean_linear_rgb_from_ktx(&ktx))
                    } else {
                        None
                    }
                }
            } else {
                None
            };
            opened.meshes.push(OpenedPlacement {
                products: PlacementProducts {
                    mesh,
                    base_colour: texture.product,
                    detail_normal,
                    occlusion_texture,
                },
                mesh: mesh_product,
                look: OpenedLook::Named(texture_product, mean_rgb),
            });
        }
        let mut volume_profile = None;
        if let Some(placement) = &self.config.volume {
            let entry = source
                .resolve(&placement.name, self.choice.volumes())
                .ok_or_else(|| {
                    self.unavailable("volume", &placement.name, self.choice.volumes())
                })?;
            volume_profile = Some(entry.profile);
            let product =
                self.open_texture(source, confirmed, &entry.product, ProductKind::Volume)?;
            opened.volume = Some((entry.product, product));
        }
        for request in &self.config.leased {
            let kind = match request.dimension {
                wgpu::TextureDimension::D2 if self.config.font_leases.contains(&request.name) => {
                    ProductKind::Font
                }
                wgpu::TextureDimension::D2 if self.config.sheet_leases.contains(&request.name) => {
                    ProductKind::SpriteSheet
                }
                wgpu::TextureDimension::D2 => ProductKind::Texture,
                wgpu::TextureDimension::D3 => ProductKind::Volume,
                wgpu::TextureDimension::D1 => {
                    return Err(AssetError::UnsupportedTexture("leases require D2 or D3"));
                }
            };
            let profiles = if kind == ProductKind::Volume {
                self.choice.volumes()
            } else {
                self.choice.textures()
            };
            let entry = source
                .resolve(&request.name, profiles)
                .ok_or_else(|| self.unavailable("lease", &request.name, profiles))?;
            if entry.kind != kind {
                return Err(AssetError::Io(std::io::Error::other(format!(
                    "lease {}: expected {kind:?}, found {:?}",
                    request.name, entry.kind
                ))));
            }
            let product = if kind == ProductKind::Font {
                self.open_font(source, confirmed, &entry.product, demand.font_scale)
            } else {
                self.open_texture(source, confirmed, &entry.product, kind)
            }
            .map_err(|error| {
                AssetError::Io(std::io::Error::other(format!(
                    "lease {}: {error}",
                    request.name
                )))
            })?;
            let portable_hash = source.portable_hash(&request.name).ok_or_else(|| {
                self.unavailable(
                    "lease portable companion",
                    &request.name,
                    &[Profile::Portable],
                )
            })?;
            opened
                .leased
                .push((entry.product, portable_hash, entry.profile, product));
        }
        Ok((opened, texture_profile, volume_profile))
    }

    fn prepare(
        &self,
        source: Source<'_>,
        head: &Head,
        demand: &Demand,
        confirmed: &Confirmed,
    ) -> Result<(ResidentSet, StagedUpload, Filler), String> {
        let prepared = self.prepare_demand(source, head, demand, confirmed);
        if let Some(list) = &self.config.instances {
            list.refuse(prepared.is_err().then(|| Arc::clone(&demand.models)));
        }
        prepared
    }

    fn prepare_demand(
        &self,
        source: Source<'_>,
        head: &Head,
        demand: &Demand,
        confirmed: &Confirmed,
    ) -> Result<(ResidentSet, StagedUpload, Filler), String> {
        let (opened, texture_profile, volume_profile) = self
            .open(source, demand, confirmed)
            .map_err(|error| error.to_string())?;
        let mut plan = StagingPlan::new(
            #[cfg(all(feature = "draw-probe", target_os = "macos"))]
            self.ray_build_probe.clone(),
        );
        let mut set = ResidentSet {
            rows: Vec::new(),
            row_base_colours: Vec::new(),
            remote_generation: None,
            head: *head,
            demand: demand.clone(),
            leased: Vec::new(),
            generation: head.generation,
            meshes: Vec::new(),
            skins: Vec::new(),
            volume: None,
            texture_profile,
            volume_profile,
            staged_mesh_table_bytes: 0,
        };
        if let Some(rows) = &self.config.rows {
            let shown = rows
                .shown
                .lock()
                .map_or_else(|_| Vec::default(), |shown| shown.clone());
            let retained: HashMap<_, _> = shown.iter().cloned().collect();
            for (index, name) in rows.names.iter().enumerate() {
                let hash = source
                    .resolve(name, &[Profile::Portable])
                    .ok_or_else(|| {
                        self.unavailable("mesh row", name, &[Profile::Portable])
                            .to_string()
                    })?
                    .product;
                let geometry = if let Some((_, geometry)) =
                    shown.get(index).filter(|(previous, _)| *previous == hash)
                {
                    geometry.clone()
                } else if let Some(geometry) =
                    confirmed.rows.get(&hash).or_else(|| retained.get(&hash))
                {
                    geometry.clone()
                } else if let Some((_, geometry)) =
                    rows.initial.iter().find(|(initial, _)| *initial == hash)
                {
                    geometry.clone()
                } else {
                    let product = MeshProduct::open(
                        source
                            .map(&hash)
                            .map_err(|error| format!("mesh row {name}: {error}"))?,
                    )
                    .map_err(|error| format!("mesh row {name}: {error}"))?;
                    crate::rows::mesh_row(
                        &product,
                        self.device.limits().max_storage_buffer_binding_size,
                    )
                    .map_err(|error| format!("mesh row {name}: {error}"))?
                };
                set.rows.push((hash, geometry));
            }
        }
        let mut textures = HashMap::new();
        let mut details = DetailUpload::with_opened(opened.details);
        let (placements, skinned) = self.config.held(&demand.models);
        set.meshes = self.stage_placements(
            &mut plan,
            &placements,
            confirmed,
            opened.meshes,
            &mut details,
            &mut textures,
        )?;
        if let Some((hash, product)) = opened.volume {
            let volume =
                self.resident_texture(&mut plan, confirmed, &mut textures, hash, product, None)?;
            set.volume = Some((hash, volume));
        }
        // Reuse placement textures and repeated lease names within this publication too.
        for ((hash, portable_hash, profile, product), request) in
            opened.leased.into_iter().zip(&self.config.leased)
        {
            let texture = match product {
                Some(OpenedTexture::Font(_, _)) => {
                    Arc::new(self.stage_texture(&mut plan, product.ok_or("lost font")?))
                }
                Some(product) => textures
                    .get(&hash)
                    .cloned()
                    .unwrap_or_else(|| Arc::new(self.stage_texture(&mut plan, product))),
                None if self.config.font_leases.contains(&request.name) => {
                    Arc::clone(confirmed.fonts.get(&hash).ok_or("lost leased font")?)
                }
                None => Arc::clone(
                    textures
                        .get(&hash)
                        .or_else(|| confirmed.textures.get(&hash))
                        .ok_or("lost leased texture")?,
                ),
            };
            if texture.texture.dimension() != request.dimension {
                return Err(format!(
                    "lease {}: texture dimension does not match its use",
                    request.name
                ));
            }
            if texture.font.is_none() {
                textures.insert(hash, Arc::clone(&texture));
            }
            set.leased.push((hash, portable_hash, profile, texture));
        }
        if let Some(rows) = self
            .config
            .rows
            .as_ref()
            .filter(|rows| rows.has_base_colours())
        {
            let mut selected = HashMap::new();
            for name in &rows.base_colours {
                let binding = name
                    .as_ref()
                    .map(|name| {
                        self.row_base_colour(
                            source,
                            name,
                            confirmed,
                            &textures,
                            &mut selected,
                            &mut plan,
                        )
                        .map(|(binding, profile)| {
                            set.texture_profile.get_or_insert(profile);
                            binding
                        })
                        .map_err(|error| match error {
                            AssetError::Unavailable(unavailable) => unavailable.to_string(),
                            error => format!("row base colour {name}: {error}"),
                        })
                    })
                    .transpose()?;
                set.row_base_colours.push(binding);
            }
        }
        set.skins = self.prepare_skins(
            source,
            &skinned,
            confirmed,
            &mut textures,
            &mut details,
            &mut plan,
        )?;
        set.staged_mesh_table_bytes = plan.mesh_table_bytes;
        let (upload, filler) = plan.finish(&self.ring)?;
        Ok((set, upload, filler))
    }

    fn prepare_skins(
        &self,
        source: Source<'_>,
        skinned: &[&crate::SkinnedPlacement],
        confirmed: &Confirmed,
        textures: &mut HashMap<ContentHash, Arc<GpuTexture>>,
        details: &mut DetailUpload,
        plan: &mut StagingPlan,
    ) -> Result<Vec<ResidentSkin>, String> {
        let mut placements = Vec::with_capacity(skinned.len());
        let mut skins = HashMap::<SkinHashes, Arc<SkinResident>>::new();
        let hash = |name: &str, kind, profiles: &[Profile]| {
            let entry = source
                .resolve(name, profiles)
                .ok_or_else(|| self.unavailable("cooked skin", name, profiles).to_string())?;
            if entry.kind == kind {
                Ok(entry.product)
            } else {
                Err(format!(
                    "cooked skin {name}: expected {kind:?}, found {:?}",
                    entry.kind
                ))
            }
        };
        for placement in skinned {
            let portable = &[Profile::Portable];
            let mut hashes = Vec::with_capacity(3 + placement.extra_clips.len());
            hashes.push(hash(&placement.skeleton, ProductKind::Skeleton, portable)?);
            hashes.push(hash(&placement.geometry.mesh, ProductKind::Skin, portable)?);
            hashes.push(hash(&placement.clip, ProductKind::AnimationClip, portable)?);
            for extra in &placement.extra_clips {
                hashes.push(hash(extra, ProductKind::AnimationClip, portable)?);
            }
            let clips_end = hashes.len();
            let moved = placement.locomoted.as_ref().map(|locomoted| &locomoted.set);
            if let Some(set) = moved.or(placement.gaits.as_ref()) {
                hashes.push(hash(set, ProductKind::LocomotionSet, portable)?);
            }
            let cloths = hashes.len();
            for cloth in &placement.cloths {
                hashes.push(hash(cloth, ProductKind::ClothRig, portable)?);
            }
            let resident = if let Some(resident) =
                skins.get(&hashes).or_else(|| confirmed.skins.get(&hashes))
            {
                Arc::clone(resident)
            } else {
                let product = |h: &ContentHash| source.map(h);
                let assembled = (|| {
                    let skeleton = Skeleton::open(product(&hashes[0])?)?;
                    let skin = Skin::open(product(&hashes[1])?)?;
                    let mut clips = Vec::with_capacity(clips_end - 2);
                    for clip_hash in &hashes[2..clips_end] {
                        clips.push(Clip::open(product(clip_hash)?)?);
                    }
                    let garments = hashes[cloths..].iter().map(|cloth| {
                        let rig = ClothRig::open(product(cloth)?)?;
                        Garment::new(rig, &skeleton, &skin).map(Arc::new)
                    });
                    let garments = garments.collect::<Result<Vec<_>, _>>()?;
                    let locomotion = hashes[clips_end..cloths]
                        .first()
                        .map(|set| {
                            let set = Arc::new(LocomotionSet::open(product(set)?)?);
                            thrum_animation::Locomotion::new(set, &skeleton).map(Arc::new)
                        })
                        .transpose()?;
                    SkinnedProduct::with_clips(skeleton, skin, clips)
                        .map(|p| (p, locomotion, garments))
                })()
                .map_err(|error| error.to_string())?;
                let (assembled, locomotion, garments) = assembled;
                Arc::new(SkinResident::stage(
                    &self.device,
                    plan,
                    assembled,
                    locomotion,
                    garments,
                )?)
            };
            let (products, look) = self.prepare_skin_look(
                source,
                &placement.geometry,
                hashes[1],
                resident.product.skin(),
                confirmed,
                textures,
                details,
                plan,
            )?;
            skins.insert(hashes.clone(), Arc::clone(&resident));
            placements.push(ResidentSkin {
                hashes,
                products,
                skin: resident,
                look,
            });
        }
        Ok(placements)
    }

    /// Resolve and stage what one skinned placement wears.
    fn prepare_skin_look(
        &self,
        source: Source<'_>,
        geometry: &crate::MeshPlacement,
        mesh: ContentHash,
        skin: &Skin,
        confirmed: &Confirmed,
        textures: &mut HashMap<ContentHash, Arc<GpuTexture>>,
        details: &mut DetailUpload,
        plan: &mut StagingPlan,
    ) -> Result<(PlacementProducts, ResidentLook), String> {
        if geometry.own_materials {
            let model = skin
                .materials()
                .and_then(|table| {
                    self.open_model(
                        source,
                        // A moving model's skin shares the maps of its still mesh.
                        geometry
                            .mesh
                            .strip_suffix("#skin")
                            .unwrap_or(&geometry.mesh),
                        &table,
                        skin.submeshes(),
                        [skin.indices().len(), 0],
                        confirmed,
                        &mut details.opened,
                    )
                })
                .map_err(|error| named_failure("model", &geometry.mesh, error).to_string())?;
            let model = self.stage_model(plan, confirmed, textures, details, model)?;
            return Ok((
                PlacementProducts::of_model(mesh),
                ResidentLook::Model(model),
            ));
        }
        let profiles = self.choice.textures();
        let entry = source.resolve(&geometry.texture, profiles).ok_or_else(|| {
            self.unavailable("cooked skin", &geometry.texture, profiles)
                .to_string()
        })?;
        if entry.kind != ProductKind::Texture {
            return Err(format!(
                "cooked skin {}: expected {:?}, found {:?}",
                geometry.texture,
                ProductKind::Texture,
                entry.kind
            ));
        }
        let opened = if textures.contains_key(&entry.product) {
            None
        } else {
            self.open_texture(source, confirmed, &entry.product, ProductKind::Texture)
                .map_err(|error| error.to_string())?
        };
        let base_colour =
            self.resident_texture(plan, confirmed, textures, entry.product, opened, None)?;
        let detail_normal = geometry
            .detail_normal
            .as_deref()
            .map(|name| {
                self.open_detail(source, name, confirmed, &mut details.opened)
                    .map_err(|error| format!("detail normal {name}: {error}"))
            })
            .transpose()?;
        let detail = detail_normal
            .map(|(hash, _)| self.stage_detail(plan, confirmed, textures, details, hash))
            .transpose()?;
        let occlusion_texture = geometry
            .occlusion_texture
            .as_deref()
            .map(|name| {
                self.open_map(
                    source,
                    "occlusion",
                    false,
                    name,
                    confirmed,
                    &mut details.opened,
                )
                .map_err(|error| format!("occlusion texture {name}: {error}"))
            })
            .transpose()?;
        let occlusion = occlusion_texture
            .map(|(hash, _)| self.stage_detail(plan, confirmed, textures, details, hash))
            .transpose()?;
        Ok((
            PlacementProducts {
                mesh,
                base_colour: entry.product,
                detail_normal,
                occlusion_texture,
            },
            ResidentLook::Named {
                base_colour,
                detail,
                occlusion,
            },
        ))
    }

    fn row_base_colour(
        &self,
        source: Source<'_>,
        name: &str,
        confirmed: &Confirmed,
        textures: &HashMap<ContentHash, Arc<GpuTexture>>,
        selected: &mut HashMap<(ContentHash, ContentHash), RowBaseColour>,
        plan: &mut StagingPlan,
    ) -> Result<(RowBaseColour, Profile), AssetError> {
        let entry = source
            .resolve(name, self.choice.textures())
            .ok_or_else(|| self.unavailable("row base colour", name, self.choice.textures()))?;
        let portable = source
            .resolve(name, &[Profile::Portable])
            .ok_or_else(|| self.unavailable("row opacity companion", name, &[Profile::Portable]))?;
        if entry.kind != ProductKind::Texture || portable.kind != ProductKind::Texture {
            return Err(AssetError::Malformed("expected a 2D colour texture"));
        }
        let hash = entry.product;
        let opaque = portable.product;
        if let Some(binding) = selected.get(&(hash, opaque)).or_else(|| {
            confirmed
                .row_base_colours
                .get(&hash)
                .filter(|binding| binding.opaque == opaque)
        }) {
            return Ok((binding.clone(), entry.profile));
        }

        // All cooked profiles originate in the same RGBA mip chain. Check the
        // portable product's alpha, including when the sampled profile is compressed.
        let rgba = Ktx2::open(source.map(&opaque)?)?;
        if rgba.format() != Ktx2Format::Rgba8Srgb
            || rgba.is_3d()
            || rgba.array_layers() != 0
            || rgba.levels().iter().any(|mip| {
                rgba.level_data(mip)
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != 255)
            })
        {
            return Err(AssetError::UnsupportedTexture(
                "row base colour must be opaque sRGB",
            ));
        }
        let mean_linear_rgb = self
            .ray_hit_radiance_demand
            .then(|| mean_linear_rgb_from_ktx(&rgba))
            .flatten();
        let texture = if let Some(texture) = textures
            .get(&hash)
            .or_else(|| confirmed.textures.get(&hash))
        {
            Arc::clone(texture)
        } else {
            let opened = OpenedTexture::Image(if hash == opaque {
                rgba
            } else {
                Ktx2::open(source.map(&hash)?)?
            });
            self.check_texture(opened.texture(), false, false)?;
            Arc::new(self.stage_texture(plan, opened))
        };
        let gpu = &texture.texture;
        if gpu.dimension() != wgpu::TextureDimension::D2
            || gpu.depth_or_array_layers() != 1
            || texture.sheet.is_some()
            || !gpu.format().is_srgb()
            || gpu.mip_level_count() != gpu.width().max(gpu.height()).ilog2() + 1
        {
            return Err(AssetError::UnsupportedTexture(
                "row base colour requires a mipmapped 2D sRGB texture",
            ));
        }
        let array_view = gpu.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let binding = RowBaseColour {
            hash,
            opaque,
            texture,
            array_view,
            mean_linear_rgb,
        };
        selected.insert((hash, opaque), binding.clone());
        Ok((binding, entry.profile))
    }

    fn buffer(&self, label: &str, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (size as u64)
                .next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT)
                .max(16),
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn stage_mesh(
        &self,
        plan: &mut StagingPlan,
        mesh: &Arc<MeshProduct>,
    ) -> Result<GpuMesh, AssetError> {
        let tables = Arc::new(MeshUpload::new(Arc::clone(mesh))?);
        plan.mesh_table_bytes += tables.allocated_bytes() as u64;
        let part = |part| -> Arc<dyn Bytes> {
            Arc::new(MeshPart {
                mesh: Arc::clone(mesh),
                tables: Arc::clone(&tables),
                part,
            })
        };
        let (positions, attributes, indices, ranges, bounds) = (
            part(Part::Positions),
            part(Part::Attributes),
            part(Part::Indices),
            part(Part::Ranges),
            part(Part::Bounds),
        );
        let mesh_stage_exclusion = self
            .mesh_stage_limits
            .as_ref()
            .and_then(|limits| crate::mesh_stages::exclusion(mesh, limits));
        let stage_storage = self.mesh_stage_limits.is_some() && mesh_stage_exclusion.is_none();
        let meshlet_count = u32::try_from(mesh.meshlets().len()).unwrap_or(u32::MAX);
        // A main-view fallback can still draw indexed geometry whole when its indirect inputs
        // would themselves exceed the restricted device's limits.
        let indirect = self.indirect
            && self.mesh_stage_limits.as_ref().is_none_or(|limits| {
                let max_binding = limits
                    .max_storage_buffer_binding_size
                    .min(limits.max_buffer_size);
                [
                    bounds.bytes().len() as u64,
                    ranges.bytes().len() as u64,
                    u64::from(meshlet_count.max(1)) * crate::draw::DRAW_ARGS_BYTES,
                ]
                .into_iter()
                .all(|size| size.max(16) <= max_binding)
                    && meshlet_count.div_ceil(64) <= limits.max_compute_workgroups_per_dimension
            });
        let vertex_usage = wgpu::BufferUsages::VERTEX
            | if stage_storage {
                wgpu::BufferUsages::STORAGE
            } else {
                wgpu::BufferUsages::empty()
            };
        let mesh_stage_streams = stage_storage.then(|| {
            [
                ("cooked meshlet table", Part::MeshletTable),
                ("cooked meshlet vertices", Part::MeshletVertices),
                ("cooked meshlet triangles", Part::MeshletTriangles),
            ]
            .map(|(label, stream)| {
                let source = part(stream);
                let buffer = self.buffer(label, source.bytes().len(), wgpu::BufferUsages::STORAGE);
                plan.buffer(source, buffer.clone());
                buffer
            })
        });
        let index_count = u32::try_from(tables.indices().len()).unwrap_or(0);
        let ray_mesh = if self.ray_demand {
            crate::ray_mesh::RayMesh::new(
                &self.device,
                mesh.positions(),
                tables.indices(),
                self.ray_hit_radiance_demand,
            )?
        } else {
            None
        };
        let ray_usage = if ray_mesh.is_some() {
            wgpu::BufferUsages::BLAS_INPUT
        } else {
            wgpu::BufferUsages::empty()
        };
        let material_attributes = mesh.material_uvs().map(|uvs| {
            let attributes = mesh.attributes().iter().zip(uvs);
            let records: Vec<_> = attributes
                .map(|(&attributes, &uv)| VertexAttributes { uv, ..attributes })
                .collect();
            let records = Records(records);
            let buffer = self.buffer(
                "cooked material attributes",
                records.bytes().len(),
                wgpu::BufferUsages::VERTEX,
            );
            plan.buffer(Arc::new(records), buffer.clone());
            buffer
        });
        let gpu = GpuMesh {
            ray_mesh,
            mapped: mesh.is_mapped(),
            mesh_stage_streams,
            mesh_stage_exclusion,
            positions: self.buffer(
                "cooked positions",
                positions.bytes().len(),
                vertex_usage | ray_usage,
            ),
            attributes: self.buffer("cooked attributes", attributes.bytes().len(), vertex_usage),
            material_attributes,
            indices: self.buffer(
                "cooked meshlet indices",
                indices.bytes().len(),
                wgpu::BufferUsages::INDEX | ray_usage,
            ),
            ranges: indirect.then(|| {
                self.buffer(
                    "cooked meshlet ranges",
                    ranges.bytes().len(),
                    wgpu::BufferUsages::STORAGE,
                )
            }),
            bounds: (indirect || stage_storage).then(|| {
                self.buffer(
                    "cooked meshlet bounds",
                    bounds.bytes().len(),
                    wgpu::BufferUsages::STORAGE,
                )
            }),
            meshlet_count,
            index_count,
            caster_box: caster_box(mesh.positions()),
            rest_points: rest_points(mesh.positions()),
        };
        plan.buffer(positions, gpu.positions.clone());
        plan.buffer(attributes, gpu.attributes.clone());
        plan.buffer(indices, gpu.indices.clone());
        if let Some(buffer) = &gpu.ranges {
            plan.buffer(ranges, buffer.clone());
        }
        if let Some(buffer) = &gpu.bounds {
            plan.buffer(bounds, buffer.clone());
        }
        Ok(gpu)
    }

    fn stage_texture(&self, plan: &mut StagingPlan, opened: OpenedTexture) -> GpuTexture {
        let (product, sheet, font) = match opened {
            OpenedTexture::Image(product) => (Arc::new(product), None, None),
            OpenedTexture::Sheet(sheet) => (Arc::new(sheet.texture().clone()), Some(sheet), None),
            OpenedTexture::Font(font, sheet) => {
                (Arc::new(sheet.texture().clone()), Some(sheet), Some(font))
            }
        };
        let base = product.levels()[0];
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cooked texture"),
            size: wgpu::Extent3d {
                width: base.width,
                height: base.height,
                depth_or_array_layers: base.depth.max(product.array_layers()),
            },
            mip_level_count: u32::try_from(product.levels().len()).unwrap_or(1),
            sample_count: 1,
            dimension: if product.is_3d() {
                wgpu::TextureDimension::D3
            } else {
                wgpu::TextureDimension::D2
            },
            format: wgpu_format(product.format()),
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mapped = product.is_mapped();
        let dimension = sheet.as_ref().map(|_| wgpu::TextureViewDimension::D2Array);
        let bytes = product
            .levels()
            .iter()
            .map(|level| {
                product.format().level_bytes(
                    level.width,
                    level.height,
                    level.depth.max(product.array_layers()),
                )
            })
            .sum();
        let mean_linear_rgb = self
            .ray_hit_radiance_demand
            .then(|| mean_linear_rgb_from_ktx(&product))
            .flatten();
        plan.texture(product, texture.clone());
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension,
            ..Default::default()
        });
        GpuTexture {
            mapped,
            texture,
            view,
            sheet,
            font,
            bytes,
            mean_linear_rgb,
        }
    }
}

/// `error` with the binding it belongs to; an unavailable name already carries its own.
fn named_failure(what: &str, name: &str, error: AssetError) -> AssetError {
    match error {
        AssetError::Unavailable(_) => error,
        error => AssetError::Io(std::io::Error::other(format!("{what} {name}: {error}"))),
    }
}

pub(super) fn mean_linear_rgb_from_ktx(ktx: &Ktx2) -> Option<[f32; 3]> {
    let srgb = match ktx.format() {
        Ktx2Format::Rgba8Srgb => true,
        Ktx2Format::Rgba8Unorm => false,
        _ => return None,
    };
    let level = ktx.levels().last()?;
    let data = ktx.level_data(level);
    let pixels = data.as_chunks::<4>().0;
    if pixels.is_empty() {
        return None;
    }
    let mut sum = [0.0f64; 3];
    for pixel in pixels {
        for channel in 0..3 {
            let v = f64::from(pixel[channel]) / 255.0;
            sum[channel] += if srgb { srgb_to_linear(v) } else { v };
        }
    }
    let count = pixels.len() as f64;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "mean linear RGB channels lie in [0, 1] and fit f32"
    )]
    Some([
        (sum[0] / count) as f32,
        (sum[1] / count) as f32,
        (sum[2] / count) as f32,
    ])
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn rest_points(positions: &[[f32; 3]]) -> Arc<[glam::Vec3]> {
    if positions.len() <= REST_VERTEX_LIMIT {
        let points: Arc<[glam::Vec3]> = positions
            .iter()
            .map(|&p| glam::Vec3::from_array(p))
            .collect();
        if points.iter().all(|point| point.is_finite()) {
            return points;
        }
    }
    caster_box(positions).map_or_else(
        || Arc::from([]),
        |(min, max)| {
            (0..8)
                .map(|corner| {
                    glam::Vec3::new(
                        if corner & 1 == 0 { min.x } else { max.x },
                        if corner & 2 == 0 { min.y } else { max.y },
                        if corner & 4 == 0 { min.z } else { max.z },
                    )
                })
                .collect()
        },
    )
}

fn caster_box(positions: &[[f32; 3]]) -> Option<(glam::Vec3, glam::Vec3)> {
    let mut min = glam::Vec3::from_array(*positions.first()?);
    let mut max = min;
    for &position in positions {
        let position = glam::Vec3::from_array(position);
        if !position.is_finite() {
            return None;
        }
        min = min.min(position);
        max = max.max(position);
    }
    Some((min, max))
}

/// Which array of a mesh a staged buffer reads.
#[derive(Clone, Copy)]
enum Part {
    Positions,
    Attributes,
    Indices,
    Ranges,
    Bounds,
    MeshletTable,
    MeshletVertices,
    MeshletTriangles,
}

/// One staged array of a mesh: the product's own bytes, or its expanded meshlet tables.
struct MeshPart {
    mesh: Arc<MeshProduct>,
    tables: Arc<MeshUpload>,
    part: Part,
}

impl Bytes for MeshPart {
    fn bytes(&self) -> &[u8] {
        match self.part {
            Part::Positions => bytemuck::cast_slice(self.mesh.positions()),
            Part::Attributes => bytemuck::cast_slice(self.mesh.attributes()),
            Part::Indices => bytemuck::cast_slice(self.tables.indices()),
            Part::Ranges => bytemuck::cast_slice(self.tables.ranges()),
            Part::Bounds => bytemuck::cast_slice(self.mesh.meshlet_bounds()),
            Part::MeshletTable => bytemuck::cast_slice(self.mesh.meshlets()),
            Part::MeshletVertices => bytemuck::cast_slice(self.mesh.meshlet_vertices()),
            Part::MeshletTriangles => self.mesh.meshlet_triangles(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retired_loader_publishes_no_observation() {
        let stats = Mutex::new(CookedStats::default());
        let stop = AtomicBool::new(false);
        report(&stats, &stop, |stats| stats.staged = Some(2));
        retire(&stats, &stop);
        // A retired loader finishing an older HEAD, or failing on its old device, after retirement.
        report(&stats, &stop, |stats| {
            stats.staged = Some(1);
            stats.errors.push("old device".into());
        });
        let stats = stats.lock().expect("stats");
        assert_eq!(stats.staged, Some(2));
        assert_eq!(stats.errors, Vec::<String>::new());
    }
}
