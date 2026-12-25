//! The cook cycle: scan sources, plan assets, reuse or cook products, publish one manifest.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use rayon::prelude::*;
use thrum_asset::layout::{MANIFEST_MAGIC, ManifestMeta, ManifestRecord, manifest_tag};
use thrum_asset::{ContentHash, Head, Manifest, ProductKind, Profile};

use crate::cas::{Cas, Durability};
use crate::document::guarded;
use crate::material::Model;
use crate::stat_cache::{ScanCounts, StatCache};
use crate::texture::Quality;
use crate::write::ContainerWriter;
use crate::{AudioKind, CookError, audio, cook_audio, font, mesh, sheet, soil, texture};

mod identity;
use identity::{action_key, action_key_sdk_sheet_group};
mod models;

const MESH_EXTENSIONS: &[&str] = &["gltf", "glb"];
const TEXTURE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg"];
const VOLUME_EXTENSIONS: &[&str] = &["tvol"];
const SOUND_EXTENSIONS: &[&str] = &["wav", "ogg"];
const ANIMATION_EXTENSION: &str = "thanim";
const LOCOMOTION_EXTENSION: &str = "thloco";
const RAGDOLL_EXTENSION: &str = "thragdoll";

/// One cooked product produced by a source kind, with its recipe version.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ProductSpec {
    /// Product kind name (`mesh`, `texture`, `skeleton`, ...).
    pub kind: &'static str,
    /// Product kind enum value.
    #[serde(skip)]
    pub product_kind: ProductKind,
    /// Recipe version hash from the cooker's action identity.
    pub version: &'static str,
}

/// One kind of authoring source file the installed cooker accepts.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct SourceSpec {
    /// Stable source kind identifier (`mesh`, `texture`, `soil`, `volume`, `sprite_sheet`, `font`,
    /// `sound`, `music`, `animation_rig`, `locomotion_set`, `ragdoll_rig`, `face`).
    pub kind: &'static str,
    /// File extensions or filename patterns matched by the cooker.
    pub patterns: &'static [&'static str],
    /// Products cooked from this source kind, each with its recipe version.
    pub produces: Vec<ProductSpec>,
}

/// Installed cooker capabilities and version metadata.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CookerCapabilities {
    /// Installed `thrum-cook` package version.
    pub cooker_version: &'static str,
    /// Cooked container binary format version.
    pub container_format: u32,
    /// Locked cooker library versions baked into action keys.
    pub libraries: &'static str,
    /// Every source kind the installed cooker accepts.
    pub sources: Vec<SourceSpec>,
}

fn product_spec(kind: ProductKind) -> ProductSpec {
    let name = match kind {
        ProductKind::Mesh => "mesh",
        ProductKind::Texture => "texture",
        ProductKind::Volume => "volume",
        ProductKind::SpriteSheet => "sprite_sheet",
        ProductKind::Font => "font",
        ProductKind::Sound => "sound",
        ProductKind::Music => "music",
        ProductKind::Skeleton => "skeleton",
        ProductKind::Skin => "skin",
        ProductKind::AnimationClip => "animation_clip",
        ProductKind::LocomotionSet => "locomotion_set",
        ProductKind::RagdollRig => "ragdoll_rig",
        ProductKind::FaceRig => "face_rig",
        ProductKind::ClothRig => "cloth_rig",
        ProductKind::NavTile => "nav_tile",
    };
    ProductSpec {
        kind: name,
        product_kind: kind,
        version: identity::recipe_version(kind),
    }
}

/// Every kind of authoring source the installed cooker accepts, with its version and products.
#[must_use]
pub fn supported_sources() -> Vec<SourceSpec> {
    vec![
        SourceSpec {
            kind: "mesh",
            patterns: &["*.gltf", "*.glb"],
            // The textures are the images of the model's own materials.
            produces: vec![
                product_spec(ProductKind::Mesh),
                product_spec(ProductKind::Texture),
            ],
        },
        SourceSpec {
            kind: "texture",
            patterns: &["*.png", "*.jpg", "*.jpeg"],
            produces: vec![product_spec(ProductKind::Texture)],
        },
        SourceSpec {
            kind: "soil",
            patterns: &["soils/*/*.png", "soils/*/*.jpg", "soils/*/*.jpeg"],
            produces: vec![product_spec(ProductKind::Texture)],
        },
        SourceSpec {
            kind: "volume",
            patterns: &["*.tvol"],
            produces: vec![product_spec(ProductKind::Volume)],
        },
        SourceSpec {
            kind: "sprite_sheet",
            patterns: &["sheet.json", "*.sheet.ron"],
            produces: vec![product_spec(ProductKind::SpriteSheet)],
        },
        SourceSpec {
            kind: "font",
            patterns: &["font.json"],
            produces: vec![product_spec(ProductKind::Font)],
        },
        SourceSpec {
            kind: "sound",
            patterns: &["*.wav", "*.ogg", "*.standin.ron"],
            produces: vec![product_spec(ProductKind::Sound)],
        },
        SourceSpec {
            kind: "music",
            patterns: &["*.music.json", "*.music.ron"],
            produces: vec![product_spec(ProductKind::Music)],
        },
        SourceSpec {
            kind: "animation_rig",
            patterns: &["*.thanim"],
            produces: crate::animation::KINDS
                .into_iter()
                .map(|(kind, _)| product_spec(kind))
                .collect(),
        },
        SourceSpec {
            kind: "locomotion_set",
            patterns: &["*.thloco"],
            produces: vec![product_spec(ProductKind::LocomotionSet)],
        },
        SourceSpec {
            kind: "ragdoll_rig",
            patterns: &["*.thragdoll"],
            produces: vec![product_spec(ProductKind::RagdollRig)],
        },
        SourceSpec {
            kind: "face",
            patterns: &["*.face.gltf", "*.face.glb"],
            produces: crate::face::KINDS
                .into_iter()
                .map(|(kind, _)| kind)
                .chain([ProductKind::Texture])
                .map(product_spec)
                .collect(),
        },
    ]
}

/// Capabilities and versions of the installed cooker.
#[must_use]
pub fn capabilities() -> CookerCapabilities {
    CookerCapabilities {
        cooker_version: env!("CARGO_PKG_VERSION"),
        container_format: identity::container_format(),
        libraries: identity::libraries(),
        sources: supported_sources(),
    }
}

/// Match `path` against the cooker's own source list, returning its [`SourceSpec`] if supported.
#[must_use]
pub fn classify_source(path: &Path) -> Option<SourceSpec> {
    let kind = if audio::is_music_description(path) {
        Some("music")
    } else if audio::is_stand_in(path) {
        Some("sound")
    } else if sheet::is_description(path) {
        Some("sprite_sheet")
    } else if font::is_description(path) {
        Some("font")
    } else if crate::face::is_source(path) {
        Some("face")
    } else if soil::folder(path).is_some() {
        Some("soil")
    } else {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        if extension == ANIMATION_EXTENSION {
            Some("animation_rig")
        } else if extension == LOCOMOTION_EXTENSION {
            Some("locomotion_set")
        } else if extension == RAGDOLL_EXTENSION {
            Some("ragdoll_rig")
        } else if MESH_EXTENSIONS.contains(&extension.as_str()) {
            Some("mesh")
        } else if TEXTURE_EXTENSIONS.contains(&extension.as_str()) {
            Some("texture")
        } else if VOLUME_EXTENSIONS.contains(&extension.as_str()) {
            Some("volume")
        } else if SOUND_EXTENSIONS.contains(&extension.as_str()) {
            Some("sound")
        } else {
            None
        }
    }?;
    supported_sources()
        .into_iter()
        .find(|spec| spec.kind == kind)
}

/// What to cook and where to publish it.
#[derive(Clone, Debug)]
pub struct CookConfig {
    /// Source root (authoring files).
    pub source: PathBuf,
    /// Product store root.
    pub store: PathBuf,
    /// Profiles to cook textures and volumes for. Meshes are profile-independent.
    pub profiles: Vec<Profile>,
    /// Encoder effort.
    pub quality: Quality,
    /// Write durability.
    pub durability: Durability,
}

/// Outcome and timing of one cook cycle.
#[derive(Clone, Debug, Default)]
pub struct CookReport {
    /// Stat-cache counts.
    pub scan: ScanCounts,
    /// Time spent scanning sources.
    pub scan_time: Duration,
    /// Products produced by running a cooker.
    pub cooked: usize,
    /// Products reused from the action cache.
    pub reused: usize,
    /// Texture sources decoded and mipmapped for the products cooked this cycle.
    pub texture_preparations: usize,
    /// Volume sources parsed and mipmapped for the products cooked this cycle.
    pub volume_preparations: usize,
    /// Rig diagnostics (dropped skin weights, axis conversions) for the `.thanim` and
    /// `.face.gltf` sources cooked this cycle.
    pub animations: Vec<crate::AnimationCookReport>,
    /// Assets that failed, with the reason; their previous product (if any) stays published.
    pub failed: Vec<(String, String)>,
    /// Products a profile refused for its source, with the reason. The asset publishes without
    /// them, withdrawing any earlier product for that profile, so loaders select its portable
    /// product.
    pub refused: Vec<(String, Profile, String)>,
    /// What the models cooked this cycle ask for that Thrum leaves out or draws another way, such
    /// as a blended material or an image that is missing or unreadable, by asset.
    pub notes: Vec<(String, String)>,
    /// Time spent cooking.
    pub cook_time: Duration,
    /// The new publication, when the manifest changed.
    pub published: Option<Head>,
    /// What another cooker of this store had published since this one last looked, which it goes on
    /// from.
    pub followed: Option<Head>,
    /// Time spent building and publishing the manifest.
    pub publish_time: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Product {
    hash: ContentHash,
    len: u64,
}

type Binding = (String, Profile);

type LayeredSource<'a> = (
    &'a PathBuf,
    &'a ContentHash,
    Result<Vec<(PathBuf, ContentHash)>, CookError>,
);

#[derive(Default)]
struct CookPlan {
    jobs: Vec<Job>,
    failed: Vec<(String, String)>,
    retry: bool,
    fonts: BTreeMap<PathBuf, FontBindings>,
    animation_families: Vec<Vec<String>>,
}

/// What the jobs of one cycle have produced so far.
#[derive(Default)]
struct Round {
    products: Products,
    failed: Vec<(String, String)>,
    refused: BTreeMap<Binding, String>,
    failed_sheets: HashSet<String>,
    /// Failures that the next sweep may mend without an edit, by asset.
    unsettled: HashSet<String>,
}

/// The input a font may claim and the private PNG bindings discovery may expose.
struct FontBindings {
    input: Option<PathBuf>,
    private_pngs: Vec<String>,
}

/// A font's last published private texture binding, or None for a non-texture input.
/// A font missing from the map was published by a cooker that did not record this information.
type FontInputs = BTreeMap<String, Option<String>>;

type Products = BTreeMap<Binding, (ProductKind, Product)>;

/// One cook job: produce `profile`'s product for an asset from these inputs.
struct Job {
    name: String,
    kind: ProductKind,
    profile: Profile,
    key: ContentHash,
    source: PathBuf,
    /// Relative input paths and the hashes the key was built from.
    inputs: Vec<(PathBuf, ContentHash)>,
    /// The glTF model behind a mesh, a head or one of a model's maps.
    model: Option<ModelJob>,
    /// Which picture of a soil, whose source is a folder of them.
    soil: Option<soil::Part>,
}

/// What a job takes from a glTF model.
#[derive(Clone)]
struct ModelJob {
    model: Arc<Model>,
    part: ModelPart,
}

/// One product of a glTF model.
#[derive(Clone, Copy, PartialEq)]
enum ModelPart {
    /// Its still mesh, or everything a head cooks to.
    Geometry,
    /// Its skeleton or its skin.
    Rig,
    /// The clip at this index of [`Model::clips`].
    Clip(usize),
    /// The cloth at this index of [`Model::cloths`].
    Cloth(usize),
    /// The map at this index of [`Model::maps`].
    Map(usize),
    /// The model at this index of a level's.
    Piece(usize),
}

impl Job {
    /// Jobs with one source share a preparation, but for a model's rig and each of its maps.
    fn preparation(&self) -> (&Path, usize) {
        let part = self.model.as_ref().map(|model| model.part);
        let group = match part {
            None | Some(ModelPart::Geometry) => 0,
            Some(
                ModelPart::Rig | ModelPart::Clip(_) | ModelPart::Cloth(_) | ModelPart::Piece(_),
            ) => 1,
            Some(ModelPart::Map(map)) => 2 + map,
        };
        (&self.source, group)
    }

    /// The name of the file it is a product of, which its maps' names begin with.
    fn owner(&self) -> &str {
        match &self.model {
            Some(ModelJob {
                part: ModelPart::Piece(_),
                ..
            }) => self.name.split('#').next().unwrap_or(&self.name),
            _ => &self.name,
        }
    }

    /// Whether this job shares a preparation with a table that names at least one of its model's maps.
    fn names_maps(&self) -> bool {
        self.model
            .as_ref()
            .is_some_and(|job| !matches!(job.part, ModelPart::Map(_)) && !job.model.maps.is_empty())
    }
}

impl Round {
    /// Record the failure of `job`, which the next sweep may mend when `unsettled`.
    fn fail(&mut self, job: &Job, error: &CookError, unsettled: bool) {
        self.failed.push((job.name.clone(), error.to_string()));
        if unsettled {
            self.unsettled.insert(job.name.clone());
        }
        if job.kind == ProductKind::SpriteSheet {
            self.failed_sheets.insert(job.name.clone());
        }
    }
}

enum PreparedSource {
    Animation(crate::animation::Cooked),
    Face(crate::face::Cooked),
    Rig(crate::rig::Rig),
    Mesh(Vec<u8>),
    Texture(texture::TextureMips),
    Volume(texture::VolumeMips),
    Sheet(sheet::PreparedSheet),
    Font(Vec<u8>),
    Audio(Vec<u8>),
    /// A level's file, which each of its models is cooked from.
    Level(Box<gltf::Gltf>, Vec<gltf::buffer::Data>),
}

/// Incremental cooker of one store. Several may have the store open, in as many processes: each cycle
/// takes the store's turn, goes on from what the others published and finds what they cooked, so a
/// save is cooked once.
pub struct Cooker {
    config: CookConfig,
    cas: Cas,
    stat: StatCache,
    actions: HashMap<ContentHash, Product>,
    /// Action keys a profile refused, with the reason, so unchanged sources are not re-decoded.
    refusals: HashMap<ContentHash, String>,
    /// What each glTF file's bytes say, by its path and their hash.
    models: HashMap<(PathBuf, ContentHash), Arc<Model>>,
    published: Products,
    published_font_inputs: FontInputs,
    /// The publication that `published` was read from or became.
    published_head: Option<Head>,
    /// Possible private PNGs from the last legacy scan. None means no saved scan was available
    /// for that font. Keep the snapshot until a manifest records the committed input.
    legacy_grid_candidates: HashMap<PathBuf, Option<HashSet<String>>>,
    /// Products whose bytes this process has verified against their names.
    verified: HashSet<ContentHash>,
    generation: u64,
    retry: bool,
    sheet_byte_limit: u64,
}

impl Cooker {
    /// Open a store for cooking. The published closure is re-verified: a product whose bytes do
    /// not match its name (for example after power loss under [`Durability::Process`]) is removed
    /// so the next cycle recooks it.
    ///
    /// # Errors
    /// I/O failure opening the store.
    pub fn open(mut config: CookConfig) -> Result<Self, CookError> {
        // Every device must find a loadable product: the portable fallback is always cooked.
        if !config.profiles.contains(&Profile::Portable) {
            config.profiles.push(Profile::Portable);
        }
        let cas = Cas::open(&config.store, config.durability)?;
        crate::fs::create_dir_all(config.store.join("actions"))?;
        let stat = StatCache::load(&config.store.join("stat-cache.bin"));
        let mut cooker = Self {
            config,
            cas,
            stat,
            actions: HashMap::new(),
            refusals: HashMap::new(),
            models: HashMap::new(),
            published: BTreeMap::new(),
            published_font_inputs: BTreeMap::new(),
            published_head: None,
            legacy_grid_candidates: HashMap::new(),
            verified: HashSet::new(),
            generation: 0,
            retry: false,
            sheet_byte_limit: sheet::PAGE_BYTE_LIMIT,
        };
        cooker.recover();
        Ok(cooker)
    }

    /// Override the uncompressed mip-0 byte limit used when splitting grouped SDK sprite sheets.
    #[doc(hidden)]
    pub fn set_sheet_byte_limit(&mut self, limit: u64) {
        self.sheet_byte_limit = limit;
    }

    fn recover(&mut self) {
        let store = self.cas.store().clone();
        let head = match store.read_head() {
            Ok(Some(head)) => head,
            Ok(None) => return,
            Err(_) => {
                // A damaged HEAD must not restart generations below what readers have already
                // seen; continue after the newest manifest in the store.
                self.generation = newest_manifest_generation(&store);
                return;
            }
        };
        self.generation = head.generation;
        self.published_head = Some(head);
        let Ok(manifest) = store.load_manifest(&head) else {
            return;
        };
        let entries: Vec<_> = manifest
            .entries()
            .map(|entry| {
                (
                    (entry.name.to_owned(), entry.profile),
                    (
                        entry.kind,
                        Product {
                            hash: entry.product,
                            len: entry.byte_len,
                        },
                    ),
                )
            })
            .collect();
        let damaged: Vec<ContentHash> = entries
            .par_iter()
            .filter(|(_, (_, product))| !self.verified.contains(&product.hash))
            .filter(|(_, (_, product))| {
                store
                    .map(&product.hash)
                    .map_or(true, |bytes| product.hash.verify(&bytes).is_err())
            })
            .map(|(_, (_, product))| product.hash)
            .collect();
        for hash in &damaged {
            crate::fs::remove_file(store.product_path(hash)).ok();
        }
        self.published = entries
            .into_iter()
            .filter(|(_, (_, product))| !damaged.contains(&product.hash))
            .collect();
        self.verified
            .extend(self.published.values().map(|(_, product)| product.hash));
        self.published_font_inputs = manifest
            .font_inputs()
            .and_then(|bytes| serde_json::from_slice(bytes).ok())
            .unwrap_or_default();
        self.recover_legacy_font_inputs();
    }

    /// Go on from what other cookers of this store published since this one last looked. Call it with
    /// the store's turn. Returns their publication, if there is one.
    fn catch_up(&mut self) -> Option<Head> {
        let head = self.cas.store().read_head().ok()?;
        if head == self.published_head {
            return None;
        }
        self.published = BTreeMap::new();
        self.published_font_inputs = BTreeMap::new();
        self.published_head = None;
        self.legacy_grid_candidates.clear();
        if let Some(head) = &head {
            self.cas.follow(head);
        }
        self.recover();
        head
    }

    fn recover_legacy_font_inputs(&mut self) {
        let mut files = None;
        for ((name, _), (_, product)) in self
            .published
            .iter()
            .filter(|(_, (kind, _))| *kind == ProductKind::Font)
        {
            if self.published_font_inputs.contains_key(name) {
                continue;
            }
            let Some(font) = self
                .store()
                .map(&product.hash)
                .ok()
                .and_then(|bytes| thrum_asset::FontProduct::open(bytes).ok())
            else {
                continue;
            };
            if font.sizes()[0].pixel == 0 {
                self.published_font_inputs.insert(name.clone(), None);
            } else {
                let files = files.get_or_insert_with(|| self.stat.files());
                let description = Path::new(name).join("font.json");
                let candidates = files.contains_key(&description).then(|| {
                    let folder = Path::new(name);
                    let pngs = files
                        .range(folder.to_path_buf()..)
                        .take_while(|(path, _)| path.starts_with(folder))
                        .filter(|(path, _)| path.parent() == Some(folder) && sheet::is_png(path));
                    pngs.filter_map(|(path, _)| classify(path).map(|(name, _, _)| name))
                        .collect()
                });
                // A refused legacy cook can overwrite the description hash while leaving HEAD
                // alone. At most a PNG known to that scan could be the committed private grid.
                self.legacy_grid_candidates
                    .insert(PathBuf::from(name), candidates);
                if let Some(input) = self.legacy_grid_input(name, *product, files) {
                    self.published_font_inputs.insert(name.clone(), Some(input));
                }
            }
        }
    }

    fn legacy_grid_input(
        &self,
        name: &str,
        product: Product,
        files: &BTreeMap<PathBuf, ContentHash>,
    ) -> Option<String> {
        // The saved stat cache may predate a refused edit. Accept a candidate only if
        // its exact description and PNG paths and hashes reproduce the published action.
        let description = Path::new(name).join("font.json");
        let folder = description.parent()?;
        let description_hash = *files.get(&description)?;
        let mut inputs = [
            (description.clone(), description_hash),
            (PathBuf::new(), description_hash),
        ];
        let mut matches = files
            .range(folder.to_path_buf()..)
            .take_while(|(path, _)| path.starts_with(folder))
            .filter(|(path, _)| path.parent() == Some(folder) && sheet::is_png(path))
            .filter(|(path, hash)| {
                inputs[1] = ((*path).clone(), **hash);
                [Quality::Fast, Quality::Final].into_iter().any(|quality| {
                    let key = action_key(
                        ProductKind::Font,
                        Profile::Portable,
                        quality,
                        false,
                        &inputs,
                    );
                    self.read_action(&key) == Some(product)
                })
            });
        let (path, _) = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        classify(path).map(|(name, _, _)| name)
    }

    /// Whether the published manifest binds a nav tile product under `name`.
    pub fn has_nav_tile(&self, name: &str) -> bool {
        self.published
            .get(&(name.to_owned(), Profile::Portable))
            .is_some_and(|(kind, _)| *kind == ProductKind::NavTile)
    }

    /// Write nav tile products, each its stored bytes under its logical name,
    /// and publish a manifest that carries every published product and the
    /// published font inputs with them. Publishes nothing when every tile is
    /// already bound to the same bytes.
    ///
    /// # Errors
    /// I/O failure writing a product or publishing.
    pub fn publish_nav_tiles(
        &mut self,
        tiles: &[(String, Vec<u8>)],
    ) -> Result<Option<Head>, CookError> {
        let _turn = self.cas.turn()?;
        self.catch_up();
        let mut products = self.published.clone();
        for (name, bytes) in tiles {
            let hash = self.cas.put(bytes)?;
            self.verified.insert(hash);
            products.insert(
                (name.clone(), Profile::Portable),
                (
                    ProductKind::NavTile,
                    Product {
                        hash,
                        len: bytes.len() as u64,
                    },
                ),
            );
        }
        if products == self.published {
            return Ok(None);
        }
        let font_inputs = self.published_font_inputs.clone();
        let head = self.publish(&products, &font_inputs)?;
        self.published = products;
        Ok(Some(head))
    }

    /// Current publication generation (zero before the first publish).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Store this cooker writes.
    pub fn store(&self) -> &thrum_asset::AssetStore {
        self.cas.store()
    }

    /// Scan the whole source tree, then cook and publish.
    ///
    /// # Errors
    /// I/O failure scanning or publishing; per-asset cook failures are reported, not returned.
    pub fn cook_all(&mut self) -> Result<CookReport, CookError> {
        let start = Instant::now();
        let scan = self.stat.scan_all(&self.config.source)?;
        self.cycle(scan, start.elapsed())
    }

    /// Exercise a save racing the real cook cycle, deterministically after scanning.
    ///
    /// # Errors
    /// As [`Cooker::cook_all`].
    #[cfg(feature = "fault-probe")]
    pub fn cook_with_save_after_scan(
        &mut self,
        save: impl FnOnce(),
    ) -> Result<CookReport, CookError> {
        let start = Instant::now();
        let scan = self.stat.scan_all(&self.config.source)?;
        let scan_time = start.elapsed();
        save();
        self.cycle(scan, scan_time)
    }

    // Only a watch sweep waits for recent writes. Startup and explicit cooks remain immediate.
    // Stamp/content changes, rather than racy rehashes, decide whether the store needs work.
    pub(crate) fn sweep(
        &mut self,
        now: SystemTime,
        admit: impl FnOnce() -> bool,
    ) -> Result<Option<CookReport>, CookError> {
        let start = Instant::now();
        let before = self.stat.revision();
        let scan = self
            .stat
            .scan_settled(&self.config.source, now, crate::watch::MAX_BATCH)
            .inspect_err(|_| self.retry = true)?;
        if self.stat.revision() == before && !self.retry {
            return Ok(None);
        }
        if !admit() {
            self.retry_watch_cycle();
            return Ok(None);
        }
        self.cycle(scan, start.elapsed()).map(Some)
    }

    pub(crate) fn retry_watch_cycle(&mut self) {
        self.retry = true;
    }

    /// Re-stat only `paths` (absolute, or relative to the source root), then cook and publish.
    ///
    /// # Errors
    /// As [`Cooker::cook_all`].
    pub fn cook_changed(&mut self, paths: &[PathBuf]) -> Result<CookReport, CookError> {
        let start = Instant::now();
        let relative: Vec<PathBuf> = paths
            .iter()
            .filter_map(|path| {
                if path.is_absolute() {
                    path.strip_prefix(&self.config.source)
                        .ok()
                        .map(Path::to_path_buf)
                } else {
                    Some(path.clone())
                }
            })
            .collect();
        let scan = self.stat.scan_paths(&self.config.source, &relative)?;
        self.cycle(scan, start.elapsed())
    }

    fn cycle(&mut self, scan: ScanCounts, scan_time: Duration) -> Result<CookReport, CookError> {
        // A failed publication or cache write must be retried even with unchanged source hashes.
        self.retry = true;
        let mut report = CookReport {
            scan,
            scan_time,
            ..CookReport::default()
        };
        let _turn = self.cas.turn()?;
        report.followed = self.catch_up();
        if report.followed.is_some() {
            // They may have cooked a save that came after this cycle's scan. Never publish what the
            // sources were before it.
            let start = Instant::now();
            report.scan = self.stat.scan_all(&self.config.source)?;
            report.scan_time += start.elapsed();
        }
        let start = Instant::now();
        let CookPlan {
            jobs,
            failed,
            retry,
            fonts,
            animation_families,
        } = self.plan();
        let mut round = Round {
            failed,
            ..Round::default()
        };
        // A model's geometry names its maps, so it waits to learn which of them exist.
        let (geometry, others) = jobs.into_iter().partition(Job::names_maps);
        self.work(others, &mut round, &mut report);
        let geometry = self.settle_maps(geometry, &mut round);
        self.work(geometry, &mut round, &mut report);
        let Round {
            mut products,
            mut failed,
            refused,
            failed_sheets,
            unsettled,
        } = round;
        let retry = retry || !unsettled.is_empty();
        // Every encoding of a sheet describes the same frame table; retain the whole previous
        // product family if one encoding failed after another profile had succeeded or hit cache.
        if !failed_sheets.is_empty() {
            products.retain(|(name, _), _| !failed_sheets.contains(name));
        }
        retain_animation_families(&animation_families, &mut products, &mut failed);
        let mut font_inputs = self.resolve_font_bindings(&mut products, fonts);
        // Keep serving the last good products of any asset that failed to plan or cook, except
        // those its current source refuses. A model's maps are named after it.
        for (name, _) in &failed {
            for (binding, previous) in self
                .published
                .range((name.clone(), Profile::Portable)..)
                .take_while(|((n, _), _)| n.starts_with(name.as_str()))
                .filter(|((n, _), _)| n.len() == name.len() || n[name.len()..].starts_with('#'))
            {
                if !refused.contains_key(binding) {
                    products.entry(binding.clone()).or_insert(*previous);
                }
            }
        }
        font_inputs.retain(|name, _| has_font(&products, name));
        // A nav tile product has no source file: carry every published one.
        carry_nav_tiles(&self.published, &mut products);
        report.cook_time = start.elapsed();
        let start = Instant::now();
        if products != self.published || font_inputs != self.published_font_inputs {
            report.published = Some(self.publish(&products, &font_inputs)?);
            self.published = products;
            self.published_font_inputs = font_inputs;
            self.legacy_grid_candidates.retain(|folder, _| {
                let name = logical_name(folder);
                has_font(&self.published, &name) && !self.published_font_inputs.contains_key(&name)
            });
        }
        // A refusal must leave HEAD alone. Keep the legacy snapshot across unrelated publishes
        // and reopens, so newly scanned PNGs cannot become candidates for an older private grid.
        let stat_path = self.config.store.join("stat-cache.bin");
        if self.legacy_grid_candidates.is_empty() {
            self.stat.save(&stat_path)?;
        } else {
            self.stat.save_preserving(&stat_path, |path| {
                (font::is_description(path) || sheet::is_png(path))
                    && path
                        .parent()
                        .is_some_and(|folder| self.legacy_grid_candidates.contains_key(folder))
            })?;
        }
        report.publish_time = start.elapsed();
        report.animations.sort_by(|a, b| a.asset.cmp(&b.asset));
        report.notes.sort();
        failed.sort();
        failed.dedup();
        report.failed = failed;
        report.refused = refused
            .into_iter()
            .map(|((name, profile), reason)| (name, profile, reason))
            .collect();
        self.retry = retry;
        Ok(report)
    }

    /// Take each job's product from the cache or cook it.
    fn work(&mut self, jobs: Vec<Job>, round: &mut Round, report: &mut CookReport) {
        let mut misses = Vec::new();
        for job in jobs {
            if let Some(reason) = self.refusals.get(&job.key) {
                round
                    .refused
                    .insert((job.name, job.profile), reason.clone());
                continue;
            }
            match self.cached_action(&job.key) {
                Some(product) => {
                    report.reused += 1;
                    round
                        .products
                        .insert((job.name, job.profile), (job.kind, product));
                }
                None => misses.push(job),
            }
        }
        // Planning emits all profiles of a source together. Cache hits leave
        // that order intact, and only groups with misses need preparation.
        misses.sort_by(|left, right| left.preparation().cmp(&right.preparation()));
        let groups: Vec<_> = misses
            .chunk_by(|a, b| a.preparation() == b.preparation())
            .collect();
        let outcomes: Vec<_> = groups
            .into_par_iter()
            .map(|jobs| {
                let prepared = guarded(|| self.prepare(&jobs[0]));
                let animation_report = match &prepared {
                    Ok(PreparedSource::Animation(cooked)) => Some(&cooked.report),
                    Ok(PreparedSource::Face(cooked)) => Some(&cooked.report),
                    _ => None,
                }
                .map(|report| {
                    let mut report = report.clone();
                    report.asset = jobs[0]
                        .name
                        .split_once('/')
                        .map_or_else(|| jobs[0].name.clone(), |(stem, _)| stem.to_owned());
                    report
                });
                let rig_notes: Vec<_> = match &prepared {
                    Ok(PreparedSource::Rig(rig)) => rig
                        .notes
                        .iter()
                        .map(|note| (models::plain_name(&jobs[0].name), note.clone()))
                        .collect(),
                    _ => Vec::new(),
                };
                let products = prepared.map(|prepared| {
                    jobs.par_iter()
                        .map(|job| guarded(|| self.run(job, &prepared)))
                        .collect::<Vec<_>>()
                });
                (jobs, animation_report, rig_notes, products)
            })
            .collect();
        // A source can change after hashing but before cooking. Retry even if its next stable
        // hash equals the cached hash: no new revision would otherwise trigger that job.
        for (jobs, animation_report, rig_notes, outcomes) in outcomes {
            let outcomes = match outcomes {
                Ok(outcomes) => outcomes,
                Err(error) => {
                    let job = &jobs[0];
                    let unsettled = self.retry_failure(job, &error);
                    for job in jobs {
                        round.fail(job, &error, unsettled);
                    }
                    continue;
                }
            };
            if let Some(anim) = animation_report {
                report.animations.push(anim);
            }
            if let Some(ModelJob {
                model,
                part: ModelPart::Geometry | ModelPart::Piece(_),
            }) = &jobs[0].model
            {
                let notes = model.notes.iter();
                let name = jobs[0].owner();
                report
                    .notes
                    .extend(notes.map(|note| (name.to_owned(), note.clone())));
            }
            report.notes.extend(rig_notes);
            report.texture_preparations += usize::from(jobs[0].kind == ProductKind::Texture);
            report.volume_preparations += usize::from(jobs[0].kind == ProductKind::Volume);
            for (job, outcome) in jobs.iter().zip(outcomes) {
                match outcome {
                    Ok(product) => {
                        report.cooked += 1;
                        self.remember_action(job.key, product);
                        round
                            .products
                            .insert((job.name.clone(), job.profile), (job.kind, product));
                    }
                    Err(CookError::Refused(reason)) => {
                        self.refusals.insert(job.key, reason.clone());
                        round
                            .refused
                            .insert((job.name.clone(), job.profile), reason);
                    }
                    Err(error) => {
                        // A deterministic import failure has already been reported. Only unfinished
                        // I/O or inputs that moved during the import need another unchanged sweep.
                        let unsettled = self.retry_failure(job, &error);
                        round.fail(job, &error, unsettled);
                    }
                }
            }
        }
    }

    fn resolve_font_bindings(
        &self,
        products: &mut Products,
        fonts: BTreeMap<PathBuf, FontBindings>,
    ) -> FontInputs {
        let mut font_inputs = self.published_font_inputs.clone();
        for (folder, bindings) in fonts {
            let input = bindings
                .input
                .as_deref()
                .and_then(classify)
                .and_then(|(name, kind, _)| (kind == ProductKind::Texture).then_some(name));
            let name = logical_name(&folder);
            if has_font(products, &name) {
                font_inputs.insert(name, input);
                continue;
            }
            for name in bindings.private_pngs {
                for &profile in &self.config.profiles {
                    let binding = (name.clone(), profile);
                    if products
                        .get(&binding)
                        .is_some_and(|(kind, _)| *kind == ProductKind::Texture)
                    {
                        products.remove(&binding);
                    }
                }
            }
            if let Some(name) = input {
                // Discovery hid the proposed input. Only a successful font may take its
                // previously public bindings away, even if the input bytes also changed.
                for (binding, previous) in self
                    .published
                    .range((name.clone(), Profile::Portable)..)
                    .take_while(|((n, _), _)| n == &name)
                    .filter(|(_, (kind, _))| *kind == ProductKind::Texture)
                {
                    products.insert(binding.clone(), *previous);
                }
            }
        }
        font_inputs
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one pass that plans each kind of source in turn"
    )]
    fn plan(&mut self) -> CookPlan {
        let files = self.stat.files();
        let mut plan = CookPlan::default();
        let mut sheet_images = BTreeMap::<&Path, Vec<(PathBuf, ContentHash)>>::new();
        for (path, hash) in &files {
            if let Some(parent) = path.parent() {
                if sheet::is_description(path) {
                    sheet_images.insert(parent, Vec::new());
                } else if font::is_description(path) {
                    let bytes = crate::fs::read(self.config.source.join(path));
                    let input = match bytes {
                        Ok(bytes) if ContentHash::of(&bytes) == *hash => {
                            font::input_path(path, &bytes)
                        }
                        _ => {
                            plan.retry = true;
                            None
                        }
                    };
                    plan.fonts.insert(
                        parent.to_path_buf(),
                        FontBindings {
                            input,
                            private_pngs: Vec::new(),
                        },
                    );
                }
            }
        }
        let layers = self.layered_music_sources(&files, &mut plan.retry);
        let source = self.config.source.clone();
        let lent = crate::figure::file::motions(&source, files.keys().map(PathBuf::as_path));
        let mut sources = BTreeMap::<String, Vec<_>>::new();
        let mut soils = BTreeMap::<&Path, Vec<(PathBuf, ContentHash)>>::new();
        let mut sdk_sheet_sources = BTreeMap::<String, Vec<(&PathBuf, &ContentHash)>>::new();
        for (path, hash) in &files {
            if sheet::is_sdk_description(path) {
                if let Some(parent) = path.parent() {
                    sdk_sheet_sources
                        .entry(logical_name(parent))
                        .or_default()
                        .push((path, hash));
                }
                continue;
            }
            if let Some(folder) = soil::folder(path) {
                let pictures = soils.entry(folder).or_default();
                pictures.push((path.clone(), *hash));
                continue;
            }
            let family = if path
                .extension()
                .is_some_and(|ext| ext == ANIMATION_EXTENSION)
            {
                Some((path.with_extension(""), crate::animation::KINDS))
            } else if crate::face::is_source(path) {
                let stem = path.with_extension("").with_extension("");
                Some((stem, crate::face::KINDS))
            } else {
                None
            };
            if let Some((stem, kinds)) = family {
                let base = logical_name(&stem);
                let family = kinds.map(|(kind, suffix)| {
                    let name = format!("{base}/{suffix}");
                    sources
                        .entry(name.clone())
                        .or_default()
                        .push((path, hash, kind, false));
                    name
                });
                plan.animation_families.push(family.to_vec());
                continue;
            }
            if path
                .extension()
                .is_some_and(|ext| ext == LOCOMOTION_EXTENSION)
            {
                let name = format!("{}/locomotion", logical_name(&path.with_extension("")));
                let source = (path, hash, ProductKind::LocomotionSet, false);
                sources.entry(name).or_default().push(source);
                continue;
            }
            if path.extension().is_some_and(|ext| ext == RAGDOLL_EXTENSION) {
                let name = format!("{}/ragdoll", logical_name(&path.with_extension("")));
                let source = (path, hash, ProductKind::RagdollRig, false);
                sources.entry(name).or_default().push(source);
                continue;
            }
            if let Some(parent) = path.parent() {
                if plan
                    .fonts
                    .get(parent)
                    .is_some_and(|font| font.input.as_ref() == Some(path))
                {
                    continue;
                }
                if let Some(images) = sheet_images.get_mut(parent)
                    && sheet::is_png(path)
                {
                    images.push((path.clone(), *hash));
                    continue;
                }
            }
            if lent.contains(path) {
                continue;
            }
            if let Some((name, kind, linear)) = classify(path) {
                if kind == ProductKind::Sound && layers.contains_key(&name) {
                    continue;
                }
                if kind == ProductKind::Texture
                    && sheet::is_png(path)
                    && let Some(parent) = path.parent()
                    && let Some(font) = plan.fonts.get_mut(parent)
                    && self.could_be_private_font_input(parent, &name)
                    && !self
                        .published
                        .range((name.clone(), Profile::Portable)..)
                        .take_while(|((published, _), _)| published == &name)
                        .any(|(_, (kind, _))| *kind == ProductKind::Texture)
                {
                    font.private_pngs.push(name.clone());
                }
                sources
                    .entry(name)
                    .or_default()
                    .push((path, hash, kind, linear));
            }
        }
        for (name, (path, hash, _)) in &layers {
            sources.entry(name.clone()).or_default().push((
                *path,
                *hash,
                ProductKind::Music,
                false,
            ));
        }
        for (name, mut paths) in sources {
            // An image that shares a model's name is one of its maps, as `crate.png` beside
            // `crate.gltf` is. The model publishes what it wears.
            if paths
                .iter()
                .any(|(_, _, kind, _)| *kind == ProductKind::Mesh)
            {
                paths.retain(|(_, _, kind, _)| *kind != ProductKind::Texture);
            }
            // A recording takes the place of the stand-in with its name.
            if paths.iter().any(|(path, ..)| !audio::is_stand_in(path)) {
                paths.retain(|(path, ..)| !audio::is_stand_in(path));
            }
            let [(path, hash, kind, linear)] = paths.as_slice() else {
                let list: Vec<String> = paths
                    .iter()
                    .map(|(path, ..)| path.display().to_string())
                    .collect();
                plan.failed.push((
                    name,
                    format!(
                        "several sources map to one logical name: {}",
                        list.join(", ")
                    ),
                ));
                continue;
            };
            let (path, hash, mut kind, linear) = (*path, **hash, *kind, *linear);
            let mut inputs = if let Some((_, _, inputs)) = layers.get(&name) {
                match inputs {
                    Ok(inputs) => inputs.clone(),
                    Err(error) => {
                        plan.failed.push((name, error.to_string()));
                        continue;
                    }
                }
            } else {
                vec![(path.clone(), hash)]
            };
            if let Some(parent) = path.parent() {
                if kind == ProductKind::SpriteSheet
                    && let Some(images) = sheet_images.get(parent)
                {
                    inputs.extend(images.iter().cloned());
                }
                if kind == ProductKind::Font
                    && let Some(input) = plan.fonts.get(parent).and_then(|font| font.input.as_ref())
                    && let Some(input_hash) = files.get(input)
                {
                    inputs.push((input.clone(), *input_hash));
                }
            }
            if kind == ProductKind::Sound
                && let Some((sidecar, hash)) = audio::MUSIC_DESCRIPTIONS
                    .iter()
                    .map(|suffix| path.with_extension(suffix))
                    .find_map(|sidecar| files.get(&sidecar).map(|hash| (sidecar, hash)))
            {
                kind = ProductKind::Music;
                inputs.push((sidecar, *hash));
            }
            if kind == ProductKind::LocomotionSet {
                match locomotion_rig(path, &files) {
                    Ok(rig) => inputs.push(rig),
                    Err(message) => {
                        plan.failed.push((name, message));
                        continue;
                    }
                }
            }
            if kind == ProductKind::RagdollRig {
                match ragdoll_rig(path, &files) {
                    Ok(rig) => inputs.push(rig),
                    Err(message) => {
                        plan.failed.push((name, message));
                        continue;
                    }
                }
            }
            let mut model = None;
            if kind == ProductKind::Mesh || crate::face::is_source(path) {
                match self.model(path, hash, &files, &mut inputs) {
                    Ok(found) => model = Some(found),
                    Err(error) => {
                        plan.retry |= matches!(error, CookError::SourceChanged);
                        plan.failed.push((name, error.to_string()));
                        continue;
                    }
                }
                if let Some(model) = &model
                    && matches!(kind, ProductKind::Mesh | ProductKind::Skin)
                {
                    self.plan_maps(&name, path, model, &files, &inputs, &mut plan.jobs);
                }
                if let Some(model) = &model
                    && kind == ProductKind::Mesh
                    && let Some(family) = self.plan_rig(&name, path, model, &inputs, &mut plan.jobs)
                {
                    plan.animation_families.push(family);
                }
                if let Some(model) = model.as_ref().filter(|model| model.level.is_some()) {
                    self.plan_level(&name, path, model, &inputs, &mut plan.jobs);
                    continue;
                }
            }
            let profiles = if matches!(
                kind,
                ProductKind::Mesh
                    | ProductKind::Font
                    | ProductKind::Sound
                    | ProductKind::Music
                    | ProductKind::Skeleton
                    | ProductKind::Skin
                    | ProductKind::AnimationClip
                    | ProductKind::LocomotionSet
                    | ProductKind::RagdollRig
                    | ProductKind::FaceRig
            ) {
                vec![Profile::Portable]
            } else {
                self.config.profiles.clone()
            };
            for profile in profiles {
                let mut key = action_key(kind, profile, self.config.quality, linear, &inputs);
                if let Some(model) = &model {
                    key = model.geometry_key(key);
                }
                plan.jobs.push(Job {
                    name: name.clone(),
                    kind,
                    profile,
                    key,
                    source: self.config.source.join(path),
                    inputs: inputs.clone(),
                    model: model.clone().map(|model| ModelJob {
                        model,
                        part: ModelPart::Geometry,
                    }),
                    soil: None,
                });
            }
        }
        self.plan_soils(soils, &mut plan.jobs);
        let mut parsed_sdk_sheets = Vec::new();
        for (name, paths) in sdk_sheet_sources {
            let [(path, hash)] = paths.as_slice() else {
                let list: Vec<String> = paths
                    .iter()
                    .map(|(path, _)| path.display().to_string())
                    .collect();
                plan.failed.push((
                    name,
                    format!(
                        "several sources map to one logical name: {}",
                        list.join(", ")
                    ),
                ));
                continue;
            };
            let bytes = match crate::fs::read(self.config.source.join(path)) {
                Ok(bytes) if ContentHash::of(&bytes) == **hash => bytes,
                _ => {
                    plan.retry = true;
                    continue;
                }
            };
            match sheet::sdk::parse_for_plan(name.clone(), (*path).clone(), &bytes) {
                Ok(parsed) => parsed_sdk_sheets.push(parsed),
                Err(error) => plan.failed.push((name, error)),
            }
        }
        for group in sheet::sdk::plan_groups(&parsed_sdk_sheets, self.sheet_byte_limit) {
            let mut inputs = Vec::with_capacity(group.sheets.len() * 2);
            for member in &group.sheets {
                if let Some(hash) = files.get(&member.ron_path) {
                    inputs.push((member.ron_path.clone(), *hash));
                }
                if let Some(hash) = files.get(&member.png_path) {
                    inputs.push((member.png_path.clone(), *hash));
                }
            }
            for profile in &self.config.profiles {
                let key = action_key_sdk_sheet_group(
                    *profile,
                    self.config.quality,
                    &group.product,
                    &inputs,
                );
                plan.jobs.push(Job {
                    name: group.product.clone(),
                    kind: ProductKind::SpriteSheet,
                    profile: *profile,
                    key,
                    source: self.config.source.join(&group.product),
                    inputs: inputs.clone(),
                    model: None,
                    soil: None,
                });
            }
        }
        plan
    }

    /// Two pictures for each folder of a soil.
    fn plan_soils(&self, soils: BTreeMap<&Path, Vec<(PathBuf, ContentHash)>>, jobs: &mut Vec<Job>) {
        for (folder, inputs) in soils {
            let kind = ProductKind::Texture;
            jobs.extend(soil::Part::ALL.map(|part| {
                let inputs = part.sources(&inputs);
                let quality = self.config.quality;
                Job {
                    name: logical_name(folder) + part.suffix(),
                    kind,
                    profile: Profile::Portable,
                    key: part.key(action_key(kind, Profile::Portable, quality, true, &inputs)),
                    source: self.config.source.join(folder),
                    inputs,
                    model: None,
                    soil: Some(part),
                }
            }));
        }
    }

    fn layered_music_sources<'a>(
        &self,
        files: &'a BTreeMap<PathBuf, ContentHash>,
        retry: &mut bool,
    ) -> BTreeMap<String, LayeredSource<'a>> {
        let mut layers = BTreeMap::new();
        for (path, hash) in files {
            if !audio::is_music_description(path) {
                continue;
            }
            let stem = path.with_extension("").with_extension("");
            let name = logical_name(&stem);
            let bytes = match crate::fs::read(self.config.source.join(path)) {
                Ok(bytes) if ContentHash::of(&bytes) == *hash => bytes,
                _ => {
                    // This description was present at scan time. Keep its logical binding
                    // on the failed-plan path instead of treating it as a removal or a sound.
                    *retry = true;
                    layers.insert(name, (path, hash, Err(CookError::SourceChanged)));
                    continue;
                }
            };
            match audio::MusicSettings::read(path, &bytes)
                .and_then(|settings| settings.layer_paths(path))
            {
                Ok(None) => {}
                result => {
                    let inputs = result.and_then(|sources| {
                        let mut inputs = vec![(path.clone(), *hash)];
                        for source in sources.expect("a layered description") {
                            let hash = files.get(&source).ok_or_else(|| {
                                CookError::Source(format!(
                                    "{}: missing music layer {}",
                                    path.display(),
                                    source.display()
                                ))
                            })?;
                            inputs.push((source, *hash));
                        }
                        Ok(inputs)
                    });
                    layers.insert(name, (path, hash, inputs));
                }
            }
        }
        layers
    }

    fn could_be_private_font_input(&self, folder: &Path, texture: &str) -> bool {
        let font = logical_name(folder);
        match self.published_font_inputs.get(&font) {
            Some(input) => input.as_deref() == Some(texture),
            None => self.legacy_grid_candidates.get(folder).map_or_else(
                || has_font(&self.published, &font),
                |candidates| {
                    candidates
                        .as_ref()
                        .is_none_or(|candidates| candidates.contains(texture))
                },
            ),
        }
    }

    fn cached_action(&mut self, key: &ContentHash) -> Option<Product> {
        let product = self
            .actions
            .get(key)
            .copied()
            .or_else(|| self.read_action(key))?;
        if !self.verified.contains(&product.hash) {
            // A record can outlive damage to its product (power loss under process durability);
            // check the bytes once per process before trusting the record.
            let intact = self
                .cas
                .store()
                .map(&product.hash)
                .is_ok_and(|bytes| product.hash.verify(&bytes).is_ok());
            if !intact {
                crate::fs::remove_file(self.cas.store().product_path(&product.hash)).ok();
                crate::fs::remove_file(self.config.store.join("actions").join(key.to_hex())).ok();
                self.actions.remove(key);
                return None;
            }
            self.verified.insert(product.hash);
        }
        self.actions.insert(*key, product);
        Some(product)
    }

    fn read_action(&self, key: &ContentHash) -> Option<Product> {
        let bytes = crate::fs::read(self.config.store.join("actions").join(key.to_hex())).ok()?;
        let hash = ContentHash::from_bytes(bytes.get(..32)?.try_into().ok()?);
        let len = u64::from_le_bytes(bytes.get(32..40)?.try_into().ok()?);
        Some(Product { hash, len })
    }

    fn remember_action(&mut self, key: ContentHash, product: Product) {
        self.actions.insert(key, product);
        self.verified.insert(product.hash);
        let mut record = product.hash.as_bytes().to_vec();
        record.extend_from_slice(&product.len.to_le_bytes());
        // The action cache is an accelerator: failing to persist it only costs a later recook.
        crate::fs::write(self.config.store.join("actions").join(key.to_hex()), record).ok();
    }

    fn retry_failure(&self, job: &Job, error: &CookError) -> bool {
        matches!(error, CookError::Io(_))
            || job.inputs.iter().any(|(path, hash)| {
                crate::fs::read(self.config.source.join(path))
                    .map_or(true, |bytes| ContentHash::of(&bytes) != *hash)
            })
    }

    fn prepare(&self, job: &Job) -> Result<PreparedSource, CookError> {
        // The action key names the hashed input bytes; a product cooked from anything else would
        // poison the persistent action cache. Single-file sources are cooked from bytes checked
        // against their hash; multi-file meshes are re-verified after the importer reads them.
        let changed = || CookError::SourceChanged;
        let read_verified = || -> Result<Vec<u8>, CookError> {
            let bytes = crate::fs::read(&job.source)?;
            if ContentHash::of(&bytes) == job.inputs[0].1 {
                Ok(bytes)
            } else {
                Err(changed())
            }
        };
        let import = |cook: &dyn Fn(&Path) -> Result<PreparedSource, CookError>| {
            let prepared = cook(&job.source);
            for (path, hash) in &job.inputs {
                if hash_file(&self.config.source.join(path))? != *hash {
                    return Err(changed());
                }
            }
            prepared
        };
        if let Some(ModelJob { model, part }) = &job.model {
            return match part {
                ModelPart::Map(map) => import(&|path| {
                    let map = &model.maps[*map];
                    map.prepare(&self.config.source, path)
                        .map(PreparedSource::Texture)
                }),
                ModelPart::Rig | ModelPart::Clip(_) | ModelPart::Cloth(_) => {
                    import(&|path| crate::rig::cook(path, model).map(PreparedSource::Rig))
                }
                ModelPart::Piece(_) => import(&|path| {
                    let (document, buffers) = mesh::open(path)?;
                    Ok(PreparedSource::Level(Box::new(document), buffers))
                }),
                ModelPart::Geometry if crate::face::is_source(&job.source) => {
                    import(&|path| crate::face::cook(path, model).map(PreparedSource::Face))
                }
                ModelPart::Geometry => {
                    import(&|path| mesh::cook(path, model).map(PreparedSource::Mesh))
                }
            };
        }
        if let Some(part) = job.soil {
            let pictures = job
                .inputs
                .iter()
                .map(|(path, hash)| {
                    let bytes = crate::fs::read(self.config.source.join(path))?;
                    if ContentHash::of(&bytes) != *hash {
                        return Err(changed());
                    }
                    Ok((path.as_path(), bytes))
                })
                .collect::<Result<Vec<_>, CookError>>()?;
            return soil::cook(part, &pictures).map(PreparedSource::Texture);
        }
        match job.kind {
            ProductKind::NavTile => Err(CookError::Source(
                "a nav tile has no source file; the nav cook writes it".into(),
            )),
            ProductKind::Skeleton | ProductKind::Skin | ProductKind::AnimationClip => {
                crate::animation::cook(&read_verified()?).map(PreparedSource::Animation)
            }
            ProductKind::LocomotionSet => {
                let source = read_verified()?;
                let (rig_path, rig_hash) = &job.inputs[1];
                let rig = crate::fs::read(self.config.source.join(rig_path))?;
                if ContentHash::of(&rig) != *rig_hash {
                    return Err(changed());
                }
                crate::locomotion::cook(&source, &rig).map(PreparedSource::Mesh)
            }
            ProductKind::RagdollRig => {
                let source = read_verified()?;
                let (rig_path, rig_hash) = &job.inputs[1];
                let rig = crate::fs::read(self.config.source.join(rig_path))?;
                if ContentHash::of(&rig) != *rig_hash {
                    return Err(changed());
                }
                crate::ragdoll::cook(&source, &rig).map(PreparedSource::Mesh)
            }
            ProductKind::FaceRig | ProductKind::ClothRig | ProductKind::Mesh => {
                Err(CookError::Source(
                    "a mesh, a face rig and a cloth are cooked from a glTF model".into(),
                ))
            }
            ProductKind::Texture => {
                let linear = classify(&job.source).is_some_and(|(_, _, linear)| linear);
                texture::prepare_texture(&read_verified()?, linear, is_cutout(&job.source))
                    .map(PreparedSource::Texture)
            }
            ProductKind::Volume => {
                texture::prepare_volume(&read_verified()?).map(PreparedSource::Volume)
            }
            ProductKind::Sound | ProductKind::Music => {
                if audio::is_music_description(&job.inputs[0].0) {
                    let description = &job.inputs[0].0;
                    let settings = audio::MusicSettings::read(description, &read_verified()?)?;
                    let layers = job.inputs[1..]
                        .iter()
                        .map(|(path, hash)| {
                            let bytes = crate::fs::read(self.config.source.join(path))?;
                            if ContentHash::of(&bytes) != *hash {
                                return Err(changed());
                            }
                            Ok((path.clone(), bytes))
                        })
                        .collect::<Result<Vec<_>, CookError>>()?;
                    return settings
                        .cook_layers(description, &layers)
                        .map(PreparedSource::Audio);
                }
                let mode = if let Some((sidecar, hash)) = job.inputs.get(1) {
                    let bytes = crate::fs::read(self.config.source.join(sidecar))?;
                    if ContentHash::of(&bytes) != *hash {
                        return Err(changed());
                    }
                    audio::MusicSettings::read(sidecar, &bytes)?.kind()
                } else {
                    AudioKind::Sound
                };
                cook_audio(&job.inputs[0].0, &read_verified()?, mode).map(PreparedSource::Audio)
            }
            ProductKind::SpriteSheet | ProductKind::Font => {
                if job.kind == ProductKind::SpriteSheet
                    && job
                        .inputs
                        .first()
                        .is_some_and(|(path, _)| sheet::is_sdk_description(path))
                {
                    let loaded = job
                        .inputs
                        .iter()
                        .map(|(path, hash)| {
                            let bytes = crate::fs::read(self.config.source.join(path))?;
                            if ContentHash::of(&bytes) != *hash {
                                return Err(changed());
                            }
                            Ok((path.clone(), bytes))
                        })
                        .collect::<Result<Vec<_>, CookError>>()?;
                    return sheet::sdk::prepare_group(&loaded, self.sheet_byte_limit)
                        .map(PreparedSource::Sheet);
                }
                let description = read_verified()?;
                let images = job.inputs[1..].iter().map(|(path, hash)| {
                    let bytes = crate::fs::read(self.config.source.join(path))?;
                    if ContentHash::of(&bytes) != *hash {
                        return Err(changed());
                    }
                    Ok((path.as_path(), bytes))
                });
                if job.kind == ProductKind::Font {
                    font::cook(&description, images).map(PreparedSource::Font)
                } else {
                    sheet::prepare(&job.source, &description, images).map(PreparedSource::Sheet)
                }
            }
        }
    }

    fn run(&self, job: &Job, prepared: &PreparedSource) -> Result<Product, CookError> {
        let encoded;
        let bytes = match prepared {
            PreparedSource::Animation(animation) => animation.product(job.kind),
            PreparedSource::Face(face) => face.product(job.kind),
            PreparedSource::Rig(rig) => match (&job.model, job.kind) {
                (
                    Some(ModelJob {
                        part: ModelPart::Clip(clip),
                        ..
                    }),
                    _,
                ) => &rig.clips[*clip],
                (
                    Some(ModelJob {
                        part: ModelPart::Cloth(cloth),
                        ..
                    }),
                    _,
                ) => rig
                    .cloths
                    .get(*cloth)
                    .map(|cloth| &cloth.product)
                    .ok_or_else(|| CookError::Source("its cloth has no gaits to hang on".into()))?,
                (_, ProductKind::Skeleton) => &rig.skeleton,
                (_, ProductKind::LocomotionSet) => rig
                    .figure
                    .as_ref()
                    .ok_or_else(|| CookError::Source("its gaits cannot be read".into()))?,
                _ => &rig.skin,
            },
            PreparedSource::Mesh(bytes)
            | PreparedSource::Font(bytes)
            | PreparedSource::Audio(bytes) => bytes.as_slice(),
            PreparedSource::Texture(texture) => {
                encoded = texture.encode(job.profile, self.config.quality)?;
                &encoded
            }
            PreparedSource::Sheet(sheet) => {
                encoded = sheet.encode(job.profile, self.config.quality)?;
                &encoded
            }
            PreparedSource::Volume(volume) => {
                encoded = volume.encode(job.profile)?;
                &encoded
            }
            PreparedSource::Level(document, buffers) => {
                let Some(ModelJob {
                    model,
                    part: ModelPart::Piece(piece),
                }) = &job.model
                else {
                    unreachable!("a level is prepared for its models");
                };
                let level = model.level.as_ref().expect("a level's own file");
                encoded = level.pieces[*piece].cook(document, buffers, model)?;
                &encoded
            }
        };
        validate(job.kind, bytes)?;
        let hash = self.cas.put(bytes)?;
        Ok(Product {
            hash,
            len: bytes.len() as u64,
        })
    }

    fn publish(
        &mut self,
        products: &Products,
        font_inputs: &FontInputs,
    ) -> Result<Head, CookError> {
        let generation = self.generation + 1;
        let bytes = encode_manifest(generation, products, font_inputs)?;
        // Prove the runtime accepts it before anyone can select it.
        Manifest::parse(thrum_asset::ProductBytes::copy_from(&bytes))?;
        let manifest = self.cas.put(&bytes)?;
        let head = Head {
            epoch: self.cas.epoch(),
            generation,
            manifest,
        };
        self.cas.publish(&head)?;
        self.generation = generation;
        self.published_head = Some(head);
        Ok(head)
    }
}

fn retain_animation_families(
    families: &[Vec<String>],
    products: &mut Products,
    failed: &mut Vec<(String, String)>,
) {
    // All bindings from one authored source switch together, even on an I/O failure
    // writing one product, a cache hit on another, or a logical name collision.
    for family in families {
        if let Some((_, cause)) = failed
            .iter()
            .find(|(name, _)| family.contains(name))
            .cloned()
        {
            for name in family {
                products.retain(|(candidate, _), _| candidate != name);
                if !failed.iter().any(|(binding, _)| binding == name) {
                    failed.push((name.clone(), cause.clone()));
                }
            }
        }
    }
}

fn carry_nav_tiles(published: &Products, products: &mut Products) {
    for (binding, entry) in published {
        if entry.0 == ProductKind::NavTile {
            products.entry(binding.clone()).or_insert(*entry);
        }
    }
}

fn has_font(products: &Products, name: &str) -> bool {
    products
        .get(&(name.to_owned(), Profile::Portable))
        .is_some_and(|(kind, _)| *kind == ProductKind::Font)
}

/// Logical name, kind and linear flag for a source path, or `None` if it is not an asset root.
fn classify(path: &Path) -> Option<(String, ProductKind, bool)> {
    let folder_kind = if sheet::is_description(path) {
        Some(ProductKind::SpriteSheet)
    } else if font::is_description(path) {
        Some(ProductKind::Font)
    } else {
        None
    };
    if let Some(kind) = folder_kind {
        return Some((logical_name(path.parent()?), kind, false));
    }
    let name = path.file_name()?.to_str()?;
    if audio::is_stand_in(path) {
        let name = logical_name(&path.with_extension("").with_extension(""));
        return Some((name, ProductKind::Sound, false));
    }
    if name.ends_with(".map.png") {
        // A map of a ground is compiled into the game.
        return None;
    }
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let kind = if MESH_EXTENSIONS.contains(&extension.as_str()) {
        ProductKind::Mesh
    } else if TEXTURE_EXTENSIONS.contains(&extension.as_str()) {
        ProductKind::Texture
    } else if VOLUME_EXTENSIONS.contains(&extension.as_str()) {
        ProductKind::Volume
    } else if SOUND_EXTENSIONS.contains(&extension.as_str()) {
        ProductKind::Sound
    } else {
        return None;
    };
    let stem = crate::level::stem(path);
    if kind == ProductKind::Sound {
        return Some((logical_name(&stem), kind, false));
    }
    let (stem, linear) = match stem.extension() {
        // A model named `rock.linear.glb` is `rock.linear`: only an image is linear.
        Some(infix) if infix == "linear" && kind != ProductKind::Mesh => {
            (stem.with_extension(""), true)
        }
        Some(infix) if infix == "cutout" && kind == ProductKind::Texture => {
            (stem.with_extension(""), false)
        }
        _ => (stem, false),
    };
    Some((logical_name(&stem), kind, linear))
}

/// The hash of a file's bytes, without holding them: every map of a model checks the whole model.
fn hash_file(path: &Path) -> std::io::Result<ContentHash> {
    let mut hasher = blake3::Hasher::new();
    hasher
        .update_reader(crate::fs::open(path)?)
        .map_err(|error| crate::fs::named(&error, format_args!("read {}", path.display())))?;
    Ok(ContentHash::from_bytes(*hasher.finalize().as_bytes()))
}

/// A colour texture tagged for the foliage renderer's half-alpha test.
fn is_cutout(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| Path::new(stem).extension())
        .is_some_and(|suffix| suffix == "cutout")
}

fn logical_name(stem: &Path) -> String {
    stem.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn validate(kind: ProductKind, bytes: &[u8]) -> Result<(), CookError> {
    let owned = || thrum_asset::ProductBytes::copy_from(bytes);
    match kind {
        // The nav cook decodes each tile it writes before it is published.
        ProductKind::NavTile => {}
        ProductKind::Skeleton => {
            thrum_asset::animation::Skeleton::open(owned())?;
        }
        ProductKind::Skin => {
            thrum_asset::animation::Skin::open(owned())?.materials()?;
        }
        ProductKind::AnimationClip => {
            thrum_asset::animation::Clip::open(owned())?;
        }
        ProductKind::LocomotionSet => {
            thrum_asset::animation::LocomotionSet::open(owned())?;
        }
        ProductKind::RagdollRig => {
            thrum_asset::animation::RagdollRig::open(owned())?;
        }
        ProductKind::FaceRig => {
            thrum_asset::animation::FaceRig::open(owned())?;
        }
        ProductKind::ClothRig => {
            thrum_asset::animation::ClothRig::open(owned())?;
        }
        ProductKind::Mesh => {
            let mesh = thrum_asset::MeshProduct::open(owned())?;
            mesh.validate_references()?;
            mesh.materials()?;
        }
        ProductKind::SpriteSheet => {
            thrum_asset::SheetProduct::open(owned())?;
        }
        ProductKind::Font => {
            thrum_asset::FontProduct::open(owned())?;
        }
        ProductKind::Sound => {
            thrum_asset::audio::SoundProduct::open(bytes)?;
        }
        ProductKind::Music => {
            thrum_asset::audio::MusicProduct::open(bytes)?;
        }
        ProductKind::Texture | ProductKind::Volume => {
            let texture = thrum_asset::Ktx2::open(owned())?;
            if texture.is_3d() != (kind == ProductKind::Volume) || texture.array_layers() > 1 {
                return Err(CookError::Source(
                    "texture dimension does not match product kind".into(),
                ));
            }
        }
    }
    Ok(())
}

fn encode_manifest(
    generation: u64,
    products: &Products,
    font_inputs: &FontInputs,
) -> Result<Vec<u8>, CookError> {
    let mut strings = Vec::new();
    let mut offsets: HashMap<&str, (u32, u16)> = HashMap::new();
    let mut records = Vec::with_capacity(products.len());
    for ((name, profile), (kind, product)) in products {
        let (name_offset, name_len) = *offsets.entry(name.as_str()).or_insert_with(|| {
            let offset = u32::try_from(strings.len()).unwrap_or(u32::MAX);
            strings.extend_from_slice(name.as_bytes());
            (offset, u16::try_from(name.len()).unwrap_or(u16::MAX))
        });
        if usize::from(name_len) != name.len() {
            return Err(CookError::Source(format!("asset name too long: {name}")));
        }
        records.push(ManifestRecord {
            name_key: ContentHash::of(name.as_bytes()).prefix_u64(),
            product: *product.hash.as_bytes(),
            byte_len: product.len,
            name_offset,
            name_len,
            kind: kind.code(),
            profile: profile.code(),
            reserved: [0; 8],
        });
    }
    records.sort_by_key(|record| (record.name_key, record.profile));
    for pair in records.windows(2) {
        if (pair[0].name_key, pair[0].profile) == (pair[1].name_key, pair[1].profile) {
            return Err(CookError::Source(
                "two asset names share a 64-bit key; rename one".into(),
            ));
        }
    }
    let meta = ManifestMeta {
        generation,
        entry_count: u32::try_from(records.len()).unwrap_or(u32::MAX),
        reserved: [0; 13],
    };
    let mut writer = ContainerWriter::new(MANIFEST_MAGIC)
        .section(manifest_tag::META, &[meta])
        .section(manifest_tag::ENTRIES, &records)
        .section(manifest_tag::STRINGS, &strings);
    if !font_inputs.is_empty() {
        let bytes = serde_json::to_vec(font_inputs)
            .map_err(|error| CookError::Source(format!("font inputs: {error}")))?;
        writer = writer.section(manifest_tag::FONT_INPUTS, &bytes);
    }
    Ok(writer.finish())
}

/// Highest generation among manifests still in the store; used only when `HEAD` is unreadable.
fn newest_manifest_generation(store: &thrum_asset::AssetStore) -> u64 {
    let Ok(shards) = crate::fs::read_dir(store.root().join("cas")) else {
        return 0;
    };
    let mut newest = 0;
    for shard in shards
        .flatten()
        .filter(|shard| shard.file_name().len() == 2)
    {
        for file in crate::fs::read_dir(shard.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let Ok(bytes) = crate::fs::read(file.path()) else {
                continue;
            };
            if bytes.starts_with(&MANIFEST_MAGIC)
                && let Ok(manifest) = Manifest::parse(thrum_asset::ProductBytes::copy_from(&bytes))
            {
                newest = newest.max(manifest.generation());
            }
        }
    }
    newest
}

/// The skeleton source a locomotion set at `path` binds: the sibling `.thanim`.
fn locomotion_rig(
    path: &Path,
    files: &BTreeMap<PathBuf, ContentHash>,
) -> Result<(PathBuf, ContentHash), String> {
    let rig = path.with_extension("thanim");
    match files.get(&rig) {
        Some(hash) => Ok((rig, *hash)),
        None => Err(format!(
            "locomotion: missing skeleton source {}",
            rig.display()
        )),
    }
}

fn ragdoll_rig(
    path: &Path,
    files: &BTreeMap<PathBuf, ContentHash>,
) -> Result<(PathBuf, ContentHash), String> {
    let rig = path.with_extension("thanim");
    match files.get(&rig) {
        Some(hash) => Ok((rig, *hash)),
        None => Err(format!(
            "ragdoll: missing skeleton source {}",
            rig.display()
        )),
    }
}

#[cfg(test)]
mod music_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restored_source_retries_an_interrupted_plan_without_another_notice() {
        let root = thrum_test_support::Scratch::new("restored-plan");
        let source = root.join("source");
        std::fs::create_dir_all(&source).expect("source");
        crate::demo::write_grid_gltf(&source, "a", 2, 0.1).expect("mesh");
        let path = source.join("a.gltf");
        let original = std::fs::read(&path).expect("original source");
        let mut cooker = Cooker::open(CookConfig {
            source: source.clone(),
            store: root.join("store"),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open");
        let scan = cooker.stat.scan_all(&source).expect("scan valid bytes");
        // The writer interrupts planning after the scan, then finishes with exactly the
        // original bytes. Hash equality alone cannot mean the failed plan is now published.
        std::fs::write(&path, b"{").expect("interrupted save");
        let failed = cooker
            .cycle(scan, Duration::ZERO)
            .expect("failed plan report");
        assert_eq!(failed.failed.len(), 1);
        assert!(failed.published.is_none());
        std::fs::write(&path, original).expect("finished save");
        let now = SystemTime::now() + Duration::from_secs(2);
        let repaired = cooker
            .sweep(now, || true)
            .expect("sweep")
            .expect("restoration is a change");
        assert!(repaired.failed.is_empty(), "{repaired:?}");
        assert!(repaired.published.is_some());
        assert!(
            cooker
                .sweep(now, || true)
                .expect("unchanged sweep")
                .is_none()
        );
        drop(cooker);
    }

    #[test]
    fn a_model_waits_for_an_image_saved_during_its_cook() {
        use crate::demo::{ModelWriter, Part};
        let root = thrum_test_support::Scratch::new("restored-image");
        let source = root.join("source");
        std::fs::create_dir_all(&source).expect("source");
        let mut model = ModelWriter::default();
        let texture = model.texture(4, 4, |_, _| [200; 4]).expect("image");
        let json =
            format!(r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{texture}}}}}}}"#);
        let material = model.material(&json).expect("material");
        let panel = Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        model.part(panel, Some(material));
        model.write_gltf(&source, "a").expect("model");
        let path = source.join("a 0.png");
        let original = std::fs::read(&path).expect("original image");
        let mut cooker = Cooker::open(CookConfig {
            source: source.clone(),
            store: root.join("store"),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open");
        let scan = cooker.stat.scan_all(&source).expect("scan valid bytes");
        std::fs::write(&path, &original[..40]).expect("interrupted save");
        let early = cooker.cycle(scan, Duration::ZERO).expect("cycle");
        // Published without its map, the model would lose its colour for as long as the save takes.
        let failed: Vec<_> = early.failed.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(failed, ["a", "a 0", "a#0.colour"]);
        assert_eq!((early.notes.len(), early.published), (0, None));
        std::fs::write(&path, original).expect("finished save");
        let now = SystemTime::now() + Duration::from_secs(2);
        let whole = cooker
            .sweep(now, || true)
            .expect("sweep")
            .expect("restoration is a change");
        assert_eq!((whole.failed.len(), whole.notes.len()), (0, 0));
        assert!(whole.published.is_some());
    }

    #[test]
    fn legacy_grid_refusal_keeps_the_font_private_and_publishes_new_siblings() {
        for (rename, legacy_refused_first) in [(false, false), (true, false), (false, true)] {
            let root = thrum_test_support::Scratch::new("legacy-grid");
            let source = root.join("source");
            let folder = source.join("hud");
            std::fs::create_dir_all(&folder).expect("font folder");
            let grid = folder.join("grid.png");
            let icon = folder.join("icon.png");
            crate::demo::write_checker_png(&grid, 8, [200, 20, 40]).expect("grid");
            crate::demo::write_checker_png(&icon, 4, [20, 200, 40]).expect("public icon");
            let description = folder.join("font.json");
            let original = r#"{"kind":"pixel","file":"grid.png","cell":[4,4],"baseline":3,"characters":[{"character":"A","cell":[0,0],"advance":4}]}"#;
            std::fs::write(&description, original).expect("font description");
            let open = || {
                Cooker::open(CookConfig {
                    source: source.clone(),
                    store: root.join("store"),
                    profiles: Profile::ALL.to_vec(),
                    quality: Quality::Fast,
                    durability: Durability::Process,
                })
                .expect("open store")
            };
            let mut cooker = open();
            assert_eq!(cooker.cook_all().expect("initial cook").failed, []);
            // Select a legacy manifest with the same products and original cook records.
            let products = cooker.published.clone();
            let legacy = cooker.publish(&products, &FontInputs::new()).unwrap();
            let reader = cooker.store().clone();
            let before = reader.load_manifest(&legacy).unwrap();
            assert!(before.font_inputs().is_none());
            drop(cooker);

            let edit = if rename {
                original
                    .replace("grid.png", "icon.png")
                    .replace("[4,4]", "[3,3]")
            } else {
                original.replace("[4,4]", "[3,3]")
            };
            std::fs::write(&description, edit).expect("refused edit");
            if rename {
                crate::demo::write_checker_png(&icon, 4, [40, 200, 20])
                    .expect("edit proposed input");
            }
            if legacy_refused_first {
                // The old cooker writes the edited hashes after refusing the font, without
                // changing the published manifest or creating a successful action for the edit.
                let mut stat = StatCache::default();
                stat.scan_all(&source).expect("legacy scan of refused edit");
                stat.save(&root.join("store/stat-cache.bin"))
                    .expect("legacy stat save");
            }
            let refused = |report: &CookReport| {
                assert!(report.failed.iter().any(|(name, reason)| {
                    name == "hud" && reason.contains("pixel font cells must divide the image")
                }));
            };
            if !legacy_refused_first {
                let report = open().cook_all().expect("refuse font");
                refused(&report);
                assert!(report.published.is_none());
            }
            assert_eq!(reader.read_head().unwrap(), Some(legacy));

            crate::demo::write_checker_png(&folder.join("badge.png"), 4, [20, 40, 200])
                .expect("add an independent sibling in a later save");
            let notes = Path::new("notes.txt");
            std::fs::write(source.join(notes), "unrelated edit").expect("unrelated source");
            let report = open().cook_all().expect("reopen and cook the badge");
            refused(&report);
            let next = report.published.expect("badge publishes during refusal");
            let after = reader.load_manifest(&next).unwrap();
            assert_eq!(
                after.resolve("hud", &[Profile::Portable]),
                before.resolve("hud", &[Profile::Portable])
            );
            if legacy_refused_first {
                assert!(after.font_inputs().is_none());
                let saved = StatCache::load(&root.join("store/stat-cache.bin"));
                assert_eq!(
                    saved.hash(notes),
                    Some(ContentHash::of(b"unrelated edit")),
                    "unrelated scan entries still advance while ownership is unresolved"
                );
            } else {
                assert_eq!(
                    after.font_inputs(),
                    Some(br#"{"hud":"hud/grid"}"#.as_slice())
                );
            }
            assert!(!after.entries().any(|entry| entry.name == "hud/grid"));
            for profile in Profile::ALL {
                assert!(
                    after
                        .entries()
                        .any(|entry| entry.name == "hud/badge" && entry.profile == profile)
                );
                assert_eq!(
                    after.resolve("hud/icon", &[profile]),
                    before.resolve("hud/icon", &[profile])
                );
            }
            let report = open()
                .cook_all()
                .expect("reopen after the badge publication");
            refused(&report);
            assert!(report.published.is_none());
            if legacy_refused_first {
                // Another refused scan or unrelated publication must never broaden the
                // legacy candidate set, including for a previously unreadable new sibling.
                let mark = folder.join("mark.png");
                std::fs::write(&mark, b"invalid PNG").expect("add unfinished sibling");
                let report = open().cook_all().expect("refuse the unfinished sibling");
                assert!(report.failed.iter().any(|(name, _)| name == "hud/mark"));
                crate::demo::write_checker_png(&mark, 4, [40, 20, 200]).expect("repair sibling");
                let report = open().cook_all().expect("publish the repaired sibling");
                refused(&report);
                let after = reader.load_manifest(&report.published.unwrap()).unwrap();
                for profile in Profile::ALL {
                    assert!(
                        after
                            .entries()
                            .any(|entry| { entry.name == "hud/mark" && entry.profile == profile })
                    );
                }
                assert!(!after.entries().any(|entry| entry.name == "hud/grid"));
                std::fs::write(&description, original).expect("repair font");
                let report = open().cook_all().expect("publish recovered ownership");
                assert!(report.failed.is_empty(), "{report:?}");
                let after = reader.load_manifest(&report.published.unwrap()).unwrap();
                assert_eq!(
                    after.font_inputs(),
                    Some(br#"{"hud":"hud/grid"}"#.as_slice())
                );
            }
        }
    }

    #[test]
    fn a_source_edited_during_its_cook_is_not_cached_under_the_old_key() {
        let root = thrum_test_support::Scratch::new("cook-race");
        let source = root.join("source");
        std::fs::create_dir_all(&source).expect("dir");
        crate::demo::write_checker_png(&source.join("a.png"), 16, [200, 0, 0]).expect("png");
        let mut cooker = Cooker::open(CookConfig {
            source: source.clone(),
            store: root.join("store"),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open");
        let first = cooker.cook_all().expect("publish the last good texture");
        let first_head = first.published.expect("initial publication");
        let store = thrum_asset::AssetStore::new(root.join("store"));
        assert_eq!(store.read_head().expect("initial HEAD"), Some(first_head));
        crate::demo::write_checker_png(&source.join("a.png"), 16, [0, 200, 0])
            .expect("save that starts the next cook");
        let scan = cooker.stat.scan_all(&source).expect("scan green bytes");
        // The next save lands after the scan hashed the green bytes and before the cooker reads them.
        crate::demo::write_checker_png(&source.join("a.png"), 16, [0, 0, 200]).expect("edit");
        let raced = cooker.cycle(scan, Duration::ZERO).expect("raced cook");
        assert_eq!(
            raced.failed,
            vec![("a".into(), CookError::SourceChanged.to_string())]
        );
        assert!(raced.published.is_none());
        assert_eq!(store.read_head().expect("retained HEAD"), Some(first_head));
        let corrected = cooker.cook_all().expect("cook latest stable bytes");
        assert!(corrected.failed.is_empty(), "{corrected:?}");
        let head = corrected.published.expect("corrected publication");
        assert_eq!(head.generation, first_head.generation + 1);
        assert_ne!(head.manifest, first_head.manifest);
        drop(cooker);
    }
}
