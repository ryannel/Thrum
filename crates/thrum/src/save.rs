pub(crate) mod kept;
pub use kept::{Keep, Kept};
#[cfg(all(feature = "play", target_arch = "wasm32"))]
pub(crate) mod browser;
pub(crate) mod params;
pub use params::{Restored, Saves, Saving};

#[cfg(all(feature = "play", target_os = "macos"))]
use std::io::Read;

use serde::{Deserialize, Serialize};
use thrum_core::profile::{Digest, StateBytes, StateReader};

use crate::{
    Error, Result,
    data::{DataReader, DataWriter},
};

/// A stable local slot name, scoped to the game.
///
/// ```
/// use thrum::Slot;
/// assert_ne!(Slot::new("best"), Slot::AUTO);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot(&'static str);

impl Slot {
    /// The default run slot.
    ///
    /// ```
    /// assert_eq!(thrum::Slot::AUTO, thrum::Slot::new("auto"));
    /// ```
    pub const AUTO: Self = Self("auto");

    /// Name a slot using one portable file-name segment.
    ///
    /// ```
    /// let _slot = thrum::Slot::new("progress");
    /// ```
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    pub(crate) const fn name(self) -> &'static str {
        self.0
    }

    pub(crate) fn check(self) -> Result {
        if self.0.is_empty()
            || self.0.len() > 64
            || !self
                .0
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(Error::invalid(
                self.0,
                "use a slot name of 1–64 letters, digits, underscores or hyphens",
            ));
        }
        Ok(())
    }
}

/// The portable data declared by a derived save.
///
/// ```
/// #[derive(thrum::Save)] struct Best(u32);
/// ```
pub trait SaveType: Clone + std::fmt::Debug + PartialEq + Send + Sync + 'static {
    #[doc(hidden)]
    const LAYOUT: u128;
    #[doc(hidden)]
    fn __write(&self, writer: &mut DataWriter<'_, '_>) -> Result;
    #[doc(hidden)]
    fn __check(&self, check: &SaveCheck<'_>) -> Result;
    #[doc(hidden)]
    fn __kept(&self, _: &mut kept::Respawn) -> Result {
        Ok(())
    }
    #[doc(hidden)]
    fn __kept_columns(_: &mut Vec<crate::__derive::Column>) {}

    #[doc(hidden)]
    const VERSION: u32;
    #[doc(hidden)]
    const MAX_BYTES: usize;
    #[doc(hidden)]
    fn __validate(&self) -> Result;
    #[doc(hidden)]
    fn __decode(header: SaveHeader, bytes: &[u8], reader: &mut DataReader<'_, '_>) -> Result<Self>;
}

#[doc(hidden)]
pub struct SaveCheck<'a> {
    pub(crate) content: &'a crate::content::Catalog,
    pub(crate) prefabs: Option<&'a crate::prefab::Catalog>,
}

impl SaveCheck<'_> {
    #[doc(hidden)]
    pub fn data(&self, field: &str, value: &impl crate::Data) -> Result {
        crate::runtime::check_value(value)?;
        self.content.check_value(value, || field.to_owned())
    }
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct SaveHeader {
    pub version: u32,
    schema: u128,
}

const MAGIC: &[u8; 8] = b"THRUMSV1";
pub(crate) const HEADER_BYTES: usize = 8 + 4 + 16 + 8;
#[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
const MAX_PAYLOAD: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct SlotBytes(pub(crate) Vec<u8>);

impl SlotBytes {
    pub(crate) fn read<T: SaveType>(&self, content: &crate::content::Catalog) -> Loaded<T> {
        self.read_at(content, None, crate::Tick::test(0))
    }

    pub(crate) fn read_at<T: SaveType>(
        &self,
        content: &crate::content::Catalog,
        prefabs: Option<&crate::prefab::Catalog>,
        tick: crate::Tick,
    ) -> Loaded<T> {
        let bytes = self.0.as_slice();
        let Some((header, payload)) = bytes.split_at_checked(HEADER_BYTES) else {
            return Loaded::Failed("save header is truncated".into());
        };
        let version = u32::from_le_bytes(header[8..12].try_into().expect("header version"));
        let schema = u128::from_le_bytes(header[12..28].try_into().expect("header layout"));
        let checksum = u64::from_le_bytes(header[28..36].try_into().expect("header digest"));
        if &header[..8] != MAGIC || check_bytes(&header[..28], payload) != checksum {
            return Loaded::Failed("save header or checksum does not match".into());
        }
        if payload.len() > T::MAX_BYTES {
            return Loaded::Failed(format!("save exceeds its {}-byte limit", T::MAX_BYTES));
        }
        if version > T::VERSION {
            return Loaded::Newer { version };
        }
        let Ok(mut encoded) = StateReader::new(payload, T::MAX_BYTES.saturating_mul(4)) else {
            return Loaded::Failed("save payload exceeds its limit".into());
        };
        let mut reader = DataReader::checking(&mut encoded, content);
        reader.2 = Some(tick);
        match T::__decode(SaveHeader { version, schema }, payload, &mut reader).and_then(|value| {
            value.__validate()?;
            value.__check(&SaveCheck { content, prefabs })?;
            Ok(value)
        }) {
            Ok(value) => Loaded::Ready(value),
            Err(error) => Loaded::Failed(error.to_string()),
        }
    }

    pub(crate) fn encode<T: SaveType>(value: &T) -> Result<Self> {
        Self::encode_at(value, crate::Tick::test(0))
    }

    pub(crate) fn encode_at<T: SaveType>(value: &T, tick: crate::Tick) -> Result<Self> {
        let payload = payload_for(value, tick)?;
        let mut bytes = Vec::with_capacity(HEADER_BYTES + payload.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend(T::VERSION.to_le_bytes());
        bytes.extend(T::LAYOUT.to_le_bytes());
        bytes.extend(check_bytes(&bytes, &payload).to_le_bytes());
        bytes.extend_from_slice(&payload);
        Ok(Self(bytes))
    }
}

fn check_bytes(header: &[u8], payload: &[u8]) -> u64 {
    let mut checksum = Digest::default();
    checksum.bytes(header);
    checksum.bytes(payload);
    checksum.finish()
}

fn payload_for<T: SaveType>(value: &T, tick: crate::Tick) -> Result<Vec<u8>> {
    let mut encoded = StateBytes::new(T::MAX_BYTES);
    let mut result = Ok(());
    encoded.record(|digest| {
        let mut writer = DataWriter::new(digest);
        writer.save_tick = Some(tick);
        result = value.__write(&mut writer);
    });
    result?;
    encoded.into_bytes().ok_or_else(|| {
        Error::invalid(
            std::any::type_name::<T>(),
            format!("save exceeds its {}-byte limit", T::MAX_BYTES),
        )
    })
}

#[doc(hidden)]
pub fn read_saved<T: SaveType>(
    header: SaveHeader,
    bytes: &[u8],
    reader: &mut DataReader<'_, '_>,
    read: impl FnOnce(&mut DataReader<'_, '_>) -> Result<T>,
) -> Result<T> {
    let invalid = |why| Error::invalid(std::any::type_name::<T>(), why);
    if header.schema != T::LAYOUT || bytes.len() > T::MAX_BYTES {
        return Err(invalid("save layout or limit does not match its version"));
    }
    let value = read(reader)?;
    if !reader.0.is_finished() {
        return Err(invalid("save value was not consumed whole"));
    }
    Ok(value)
}

#[doc(hidden)]
pub fn read_save_data<T: crate::Data>(
    reader: &mut DataReader<'_, '_>,
    field: &'static str,
) -> Result<T> {
    reader
        .field(field)
        .map_err(|_| Error::invalid(field, reader.issue().unwrap_or("save value is invalid")))
}

/// The result of reading a slot.
///
/// ```
/// let progress: thrum::Loaded<u32> = thrum::Loaded::Missing;
/// assert!(matches!(progress, thrum::Loaded::Missing));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loaded<T> {
    /// Reading has not finished.
    Loading,
    /// The slot is empty.
    Missing,
    /// The value is available.
    Ready(T),
    /// A later version wrote the slot.
    Newer {
        /// The stored version.
        version: u32,
    },
    /// The slot could not be read.
    Failed(String),
}

/// The last write requested for this slot.
///
/// ```
/// let status = thrum::SaveStatus::Idle;
/// assert_eq!(status, thrum::SaveStatus::Idle);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SaveStatus {
    /// No write has been requested.
    #[default]
    Idle,
    /// A write is waiting for storage.
    Writing,
    /// The write finished.
    Written {
        /// The committed tick that supplied the value.
        at: u64,
    },
    /// The last write failed.
    Failed(String),
}

#[derive(Default)]
pub(crate) enum Backend {
    #[default]
    Memory,
    Replay,
    #[cfg(all(feature = "play", target_os = "macos"))]
    Native(std::path::PathBuf),
    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    Browser(browser::Browser),
}

impl Backend {
    pub(crate) fn read(&self, slot: Slot) -> Result<Option<SlotBytes>> {
        let _ = slot;
        match self {
            Self::Memory | Self::Replay => Ok(None),
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Self::Browser(browser) => Ok(browser.read(slot)),
            #[cfg(all(feature = "play", target_os = "macos"))]
            Self::Native(dir) => {
                let path = dir.join(format!("{}.save", slot.name()));
                let error = |why: std::io::Error| {
                    Error::invalid(path.display().to_string(), why.to_string())
                };
                let file = match std::fs::File::open(&path) {
                    Ok(file) => file,
                    Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                    Err(why) => return Err(error(why)),
                };
                let limit = MAX_PAYLOAD + HEADER_BYTES;
                let mut bytes = Vec::new();
                file.take(limit as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(error)?;
                if bytes.len() > limit {
                    return Err(Error::invalid(
                        path.display().to_string(),
                        "file exceeds the save limit",
                    ));
                }
                Ok(Some(SlotBytes(bytes)))
            }
        }
    }

    pub(crate) fn write(&self, slot: Slot, bytes: &SlotBytes) -> Result {
        let _ = (slot, bytes);
        match self {
            Self::Memory | Self::Replay => Ok(()),
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Self::Browser(browser) => {
                browser.enqueue(slot, Some(bytes.clone()));
                Ok(())
            }
            #[cfg(all(feature = "play", target_os = "macos"))]
            Self::Native(dir) => {
                use std::io::Write;
                let path = dir.join(format!("{}.save", slot.name()));
                let error = |why: std::io::Error| {
                    Error::invalid(path.display().to_string(), why.to_string())
                };
                std::fs::create_dir_all(dir).map_err(error)?;
                let temp = dir.join(format!(".{}-{}.tmp", slot.name(), std::process::id()));
                let write = || {
                    let mut file = std::fs::File::create(&temp)?;
                    file.write_all(&bytes.0)?;
                    file.sync_all()?;
                    std::fs::rename(&temp, &path)
                };
                write()
                    .inspect_err(|_| drop(std::fs::remove_file(temp)))
                    .map_err(error)
            }
        }
    }

    pub(crate) const fn asynchronous(&self) -> bool {
        let _ = self;
        #[cfg(all(feature = "play", target_arch = "wasm32"))]
        if matches!(self, Self::Browser(_)) {
            return true;
        }
        false
    }

    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(crate) fn native(package: &str) -> Self {
        std::env::var_os("THRUM_SAVE_DIR")
            .map(Into::into)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| {
                    std::path::PathBuf::from(home)
                        .join("Library/Application Support/Thrum")
                        .join(package)
                })
            })
            .map_or(Self::Memory, Self::Native)
    }
}
