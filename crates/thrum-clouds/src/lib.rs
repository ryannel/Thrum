//! GPU weather products. The game supplies the field's type data and committed state.
mod field_overlay;
mod ground;
mod layer;
pub use field_overlay::FieldOverlay;
mod noise;
mod open_sky;
mod shade;
mod shapes;
mod sun_path;
mod weather;
mod weather_volume;

pub use ground::{GroundConfig, GroundField, GroundProducts};
pub use layer::front::{FrontReport, front_extinction};
pub use layer::light_cache::{LightRecord, LocalLight, NoLightCache};
pub use layer::{SkyProducts, SkyProfile};
pub use open_sky::OpenSky;
#[cfg(target_arch = "wasm32")]
pub use shade::{CloudSubmission, HeapedRecord, VolumeSubmission};
pub use shade::{Shade, ShadeConfig, WeatherInput, WeatherPublisher, WeatherVolumeReadback};
pub use shapes::{ShapesConfig, ShapesReport};
pub use sun_path::{SunLevel, SunPath, SunProfile};
pub use weather::{RowStamp, WeatherMap, WeatherProfile, far_form};
pub use weather_volume::{
    CoarseLevel, CoarseRecord, HeapedReader, WeatherVolume, WeatherVolumeKeys,
    WeatherVolumeProfile, WeatherVolumeVoxel,
};

/// Stable identity of the heaped form used by the weather map and volume.
pub fn form_digest() -> &'static str {
    use sha2::{Digest as _, Sha256};
    static DIGEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        let mut hash = Sha256::new();
        let renderer = [
            far_form(),
            include_str!("weather.rs"),
            include_str!("weather.wgsl"),
            include_str!("weather/plume_column.wgsl"),
            include_str!("weather_volume/geometry.rs"),
            include_str!("weather_volume/plume.wgsl"),
            include_str!("weather_volume/fill.wgsl"),
            weather_volume::READ_SHADER,
            include_str!("weather_volume/threshold.wgsl"),
            include_str!("weather_volume/material.wgsl"),
            include_str!("noise.rs"),
            include_str!("weather_volume/density.wgsl"),
            include_str!("weather_volume/far.rs"),
            include_str!("layer/trace.wgsl"),
            include_str!("layer/trace_library.wgsl"),
            include_str!("layer/light_cache.wgsl"),
            include_str!("layer/source_light.wgsl"),
            include_str!("layer/sun.wgsl"),
            include_str!("layer/sun_windows.wgsl"),
            include_str!("layer/resolve.wgsl"),
            include_str!("layer/compose.wgsl"),
            include_str!("layer/stop_pixels.wgsl"),
            include_str!("layer/cube.wgsl"),
            include_str!("layer/overlay.wgsl"),
            include_str!("sun_path.wgsl"),
        ];
        for source in thrum_cloud_model::heaped_form_sources()
            .into_iter()
            .chain(renderer)
        {
            hash.update((source.len() as u64).to_le_bytes());
            hash.update(source);
        }
        hash.update(thrum_cloud_model::HEAPED_PLUME_PROFILES);
        format!("{:x}", hash.finalize())
    })
}

/// Identify the rendering form together with the scenario's form selectors.
pub fn form_digest_with_settings(settings: &[u64]) -> String {
    use sha2::{Digest as _, Sha256};
    let mut hash = Sha256::new();
    hash.update(form_digest());
    for setting in settings {
        hash.update(setting.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
}

/// A rejected GPU product configuration.
#[derive(Debug)]
pub enum Error {
    /// The presentation mailbox is unavailable.
    InputUnavailable,
    /// Invalid CPU weather data.
    Model(thrum_cloud_model::Error),
    /// An authored dimension or precision range is unsupported.
    Unsupported(&'static str),
    /// The prepared device has insufficient capacity for a cloud product.
    DeviceLimit(&'static str),
    /// A shade was made from other weather than the game's field. It names what differs.
    Disagrees(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InputUnavailable => f.write_str("cloud presentation mailbox is unavailable"),
            Self::Model(error) => write!(f, "cloud model: {error}"),
            Self::Unsupported(reason) | Self::DeviceLimit(reason) => {
                write!(f, "cloud GPU product: {reason}")
            }
            Self::Disagrees(what) => write!(
                f,
                "the shade and the game's cloud field have a different {what}: make both from one"
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Model(error) => Some(error),
            Self::Unsupported(_)
            | Self::DeviceLimit(_)
            | Self::Disagrees(_)
            | Self::InputUnavailable => None,
        }
    }
}
