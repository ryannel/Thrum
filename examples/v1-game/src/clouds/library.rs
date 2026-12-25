use std::sync::{Arc, Mutex};
use thrum_asset_gpu::{CookedAssets, CookedConfig, CookedSource, CookedStats, LeaseRequest};
use thrum_cloud_model::{PlacedLibrary, State};
use thrum_clouds::{Shade, ShadeConfig, ShapesConfig};

pub(crate) const NAMES: [&str; 2] = ["cloud-library", "cloud-growth"];

/// Clouds of a game's own making, each at its place in the weather that the game starts with.
#[derive(Clone, Debug)]
pub struct PlacedSky {
    source: CookedSource,
    library: Arc<PlacedLibrary>,
    initial: State,
    capacity: usize,
    profile: Option<ShadeConfig>,
    stats: Arc<Mutex<Option<Arc<Mutex<CookedStats>>>>>,
}

impl PlacedSky {
    /// Use a game-authored initial weather state whose library is already attached.
    ///
    /// # Errors
    /// Rejects a state past tick zero or without a placed library.
    pub fn from_state(
        source: CookedSource,
        state: State,
        capacity: usize,
    ) -> Result<Self, thrum_cloud_model::Error> {
        let library = state.library().ok_or(thrum_cloud_model::Error::Missing)?;
        if state.tick() != 0 || capacity > 16 {
            return Err(thrum_cloud_model::Error::Invalid);
        }
        Ok(Self {
            source,
            library: Arc::new(library.clone()),
            initial: state,
            capacity,
            profile: None,
            stats: Arc::default(),
        })
    }

    /// Use game-authored weather and shadow resolutions for this placement scene.
    #[must_use]
    pub fn with_profile(mut self, profile: ShadeConfig) -> Self {
        self.profile = Some(profile);
        self
    }

    pub(crate) fn profile(&self) -> Option<&ShadeConfig> {
        self.profile.as_ref()
    }

    /// Current placed-stack residency observations, once the scene is prepared.
    pub fn residency(&self) -> Option<Arc<Mutex<CookedStats>>> {
        self.stats.lock().ok()?.clone()
    }

    pub(crate) fn state(&self) -> State {
        self.initial.clone()
    }

    pub(crate) fn shade(&self, shade: Shade) -> Result<(CookedAssets, Shade), String> {
        let mut config = CookedConfig::new(self.source.clone(), Vec::new());
        config.leased = NAMES
            .map(|name| LeaseRequest {
                name: name.to_owned(),
                dimension: wgpu::TextureDimension::D3,
            })
            .into();
        let assets = CookedAssets::new(config).map_err(|error| error.to_string())?;
        let shade = shade
            .with_shapes(ShapesConfig {
                library: Arc::clone(&self.library),
                lease: assets.lease(),
                range: [8_000.0, 19_000.0],
                capacity: self.capacity,
            })
            .map_err(|error| error.to_string())?;
        *self
            .stats
            .lock()
            .map_err(|_| "placed residency report unavailable")? = Some(assets.stats());
        Ok((assets, shade))
    }
}
