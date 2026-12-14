//! The cooked store connected to the nav build's tile store (NAVIGATION
//! mechanism 8): nav tile products looked up in a cooked publication by tile
//! identity, mapped natively or fetched from a dev server in the browser, and
//! a log of one walk's tiles for the store records of WP3.7 and WP3.8.
//!
//! Each lookup is logged with the time from the nav build asking for the
//! tile's bytes to having them. The record decodes every tile it took again
//! to give its digest and the time decoding takes; the walk's own decode is
//! inside [`thrum_nav::NavMesh::ready`].

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use thrum_asset::{AssetError, Head, Manifest, RemoteGeneration};
use thrum_core::profile::Number;
use thrum_nav::{BuildJob, NavTile, TileId, TileStore, level_tiles, tile_price};
use valley_walk_3d::{ValleyWalk, WalkLevels, WalkTick};

use super::{NavValley, walker};

/// Milliseconds on a clock that runs on every target: the page's performance
/// clock in the browser, and a monotonic clock natively.
#[must_use]
pub fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.performance())
            .map_or(0.0, |performance| performance.now())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64()
            * 1e3
    }
}

/// Why a cooked store could not be opened as a tile store.
#[derive(Debug)]
pub enum NavStoreError {
    /// The store has published nothing.
    Unpublished,
    /// The store's head or manifest could not be read.
    Asset(AssetError),
}

impl std::fmt::Display for NavStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unpublished => f.write_str("the nav tile store has no publication"),
            Self::Asset(error) => write!(f, "the nav tile store could not be read: {error}"),
        }
    }
}

impl std::error::Error for NavStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unpublished => None,
            Self::Asset(error) => Some(error),
        }
    }
}

impl From<AssetError> for NavStoreError {
    fn from(error: AssetError) -> Self {
        Self::Asset(error)
    }
}

enum Source {
    #[cfg(not(target_arch = "wasm32"))]
    Mapped {
        store: thrum_asset::AssetStore,
        head: Head,
        manifest: Manifest,
    },
    Fetched(Arc<RemoteGeneration>),
}

impl Source {
    fn head(&self) -> Head {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Mapped { head, .. } => *head,
            Self::Fetched(generation) => generation.head(),
        }
    }

    fn manifest(&self) -> &Manifest {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Mapped { manifest, .. } => manifest,
            Self::Fetched(generation) => generation.manifest(),
        }
    }

    fn bytes(&self, identity: TileId) -> Option<Vec<u8>> {
        let entry = self.manifest().nav_tile(identity.0)?;
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Mapped { store, .. } => store.map(&entry.product).ok().map(|b| b.to_vec()),
            Self::Fetched(generation) => generation.product(&entry.product).map(|b| b.to_vec()),
        }
    }
}

/// One tile's bytes as the store gave them.
struct Taken {
    bytes: Vec<u8>,
    request_to_bytes_ms: f64,
    lookup_ms: f64,
}

#[derive(Default)]
struct Lookups {
    asked: BTreeMap<TileId, f64>,
    taken: BTreeMap<TileId, Taken>,
    missing: usize,
}

/// A cooked publication's nav tile products as the nav build's tile store.
pub struct CookedTiles {
    source: Source,
    lookups: Mutex<Lookups>,
}

impl CookedTiles {
    /// The publication at a cooked store's head, mapped.
    ///
    /// # Errors
    /// A store with no publication, or a head or manifest that cannot be read.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(root: &std::path::Path) -> Result<Self, NavStoreError> {
        let store = thrum_asset::AssetStore::new(root);
        let head = store.read_head()?.ok_or(NavStoreError::Unpublished)?;
        let manifest = store.load_manifest(&head)?;
        Ok(Self::with(Source::Mapped {
            store,
            head,
            manifest,
        }))
    }

    /// A generation fetched from a dev server.
    #[must_use]
    pub fn fetched(generation: Arc<RemoteGeneration>) -> Self {
        Self::with(Source::Fetched(generation))
    }

    fn with(source: Source) -> Self {
        Self {
            source,
            lookups: Mutex::new(Lookups::default()),
        }
    }

    /// The publication's record.
    #[must_use]
    pub fn head(&self) -> Head {
        self.source.head()
    }

    fn lookups(&self) -> std::sync::MutexGuard<'_, Lookups> {
        self.lookups.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The tiles this store gave, each decoded again at its place in the
    /// selection: identity, place, digest, bytes and times.
    fn taken_rows(&self, places: &BTreeMap<TileId, [i32; 2]>) -> (Vec<Value>, f64, usize) {
        let agent = walker();
        let lookups = self.lookups();
        let mut rows = Vec::new();
        let mut decode_ms = 0.0;
        let mut bytes = 0;
        for (identity, taken) in &lookups.taken {
            let Some(&coord) = places.get(identity) else {
                rows.push(json!({ "identity": hex(*identity), "coord": null }));
                continue;
            };
            let start = now_ms();
            let tile = NavTile::from_stored(&agent, coord, *identity, &taken.bytes);
            let elapsed = now_ms() - start;
            decode_ms += elapsed;
            bytes += taken.bytes.len();
            rows.push(json!({
                "identity": hex(*identity),
                "coord": coord,
                "bytes": taken.bytes.len(),
                "digest": tile.as_ref().ok().map(|t| format!("{:016x}", t.digest())),
                "decodes": tile.is_ok(),
                "decode_ms": elapsed,
                "lookup_ms": taken.lookup_ms,
                "request_to_bytes_ms": taken.request_to_bytes_ms,
            }));
        }
        (rows, decode_ms, bytes)
    }
}

impl TileStore for CookedTiles {
    fn request(&self, identity: TileId) {
        let now = now_ms();
        self.lookups().asked.entry(identity).or_insert(now);
    }

    fn fetch(&self, identity: TileId) -> Option<Vec<u8>> {
        let start = now_ms();
        let bytes = self.source.bytes(identity);
        let end = now_ms();
        let mut lookups = self.lookups();
        let Some(bytes) = bytes else {
            lookups.missing += 1;
            return None;
        };
        let asked = lookups.asked.get(&identity).copied().unwrap_or(start);
        lookups.taken.entry(identity).or_insert_with(|| Taken {
            bytes: bytes.clone(),
            request_to_bytes_ms: end - asked,
            lookup_ms: end - start,
        });
        Some(bytes)
    }
}

/// A tile identity in hexadecimal, as the nav tile product's name gives it.
#[must_use]
pub fn hex(identity: TileId) -> String {
    format!("{:016x}{:016x}", identity.0[0], identity.0[1])
}

/// Where each tile of the selection lies, by identity, in both gate states:
/// every tile of the selection's ground, and every tile within `reach` of it
/// in world units, as the nav cook reaching that far cooks.
#[must_use]
pub fn tile_places(valley: &NavValley, reach: Number) -> BTreeMap<TileId, [i32; 2]> {
    let agent = walker();
    let rings = (reach / agent.tile_size()).ceil().to_i32().max(0) + 1;
    let mut places = BTreeMap::new();
    for closed in [false, true] {
        let level = valley.level(closed);
        let ground = level_tiles(level, &agent);
        let Some(&first) = ground.first() else {
            continue;
        };
        let (mut low, mut high) = (first, first);
        for coord in &ground {
            for axis in 0..2 {
                low[axis] = low[axis].min(coord[axis]);
                high[axis] = high[axis].max(coord[axis]);
            }
        }
        for z in low[1] - rings..=high[1] + rings {
            for x in low[0] - rings..=high[0] + rings {
                let coord = [x, z];
                places.insert(tile_price(level, &agent, coord).identity, coord);
            }
        }
    }
    places
}

/// What one walk did with its tiles: where their bytes came from, before and
/// after the gate closed, the time building them, and each built tile's digest.
#[derive(Debug, Clone, Default)]
pub struct WalkLog {
    /// Ticks walked.
    pub ticks: u64,
    /// Whether the walker reached its goal.
    pub arrived: bool,
    /// The walk tick the gate closed on.
    pub gate_closed_at: Option<u64>,
    /// Tiles built before the gate closed.
    pub built_before_gate: usize,
    /// Tiles built.
    pub built: usize,
    /// Tiles taken from the store.
    pub stored: usize,
    /// Store bytes refused and built instead.
    pub refused: usize,
    /// Time spent building tiles, in milliseconds.
    pub build_ms: f64,
    /// Time spent in the walk's ticks, in milliseconds.
    pub walk_ms: f64,
    /// Each built tile's digest, by identity.
    pub built_digests: BTreeMap<TileId, u64>,
}

impl WalkLog {
    /// One tick of `walk`, asking `store` for tiles and building the rest in
    /// turn, logged.
    pub fn tick(
        &mut self,
        walk: &mut ValleyWalk,
        levels: WalkLevels<'_>,
        store: &dyn TileStore,
    ) -> WalkTick {
        let mut build_ms = 0.0;
        let mut digests = Vec::new();
        let start = now_ms();
        let report = walk.tick_with_store(levels, store, |jobs: &mut [BuildJob], build| {
            let start = now_ms();
            jobs.iter_mut().for_each(build);
            build_ms = now_ms() - start;
            digests.extend(
                jobs.iter()
                    .filter_map(|job| job.tile.as_ref().map(|t| (job.identity, t.digest()))),
            );
        });
        self.walk_ms += now_ms() - start;
        self.build_ms += build_ms;
        self.built_digests.extend(digests);
        self.ticks = walk.ticks();
        self.arrived = walk.arrived();
        if report.gate_closed {
            self.gate_closed_at = Some(walk.ticks());
        }
        if self.gate_closed_at.is_none() {
            self.built_before_gate += report.built;
        }
        self.built += report.built;
        self.stored += report.stored;
        self.refused += report.refused;
        report
    }

    /// The run's record: counts, times and each tile's digest. `reach` is
    /// the walk's interest radius and `store` the store it read, if any.
    #[must_use]
    pub fn record(&self, valley: &NavValley, reach: Number, store: Option<&CookedTiles>) -> Value {
        let places = tile_places(valley, reach);
        let built: Vec<Value> = self
            .built_digests
            .iter()
            .map(|(identity, digest)| {
                json!({
                    "identity": hex(*identity),
                    "coord": places.get(identity),
                    "digest": format!("{digest:016x}"),
                })
            })
            .collect();
        let mut record = json!({
            "ticks": self.ticks,
            "arrived": self.arrived,
            "gate_closed_at_tick": self.gate_closed_at,
            "tiles": {
                "stored": self.stored,
                "built": self.built,
                "refused": self.refused,
                "built_before_gate": self.built_before_gate,
            },
            "build_ms": self.build_ms,
            "decode_ms": 0.0,
            "walk_ms": self.walk_ms,
            "tiles_built": built,
        });
        if let Some(store) = store {
            let (taken, decode_ms, bytes) = store.taken_rows(&places);
            let head = store.head();
            let lookups = store.lookups();
            let asked = lookups.asked.len();
            let missing = lookups.missing;
            drop(lookups);
            record["decode_ms"] = decode_ms.into();
            record["store"] = json!({
                "root": head.manifest.to_hex(),
                "generation": head.generation,
                "asked": asked,
                "missing": missing,
                "taken_bytes": bytes,
            });
            record["tiles_taken"] = taken.into();
        }
        record
    }
}
