//! Submit only visible runs of triangles. Keep every rest vertex for
//! physics, the lens and history. On mapped rivers, an uncovered patch
//! cannot own the starting fragment for depth refinement.
mod chart;
use super::{Geometry, MapGpu, WaterDraw};
use glam::{Mat4, Vec4};
use std::ops::Range;
use thrum_render::contribution::ContributionFrame;

const CHUNK: usize = 8 * 8 * 6;

pub(super) struct Span {
    min: [f32; 2],
    max: [f32; 2],
}

impl Geometry {
    pub(super) fn prepare_spans(&mut self) {
        for draw in &mut self.draws {
            for (spans, range) in draw
                .spans
                .iter_mut()
                .zip([Some(&draw.indices), draw.reduced_indices.as_ref()])
            {
                let Some(range) = range else {
                    continue;
                };
                let indices = &self.indices[range.start as usize..range.end as usize];
                spans.extend(indices.chunks(CHUNK).map(|indices| {
                    let mut min = [f32::INFINITY; 2];
                    let mut max = [f32::NEG_INFINITY; 2];
                    for &index in indices {
                        let v = self.vertices[index as usize];
                        // On the last ring the vertex shader projects the
                        // horizon a hundred times farther than its rest edge.
                        let scale = if draw.slot == 0 && v[0].abs().max(v[1].abs()) >= 524_288.0 {
                            100.0
                        } else {
                            1.0
                        };
                        for i in 0..2 {
                            min[i] = min[i].min(v[i] * scale);
                            max[i] = max[i].max(v[i] * scale);
                        }
                    }
                    Span { min, max }
                }));
            }
        }
    }
}

// Project the four clip half-spaces onto the horizontal plane. A
// nonnegative sum of two constraints that cancels y is necessary at
// *every* water height. Never guess a river crest or a hull displacement.
// This works for pitched and rolled views, including a vertical look down.
pub(crate) struct View {
    bounds: [Vec4; 6],
    len: usize,
    anchor: [f32; 2],
    reach: f32,
}

impl View {
    pub(crate) fn new(frame: &ContributionFrame, reach: f32) -> Self {
        let mut view = Self::project(Mat4::from_cols_array_2d(&frame.view_proj));
        view.anchor = [frame.camera[0].floor(), frame.camera[2].floor()];
        view.reach = reach;
        view
    }

    fn project(matrix: Mat4) -> Self {
        let [x, y, _, w] = std::array::from_fn(|i| matrix.row(i));
        let clip = [w + x, w - x, w + y, w - y];
        let mut view = Self {
            bounds: [Vec4::ZERO; 6],
            len: 0,
            anchor: [0.0; 2],
            reach: 0.0,
        };
        for (i, &a) in clip.iter().enumerate() {
            if a.y == 0.0 {
                view.add(a);
                continue;
            }
            for b in &clip[i + 1..] {
                if a.y * b.y < 0.0 {
                    view.add(a * b.y.abs() + *b * a.y.abs());
                }
            }
        }
        view
    }

    /// Reject the same horizontal columns on the GPU even if a wake
    /// leaves the vertical extent unknown. Of four side planes, n may
    /// already be horizontal. The remaining planes contribute at most
    /// floor((4-n)^2/4) pairs with opposite y signs. In total at most
    /// four planes remain. Pad with an always satisfied inequality.
    pub(crate) fn horizontal_planes(matrix: Mat4) -> [[f32; 4]; 4] {
        let view = Self::project(matrix);
        debug_assert!(view.len <= 4);
        std::array::from_fn(|i| {
            if i >= view.len {
                return [0.0, 0.0, 0.0, 1.0];
            }
            let [x, _, z, w] = view.bounds[i].to_array();
            [x, 0.0, z, w]
        })
    }

    fn add(&mut self, plane: Vec4) {
        let size = plane.x.abs().max(plane.z.abs());
        if size > 0.00001 && plane.is_finite() {
            self.bounds[self.len] = plane / size;
            self.len += 1;
        }
    }

    fn intersects(&self, lo: [f32; 2], hi: [f32; 2]) -> bool {
        let guard = 0.01
            + 64.0 * f32::EPSILON * (lo[0].abs().max(hi[0].abs()) + lo[1].abs().max(hi[1].abs()));
        !self.bounds[..self.len].iter().any(|plane| {
            let x = (lo[0] * plane.x).max(hi[0] * plane.x);
            let z = (lo[1] * plane.z).max(hi[1] * plane.z);
            x + z + plane.w < -guard
        })
    }
}

impl WaterDraw {
    pub(crate) fn draw_supported(
        &self,
        triangles: Range<u32>,
        map: Option<&MapGpu>,
        view: &View,
        mut submit: impl FnMut(Range<u32>),
    ) {
        let reach = view.reach + self.lens_reach;
        let reduced = self.reduced_indices.as_ref() == Some(&triangles);
        let spans = &self.spans[usize::from(reduced)];
        if spans.is_empty() || !reach.is_finite() || reach < 0.0 {
            submit(triangles);
            return;
        }
        let anchor = if self.slot == 0 {
            view.anchor
        } else {
            [0.0; 2]
        };
        let mut start = None;
        let mut first = triangles.start;
        for span in spans {
            let lo = std::array::from_fn(|i| (anchor[i] + span.min[i] - reach).next_down());
            let hi = std::array::from_fn(|i| (anchor[i] + span.max[i] + reach).next_up());
            if view.intersects(lo, hi) && map.is_none_or(|m| m.may_cover(self.slot, lo, hi)) {
                start.get_or_insert(first);
            } else if let Some(from) = start.take() {
                submit(from..first);
            }
            first += u32::try_from(CHUNK).expect("small range");
        }
        if let Some(from) = start {
            submit(from..triangles.end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    #[test]
    fn footprint_retains_every_visible_column_in_rolled_and_vertical_views() {
        let projection =
            glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.77, 0.07);
        let eye = Vec3::new(13.5, 26.8, 29.3);
        for direction in [
            -Vec3::Z,
            Vec3::new(0.5, -0.23, 1.0),
            -Vec3::Y,
            Vec3::new(1.0, 0.82, 0.0),
        ] {
            for roll in [0.0, 0.62, 1.97] {
                let up = if direction.y.abs() > 0.99 {
                    Vec3::Z
                } else {
                    Vec3::Y
                };
                let m = projection
                    * Mat4::from_rotation_z(roll)
                    * glam::camera::rh::view::look_to_mat4(eye, direction.normalize(), up);
                let view = View::project(m);
                let gpu = View::horizontal_planes(m);
                for i in -5_i16..=5 {
                    for j in -5_i16..=5 {
                        for depth in [0.0002, 0.004, 0.5] {
                            let h = m.inverse()
                                * Vec4::new(f32::from(i) / 5.0, f32::from(j) / 5.0, depth, 1.0);
                            let p = [h.x / h.w, h.z / h.w];
                            assert!(view.intersects(p, p), "{p:?} at {direction:?}, roll {roll}");
                            for [x, y, z, w] in gpu {
                                assert_eq!(y.to_bits(), 0);
                                let slack = 0.01 + 64.0 * f32::EPSILON * (p[0].abs() + p[1].abs());
                                assert!(x * p[0] + z * p[1] + w >= -slack);
                            }
                        }
                    }
                }
            }
        }
        let view = View::project(projection);
        assert!(
            View::horizontal_planes(projection)
                .iter()
                .any(|[_, _, z, w]| 10.0 * z + w < 0.0)
        );
        assert!(view.intersects([-1.0, -10.0], [1.0, -9.0]));
        assert!(!view.intersects([-1.0, 9.0], [1.0, 10.0]));
        assert!(!view.intersects([21.0, -2.0], [22.0, -1.0]));
    }

    #[test]
    fn tiled_indices_keep_the_rest_grid_seams_and_each_diagonal() {
        for surf in [false, true] {
            let mut geometry = Geometry::default();
            geometry.grid(
                [[-18, -15], [13, 17]],
                0.5,
                0.0,
                crate::prepare::RingHole::centred(6),
                surf,
                0.0,
            );
            // Non-aligned hole and partial tiles. Vertex identity is also
            // used to reconstruct the nearest branch of an overturning sea.
            assert_eq!(geometry.vertices.len(), 32 * 33);
            let mut expected = Vec::new();
            for z in -15_i16..17 {
                for x in -18_i16..13 {
                    let i = u32::try_from(z + 15).unwrap() * 32 + u32::try_from(x + 18).unwrap();
                    let v = geometry.vertices[i as usize];
                    assert_eq!(
                        [v[0].to_bits(), v[1].to_bits()],
                        [x, z].map(|n| (f32::from(n) * 0.5).to_bits())
                    );
                    if (-6..6).contains(&x) && (-6..6).contains(&z) {
                        continue;
                    }
                    expected.push(if surf {
                        [i, i + 32, i + 33, i, i + 33, i + 1]
                    } else {
                        [i, i + 32, i + 1, i + 1, i + 32, i + 33]
                    });
                }
            }
            let mut actual = geometry.indices.as_chunks::<6>().0.to_vec();
            actual.sort_unstable();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn raster_culls_only_disjoint_spans_at_both_ring_densities() {
        let projection =
            glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.77, 0.07);
        let mut view = View::project(projection);
        view.reach = 4.5;
        view.anchor = [-6.0, 9.0];
        let mut geometry = Geometry::default();
        for level in [0, 5, 16] {
            geometry.sea_ring(level, 32, 16, true, false, None);
        }
        geometry.join_indices();
        geometry.prepare_spans();
        for draw in &geometry.draws {
            for reduced in [false, true] {
                let range = draw.indices(reduced);
                let mut covered = vec![false; range.len()];
                draw.draw_supported(range.clone(), None, &view, |batch| {
                    let first = (batch.start - range.start) as usize;
                    let end = (batch.end - range.start) as usize;
                    assert!(first < end && first.is_multiple_of(3) && end.is_multiple_of(3));
                    assert!(!covered[first..end].contains(&true));
                    covered[first..end].fill(true);
                });
                assert!(covered.contains(&false));
                for (i, &hit) in covered.iter().enumerate() {
                    if hit {
                        continue;
                    }
                    let vertex = geometry.indices[range.start as usize + i];
                    let [x, z, ..] = geometry.vertices[vertex as usize];
                    let scale = if x.abs().max(z.abs()) >= 524_288.0 {
                        100.0
                    } else {
                        1.0
                    };
                    let p = [x * scale + view.anchor[0], z * scale + view.anchor[1]];
                    assert!(!view.intersects(p.map(|v| v - view.reach), p.map(|v| v + view.reach)));
                }
                let mut fallback = Vec::new();
                view.reach = f32::INFINITY;
                draw.draw_supported(range.clone(), None, &view, |batch| fallback.push(batch));
                assert_eq!(fallback, [range]);
                view.reach = 4.5;
            }
        }
    }
}
