//! The cooked pictures of a ground's soils, read again when somebody saves one.
use std::{collections::BTreeMap, sync::Arc};

use thrum_asset::{ContentHash, Head, Ktx2, ProductBytes, Profile};
use thrum_asset_gpu::CookedSource;
use thrum_land_gpu::SoilPictures;

use crate::level3d::{Soil, SoilAsset};

/// What a soil's two products are called after its name.
const PARTS: [&str; 2] = ["#colour", "#shape"];

/// The soils of the ground that is shown, as they were last cooked.
#[derive(Clone)]
pub(super) struct Cooked {
    source: Option<CookedSource>,
    /// The publication that was read.
    head: Option<Head>,
    held: BTreeMap<&'static str, Held>,
    /// When the store was last asked for a newer one.
    #[cfg(not(target_arch = "wasm32"))]
    asked: Option<std::time::Instant>,
}

#[derive(Clone)]
struct Held {
    products: [ContentHash; 2],
    pictures: Arc<SoilPictures>,
}

/// One publication, wherever it is.
trait Publication {
    fn find(&self, product: &str) -> Option<ContentHash>;
    fn read(&self, product: &ContentHash) -> Option<ProductBytes>;
}

impl Publication for Arc<thrum_asset::RemoteGeneration> {
    fn find(&self, product: &str) -> Option<ContentHash> {
        let entry = self.resolve(product, &[Profile::Portable]);
        entry.map(|entry| entry.product)
    }

    fn read(&self, product: &ContentHash) -> Option<ProductBytes> {
        self.product(product)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Publication for (thrum_asset::AssetStore, thrum_asset::Manifest) {
    fn find(&self, product: &str) -> Option<ContentHash> {
        let entry = self.1.resolve(product, &[Profile::Portable]);
        entry.map(|entry| entry.product)
    }

    fn read(&self, product: &ContentHash) -> Option<ProductBytes> {
        self.0.map(product).ok()
    }
}

impl Cooked {
    pub(super) const fn new(source: Option<CookedSource>) -> Self {
        Self {
            source,
            head: None,
            held: BTreeMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            asked: None,
        }
    }

    pub(super) fn pictures(&self, soil: SoilAsset) -> Option<&Arc<SoilPictures>> {
        self.held.get(soil.label()?).map(|held| &held.pictures)
    }

    /// Read whatever these soils need that is new. It is true when a picture is another one.
    pub(super) fn follow(&mut self, soils: &[Soil]) -> bool {
        let made = |soil: &SoilAsset| SoilAsset::MADE.iter().any(|(made, _)| made == soil);
        let named = soils.iter().map(|soil| soil.made_of);
        let names: Vec<_> = named
            .filter(|soil| !made(soil))
            .filter_map(SoilAsset::label)
            .collect();
        if names.is_empty() {
            return false;
        }
        let missing = names.iter().any(|name| !self.held.contains_key(name));
        let Some((head, publication)) = self.publication(missing) else {
            return false;
        };
        self.head = Some(head);
        let mut changed = false;
        for name in names {
            let found = PARTS.map(|part| publication.find(&format!("{name}{part}")));
            let [Some(colour), Some(shape)] = found else {
                continue;
            };
            let products = [colour, shape];
            if self
                .held
                .get(name)
                .is_some_and(|held| held.products == products)
            {
                continue;
            }
            let [colour, shape] = products.map(|product| {
                publication
                    .read(&product)
                    .and_then(|bytes| Ktx2::open(bytes).ok())
            });
            if let (Some(colour), Some(shape)) = (colour, shape)
                && let Some(pictures) = SoilPictures::new(colour, shape)
            {
                let pictures = Arc::new(pictures);
                self.held.insert(name, Held { products, pictures });
                changed = true;
            }
        }
        changed
    }

    /// The newest publication, when it is not the one that was read or something is `missing`.
    fn publication(&mut self, missing: bool) -> Option<(Head, Box<dyn Publication>)> {
        let fresh = |head: Head| missing || self.head != Some(head);
        match self.source.as_ref()? {
            CookedSource::Remote(feed) => {
                let generation = feed.generation()?;
                let head = generation.head();
                fresh(head)
                    .then(|| -> (Head, Box<dyn Publication>) { (head, Box::new(generation)) })
            }
            #[cfg(target_arch = "wasm32")]
            CookedSource::Store(_) => None,
            #[cfg(not(target_arch = "wasm32"))]
            CookedSource::Store(store) => {
                // A shipped game's store never changes, and a saved picture can wait a moment.
                let now = std::time::Instant::now();
                let rests = self.asked.is_some_and(|asked| {
                    !cfg!(feature = "dev") || now.duration_since(asked).as_millis() < 100
                });
                if rests {
                    return None;
                }
                let store = thrum_asset::AssetStore::new(store);
                let head = store.read_head().ok()??;
                let publication = fresh(head)
                    .then(|| store.load_manifest(&head).ok())
                    .flatten();
                self.asked = Some(now);
                publication.map(|manifest| -> (Head, Box<dyn Publication>) {
                    (head, Box::new((store, manifest)))
                })
            }
        }
    }
}
