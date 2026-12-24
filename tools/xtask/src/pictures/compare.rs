//! How far a drawn picture is from its reference, and whether a person could tell.

use std::{error::Error, fs::File, io::BufWriter, path::Path};

/// Eight-bit RGB, rows from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) width: usize,
    pub(crate) rgb: Vec<u8>,
}

impl Image {
    /// A PNG of eight-bit RGB or RGBA; alpha is dropped.
    pub(crate) fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let named = |error: &dyn Error| format!("{}: {error}", path.display());
        let file = std::io::BufReader::new(File::open(path).map_err(|error| named(&error))?);
        let mut reader = png::Decoder::new(file)
            .read_info()
            .map_err(|error| named(&error))?;
        let size = reader.output_buffer_size().ok_or("a picture too large")?;
        let mut bytes = vec![0; size];
        let frame = reader
            .next_frame(&mut bytes)
            .map_err(|error| named(&error))?;
        bytes.truncate(frame.buffer_size());
        let rgb = match (frame.color_type, frame.bit_depth) {
            (png::ColorType::Rgb, png::BitDepth::Eight) => bytes,
            (png::ColorType::Rgba, png::BitDepth::Eight) => opaque(&bytes, [0, 1, 2]),
            other => return Err(format!("{}: {other:?} is not read", path.display()).into()),
        };
        Ok(Self {
            width: frame.width as usize,
            rgb,
        })
    }

    /// Raw four-byte pixels, with red, green and blue at `order`.
    pub(crate) fn raw(bytes: &[u8], width: usize, order: [usize; 3]) -> Self {
        Self {
            width,
            rgb: opaque(bytes, order),
        }
    }

    pub(crate) fn height(&self) -> usize {
        self.rgb.len() / 3 / self.width.max(1)
    }

    pub(crate) fn write(&self, path: &Path, small: bool) -> Result<(), Box<dyn Error>> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let extent = [self.width, self.height()].map(u32::try_from);
        let file = BufWriter::new(File::create(path)?);
        let mut encoder = png::Encoder::new(file, extent[0]?, extent[1]?);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(if small {
            png::Compression::High
        } else {
            png::Compression::Fast
        });
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.rgb)?;
        writer.finish()?;
        Ok(())
    }
}

fn opaque(bytes: &[u8], order: [usize; 3]) -> Vec<u8> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| order.map(|channel| pixel[channel]))
        .collect()
}

/// A patch is this many pixels a side.
const PATCH: usize = 16;
/// A pixel that moved this many steps of 255 or fewer has not visibly moved on its own.
pub(super) const STEP: u8 = 4;

/// How far one picture may be from another and still look the same.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Pixels in a million that may move by more than [`STEP`].
    pub(crate) moved: f64,
    /// How far the average colour of a patch may move. Rounding goes both ways and cancels in a
    /// patch; light, shade, a shape or a shifted edge does not.
    pub(crate) patch: f64,
    /// How far the whole picture may move on average, whichever way.
    pub(crate) average: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Difference {
    /// Pixels that are not the same to the bit.
    pub(crate) changed: usize,
    /// Pixels, of a million, that moved by more than [`STEP`].
    pub(crate) moved: f64,
    /// The most any channel of any pixel moved.
    pub(crate) most: u8,
    /// The most the average of any channel of any patch moved, and that patch's corner.
    pub(crate) patch: f64,
    pub(crate) at: [usize; 2],
    pub(crate) average: f64,
}

impl Difference {
    /// `None` for pictures of different sizes.
    #[expect(clippy::cast_precision_loss, reason = "counts of a picture's pixels")]
    pub(crate) fn between(old: &Image, new: &Image) -> Option<Self> {
        if old.width != new.width || old.rgb.len() != new.rgb.len() {
            return None;
        }
        if old == new {
            return Some(Self::default());
        }
        let across = old.width.div_ceil(PATCH);
        // The signed sum of each channel's change, and the pixels, of every patch.
        let mut patches = vec![([0_i64; 3], 0_u32); across * old.height().div_ceil(PATCH)];
        let mut found = Self::default();
        let (mut moved, mut total) = (0_usize, 0_u64);
        let pixels = old.rgb.as_chunks::<3>().0;
        for (index, (before, after)) in pixels.iter().zip(new.rgb.as_chunks::<3>().0).enumerate() {
            let (x, y) = (index % old.width, index / old.width);
            let patch = &mut patches[y / PATCH * across + x / PATCH];
            patch.1 += 1;
            if before == after {
                continue;
            }
            let mut step = 0;
            for channel in 0..3 {
                patch.0[channel] += i64::from(after[channel]) - i64::from(before[channel]);
                let by = after[channel].abs_diff(before[channel]);
                total += u64::from(by);
                step = step.max(by);
            }
            found.changed += 1;
            moved += usize::from(step > STEP);
            found.most = found.most.max(step);
        }
        for (index, (sums, count)) in patches.iter().enumerate() {
            let furthest = sums.iter().map(|sum| sum.unsigned_abs()).max().unwrap_or(0);
            let by = furthest as f64 / f64::from(*count).max(1.0);
            if by > found.patch {
                found.patch = by;
                found.at = [index % across * PATCH, index / across * PATCH];
            }
        }
        found.moved = moved as f64 * 1e6 / pixels.len() as f64;
        found.average = total as f64 / old.rgb.len() as f64;
        Some(found)
    }

    pub(crate) fn within(&self, limits: &Limits) -> bool {
        self.moved <= limits.moved && self.patch <= limits.patch && self.average <= limits.average
    }
}

/// The old picture, the new one and what changed, side by side. The change is shown sixteen times
/// as strong.
pub(crate) fn side_by_side(old: &Image, new: &Image) -> Image {
    let width = old.width.max(new.width);
    let height = old.height().max(new.height());
    let mut rgb = Vec::with_capacity(width * height * 9);
    let pixel = |image: &Image, x: usize, y: usize| -> [u8; 3] {
        let at = (y * image.width + x) * 3;
        if x < image.width && at < image.rgb.len() {
            [image.rgb[at], image.rgb[at + 1], image.rgb[at + 2]]
        } else {
            [0; 3]
        }
    };
    for y in 0..height {
        for part in 0..3 {
            for x in 0..width {
                let (before, after) = (pixel(old, x, y), pixel(new, x, y));
                rgb.extend(match part {
                    0 => before,
                    1 => after,
                    _ => [0, 1, 2].map(|c| before[c].abs_diff(after[c]).saturating_mul(16)),
                });
            }
        }
    }
    Image {
        width: width * 3,
        rgb,
    }
}
