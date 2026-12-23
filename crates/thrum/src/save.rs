pub(crate) mod kept;
pub use kept::{Keep, Kept};
#[cfg(all(feature = "play", target_arch = "wasm32"))]
pub(crate) mod browser;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod disk;
pub(crate) mod file;
pub(crate) mod params;
#[cfg(test)]
pub(crate) mod tests;
pub use params::{Restored, Saves, Saving};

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
    /// The layout identity written in a slot header.
    /// ```
    /// fn layout<T: thrum::SaveType>() -> u128 { T::LAYOUT }
    /// ```
    const LAYOUT: u128;
    #[doc(hidden)]
    /// The layout this type's slots carried when it still covered how the fields are declared: comments,
    /// attributes and visibility. A slot that has it is read.
    /// ```
    /// fn former<T: thrum::SaveType>() -> u128 { T::FORMER_LAYOUT }
    /// ```
    const FORMER_LAYOUT: u128;
    #[doc(hidden)]
    /// Encode this version’s payload.
    /// ```
    /// fn encode<T: thrum::SaveType>(value: &T, out: &mut thrum::__derive::DataWriter<'_, '_>) -> thrum::Result {
    ///     value.__write(out)
    /// }
    /// ```
    fn __write(&self, writer: &mut DataWriter<'_, '_>) -> Result;
    #[doc(hidden)]
    /// Check the decoded value against the receiving game.
    /// ```
    /// fn check<T: thrum::SaveType>(value: &T, game: &thrum::__derive::SaveCheck<'_>) -> thrum::Result {
    ///     value.__check(game)
    /// }
    /// ```
    fn __check(&self, check: &SaveCheck<'_>) -> Result;
    #[doc(hidden)]
    /// Prepare the kept entities in this slot value.
    /// ```
    /// fn gather<T: thrum::SaveType>(value: &T) -> thrum::Result {
    ///     value.__kept(&mut thrum::__derive::Respawn::default())
    /// }
    /// ```
    fn __kept(&self, _: &mut kept::Respawn) -> Result {
        Ok(())
    }
    #[doc(hidden)]
    /// Declare the component columns read by this capture.
    /// ```
    /// fn columns<T: thrum::SaveType>() -> usize {
    ///     let mut columns = Vec::new();
    ///     T::__kept_columns(&mut columns);
    ///     columns.len()
    /// }
    /// ```
    fn __kept_columns(_: &mut Vec<crate::__derive::Column>) {}

    #[doc(hidden)]
    /// The version that writes this value.
    /// ```
    /// #[derive(thrum::Save)] struct Checkpoint(u32);
    /// assert_eq!(<Checkpoint as thrum::SaveType>::VERSION, 1);
    /// ```
    const VERSION: u32;
    #[doc(hidden)]
    /// The largest permitted payload, excluding the slot header.
    /// ```
    /// #[derive(thrum::Save)] #[save(max_kib = 2)] struct Checkpoint(u32);
    /// assert_eq!(<Checkpoint as thrum::SaveType>::MAX_BYTES, 2048);
    /// ```
    const MAX_BYTES: usize;
    #[doc(hidden)]
    /// Run the authored value validator.
    /// ```
    /// fn validate<T: thrum::SaveType>(value: &T) -> thrum::Result { value.__validate() }
    /// ```
    fn __validate(&self) -> Result;
    #[doc(hidden)]
    /// Decode the payload from its stored version.
    /// ```
    /// fn decode<T: thrum::SaveType>(header: thrum::__derive::SaveHeader, bytes: &[u8], reader: &mut thrum::__derive::DataReader<'_, '_>) -> thrum::Result<T> {
    ///     T::__decode(header, bytes, reader)
    /// }
    /// ```
    fn __decode(header: SaveHeader, bytes: &[u8], reader: &mut DataReader<'_, '_>) -> Result<Self>;
}

#[doc(hidden)]
/// The receiving game’s catalogs for slot validation.
/// ```
/// fn check(_: &thrum::__derive::SaveCheck<'_>) {}
/// ```
pub struct SaveCheck<'a> {
    pub(crate) content: &'a crate::content::Catalog,
    pub(crate) prefabs: Option<&'a crate::prefab::Catalog>,
}

impl SaveCheck<'_> {
    #[doc(hidden)]
    /// Check a decoded field against the game’s catalogs.
    /// ```
    /// fn validate(check: &thrum::__derive::SaveCheck<'_>) -> thrum::Result { check.data("score", &3_u32) }
    /// ```
    pub fn data(&self, field: &str, value: &impl crate::Data) -> Result {
        crate::runtime::check_value(value)?;
        self.content.check_value(value, || field.to_owned())
    }
}

#[doc(hidden)]
#[derive(Clone, Copy)]
/// The identity carried by a slot header.
/// ```
/// fn version(header: thrum::__derive::SaveHeader) -> u32 { header.version }
/// ```
pub struct SaveHeader {
    /// The stored version, before any conversion.
    /// ```
    /// fn version(header: thrum::__derive::SaveHeader) -> u32 { header.version }
    /// ```
    pub version: u32,
    schema: u128,
}

const MAGIC: &[u8; 8] = b"THRUMSV1";
pub(crate) const HEADER_BYTES: usize = 8 + 4 + 16 + 8;
// Read by the native slot backend and the browser's; the cfg is the union of theirs.
#[cfg(any(
    all(
        any(feature = "play", feature = "multiplayer"),
        any(target_os = "macos", target_os = "ios", target_os = "linux")
    ),
    all(feature = "play", target_arch = "wasm32")
))]
const MAX_PAYLOAD: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct SlotBytes(pub(crate) Vec<u8>);

impl SlotBytes {
    /// Whether the slot names the version this build writes by the layout older builds gave it.
    pub(crate) fn is_former<T: SaveType>(&self) -> bool {
        let of = |layout: u128| [&T::VERSION.to_le_bytes()[..], &layout.to_le_bytes()].concat();
        T::FORMER_LAYOUT != T::LAYOUT && self.0.get(8..28) == Some(&of(T::FORMER_LAYOUT))
    }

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
/// Read a payload with the exact selected layout.
/// ```
/// fn read<T: thrum::SaveType>(header: thrum::__derive::SaveHeader, bytes: &[u8], reader: &mut thrum::__derive::DataReader<'_, '_>) -> thrum::Result<T> {
///     thrum::__derive::read_saved(header, bytes, reader, |_| Err(thrum::Error::invalid("slot", "example")))
/// }
/// ```
pub fn read_saved<T: SaveType>(
    header: SaveHeader,
    bytes: &[u8],
    reader: &mut DataReader<'_, '_>,
    read: impl FnOnce(&mut DataReader<'_, '_>) -> Result<T>,
) -> Result<T> {
    let invalid = |why| Error::invalid(std::any::type_name::<T>(), why);
    if ![T::LAYOUT, T::FORMER_LAYOUT].contains(&header.schema) || bytes.len() > T::MAX_BYTES {
        return Err(invalid("save layout or limit does not match its version"));
    }
    let value = read(reader)?;
    if !reader.0.is_finished() {
        return Err(invalid("save value was not consumed whole"));
    }
    Ok(value)
}

#[doc(hidden)]
/// Read a field and name it in a decode error.
/// ```
/// fn read(reader: &mut thrum::__derive::DataReader<'_, '_>) -> thrum::Result<u32> {
///     thrum::__derive::read_save_data(reader, "score")
/// }
/// ```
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
    /// ```
    /// assert_eq!(thrum::Loaded::<u32>::Loading, thrum::Loaded::Loading);
    /// ```
    Loading,
    /// The slot is empty.
    /// ```
    /// let empty: thrum::Loaded<u32> = thrum::Loaded::Missing;
    /// assert_ne!(empty, thrum::Loaded::Loading);
    /// ```
    Missing,
    /// The value is available.
    /// ```
    /// assert_eq!(thrum::Loaded::Ready(7_u32), thrum::Loaded::Ready(7));
    /// ```
    Ready(
        /// The decoded value.
        /// ```
        /// assert!(matches!(thrum::Loaded::Ready(7), thrum::Loaded::Ready(7)));
        /// ```
        T,
    ),
    /// A later version wrote the slot.
    /// ```
    /// let saved: thrum::Loaded<u32> = thrum::Loaded::Newer { version: 3 };
    /// assert!(matches!(saved, thrum::Loaded::Newer { version: 3 }));
    /// ```
    Newer {
        /// The stored version.
        /// ```
        /// let saved = thrum::Loaded::<u32>::Newer { version: 3 };
        /// assert!(matches!(saved, thrum::Loaded::Newer { version: 3 }));
        /// ```
        version: u32,
    },
    /// The slot could not be read.
    /// ```
    /// let failed: thrum::Loaded<u32> = thrum::Loaded::Failed("damaged slot".into());
    /// assert!(matches!(failed, thrum::Loaded::Failed(_)));
    /// ```
    Failed(
        /// Why the slot could not be read.
        /// ```
        /// let failed = thrum::Loaded::<u32>::Failed("damaged slot".into());
        /// assert!(matches!(failed, thrum::Loaded::Failed(reason) if reason == "damaged slot"));
        /// ```
        String,
    ),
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
    /// ```
    /// assert_eq!(thrum::SaveStatus::default(), thrum::SaveStatus::Idle);
    /// ```
    #[default]
    Idle,
    /// A write is waiting for storage.
    /// ```
    /// assert_ne!(thrum::SaveStatus::Writing, thrum::SaveStatus::Idle);
    /// ```
    Writing,
    /// The write finished.
    /// ```
    /// assert!(matches!(thrum::SaveStatus::Written { at: 2 }, thrum::SaveStatus::Written { .. }));
    /// ```
    Written {
        /// The committed tick that supplied the value.
        /// ```
        /// assert!(matches!(thrum::SaveStatus::Written { at: 2 }, thrum::SaveStatus::Written { at: 2 }));
        /// ```
        at: u64,
    },
    /// The last write failed.
    /// ```
    /// assert!(matches!(thrum::SaveStatus::Failed("disk full".into()), thrum::SaveStatus::Failed(_)));
    /// ```
    Failed(
        /// Why storage refused the write.
        /// ```
        /// let status = thrum::SaveStatus::Failed("disk full".into());
        /// assert!(matches!(status, thrum::SaveStatus::Failed(reason) if reason == "disk full"));
        /// ```
        String,
    ),
}

#[derive(Default)]
pub(crate) enum Backend {
    #[default]
    Memory,
    Replay,
    #[cfg(all(
        any(feature = "play", feature = "multiplayer"),
        any(target_os = "macos", target_os = "ios", target_os = "linux")
    ))]
    Native(std::path::PathBuf, disk::Disk),
    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    Browser(browser::Browser),
}

impl Backend {
    #[cfg(all(
        any(feature = "play", feature = "multiplayer"),
        any(target_os = "macos", target_os = "ios", target_os = "linux")
    ))]
    pub(crate) fn native(folder: std::path::PathBuf) -> Self {
        Self::Native(folder, disk::Disk::default())
    }

    pub(crate) fn read(&self, slot: Slot) -> Result<Option<SlotBytes>> {
        let _ = slot;
        match self {
            Self::Memory | Self::Replay => Ok(None),
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Self::Browser(browser) => browser.read(slot),
            #[cfg(all(
                any(feature = "play", feature = "multiplayer"),
                any(target_os = "macos", target_os = "ios", target_os = "linux")
            ))]
            Self::Native(folder, disk) => {
                let path = file_of(folder, slot);
                disk.read(&path, MAX_PAYLOAD + HEADER_BYTES)
                    .map(|bytes| bytes.map(SlotBytes))
                    .map_err(|why| Error::invalid(path.display().to_string(), why.to_string()))
            }
        }
    }

    /// Give a slot its next bytes. A native or browser write ends later, in `completed`.
    pub(crate) fn write(&self, slot: Slot, bytes: &SlotBytes) {
        let _ = (slot, bytes);
        match self {
            Self::Memory | Self::Replay => {}
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Self::Browser(browser) => browser.enqueue(slot, Some(bytes.clone())),
            #[cfg(all(
                any(feature = "play", feature = "multiplayer"),
                any(target_os = "macos", target_os = "ios", target_os = "linux")
            ))]
            Self::Native(folder, disk) => disk.write(file_of(folder, slot), bytes.0.as_slice()),
        }
    }

    /// Keep what the slot holds now under another name when it is next written, and say which. A game with no
    /// storage of its own keeps nothing.
    pub(crate) fn keep_aside(&self, slot: Slot) -> Option<String> {
        let _ = slot;
        match self {
            Self::Memory | Self::Replay => None,
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Self::Browser(browser) => Some(browser.keep_aside(slot)),
            #[cfg(all(
                any(feature = "play", feature = "multiplayer"),
                any(target_os = "macos", target_os = "ios", target_os = "linux")
            ))]
            Self::Native(folder, disk) => Some(
                disk.keep_aside(&file_of(folder, slot))
                    .display()
                    .to_string(),
            ),
        }
    }

    /// The writes that ended since this was last asked, by slot name.
    pub(crate) fn completed(&self) -> Vec<(String, std::result::Result<(), String>)> {
        match self {
            Self::Memory | Self::Replay => Vec::new(),
            #[cfg(all(feature = "play", target_arch = "wasm32"))]
            Self::Browser(browser) => browser.completed(),
            #[cfg(all(
                any(feature = "play", feature = "multiplayer"),
                any(target_os = "macos", target_os = "ios", target_os = "linux")
            ))]
            Self::Native(_, disk) => disk
                .completed()
                .into_iter()
                .map(|(path, result)| {
                    let slot = path.file_stem().unwrap_or_default().to_string_lossy();
                    let result = result.map_err(|why| format!("{}: {why}", path.display()));
                    (slot.into_owned(), result)
                })
                .collect(),
        }
    }

    /// Whether a write ends after the call that asks for it.
    pub(crate) const fn asynchronous(&self) -> bool {
        !matches!(self, Self::Memory | Self::Replay)
    }
}

#[cfg(all(
    any(feature = "play", feature = "multiplayer"),
    any(target_os = "macos", target_os = "ios", target_os = "linux")
))]
fn file_of(folder: &std::path::Path, slot: Slot) -> std::path::PathBuf {
    folder.join(format!("{}.save", slot.name()))
}
