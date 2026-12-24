//! What a body wears: a cooked cloth on the pose its wearer has at each tick.
//!
//! The kernel moves points about the place its wearer stands, along the world's axes, so that a
//! cloak a kilometre from the origin hangs as still as one at it.
use std::sync::Arc;

use glam::{Mat4, Vec3};
use thrum_asset::AssetError;
use thrum_asset::animation::{ClothLength, ClothLevel, ClothRig, Skeleton, Skin};
use thrum_core::profile::Number;
pub use thrum_deformables::Went;
use thrum_deformables::{
    COARSE_PACE, Cloth, FULL_PACE, Fabric, Length, Limb, Net, NetError, NetParts, Share, Wearer,
};
use thrum_sim3d::Vector3;

/// A cooked cloth, with where its skin has the vertices it draws.
#[derive(Debug)]
pub struct Garment {
    rig: ClothRig,
    drawn: Vec<Vec3>,
    /// The limbs where the skin was bound.
    limbs: Vec<Limb>,
    /// What takes each held point's skin to the joints that carry it.
    sewn: Vec<[Mat4; 4]>,
}

impl Garment {
    /// The cloth `rig` of the skin it is part of.
    ///
    /// # Errors
    /// They are not of one cook.
    pub fn new(rig: ClothRig, skeleton: &Skeleton, skin: &Skin) -> Result<Self, AssetError> {
        rig.bind(skeleton, skin)?;
        let drawn = ClothRig::drawn(skin, rig.submeshes()).unwrap_or_default();
        let place = |&vertex: &u32| Vec3::from(skin.vertices()[vertex as usize].position);
        let bind =
            |joint: u32| Mat4::from_cols_array_2d(&skeleton.joints()[joint as usize].inverse_bind);
        let limbs = rig.limbs().iter().map(|limb| {
            let bound = bind(limb.joint).inverse();
            Limb {
                ends: limb
                    .ends
                    .map(|end| vector(bound.transform_point3(Vec3::from(end)))),
                radii: limb.radii.map(Number::literal),
            }
        });
        let sewn = rig.held().iter().map(|held| held.joints.map(bind));
        Ok(Self {
            limbs: limbs.collect(),
            sewn: sewn.collect(),
            drawn: drawn.iter().map(place).collect(),
            rig,
        })
    }

    /// What the cook made.
    #[must_use]
    pub fn rig(&self) -> &ClothRig {
        &self.rig
    }
}

/// How a wearer stands at one tick.
#[derive(Clone, Copy, Debug)]
pub struct Stands<'a> {
    /// Its joints in the skeleton's order, in the model's own space.
    pub joints: &'a [Mat4],
    /// From the model's space to the world's axes, about the place where the wearer stands.
    pub turned: Mat4,
    /// The height of the floor over that place, when it stands on one.
    pub floor: Option<f32>,
}

/// The share of a cloth's threads that [`Hung::stretch`] speaks for. A shoulder that lifts pulls a few
/// near the held points much longer, by a centimetre or two that nobody sees.
const MOST: f32 = 0.95;

/// How a cloth hung at the last tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hung<'a> {
    /// How many points move it.
    pub points: usize,
    /// How much longer its threads are than in the file, as a share: [`MOST`] of them are stretched
    /// by no more than this.
    pub stretch: f32,
    /// How far its deepest vertex is inside a limb, in metres, beyond how deep the file has it. What
    /// its held points carry goes where the bones take it, and does not count.
    pub inside: f32,
    /// The limb that one is in, by its joint's name.
    pub limb: &'a str,
    /// Where its lowest vertex is, from the place where the wearer stands.
    pub lowest: Vec3,
}

/// One cloth on one body.
#[derive(Clone, Debug)]
pub struct Worn {
    of: Arc<Garment>,
    fabric: Fabric,
    /// Metres in one unit of the space the skin was bound in.
    unit: f32,
    coarse: Net,
    full: Net,
    cloth: Option<(ClothLevel, Cloth)>,
    limbs: Vec<Limb>,
    held: Vec<Vector3>,
    /// What takes the skin at each held point from where it was bound to where the wearer has it, a
    /// tick ago and now. There the cloth lies on the body as it does in the file.
    sewn: [Vec<Mat4>; 2],
    rows: Vec<[[Number; 4]; 3]>,
}

fn vector(of: Vec3) -> Vector3 {
    let [x, y, z] = of.to_array().map(Number::literal);
    Vector3::new(x, y, z)
}

fn float(of: Number) -> f32 {
    f32::from_bits(of.to_bits())
}

fn net(rig: &ClothRig, level: ClothLevel, unit: f32) -> Result<Net, NetError> {
    let points = rig.points(level);
    let length = |bends| {
        move |length: &ClothLength| Length {
            points: length.points,
            rest: Number::literal(length.rest),
            bends,
        }
    };
    let threads = rig.threads(level).iter().map(length(false));
    let all = rig.points(ClothLevel::Full);
    let room = rig
        .room()
        .chunks_exact(all)
        .flat_map(|limb| &limb[..points]);
    let held = rig.held().iter().map(|held| held.point);
    let parts = NetParts {
        rest: rig.rest()[..points]
            .iter()
            .map(|&at| vector(Vec3::from(at)))
            .collect(),
        lengths: threads
            .chain(rig.bends(level).iter().map(length(true)))
            .collect(),
        leashes: rig.leashes(level).iter().map(length(false)).collect(),
        faces: rig.faces(level).to_vec(),
        held: held
            .take_while(|&point| (point as usize) < points)
            .collect(),
        room: room.map(|&room| Number::literal(room)).collect(),
    };
    Net::new(parts, Number::literal(unit))
}

impl Worn {
    /// The cloth `of` on a body whose model is drawn at `size` times its own.
    ///
    /// # Errors
    /// Its nets are none.
    pub fn new(of: &Arc<Garment>, size: f32) -> Result<Self, NetError> {
        let rig = of.rig();
        let unit = rig.scale() * size;
        Ok(Self {
            fabric: Fabric::named(rig.fabric()).unwrap_or(Fabric::WOOL),
            coarse: net(rig, ClothLevel::Coarse, unit)?,
            full: net(rig, ClothLevel::Full, unit)?,
            unit,
            cloth: None,
            limbs: Vec::new(),
            held: Vec::new(),
            sewn: Default::default(),
            rows: Vec::new(),
            of: Arc::clone(of),
        })
    }

    /// What the cook made of it.
    #[must_use]
    pub fn of(&self) -> &Arc<Garment> {
        &self.of
    }

    /// Whether it has begun to swing.
    #[must_use]
    pub fn swings(&self) -> bool {
        self.cloth.is_some()
    }

    /// Let it follow the bones until it starts again.
    pub fn stop(&mut self) {
        self.cloth = None;
    }

    fn net(&self, level: ClothLevel) -> &Net {
        match level {
            ClothLevel::Coarse => &self.coarse,
            ClothLevel::Full => &self.full,
        }
    }

    /// Put the limbs and the held points where `stands` has them, which went `by` to get there.
    fn dress(&mut self, stands: Stands<'_>, by: Vec3) {
        let joint = |index: u32| {
            let joint = stands.joints.get(index as usize);
            stands.turned * joint.copied().unwrap_or(Mat4::IDENTITY)
        };
        self.limbs.clear();
        self.limbs.extend(self.of.rig.limbs().iter().map(|limb| {
            let by = joint(limb.joint);
            Limb {
                ends: limb
                    .ends
                    .map(|end| vector(by.transform_point3(Vec3::from(end)))),
                radii: limb.radii.map(|radius| Number::literal(radius * self.unit)),
            }
        }));
        let [before, now] = &mut self.sewn;
        std::mem::swap(before, now);
        let away = Mat4::from_translation(-by);
        for sewn in before.iter_mut() {
            *sewn = away * *sewn;
        }
        now.clear();
        self.held.clear();
        for (held, binds) in self.of.rig.held().iter().zip(&self.of.sewn) {
            let (mut place, mut sewn) = (Vec3::ZERO, Mat4::ZERO);
            for (way, &weight) in held.weights.iter().enumerate() {
                if weight > 0.0 {
                    let joint = joint(held.joints[way]);
                    place += joint.transform_point3(Vec3::from(held.places[way])) * weight;
                    sewn += joint * binds[way] * weight;
                }
            }
            self.held.push(vector(place));
            now.push(sewn);
        }
        if before.len() != now.len() {
            before.clone_from(now);
        }
    }

    fn wearer(&self, level: ClothLevel, went: Went, stands: Stands<'_>, wind: Vec3) -> Wearer<'_> {
        Wearer {
            went,
            limbs: &self.limbs,
            held: &self.held[..self.net(level).held().len()],
            reach: Number::literal(self.of.rig.reach() * self.unit),
            wind: vector(wind),
            floor: stands.floor.map(Number::literal),
        }
    }

    /// Hang it at `places` on one of its nets, going at `speed` with its wearer.
    pub fn hang(&mut self, level: ClothLevel, places: &[Vec3], speed: Vec3, stands: Stands<'_>) {
        self.sewn = Default::default();
        self.dress(stands, Vec3::ZERO);
        let places: Vec<_> = places.iter().map(|&at| vector(at)).collect();
        let wearer = self.wearer(level, Went::NOWHERE, stands, Vec3::ZERO);
        let cloth = Cloth::new(self.net(level), &places, vector(speed), &wearer);
        self.cloth = Some((level, cloth));
    }

    /// Start it on a wearer that comes into view: in the shape it has at that `pace` in the gait
    /// of the clip `gait`, brought through the last tick on the few points of its coarse net.
    pub fn start(&mut self, gait: (&str, f32), stands: [Stands<'_>; 2], by: Vec3, dt: f32) {
        let [before, now] = stands;
        let count = self.of.rig.points(ClothLevel::Coarse);
        let shapes: Vec<_> = self.of.rig.shapes().chunks_exact(count).collect();
        let (clip, share) = gait;
        let gone = self
            .of
            .rig
            .gaits()
            .position(|name| name == clip)
            .unwrap_or(0);
        let share = if gone == 0 {
            0.0
        } else {
            share.clamp(0.0, 1.0)
        };
        let places: Vec<_> = shapes[0]
            .iter()
            .zip(shapes[gone])
            .map(|(&idle, &gait)| Vec3::from(idle).lerp(Vec3::from(gait), share))
            .map(|at| before.turned.transform_point3(at))
            .collect();
        self.hang(ClothLevel::Coarse, &places, by / dt, before);
        let went = Went {
            by: vector(by),
            ..Went::NOWHERE
        };
        self.step(went, now, Vec3::ZERO, dt);
        self.refine(now, dt);
    }

    /// Go on with every point, placed by the coarse net's.
    fn refine(&mut self, stands: Stands<'_>, dt: f32) {
        let Some((ClothLevel::Coarse, coarse)) = &self.cloth else {
            return;
        };
        let drawn = self.of.rig.shares(ClothLevel::Coarse);
        let vertices = self.of.rig.vertices();
        let shares: Vec<_> = vertices
            .iter()
            .map(|&vertex| share(&drawn[vertex as usize]))
            .collect();
        let (places, speeds) = coarse.finer(&self.coarse, &shares, &self.full);
        let wearer = self.wearer(ClothLevel::Full, Went::NOWHERE, stands, Vec3::ZERO);
        let mut full = Cloth::new(&self.full, &places, coarse.felt(), &wearer);
        full.set(&self.full, &places, &speeds, Number::literal(dt));
        self.cloth = Some((ClothLevel::Full, full));
    }

    /// Bring it through one tick of `dt` seconds, at whose end its wearer is as `stands` says.
    pub fn step(&mut self, went: Went, stands: Stands<'_>, wind: Vec3, dt: f32) {
        let Some((level, mut cloth)) = self.cloth.take() else {
            return;
        };
        let by = Vec3::new(float(went.by.x), float(went.by.y), float(went.by.z));
        self.dress(stands, by);
        if went.put {
            let [before, now] = &mut self.sewn;
            before.clone_from(now);
        }
        let pace = match level {
            ClothLevel::Coarse => COARSE_PACE,
            ClothLevel::Full => FULL_PACE,
        };
        let wearer = self.wearer(level, went, stands, wind);
        cloth.step(
            self.net(level),
            &self.fabric,
            &wearer,
            Number::literal(dt),
            pace,
        );
        // One bad number spreads to every point, and the next start is a good one.
        self.cloth = cloth.is_finite().then_some((level, cloth));
    }

    /// Where each of its points is, about the place where the wearer stands.
    pub fn places(&self) -> impl Iterator<Item = Vec3> {
        let cloth = self.cloth.iter();
        cloth
            .flat_map(|(_, cloth)| cloth.places())
            .map(|at| Vec3::new(float(at.x), float(at.y), float(at.z)))
    }

    /// The kernel's own state, for a digest.
    #[must_use]
    pub fn cloth(&self) -> Option<&Cloth> {
        self.cloth.as_ref().map(|(_, cloth)| cloth)
    }

    /// Add for each point what takes the skin round it from where it was bound to where it is
    /// `share` of the way through the last tick, about the place where the wearer stands at its end.
    pub fn frames(&mut self, share: f32, frames: &mut Vec<Mat4>) {
        let Some((level, cloth)) = &self.cloth else {
            return;
        };
        let net = match level {
            ClothLevel::Coarse => &self.coarse,
            ClothLevel::Full => &self.full,
        };
        cloth.frames(net, Number::literal(share), &mut self.rows);
        let first = frames.len();
        frames.extend(self.rows.iter().map(|rows| {
            let [x, y, z] = rows.map(|row| glam::Vec4::from_array(row.map(float)));
            Mat4::from_cols(x, y, z, glam::Vec4::W).transpose()
        }));
        let [before, now] = &self.sewn;
        for ((&point, &from), &to) in net.held().iter().zip(before).zip(now) {
            frames[first + point as usize] = from * (1.0 - share) + to * share;
        }
    }

    /// How it hung at the last tick.
    pub fn hung(&mut self) -> Option<Hung<'_>> {
        let mut frames = Vec::new();
        self.frames(1.0, &mut frames);
        let (level, cloth) = self.cloth.as_ref()?;
        let net = self.net(*level);
        let mut stretches: Vec<_> = cloth.stretches(net).map(float).collect();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a share of a count"
        )]
        let most = (stretches.len() as f32 * MOST) as usize;
        let stretch = if most < stretches.len() {
            *stretches.select_nth_unstable_by(most, f32::total_cmp).1
        } else {
            0.0
        };
        let mut held = vec![false; net.points()];
        for &point in net.held() {
            held[point as usize] = true;
        }
        let (mut inside, mut deepest) = (0.0, None);
        let mut lowest = Vec3::INFINITY;
        for (&rest, share) in self.of.drawn.iter().zip(self.of.rig.shares(*level)) {
            let ways = share.points.iter().zip(&share.weights);
            let at: Vec3 = ways
                .map(|(&point, &weight)| {
                    let part = f32::from(weight) / f32::from(u16::MAX);
                    frames[usize::from(point)].transform_point3(rest) * part
                })
                .sum();
            if at.y < lowest.y {
                lowest = at;
            }
            let ways = share.points.iter().zip(&share.weights);
            let carried = ways.filter(|&(&point, _)| held[usize::from(point)]);
            if carried.map(|(_, &weight)| u32::from(weight)).sum::<u32>() > u32::from(u16::MAX) / 2
            {
                continue;
            }
            for (index, limb) in cloth.limbs().iter().enumerate() {
                let deep = float(limb.touch(vector(at)).deep);
                if deep <= inside {
                    continue;
                }
                let own = float(self.of.limbs[index].touch(vector(rest)).deep);
                let deep = deep - own.max(0.0) * self.unit;
                if deep > inside {
                    (inside, deepest) = (deep, Some(index));
                }
            }
        }
        Some(Hung {
            points: cloth.places().len(),
            stretch: stretch.max(0.0),
            inside,
            limb: deepest.map_or("", |limb| self.of.rig.limbs()[limb].name()),
            lowest,
        })
    }
}

fn share(share: &thrum_asset::animation::ClothShare) -> Share {
    let whole = Number::literal(f32::from(u16::MAX));
    Share {
        points: share.points.map(u32::from),
        weights: share
            .weights
            .map(|weight| Number::literal(f32::from(weight)) / whole),
    }
}

/// How far `at` is inside a limb between `ends`, or under zero, how far outside.
#[must_use]
pub fn depth(ends: [Vec3; 2], radii: [f32; 2], at: Vec3) -> f32 {
    let limb = Limb {
        ends: ends.map(vector),
        radii: radii.map(Number::literal),
    };
    float(limb.touch(vector(at)).deep)
}

/// How a body's place moved in a tick, as the cloth it wears feels it: a turn faster than one in a
/// second carries the cloth along for the rest of it.
#[must_use]
pub fn went(by: Vec3, turned: f32, dt: f32) -> Went {
    let most = std::f32::consts::TAU * dt;
    let beyond = turned - turned.clamp(-most, most);
    Went {
        by: vector(by),
        turned: [beyond.sin(), beyond.cos()].map(Number::literal),
        put: false,
    }
}

/// A body that was put elsewhere, `turned` from the way it stood.
#[must_use]
pub fn put(turned: f32) -> Went {
    Went {
        turned: [turned.sin(), turned.cos()].map(Number::literal),
        put: true,
        ..Went::NOWHERE
    }
}
