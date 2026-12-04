//! An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.
//!
//! Validated 48 kHz sound and music products.
#![no_std]

mod music;
pub mod qoa;

pub use music::{
    MAX_MUSIC_LAYERS, MusicLayout, MusicProduct, layered_music_header, layered_music_header_size,
};

use core::fmt;

const HEADER: usize = 32;
const VERSION: u16 = 1;
const NO_LOOP: u32 = u32::MAX;
const SOUND: [u8; 8] = *b"THRSOUND";
const MUSIC: [u8; 8] = *b"THRMUSIC";
/// Shared sample rate of every cooked sound, music track and audio mix.
pub const SAMPLE_RATE: u32 = 48_000;

/// Why the cooked sound or music could not be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioProductError {
    /// The product has another kind's marker.
    Marker,
    /// The format version or reserved fields are unknown.
    Version,
    /// The product is truncated or has an inconsistent byte or frame count.
    Length,
    /// The format supports mono and stereo.
    Channels,
    /// The product rate must be 48 kHz.
    Rate,
    /// The product names an unsupported codec.
    Codec,
    /// The loop point does not name a frame in the track.
    LoopPoint,
    /// The QOA file or frame header disagrees with the product.
    Qoa,
    /// A layered track has an invalid layer count.
    Layers,
    /// Layer names are invalid, empty or repeated.
    LayerNames,
}

impl fmt::Display for AudioProductError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cause = match self {
            Self::Marker => "incorrect kind marker",
            Self::Version => "unknown version or reserved value",
            Self::Length => "inconsistent or truncated payload length",
            Self::Channels => "expected one or two channels",
            Self::Rate => "expected 48,000 Hz",
            Self::Codec => "unknown codec",
            Self::LoopPoint => "loop point is outside the track",
            Self::Qoa => "invalid QOA file or frame header",
            Self::Layers => "expected one to four music layers",
            Self::LayerNames => "invalid or repeated music layer name",
        };
        write!(f, "invalid cooked audio: {cause}")
    }
}

impl core::error::Error for AudioProductError {}

#[derive(Clone, Copy, Debug)]
struct Header {
    frames: u32,
    channels: u8,
    loop_point: Option<u32>,
    payload: usize,
}

impl Header {
    fn parse(bytes: &[u8], marker: [u8; 8], codec: u8) -> Result<Self, AudioProductError> {
        use AudioProductError as Error;
        let bytes = bytes.first_chunk::<HEADER>().ok_or(Error::Length)?;
        if bytes[..8] != marker {
            return Err(Error::Marker);
        }
        if bytes[8..10] != VERSION.to_le_bytes() {
            return Err(Error::Version);
        }
        let channels = bytes[10];
        if !(1..=2).contains(&channels) {
            return Err(Error::Channels);
        }
        if bytes[11] != codec {
            return Err(Error::Codec);
        }
        if bytes[12..16] != SAMPLE_RATE.to_le_bytes() {
            return Err(Error::Rate);
        }
        let frames = read_u32(bytes, 16);
        let point = read_u32(bytes, 20);
        if frames == 0 {
            return Err(Error::Length);
        }
        let loop_point = (point != NO_LOOP).then_some(point);
        if loop_point.is_some_and(|point| point >= frames || marker == SOUND) {
            return Err(Error::LoopPoint);
        }
        let payload = usize::try_from(u64::from_le_bytes(
            bytes[24..32].try_into().expect("fixed header"),
        ))
        .map_err(|_| Error::Length)?;
        Ok(Self {
            frames,
            channels,
            loop_point,
            payload,
        })
    }
}

fn read_u32(bytes: &[u8], from: usize) -> u32 {
    u32::from_le_bytes(bytes[from..from + 4].try_into().expect("fixed header"))
}

/// Write the sound product header preceding little-endian interleaved PCM.
#[must_use]
pub fn sound_header(frames: u32, channels: u8) -> [u8; HEADER] {
    encode_header(
        SOUND,
        0,
        frames,
        channels,
        None,
        u64::from(frames) * u64::from(channels) * 2,
    )
}

/// Write the music product header preceding the QOA file.
#[must_use]
pub fn music_header(frames: u32, channels: u8, loop_point: Option<u32>) -> [u8; HEADER] {
    encode_header(
        MUSIC,
        1,
        frames,
        channels,
        loop_point,
        qoa::file_size(frames, channels),
    )
}

fn encode_header(
    marker: [u8; 8],
    codec: u8,
    frames: u32,
    channels: u8,
    loop_point: Option<u32>,
    payload: u64,
) -> [u8; HEADER] {
    let mut out = [0; HEADER];
    out[..8].copy_from_slice(&marker);
    out[8..10].copy_from_slice(&VERSION.to_le_bytes());
    out[10] = channels;
    out[11] = codec;
    out[12..16].copy_from_slice(&SAMPLE_RATE.to_le_bytes());
    out[16..20].copy_from_slice(&frames.to_le_bytes());
    out[20..24].copy_from_slice(&loop_point.unwrap_or(NO_LOOP).to_le_bytes());
    out[24..32].copy_from_slice(&payload.to_le_bytes());
    out
}

/// A sound product holding interleaved, signed 16-bit PCM.
#[derive(Debug)]
pub struct SoundProduct<'a> {
    bytes: &'a [u8],
    header: Header,
}

impl<'a> SoundProduct<'a> {
    /// Validates the complete product before exposing any sample.
    ///
    /// # Errors
    /// Returns the first format or length error.
    pub fn open(bytes: &'a [u8]) -> Result<Self, AudioProductError> {
        let header = Header::parse(bytes, SOUND, 0)?;
        if u64::from(header.frames) * u64::from(header.channels) * 2 != header.payload as u64
            || bytes.len().checked_sub(HEADER) != Some(header.payload)
        {
            return Err(AudioProductError::Length);
        }
        Ok(Self { bytes, header })
    }

    /// Interleaved samples in channel order.
    pub fn samples(&self) -> impl ExactSizeIterator<Item = i16> + '_ {
        self.pcm()
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes)
    }

    /// Interleaved PCM as little-endian bytes.
    pub fn pcm(&self) -> &[u8] {
        &self.bytes[HEADER..]
    }

    /// Number of 48 kHz frames.
    pub fn frames(&self) -> u32 {
        self.header.frames
    }

    /// Number of channels per frame.
    pub fn channels(&self) -> u8 {
        self.header.channels
    }
}
