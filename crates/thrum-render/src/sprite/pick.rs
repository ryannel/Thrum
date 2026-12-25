//! A pick in a 2D picture, and in the interface over any picture.

use super::{
    graph::{PreparedSprites, SpriteTarget},
    interface::PreparedInterface,
    pass::pick::{Placing, Reaching},
};
use crate::{
    pick::{Thing, probe::Probes},
    render_config::SCENE_FORMAT,
};

impl PreparedSprites {
    fn placing(target: &SpriteTarget) -> Placing {
        Placing {
            centre: target.camera_centre,
            pixels_per_unit: f64::from(target.clip_scale[1]) * f64::from(target.extent[1]) / 2.0,
            extent: target.extent,
            alpha: target.alpha,
        }
    }

    /// Draw each row that may be on the pixel alone, the front one first. Whether there were too
    /// many of them.
    pub(crate) fn pick(&self, target: &SpriteTarget, probes: &mut Probes<'_>) -> bool {
        let at = Self::placing(target);
        let (rows, cut) = self.sprites.reaching(&self.world, &at, probes.pixel);
        for Reaching {
            place,
            thing,
            bounds,
        } in rows
        {
            probes.paint(SCENE_FORMAT, thing, Some(bounds), false, |pass| {
                self.sprites
                    .draw_place(pass, &self.sprites.pipeline, &target.sprites, place);
            });
        }
        cut
    }

    /// The box one sprite fills on the last picture drawn into this target, in pixels.
    pub(crate) fn thing_box(&self, target: &SpriteTarget, thing: &Thing) -> Option<[f32; 4]> {
        let at = Self::placing(target);
        match thing {
            Thing::Sprite(slot) => self.sprites.sprite_box(*slot, &at),
            _ => None,
        }
    }
}

impl PreparedInterface {
    /// Draw each painted row that may be on the pixel alone, the front one first, or each of the
    /// `first` rows.
    pub(crate) fn pick(&self, probes: &mut Probes<'_>, first: Option<u32>) -> bool {
        let (Some(rows), Some((extent, float))) = (self.paint_list.as_deref(), self.drawn) else {
            return false;
        };
        let first = first.map_or(rows.len(), |first| rows.len().min(first as usize));
        let rows = &rows[..first];
        let at = Self::placing(extent);
        let (rows, cut) = self
            .sprites
            .reaching_paint(&self.scene, rows, &at, probes.pixel);
        let (pipeline, bindings, format) = match &self.float {
            Some(stage) if float => (&stage.pipeline, &stage.bindings, SCENE_FORMAT),
            _ => (
                &self.sprites.pipeline,
                &self.bindings,
                super::interface::SDR_VIEW,
            ),
        };
        for row in rows {
            probes.paint(format, row.thing, Some(row.bounds), true, |pass| {
                self.sprites.draw_place(pass, pipeline, bindings, row.place);
            });
        }
        cut
    }

    /// Its rows are placed in pixels from the top left.
    fn placing(extent: [u32; 2]) -> Placing {
        Placing {
            centre: [f64::from(extent[0]) / 2.0, -f64::from(extent[1]) / 2.0],
            pixels_per_unit: 1.0,
            extent,
            alpha: 1.0,
        }
    }

    /// The box that a row of the last paint list fills, in pixels.
    pub(crate) fn row_box(&self, row: u32) -> Option<[f32; 4]> {
        let (rows, (extent, _)) = (self.paint_list.as_deref()?, self.drawn?);
        let at = Self::placing(extent);
        self.sprites.paint_box(&self.scene, rows, row, &at)
    }

    /// The size of the picture it last painted over.
    pub(crate) fn drawn_extent(&self) -> Option<[u32; 2]> {
        self.drawn.map(|(extent, _)| extent)
    }
}
