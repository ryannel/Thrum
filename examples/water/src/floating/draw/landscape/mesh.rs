//! Reuse each lattice node and keep shore contacts on the water bed.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "bounded procedural site coordinates and mesh indices"
)]
use super::super::Vertex;
use super::{Bed, Site};
use glam::Vec3;
mod forest;
mod hills;
mod pass;
mod stand;
mod stones;

pub(super) struct Baked {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub groups: Vec<super::groups::Group>,
    pub records: Vec<super::ShorePose>,
}

struct Seed(u32);

impl Seed {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    fn between(&mut self, lower: f32, upper: f32) -> f32 {
        lower + self.next() * (upper - lower)
    }
    fn angle(&mut self) -> f32 {
        self.next() * std::f32::consts::TAU
    }
    fn radial(&mut self) -> Vec3 {
        direction(self.angle())
    }
}
fn direction(angle: f32) -> Vec3 {
    let (sin, cos) = angle.sin_cos();
    Vec3::new(cos, 0.0, sin)
}
fn base(bed: &Bed, x: f32, z: f32) -> Option<Vec3> {
    bed.height([f64::from(x), f64::from(z)])
        .map(|h| Vec3::new(x, h as f32, z))
}
fn above(site: Site, p: Vec3) -> f32 {
    p.y - site.datum(f64::from(p.z)) as f32
}

#[derive(Clone, Default)]
pub(super) struct Mesh {
    pub(super) weather_trail: bool,
    vertices: Vec<Vertex>,
    cover: Vec<super::Obstacle>,
    plants: Vec<stand::Plant>,
    indices: Vec<u32>,
}
impl Mesh {
    fn point(&mut self, p: Vec3, n: Vec3, c: Vec3) -> u32 {
        let at = self.vertices.len() as u32;
        self.vertices.push(Vertex {
            position: p.to_array(),
            normal: n.to_array(),
            colour: c.to_array(),
        });
        at
    }
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend([a, b, c, a, c, d]);
    }
    fn triangle(&mut self, points: [Vec3; 3], n: Vec3, c: Vec3) {
        let start = points.map(|v| self.point(v, n, c));
        self.indices.extend(start);
    }
    fn land(&mut self, site: Site, bed: &Bed) {
        let (_, step, [width, height]) = bed.lattice();
        let first = self.vertices.len();
        let h = bed.heights();
        let extent = width as u32;
        for (i, &y) in h.iter().enumerate() {
            let row = i / width;
            let col = i % width;
            let dx = h[i + usize::from(col + 1 < width)] - h[i - usize::from(col > 0)];
            let dz =
                h[i + width * usize::from(row + 1 < height)] - h[i - width * usize::from(row > 0)];
            let n = Vec3::new(-dx as f32, 2.0 * step as f32, -dz as f32).normalize();
            let [x, z] = bed.point(i);
            let above = y - site.datum(z);
            let colour = if site.ocean() {
                Vec3::new(0.44, 0.35, 0.23)
            } else {
                Vec3::new(0.20, 0.155, 0.095)
            };
            let cover = ((above - 0.18) * 1.6).clamp(0.0, 1.0) as f32;
            let c = colour.lerp(Vec3::new(0.086, 0.123, 0.041), cover) * Vec3::new(1.0, -1.0, 1.0);
            let j = self.point(Vec3::new(x as f32, y as f32, z as f32), n, c);
            if col + 1 < width && row + 1 < height {
                self.quad(j, j + extent, j + extent + 1, j + 1);
            }
        }
        if site == Site::River {
            self.gravel(first, width, height);
        }
    }
}
impl Mesh {
    pub(super) fn prepare_stones(site: Site, bed: &Bed) -> (Mesh, super::Clearance) {
        let mut m = Mesh::default();
        m.stones(site, bed);
        let cover = std::mem::take(&mut m.cover);
        (m, super::Clearance(cover))
    }

    pub(super) fn build(mut self, site: Site, bed: &Bed, pose: super::ShorePose) -> Baked {
        self.land(site, bed);
        self.woodland(site, bed);
        self.horizon(site);
        self.finish(pose)
    }

    pub(super) fn high_pass(pose: super::ShorePose) -> Baked {
        let mut mesh = Self::default();
        mesh.massif();
        mesh.finish(pose)
    }

    fn finish(mut self, pose: super::ShorePose) -> Baked {
        let mut groups = super::groups::groups(&self.vertices, &mut self.indices);
        let mut records = vec![pose];
        self.append_stand(&mut records, &mut groups);
        Baked {
            vertices: self.vertices,
            indices: self.indices,
            groups,
            records,
        }
    }
}
