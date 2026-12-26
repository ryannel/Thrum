//! The collision of a placed model: a box as it is, a round solid by its triangles, and
//! an asset as the box around it.

use thrum_sim3d::{MeshPlacement, MeshSource, Piece, PieceBuilder, SourceError};

use crate::{
    Angle, Model, Num, Transform3d, Vec3,
    frame::model::{Made, Solid},
    num,
    space3d::{finite, point},
    vec3,
};

/// A round solid's sides stand within this many metres of the round, up to the most sides.
const MOST_SIDES: i32 = 64;

/// A solid model where a level holds it.
#[derive(Clone, Copy)]
pub(crate) struct Placed {
    pub(crate) solid: Solid,
    /// Half the width, height and depth, scaled.
    pub(crate) half: Vec3,
    /// Where its middle is, and how its own axes are turned.
    pub(crate) pose: Transform3d,
}

impl Placed {
    pub(super) fn new(model: &Model, mut pose: Transform3d) -> Self {
        pose.position += pose.rotation.rotate(model.centre() * pose.scale);
        pose.rotation = pose.rotation * model.facing();
        Self {
            // An asset is as solid as the box around it.
            solid: match model.solid {
                Solid::Asset(_) => Solid::Cuboid,
                solid => solid,
            },
            half: model.size * pose.scale.abs() / 2,
            pose,
        }
    }

    /// Why nothing can stand on this model, naming the argument at fault.
    pub(super) fn fault(&self) -> Option<&'static str> {
        let placed = [self.pose.position, self.half, self.pose.rotation.forward()];
        if !placed.into_iter().all(finite) {
            Some("the place, turn or scale of its pose is not finite")
        } else if [self.half.x, self.half.y, self.half.z]
            .iter()
            .any(|half| *half <= 0)
        {
            Some("every size and the scale must be more than zero")
        } else {
            None
        }
    }

    /// Its middle, and from there to the middle of three of its sides.
    pub(super) fn reach(&self) -> (Vec3, [Vec3; 3]) {
        let Vec3 { x, y, z } = self.half;
        let sides = [vec3(x, 0, 0), vec3(0, y, 0), vec3(0, 0, z)];
        let sides = sides.map(|side| self.pose.rotation.rotate(side));
        (self.pose.position, sides)
    }

    pub(super) fn piece(&self, layer: u8) -> Result<Piece, SourceError> {
        let mut builder = PieceBuilder::default();
        let axis = |along: Vec3| point(self.pose.rotation.rotate(along));
        if self.solid == Solid::Cuboid {
            let (middle, sides) = self.reach();
            return builder.solid_box(layer, point(middle), sides.map(point));
        }
        let placement = MeshPlacement {
            origin: point(self.pose.position),
            axes: [
                axis(vec3(1, 0, 0)),
                axis(vec3(0, 1, 0)),
                axis(vec3(0, 0, 1)),
            ],
        };
        let mesh = match self.solid {
            Solid::Made(made) => self.made(made)?,
            _ => self.lathe()?,
        };
        builder.mesh(layer, &mesh, placement)
    }

    /// Whether a point is inside. A round solid's triangles say only where its surface is.
    pub(super) fn holds(&self, at: Vec3) -> bool {
        let local = self.pose.rotation.inverse().rotate(at - self.pose.position);
        let (radius, tall) = (self.half.x, self.half.y);
        // As deep as it is wide, whatever its depth.
        let deep = local.z * (radius / self.half.z);
        let across = local.x * local.x + deep * deep;
        let over = match self.solid {
            Solid::Cuboid | Solid::Asset(_) => {
                return local.x.abs() <= self.half.x
                    && local.y.abs() <= tall
                    && local.z.abs() <= self.half.z;
            }
            Solid::Cylinder => {
                return local.y.abs() <= tall && across <= radius * radius;
            }
            Solid::Cone => {
                let round = radius * (tall - local.y) / (tall * 2);
                return local.y.abs() <= tall && across <= round * round;
            }
            Solid::Made(made) => return self.surrounds(made, local),
            Solid::Sphere => local.y,
            Solid::Capsule => (local.y.abs() - (tall - radius).max(0)).max(0),
        };
        across + over * over <= radius * radius
    }

    /// How far a made shape is stretched from its own size.
    fn stretch(&self, made: Made) -> Vec3 {
        let own = made.0.size() / 2;
        let by = |half: Num, own: Num| if own > 0 { half / own } else { Num::ONE };
        vec3(
            by(self.half.x, own.x),
            by(self.half.y, own.y),
            by(self.half.z, own.z),
        )
    }

    /// The triangles of a made shape, whose faces share their corners.
    fn made(&self, made: Made) -> Result<MeshSource, SourceError> {
        let (built, by) = (made.0.solid(), self.stretch(made));
        let mut known = std::collections::HashMap::new();
        let mut corners = Vec::new();
        let mut places = Vec::with_capacity(built.corners.len());
        for corner in &built.corners {
            let Vec3 { x, y, z } = corner.at;
            // Zero has two signs and one place.
            let name = [x, y, z].map(|axis| (axis + 0).float().to_bits());
            let place = u32::try_from(corners.len()).map_err(|_| SourceError::Layout)?;
            places.push(*known.entry(name).or_insert_with(|| {
                corners.push(point(vec3(x * by.x, y * by.y, z * by.z)));
                place
            }));
        }
        let faces = built.triangles.iter();
        MeshSource::new(
            corners,
            faces
                .map(|face| face.map(|corner| places[corner as usize]))
                .collect(),
        )
    }

    /// Whether a point is inside a made shape: a line straight up from it leaves more often than it comes
    /// in.
    fn surrounds(&self, made: Made, local: Vec3) -> bool {
        let (built, by) = (made.0.solid(), self.stretch(made));
        // A line through the edge of two faces would meet both or none, so it goes a hair beside.
        let local = local + vec3(num(1.3e-5), 0, num(2.9e-5));
        let mut ways = 0;
        for face in &built.triangles {
            let [a, b, c] = face.map(|corner| {
                let Vec3 { x, y, z } = built.corners[corner as usize].at;
                vec3(x * by.x, y * by.y, z * by.z) - local
            });
            let side = |p: Vec3, q: Vec3| p.z * q.x - p.x * q.z;
            let shares = [side(b, c), side(c, a), side(a, b)];
            let up = shares.iter().all(|share| *share > 0);
            let down = shares.iter().all(|share| *share < 0);
            if !up && !down {
                continue;
            }
            let area = shares[0] + shares[1] + shares[2];
            let height = (a.y * shares[0] + b.y * shares[1] + c.y * shares[2]) / area;
            if height >= 0 {
                ways += if up { 1 } else { -1 };
            }
        }
        ways > 0
    }

    /// Turn the solid's outline about its axis. Every corner is on the round.
    fn lathe(&self) -> Result<MeshSource, SourceError> {
        let (radius, tall) = (self.half.x, self.half.y);
        let sides = sides(radius.max(self.half.z));
        let deep = self.half.z / radius;
        // The outline from the foot to the top, as distances out and up.
        let outline: Vec<(Num, Num)> = if self.solid == Solid::Cylinder {
            vec![(radius, -tall), (radius, tall)]
        } else if self.solid == Solid::Cone {
            vec![(radius, -tall)]
        } else {
            let straight = if self.solid == Solid::Capsule {
                (tall - radius).max(0)
            } else {
                Num::ZERO
            };
            let quarter = sides / 4;
            let arc = (1..=quarter).map(|ring| {
                let turn = Angle::turns(Num::from(ring) / sides).direction();
                (turn.y * radius, turn.x * radius + straight)
            });
            let lower = arc.clone().map(|(out, up)| (out, -up));
            let upper: Vec<_> = arc.collect();
            let waist = usize::from(straight == 0);
            lower.chain(upper.into_iter().rev().skip(waist)).collect()
        };
        let foot = if matches!(self.solid, Solid::Cylinder | Solid::Cone) {
            tall
        } else {
            tall.max(radius)
        };
        let mut corners = vec![point(Vec3::UP * -foot), point(Vec3::UP * foot)];
        for &(out, up) in &outline {
            corners.extend((0..sides).map(|side| {
                let turn = Angle::turns(Num::from(side) / sides).direction();
                point(vec3(turn.x * out, up, turn.y * out * deep))
            }));
        }
        let rings = i32::try_from(outline.len()).map_err(|_| SourceError::Layout)?;
        let corner = |ring: i32, side: i32| {
            u32::try_from(2 + ring * sides + side % sides).map_err(|_| SourceError::Layout)
        };
        let mut triangles = Vec::new();
        for side in 0..sides {
            let next = side + 1;
            triangles.push([0, corner(0, side)?, corner(0, next)?]);
            triangles.push([1, corner(rings - 1, next)?, corner(rings - 1, side)?]);
            for ring in 0..rings - 1 {
                let [a, b] = [corner(ring, side)?, corner(ring, next)?];
                let [c, d] = [corner(ring + 1, side)?, corner(ring + 1, next)?];
                triangles.push([a, c, b]);
                triangles.push([b, c, d]);
            }
        }
        MeshSource::new(corners, triangles)
    }
}

/// How many sides keep a round of this radius within 5 mm, in fours so that quarters meet.
fn sides(radius: Num) -> i32 {
    let wanted = (radius * 1_000).sqrt();
    let fours = (1..MOST_SIDES / 4)
        .take_while(|&fours| wanted > fours * 4)
        .count();
    i32::try_from(fours + 1).map_or(MOST_SIDES, |fours| (fours * 4).max(12))
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::Number;
    use thrum_sim3d::{FixedLevel, Shape};

    use super::*;
    use crate::Rot3;

    fn level(placed: Placed) -> FixedLevel {
        FixedLevel::assemble(&[placed.piece(0).unwrap()])
    }

    /// The gap between a point and a placed model's surface.
    fn gap(level: &FixedLevel, at: Vec3) -> Num {
        let ball = Shape::Sphere {
            center: point(at),
            radius: Number::ZERO,
        };
        let near = |gap: Num| {
            let mut found = false;
            level.each_near(ball, gap.0, 1, |_| found = true).unwrap();
            found
        };
        (0..200)
            .map(|step| Num::from(step) / 1_000)
            .find(|&gap| near(gap))
            .unwrap()
    }

    #[test]
    fn an_asset_is_solid_as_its_box_about_its_own_origin() {
        let shelf = crate::ModelAsset::new("shelf", [0.0, 1.0, 0.0], [4.0, 1.5, 1.0]);
        let placed = Placed::new(&Model::new(shelf), Transform3d::at(10, 0, 0).scaled(2));
        assert_eq!(placed.half, vec3(4, 0.5, 1));
        for (at, inside) in [
            (vec3(14, 2.5, 1), true),
            (vec3(17.9, 2.9, 1.9), true),
            (vec3(14, 1.9, 1), false),
            (vec3(9.9, 2.5, 1), false),
        ] {
            assert_eq!(placed.holds(at), inside, "{at:?}");
        }
        let level = level(placed);
        assert!(gap(&level, vec3(14, 3, 1)) <= num(0.007));
    }

    #[test]
    fn a_placed_model_is_solid_where_it_is_drawn() {
        let pose = Transform3d::at(3, 1, -2).facing(vec3(1, 2, -1)).scaled(2);
        for model in [
            Model::cuboid(1, 2, 3),
            Model::sphere(0.8),
            Model::capsule(0.4, 2),
            Model::cylinder(0.6, 1.5),
            Model::capsule(0.4, 2).size(0.8, 2, 0.3),
            Model::cylinder(0.6, 1.5).size(0.5, 1.5, 1.4),
        ] {
            let placed = Placed::new(&model, pose);
            assert!(placed.fault().is_none());
            let level = level(placed);
            let half = placed.half;
            for (local, wall) in [
                (vec3(0, half.y, 0), vec3(0, 1, 0)),
                (vec3(0, -half.y, 0), vec3(0, -1, 0)),
                (vec3(half.x, 0, 0), vec3(1, 0, 0)),
                (vec3(-half.x, 0, 0), vec3(-1, 0, 0)),
                (vec3(0, 0, half.z), vec3(0, 0, 1)),
                (vec3(0, 0, -half.z), vec3(0, 0, -1)),
            ] {
                let world = |at: Vec3| pose.position + pose.rotation.rotate(at);
                assert!(
                    gap(&level, world(local)) <= num(0.007),
                    "{model:?} {local:?}"
                );
                assert!(placed.holds(world(local - wall * num(0.01))));
                assert!(!placed.holds(world(local + wall * num(0.01))));
            }
            assert!(placed.holds(pose.position));
        }
    }

    #[test]
    fn a_standing_cone_narrows_from_its_foot_to_its_point() {
        let pose = Transform3d::at(1, 0, 0).scaled(2);
        let placed = Placed::new(&Model::cone(1, 2).standing(), pose);
        let level = level(placed);
        for [out, up] in [[0, 4], [1, 2], [0, 0], [2, 0]] {
            assert!(
                gap(&level, vec3(1 + out, up, 0)) <= num(0.007),
                "{out} {up}"
            );
        }
        assert!(placed.holds(vec3(1.9, 2, 0)) && !placed.holds(vec3(2.1, 2, 0)));
        assert!(placed.holds(vec3(1, 0.1, 0)) && !placed.holds(vec3(1, -0.1, 0)));
    }

    #[test]
    fn round_solids_take_more_sides_as_they_grow_and_faults_name_the_argument() {
        assert_eq!(
            [0.1, 1.0, 4.0, 100.0].map(|r| sides(num(r))),
            [12, 32, 64, 64]
        );
        let round = Placed::new(&Model::sphere(0), Transform3d::ORIGIN);
        assert!(round.fault().unwrap().contains("size"));
        let far = Transform3d::ORIGIN.moved(Vec3::UP * (Num::ONE / Num::ZERO));
        let lost = Placed::new(&Model::cuboid(1, 1, 1), far);
        assert!(lost.fault().unwrap().contains("pose"));
        assert_eq!(Model::capsule(0.35, 1.8).centre(), Vec3::ZERO);
        assert_eq!(
            Model::capsule(0.35, 1.8).standing().centre(),
            vec3(0, 0.9, 0)
        );
        assert_eq!(Rot3::IDENTITY.rotate(Vec3::UP), Vec3::UP);
    }
}
