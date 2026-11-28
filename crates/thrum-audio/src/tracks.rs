use std::sync::OnceLock;

use thrum_audio_format::MusicLayout;

use crate::{Error, MusicId};

pub(crate) struct Tracks(Box<[OnceLock<Track>]>);

impl Tracks {
    pub(crate) fn new(capacity: usize) -> Self {
        Self((0..capacity).map(|_| OnceLock::new()).collect())
    }

    pub(crate) fn get(&self, id: MusicId) -> Option<&Track> {
        self.0.get(id.index())?.get()
    }

    pub(crate) fn insert(&self, id: MusicId, track: Track) -> Result<(), Error> {
        let slot = self.0.get(id.index()).ok_or(Error::MusicTableFull)?;
        assert!(
            slot.set(track).is_ok(),
            "the handle publishes each music identity once"
        );
        Ok(())
    }
}

pub(crate) enum Track {
    Complete {
        layout: MusicLayout,
        bytes: Box<[u8]>,
    },
    Arriving(Transfer),
}

impl Track {
    pub(crate) fn layout(&self) -> MusicLayout {
        match self {
            Self::Complete { layout, .. } => *layout,
            Self::Arriving(transfer) => transfer.layout,
        }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Complete { bytes, .. } => bytes,
            Self::Arriving(transfer) => transfer.bytes(),
        }
    }
}

pub(crate) use transfer::Transfer;

#[expect(
    unsafe_code,
    reason = "only the handle writes the growing suffix, while the mix reads the published prefix"
)]
mod transfer {
    use std::{
        cell::UnsafeCell,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use thrum_audio_format::{AudioProductError, MusicLayout};

    pub(crate) struct Transfer {
        pub(super) layout: MusicLayout,
        storage: Box<[UnsafeCell<u8>]>,
        published: AtomicUsize,
    }

    // SAFETY: Only the single handle may call append. It writes exclusively beyond the published
    // prefix, which is read after an Acquire load. Storage never moves or shrinks.
    unsafe impl Sync for Transfer {}

    impl Transfer {
        pub(crate) fn new(layout: MusicLayout) -> Result<Self, AudioProductError> {
            let mut storage = Vec::new();
            storage
                .try_reserve_exact(layout.byte_len())
                .map_err(|_| AudioProductError::Length)?;
            storage.resize_with(layout.byte_len(), || UnsafeCell::new(0));
            Ok(Self {
                layout,
                storage: storage.into_boxed_slice(),
                published: AtomicUsize::new(0),
            })
        }

        pub(super) fn bytes(&self) -> &[u8] {
            self.prefix(self.published.load(Ordering::Acquire))
        }

        pub(crate) fn append(&self, piece: &[u8], next: &mut u32) -> Result<(), AudioProductError> {
            let start = self.published.load(Ordering::Relaxed);
            let end = start
                .checked_add(piece.len())
                .filter(|&end| end <= self.storage.len())
                .ok_or(AudioProductError::Length)?;
            for (cell, &byte) in self.storage[start..end].iter().zip(piece) {
                // SAFETY: The caller is the sole writer and these bytes are not published yet.
                unsafe { *cell.get() = byte };
            }
            *next = self.layout.validate_prefix(self.prefix(end), *next)?;
            self.published.store(end, Ordering::Release);
            Ok(())
        }

        fn prefix(&self, end: usize) -> &[u8] {
            debug_assert!(end <= self.storage.len());
            // SAFETY: UnsafeCell<u8> has the same layout as u8. This borrow covers either the
            // acquired immutable prefix or the handle's own initialized bytes before publishing.
            unsafe { std::slice::from_raw_parts(self.storage.as_ptr().cast(), end) }
        }
    }
}
