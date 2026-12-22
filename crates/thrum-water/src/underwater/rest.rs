//! Rest-lattice bounds shared by admission and the surface mesh.

use crate::prepare::RingHole;

#[derive(Clone, Copy)]
struct Grid {
    origin: [f64; 2],
    first: [i32; 2],
    last: [i32; 2],
    spacing: f64,
    hole: RingHole,
    radius: i32,
    camera_relative: bool,
    vertices: Vertices,
}

#[derive(Clone, Copy)]
pub(crate) enum Vertices {
    Indexed {
        first: u32,
        surf_diagonal: bool,
        lens_reach: f32,
    },
    Hollows {
        first: u32,
    },
}

#[derive(Default)]
pub(crate) struct RestMesh(Vec<Grid>);

impl RestMesh {
    pub(crate) fn cell_capacity(&self) -> u64 {
        self.0
            .iter()
            .map(|grid| {
                let [width, height] = std::array::from_fn(|i| {
                    u64::try_from(grid.last[i] - grid.first[i]).expect("ordered water grid")
                });
                let hole = 2 * u64::try_from(grid.hole.radius).expect("nonnegative ring hole");
                width * height - hole * hole
            })
            .sum()
    }

    pub(crate) fn grid(
        &mut self,
        first: [i32; 2],
        last: [i32; 2],
        spacing: f32,
        hole: RingHole,
        camera_relative: bool,
        vertices: Vertices,
    ) {
        if (0..2).any(|axis| first[axis] >= last[axis]) {
            return;
        }
        self.0.push(Grid {
            origin: [0.0; 2],
            first,
            last,
            spacing: f64::from(spacing),
            hole,
            radius: i32::MAX,
            camera_relative,
            vertices,
        });
    }

    pub(crate) fn hollows(&mut self, origin: [f64; 2], spacing: f64, size: [usize; 2], first: u32) {
        self.0.push(Grid {
            origin,
            first: [0; 2],
            last: size.map(|size| i32::try_from(size).expect("bounded hollows")),
            spacing,
            hole: RingHole::default(),
            radius: i32::MAX,
            camera_relative: false,
            vertices: Vertices::Hollows { first },
        });
    }

    /// The small and full mesh use the same vertex allocation. Clip cell
    /// ownership at the active seam, retaining the original row stride.
    pub(crate) fn set_surf_density(&mut self, reduced: bool) {
        use crate::prepare::{REDUCED_SURF_HALF_WIDTH, SURF_HALF_METRE_RING_HALF_WIDTH};
        let edge = if reduced {
            REDUCED_SURF_HALF_WIDTH
        } else {
            SURF_HALF_METRE_RING_HALF_WIDTH
        };
        for grid in &mut self.0 {
            if grid.camera_relative
                && matches!(
                    grid.vertices,
                    Vertices::Indexed {
                        surf_diagonal: true,
                        ..
                    }
                )
            {
                match grid.spacing {
                    0.5 => grid.radius = edge,
                    1.0 => grid.hole.radius = edge / 2,
                    _ => {}
                }
            }
        }
    }

    pub(super) fn bounds(
        &self,
        [low, high]: [[f64; 2]; 2],
        anchor: [f64; 2],
    ) -> Option<[[f64; 2]; 2]> {
        let mut bounds: Option<[[f64; 2]; 2]> = None;
        for grid in &self.0 {
            let Some(cells) = grid.cell_bounds([low, high], anchor) else {
                continue;
            };
            let origin = grid.world_origin(anchor);
            for [first, last] in grid.sections(cells) {
                let lo =
                    std::array::from_fn(|axis| first[axis].mul_add(grid.spacing, origin[axis]));
                let hi = std::array::from_fn(|axis| last[axis].mul_add(grid.spacing, origin[axis]));
                bounds = Some(bounds.map_or([lo, hi], |[prior_lo, prior_hi]| {
                    [
                        std::array::from_fn(|axis| prior_lo[axis].min(lo[axis])),
                        std::array::from_fn(|axis| prior_hi[axis].max(hi[axis])),
                    ]
                }));
            }
        }
        bounds
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "grid sections contain integral i32 cell coordinates"
    )]
    pub(crate) fn cells<'a>(
        &'a self,
        footprint: [[f64; 2]; 2],
        anchor: [f64; 2],
        hollows: Option<&'a crate::prepare::hollow_tiles::HollowTiles>,
    ) -> impl Iterator<Item = [u32; 4]> + 'a {
        self.0.iter().flat_map(move |grid| {
            grid.cell_bounds(footprint, anchor)
                .into_iter()
                .flat_map(|bounds| grid.sections(bounds))
                .flat_map(move |[lo, hi]| {
                    let [x0, z0] = lo.map(|v| v as i32);
                    let [x1, z1] = hi.map(|v| v as i32);
                    (z0..z1)
                        .flat_map(move |z| (x0..x1).map(move |x| grid.corners(x, z)))
                        .filter(move |corners| {
                            !matches!(grid.vertices, Vertices::Hollows { .. })
                                || hollows.is_some_and(|tiles| tiles.draws_cell_at(corners[0]))
                        })
                })
        })
    }
}

impl Grid {
    #[expect(
        clippy::cast_sign_loss,
        reason = "the cell comes from this grid's checked section"
    )]
    fn corners(self, x: i32, z: i32) -> [u32; 4] {
        let width = (self.last[0] - self.first[0]) as u32;
        let column = (x - self.first[0]) as u32;
        let row = (z - self.first[1]) as u32;
        match self.vertices {
            Vertices::Indexed {
                first,
                surf_diagonal,
                ..
            } => {
                let stride = width + 1;
                let a = first + row * stride + column;
                if surf_diagonal {
                    return [a + 1, a, a + stride + 1, a + stride];
                }
                [a, a + 1, a + stride, a + stride + 1]
            }
            Vertices::Hollows { first } => {
                let a = first + 4 * (row * width + column);
                [a, a + 1, a + 2, a + 3]
            }
        }
    }
    fn world_origin(self, anchor: [f64; 2]) -> [f64; 2] {
        if self.camera_relative {
            anchor
        } else {
            self.origin
        }
    }

    fn cell_bounds(self, [low, high]: [[f64; 2]; 2], anchor: [f64; 2]) -> Option<[[f64; 2]; 2]> {
        let origin = self.world_origin(anchor);
        let reach = match self.vertices {
            Vertices::Indexed { lens_reach, .. } => f64::from(lens_reach),
            Vertices::Hollows { .. } => 0.0,
        };
        let mut first = [0.0; 2];
        let mut last = [0.0; 2];
        for axis in 0..2 {
            // Inclusive contact keeps both cells when a lens point falls
            // exactly on a grid edge. Bound f32 vertex placement as well.
            let rounding = 8.0
                * f64::from(f32::EPSILON)
                * origin[axis]
                    .abs()
                    .max(low[axis].abs())
                    .max(high[axis].abs())
                    .max(1.0);
            let lo = (low[axis] - reach - rounding - origin[axis]) / self.spacing;
            let hi = (high[axis] + reach + rounding - origin[axis]) / self.spacing;
            let limit_lo = f64::from(self.first[axis].max(-self.radius));
            let limit_hi = f64::from(self.last[axis].min(self.radius));
            if lo > limit_hi || hi < limit_lo {
                return None;
            }
            first[axis] = lo.floor().clamp(limit_lo, limit_hi - 1.0);
            last[axis] = (hi.floor() + 1.0).clamp(limit_lo + 1.0, limit_hi);
        }
        Some([first, last])
    }

    fn sections(
        self,
        [[left, bottom], [right, top]]: [[f64; 2]; 2],
    ) -> impl Iterator<Item = [[f64; 2]; 2]> {
        let inner = f64::from(self.hole.radius);
        // A sea ring is four nonoverlapping strips. Keep the shared edge
        // vertices when joining the inner and outer ring's candidates.
        let sections = if self.hole.radius == 0 {
            [
                [[left, bottom], [right, top]],
                [[0.0; 2]; 2],
                [[0.0; 2]; 2],
                [[0.0; 2]; 2],
            ]
        } else {
            let [x, z] = self.hole.centre.map(f64::from);
            let mid_left = left.max(x - inner);
            let mid_right = right.min(x + inner);
            [
                [[left, bottom], [right.min(x - inner), top]],
                [[left.max(x + inner), bottom], [right, top]],
                [[mid_left, bottom], [mid_right, top.min(z - inner)]],
                [[mid_left, bottom.max(z + inner)], [mid_right, top]],
            ]
        };
        sections
            .into_iter()
            .filter(|[lo, hi]| (0..2).all(|axis| lo[axis] < hi[axis]))
    }
}

#[cfg(test)]
mod tests {
    use super::{RestMesh, RingHole, Vertices};

    #[test]
    fn lens_cells_change_ring_with_the_raster_and_keep_the_row_stride() {
        use crate::prepare::{
            REDUCED_SURF_HALF_WIDTH, SURF_HALF_METRE_RING_HALF_WIDTH, SURF_METRE_RING_HALF_WIDTH,
        };
        let half = SURF_HALF_METRE_RING_HALF_WIDTH;
        let metre = SURF_METRE_RING_HALF_WIDTH;
        let stride = u32::try_from(2 * half + 1).unwrap();
        let boundary = stride * stride;
        let mut mesh = RestMesh::default();
        let indexed = |first| Vertices::Indexed {
            first,
            surf_diagonal: true,
            lens_reach: 0.0,
        };
        mesh.grid(
            [-half; 2],
            [half; 2],
            0.5,
            RingHole::centred(32),
            true,
            indexed(0),
        );
        mesh.grid(
            [-metre; 2],
            [metre; 2],
            1.0,
            RingHole::centred(half / 2),
            true,
            indexed(boundary),
        );
        for (reduced, seam) in [
            (false, half),
            (true, REDUCED_SURF_HALF_WIDTH),
            (false, half),
        ] {
            mesh.set_surf_density(reduced);
            let at = |x| mesh.cells([[x, 0.2]; 2], [0.; 2], None).collect::<Vec<_>>();
            let x = f64::from(seam) * 0.5;
            let near = at(x - 0.1);
            let far = at(x + 0.1);
            assert_eq!(near.len(), 1);
            assert_eq!(far.len(), 1);
            assert_eq!(at(x).len(), 2);
            assert!(near[0][0] < boundary && far[0][0] >= boundary);
            assert_eq!(near[0][2] - near[0][0], stride);
            assert_eq!(near[0][0] % stride, u32::try_from(half + seam).unwrap());
        }
    }

    #[test]
    fn bounds_use_the_reachable_cells_and_skip_the_larger_rings_hole() {
        let mut mesh = RestMesh::default();
        let vertices = Vertices::Indexed {
            first: 0,
            surf_diagonal: false,
            lens_reach: 0.0,
        };
        mesh.grid(
            [-32; 2],
            [32; 2],
            0.25,
            RingHole::centred(0),
            true,
            vertices,
        );
        mesh.grid(
            [-32; 2],
            [32; 2],
            0.5,
            RingHole::centred(16),
            true,
            vertices,
        );
        mesh.grid([0; 2], [16; 2], 4.0, RingHole::default(), false, vertices);
        assert_eq!(
            mesh.bounds([[101.14, -44.0], [101.20, -43.94]], [101.0, -44.0]),
            Some([[101.0, -44.25], [101.25, -43.75]])
        );
        assert_eq!(
            mesh.bounds([[108.9, -44.1], [109.1, -43.9]], [101.0, -44.0]),
            Some([[108.75, -44.5], [109.5, -43.5]])
        );

        // A river can pull otherwise distant rest vertices into the cut.
        // Admission and the uploaded list must include the same cells.
        let mut river = RestMesh::default();
        river.grid(
            [-8; 2],
            [8; 2],
            0.5,
            RingHole::default(),
            false,
            Vertices::Indexed {
                first: 0,
                surf_diagonal: false,
                lens_reach: 2.0,
            },
        );
        let lens = [[0.1, -0.3], [0.2, -0.2]];
        assert_eq!(
            river.bounds(lens, [0.0; 2]),
            Some([[-2.0, -2.5], [2.5, 2.0]])
        );
        let cells = river.cells(lens, [0.0; 2], None).collect::<Vec<_>>();
        assert_eq!(cells.len(), 9 * 9);
        assert_eq!(cells[0][0], 3 * 17 + 4);
        assert_eq!(cells[80][3], 12 * 17 + 13);
    }
}
