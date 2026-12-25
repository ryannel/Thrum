//! A save can precede its filesystem notice. Compare the cooker's own
//! persisted fingerprints under the same gate as publication. This check
//! asks only on explicit reload. Another command of this game may have cooked the save.
use super::{AssetWatch, Assets};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};
use thrum_asset::{AssetStore, ContentHash, Head};
use thrum_cook::{StatCache, WatchEvent};

#[derive(Default)]
pub(super) struct Progress {
    pub(super) gate: Mutex<()>,
    error: Mutex<Option<String>>,
    pub(super) published: std::sync::atomic::AtomicU64,
    next: Condvar,
}

impl Progress {
    pub(super) fn completed(&self, event: &WatchEvent) {
        let error = match &event.report {
            Err(error) => Some(error.to_string()),
            Ok(report) if !report.failed.is_empty() => Some(
                report
                    .failed
                    .iter()
                    .map(|(asset, why)| format!("{asset}: {why}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            Ok(report) => {
                if let Some(head) = report.published.or(report.followed) {
                    self.published
                        .store(head.generation, std::sync::atomic::Ordering::Release);
                }
                None
            }
        };
        *self.error.lock().expect("last asset cook") = error;
        self.next.notify_all();
    }
}

fn art(mut files: BTreeMap<PathBuf, ContentHash>) -> BTreeMap<PathBuf, ContentHash> {
    files.retain(|name, _| {
        !(super::is_shader(name)
            || super::is_effect(name)
            || name.starts_with("content") && name.extension().is_some_and(|ext| ext == "ron"))
    });
    files
}

impl AssetWatch {
    pub(crate) fn published(&self) -> u64 {
        self.progress
            .published
            .load(std::sync::atomic::Ordering::Acquire)
    }
}

impl Assets {
    pub(crate) fn head(&self) -> crate::Result<Option<Head>> {
        Ok(AssetStore::new(self.output.join("store")).read_head()?)
    }

    /// Require a completed, successful cycle including these source bytes.
    /// The cooker's hashes also cover reused products and same-generation
    /// saves. A failure keeps its prior HEAD and must never look successful.
    pub(crate) fn synchronized(&self, watch: &AssetWatch) -> crate::Result<Option<Head>> {
        if !self.has_sheets() {
            return self.head();
        }
        let cache = self.output.join("store/stat-cache.bin");
        let deadline = Instant::now() + Duration::from_secs(10);
        let progress = &watch.progress;
        loop {
            let gate = watch.admission();
            let mut scanned = StatCache::load(&cache);
            let cooked = art(scanned.files());
            let counts = scanned.scan_all(&self.root)?;
            if counts.unstable == 0 && cooked == art(scanned.files()) {
                if let Some(error) = progress.error.lock().expect("last asset cook").as_ref() {
                    return Err(format!("asset cook refused: {error}").into());
                }
                return self.head();
            }
            if Instant::now() >= deadline {
                return Err("the asset cooker has not yet published this save; retry after the source files settle".into());
            }
            // Yield the gate to the watcher, including its admission check.
            // Re-read after the next cycle, in case another save overtook us.
            let _progress = progress
                .next
                .wait_timeout(gate, Duration::from_millis(250))
                .expect("asset cook progress");
        }
    }
}
