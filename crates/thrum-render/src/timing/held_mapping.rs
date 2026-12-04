//! Test control for delivery of a genuine Metal map result.

#[cfg(target_os = "macos")]
use super::{Completion, CompletionTicket, GpuTimings, Phase};

/// A held timing callback. GPU work and timestamp validation are unchanged.
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub struct HeldMapping {
    actual: Completion,
    delivery: CompletionTicket,
}

#[cfg(target_os = "macos")]
impl HeldMapping {
    /// Deliver the already-completed map with the given status.
    ///
    /// # Panics
    /// The caller must wait for the real Metal map to succeed first.
    pub fn deliver(mut self, succeeded: bool) {
        assert_eq!(self.actual.ready(), Ok(true), "real Metal map succeeded");
        self.delivery.complete(succeeded);
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn hold_mapping(timings: &mut GpuTimings) -> HeldMapping {
    let enabled = timings.enabled.as_mut().expect("timestamps enabled");
    assert!(matches!(enabled.phase, Phase::Mapping));
    let actual = std::mem::replace(&mut enabled.completion, Completion::new());
    HeldMapping {
        actual,
        delivery: enabled.completion.arm(),
    }
}
