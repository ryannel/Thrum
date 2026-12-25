//! Which sprite rows can be on a pixel, and one of them drawn alone.

use std::collections::HashMap;

use super::{GpuRow, SpriteBindings, SpritePass};
use crate::{
    pick::{MOST_LAYERS, Thing},
    sprite::{SHEET_GUTTER, SpriteRow, SpriteScene, world},
};

/// The camera that placed the rows, in world units and output pixels.
#[derive(Clone, Copy, Debug)]
pub(in crate::sprite) struct Placing {
    pub(in crate::sprite) centre: [f64; 2],
    pub(in crate::sprite) pixels_per_unit: f64,
    pub(in crate::sprite) extent: [u32; 2],
    pub(in crate::sprite) alpha: f32,
}

/// A row that may be on the pixel.
#[derive(Clone, Debug)]
pub(crate) struct Reaching {
    /// Its place in the draw.
    pub(crate) place: u32,
    pub(crate) thing: Thing,
    /// The box its quad fills on the picture, in pixels.
    pub(crate) bounds: [f32; 4],
}

/// A quad on the picture, as the vertex shader places it.
struct Quad {
    pivot: [f64; 2],
    /// Pixels to a texel, signed as the row is flipped.
    scale: [f64; 2],
    turn: [f64; 2],
    /// Its first texel from the pivot, and how many there are.
    first: [f64; 2],
    size: [f64; 2],
}

impl Quad {
    fn of(row: &GpuRow, size: [u32; 2], at: &Placing) -> Self {
        let alpha = f64::from(at.alpha);
        let mix = |before: f32, after: f32| {
            f64::from(before) + (f64::from(after) - f64::from(before)) * alpha
        };
        let half = at.extent.map(|side| f64::from(side) / 2.0);
        let world = |axis: usize| {
            let end = |place: [f32; 4]| {
                f64::from(place[axis]) - at.centre[axis] + f64::from(place[axis + 2])
            };
            let (before, after) = (end(row.previous), end(row.current));
            before + (after - before) * alpha + f64::from(row.picture_offset[axis])
        };
        let scale = |axis: usize| {
            mix(row.scales[axis], row.scales[axis + 2])
                * f64::from(row.picture_scale[axis])
                * at.pixels_per_unit
        };
        let angle = f64::from(row.rotation) + f64::from(row.rotation_delta) * alpha;
        let (sin, cos) = angle.sin_cos();
        Self {
            pivot: [
                half[0] + world(0) * at.pixels_per_unit,
                half[1] - world(1) * at.pixels_per_unit,
            ],
            scale: [scale(0), scale(1)],
            turn: [sin, cos],
            first: row.trim_from_pivot.map(f64::from),
            size: size.map(f64::from),
        }
    }

    /// Where a texel is on the picture. Texels and pixels both count downwards.
    fn pixel(&self, texel: [f64; 2]) -> [f64; 2] {
        let [sin, cos] = self.turn;
        let x = (texel[0] + self.first[0]) * self.scale[0];
        let y = (texel[1] + self.first[1]) * self.scale[1];
        [
            self.pivot[0] + x * cos + y * sin,
            self.pivot[1] - x * sin + y * cos,
        ]
    }

    /// Whether the quad, with all the margin its shader may give it, holds a pixel.
    fn holds(&self, pixel: [f64; 2]) -> bool {
        let [sin, cos] = self.turn;
        let [x, y] = [pixel[0] - self.pivot[0], pixel[1] - self.pivot[1]];
        let along = [x * cos - y * sin, x * sin + y * cos];
        (0..2).all(|axis| {
            let scale = self.scale[axis];
            if scale == 0.0 || !scale.is_finite() {
                return false;
            }
            let texel = along[axis] / scale - self.first[axis];
            // A plate is one texel, whatever its size, and nothing is drawn round it.
            let round = 2.0 / scale.abs();
            let margin = if self.size.iter().all(|side| (side - 1.0).abs() < 1e-6) {
                round
            } else {
                f64::from(SHEET_GUTTER).max(round)
            };
            (-margin..=self.size[axis] + margin).contains(&texel)
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "a box on a picture fits f32"
    )]
    fn bounds(&self) -> [f32; 4] {
        let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]
            .map(|[x, y]| self.pixel([x * self.size[0], y * self.size[1]]));
        let over = |axis: usize, pick: fn(f64, f64) -> f64| {
            corners
                .iter()
                .map(|corner| corner[axis])
                .reduce(pick)
                .unwrap_or_default() as f32
        };
        [
            over(0, f64::min),
            over(1, f64::min),
            over(0, f64::max),
            over(1, f64::max),
        ]
    }
}

impl SpritePass {
    /// The size of every frame a row can name, by its place in the frame table.
    fn frame_sizes(&self) -> HashMap<u32, [u32; 2]> {
        let embedded = (0..).zip(&self.embedded_frames);
        let mut sizes: HashMap<_, _> = embedded.map(|(at, frame)| (at, frame.size)).collect();
        sizes.extend(self.cooked.sizes());
        if let Some(glyphs) = &self.glyphs {
            sizes.extend(glyphs.sizes());
        }
        sizes
    }

    /// The rows of a scene that may be on a pixel, the front one first, and whether there are more
    /// of them than a pick looks at.
    pub(in crate::sprite) fn reaching(
        &self,
        world: &world::SpriteWorld,
        at: &Placing,
        pixel: [u32; 2],
    ) -> (Vec<Reaching>, bool) {
        let thing = |row: u32| {
            let index = row as usize;
            if index < self.world_capacity {
                debug_assert!(world.live_row(row).is_some());
                return Thing::Sprite(row);
            }
            let listed = self.frame_keys[index - self.world_capacity].key.identity();
            Thing::Listed(u32::try_from(listed).unwrap_or(u32::MAX))
        };
        self.over(at, pixel, &self.current_order, thing)
    }

    /// The rows of a paint list that may be on a pixel, as [`Self::reaching`] gives a scene's.
    pub(in crate::sprite) fn reaching_paint(
        &self,
        scene: &SpriteScene,
        rows: &[SpriteRow],
        at: &Placing,
        pixel: [u32; 2],
    ) -> (Vec<Reaching>, bool) {
        // A row that could not be drawn has no place in the buffer.
        let drawn = (0..)
            .zip(rows)
            .take(self.row_capacity)
            .filter(|(_, row)| self.paint_input(scene, **row).is_some());
        let listed: Vec<u32> = drawn.map(|(index, _)| index).collect();
        let order: Vec<u32> = (0..).take(listed.len()).collect();
        self.over(at, pixel, &order, |row| {
            Thing::Interface(listed[row as usize])
        })
    }

    fn over(
        &self,
        at: &Placing,
        pixel: [u32; 2],
        order: &[u32],
        thing: impl Fn(u32) -> Thing,
    ) -> (Vec<Reaching>, bool) {
        let sizes = self.frame_sizes();
        let middle = pixel.map(|side| f64::from(side) + 0.5);
        let mut found = Vec::new();
        for (place, &row) in order.iter().enumerate().rev() {
            let gpu = &self.cpu_rows[row as usize];
            let Some(&size) = sizes.get(&gpu.frame) else {
                continue;
            };
            let quad = Quad::of(gpu, size, at);
            if !quad.holds(middle) {
                continue;
            }
            if found.len() == MOST_LAYERS {
                return (found, true);
            }
            found.push(Reaching {
                place: u32::try_from(place).unwrap_or(u32::MAX),
                thing: thing(row),
                bounds: quad.bounds(),
            });
        }
        (found, false)
    }

    /// The box a kept row fills on the picture, if it was drawn.
    pub(in crate::sprite) fn sprite_box(&self, slot: u32, at: &Placing) -> Option<[f32; 4]> {
        if !self.visible_world.contains(&slot) {
            return None;
        }
        let row = self.cpu_rows.get(slot as usize)?;
        let size = *self.frame_sizes().get(&row.frame)?;
        Some(Quad::of(row, size, at).bounds())
    }

    /// The box a row of a paint list fills on the picture, if it was drawn.
    pub(in crate::sprite) fn paint_box(
        &self,
        scene: &SpriteScene,
        rows: &[SpriteRow],
        row: u32,
        at: &Placing,
    ) -> Option<[f32; 4]> {
        let listed = rows.get(..=row as usize)?;
        let drawn = |row: &&SpriteRow| self.paint_input(scene, **row).is_some();
        drawn(&listed.last()?).then_some(())?;
        let gpu = self.cpu_rows.get(listed.iter().filter(drawn).count() - 1)?;
        let size = *self.frame_sizes().get(&gpu.frame)?;
        Some(Quad::of(gpu, size, at).bounds())
    }

    /// Draw one row alone.
    pub(in crate::sprite) fn draw_place(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &crate::runtime::RenderPipeline,
        bindings: &SpriteBindings,
        place: u32,
    ) {
        if let Some(group) = self.hooks.as_ref().and_then(|hooks| hooks.value_group()) {
            pass.set_bind_group(1, group, &[]);
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bindings.group, &[]);
        pass.draw(0..4, place..place + 1);
    }
}

#[cfg(test)]
mod tests {
    use bytemuck::Zeroable;

    use super::*;

    fn row(at: [f32; 2], scale: [f32; 2], turn: f32) -> GpuRow {
        GpuRow {
            current: [at[0], at[1], 0.0, 0.0],
            previous: [at[0], at[1], 0.0, 0.0],
            scales: [scale[0], scale[1], scale[0], scale[1]],
            rotation: turn,
            trim_from_pivot: [-8.0, -4.0],
            picture_scale: [1.0; 2],
            ..GpuRow::zeroed()
        }
    }

    const CAMERA: Placing = Placing {
        centre: [10.0, 5.0],
        pixels_per_unit: 16.0,
        extent: [320, 160],
        alpha: 1.0,
    };

    #[test]
    fn a_quad_holds_the_pixels_its_picture_is_on() {
        // Sixteen texels by eight about its pivot, a unit to sixteen texels, at the middle.
        let quad = Quad::of(&row([10.0, 5.0], [1.0 / 16.0; 2], 0.0), [16, 8], &CAMERA);
        assert_eq!(quad.bounds(), [152.0, 76.0, 168.0, 84.0]);
        assert!(quad.holds([160.0, 80.0]) && quad.holds([153.0, 77.0]));
        assert!(!quad.holds([140.0, 80.0]) && !quad.holds([160.0, 95.0]));
        // Up in the world is up on the picture, and a quarter turn stands it on its end.
        let up = row([10.0, 6.0], [1.0 / 16.0; 2], std::f32::consts::FRAC_PI_2);
        let up = Quad::of(&up, [16, 8], &CAMERA);
        let [left, top, right, bottom] = up.bounds().map(f32::round);
        assert_eq!([left, top, right, bottom], [156.0, 56.0, 164.0, 72.0]);
        assert!(up.holds([160.0, 57.0]) && !up.holds([140.0, 64.0]));
        // A flipped sprite covers the other side of a pivot that is not in its middle.
        let mut flipped = row([10.0, 5.0], [-1.0 / 16.0, 1.0 / 16.0], 0.0);
        flipped.trim_from_pivot = [0.0, 0.0];
        let flipped = Quad::of(&flipped, [16, 8], &CAMERA);
        assert_eq!(flipped.bounds(), [144.0, 80.0, 160.0, 88.0]);
        assert!(flipped.holds([146.0, 84.0]) && !flipped.holds([174.0, 84.0]));
    }

    #[test]
    fn a_moving_row_is_where_the_picture_drew_it_between_two_ticks() {
        let mut moving = row([12.0, 5.0], [1.0 / 16.0; 2], 0.0);
        moving.previous = [10.0, 5.0, 0.0, 0.0];
        let half = Placing {
            alpha: 0.5,
            ..CAMERA
        };
        let quad = Quad::of(&moving, [16, 8], &half);
        assert_eq!(quad.bounds(), [168.0, 76.0, 184.0, 84.0]);
    }
}
