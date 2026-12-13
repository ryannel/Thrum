//! Read the panel sitting published by `scripts/panel_sitting.py`.
//! Window launchers supply only their own environment and call this at launch.

use std::{
    fs::{File, TryLockError},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

/// Diagnostic for an attended run that needs a live sitting.
pub const SITTING_REQUIRED: &str = "An attended window needs a live panel sitting. Use scripts/background_launch.py for a leased window or an off-screen route (MCP offscreen or thrum shot). For the built-in panel, end BLOCKED needs_access and name the sitting the lead or owner needs to grant with scripts/panel_sitting.py.";

/// Whether the caller has a builder, reviewer or planner role.
#[must_use]
pub fn is_role(role: Option<&str>) -> bool {
    matches!(role, Some("build" | "review" | "plan"))
}

/// Read the fixed per-user record and prove its lock is still held by the sitting.
#[must_use]
pub fn live(reference: Option<&str>) -> bool {
    reference.is_some_and(|reference| {
        let Some(path) = record_path() else {
            return false;
        };
        let Ok(file) = File::open(path) else {
            return false;
        };
        live_record(&file, reference)
    })
}

fn record_path() -> Option<PathBuf> {
    // id -P queries this account's own system record. HOME in the caller's
    // environment cannot redirect an admission decision to a different file.
    let output = std::process::Command::new("/usr/bin/id")
        .arg("-P")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let entry = std::str::from_utf8(&output.stdout).ok()?;
    let home = entry.trim_end().rsplit(':').nth(1)?;
    Some(PathBuf::from(home).join("Library/Application Support/Thrum/panel-sitting/active.json"))
}

fn live_record(file: &File, reference: &str) -> bool {
    if !matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)) {
        return false;
    }
    let Ok(row) = serde_json::from_reader::<_, serde_json::Value>(file) else {
        return false;
    };
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return false;
    };
    row["reference"].as_str() == Some(reference)
        && row["end"]
            .as_f64()
            .is_some_and(|end| end > now.as_secs_f64())
        && matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::OpenOptions, io::Write as _};

    #[test]
    fn panel_decision_requires_matching_unexpired_record_and_live_lock() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let path = std::env::temp_dir().join(format!(
            "thrum-panel-policy-{}-{}",
            std::process::id(),
            now.as_nanos()
        ));
        let mut writer = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let check = File::open(&path).unwrap();
        let wrong = File::open(&path).unwrap();
        let ended = File::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();

        write!(
            writer,
            "{{\"reference\":\"sitting\",\"end\":{}}}",
            now.as_secs() + 60
        )
        .unwrap();
        writer.try_lock().unwrap();
        assert!(live_record(&check, "sitting"));
        assert!(!live_record(&wrong, "unknown"));
        drop(writer);
        assert!(!live_record(&ended, "sitting"));
    }
}
