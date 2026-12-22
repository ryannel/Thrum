//! Build and upload the indexed surface mesh and its reduced rings.
use super::{Geometry, OffshoreRing, RingHole, WaterDraw};
use std::ops::Range;
use wgpu::util::DeviceExt;

// An overhead sheet came from offshore. Centre the two small rest grids
// halfway to the furthest throw, relative to the middle of the eye's
// one-metre snap cell. Leave at least half a metre around the whole cell.
// Round once in the parent grid so every fine boundary meets its nodes.
#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded and bounded quarter-metre cells"
)]
pub(super) fn plunge_centre(reach: f64, axis: [f64; 2]) -> [i32; 2] {
    let radius = f64::from(super::PLUNGE_RING_HALF_WIDTH) * 0.125;
    let offset = (0.5 * reach).min(radius - 1.0);
    axis.map(|d| (4.0 * (0.5 - offset * d)).round() as i32)
}

impl Geometry {
    pub(super) fn sea_ring(
        &mut self,
        level: i32,
        half_width: i32,
        inner_half_width: i32,
        surf: bool,
        river: bool,
        offshore: Option<OffshoreRing>,
    ) {
        let spacing = 0.25 * 2.0_f32.powi(level);
        let first = u32::try_from(self.indices.len()).expect("bounded sea indices");
        let base = u32::try_from(self.vertices.len()).expect("bounded sea vertices");
        // The quarter-metre grid keeps its outer boundary. Only its
        // hole moves. The smaller grids use the same offset in metres.
        let centre = if level < 0 {
            self.plunge_centre.map(|n| n << -level)
        } else {
            [0; 2]
        };
        let hole = RingHole {
            centre: if level == 0 {
                self.plunge_centre
            } else {
                centre
            },
            radius: inner_half_width,
        };
        self.grid(
            [
                centre.map(|c| c - half_width),
                centre.map(|c| c + half_width),
            ],
            spacing,
            0.0,
            hole,
            surf,
            0.0,
        );
        let end = u32::try_from(self.indices.len()).expect("bounded sea indices");
        // Select a second pair of triangle ranges across the surf seam.
        // Leave vertex addresses and the diagonal used by the lens unchanged.
        let reduced_indices = if surf && matches!(level, 1 | 2) {
            let at = u32::try_from(self.reduced_indices.len()).expect("bounded sea indices");
            let grid = TileGrid {
                origin: [-half_width; 2],
                width: u32::try_from(2 * half_width + 1).expect("bounded grid"),
                base,
                surf,
            };
            let edge = super::REDUCED_SURF_HALF_WIDTH;
            let (limit, inner) = if level == 1 {
                (edge, inner_half_width)
            } else {
                (half_width, edge / 2)
            };
            grid.emit(
                &mut self.reduced_indices,
                [-limit; 2],
                [limit; 2],
                RingHole::centred(inner),
            );
            Some(at..u32::try_from(self.reduced_indices.len()).expect("bounded sea indices"))
        } else {
            (spacing >= 8.0).then(|| self.reduce_ring(base, half_width, inner_half_width))
        };
        self.draws.push(WaterDraw {
            slot: 0,
            spans: Default::default(),
            indices: first..end,
            reduced_indices,
            river,
            is_river_body: false,
            lens_reach: 0.0,
            offshore,
        });
    }

    fn reduce_ring(&mut self, base: u32, half: i32, inner: i32) -> Range<u32> {
        const PATCH: i32 = 4;
        assert_eq!(
            half % PATCH,
            0,
            "outer ring perimeter aligns with patch edges"
        );
        assert_eq!(inner % PATCH, 0, "inner ring seam aligns with patch edges");
        let width = u32::try_from(2 * half + 1).expect("bounded grid");
        let index = |x, z| {
            base + u32::try_from(z + half).expect("grid row") * width
                + u32::try_from(x + half).expect("grid column")
        };
        let perimeter = (0..PATCH)
            .map(|i| [0, i])
            .chain((0..PATCH).map(|i| [i, PATCH]))
            .chain((0..PATCH).map(|i| [PATCH, PATCH - i]))
            .chain((0..PATCH).map(|i| [PATCH - i, 0]))
            .collect::<Vec<_>>();
        let start = u32::try_from(self.reduced_indices.len()).expect("bounded sea indices");
        for z in (-half..half).step_by(PATCH as usize) {
            for x in (-half..half).step_by(PATCH as usize) {
                if (-inner..inner).contains(&x) && (-inner..inner).contains(&z) {
                    continue;
                }
                // Keep every boundary vertex. Adjacent patches and rings share
                // the same deformed edges, including their original midpoints.
                let centre = index(x + PATCH / 2, z + PATCH / 2);
                let edge = perimeter.iter().map(|&[dx, dz]| index(x + dx, z + dz));
                for (a, b) in edge.clone().zip(edge.cycle().skip(1)) {
                    self.reduced_indices.extend([centre, a, b]);
                }
            }
        }
        start..u32::try_from(self.reduced_indices.len()).expect("bounded sea indices")
    }

    pub(super) fn join_indices(&mut self) {
        let offset = u32::try_from(self.indices.len()).expect("bounded sea indices");
        for range in self
            .draws
            .iter_mut()
            .filter_map(|draw| draw.reduced_indices.as_mut())
        {
            *range = offset + range.start..offset + range.end;
        }
        self.indices.append(&mut self.reduced_indices);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded mesh using GPU metres"
    )]
    pub(super) fn hollows(&mut self, hollows: &thrum_water_model::Hollows, slot: f32) {
        let ([x, z], cell, [width, height]) = hollows.lattice();
        if let Some(rest) = &mut self.rest_mesh {
            rest.hollows(
                [x, z],
                cell,
                [width, height],
                u32::try_from(self.vertices.len()).expect("bounded mesh"),
            );
        }
        for row in 0..height {
            for column in 0..width {
                for (corner, [dx, dz]) in [[0, 0], [1, 0], [0, 1], [1, 1]].into_iter().enumerate() {
                    self.vertices.push([
                        ((column + dx) as f64).mul_add(cell, x) as f32,
                        ((row + dz) as f64).mul_add(cell, z) as f32,
                        -(corner as f32 + 1.0),
                        slot,
                    ]);
                }
            }
        }
    }

    pub(super) fn upload(
        &self,
        device: &wgpu::Device,
        surf: bool,
    ) -> Result<(wgpu::Buffer, Option<wgpu::Buffer>), String> {
        let vertices = bytemuck::cast_slice(&self.vertices);
        let indices = bytemuck::cast_slice(&self.indices);
        if vertices.len().max(indices.len()) as u64 > device.limits().max_buffer_size {
            return Err("water mesh exceeds the maximum buffer size".into());
        }
        let buffer = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let mut vertex_usage = wgpu::BufferUsages::VERTEX;
        if surf {
            vertex_usage |= wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        }
        Ok((
            buffer("water surface vertices", vertices, vertex_usage),
            (!indices.is_empty()).then(|| {
                buffer(
                    "water surface triangle indices",
                    indices,
                    wgpu::BufferUsages::INDEX,
                )
            }),
        ))
    }

    pub(super) fn grid(
        &mut self,
        [start, end]: [[i32; 2]; 2],
        spacing: f32,
        body: f32,
        hole: RingHole,
        surf: bool,
        lens_reach: f32,
    ) {
        let base = u32::try_from(self.vertices.len()).expect("bounded mesh");
        if let Some(rest) = &mut self.rest_mesh {
            rest.grid(
                start,
                end,
                spacing,
                hole,
                body == 0.0,
                crate::underwater::Vertices::Indexed {
                    first: base,
                    surf_diagonal: surf,
                    lens_reach,
                },
            );
        }
        let width = u32::try_from(end[0] - start[0] + 1).expect("grid width");
        // The lens and surf cache address vertices in row order. Group
        // only the triangles, keeping the winding, seam and diagonal.
        for z in start[1]..=end[1] {
            for x in start[0]..=end[0] {
                self.vertices
                    .push([x as f32 * spacing, z as f32 * spacing, spacing, body]);
            }
        }
        let tile_grid = TileGrid {
            base,
            width,
            origin: start,
            surf,
        };
        tile_grid.emit(&mut self.indices, start, end, hole);
    }
}

struct TileGrid {
    origin: [i32; 2],
    width: u32,
    base: u32,
    surf: bool,
}
impl TileGrid {
    fn emit(&self, indices: &mut Vec<u32>, start: [i32; 2], end: [i32; 2], hole: RingHole) {
        const TILE: i32 = 8;
        let Self {
            base,
            width,
            origin,
            surf,
        } = *self;
        let [inner_x, inner_z] = hole.centre.map(|c| c - hole.radius..c + hole.radius);
        for tz in (start[1]..end[1]).step_by(TILE as usize) {
            for tx in (start[0]..end[0]).step_by(TILE as usize) {
                for z in tz..tz.saturating_add(TILE).min(end[1]) {
                    let row = u32::try_from(z - origin[1]).expect("row");
                    for x in tx..tx.saturating_add(TILE).min(end[0]) {
                        if inner_x.contains(&x) && inner_z.contains(&z) {
                            continue;
                        }
                        let column = u32::try_from(x - origin[0]).expect("column");
                        let a = base + row * width + column;
                        if surf {
                            // Match the diagonal used by the highest-surface cut.
                            let d = a + width + 1;
                            indices.extend([a, a + width, d, a, d, a + 1]);
                        } else {
                            indices.extend([a, a + width, a + 1, a + 1, a + width, a + width + 1]);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prepare::{
        PLUNGE_RING_HALF_WIDTH, REDUCED_SURF_HALF_WIDTH, SURF_FINE_RING_HALF_WIDTH,
        SURF_HALF_METRE_RING_HALF_WIDTH, SURF_METRE_RING_HALF_WIDTH,
    };

    #[test]
    fn lens_and_draw_share_the_shifted_plunge_cells() {
        use crate::underwater::RestMesh;
        let lip = PLUNGE_RING_HALF_WIDTH;
        let fine = SURF_FINE_RING_HALF_WIDTH;
        for (reach, axis, centre) in [
            (7.5, [-1., 0.], [14, 2]),
            (1.5, [0., 1.], [2, -1]),
            (12., [0.6, -0.8], [-5, 12]),
        ] {
            let mut geometry = Geometry {
                plunge_centre: plunge_centre(reach, axis),
                rest_mesh: Some(RestMesh::default()),
                ..Geometry::default()
            };
            assert_eq!(geometry.plunge_centre, centre);
            geometry.sea_ring(-2, lip, 0, true, false, None);
            geometry.sea_ring(-1, lip, lip / 2, true, false, None);
            geometry.sea_ring(0, fine, lip / 2, true, false, None);
            let mesh = geometry.rest_mesh.as_ref().unwrap();
            let anchor = [101., -44.];
            let mut lens: Vec<_> = mesh.cells([[-128.; 2], [128.; 2]], anchor, None).collect();
            let mut draw: Vec<_> = geometry
                .indices
                .as_chunks::<6>()
                .0
                .iter()
                .map(|&[a, c, d, _, _, b]| [b, a, d, c])
                .collect();
            assert_eq!(mesh.cell_capacity(), draw.len() as u64);
            lens.sort_unstable();
            draw.sort_unstable();
            assert_eq!(lens, draw);
            // Probe both sides of each seam away from the transverse grid lines.
            // There is one owner in a cell and exactly two on a seam.
            for axis in 0..2 {
                for sign in [-1., 1.] {
                    for (radius, fine_step) in [(2., 0.0625), (4., 0.125)] {
                        for d in [-0.01, 0., 0.01] {
                            let mut p: [f64; 2] =
                                std::array::from_fn(|i| anchor[i] + f64::from(centre[i]) * 0.25);
                            p[axis] += sign * (radius + d);
                            p[1 - axis] += 0.03;
                            let steps: Vec<_> = mesh
                                .cells([p; 2], anchor, None)
                                .map(|c| geometry.vertices[c[0] as usize][2])
                                .collect();
                            assert_eq!(steps.len(), if d == 0. { 2 } else { 1 });
                            if d <= 0. {
                                assert!(steps.contains(&fine_step));
                            }
                            if d >= 0. {
                                assert!(steps.contains(&(2. * fine_step)));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn both_densities_cover_every_ring_cell_once_and_match_on_the_seam() {
        let mut geometry = Geometry::default();
        let lip = PLUNGE_RING_HALF_WIDTH;
        let fine = SURF_FINE_RING_HALF_WIDTH;
        let half = SURF_HALF_METRE_RING_HALF_WIDTH;
        let full = SURF_METRE_RING_HALF_WIDTH;
        geometry.sea_ring(-2, lip, 0, true, false, None);
        geometry.sea_ring(-1, lip, lip / 2, true, false, None);
        geometry.sea_ring(0, fine, lip / 2, true, false, None);
        geometry.sea_ring(1, half, fine / 2, true, false, None);
        geometry.sea_ring(2, full, half / 2, true, false, None);
        geometry.join_indices();
        for (reduced, edge) in [(true, REDUCED_SURF_HALF_WIDTH), (false, half)] {
            let mut first = 0;
            for (i, (allocated, outer, inner)) in [
                (lip, lip, 0),
                (lip, lip, lip / 2),
                (fine, fine, lip / 2),
                (half, edge, fine / 2),
                (full, full, edge / 2),
            ]
            .into_iter()
            .enumerate()
            {
                let at = geometry.draws[i].indices(reduced);
                let width = u32::try_from(2 * allocated + 1).unwrap();
                let mut hit = vec![false; usize::try_from(width * width).unwrap()];
                let data = &geometry.indices[at.start as usize..at.end as usize];
                assert_eq!(
                    data.len(),
                    usize::try_from(24 * (outer * outer - inner * inner)).unwrap()
                );
                for &cell in data.as_chunks::<6>().0 {
                    let a = cell[0];
                    let local = a - first;
                    assert!(!std::mem::replace(&mut hit[local as usize], true));
                    let x = i32::try_from(local % width).unwrap() - allocated;
                    let z = i32::try_from(local / width).unwrap() - allocated;
                    assert!((-outer..outer).contains(&x) && (-outer..outer).contains(&z));
                    assert!(!(-inner..inner).contains(&x) || !(-inner..inner).contains(&z));
                    assert_eq!(cell, [a, a + width, a + width + 1, a, a + width + 1, a + 1]);
                }
                first += width * width;
            }
        }
    }
}
