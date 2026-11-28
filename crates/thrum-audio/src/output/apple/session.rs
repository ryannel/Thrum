#![expect(
    unsafe_code,
    reason = "this module owns native audio session configuration and observations"
)]

use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicUsize, Ordering},
};

use block2::RcBlock;
use objc2_avf_audio::{
    AVAudioSession, AVAudioSessionCategoryAmbient, AVAudioSessionInterruptionNotification,
    AVAudioSessionInterruptionReason, AVAudioSessionInterruptionReasonKey,
    AVAudioSessionInterruptionType, AVAudioSessionInterruptionTypeKey,
    AVAudioSessionMediaServicesWereLostNotification,
    AVAudioSessionMediaServicesWereResetNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSNumber, NSString,
};

use crate::output::OutputError;

const BEGAN: u8 = 1;
const ENDED: u8 = 2;
const LOST: u8 = 4;
const RESET: u8 = 8;

pub(super) struct Events {
    pub(super) began: bool,
    pub(super) ended: bool,
    pub(super) services: Services,
}

#[derive(PartialEq, Eq)]
pub(super) enum Services {
    Unchanged,
    Lost,
    Reset,
}

pub(super) struct Session {
    observers: Vec<Box<dyn FnOnce()>>,
    pending: Arc<AtomicU8>,
}

impl Session {
    pub(super) fn new(changes: &Arc<AtomicUsize>) -> Result<Self, OutputError> {
        Self::ambient()?;
        let pending = Arc::new(AtomicU8::new(0));
        // SAFETY: The notification constants are immutable weak-linked NSString references.
        let interruption = unsafe { AVAudioSessionInterruptionNotification };
        // SAFETY: The notification constant is an immutable weak-linked NSString reference.
        let loss = unsafe { AVAudioSessionMediaServicesWereLostNotification };
        // SAFETY: The notification constant is an immutable weak-linked NSString reference.
        let reset = unsafe { AVAudioSessionMediaServicesWereResetNotification };
        let interruption = interruption.ok_or(OutputError::Unavailable)?;
        let loss = loss.ok_or(OutputError::Unavailable)?;
        let reset = reset.ok_or(OutputError::Unavailable)?;
        let mut observers = Vec::with_capacity(3);
        let decode_interruption: fn(&NSNotification) -> u8 = interruption_event;
        for (name, decode) in [
            (interruption, decode_interruption),
            (loss, |_| LOST),
            (reset, |_| RESET),
        ] {
            let changes = Arc::clone(changes);
            let flags = Arc::clone(&pending);
            observers.push(observe(name, move |note| {
                let event = decode(note);
                if event == 0 {
                    return;
                }
                if event == BEGAN {
                    // The latest begin supersedes an end that has not yet been serviced.
                    let _ = flags.try_update(Ordering::AcqRel, Ordering::Relaxed, |old| {
                        Some((old & !ENDED) | BEGAN)
                    });
                } else {
                    flags.fetch_or(event, Ordering::Release);
                }
                changes.fetch_add(1, Ordering::Release);
            }));
        }
        Ok(Self { observers, pending })
    }

    pub(super) fn ambient() -> Result<(), OutputError> {
        // SAFETY: Shared session and the immutable ambient category are supplied by AVFAudio.
        let category = unsafe { AVAudioSessionCategoryAmbient }.ok_or(OutputError::Unavailable)?;
        // SAFETY: This is the process-wide AVAudioSession.
        let session = unsafe { AVAudioSession::sharedInstance() };
        // SAFETY: The category is the session's supported ambient category.
        unsafe { session.setCategory_error(category) }
            .map_err(|error| OutputError::Session(error.code() as i64))
    }

    pub(super) fn activate(active: bool) -> Result<(), OutputError> {
        // SAFETY: The process-wide session is valid and takes a boolean activation request.
        let session = unsafe { AVAudioSession::sharedInstance() };
        // SAFETY: The owner configured the session before activation.
        unsafe { session.setActive_error(active) }
            .map_err(|error| OutputError::Session(error.code() as i64))
    }

    pub(super) fn latency() -> f64 {
        // SAFETY: This is the process-wide AVAudioSession.
        let session = unsafe { AVAudioSession::sharedInstance() };
        // SAFETY: Reads a scalar property of the open session.
        unsafe { session.outputLatency() }
    }

    pub(super) fn events(&self) -> Events {
        let flags = self.pending.swap(0, Ordering::AcqRel);
        Events {
            began: flags & BEGAN != 0,
            ended: flags & ENDED != 0,
            services: if flags & RESET != 0 {
                Services::Reset
            } else if flags & LOST != 0 {
                Services::Lost
            } else {
                Services::Unchanged
            },
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for remove in self.observers.drain(..) {
            remove();
        }
    }
}

fn observe(
    name: &NSNotificationName,
    receive: impl Fn(&NSNotification) + Send + Sync + 'static,
) -> Box<dyn FnOnce()> {
    let center = NSNotificationCenter::defaultCenter();
    let block = RcBlock::new(move |note: NonNullNotification| {
        // SAFETY: Foundation supplies a valid notification for the duration of the block call.
        receive(unsafe { note.as_ref() });
    });
    // SAFETY: The center copies the block, which owns its thread-safe state.
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
    };
    Box::new(move || {
        // SAFETY: The token was registered with this same center.
        unsafe { center.removeObserver((*token).as_ref()) };
    })
}

type NonNullNotification = std::ptr::NonNull<NSNotification>;

#[expect(
    deprecated,
    reason = "ignore stale app-suspension reasons from older iOS releases"
)]
fn interruption_event(note: &NSNotification) -> u8 {
    let Some(info) = note.userInfo() else {
        return 0;
    };
    let read = |key: Option<&NSString>| {
        info.objectForKey(key?)?
            .downcast::<NSNumber>()
            .ok()
            .map(|number| number.unsignedIntegerValue())
    };
    // SAFETY: The keys are immutable Foundation strings supplied by AVFAudio.
    let reason = read(unsafe { AVAudioSessionInterruptionReasonKey });
    if reason == Some(AVAudioSessionInterruptionReason::AppWasSuspended.0) {
        // The window owner already paused before the app was suspended. This
        // notification may arrive only after the owner has resumed the app.
        return 0;
    }
    // SAFETY: The key is an immutable Foundation string supplied by AVFAudio.
    match read(unsafe { AVAudioSessionInterruptionTypeKey }).map(AVAudioSessionInterruptionType) {
        Some(AVAudioSessionInterruptionType::Began) => BEGAN,
        Some(AVAudioSessionInterruptionType::Ended) => ENDED,
        _ => 0,
    }
}
