//! Validated 48 kHz sound and music products.
#![no_std]

pub mod qoa;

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

/// A music track holding the original compressed product bytes.
#[derive(Debug)]
pub struct MusicProduct<'a> {
    bytes: &'a [u8],
    layout: MusicLayout,
}

impl<'a> MusicProduct<'a> {
    /// Validates every QOA frame's layout before exposing any of the track.
    ///
    /// # Errors
    /// Returns the first format or length error.
    pub fn open(bytes: &'a [u8]) -> Result<Self, AudioProductError> {
        let layout = MusicLayout::open(bytes)?;
        if bytes.len() != layout.byte_len() {
            return Err(AudioProductError::Length);
        }
        layout.validate_prefix(bytes, 0)?;
        Ok(Self { bytes, layout })
    }

    /// The promised length, channels and optional loop point.
    pub fn layout(&self) -> MusicLayout {
        self.layout
    }

    /// Original immutable product bytes, including the headers.
    pub fn bytes(&self) -> &[u8] {
        self.bytes
    }

    /// The standalone QOA file inside the track.
    pub fn qoa(&self) -> &[u8] {
        &self.bytes()[HEADER..]
    }
}

/// The validated fixed-length product and QOA file headers, usable during an ordered transfer.
#[derive(Clone, Copy, Debug)]
pub struct MusicLayout(Header);

impl MusicLayout {
    /// Bytes needed before accepting the first piece of a music track.
    pub const HEADER_BYTES: usize = HEADER + 8;

    /// Read the product and QOA file headers from the beginning of the track.
    ///
    /// # Errors
    /// Returns a format or length error for either header.
    pub fn open(bytes: &[u8]) -> Result<Self, AudioProductError> {
        let header = Header::parse(bytes, MUSIC, 1)?;
        if header.payload as u64 != qoa::file_size(header.frames, header.channels)
            || header.payload.checked_add(HEADER).is_none()
        {
            return Err(AudioProductError::Length);
        }
        let file = bytes
            .get(HEADER..Self::HEADER_BYTES)
            .ok_or(AudioProductError::Length)?;
        if file[..4] != *b"qoaf" || file[4..] != header.frames.to_be_bytes() {
            return Err(AudioProductError::Qoa);
        }
        Ok(Self(header))
    }

    /// Size of the complete cooked track in bytes.
    pub fn byte_len(self) -> usize {
        HEADER + self.0.payload
    }

    /// Length of the track in 48 kHz frames.
    pub fn frames(self) -> u32 {
        self.0.frames
    }

    /// Number of channels per frame.
    pub fn channels(self) -> u8 {
        self.0.channels
    }

    /// First frame played after a looping track reaches its end.
    pub fn loop_point(self) -> Option<u32> {
        self.0.loop_point
    }

    /// Verify all newly available codec frame headers. Start at zero, then pass the
    /// returned frame index on the next append. The prefix is always from the start of the file.
    ///
    /// # Errors
    /// Refuses an oversized prefix or an inconsistent QOA frame header.
    pub fn validate_prefix(self, bytes: &[u8], mut next: u32) -> Result<u32, AudioProductError> {
        if bytes.len() > self.byte_len() {
            return Err(AudioProductError::Length);
        }
        let channels = self.channels();
        while next < self.frames() {
            let offset = Self::HEADER_BYTES + qoa::frame_offset(next, channels);
            let Some(header) = bytes.get(offset..offset + 8) else {
                break;
            };
            let count = (self.frames() - next).min(qoa::FRAME_SAMPLES);
            if header != qoa::frame_header(count, channels) {
                return Err(AudioProductError::Qoa);
            }
            next += count;
        }
        if bytes.len() == self.byte_len() {
            let tail = self.frames() % qoa::SLICE_SAMPLES;
            if tail != 0 {
                let blank_bits = (qoa::SLICE_SAMPLES - tail) * 3;
                let blank = (1_u64 << blank_bits) - 1;
                let last = &bytes[bytes.len() - 8 * usize::from(channels)..];
                for word in last.as_chunks::<8>().0 {
                    if u64::from_be_bytes(*word) & blank != 0 {
                        return Err(AudioProductError::Qoa);
                    }
                }
            }
        }
        Ok(next)
    }
}
