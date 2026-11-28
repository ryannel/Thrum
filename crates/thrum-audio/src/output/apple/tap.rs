use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// One pull observed at the unit's client buffer.
#[derive(Clone, Copy, Debug)]
pub struct Pull {
    /// First captured frame in this pull, indexed from the beginning of the tap.
    pub first_frame: usize,
    /// Frame count requested by the unit.
    pub frames: usize,
    /// Output epoch used for the pull.
    pub epoch: u64,
    /// Presentation host time from the unit, or zero when absent.
    pub host_time: u64,
}

#[derive(Default)]
struct PullSlot {
    first_frame: AtomicUsize,
    frames: AtomicUsize,
    epoch: AtomicU64,
    host_time: AtomicU64,
}

/// A game-side snapshot of the silenced output tap.
pub struct Tap {
    /// 48 kHz samples read from the unit's buffer, left then right.
    pub samples: Vec<f32>,
    /// Pull boundaries for the captured samples.
    pub pulls: Vec<Pull>,
}

pub(super) struct Capture {
    bits: Box<[AtomicU32]>,
    pulls: Box<[PullSlot]>,
    published: AtomicUsize,
}

impl Capture {
    pub(super) fn new(frames: usize) -> Self {
        Self {
            bits: (0..frames)
                .flat_map(|_| [AtomicU32::new(0), AtomicU32::new(0)])
                .collect(),
            pulls: (0..frames).map(|_| PullSlot::default()).collect(),
            published: AtomicUsize::new(0),
        }
    }

    // The callback is the only writer. Once published, each slot is immutable.
    pub(super) fn push(&self, source: &[f32], epoch: u64, host_time: u64) {
        let index = self.published.load(Ordering::Relaxed);
        let Some(slot) = self.pulls.get(index) else {
            return;
        };
        let first = if index == 0 {
            0
        } else {
            let previous = &self.pulls[index - 1];
            previous.first_frame.load(Ordering::Relaxed) + previous.frames.load(Ordering::Relaxed)
        };
        let Some(destination) = self.bits.get(first * 2..) else {
            return;
        };
        if destination.is_empty() {
            return;
        }
        for (bits, sample) in destination.iter().zip(source) {
            bits.store(sample.to_bits(), Ordering::Relaxed);
        }
        slot.first_frame.store(first, Ordering::Relaxed);
        slot.frames.store(source.len() / 2, Ordering::Relaxed);
        slot.epoch.store(epoch, Ordering::Relaxed);
        slot.host_time.store(host_time, Ordering::Relaxed);
        self.published.store(index + 1, Ordering::Release);
    }

    pub(super) fn read(&self) -> Tap {
        let end = self.published.load(Ordering::Acquire);
        let pulls: Vec<_> = self.pulls[..end]
            .iter()
            .map(|slot| Pull {
                first_frame: slot.first_frame.load(Ordering::Relaxed),
                frames: slot.frames.load(Ordering::Relaxed),
                epoch: slot.epoch.load(Ordering::Relaxed),
                host_time: slot.host_time.load(Ordering::Relaxed),
            })
            .collect();
        let samples = pulls.last().map_or(0, |pull| {
            (pull.first_frame + pull.frames).min(self.bits.len() / 2) * 2
        });
        Tap {
            samples: self.bits[..samples]
                .iter()
                .map(|bits| f32::from_bits(bits.load(Ordering::Relaxed)))
                .collect(),
            pulls,
        }
    }

    pub(super) fn capacity(&self) -> usize {
        self.bits.len() / 2
    }

    pub(super) fn count(&self) -> usize {
        self.published.load(Ordering::Acquire)
    }
}
