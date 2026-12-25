//! Which bodies of water a view can see, so that the rest cost it nothing.

use glam::{Mat4, Vec3, Vec4};
use thrum_water_model::{BodyKind, Map};

/// How far waves, foam and a river's bed may stand off the level of a sheet, in metres.
const STANDS_OFF: f64 = 2.0;
/// How far below its surface an eye is still in the water, in metres.
const DEEPEST: f64 = 100.0;

/// The box a sheet of water keeps to.
pub(super) type Extent = [Vec3; 2];

/// The six planes that a view looks between.
pub(super) struct Frustum([Vec4; 6]);

impl Frustum {
    pub(super) fn of(view_proj: [[f32; 4]; 4]) -> Self {
        let matrix = Mat4::from_cols_array_2d(&view_proj);
        let [x, y, z, w] = std::array::from_fn(|row| matrix.row(row));
        Self([w + x, w - x, w + y, w - y, z, w - z])
    }

    /// Whether any part of the box may be between them.
    pub(super) fn meets(&self, [low, high]: Extent) -> bool {
        !self.0.iter().any(|plane| {
            let axis = plane.truncate();
            let furthest = (low * axis).max(high * axis).element_sum();
            let guard = 16.0
                * f32::EPSILON
                * (low.abs().max(high.abs()).dot(axis.abs()) + plane.w.abs() + 1.0);
            furthest + plane.w < -guard
        })
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounds use the renderer's f32 world coordinates"
)]
pub(super) fn extent([low, high]: [[f64; 2]; 2], bottom: f64, top: f64) -> Extent {
    [
        Vec3::new(low[0] as f32, bottom as f32, low[1] as f32),
        Vec3::new(high[0] as f32, top as f32, high[1] as f32),
    ]
}

/// The lowest and the highest level that a body's sheet has anywhere, without its stage. `None` for a
/// sea, which goes on to the horizon, and for puddles, whose levels are their own.
fn levels(map: &Map, id: usize) -> Option<[f64; 2]> {
    let body = map.body(id)?;
    let across = |levels: &mut dyn Iterator<Item = f64>| {
        levels.fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], level| {
            [low.min(level), high.max(level)]
        })
    };
    match &body.kind {
        BodyKind::Basin { .. } => Some([body.level; 2]),
        BodyKind::Chart(chart) => Some(map.river_of(id).map_or_else(
            || across(&mut chart.levels.iter().copied()),
            |(river, reach)| {
                let samples = &map.river(river).expect("registered river").charts[reach].samples;
                across(&mut samples.iter().flat_map(|sample| &sample.levels).copied())
            },
        )),
        BodyKind::Sea | BodyKind::Hollows(_) => None,
    }
}

/// The sheets of a map that the view being recorded can see.
#[derive(Default)]
pub(super) struct Sheets {
    revision: Option<u64>,
    levels: Vec<Option<[f64; 2]>>,
    seen: Vec<bool>,
}

impl Sheets {
    /// Take a view of the map.
    pub(super) fn record(&mut self, map: &Map, view_proj: [[f32; 4]; 4]) {
        if self.revision.replace(map.spatial_revision()) != Some(map.spatial_revision()) {
            self.levels.clear();
            let ids = (0..).take_while(|&id| map.body(id).is_some());
            self.levels.extend(ids.map(|id| levels(map, id)));
        }
        let frustum = Frustum::of(view_proj);
        self.seen.clear();
        self.seen
            .extend(self.levels.iter().enumerate().map(|(id, levels)| {
                let sheet = levels.zip(map.surface_bounds(id)).zip(map.body(id));
                let Some((([low, high], bounds), body)) = sheet else {
                    return true;
                };
                let stage = body.stage.value;
                frustum.meets(extent(
                    bounds,
                    low + stage - DEEPEST,
                    high + stage + STANDS_OFF,
                ))
            }));
    }

    /// Whether the view can see water that reaches into a square of the ground.
    pub(super) fn reach(&self, map: &Map, [x, z]: [f32; 2], side: f32) -> bool {
        self.levels
            .iter()
            .zip(&self.seen)
            .enumerate()
            .any(|(id, (levels, seen))| {
                // The bounds of a sea are those of the ground under it, and the sea goes on beyond them.
                let bounds = levels.and_then(|_| map.surface_bounds(id));
                let near = bounds.is_none_or(|bounds| {
                    let [low, high] = extent(bounds, 0.0, 0.0);
                    low.x <= x + side && low.z <= z + side && high.x >= x && high.z >= z
                });
                near && *seen
            })
    }
}

#[cfg(test)]
mod tests;
