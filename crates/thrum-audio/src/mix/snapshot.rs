use std::{
    cell::UnsafeCell,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::{DEFAULT_FORWARD, Listener, SpatialMode, Volumes};

use super::{EmitterVoice, music::MusicChange};

/// One reusable copy of the desired state. One-shots never enter this mailbox.
pub(crate) struct Snapshot {
    pub(crate) revision: u64,
    pub(crate) listener: Listener,
    pub(crate) forward: [f32; 3],
    pub(crate) spatial_mode: SpatialMode,
    pub(crate) volumes: Volumes,
    pub(crate) buses: crate::Buses,
    pub(crate) echo: Option<crate::Echo>,
    pub(crate) music: Option<MusicChange>,
    pub(crate) emitters: Box<[Option<EmitterVoice>]>,
}

impl Snapshot {
    pub(crate) fn new(emitters: usize) -> Self {
        Self {
            revision: 0,
            listener: Listener::default(),
            forward: DEFAULT_FORWARD,
            spatial_mode: SpatialMode::Stereo,
            volumes: Volumes::default(),
            buses: crate::Buses::default(),
            echo: None,
            music: None,
            emitters: (0..emitters).map(|_| None).collect(),
        }
    }
}

const DIRTY: usize = 4;

struct Mailbox {
    slots: [UnsafeCell<Snapshot>; 3],
    middle: AtomicUsize,
}

#[expect(
    unsafe_code,
    reason = "the two endpoints exchange exclusive ownership of slots"
)]
// SAFETY: Each endpoint has exclusive access to its own slot. An AcqRel exchange with the
// unowned middle slot hands over ownership and publishes any writes to that slot.
unsafe impl Sync for Mailbox {}

pub(crate) struct Publisher {
    mailbox: Arc<Mailbox>,
    back: usize,
}

pub(crate) struct Subscriber {
    mailbox: Arc<Mailbox>,
    front: usize,
}

pub(crate) fn channel(emitters: usize) -> (Publisher, Subscriber) {
    let mailbox = Arc::new(Mailbox {
        slots: std::array::from_fn(|_| UnsafeCell::new(Snapshot::new(emitters))),
        middle: AtomicUsize::new(1),
    });
    (
        Publisher {
            mailbox: Arc::clone(&mailbox),
            back: 0,
        },
        Subscriber { mailbox, front: 2 },
    )
}

impl Publisher {
    #[expect(
        unsafe_code,
        reason = "only the publisher owns this slot until it publishes"
    )]
    pub(crate) fn back_mut(&mut self) -> &mut Snapshot {
        // SAFETY: Only this endpoint owns back, and the borrow ends before publish can run.
        unsafe { &mut *self.mailbox.slots[self.back].get() }
    }

    pub(crate) fn publish(&mut self) {
        self.back = self
            .mailbox
            .middle
            .swap(self.back | DIRTY, Ordering::AcqRel)
            & !DIRTY;
        // An unread snapshot reused by the publisher can release its sample leases here.
        let back = self.back_mut();
        back.music = None;
        back.emitters.fill_with(|| None);
    }
}

impl Subscriber {
    pub(crate) fn refresh(&mut self) -> bool {
        if self.mailbox.middle.load(Ordering::Acquire) & DIRTY == 0 {
            return false;
        }
        self.front = self.mailbox.middle.swap(self.front, Ordering::AcqRel) & !DIRTY;
        true
    }

    #[expect(unsafe_code, reason = "only the subscriber owns the acquired snapshot")]
    pub(crate) fn current(&mut self) -> &mut Snapshot {
        // SAFETY: After the exchange only the subscriber owns front. A new publish uses one
        // of the two other slots. The borrow ends before refresh can exchange this slot.
        unsafe { &mut *self.mailbox.slots[self.front].get() }
    }
}
