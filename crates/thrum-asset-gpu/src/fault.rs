use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, Sender, channel},
};
use std::thread::JoinHandle;

/// One-shot failure at the staging chunk's mapped-write boundary.
/// Compiled only with `fault-probe`; each residency has its own probe.
#[derive(Clone, Debug, Default)]
pub struct FaultProbe(Arc<AtomicBool>);

impl FaultProbe {
    /// Refuse the next chunk fill through the production abandon branch.
    pub fn fail_next_fill(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn take(&self) -> bool {
        self.0.swap(false, Ordering::AcqRel)
    }
}

/// Joins retired store loaders at the end of a test, without waiting on the render thread.
/// Declare this after the scratch folder and before any hosts that read the folder.
pub struct LoaderDrain {
    retired: Receiver<JoinHandle<()>>,
    send: Sender<JoinHandle<()>>,
}

impl Default for LoaderDrain {
    fn default() -> Self {
        let (send, retired) = channel();
        Self { retired, send }
    }
}

impl LoaderDrain {
    /// Collect every loader this configuration starts, including after device replacement.
    pub fn track(&self, config: &mut crate::CookedConfig) {
        config.retired_loaders = Some(self.send.clone());
    }
}

impl Drop for LoaderDrain {
    fn drop(&mut self) {
        // The hosts have already retired and handed off their loaders. Don't wait for config
        // clones to disconnect, and don't mask a test panic with a panic from a retired loader.
        for loader in self.retired.try_iter() {
            drop(loader.join());
        }
    }
}
