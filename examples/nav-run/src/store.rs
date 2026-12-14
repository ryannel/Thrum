//! The reference trek's tile store connected to a cooked store: each tile's
//! bytes are looked up by identity in the store's published manifest and
//! read through `thrum-asset`, with their content address checked.

use std::collections::BTreeMap;

use serde_json::json;
use thrum_asset::{ContentHash, Manifest, ProductBytes};
use thrum_nav::{TileId, TileStore};

/// Where the products a manifest names are read from.
enum Products {
    /// A cooked store on this device's filesystem.
    #[cfg(not(target_arch = "wasm32"))]
    Store(thrum_asset::AssetStore),
    /// Products handed over by content address, as the browser is given them.
    Given(BTreeMap<ContentHash, Vec<u8>>),
}

/// Why a cooked store could not be read or written.
#[derive(Debug)]
pub enum StoreError {
    /// The store has never published, so there are no tiles to read.
    Unpublished,
    /// The store, its manifest or a product was refused or could not be read.
    Asset(thrum_asset::AssetError),
    /// Given text that is not the hexadecimal or JSON the browser is handed.
    Malformed(&'static str),
    /// The nav cook could not write the store.
    #[cfg(target_os = "macos")]
    Cook(thrum_cook::CookError),
    /// The cook's folder could not be made.
    #[cfg(not(target_arch = "wasm32"))]
    Io(std::io::Error),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unpublished => {
                f.write_str("the cooked store has no publication; run the nav cook first")
            }
            Self::Asset(error) => write!(f, "the cooked store is refused: {error}"),
            Self::Malformed(what) => write!(f, "the given store is malformed: {what}"),
            #[cfg(target_os = "macos")]
            Self::Cook(error) => write!(f, "the nav cook failed: {error}"),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Io(error) => write!(f, "the cook's folder cannot be made: {error}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Asset(error) => Some(error),
            #[cfg(target_os = "macos")]
            Self::Cook(error) => Some(error),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Io(error) => Some(error),
            Self::Unpublished | Self::Malformed(_) => None,
        }
    }
}

#[cfg(target_os = "macos")]
impl From<thrum_cook::CookError> for StoreError {
    fn from(error: thrum_cook::CookError) -> Self {
        Self::Cook(error)
    }
}

impl From<thrum_asset::AssetError> for StoreError {
    fn from(error: thrum_asset::AssetError) -> Self {
        Self::Asset(error)
    }
}

/// A cooked store seen as the nav build's tile store.
pub struct CookedTiles {
    manifest: Manifest,
    products: Products,
}

impl CookedTiles {
    /// The published manifest of a cooked store on this device.
    ///
    /// # Errors
    /// The store has no publication or its manifest is refused.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(root: &std::path::Path) -> Result<Self, StoreError> {
        let store = thrum_asset::AssetStore::new(root);
        let head = store.read_head()?.ok_or(StoreError::Unpublished)?;
        let manifest = store.load_manifest(&head)?;
        Ok(Self {
            manifest,
            products: Products::Store(store),
        })
    }

    /// A manifest and its products, each in hexadecimal: the products as a
    /// JSON object from content address to bytes.
    ///
    /// # Errors
    /// Text that is not hexadecimal, or a manifest that is refused.
    pub fn given(manifest_hex: &str, products_json: &str) -> Result<Self, StoreError> {
        let manifest = Manifest::parse(ProductBytes::copy_from(&unhex(manifest_hex)?))?;
        let listed: BTreeMap<String, String> = serde_json::from_str(products_json)
            .map_err(|_| StoreError::Malformed("the products are not a JSON object of strings"))?;
        let mut products = BTreeMap::new();
        for (hash, bytes) in listed {
            let hash = ContentHash::from_hex(&hash).ok_or(StoreError::Malformed(
                "a product address is not hexadecimal",
            ))?;
            products.insert(hash, unhex(&bytes)?);
        }
        Ok(Self {
            manifest,
            products: Products::Given(products),
        })
    }

    /// Nav tile products the manifest binds.
    pub fn nav_tiles(&self) -> usize {
        self.manifest
            .entries()
            .filter(|entry| entry.kind == thrum_asset::ProductKind::NavTile)
            .count()
    }
}

impl TileStore for CookedTiles {
    fn fetch(&self, identity: TileId) -> Option<Vec<u8>> {
        let entry = self.manifest.nav_tile(identity.0)?;
        let bytes = match &self.products {
            #[cfg(not(target_arch = "wasm32"))]
            Products::Store(store) => store.map(&entry.product).ok()?.to_vec(),
            Products::Given(products) => products.get(&entry.product)?.clone(),
        };
        entry.product.verify(&bytes).ok()?;
        Some(bytes)
    }
}

/// The published manifest of the cooked store at `root` and every nav tile
/// product it binds, each in hexadecimal, as JSON for the browser.
///
/// # Errors
/// The store cannot be read.
#[cfg(not(target_arch = "wasm32"))]
pub fn pack(root: &std::path::Path) -> Result<String, StoreError> {
    let store = thrum_asset::AssetStore::new(root);
    let head = store.read_head()?.ok_or(StoreError::Unpublished)?;
    let manifest = store.map(&head.manifest)?;
    let parsed = store.load_manifest(&head)?;
    let mut products = serde_json::Map::new();
    for entry in parsed
        .entries()
        .filter(|entry| entry.kind == thrum_asset::ProductKind::NavTile)
    {
        let bytes = store.map(&entry.product)?;
        products.insert(entry.product.to_hex(), hex(&bytes).into());
    }
    Ok(json!({ "manifest": hex(&manifest), "products": serde_json::Value::Object(products).to_string() })
        .to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            write!(out, "{byte:02x}").expect("writing to a String");
            out
        })
}

fn unhex(text: &str) -> Result<Vec<u8>, StoreError> {
    if !text.len().is_multiple_of(2) {
        return Err(StoreError::Malformed("odd hexadecimal length"));
    }
    (0..text.len())
        .step_by(2)
        .map(|at| {
            text.get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or(StoreError::Malformed("not hexadecimal"))
        })
        .collect()
}

/// The stored trek's counts as JSON.
pub(crate) fn counts(store: &trek_3d::StoreCounts, nav_tiles: usize) -> serde_json::Value {
    json!({
        "nav_tile_products": nav_tiles,
        "stored": store.stored,
        "built": store.built,
        "refused": store.refused,
        "first_close_tick": store.first_close,
        "built_before_close": store.built_before_close,
        "built_beyond_gate": store.built_beyond_gate.len(),
    })
}

/// Cook the trek's level, gate open, for both nav agents out to the trek's
/// interest radius into a cooked store at `root`, and report the cook as JSON.
///
/// # Errors
/// The cooker cannot open or write the store.
#[cfg(target_os = "macos")]
pub fn cook_trek(root: &std::path::Path) -> Result<String, StoreError> {
    use thrum_cook::{CookConfig, Cooker, Durability, Quality, cook_nav_reaching};
    use thrum_nav::NavLevel;
    let source = root.join("source");
    std::fs::create_dir_all(&source).map_err(StoreError::Io)?;
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: root.join("store"),
        profiles: vec![thrum_asset::Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })?;
    let level = thrum_nav_fixtures::levels::strip();
    let report = cook_nav_reaching(
        &mut cooker,
        &[NavLevel::new(&level)],
        &trek_3d::agents(),
        trek_3d::INTEREST_RADIUS,
    )?;
    Ok(json!({
        "store": root.join("store"),
        "tiles": report.tiles,
        "built": report.built,
        "bytes": report.bytes,
        "build_ms": report.build_time.as_secs_f64() * 1e3,
        "generation": report.published.map(|head| head.generation),
    })
    .to_string())
}
