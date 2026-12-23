#![expect(
    unsafe_code,
    reason = "the audio unit calls the pinned callback context and lends its buffer"
)]

use std::{
    any::Any,
    cell::UnsafeCell,
    ffi::c_void,
    mem,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::NonNull,
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use objc2_audio_toolbox::{
    AudioUnitRenderActionFlags, kAudioUnitErr_InvalidPropertyValue,
    kAudioUnitErr_TooManyFramesToProcess,
};
use objc2_core_audio_types::{AudioBufferList, AudioTimeStamp, AudioTimeStampFlags};

use super::tap::Capture;
use crate::{Mix, diagnostics::ReferenceRun};

pub(super) enum Source {
    Mix(Box<Mix>),
    Reference(Box<ReferenceRun>),
    /// A mix whose next pull panics, for the device-free proof.
    #[cfg(target_os = "macos")]
    Broken(Box<Mix>),
}

pub(super) struct Callback {
    pub(super) tap: Option<Capture>,
    enabled: AtomicBool,
    busy: AtomicBool,
    source: UnsafeCell<Option<Source>>,
    budget: AtomicUsize,
    pub(super) changes: Arc<AtomicUsize>,
    serviced: AtomicUsize,
    faulted: AtomicBool,
}

impl Callback {
    pub(super) fn new(source: Source, tap: Option<Capture>, budget: usize) -> Self {
        Self {
            tap,
            enabled: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            source: UnsafeCell::new(Some(source)),
            budget: AtomicUsize::new(budget),
            changes: Arc::default(),
            serviced: AtomicUsize::new(0),
            faulted: AtomicBool::new(false),
        }
    }

    fn try_access(&self) -> Option<Access<'_>> {
        self.busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Access(self))
    }

    pub(super) fn control<R>(&self, apply: impl FnOnce(&mut Option<Source>) -> R) -> R {
        debug_assert!(!self.enabled.load(Ordering::Relaxed));
        // Lifecycle only. A previously admitted callback can finish its bounded render.
        loop {
            if let Some(mut access) = self.try_access() {
                return apply(access.source());
            }
            std::thread::yield_now();
        }
    }

    pub(super) fn enable(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    pub(super) fn arm(&self, pulls: usize) {
        self.budget.store(pulls, Ordering::Release);
    }

    pub(super) fn pending_change(&self) -> Option<usize> {
        let requested = self.changes.load(Ordering::Acquire);
        (requested != self.serviced.load(Ordering::Acquire)).then_some(requested)
    }

    pub(super) fn acknowledge(&self, revision: usize) {
        self.serviced.store(revision, Ordering::Release);
    }

    pub(super) fn fill(&self, samples: &mut [f32], host_time: u64) {
        if !self.enabled.load(Ordering::Acquire) || self.pending_change().is_some() {
            samples.fill(0.0);
            return;
        }
        let Some(mut access) = self.try_access() else {
            samples.fill(0.0);
            return;
        };
        // A panic must not cross into Core Audio, which would end the process. What the mix was
        // doing is lost, so nothing pulls it again and the owner closes the output.
        let rendered = catch_unwind(AssertUnwindSafe(|| self.render(&mut access, samples)))
            .unwrap_or_else(|payload| {
                forget(payload);
                self.enable(false);
                self.faulted.store(true, Ordering::Release);
                self.changes.fetch_add(1, Ordering::Release);
                None
            });
        if let Some(epoch) = rendered {
            if let Some(tap) = &self.tap {
                tap.push(samples, epoch, host_time);
                samples.fill(0.0);
            }
        } else {
            samples.fill(0.0);
        }
    }

    /// Takes the mix out of a callback that panicked, once. Its game handle then sees a closed
    /// connection, and its plays end as they do without a device.
    pub(super) fn clear_fault(&self) -> bool {
        if !self.faulted.swap(false, Ordering::AcqRel) {
            return false;
        }
        let source = self.control(Option::take);
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| drop(source))) {
            forget(payload);
        }
        true
    }

    fn render(&self, access: &mut Access<'_>, samples: &mut [f32]) -> Option<u64> {
        if !self.enabled.load(Ordering::Acquire) || self.pending_change().is_some() {
            return None;
        }
        let budget = self.budget.load(Ordering::Acquire);
        if budget == 0 {
            return None;
        }
        if budget != usize::MAX {
            self.budget.fetch_sub(1, Ordering::Relaxed);
        }
        let epoch = match access.source().as_mut()? {
            Source::Mix(mix) => {
                mix.pull(samples);
                mix.transport.state().0
            }
            Source::Reference(run) => {
                let written = run.pull(samples);
                samples[written * 2..].fill(0.0);
                0
            }
            #[cfg(target_os = "macos")]
            Source::Broken(mix) => {
                mix.pull(samples);
                panic!("a stand-in fault in the mix")
            }
        };
        Some(epoch)
    }
}

struct Access<'a>(&'a Callback);

impl Access<'_> {
    fn source(&mut self) -> &mut Option<Source> {
        // SAFETY: Only the guard that owns the atomic slot can borrow the payload.
        unsafe { &mut *self.0.source.get() }
    }
}

impl Drop for Access<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

// SAFETY: The atomic slot admits exactly one source borrower. Other fields are atomic or immutable.
unsafe impl Sync for Callback where Source: Send {}

pub(super) unsafe extern "C-unwind" fn render(
    context: NonNull<c_void>,
    _flags: NonNull<AudioUnitRenderActionFlags>,
    time: NonNull<AudioTimeStamp>,
    _bus: u32,
    frames: u32,
    buffers: *mut AudioBufferList,
) -> i32 {
    if frames == 0 {
        return 0;
    }
    if buffers.is_null() {
        return kAudioUnitErr_InvalidPropertyValue;
    }
    // SAFETY: Apple lends the list header for this callback, even if there are no buffers.
    if unsafe { (*buffers).mNumberBuffers } != 1 {
        return kAudioUnitErr_InvalidPropertyValue;
    }
    // SAFETY: The validated list owns exactly one writable buffer descriptor.
    let buffer = unsafe { &mut (*buffers).mBuffers[0] };
    let bytes = u64::from(frames) * 8;
    let data = buffer.mData.cast::<f32>();
    if buffer.mNumberChannels != 2 || data.is_null() || !data.is_aligned() {
        return kAudioUnitErr_InvalidPropertyValue;
    }
    if bytes > u64::from(buffer.mDataByteSize) {
        return kAudioUnitErr_TooManyFramesToProcess;
    }
    // SAFETY: The validated interleaved client buffer contains at least frames * two floats.
    let samples = unsafe { slice::from_raw_parts_mut(data, frames as usize * 2) };
    // SAFETY: The render registration points at the live Callback.
    let callback = unsafe { context.cast::<Callback>().as_ref() };
    // SAFETY: Apple lends a valid timestamp for the duration of this call.
    let time = unsafe { time.as_ref() };
    let host_time = if time.mFlags.contains(AudioTimeStampFlags::HostTimeValid) {
        time.mHostTime
    } else {
        0
    };
    callback.fill(samples, host_time);
    0
}

#[expect(
    clippy::mem_forget,
    reason = "dropping a panic's payload runs its own code, which may panic too"
)]
fn forget(payload: Box<dyn Any + Send>) {
    mem::forget(payload);
}
