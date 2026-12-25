//! One mesh per growth habit and detail level, one transform per
//! plant. Cluster neighbours for independent frustum and Sun rejection.
use super::super::{ShadowBounds, ShorePose, foliage, groups::Group};
use super::{Mesh, Seed, Vec3};

#[derive(Clone)]
pub(super) struct Plant {
    position: Vec3,
    scale: f32,
    style: (Habit, u32),
    rotation: f32,
    warmth: f32,
    light: f32,
}

// Keep the moving records together at the front of the stand.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Habit {
    Sedge,
    NearPine,
    FarPine,
}

const VARIANTS: u32 = 6;
const UNIT: f32 = 8.;
/// Radius reserved by the walking corridor per metre of tree height.
pub(super) const CROWN_REACH: f32 = 0.28;

impl Plant {
    pub(super) fn pine(position: Vec3, height: f32, seed: &mut Seed, fine: bool) -> Self {
        let style = (
            if fine {
                Habit::NearPine
            } else {
                Habit::FarPine
            },
            (seed.0 >> 12) % VARIANTS,
        );
        Self {
            position,
            scale: height / UNIT,
            style,
            rotation: seed.angle(),
            warmth: seed.between(0.82, 1.24),
            light: seed.between(0.72, 1.23),
        }
    }

    pub(super) fn sedge(position: Vec3, scale: f32, seed: &mut Seed) -> Self {
        Self {
            position: position - Vec3::Y * 0.04,
            scale,
            style: (Habit::Sedge, (seed.0 >> 12) % VARIANTS),
            rotation: seed.angle(),
            warmth: seed.between(0.82, 1.18),
            light: seed.between(0.77, 1.13),
        }
    }

    fn pose(&self) -> ShorePose {
        let mut data = [0; 32];
        let (s, c) = self.rotation.sin_cos();
        let p = self.position;
        data[..8].copy_from_slice(
            &[p.x, p.y, p.z, self.scale, c, s, self.warmth, self.light].map(f32::to_bits),
        );
        ShorePose {
            words: data,
            valid: 5 | match self.style.0 {
                Habit::Sedge => foliage::MOVING,
                Habit::NearPine => foliage::MOVING | foliage::PINE,
                Habit::FarPine => 0,
            },
        }
    }
}

impl Mesh {
    pub(super) fn append_stand(&mut self, records: &mut Vec<ShorePose>, groups: &mut Vec<Group>) {
        let mut plants = std::mem::take(&mut self.plants);
        plants.sort_unstable_by_key(|plant| plant.style);
        for batch in plants.chunk_by_mut(|a, b| a.style == b.style) {
            let (habit, variant) = batch[0].style;
            let first = self.vertices.len();
            let start = self.indices.len() as u32;
            let mut growth = Seed(77003 + variant * 113);
            match habit {
                Habit::NearPine | Habit::FarPine => {
                    self.pine(&mut growth, Vec3::ZERO, UNIT, habit == Habit::NearPine);
                }
                Habit::Sedge => self.sedge(&mut growth),
            }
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
            if habit == Habit::Sedge {
                // Reach of the tip under the largest bend in shore_transform.
                r += 0.5 * super::super::sedge::MAX_BEND * top * top;
            } else if habit == Habit::NearPine {
                r += 0.5 * foliage::MAX_PINE_BEND * top * top;
            }
            cluster(
                batch,
                records,
                groups,
                start..end,
                [Vec3::new(-r, base, -r), Vec3::new(r, top, r)],
                if habit == Habit::FarPine {
                    0.0
                } else {
                    0.5 * top * top
                },
            );
        }
    }
}

fn cluster(
    plants: &mut [Plant],
    records: &mut Vec<ShorePose>,
    groups: &mut Vec<Group>,
    geometry: std::ops::Range<u32>,
    crown: [Vec3; 2],
    sway: f32,
) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for plant in plants.iter() {
        let scale = plant.scale;
        lo = lo.min(plant.position + crown[0] * scale);
        hi = hi.max(plant.position + crown[1] * scale);
    }
    if plants.len() <= 8 {
        let start = records.len() as u32;
        records.extend(plants.iter().map(Plant::pose));
        let bounds = ShadowBounds::new(lo.to_array(), hi.to_array()).expect("finite crown");
        groups.push(Group {
            geometry,
            instances: start..records.len() as u32,
            bounds,
            sway: sway * plants.iter().map(|p| p.scale).fold(0.0, f32::max),
        });
    } else {
        let extent = hi - lo;
        let axis = if extent.x > extent.z { 0 } else { 2 };
        let split = plants.len() / 2;
        plants.select_nth_unstable_by(split, |a, b| a.position[axis].total_cmp(&b.position[axis]));
        let (a, b) = plants.split_at_mut(split);
        cluster(a, records, groups, geometry.clone(), crown, sway);
        cluster(b, records, groups, geometry, crown, sway);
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
            mesh.plants
                .push(Plant::pine(root, h, &mut seed, i % 3 == 0));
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
            assert!(!group.geometry.is_empty());
            assert!((1..=8).contains(&group.instances.len()));
            for id in group.instances {
                instances.push(id);
                let pose = rows[id as usize];
                let data = pose.words.map(f32::from_bits);
                let bends = data[0] % 3. == 0.;
                assert_eq!(
                    pose.valid,
                    if bends {
                        5 | foliage::MOVING | foliage::PINE
                    } else {
                        5
                    }
                );
                roots.push(data[0]);
                let root = Vec3::new(data[0], data[1], data[2]);
                let (c, s) = (data[4], data[5]);
                assert!((s * s + c * c - 1.).abs() < 1e-5);
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for i in group.geometry.clone() {
                    let v = mesh.indices[i as usize] as usize;
                    let [x, y, z] = mesh.vertices[v].position;
                    let drift = if bends {
                        0.5 * foliage::MAX_PINE_BEND * y * y
                    } else {
                        0.
                    };
                    assert!(
                        x.hypot(z) + drift <= UNIT * CROWN_REACH,
                        "tree intrudes on path"
                    );

                    let world = root + data[3] * Vec3::new(c * x - s * z, y, s * x + c * z);
                    // The bend shortens the vertical projection towards the
                    // root. Its horizontal sweep can reach either extreme.
                    let sweep = data[3] * Vec3::new(drift, 0., drift);
                    lo = lo.min(world - sweep);
                    hi = hi.max(world + sweep);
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
