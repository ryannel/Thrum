//! One mesh per growth habit and detail level, one static transform per
//! tree. Cluster neighbours for independent frustum and Sun rejection.
use super::super::{ShadowBounds, ShorePose, groups::Group};
use super::{Mesh, Seed, Vec3};

#[derive(Clone)]
pub(super) struct Tree {
    position: Vec3,
    height: f32,
    style: u32,
    rotation: f32,
    warmth: f32,
    light: f32,
}

const VARIANTS: u32 = 6;
const UNIT: f32 = 8.;
/// Radius reserved by the walking corridor per metre of tree height.
pub(super) const CROWN_REACH: f32 = 0.28;

impl Tree {
    pub(super) fn new(position: Vec3, height: f32, seed: &mut Seed, fine: bool) -> Self {
        let style = (seed.0 >> 12) % VARIANTS + u32::from(fine) * VARIANTS;
        Self {
            position,
            height,
            style,
            rotation: seed.angle(),
            warmth: seed.between(0.82, 1.24),
            light: seed.between(0.72, 1.23),
        }
    }

    fn pose(&self) -> ShorePose {
        let mut data = [0; 32];
        let (s, c) = self.rotation.sin_cos();
        let p = self.position;
        data[..8].copy_from_slice(
            &[
                p.x,
                p.y,
                p.z,
                self.height / UNIT,
                c,
                s,
                self.warmth,
                self.light,
            ]
            .map(f32::to_bits),
        );
        ShorePose {
            words: data,
            valid: 5,
        }
    }
}

impl Mesh {
    pub(super) fn append_stand(&mut self, records: &mut Vec<ShorePose>, groups: &mut Vec<Group>) {
        let mut trees = std::mem::take(&mut self.trees);
        trees.sort_unstable_by_key(|tree| tree.style);
        for batch in trees.chunk_by_mut(|a, b| a.style == b.style) {
            let style = batch[0].style;
            let first = self.vertices.len();
            let start = self.indices.len() as u32;
            let mut growth = Seed(77003 + (style % VARIANTS) * 113);
            self.pine(&mut growth, Vec3::ZERO, UNIT, style >= VARIANTS);
            let end = self.indices.len() as u32;
            // Cylinder encloses the same crown for every yaw.
            let mut r = 0_f32;
            let mut base = 0_f32;
            let mut top = 0_f32;
            for v in &self.vertices[first..] {
                let [x, y, z] = v.position;
                r = r.max(x.hypot(z));
                base = base.min(y);
                top = top.max(y);
            }
            cluster(
                batch,
                records,
                groups,
                start..end,
                [Vec3::new(-r, base, -r), Vec3::new(r, top, r)],
            );
        }
    }
}

fn cluster(
    trees: &mut [Tree],
    records: &mut Vec<ShorePose>,
    groups: &mut Vec<Group>,
    geometry: std::ops::Range<u32>,
    crown: [Vec3; 2],
) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for tree in trees.iter() {
        let scale = tree.height / UNIT;
        lo = lo.min(tree.position + crown[0] * scale);
        hi = hi.max(tree.position + crown[1] * scale);
    }
    if trees.len() <= 8 {
        let start = records.len() as u32;
        records.extend(trees.iter().map(Tree::pose));
        let bounds = ShadowBounds::new(lo.to_array(), hi.to_array()).expect("finite crown");
        groups.push(Group {
            geometry,
            instances: start..records.len() as u32,
            bounds,
            caster: true,
        });
    } else {
        let extent = hi - lo;
        let axis = if extent.x > extent.z { 0 } else { 2 };
        let split = trees.len() / 2;
        trees.select_nth_unstable_by(split, |a, b| a.position[axis].total_cmp(&b.position[axis]));
        let (a, b) = trees.split_at_mut(split);
        cluster(a, records, groups, geometry.clone(), crown);
        cluster(b, records, groups, geometry, crown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clustered_trees_retain_every_caster_and_its_rotated_crown() {
        let mut mesh = Mesh::default();
        let mut seed = Seed(1081);
        for i in 0_i16..211 {
            let root = Vec3::new(
                f32::from(i),
                seed.between(-1., 8.),
                seed.between(-100., 100.),
            );
            let h = seed.between(1., 13.);
            mesh.trees.push(Tree::new(root, h, &mut seed, i % 3 == 0));
        }
        let bank = ShorePose {
            words: [0; 32],
            valid: 3,
        };
        let build = |mut m: Mesh| {
            let mut rows = vec![bank];
            let mut groups = Vec::new();
            m.append_stand(&mut rows, &mut groups);
            (rows, groups, m)
        };
        let (rows, groups, mesh) = {
            let again = build(mesh.clone());
            let first = build(mesh);
            assert!(first.0 == again.0);
            assert_eq!(first.2.indices, again.2.indices);
            first
        };
        assert_eq!(rows.len(), 212);
        assert!(rows[0] == bank);
        let mut roots = Vec::new();
        let mut instances = Vec::new();
        for group in groups {
            assert!(group.caster && !group.geometry.is_empty());
            assert!((1..=8).contains(&group.instances.len()));
            for id in group.instances {
                instances.push(id);
                let pose = rows[id as usize];
                assert_eq!(pose.valid, 5);
                let data = pose.words.map(f32::from_bits);
                roots.push(data[0]);
                let root = Vec3::new(data[0], data[1], data[2]);
                let (c, s) = (data[4], data[5]);
                assert!((s * s + c * c - 1.).abs() < 1e-5);
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for i in group.geometry.clone() {
                    let v = mesh.indices[i as usize] as usize;
                    let [x, y, z] = mesh.vertices[v].position;
                    assert!(x.hypot(z) <= UNIT * CROWN_REACH, "tree intrudes on path");
                    let world = root + data[3] * Vec3::new(c * x - s * z, y, s * x + c * z);
                    lo = lo.min(world);
                    hi = hi.max(world);
                }
                // Place a two-centimetre frustum at each extreme.
                for p in [lo, hi] {
                    let [x, y, z] = p.to_array();
                    assert!(group.bounds.overlaps_clip([
                        [100., 0., 0., 0.],
                        [0., 100., 0., 0.],
                        [0., 0., 50., 0.],
                        [-100. * x, -100. * y, 0.5 - 50. * z, 1.]
                    ]));
                }
            }
        }
        roots.sort_unstable_by(f32::total_cmp);
        assert!(roots.into_iter().eq((0_i16..211).map(f32::from)));
        assert!(instances.into_iter().eq(1..212));
    }
}
