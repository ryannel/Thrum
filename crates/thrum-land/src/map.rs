//! A grey picture laid over the whole ground.

use std::fmt;

use thrum_core::profile::Number;

use crate::{index, n};

/// A grey picture that says how much of a soil lies at each place: none where it is black, all where
/// it is white. North is at its top.
#[derive(Clone, PartialEq, Eq)]
pub struct Map {
    width: i32,
    height: i32,
    grey: Vec<u8>,
}

/// Why a picture is no map.
#[derive(Debug)]
pub enum MapError {
    /// The file is not a PNG that can be read.
    Png(png::DecodingError),
    /// The picture has no pixels, or more than 8,192 along a side.
    Size([u32; 2]),
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Png(error) => write!(f, "not a PNG that can be read: {error}"),
            Self::Size([width, height]) => {
                write!(f, "{width} by {height} pixels, where 1 to 8,192 a side fit")
            }
        }
    }
}

impl std::error::Error for MapError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Png(error) => Some(error),
            Self::Size(_) => None,
        }
    }
}

impl Map {
    /// Pixels along the longest side a map may have.
    pub const LARGEST: u32 = 8_192;

    /// A map from its pixels, row by row from the north-west corner. `None` when they do not fill
    /// its size.
    #[must_use]
    pub fn from_grey(width: u32, height: u32, grey: Vec<u8>) -> Option<Self> {
        let fits = |side: &u32| (1..=Self::LARGEST).contains(side);
        let sound = fits(&width) && fits(&height) && grey.len() == (width * height) as usize;
        sound.then(|| Self {
            width: width.cast_signed(),
            height: height.cast_signed(),
            grey,
        })
    }

    /// Read a PNG. A coloured one counts by how bright it is.
    ///
    /// # Errors
    /// Reports a file that is no PNG, or one too large.
    pub fn from_png(bytes: &[u8]) -> Result<Self, MapError> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(MapError::Png)?;
        let (width, height) = reader.info().size();
        let refused = || MapError::Size([width, height]);
        if width.max(height) > Self::LARGEST {
            return Err(refused());
        }
        let mut pixels = vec![0; reader.output_buffer_size().ok_or_else(refused)?];
        reader.next_frame(&mut pixels).map_err(MapError::Png)?;
        let (colour, _) = reader.output_color_type();
        let channels = colour.samples();
        let grey = pixels
            .chunks_exact(channels)
            .map(|pixel| match *pixel {
                [r, g, b] | [r, g, b, _] => {
                    // Whole numbers, so that every machine reads one map.
                    let bright = 54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b);
                    u8::try_from(bright >> 8).unwrap_or(u8::MAX)
                }
                _ => pixel[0],
            })
            .collect();
        Self::from_grey(width, height, grey).ok_or_else(refused)
    }

    /// Pixels along x and along z.
    #[must_use]
    pub const fn size(&self) -> [u32; 2] {
        [self.width.cast_unsigned(), self.height.cast_unsigned()]
    }

    /// The pixels, row by row from the north-west corner.
    #[must_use]
    pub fn grey(&self) -> &[u8] {
        &self.grey
    }

    /// How white the map is at a point `across` the whole ground, from 0 to 1 along x and z. The
    /// middles of its pixels are read, and what lies between two of them is mixed.
    pub fn at(&self, across: [Number; 2]) -> Number {
        let along = |across: Number, count: i32| {
            let last = n(count - 1);
            let at = (across * n(count) - Number::literal(0.5)).clamp(Number::ZERO, last);
            let low = at.floor();
            let first = low.to_i32();
            (first, (first + 1).min(count - 1), at - low)
        };
        let (west, east, u) = along(across[0], self.width);
        let (north, south, v) = along(across[1], self.height);
        let read = |x: i32, z: i32| {
            n(i32::from(
                self.grey[index(z) * index(self.width) + index(x)],
            ))
        };
        let mix = |a: Number, b: Number, t: Number| a + (b - a) * t;
        let top = mix(read(west, north), read(east, north), u);
        let bottom = mix(read(west, south), read(east, south), u);
        mix(top, bottom, v) / n(255)
    }
}

impl fmt::Debug for Map {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Map({} by {} pixels)", self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_is_read_from_a_png_with_north_at_its_top() {
        let mut file = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut file, 2, 2);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let pixels = [255, 255, 255, 0, 0, 0, 0, 0, 0, 128, 128, 128];
            encoder
                .write_header()
                .and_then(|mut file| file.write_image_data(&pixels))
                .unwrap();
        }
        let map = Map::from_png(&file).unwrap();
        assert_eq!((map.size(), map.grey()), ([2, 2], &[255, 0, 0, 128][..]));
        let at = |x: f32, z: f32| {
            let at = map.at([Number::literal(x), Number::literal(z)]);
            f32::from_bits(at.to_bits())
        };
        assert_eq!([at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0)], [1.0, 0.0, 0.0]);
        assert!((at(0.5, 0.25) - 0.5).abs() < 1e-6, "between two pixels");
        assert!(matches!(
            Map::from_png(b"no picture"),
            Err(MapError::Png(_))
        ));
        assert!(Map::from_grey(2, 2, vec![0; 3]).is_none());
    }
}
