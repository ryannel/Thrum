//! The glyphs an interface has drawn so far, rasterised once each and packed on one page.

use std::{collections::HashMap, sync::Arc};

use thrum_render::sprite::{GlyphSheet, GlyphTile};

use crate::{Face, TextRun};

/// A shadow is a soft shape, so a large one is made this small and stretched.
const SHADE_PIXELS: u32 = 24;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    face: usize,
    frame: u32,
    pixels: u32,
    shade: Option<u32>,
}

/// One glyph of a run in its place: a frame of the page, its top left from the run's origin, and
/// how many output pixels each texel covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Frame in the glyph page's slot.
    pub frame: u32,
    /// Top left in output pixels from the text box's origin.
    pub offset: [f64; 2],
    /// Output pixels to a texel: one for a letter, more for a shadow.
    pub stretch: f32,
}

#[derive(Clone, Copy)]
struct Placed {
    frame: u32,
    offset: [i32; 2],
    stretch: u32,
}

/// Faces and the page their glyphs share.
pub struct Atlas {
    faces: Vec<Face>,
    sheet: Arc<GlyphSheet>,
    placed: HashMap<Key, Option<Placed>>,
    /// Open rows of the page: top, height and the next free column.
    shelves: Vec<[u32; 3]>,
    bottom: u32,
    full: bool,
}

impl Atlas {
    /// Start an empty page for these faces, which text names by their place here.
    pub fn new(faces: Vec<Face>) -> Self {
        Self {
            faces,
            sheet: Arc::default(),
            placed: HashMap::new(),
            shelves: Vec::new(),
            bottom: 0,
            full: false,
        }
    }

    /// The face text names by this number.
    ///
    /// # Panics
    /// The number must be a place in the list given to [`Self::new`].
    pub fn face(&self, face: usize) -> &Face {
        &self.faces[face]
    }

    /// The page as a paint list carries it.
    pub fn sheet(&self) -> Arc<GlyphSheet> {
        Arc::clone(&self.sheet)
    }

    /// Whether a glyph found no room since the page was last started.
    pub const fn full(&self) -> bool {
        self.full
    }

    /// Forget every glyph. The next runs draw only what is still on the screen.
    pub fn restart(&mut self) {
        self.restart_after(self.sheet.epoch);
    }

    /// Start again after the epoch of an atlas this one replaces on the same stage.
    pub fn restart_after(&mut self, epoch: u64) {
        self.sheet = Arc::new(GlyphSheet {
            epoch: epoch + 1,
            tiles: Vec::new(),
        });
        self.placed.clear();
        self.shelves.clear();
        self.bottom = 0;
        self.full = false;
    }

    /// The marks that draw one span of a run, laid out in `face` at `pixels`, or its soft shadow's. A
    /// thin stroke's shadow spreads out to little, so it is made `shade` times as dark.
    pub fn marks(
        &mut self,
        face: usize,
        pixels: u32,
        (run, span): (&TextRun, u32),
        shade: Option<u32>,
    ) -> Arc<[Mark]> {
        run.glyphs()
            .iter()
            .filter(|glyph| glyph.span == span)
            .filter_map(|glyph| {
                let key = Key {
                    face,
                    frame: glyph.frame,
                    pixels,
                    shade,
                };
                let placed = match self.placed.get(&key) {
                    Some(placed) => *placed,
                    None => self.place(key),
                }?;
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "pens and stretches are small whole pixels"
                )]
                Some(Mark {
                    frame: placed.frame,
                    offset: std::array::from_fn(|axis| {
                        glyph.pen[axis] as f64 + f64::from(placed.offset[axis])
                    }),
                    stretch: placed.stretch as f32,
                })
            })
            .collect()
    }

    fn place(&mut self, key: Key) -> Option<Placed> {
        let raster = self.faces[key.face].raster(key.frame, key.pixels);
        let Some((coverage, size, offset)) = raster else {
            self.placed.insert(key, None);
            return None;
        };
        let (coverage, size, offset, stretch) = if let Some(gain) = key.shade {
            shade(&coverage, size, offset, key.pixels, gain)
        } else {
            (coverage, size, offset, 1)
        };
        let Some(origin) = self.room(size) else {
            self.full = true;
            return None;
        };
        let sheet = Arc::make_mut(&mut self.sheet);
        sheet.tiles.push(Arc::new(GlyphTile {
            origin,
            size,
            coverage: coverage.into(),
        }));
        let placed = Placed {
            frame: u32::try_from(sheet.tiles.len()).expect("a page holds few tiles"),
            offset,
            stretch,
        };
        self.placed.insert(key, Some(placed));
        Some(placed)
    }

    /// The lowest shelf the tile fits without wasting much height, or a new one.
    fn room(&mut self, [width, height]: [u32; 2]) -> Option<[u32; 2]> {
        let page = GlyphSheet::PAGE;
        if self.sheet.tiles.len() >= GlyphSheet::TILES || width > page {
            return None;
        }
        // One texel between neighbours keeps a filtered shadow to itself.
        let [across, down] = [width + 1, height + 1];
        let shelf = self
            .shelves
            .iter_mut()
            .filter(|[_, tall, next]| {
                *tall >= down && *tall <= down + down / 3 + 2 && next + width <= page
            })
            .min_by_key(|[_, tall, _]| *tall);
        if let Some([top, _, next]) = shelf {
            let origin = [*next, *top];
            *next += across;
            return Some(origin);
        }
        if self.bottom + height > page {
            return None;
        }
        let origin = [0, self.bottom];
        self.shelves.push([self.bottom, down, across]);
        self.bottom += down;
        Some(origin)
    }
}

/// A letter's shadow: its coverage a little wider and blurred, at no more than
/// [`SHADE_PIXELS`] to the em.
fn shade(
    coverage: &[u8],
    [width, height]: [u32; 2],
    [left, top]: [i32; 2],
    pixels: u32,
    gain: u32,
) -> (Vec<u8>, [u32; 2], [i32; 2], u32) {
    let stretch = pixels.div_ceil(SHADE_PIXELS);
    let radius = (pixels / stretch).div_ceil(12).max(1);
    // Three passes of a box this wide are close to a Gaussian and end inside this margin.
    let margin = 3 * radius + 1;
    let step = stretch.cast_signed();
    // Shadows start on whole steps, so one letter's sits the same under every copy of it.
    let start = [left.div_euclid(step), top.div_euclid(step)];
    let lead = [left - start[0] * step, top - start[1] * step].map(i32::cast_unsigned);
    let size = [
        (lead[0] + width).div_ceil(stretch) + 2 * margin,
        (lead[1] + height).div_ceil(stretch) + 2 * margin,
    ];
    let columns = size[0] as usize;
    let mut soft = vec![0_u32; columns * size[1] as usize];
    for y in 0..height {
        for x in 0..width {
            let column = (lead[0] + x) / stretch + margin;
            let row = (lead[1] + y) / stretch + margin;
            soft[row as usize * columns + column as usize] +=
                u32::from(coverage[(y * width + x) as usize]);
        }
    }
    let area = stretch * stretch;
    for value in &mut soft {
        *value = *value * 16 / area;
    }
    for _ in 0..3 {
        blur(&mut soft, columns, radius as usize, 1);
        blur(&mut soft, columns, radius as usize, columns);
    }
    let coverage = soft
        .into_iter()
        .map(|value| u8::try_from((value * gain / 16).min(255)).unwrap_or(u8::MAX))
        .collect();
    let margin = margin.cast_signed();
    (
        coverage,
        size,
        start.map(|from| (from - margin) * step),
        stretch,
    )
}

/// One box pass along rows (`stride` 1) or columns (`stride` the row's length).
fn blur(values: &mut [u32], columns: usize, radius: usize, stride: usize) {
    let lines = values.len() / columns;
    let (count, length, next) = if stride == 1 {
        (lines, columns, columns)
    } else {
        (columns, lines, 1)
    };
    let width = u32::try_from(2 * radius + 1).expect("a small blur");
    let mut line = vec![0; length];
    for start in (0..count).map(|index| index * next) {
        for (index, value) in line.iter_mut().enumerate() {
            *value = values[start + index * stride];
        }
        let mut sum: u32 = line[..radius.min(length)].iter().sum();
        for index in 0..length {
            sum += line.get(index + radius).copied().unwrap_or(0);
            values[start + index * stride] = sum / width;
            if index >= radius {
                sum -= line[index - radius];
            }
        }
    }
}
