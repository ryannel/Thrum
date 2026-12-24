//! A part of a model that swings: found by its mesh's name, and cooked into nets, limbs and the
//! shapes it takes on its own idle and gaits.
//!
//! The file says no more than the name, so the rest is found. The cloth is held where it is
//! highest as the model stands, the limbs are what the joints carry of the body, and a point that
//! the file has close to a limb may stay that close.
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_animation::cloth::{Garment, Stands, Worn};
use thrum_asset::ProductBytes;
use thrum_asset::animation::{
    ClothHeld, ClothLevel, ClothLimb, ClothParts, ClothRig, JointTransform, LocomotionParts,
    LoopRecord, LoopRole, Skeleton, Skin, SkinVertex, pack_name,
};

use crate::CookError;

mod net;

use net::Surface;

/// Version of what this finds and makes. It joins the product's key.
pub(crate) const VERSION: u32 = 2;
/// How far apart the points of the coarse and the full net are, in metres, and the most each has:
/// past that a large cloth has them further apart.
const GAPS: [(f32, usize); 2] = [(0.10, 160), (0.06, 400)];
/// How far cloth keeps from a limb, in metres.
const REACH: f32 = 0.02;
/// How far down from its highest place a cloth is held, in metres.
const HELD: f32 = 0.05;
/// A mesh with no vertex this far from every limb lies on the body all over, in metres. The hair of
/// the 3D template's person stands 5 cm off the cone of the head, and the cloak's hem 23 off a leg.
const LIES: f32 = 0.06;
/// The least vertices that a joint has to carry for a limb.
const LEAST_CARRIED: usize = 12;
/// The most limbs a cloth keeps out of: a body whose spine and arms have joints to spare, but not
/// each of its fingers. Every point is held against each of them at every tick: these cost a tenth
/// more than the 19 of the 3D template's person, and sixty would cost a quarter.
const LIMBS: usize = 32;
/// A joint with one child further off than this is a limb as far as that child, in metres.
const LONG: f32 = 0.15;
/// A limb covers this share of the vertices its joint carries. The rest stand out of it.
const COVERED: f32 = 0.92;
/// Ticks in a second of the runs that shape a cloth, and in the time it hangs before it is looked at.
const RATE: f32 = 60.0;
const HANG: usize = 90;

/// The words that name a cloth, each with its fabric.
const NAMES: [(&str, &str); 2] = [("cloak", "WOOL"), ("cape", "WOOL")];

/// The fabric of a mesh of this name, if it is named for cloth.
pub(crate) fn fabric(name: &str) -> Option<&'static str> {
    let words = crate::figure::words(name);
    let plain = |own: &String| {
        own.trim_matches(|letter: char| letter.is_ascii_digit())
            .to_owned()
    };
    let words: Vec<_> = words.iter().map(plain).collect();
    let known = |&(word, _): &(&str, &str)| words.iter().any(|own| own == word);
    NAMES.into_iter().find(known).map(|(_, fabric)| fabric)
}

/// A model that wears cloth.
pub(crate) struct Wearer<'a> {
    pub(crate) skeleton: &'a Skeleton,
    pub(crate) skin: &'a Skin,
    /// The joints' names in the file.
    pub(crate) names: &'a [String],
    /// The cloth that each submesh is part of, by its place in the model's.
    pub(crate) parts: &'a [Option<usize>],
    pub(crate) gaits: &'a LocomotionParts,
    /// Why it cannot walk by them, when it cannot.
    pub(crate) cannot: Option<&'a str>,
}

/// What was made of one part, for whoever asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClothFound {
    /// The part's name in the file.
    pub name: String,
    /// The joint that carries most of what is held.
    pub held_by: String,
    /// Points of the full net and of the coarse one. A part that follows the bones has none.
    pub points: [usize; 2],
    /// Its fabric.
    pub fabric: String,
    /// Why it follows the bones, in whole sentences. A part that swings has none.
    pub left: Option<String>,
}

impl ClothFound {
    /// The part called `name`, which is left to the bones.
    pub(crate) fn left(name: &str, why: String) -> Self {
        Self {
            name: name.to_owned(),
            held_by: String::new(),
            points: [0; 2],
            fabric: fabric(name).unwrap_or_default().to_owned(),
            left: Some(why),
        }
    }

    /// What was made of a part of a model whose joints have these names.
    ///
    /// # Errors
    /// It is no cloth.
    pub(crate) fn new(cloth: &Cloth, names: &[String]) -> Result<Self, CookError> {
        let rig = ClothRig::open(ProductBytes::copy_from(&cloth.product))?;
        let mut carried = vec![0.0_f32; names.len()];
        for held in rig.held() {
            for (&joint, &weight) in held.joints.iter().zip(&held.weights) {
                carried[joint as usize] += weight;
            }
        }
        let most = (0..names.len()).max_by(|&a, &b| carried[a].total_cmp(&carried[b]));
        Ok(Self {
            name: rig.name().to_owned(),
            held_by: most
                .filter(|&joint| carried[joint] > 0.0)
                .map_or_else(String::new, |joint| names[joint].clone()),
            points: [ClothLevel::Full, ClothLevel::Coarse].map(|level| rig.points(level)),
            fabric: rig.fabric().to_owned(),
            left: cloth.left.clone(),
        })
    }
}

/// One cooked part.
pub(crate) struct Cloth {
    pub(crate) product: Vec<u8>,
    /// Why its product has no points and it follows the bones, in whole sentences.
    pub(crate) left: Option<String>,
}

/// Why a cloth of a model that cannot walk is left to the bones, `why` being what is wrong with it.
pub(crate) fn only_a_figure(why: &str) -> String {
    format!("Only a model that walks as a Figure has cloth so far, and this one cannot: {why}.")
}

/// One moment of a gait, as places in the posed model's space.
struct Moment {
    joints: Vec<Mat4>,
}

impl Moment {
    fn stands(&self) -> Stands<'_> {
        Stands {
            joints: &self.joints,
            turned: Mat4::IDENTITY,
            floor: None,
        }
    }
}

impl Wearer<'_> {
    /// `loop` at a share of its cycle.
    fn moment(&self, of: &LoopRecord, phase: f32) -> Moment {
        let count = self.skeleton.joints().len();
        let first = of.first as usize * count;
        let frames = of.frames.max(1) as usize;
        let poses = &self.gaits.poses[first..first + frames * count];
        #[expect(clippy::cast_precision_loss, reason = "a clip has few frames")]
        let cursor = phase.rem_euclid(1.0) * frames as f32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share of a clip's frames"
        )]
        let from = (cursor as usize).min(frames - 1);
        let to = (from + 1) % frames;
        #[expect(clippy::cast_precision_loss, reason = "a clip has few frames")]
        let share = cursor - from as f32;
        let frame: Vec<_> = poses[from * count..][..count]
            .iter()
            .zip(&poses[to * count..][..count])
            .map(|(a, b)| JointTransform {
                translation: Vec3::from(a.translation)
                    .lerp(Vec3::from(b.translation), share)
                    .to_array(),
                rotation: Quat::from_array(a.rotation)
                    .lerp(Quat::from_array(b.rotation), share)
                    .normalize()
                    .to_array(),
                scale: Vec3::from(a.scale)
                    .lerp(Vec3::from(b.scale), share)
                    .to_array(),
            })
            .collect();
        Moment {
            joints: crate::locomotion::globals(self.skeleton.joints(), &frame),
        }
    }

    /// What takes the skin that a joint carries from where it was bound to where `moment` has it.
    fn moved(&self, moment: &Moment, joint: usize) -> Mat4 {
        moment.joints[joint] * Mat4::from_cols_array_2d(&self.skeleton.joints()[joint].inverse_bind)
    }

    fn posed(&self, moment: &Moment, vertex: &SkinVertex) -> Vec3 {
        let ways = vertex.joints.iter().zip(&vertex.weights);
        ways.filter(|&(_, &weight)| weight > 0.0)
            .map(|(&joint, &weight)| {
                self.moved(moment, joint as usize)
                    .transform_point3(Vec3::from(vertex.position))
                    * weight
            })
            .sum()
    }

    /// Cook the part of this place in the model's list, called `name`. One that no net can be made of
    /// follows the bones, as it would under any other name: it never costs a game its model.
    pub(crate) fn cook(&self, part: usize, name: &str) -> Result<Cloth, CookError> {
        let submeshes: Vec<u32> = (0..)
            .zip(self.parts)
            .filter_map(|(index, own)| (*own == Some(part)).then_some(index))
            .collect();
        let bare = ClothParts {
            binding: *self.skeleton.binding().as_bytes(),
            name: name.to_owned(),
            fabric: fabric(name).unwrap_or("WOOL").to_owned(),
            submeshes,
            ..ClothParts::default()
        };
        let mut parts = bare.clone();
        let walks = self.cannot.map_or(Ok(()), |why| Err(only_a_figure(why)));
        let made = walks.and_then(|()| self.fill(&mut parts)).and_then(|()| {
            let no_net = |error: CookError| format!("No net could be made of it: {error}.");
            self.product(&parts).map_err(no_net)
        });
        Ok(match made {
            Ok(product) => Cloth {
                product,
                left: None,
            },
            Err(why) => Cloth {
                product: self.product(&bare)?,
                left: Some(why),
            },
        })
    }

    fn product(&self, parts: &ClothParts) -> Result<Vec<u8>, CookError> {
        let bytes = ClothRig::encode(parts);
        let rig = ClothRig::open(ProductBytes::copy_from(&bytes))?;
        rig.bind(self.skeleton, self.skin)?;
        Ok(bytes)
    }

    /// Find all there is to know of the cloth that `parts` names, or say to its maker why it has to
    /// follow the bones.
    fn fill(&self, parts: &mut ClothParts) -> Result<(), String> {
        let drawn = ClothRig::drawn(self.skin, &parts.submeshes).unwrap_or_default();
        let idle = self.gaits.idle.map(|idle| self.gaits.loops[idle as usize]);
        let (Some(idle), false) = (idle, drawn.is_empty()) else {
            return Err("It has no triangles.".into());
        };
        let vertices = self.skin.vertices();
        let cloth: Vec<_> = drawn.iter().map(|&at| &vertices[at as usize]).collect();
        let stands = self.moment(&idle, 0.0);
        // The skin may be bound in another unit than the posed model's metres.
        let heaviest = (0..4).max_by(|&a, &b| cloth[0].weights[a].total_cmp(&cloth[0].weights[b]));
        let by = self.moved(&stands, cloth[0].joints[heaviest.unwrap_or(0)] as usize);
        parts.scale = by.determinant().abs().cbrt();
        if !(parts.scale.is_finite() && parts.scale > 0.0) {
            return Err("Its bones are scaled to nothing.".into());
        }
        let metre = 1.0 / parts.scale;
        parts.reach = REACH * metre;
        parts.limbs = self.limbs(metre);
        let limbs = self.bound(&parts.limbs);
        // The least way out of the body, for the vertex that is furthest from it.
        let off = |at: Vec3| {
            limbs
                .iter()
                .map(|limb| limb.outside(at))
                .fold(f32::INFINITY, f32::min)
        };
        if cloth
            .iter()
            .all(|vertex| off(Vec3::from(vertex.position)) < LIES * metre)
        {
            return Err("It lies on the body all over.".into());
        }

        let index: std::collections::BTreeMap<u32, usize> =
            drawn.iter().copied().zip(0..).collect();
        let faces: Vec<_> = parts
            .submeshes
            .iter()
            .flat_map(|&submesh| {
                let part = self.skin.submeshes()[submesh as usize];
                let first = part.index_offset as usize;
                &self.skin.indices()[first..first + part.index_count as usize]
            })
            .map(|vertex| index[vertex])
            .collect::<Vec<_>>()
            .as_chunks::<3>()
            .0
            .to_vec();
        let places: Vec<_> = cloth.iter().map(|v| Vec3::from(v.position)).collect();
        let surface = Surface::new(&places, &faces, GAPS[1].0 * metre);
        // The first drawn vertex at each welded place, and how high it is as the model stands.
        let mut first = vec![usize::MAX; surface.places.len()];
        for (vertex, &own) in surface.own.iter().enumerate().rev() {
            first[own] = vertex;
        }
        let heights: Vec<_> = first
            .iter()
            .map(|&vertex| self.posed(&stands, cloth[vertex]).y)
            .collect();
        let mut tops = std::collections::BTreeMap::<usize, usize>::new();
        for (at, &piece) in surface.pieces.iter().enumerate() {
            let top = tops.entry(piece).or_insert(at);
            if heights[at] > heights[*top] {
                *top = at;
            }
        }
        // A net goes on from where the coarser one stopped, so that its first points are the same.
        let mut picked: Vec<_> = tops.values().copied().collect();
        let nets = GAPS.map(|(gap, most)| {
            let mut gap = surface.gap(gap * metre, most);
            let start = picked.clone();
            loop {
                surface.pick(gap, &mut picked);
                if picked.len() <= most || gap > 1e3 * metre {
                    break;
                }
                picked.clone_from(&start);
                gap *= 1.1;
            }
            let held: Vec<_> = picked
                .iter()
                .map(|&at| heights[at] > heights[tops[&surface.pieces[at]]] - HELD)
                .collect();
            surface.net(&picked, &held)
        });
        if picked.len() > GAPS[1].1 {
            return Err(format!(
                "It is {} pieces that do not hang together. Join them into one sheet.",
                tops.len()
            ));
        }
        parts.nets = nets;
        parts.rest = picked
            .iter()
            .map(|&at| surface.places[at].to_array())
            .collect();
        parts.vertices = picked
            .iter()
            .filter_map(|&at| u32::try_from(first[at]).ok())
            .collect();
        parts.held = (0..)
            .zip(&picked)
            .filter(|&(_, &at)| heights[at] > heights[tops[&surface.pieces[at]]] - HELD)
            .map(|(point, &at)| self.held(point, cloth[first[at]]))
            .collect();
        if parts.held.len() == picked.len() {
            return Err("All of it is within 5 cm of its top, where it is held.".into());
        }
        parts.room = limbs
            .iter()
            .flat_map(|limb| {
                let places = picked.iter().map(|&at| surface.places[at]);
                places.map(|at| (parts.reach - limb.outside(at)).max(0.0))
            })
            .collect();
        self.shapes(parts, &idle, |point, moment| {
            self.posed(moment, cloth[first[picked[point]]])
        })
    }

    fn held(&self, point: u32, vertex: &SkinVertex) -> ClothHeld {
        ClothHeld {
            point,
            joints: vertex.joints,
            weights: vertex.weights,
            places: vertex.joints.map(|joint| {
                let bind = &self.skeleton.joints()[joint as usize].inverse_bind;
                Mat4::from_cols_array_2d(bind)
                    .transform_point3(Vec3::from(vertex.position))
                    .to_array()
            }),
        }
    }

    /// Hang the coarse net on the idle, and then run it on the spot in the wind of each gait.
    fn shapes(
        &self,
        parts: &mut ClothParts,
        idle: &LoopRecord,
        posed: impl Fn(usize, &Moment) -> Vec3,
    ) -> Result<(), String> {
        let count = parts.nets[0].points;
        let gaits: Vec<_> = self
            .gaits
            .loops
            .iter()
            .filter(|of| of.role() == LoopRole::Travel)
            .collect();
        parts.gaits = std::iter::once(idle)
            .chain(gaits.iter().copied())
            .map(|of| of.name().to_owned())
            .collect();
        parts.shapes = vec![[0.0; 3]; count * parts.gaits.len()];
        let no_net =
            |error: &dyn std::fmt::Display| format!("No net could be made of it: {error}.");
        let rig = ClothRig::open(ProductBytes::copy_from(&ClothRig::encode(parts)))
            .and_then(|rig| Garment::new(rig, self.skeleton, self.skin))
            .map_err(|error| no_net(&error))?;
        let mut worn = Worn::new(&Arc::new(rig), 1.0).map_err(|error| no_net(&error))?;
        let forward = Vec3::from(self.gaits.forward.unwrap_or([0.0, 0.0, 1.0]));
        let dt = 1.0 / RATE;
        let mut shapes = Vec::with_capacity(parts.shapes.len());
        for of in std::iter::once(idle).chain(gaits) {
            let goes = of.role() == LoopRole::Travel;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a clip lasts seconds"
            )]
            let cycle = if goes {
                (of.duration * RATE).ceil().max(1.0) as usize
            } else {
                1
            };
            let wind = if goes {
                -forward * of.own_speed()
            } else {
                Vec3::ZERO
            };
            let start = self.moment(of, 0.0);
            let places: Vec<_> = (0..count).map(|point| posed(point, &start)).collect();
            worn.hang(ClothLevel::Coarse, &places, Vec3::ZERO, start.stands());
            let mut sums = vec![Vec3::ZERO; count];
            // Whole cycles until it has streamed for as long as it hangs, and one to look at.
            let before = HANG.div_ceil(cycle) * cycle;
            for tick in 1..=before + cycle {
                #[expect(clippy::cast_precision_loss, reason = "a few seconds of ticks")]
                let phase = if goes {
                    tick as f32 / cycle as f32
                } else {
                    0.0
                };
                let moment = self.moment(of, phase);
                worn.step(
                    thrum_animation::cloth::went(Vec3::ZERO, 0.0, dt),
                    moment.stands(),
                    wind,
                    dt,
                );
                if tick > before {
                    for (sum, at) in sums.iter_mut().zip(worn.places()) {
                        *sum += at;
                    }
                }
            }
            if !worn.swings() {
                return Err(format!("It cannot hang on the clip {}.", of.name()));
            }
            #[expect(clippy::cast_precision_loss, reason = "a cycle is few ticks")]
            let share = 1.0 / cycle as f32;
            shapes.extend(sums.into_iter().map(|sum| (sum * share).to_array()));
        }
        parts.shapes = shapes;
        Ok(())
    }

    /// The limbs as the skin was bound.
    fn bound(&self, limbs: &[ClothLimb]) -> Vec<Cone> {
        let place = |limb: &ClothLimb, end: usize| {
            let bind = &self.skeleton.joints()[limb.joint as usize].inverse_bind;
            Mat4::from_cols_array_2d(bind)
                .inverse()
                .transform_point3(Vec3::from(limb.ends[end]))
        };
        limbs
            .iter()
            .map(|limb| Cone {
                ends: [place(limb, 0), place(limb, 1)],
                radii: limb.radii,
            })
            .collect()
    }

    /// The vertices that each joint carries most, without those of cloth, for at most [`LIMBS`]
    /// joints with enough of them for a limb. A hand has fingers in many files, and a head a jaw
    /// and hair: the smallest limbs are taken as part of the one they hang from until so few are
    /// left.
    fn carried(&self) -> Vec<Vec<Vec3>> {
        let joints = self.skeleton.joints();
        let mut carried = vec![Vec::<Vec3>::new(); joints.len()];
        let mut seen = vec![false; self.skin.vertices().len()];
        for (submesh, part) in self.skin.submeshes().iter().zip(self.parts) {
            if part.is_some() {
                continue;
            }
            let first = submesh.index_offset as usize;
            for &vertex in &self.skin.indices()[first..first + submesh.index_count as usize] {
                if std::mem::replace(&mut seen[vertex as usize], true) {
                    continue;
                }
                let vertex = &self.skin.vertices()[vertex as usize];
                // The first of several that carry it as much.
                let most = (0..4)
                    .rev()
                    .max_by(|&a, &b| vertex.weights[a].total_cmp(&vertex.weights[b]));
                let joint = vertex.joints[most.unwrap_or(0)] as usize;
                carried[joint].push(Vec3::from(vertex.position));
            }
        }
        let size = |skin: &[Vec3]| {
            let low = skin.iter().copied().fold(Vec3::INFINITY, Vec3::min);
            let high = skin.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
            low.distance(high)
        };
        loop {
            let limb = |joint: usize| carried.get(joint).is_some_and(|skin| is_limb(skin));
            let limbs: Vec<_> = (0..joints.len()).filter(|&joint| limb(joint)).collect();
            if limbs.len() <= LIMBS {
                return carried;
            }
            let sizes = limbs.iter().map(|&joint| (joint, size(&carried[joint])));
            let Some((least, _)) = sizes.min_by(|a, b| a.1.total_cmp(&b.1)) else {
                return carried;
            };
            let above = |joint: usize| joints.get(joint).map(|joint| joint.parent as usize);
            let from =
                std::iter::successors(above(least), |&joint| above(joint)).find(|&at| limb(at));
            let skin = std::mem::take(&mut carried[least]);
            // One that hangs from nothing with skin goes, as nothing takes it along.
            if let Some(from) = from {
                carried[from].extend(skin);
            }
        }
    }

    /// A round cone for each joint that carries enough skin, over what it carries.
    fn limbs(&self, metre: f32) -> Vec<ClothLimb> {
        let joints = self.skeleton.joints();
        let binds: Vec<_> = joints
            .iter()
            .map(|joint| Mat4::from_cols_array_2d(&joint.inverse_bind).inverse())
            .collect();
        let place = |joint: usize| binds[joint].w_axis.truncate();
        let below = |joint: usize| {
            (1..joints.len()).filter(move |&other| joints[other].parent as usize == joint)
        };
        let mut limbs = Vec::new();
        for (joint, skin) in self.carried().iter().enumerate() {
            if !is_limb(skin) {
                continue;
            }
            let mut children = below(joint);
            let only = children.next().filter(|_| children.next().is_none());
            let next = only.filter(|&next| place(next).distance(place(joint)) > LONG * metre);
            // To the next joint, or a bent knee is bare.
            let cone = match next {
                Some(next) => Cone::between([place(joint), place(next)], skin),
                None => Cone::along(place(joint), skin),
            };
            let bind = Mat4::from_cols_array_2d(&joints[joint].inverse_bind);
            let name = crate::figure::title(&self.names[joint]);
            limbs.push(ClothLimb {
                name: pack_name(&name).unwrap_or_default(),
                joint: u32::try_from(joint).unwrap_or(0),
                ends: cone.ends.map(|end| bind.transform_point3(end).to_array()),
                radii: cone.radii,
            });
        }
        limbs
    }
}

/// Whether what a joint carries is enough for a limb.
fn is_limb(skin: &[Vec3]) -> bool {
    skin.len() >= LEAST_CARRIED
}

/// A limb where the skin was bound.
#[derive(Clone, Copy, Debug)]
struct Cone {
    ends: [Vec3; 2],
    radii: [f32; 2],
}

/// The radius that covers most of the points of `from` whose share of the way is in `part`.
fn cover(from: &[(f32, f32)], part: std::ops::Range<f32>) -> Option<f32> {
    let mut radii: Vec<_> = from
        .iter()
        .filter(|(along, _)| part.contains(along))
        .map(|&(_, out)| out)
        .collect();
    radii.sort_by(f32::total_cmp);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a share of a count"
    )]
    let at = (radii.len() as f32 * COVERED) as usize;
    radii.get(at).or(radii.last()).copied()
}

impl Cone {
    /// How far each of `skin` is along the way from the first of `ends` to the second, as a share of
    /// it, and out of it.
    fn spread([from, to]: [Vec3; 2], skin: &[Vec3]) -> Vec<(f32, f32)> {
        let way = to - from;
        let square = way.length_squared().max(f32::MIN_POSITIVE);
        skin.iter()
            .map(|&at| {
                let along = (at - from).dot(way) / square;
                (along, (at - from - way * along).length())
            })
            .collect()
    }

    fn between(ends: [Vec3; 2], skin: &[Vec3]) -> Self {
        let spread = Self::spread(ends, skin);
        let near = cover(&spread, -0.2..0.5);
        let far = cover(&spread, 0.5..1.2);
        let thin = near.or(far).unwrap_or(0.0);
        Self {
            ends,
            radii: [near.unwrap_or(thin), far.unwrap_or(thin)],
        }
    }

    /// Along the long way of `skin`, which hangs from a joint at `joint`.
    fn along(joint: Vec3, skin: &[Vec3]) -> Self {
        #[expect(clippy::cast_precision_loss, reason = "a mesh's vertices are few")]
        let middle = skin.iter().sum::<Vec3>() / skin.len() as f32;
        let mut way = (middle - joint).normalize_or(Vec3::Y);
        // The largest way of its spread, by powers.
        for _ in 0..16 {
            let next: Vec3 = skin
                .iter()
                .map(|&at| (at - middle) * (at - middle).dot(way))
                .sum();
            way = next.normalize_or(way);
        }
        let along = |at: &Vec3| (*at - middle).dot(way);
        let low = skin.iter().map(along).fold(f32::INFINITY, f32::min);
        let high = skin.iter().map(along).fold(f32::NEG_INFINITY, f32::max);
        let spread = Self::spread([middle + way * low, middle + way * high], skin);
        let near = cover(&spread, -0.01..0.5).unwrap_or(0.0);
        let far = cover(&spread, 0.5..1.01).unwrap_or(0.0);
        // The round ends reach as far as the skin does.
        let (from, to) = (low + near * 0.8, high - far * 0.8);
        let (from, to) = if from > to {
            (f32::midpoint(low, high), f32::midpoint(low, high))
        } else {
            (from, to)
        };
        Self {
            ends: [middle + way * from, middle + way * to],
            radii: [near, far],
        }
    }

    /// How far outside it `at` is. Under zero, it is that far inside.
    fn outside(&self, at: Vec3) -> f32 {
        -thrum_animation::cloth::depth(self.ends, self.radii, at)
    }
}

#[cfg(test)]
mod tests;
