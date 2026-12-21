use super::{AudioProductError as Error, HEADER, Header, MUSIC, encode_header, qoa};

/// The greatest number of recordings in a cooked music track.
pub const MAX_MUSIC_LAYERS: usize = 4;
const QOA_FILE_HEADER: usize = 8;
const LAYERED_CODEC: u8 = 2;
const NAMES_OFFSET: usize = HEADER + 3;

/// Byte count of a layered header for a valid ordered list of layer names.
pub fn layered_music_header_size(names: &[&str]) -> Option<usize> {
    if !(1..=MAX_MUSIC_LAYERS).contains(&names.len()) || !valid_names(names) {
        return None;
    }
    let bytes = names.iter().try_fold(0_u16, |total, name| {
        total.checked_add(u16::try_from(name.len()).ok()?.checked_add(2)?)
    })?;
    Some(NAMES_OFFSET + usize::from(bytes))
}

/// Builds the header of a layered track, followed by every layer's QOA frame for each stretch.
/// Returns none when a name cannot be represented, or the header buffer is too small.
pub fn layered_music_header<'a>(
    output: &'a mut [u8],
    frames: u32,
    channels: u8,
    point: Option<u32>,
    names: &[&str],
) -> Option<&'a [u8]> {
    let end = layered_music_header_size(names)?;
    let names_len = u16::try_from(end - NAMES_OFFSET).ok()?;
    let output = output.get_mut(..end)?;
    let payload = (end - HEADER) as u64 + codec_bytes(frames, channels) * names.len() as u64;
    output[..HEADER].copy_from_slice(&encode_header(
        MUSIC,
        LAYERED_CODEC,
        frames,
        channels,
        point,
        payload,
    ));
    output[HEADER] = u8::try_from(names.len()).ok()?;
    output[HEADER + 1..NAMES_OFFSET].copy_from_slice(&names_len.to_le_bytes());
    let mut at = NAMES_OFFSET;
    for name in names {
        output[at..at + 2].copy_from_slice(&u16::try_from(name.len()).ok()?.to_le_bytes());
        at += 2;
        output[at..at + name.len()].copy_from_slice(name.as_bytes());
        at += name.len();
    }
    Some(output)
}

fn codec_bytes(frames: u32, channels: u8) -> u64 {
    qoa::file_size(frames, channels) - QOA_FILE_HEADER as u64
}

fn valid_names(names: &[&str]) -> bool {
    names.iter().enumerate().all(|(i, name)| {
        !name.is_empty() && !name.contains(['/', '\\', '\0']) && !names[..i].contains(name)
    })
}

/// A music track holding the original compressed product bytes.
#[derive(Debug)]
pub struct MusicProduct<'a> {
    bytes: &'a [u8],
    layout: MusicLayout,
}

impl<'a> MusicProduct<'a> {
    /// Validates every layer's codec headers before exposing any of the track.
    ///
    /// # Errors
    /// Returns the first format or length error.
    pub fn open(bytes: &'a [u8]) -> Result<Self, Error> {
        let layout = MusicLayout::open(bytes)?;
        if bytes.len() != layout.byte_len() {
            return Err(Error::Length);
        }
        layout.validate_prefix(bytes, 0)?;
        Ok(Self { bytes, layout })
    }

    /// The promised length, channels, layers and optional loop point.
    pub fn layout(&self) -> MusicLayout {
        self.layout
    }

    /// Original immutable product bytes, including the headers.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// The standalone QOA file in a legacy one-layer track, or the interleaved codec frames.
    pub fn qoa(&self) -> &'a [u8] {
        let start = if self.layout.legacy {
            HEADER
        } else {
            self.layout.codec_start
        };
        &self.bytes[start..]
    }
}

/// Validated music headers, usable during an ordered transfer.
#[derive(Clone, Copy, Debug)]
pub struct MusicLayout {
    header: Header,
    codec_start: usize,
    layers: u8,
    legacy: bool,
}

impl MusicLayout {
    /// Bytes in a legacy music header. A layered header also holds the layer names.
    pub const HEADER_BYTES: usize = HEADER + QOA_FILE_HEADER;

    /// Read the product and codec layout, including all layer names.
    ///
    /// # Errors
    /// Refuses a truncated or invalid header and an inconsistent payload length.
    pub fn open(bytes: &[u8]) -> Result<Self, Error> {
        let codec = *bytes.get(11).ok_or(Error::Length)?;
        let legacy = codec != LAYERED_CODEC;
        let header = Header::parse(bytes, MUSIC, if legacy { 1 } else { LAYERED_CODEC })?;
        let (codec_start, layers) = if legacy {
            (Self::HEADER_BYTES, 1)
        } else {
            let layers = *bytes.get(HEADER).ok_or(Error::Length)?;
            if !(1..=MAX_MUSIC_LAYERS).contains(&usize::from(layers)) {
                return Err(Error::Layers);
            }
            let len = bytes.get(HEADER + 1..NAMES_OFFSET).ok_or(Error::Length)?;
            let end = NAMES_OFFSET + usize::from(u16::from_le_bytes([len[0], len[1]]));
            let names = bytes.get(NAMES_OFFSET..end).ok_or(Error::Length)?;
            parse_names(names, usize::from(layers)).ok_or(Error::LayerNames)?;
            (end, layers)
        };
        if codec_bytes(header.frames, header.channels) * u64::from(layers)
            + (codec_start - HEADER) as u64
            != header.payload as u64
            || header.payload.checked_add(HEADER).is_none()
        {
            return Err(Error::Length);
        }
        // Legacy tracks report an inconsistent product length before inspecting the QOA file.
        if legacy {
            let file = bytes.get(HEADER..codec_start).ok_or(Error::Length)?;
            if file[..4] != *b"qoaf" || file[4..] != header.frames.to_be_bytes() {
                return Err(Error::Qoa);
            }
        }
        Ok(Self {
            header,
            codec_start,
            layers,
            legacy,
        })
    }

    /// Number of bytes to send before any codec frames, including the layer names.
    pub fn header_bytes(self) -> usize {
        self.codec_start
    }

    /// Size of the complete cooked track in bytes.
    pub fn byte_len(self) -> usize {
        HEADER + self.header.payload
    }

    /// Length of the track in 48 kHz frames.
    pub fn frames(self) -> u32 {
        self.header.frames
    }

    /// Number of channels per frame.
    pub fn channels(self) -> u8 {
        self.header.channels
    }

    /// Number of synchronized recordings.
    pub fn layers(self) -> usize {
        usize::from(self.layers)
    }

    /// Layer names from the prefix used to open this layout, in track order.
    /// Returns none if the supplied prefix does not hold valid names.
    pub fn layer_names(self, bytes: &[u8]) -> Option<impl ExactSizeIterator<Item = &str>> {
        let names = if self.legacy {
            [""; MAX_MUSIC_LAYERS]
        } else {
            parse_names(bytes.get(NAMES_OFFSET..self.codec_start)?, self.layers())?
        };
        Some(names.into_iter().take(self.layers()))
    }

    /// First frame played after a looping track reaches its end.
    pub fn loop_point(self) -> Option<u32> {
        self.header.loop_point
    }

    /// Number of multi-layer QOA stretches of up to 5,120 frames in this track.
    pub fn stretch_count(self) -> u32 {
        self.frames().div_ceil(qoa::FRAME_SAMPLES)
    }

    /// Maximum byte length of a single multi-layer stretch for this layout's layer and channel counts.
    pub fn max_stretch_bytes(self) -> usize {
        self.layers() * qoa::frame_size(qoa::FRAME_SAMPLES, self.channels()) as usize
    }

    /// Byte range in the cooked product for the multi-layer stretch starting at `start_frame`.
    pub fn stretch_range(self, start_frame: u32) -> Option<core::ops::Range<usize>> {
        if start_frame >= self.frames() || !start_frame.is_multiple_of(qoa::FRAME_SAMPLES) {
            return None;
        }
        let count = (self.frames() - start_frame).min(qoa::FRAME_SAMPLES);
        let start = self.frame_at(start_frame, 0);
        let len = self.layers() * qoa::frame_size(count, self.channels()) as usize;
        Some(start..start + len)
    }

    /// Validate all layers' QOA headers and tail padding for one multi-layer stretch block.
    ///
    /// # Errors
    /// Refuses an invalid stretch position, mismatched length, corrupt QOA header, or nonzero tail padding.
    pub fn validate_stretch(self, start_frame: u32, block: &[u8]) -> Result<(), Error> {
        let range = self.stretch_range(start_frame).ok_or(Error::Length)?;
        if block.len() != range.len() {
            return Err(Error::Length);
        }
        let count = (self.frames() - start_frame).min(qoa::FRAME_SAMPLES);
        let channels = self.channels();
        let frame_len = qoa::frame_size(count, channels) as usize;
        for layer in 0..self.layers() {
            let start = layer * frame_len;
            let header = block.get(start..start + 8).ok_or(Error::Length)?;
            if header != qoa::frame_header(count, channels) {
                return Err(Error::Qoa);
            }
            let tail = count % qoa::SLICE_SAMPLES;
            if tail != 0 {
                let last = block
                    .get(start + frame_len - 8 * usize::from(channels)..start + frame_len)
                    .ok_or(Error::Length)?;
                let blank = (1_u64 << ((qoa::SLICE_SAMPLES - tail) * 3)) - 1;
                if last
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .any(|word| u64::from_be_bytes(*word) & blank != 0)
                {
                    return Err(Error::Qoa);
                }
            }
        }
        Ok(())
    }

    pub(super) fn frame_at(self, position: u32, layer: usize) -> usize {
        let count = (self.frames() - position).min(qoa::FRAME_SAMPLES);
        self.codec_start
            + self.layers() * qoa::frame_offset(position, self.channels())
            + layer * qoa::frame_size(count, self.channels()) as usize
    }

    /// Verify newly available codec headers, including a header in a partially arrived stretch.
    /// Start at zero, then pass the returned stretch position on the next append.
    ///
    /// # Errors
    /// Refuses an oversized prefix or an inconsistent QOA frame header.
    pub fn validate_prefix(self, bytes: &[u8], mut next: u32) -> Result<u32, Error> {
        if bytes.len() > self.byte_len()
            || next > self.frames()
            || (next != self.frames() && !next.is_multiple_of(qoa::FRAME_SAMPLES))
        {
            return Err(Error::Length);
        }
        let channels = self.channels();
        while next < self.frames() {
            let count = (self.frames() - next).min(qoa::FRAME_SAMPLES);
            let frame_len = qoa::frame_size(count, channels) as usize;
            for layer in 0..self.layers() {
                let start = self.frame_at(next, layer);
                let Some(header) = bytes.get(start..start + 8) else {
                    return Ok(next);
                };
                if header != qoa::frame_header(count, channels) {
                    return Err(Error::Qoa);
                }
                let tail = count % qoa::SLICE_SAMPLES;
                if tail != 0
                    && let Some(last) =
                        bytes.get(start + frame_len - 8 * usize::from(channels)..start + frame_len)
                {
                    let blank = (1_u64 << ((qoa::SLICE_SAMPLES - tail) * 3)) - 1;
                    if last
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .any(|word| u64::from_be_bytes(*word) & blank != 0)
                    {
                        return Err(Error::Qoa);
                    }
                }
            }
            // Keep checking this stretch until all its available bytes, including tail padding,
            // have arrived. Work per append is bounded by the layer count plus the new stretches.
            if bytes.len() < self.frame_at(next, self.layers() - 1) + frame_len {
                break;
            }
            next += count;
        }
        Ok(next)
    }
}

fn parse_names(mut bytes: &[u8], layers: usize) -> Option<[&str; MAX_MUSIC_LAYERS]> {
    let mut names = [""; MAX_MUSIC_LAYERS];
    for name in &mut names[..layers] {
        let (len, rest) = bytes.split_first_chunk::<2>()?;
        let (text, rest) = rest.split_at_checked(usize::from(u16::from_le_bytes(*len)))?;
        *name = core::str::from_utf8(text).ok()?;
        bytes = rest;
    }
    (bytes.is_empty() && valid_names(&names[..layers])).then_some(names)
}
