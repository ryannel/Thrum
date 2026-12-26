//! An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.
//!
//! Authoring-only side of Thrum's content-addressed asset loop. Shipping builds never link this
//! package; they read its output through `thrum-asset`.
//!
//! One cook cycle: a [`StatCache`] scan finds changed sources (hashing only files whose stamp
//! changed), each asset's action key (cooker version, profile, settings and exact input hashes)
//! is looked up in the action cache, misses are cooked in parallel into the BLAKE3 [`Cas`], and a
//! new manifest is published by atomically replacing `HEAD`. [`watch`] drives cycles from
//! filesystem events, and [`DevServer`] serves the store to browsers and remote devices.

#![cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        reason = "a failed test names its own line"
    )
)]

mod error;
pub use error::{OriginError, TextureEncodeError, TripwireError};
#[expect(clippy::disallowed_methods, reason = "`InspectError` has the path")]
mod animation;
mod appraisal;
mod audio;
pub mod breakable;
mod cas;
mod cloth;
mod cooker;
pub mod demo;
mod document;
mod face;
mod figure;
mod font;
#[doc(hidden)]
pub mod fs;
#[expect(clippy::disallowed_methods, reason = "`InspectError` has the path")]
pub mod inspect;
mod level;
pub mod lightmap;
mod locomotion;
mod material;
mod mesh;
#[cfg(target_os = "macos")]
pub mod metallib;
mod nav;
pub mod pose;
mod ragdoll;
#[expect(clippy::disallowed_methods, reason = "`ReleaseError` has the path")]
mod release;
mod rig;
mod scenery;
mod server;
mod sheet;
mod soil;
mod solid;
mod stat_cache;
mod texture;
pub mod tripwire;
mod watch;
mod weld;
mod write;

use std::fmt;

pub use animation::AnimationCookReport;
pub use appraisal::{
    Appraisal, BodyPart, Brought, BroughtCamera, BroughtLamp, BroughtMark, BroughtModel, Facing,
    Finding, Picture, Plays, Solidity, Wears, appraise,
};
pub use audio::{AudioKind, cook_audio};
pub use cas::{Cas, Durability, Turn, wait_for};
pub use cloth::ClothFound;
pub use cooker::{
    CookConfig, CookReport, Cooker, CookerCapabilities, ProductSpec, SourceSpec,
    capabilities as cooker_capabilities, classify_source, supported_sources,
};
#[doc(hidden)]
pub use figure::report::{FigureClip, FigureReport, sdk_figure};
pub use nav::{NavCookReport, cook_nav, cook_nav_reaching};
pub use release::{ReleaseConfig, ReleaseError, ReleaseReport, release_folder};
#[doc(hidden)]
pub use scenery::{SceneryFound, sdk_scenery};
pub use server::{AllowedOrigins, DevServer, Publications};
#[doc(hidden)]
pub use sheet::sdk::model::ListedModel;
pub use stat_cache::{RACY_WINDOW_NS, ScanCounts, StatCache};
pub use texture::{Quality, encode_volume};
pub use watch::{DEBOUNCE, MAX_BATCH, WatchEvent, watch, watch_when};

/// The soil a picture under `assets/` belongs to, as its folder: the one it is in, when that is in
/// a folder named `soils`.
#[must_use]
pub fn soil_folder(picture: &std::path::Path) -> Option<&std::path::Path> {
    soil::folder(picture)
}

/// Why the pictures of one folder are no soil, as their names have it.
#[must_use]
pub fn soil_fault<'a>(pictures: impl Iterator<Item = &'a std::path::Path>) -> Option<String> {
    soil::sort(pictures).err()
}

/// What the two pictures cooked from one soil's folder are called in the store.
#[must_use]
pub fn soil_products(soil: &str) -> [String; 2] {
    soil::Part::ALL.map(|part| format!("{soil}{}", part.suffix()))
}

/// Failure of the cooker itself. Per-asset failures are reported in [`CookReport::failed`].
#[derive(Debug)]
pub enum CookError {
    /// Retry the source on the next sweep; it changed after planning.
    SourceChanged,
    /// Filesystem failure.
    Io(std::io::Error),
    /// A source file could not be imported.
    Source(String),
    /// A glTF file holds something no reader of it can use.
    Unreadable {
        /// What is wrong with the file.
        reason: String,
        /// What its author can do about it, as one instruction.
        remedy: &'static str,
    },
    /// A model's `.figure.ron`, or a motion file that it names, cannot be used.
    Figure {
        /// The `.figure.ron`.
        file: std::path::PathBuf,
        /// The line and column it is about, from 1.
        place: [usize; 2],
        /// What is wrong, as one sentence without its full stop.
        reason: String,
        /// What its author can do about it, as one instruction.
        remedy: String,
    },
    /// A mesh source could not be parsed or its buffers imported.
    MeshImport {
        /// Source path when the import is from a file rather than planned bytes.
        path: Option<std::path::PathBuf>,
        /// Original glTF parser or importer failure.
        source: gltf::Error,
    },
    /// An authored texture could not be decoded.
    ImageImport(image::ImageError),
    /// A texture encoder refused its configuration or input.
    TextureEncode(TextureEncodeError),
    /// A cooked product failed runtime validation.
    Product(thrum_asset::AssetError),
    /// An audio product failed runtime validation.
    AudioProduct(thrum_asset::audio::AudioProductError),
    /// The filesystem watcher failed.
    Watch(notify::Error),
    /// The filesystem event stream ended; restart the watcher.
    WatchDisconnected,
    /// A profile cannot represent this source, so the asset publishes without that profile's
    /// product and loaders select its portable one.
    Refused(String),
}

impl fmt::Display for CookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceChanged => {
                f.write_str("source changed during cook; retry on the next sweep")
            }
            Self::Io(error) => write!(f, "cook I/O failed: {error}"),
            Self::Source(reason) => write!(f, "source import failed: {reason}"),
            Self::Unreadable { reason, remedy } => {
                write!(f, "source import failed: {reason}. {remedy}")
            }
            Self::Figure {
                file,
                place: [line, column],
                reason,
                remedy,
            } => write!(
                f,
                "{}:{line}:{column}: T0625: {reason}. {remedy}",
                file.display()
            ),
            Self::MeshImport { path, source } => {
                // An error of a file names the file itself.
                if let Some(path) = path
                    && !matches!(source, gltf::Error::Io(_))
                {
                    write!(f, "source import failed: {}: {source}", path.display())
                } else {
                    write!(f, "source import failed: {source}")
                }
            }
            Self::ImageImport(source) => write!(f, "source image import failed: {source}"),
            Self::TextureEncode(source) => write!(f, "texture encode failed: {source}"),
            Self::Product(error) => write!(f, "cooked product refused: {error}"),
            Self::AudioProduct(error) => write!(f, "cooked product refused: {error}"),
            Self::Watch(reason) => write!(f, "watcher failed: {reason}"),
            Self::WatchDisconnected => {
                f.write_str("watcher event stream disconnected; restart the watcher")
            }
            Self::Refused(reason) => write!(f, "profile refused: {reason}"),
        }
    }
}

impl std::error::Error for CookError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Product(error) => Some(error),
            Self::AudioProduct(error) => Some(error),
            Self::Watch(error) => Some(error),
            Self::MeshImport { source, .. } => Some(source),
            Self::ImageImport(error) => Some(error),
            Self::TextureEncode(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for CookError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<thrum_asset::AssetError> for CookError {
    fn from(error: thrum_asset::AssetError) -> Self {
        Self::Product(error)
    }
}

impl From<thrum_asset::audio::AudioProductError> for CookError {
    fn from(error: thrum_asset::audio::AudioProductError) -> Self {
        Self::AudioProduct(error)
    }
}

/// Whether the game command lists a file as a model.
#[doc(hidden)]
#[must_use]
pub fn is_sdk_model(path: &std::path::Path) -> bool {
    sheet::sdk::model::is_model(path)
}

/// What a running game knows of one model, or `None` when the file cannot be read as one.
///
/// # Errors
/// Reports a file outside `root`.
#[doc(hidden)]
pub fn sdk_model(
    root: &std::path::Path,
    path: &std::path::Path,
) -> Result<Option<ListedModel>, std::path::StripPrefixError> {
    sheet::sdk::model::listed(root, path)
}

/// One part of a model, as its file names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartName {
    /// The node that places it.
    pub node: Option<String>,
    /// The mesh that it is a piece of.
    pub mesh: Option<String>,
    /// The material it wears.
    pub material: Option<String>,
}

/// The parts of a model in the order that a picture's copies draw them.
///
/// # Errors
/// Reports a file that cannot be read as a model.
#[doc(hidden)]
pub fn sdk_parts(path: &std::path::Path) -> Result<Vec<PartName>, CookError> {
    mesh::names(path)
}

/// Render the typed SDK asset inventory as JSON for the game command.
///
/// # Errors
/// Reports an unreadable source folder or a failure to encode the inventory.
#[doc(hidden)]
pub fn sdk_catalog(root: &std::path::Path) -> Result<(String, bool), Box<dyn std::error::Error>> {
    sheet::sdk::catalog(root)
}
