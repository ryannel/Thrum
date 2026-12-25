//! What was placed, as the rows the stage draws.

use std::sync::Arc;

use thrum_ui::{Mark, PaintClip, PaintList, Plate, SpriteRow};

#[cfg(feature = "dev")]
use super::Identity;
use super::{
    art::{Art, PAGE},
    layout::{Clip, Draw, Item, Shown},
};

/// The rows of one picture and the clips they name.
#[derive(Default)]
pub(super) struct Rows {
    pub(super) rows: Vec<SpriteRow>,
    pub(super) clips: Vec<PaintClip>,
    /// The label that is being drawn, by its number among them.
    #[cfg(feature = "dev")]
    pub(super) label: Option<usize>,
    /// How many rows each part has, for whoever points at one.
    #[cfg(feature = "dev")]
    pub(super) runs: Vec<Run>,
}

/// Rows in a line that are of one part: how many, the label they are of, and the part.
#[cfg(feature = "dev")]
pub(super) type Run = (usize, Option<usize>, Identity);

impl Rows {
    pub(super) fn draw(&mut self, item: &Item, art: &Art) {
        self.moved(item, art, [0.0; 2], 1.0);
    }

    /// Draw an item this many pixels to the right and down of where it was placed, and so clear.
    pub(super) fn moved(&mut self, item: &Item, art: &Art, by: [f64; 2], alpha: f32) {
        let alpha = item.shown.alpha * alpha;
        if alpha <= 0.0 {
            return;
        }
        let first = self.rows.len();
        self.lay(item, art);
        let clip = match item.shown.clip {
            None => Some(0),
            Some(clip) => self.clip(clip, by),
        };
        let Some(clip) = clip else {
            self.rows.truncate(first);
            return;
        };
        #[cfg(feature = "dev")]
        if self.rows.len() > first {
            let count = self.rows.len() - first;
            self.runs.push((count, self.label, item.key));
        }
        let Shown { grown, shift, .. } = item.shown;
        let plain = grown.to_bits() == 1.0_f64.to_bits();
        for row in &mut self.rows[first..] {
            row.layer = clip;
            row.tint[3] *= alpha;
            for axis in 0..2 {
                row.position[axis] = if plain {
                    row.position[axis] + shift[axis] + by[axis]
                } else {
                    row.position[axis].mul_add(grown, shift[axis] + by[axis])
                };
            }
            let plate = row.sheet == PAGE && row.frame == 0;
            if plate {
                row.flash[3] *= alpha;
            }
            if !plain {
                let grown = narrow(grown);
                row.scale = row.scale.map(|side| side * grown);
                // Radius, border and blur are lengths too, and so is a kept edge.
                row.additive *= grown;
                if plate {
                    row.unlit *= grown;
                }
            }
        }
    }

    fn clip(&mut self, clip: Clip, by: [f64; 2]) -> Option<i32> {
        let [x, y, wide, high] = clip.rect;
        let corner = [x + by[0], y + by[1]];
        let clip = PaintClip {
            low: corner.map(whole),
            high: [corner[0] + wide, corner[1] + high].map(whole),
            radius: narrow(clip.radius),
            fade: narrow(clip.fade),
        };
        let known = self.clips.iter().position(|other| *other == clip);
        let at = known.unwrap_or_else(|| {
            self.clips.push(clip);
            self.clips.len() - 1
        });
        (at < PaintList::CLIPS).then(|| i32::try_from(at + 1).unwrap_or(i32::MAX))
    }

    /// Append an item's rows where it was placed.
    fn lay(&mut self, item: &Item, art: &Art) {
        let [x, y, wide, high] = item.rect;
        let size = [wide, high].map(narrow);
        match &item.draw {
            Draw::Plate(plate, shadow) => {
                if size.iter().any(|side| *side <= 0.0) {
                    return;
                }
                if let Some(shadow) = shadow {
                    let under = Plate {
                        radius: plate.radius,
                        fill: shadow.tint,
                        blur: shadow.blur,
                        ..Plate::default()
                    };
                    let below = [x, y + f64::from(shadow.drop)];
                    self.rows.push(under.row(PAGE, below, size));
                }
                self.rows.push(plate.row(PAGE, [x, y], size));
            }
            Draw::Marks(text) => {
                let mut lay = |marks: &[Mark], drop: f64, tint: [f32; 4]| {
                    self.rows.extend(marks.iter().map(|mark| {
                        let at = [x + mark.offset[0], y + mark.offset[1] + drop];
                        let mut row = SpriteRow::new(mark.frame, at);
                        row.sheet = PAGE;
                        row.scale = [mark.stretch; 2];
                        row.tint = tint;
                        row
                    }));
                };
                if let Some((marks, tint, drop)) = &text.shade {
                    lay(marks, *drop, *tint);
                }
                lay(&text.glyphs, 0.0, text.tint);
            }
            Draw::Picture {
                asset,
                tint,
                turned,
            } => {
                if let Some(mut row) = art.row(*asset, item.rect, *turned) {
                    row.tint = *tint;
                    self.rows.push(row);
                }
            }
            Draw::Frame { asset, tint, edge } => {
                if let Some(mut row) = art.frame(*asset, item.rect, *edge) {
                    row.tint = *tint;
                    self.rows.push(row);
                }
            }
            Draw::Button { .. } => {}
        }
    }

    pub(super) fn finish(self, extent: [u32; 2], glyphs: Arc<thrum_ui::GlyphSheet>) -> PaintList {
        PaintList {
            extent,
            stamp: None,
            rows: self.rows.into(),
            clips: self.clips.into(),
            glyphs: Some(glyphs),
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a side in output pixels fits f32"
)]
const fn narrow(pixels: f64) -> f32 {
    pixels as f32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a clip's corner is within a few pictures of the origin"
)]
fn whole(pixels: f64) -> i32 {
    pixels.round().clamp(-1e6, 1e6) as i32
}
