use std::sync::Arc;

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

pub(crate) type Bank = crate::lease::Bank<Clip>;
pub(crate) type Lease = crate::lease::Lease<Clip>;
pub(crate) type Samples = crate::lease::Pool<Clip>;
