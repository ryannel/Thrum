//! Lock-free atomic file writes and reads for the separate bake store.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::BakeError;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Current wall-clock time in milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    u64::try_from(millis).unwrap_or(u64::MAX)
}

/// Write `bytes` to `path` via a unique sibling temporary file and one atomic rename.
///
/// Readers either see the previous complete file or the new complete file, never partial bytes.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], read_only: bool) -> Result<(), BakeError> {
    let Some(parent) = path.parent() else {
        return Err(BakeError::InvalidInput(
            "target path has no parent directory",
        ));
    };
    fs::create_dir_all(parent).map_err(|source| BakeError::io(parent, source))?;

    let serial = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("record");
    let temporary = parent.join(format!(".{file_name}.tmp-{}-{serial}", std::process::id()));

    let write_result = (|| -> Result<(), BakeError> {
        let mut file =
            fs::File::create(&temporary).map_err(|source| BakeError::io(&temporary, source))?;
        file.write_all(bytes)
            .map_err(|source| BakeError::io(&temporary, source))?;
        if read_only {
            let mut permissions = file
                .metadata()
                .map_err(|source| BakeError::io(&temporary, source))?
                .permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&temporary, permissions)
                .map_err(|source| BakeError::io(&temporary, source))?;
        }
        drop(file);
        fs::rename(&temporary, path).map_err(|source| BakeError::io(path, source))?;
        Ok(())
    })();

    if write_result.is_err() {
        drop(fs::remove_file(&temporary));
    }
    write_result
}

/// Serialize `value` as JSON and expose it at `path` in one atomic rename.
pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), BakeError> {
    let bytes = serde_json::to_vec_pretty(value)?;
    write_atomic(path, &bytes, false)
}

/// Read a JSON file if it exists, returning `Ok(None)` when absent.
pub(crate) fn read_json_optional<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, BakeError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(BakeError::io(path, source)),
    }
}

/// Read a required JSON file.
pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, BakeError> {
    let bytes = fs::read(path).map_err(|source| BakeError::io(path, source))?;
    Ok(serde_json::from_slice(&bytes)?)
}
