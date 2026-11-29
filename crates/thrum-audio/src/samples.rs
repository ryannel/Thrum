use std::{
    cell::UnsafeCell,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::Error;

pub(crate) struct Clip {
    samples: Pcm,
    pub(crate) frames: u32,
    pub(crate) channels: u8,
}

enum Pcm {
    Owned(Arc<[i16]>),
    Cooked(Box<[u8]>),
    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    CookedProduct {
        bytes: Vec<u8>,
        key: usize,
    },
}

impl Clip {
    pub(crate) fn cooked(sound: &thrum_audio_format::SoundProduct<'_>) -> Self {
        Self {
            channels: sound.channels(),
            frames: sound.frames(),
            samples: Pcm::Cooked(sound.pcm().into()),
        }
    }

    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    pub(crate) fn cooked_owned(product: Vec<u8>, key: usize) -> Result<Self, Error> {
        let view = thrum_audio_format::SoundProduct::open(&product)?;
        Ok(Self {
            channels: view.channels(),
            frames: view.frames(),
            samples: Pcm::CookedProduct {
                bytes: product,
                key,
            },
        })
    }

    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    pub(crate) fn web_key(&self) -> usize {
        match &self.samples {
            Pcm::CookedProduct { key, .. } => *key,
            _ => unreachable!("worklet voices use transferred sound products"),
        }
    }

    pub(crate) fn new(samples: Arc<[i16]>, channels: u8) -> Result<Self, Error> {
        if !(1..=2).contains(&channels) {
            return Err(Error::Channels);
        }
        let channels_count = usize::from(channels);
        if samples.is_empty() {
            return Err(Error::EmptySound);
        }
        if !samples.len().is_multiple_of(channels_count) {
            return Err(Error::Frames);
        }
        let frames = u32::try_from(samples.len() / channels_count).map_err(|_| Error::Frames)?;
        Ok(Self {
            samples: Pcm::Owned(samples),
            frames,
            channels,
        })
    }

    pub(crate) fn sample(&self, frame: u32, channel: usize) -> f32 {
        let channels = usize::from(self.channels);
        let index = frame as usize * channels + channel.min(channels - 1);
        let sample = match &self.samples {
            Pcm::Owned(samples) => samples[index],
            Pcm::Cooked(pcm) => i16::from_le_bytes([pcm[index * 2], pcm[index * 2 + 1]]),
            #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
            Pcm::CookedProduct { bytes: product, .. } => {
                let pcm = &product[product.len() - self.frames as usize * channels * 2..];
                i16::from_le_bytes([pcm[index * 2], pcm[index * 2 + 1]])
            }
        };
        f32::from(sample) * (1.0 / 32_768.0)
    }
}

struct Slot {
    clip: UnsafeCell<Option<Clip>>,
    pins: AtomicUsize,
}

impl Slot {
    fn new() -> Self {
        Self {
            clip: UnsafeCell::new(None),
            pins: AtomicUsize::new(0),
        }
    }
}

#[expect(
    unsafe_code,
    reason = "one producer publishes immutable PCM, which is retired off the mix thread"
)]
mod bank {
    use super::{Arc, Clip, Ordering, Slot};

    // SAFETY: Only Samples writes a slot. It publishes before minting a lease and never changes the
    // slot until all leases have been dropped. Release/Acquire on pins separates readers from reuse.
    unsafe impl Sync for Slot {}

    pub(crate) struct Bank(Box<[Slot]>);

    pub(crate) struct Lease {
        bank: Arc<Bank>,
        index: usize,
    }

    impl Lease {
        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn index(&self) -> usize {
            self.index
        }

        pub(crate) fn clip(&self) -> &Clip {
            let slot = &self.bank.0[self.index];
            // SAFETY: This lease pins the slot for the lifetime of the returned borrow. Its
            // publication preceded the lease and is visible through the command queue.
            unsafe { &*slot.clip.get() }
                .as_ref()
                .expect("a pinned slot contains a clip")
        }
    }

    impl Drop for Lease {
        fn drop(&mut self) {
            self.bank.0[self.index].pins.fetch_sub(1, Ordering::Release);
        }
    }

    pub(crate) struct Samples {
        bank: Arc<Bank>,
        free: Vec<usize>,
        retired: Vec<usize>,
    }

    impl Samples {
        pub(crate) fn new(capacity: usize) -> Self {
            Self {
                bank: Arc::new(Bank((0..capacity).map(|_| Slot::new()).collect())),
                free: (0..capacity).rev().collect(),
                retired: Vec::with_capacity(capacity),
            }
        }

        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn capacity(&self) -> usize {
            self.bank.0.len()
        }

        pub(crate) fn bank(&self) -> Arc<Bank> {
            Arc::clone(&self.bank)
        }

        pub(crate) fn add(&mut self, clip: Clip) -> usize {
            self.collect();
            let index = self
                .free
                .pop()
                .expect("capacity covers every possible live lease");
            // SAFETY: The single producer owns all free slots. This one has no outstanding lease.
            unsafe { *self.bank.0[index].clip.get() = Some(clip) };
            index
        }

        pub(crate) fn lease(&self, index: usize) -> Lease {
            self.bank.0[index].pins.fetch_add(1, Ordering::Relaxed);
            Lease {
                bank: Arc::clone(&self.bank),
                index,
            }
        }

        pub(crate) fn retire(&mut self, index: usize) {
            self.retired.push(index);
            self.collect();
        }

        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn is_pinned(&self, index: usize) -> bool {
            self.bank.0[index].pins.load(Ordering::Acquire) != 0
        }

        pub(crate) fn collect(&mut self) {
            self.retired.retain(|&index| {
                let slot = &self.bank.0[index];
                if slot.pins.load(Ordering::Acquire) != 0 {
                    return true;
                }
                // SAFETY: A retired slot cannot be leased again. The Acquire load has observed
                // the end of every outstanding lease. Only this producer mutates the slot.
                unsafe { *slot.clip.get() = None };
                self.free.push(index);
                false
            });
        }
    }
}

pub(crate) use bank::{Bank, Lease, Samples};
