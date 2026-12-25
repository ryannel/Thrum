//! The game's pictures as the interface draws them: which frame of which sheet each is, and how
//! large it was made.

use std::{collections::HashMap, sync::Arc};

use thrum_render::sprite::{SpriteSheetPublication, SpriteSheetSource};
use thrum_ui::{PaintList, SpriteRow};

use crate::{SpriteAsset, game::assets::Assets};

/// Sheets the interface can have beside its page of letters.
pub(super) const SHEETS: usize = 7;
/// The slot of the page of letters and plates. The game's sheets follow it.
pub(super) const PAGE: u32 = 0;

#[derive(Clone, Copy, Debug)]
struct Frame {
    sheet: u32,
    /// Its place on the sheet.
    at: u32,
    /// Texels of the picture as it was drawn, and of what is left of it without clear margins.
    source: [f32; 2],
    size: [f32; 2],
    pivot: [f32; 2],
    density: f32,
}

/// The pictures of the sheets that have arrived.
#[derive(Default)]
pub(super) struct Art {
    offered: Option<Arc<SpriteSheetPublication>>,
    frames: HashMap<u128, Frame>,
}

impl Art {
    /// Read the frames of new sheets. Whether there were any.
    pub(super) fn renew(
        &mut self,
        lease: Option<&dyn SpriteSheetSource>,
        catalog: &Assets,
    ) -> bool {
        let offered = lease.and_then(SpriteSheetSource::sheet_publication);
        let same = match (&offered, &self.offered) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if same {
            return false;
        }
        self.frames.clear();
        let mut named = HashMap::new();
        for page in offered.iter().flat_map(|offered| &offered.sheets) {
            let mut sheets = catalog.sheets.iter().take(SHEETS);
            let Some(sheet) = sheets.position(|name| *name == page.name) else {
                continue;
            };
            for (at, (name, frame)) in page.product.frames().enumerate() {
                let frame = Frame {
                    sheet: PAGE + 1 + number(sheet),
                    at: number(at),
                    source: texels(frame.source_size),
                    size: texels(frame.size),
                    pivot: frame.pivot,
                    density: page.product.density(),
                };
                named.insert((sheet, name.to_owned()), frame);
            }
        }
        for (id, frame) in &catalog.frames {
            if let Some(found) = named.get(&(frame.sheet, frame.cooked_name.clone())) {
                self.frames.insert(*id, *found);
            }
        }
        self.offered = offered;
        true
    }

    /// Whether any sheets have arrived.
    pub(super) const fn here(&self) -> bool {
        self.offered.is_some()
    }

    /// Width and height of a picture as it was drawn, in texels, once its sheet is here.
    pub(super) fn size(&self, picture: SpriteAsset) -> Option<[f32; 2]> {
        let id = picture.id;
        self.frames.get(&id).map(|frame| frame.source)
    }

    /// The row that draws a picture over a box of output pixels, turned about its middle.
    pub(super) fn row(
        &self,
        picture: SpriteAsset,
        [x, y, wide, high]: [f64; 4],
        turned: f32,
    ) -> Option<SpriteRow> {
        let id = picture.id;
        let frame = self.frames.get(&id)?;
        let scale = [
            narrow(wide) / frame.source[0],
            narrow(high) / frame.source[1],
        ];
        // The picture is placed by its pivot, which goes round the middle with it.
        let [across, up] = [
            f64::from(frame.pivot[0] * scale[0]) - wide / 2.0,
            high / 2.0 - f64::from(frame.pivot[1] * scale[1]),
        ];
        let (sin, cos) = f64::from(turned).sin_cos();
        let at = [
            x + wide / 2.0 + across.mul_add(cos, -(up * sin)),
            y + high / 2.0 - across.mul_add(sin, up * cos),
        ];
        let mut row = SpriteRow::new(frame.at, at);
        row.sheet = frame.sheet;
        row.rotation = turned;
        row.scale = scale.map(|times| times * frame.density);
        Some(row)
    }

    /// The row that draws a picture as a frame round a box: `edge` texels from each side are drawn
    /// `wide` pixels wide.
    pub(super) fn frame(
        &self,
        picture: SpriteAsset,
        [x, y, wide, high]: [f64; 4],
        [edge, drawn]: [f32; 2],
    ) -> Option<SpriteRow> {
        let id = picture.id;
        let frame = self.frames.get(&id)?;
        let mut row = SpriteRow::new(frame.at, [x, y]);
        row.sheet = frame.sheet;
        row.scale = [wide, high].map(|side| narrow(side) * frame.density);
        row.scale = std::array::from_fn(|axis| row.scale[axis] / frame.size[axis]);
        // Edges that meet have nothing between them to stretch.
        let most = frame.size[0].min(frame.size[1]) / 2.0 - 0.5;
        let edge = edge.clamp(0.0, most.max(0.0));
        PaintList::keep_edges(&mut row, [edge; 4], drawn / edge.max(0.5));
        Some(row)
    }
}

fn number(at: usize) -> u32 {
    u32::try_from(at).expect("a sheet has few frames")
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a sheet's frames are far smaller than f32's whole numbers"
)]
fn texels(size: [u32; 2]) -> [f32; 2] {
    size.map(|side| side.max(1) as f32)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a side in output pixels fits f32"
)]
const fn narrow(pixels: f64) -> f32 {
    pixels as f32
}

#[cfg(all(test, feature = "dev"))]
mod tests {
    use super::{Art, Frame, PAGE, SpriteAsset};

    impl Art {
        /// Pictures of these sizes, as if their sheet had arrived.
        pub(in super::super) fn of(pictures: &[(SpriteAsset, [f32; 2])]) -> Self {
            let frames = pictures.iter().zip(0..).map(|((picture, source), at)| {
                let frame = Frame {
                    sheet: PAGE + 1,
                    at,
                    source: *source,
                    size: *source,
                    pivot: [0.0; 2],
                    density: 1.0,
                };
                let id = picture.id;
                (id, frame)
            });
            Self {
                offered: None,
                frames: frames.collect(),
            }
        }
    }
}
