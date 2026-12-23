use thrum_audio_format::MusicLayout;

pub(crate) type Tracks = crate::lease::Pool<Track>;
pub(crate) type TrackLease = crate::lease::Lease<Track>;
pub(crate) type TrackBank = crate::lease::Bank<Track>;

pub(crate) struct Track {
    pub(crate) key: u32,
    pub(crate) data: Data,
}

pub(crate) enum Data {
    Complete {
        layout: MusicLayout,
        bytes: Box<[u8]>,
    },
    Arriving(Transfer),
    Progressive(Progressive),
}

impl Data {
    pub(crate) fn layout(&self) -> MusicLayout {
        match self {
            Self::Complete { layout, .. } => *layout,
            Self::Arriving(transfer) => transfer.layout,
            Self::Progressive(queue) => queue.layout,
        }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Complete { bytes, .. } => bytes,
            Self::Arriving(transfer) => transfer.bytes(),
            Self::Progressive(queue) => queue.header(),
        }
    }
}

pub(crate) use progressive::Progressive;
pub(crate) use transfer::Transfer;

#[expect(
    unsafe_code,
    reason = "single producer writes free slots beyond head, single consumer reads published slots up to tail"
)]
mod progressive {
    use std::{
        cell::UnsafeCell,
        sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering},
    };

    use thrum_audio_format::{AudioProductError, MusicLayout, qoa};

    use crate::{BlockFeed, Error, ProgressiveStatus};

    struct BlockSlot {
        start_frame: AtomicU32,
        len: AtomicUsize,
    }

    pub(crate) struct Progressive {
        pub(super) layout: MusicLayout,
        header: Box<[u8]>,
        storage: Box<[UnsafeCell<u8>]>,
        slots: Box<[BlockSlot]>,
        stride: usize,
        capacity: usize,
        head: AtomicUsize,
        tail: AtomicUsize,
        high_water: AtomicUsize,
        next_stretch: AtomicU64,
        said: AtomicBool,
    }

    // SAFETY: Only the single handle writes slots beyond `head` and updates `tail`.
    // Only the single mix reads slots in `[head, tail)` after Acquire on `tail` and updates `head` with Release.
    unsafe impl Sync for Progressive {}

    impl Progressive {
        pub(crate) fn new(
            layout: MusicLayout,
            header_bytes: &[u8],
            capacity: usize,
        ) -> Result<Self, Error> {
            if capacity == 0 {
                return Err(Error::BlockCapacity);
            }
            let stride = layout.max_stretch_bytes();
            let total = capacity.checked_mul(stride).ok_or(Error::BlockCapacity)?;
            let mut storage = Vec::new();
            storage
                .try_reserve_exact(total)
                .map_err(|_| Error::Product(AudioProductError::Length))?;
            storage.resize_with(total, || UnsafeCell::new(0));
            let mut slots = Vec::new();
            slots
                .try_reserve_exact(capacity)
                .map_err(|_| Error::BlockCapacity)?;
            slots.resize_with(capacity, || BlockSlot {
                start_frame: AtomicU32::new(0),
                len: AtomicUsize::new(0),
            });
            let header: Box<[u8]> = header_bytes
                .get(..layout.header_bytes())
                .ok_or(Error::Product(AudioProductError::Length))?
                .into();
            Ok(Self {
                layout,
                header,
                storage: storage.into_boxed_slice(),
                slots: slots.into_boxed_slice(),
                stride,
                capacity,
                head: AtomicUsize::new(0),
                tail: AtomicUsize::new(0),
                high_water: AtomicUsize::new(0),
                next_stretch: AtomicU64::new(0),
                said: AtomicBool::new(false),
            })
        }

        /// Whether the track was chosen before, noting that it is now. Its blocks are used up
        /// as they play, so choosing it again needs a queue that starts at its beginning.
        pub(crate) fn choose(&self) -> bool {
            self.said.swap(true, Ordering::Relaxed)
        }

        pub(crate) fn restarted(&self) -> Result<Self, Error> {
            Self::new(self.layout, &self.header, self.capacity)
        }

        pub(super) fn header(&self) -> &[u8] {
            &self.header
        }

        pub(crate) fn status(&self) -> ProgressiveStatus {
            let head = self.head.load(Ordering::Acquire);
            let tail = self.tail.load(Ordering::Relaxed);
            let next = self.next_stretch.load(Ordering::Relaxed);
            let next_range = (next != u64::MAX).then(|| {
                let start_frame = u32::try_from(next).expect("validated frame position");
                self.layout
                    .stretch_range(start_frame)
                    .expect("next stretch is within track frames")
            });
            ProgressiveStatus {
                capacity: self.capacity,
                queued: tail.wrapping_sub(head),
                high_water: self.high_water.load(Ordering::Relaxed),
                retained_bytes: self.storage.len(),
                next_range,
            }
        }

        pub(crate) fn high_water(&self) -> usize {
            self.high_water.load(Ordering::Relaxed)
        }

        pub(crate) fn push(&self, block: &[u8]) -> Result<(BlockFeed, u32), Error> {
            let next = self.next_stretch.load(Ordering::Relaxed);
            if next == u64::MAX {
                return Ok((BlockFeed::Complete, 0));
            }
            let start_frame = u32::try_from(next).expect("validated frame position");
            let feed = self.push_at(start_frame, block)?;
            if feed == BlockFeed::Accepted {
                let following = start_frame.saturating_add(qoa::FRAME_SAMPLES);
                let next_value = if following < self.layout.frames() {
                    u64::from(following)
                } else if let Some(loop_point) = self.layout.loop_point() {
                    u64::from(loop_point - loop_point % qoa::FRAME_SAMPLES)
                } else {
                    u64::MAX
                };
                self.next_stretch.store(next_value, Ordering::Relaxed);
            }
            Ok((feed, start_frame))
        }

        pub(crate) fn push_at(&self, start_frame: u32, block: &[u8]) -> Result<BlockFeed, Error> {
            self.layout.validate_stretch(start_frame, block)?;
            let head = self.head.load(Ordering::Acquire);
            let tail = self.tail.load(Ordering::Relaxed);
            let occupied = tail.wrapping_sub(head);
            if occupied >= self.capacity {
                return Ok(BlockFeed::Full);
            }
            let idx = tail % self.capacity;
            let offset = idx * self.stride;
            for (cell, &byte) in self.storage[offset..offset + block.len()].iter().zip(block) {
                // SAFETY: Single producer owns slots outside [head, tail).
                unsafe { *cell.get() = byte };
            }
            self.slots[idx]
                .start_frame
                .store(start_frame, Ordering::Relaxed);
            self.slots[idx].len.store(block.len(), Ordering::Relaxed);
            self.tail.store(tail.wrapping_add(1), Ordering::Release);
            let new_occupied = occupied + 1;
            self.high_water.fetch_max(new_occupied, Ordering::Relaxed);
            Ok(BlockFeed::Accepted)
        }

        pub(crate) fn front_for(&self, start_frame: u32) -> Option<&[u8]> {
            let head = self.head.load(Ordering::Relaxed);
            let tail = self.tail.load(Ordering::Acquire);
            if head == tail {
                return None;
            }
            let idx = head % self.capacity;
            if self.slots[idx].start_frame.load(Ordering::Relaxed) != start_frame {
                return None;
            }
            let len = self.slots[idx].len.load(Ordering::Relaxed);
            let offset = idx * self.stride;
            debug_assert!(offset + len <= self.storage.len());
            let ptr = self.storage[offset..offset + len].as_ptr().cast();
            // SAFETY: Acquire on `tail` observed the producer's writes to this slot.
            // The producer will not reuse this slot until `pop` advances `head` with Release.
            Some(unsafe { std::slice::from_raw_parts(ptr, len) })
        }

        pub(crate) fn pop(&self) {
            let head = self.head.load(Ordering::Relaxed);
            self.head.store(head.wrapping_add(1), Ordering::Release);
        }

        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn consumed(&self) -> usize {
            self.head.load(Ordering::Acquire)
        }

        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn advance_head_to(&self, consumed: usize) {
            let head = self.head.load(Ordering::Relaxed);
            let tail = self.tail.load(Ordering::Relaxed);
            let clamped = if consumed.wrapping_sub(head) <= tail.wrapping_sub(head) {
                consumed
            } else {
                tail
            };
            self.head.store(clamped, Ordering::Release);
        }
    }
}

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
