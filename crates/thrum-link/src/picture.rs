//! A picture as the link carries it: a PNG in base64.

use std::fmt;

use image::{
    ImageEncoder as _,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};

/// The largest PNG the link carries, which is also what a tool shows an agent in one piece.
const MAX_PNG: usize = 5 * 1024 * 1024;

/// Why a picture cannot be carried.
#[derive(Debug)]
pub enum PictureError {
    /// The pixels do not fill the picture they are said to.
    Incomplete,
    /// The encoder failed.
    Encode(image::ImageError),
    /// The PNG is larger than the link carries.
    TooLarge {
        /// Its bytes.
        bytes: usize,
    },
}

impl fmt::Display for PictureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => formatter.write_str("the pixels do not fill the picture"),
            Self::Encode(error) => error.fmt(formatter),
            Self::TooLarge { bytes } => write!(
                formatter,
                "the submitted PNG exceeds the dev link limit: {bytes} bytes of {MAX_PNG}"
            ),
        }
    }
}

impl std::error::Error for PictureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Encode(error) => Some(error),
            Self::Incomplete | Self::TooLarge { .. } => None,
        }
    }
}

/// Encode tightly packed RGBA8 display pixels.
///
/// Trying every row filter on every pixel dominates a debug capture of a flat-coloured game, so
/// adaptive compression is kept for pictures which would otherwise no longer fit. Both encode the
/// same pixels.
///
/// # Errors
/// Refuses bytes that do not fill the picture and a PNG larger than the link carries.
pub fn png(rgba: &[u8], [width, height]: [u32; 2]) -> Result<Vec<u8>, PictureError> {
    // The encoder panics on these.
    if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return Err(PictureError::Incomplete);
    }
    let mut png = Vec::new();
    // The fast RLE encoder cannot exploit repeated four-byte colours on
    // unfiltered rows. Level 1 matches repeated pixels across each scanline.
    for (compression, filter) in [
        (CompressionType::Level(1), FilterType::NoFilter),
        (CompressionType::Fast, FilterType::Adaptive),
    ] {
        png.clear();
        PngEncoder::new_with_quality(&mut png, compression, filter)
            .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
            .map_err(PictureError::Encode)?;
        if png.len() <= MAX_PNG {
            return Ok(png);
        }
    }
    Err(PictureError::TooLarge { bytes: png.len() })
}

/// Write bytes in the standard padded base64 alphabet, the one direction the link needs.
#[must_use]
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let character = |index: u8| char::from(ALPHABET[usize::from(index)]);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        output.push(character(first >> 2));
        output.push(character(((first & 3) << 4) | (second >> 4)));
        output.push(if chunk.len() > 1 {
            character(((second & 15) << 2) | (third >> 6))
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            character(third & 63)
        } else {
            '='
        });
    }
    output
}
