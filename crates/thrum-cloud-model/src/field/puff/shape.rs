//! What a heaped cell is made of, apart from how far it has grown.
use super::HeapedPuff;
use crate::{Cell, Field, Parameters};
use std::f64::consts::TAU;

/// One sphere of a cell at its full strength, before the cell's rise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeapedSphere {
    /// Air-frame centre in metres. Its height is above the condensation base.
    pub centre: [f64; 3],
    /// Radius in metres.
    pub radius: f64,
}

/// The spheres of a heaped cell. Only the cell and the field decide them, so they hold from the
/// cell's birth to its end. The weather changes how strong the cell is and how far it has risen,
/// which [`Self::puffs`] adds. Working the spheres out is most of the cost of drawing a cell, so a
/// reader that draws the same cells again keeps this by [`HeapedCell::identity`].
#[derive(Clone, Debug, PartialEq)]
pub struct HeapedShape {
    /// A reader may drop the spheres that it can never show.
    pub spheres: Vec<HeapedSphere>,
    /// Horizontal reach from the cell's centre, in metres.
    pub(super) reach: f64,
    /// Highest point above the condensation base at full strength, in metres.
    pub(super) top: f64,
}

/// A heaped cell at a moment of the weather.
#[derive(Clone, Copy, Debug)]
pub struct HeapedCell {
    pub(super) cell: Cell,
    pub(super) age: f64,
    pub(super) strength: f64,
    /// Condensation height in metres.
    pub(super) base: f64,
}

impl HeapedCell {
    /// Lattice site and generation. A field never gives one identity to two shapes.
    pub fn identity(&self) -> [i64; 3] {
        self.cell.identity
    }

    /// How far a growing or thinning cell stands below its full height, in metres.
    pub(super) fn lift(&self, shape: &HeapedShape) -> f64 {
        (self.strength - 1.0) * shape.top
    }
}

impl HeapedShape {
    /// The spheres as the weather has them now.
    pub fn puffs(&self, cell: &HeapedCell) -> impl Iterator<Item = HeapedPuff> + '_ {
        let (strength, age, rise) = (cell.strength, cell.age, cell.base + cell.lift(self));
        self.spheres.iter().map(move |sphere| {
            let [x, y, z] = sphere.centre;
            HeapedPuff {
                centre: [x, y + rise, z],
                radius: sphere.radius,
                strength,
                age,
            }
        })
    }
}

impl Field {
    /// Visit the evolved cells of one air-frame lattice site, without their spheres.
    pub fn visit_heaped_cells(
        &self,
        site: [i64; 2],
        time: f64,
        parameters: Parameters,
        share: f64,
        mut visit: impl FnMut(HeapedCell),
    ) {
        let kind = self.kind(parameters.kind);
        let share = (1.0 - kind.deck) * share;
        if parameters.coverage <= 0.0 || share <= 0.0 {
            return;
        }
        self.visit_heaped_generations(
            site,
            time,
            parameters.coverage,
            share,
            |cell, age, strength| {
                visit(HeapedCell {
                    cell,
                    age,
                    strength,
                    base: kind.base,
                });
            },
        );
    }

    /// Work out the spheres of a cell.
    pub fn heaped_shape(&self, cell: &HeapedCell) -> HeapedShape {
        // The heaped type supplies mature geometry. Type changes move the
        // same spheres vertically by changing the cell share.
        let depth = self.types[self.types.len() - 1].depth;
        self.shape(cell.cell, depth, self.profile.puff_fade)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded nonnegative hash counts"
    )]
    pub(super) fn shape(&self, cell: Cell, depth: [f64; 2], fade: f64) -> HeapedShape {
        let [i, j, g] = cell.identity;
        let hash = |thermal: u32, level: u32, stream: u32| {
            self.random(i, j, g, 100 + thermal * 2048 + level * 16 + stream)
        };
        let count = 2 * (5 + (4.0 * hash(0, 0, 1)) as u32);
        let width = cell.radius.min(self.profile.pitch * 0.60);
        let depth = depth[0] + (depth[1] - depth[0]) * cell.depth;
        let mut puffs = Vec::new();
        for thermal in 0..count {
            let h = |level, stream| hash(thermal + 1, level, stream);
            let rho = 0.56 * width * h(0, 2).sqrt();
            let (s, c) = (TAU * h(0, 3)).sin_cos();
            let reach =
                depth * (1.0 - (rho / width).powi(2)).powf(0.8) * (0.4 + 0.6 * h(0, 4).powf(1.5));
            let size = width * (0.26 + 0.2 * h(0, 5));
            // Small, shallow thermals still have room for several levels.
            let mut radius = size.max(0.4 * fade).min(2.0 * fade).min(0.55 * reach);
            // Keep rounded shoulders where neighbouring thermals meet the base.
            let root_height = (0.35 + 0.30 * h(0, 14)) * radius;
            let mut centre = [rho * c, root_height, rho * s];
            for level in 0..=4 {
                puffs.push(HeapedSphere { centre, radius });
                for child in 0..4 + (3.0 * h(level, 6)) as u32 {
                    let sample = level * 8 + child + 8;
                    let (ps, pc) = (25.0 + 80.0 * h(sample, 7)).to_radians().sin_cos();
                    let (ts, tc) = (TAU * h(sample, 8)).sin_cos();
                    let distance = 0.85 * radius;
                    puffs.push(HeapedSphere {
                        centre: [
                            centre[0] + distance * ps * tc,
                            centre[1] + distance * pc,
                            centre[2] + distance * ps * ts,
                        ],
                        radius: radius * (0.36 + 0.24 * h(sample, 9)),
                    });
                }
                if centre[1] + radius >= reach {
                    break;
                }
                let (s, c) = (TAU * h(level, 10)).sin_cos();
                let lean = 0.7 * radius * h(level, 11);
                centre[0] += lean * c;
                centre[1] += radius * (0.7 + 0.3 * h(level, 12));
                centre[2] += lean * s;
                radius *= 0.76 + 0.16 * h(level, 13);
            }
        }
        // Fit the whole cluster around its condensation base so the stacks
        // and their shoulders keep the same proportions.
        let reach = puffs
            .iter()
            .map(|p| p.centre[0].hypot(p.centre[2]) + p.radius)
            .fold(0.0, f64::max);
        let top = puffs
            .iter()
            .map(|p| p.centre[1] + p.radius)
            .fold(0.0, f64::max);
        let scale = 1.0_f64.min(cell.radius / reach).min(depth / top);
        for puff in &mut puffs {
            puff.radius *= scale;
            puff.centre[0] = cell.centre[0] + puff.centre[0] * scale;
            puff.centre[1] *= scale;
            puff.centre[2] = cell.centre[1] + puff.centre[2] * scale;
        }
        HeapedShape {
            spheres: puffs,
            reach: reach * scale,
            top: top * scale,
        }
    }
}
