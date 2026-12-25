//! What a body does things with, found by the names of its joints and by its shape: the hands and
//! the head, the neck that looks round, and the limbs that it falls with.

use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{
    Arm, LimbKind, LimbRecord, LocomotionParts, MAX_LIMBS, SkinVertex, SocketRecord, pack_name,
};

use super::{above, file::FigureFile, named, spine};
use crate::CookError;
use crate::locomotion::{Skeleton, SourceBend};

/// How far a neck and a head turn together, in radians: 70 degrees.
const LOOKS: f32 = 1.22;
/// The middle of a hand is this share of the forearm from the wrist.
const PALM: f32 = 0.3;
/// The names that a game's catalog has the hands and the head by.
const HANDS: [&str; 2] = ["LEFT_HAND", "RIGHT_HAND"];
const HEAD: &str = "HEAD";
/// How thick a limb is without a skin, and the most and the least with one, in its own length.
const THICK: f32 = 0.22;
const THICKEST: f32 = 0.6;
const THINNEST: f32 = 0.08;

/// The arms by the names of their hands: the upper arm, the forearm and the hand, the left one
/// first. None unless there are two. `stood` is where the joints are as it stands, facing `front`.
pub(super) fn arms(skeleton: &Skeleton, stood: &[Mat4], front: Vec3) -> Vec<[usize; 3]> {
    let hand = |joint: usize| named(skeleton, joint, &["hand", "wrist"]);
    let chain = |joint: usize| {
        let forearm = above(skeleton, joint).filter(|&up| !hand(up))?;
        // A finger's name can hold its hand's.
        let mut up = above(skeleton, forearm);
        let upper = up?;
        while let Some(joint) = up {
            if hand(joint) {
                return None;
            }
            up = above(skeleton, joint);
        }
        Some([upper, forearm, joint])
    };
    let mut arms: Vec<_> = (1..skeleton.joints.len())
        .filter(|&joint| hand(joint))
        .filter_map(chain)
        .collect();
    let left = Vec3::Y.cross(front);
    let to = |arm: &[usize; 3]| stood[arm[0]].w_axis.truncate().dot(left);
    arms.sort_by(|a, b| to(b).total_cmp(&to(a)));
    if arms.len() != 2 {
        arms.clear();
    }
    arms
}

/// The joints that the head turns by, with how much of the way each takes.
pub(super) fn look(skeleton: &Skeleton) -> Vec<SourceBend> {
    let spine = spine(skeleton);
    let chain: Vec<usize> = spine
        .into_iter()
        .filter(|&joint| named(skeleton, joint, &["neck", "head"]))
        .collect();
    let one = |joint: usize, share: f32| SourceBend {
        joint: skeleton.names[joint].clone(),
        share,
        limit: (LOOKS * share).min(1.5),
    };
    // The head takes the half of it, and the neck the rest.
    match chain.split_last() {
        None => Vec::new(),
        Some((&head, [])) => vec![one(head, 1.0)],
        Some((&head, neck)) => {
            let each = 0.5 / neck.len() as f32;
            let neck = neck.iter().map(|&joint| one(joint, each));
            neck.chain([one(head, 0.5)]).collect()
        }
    }
}

/// A body as it stands.
pub(super) struct Standing<'a> {
    pub(super) skeleton: &'a Skeleton,
    pub(super) skin: &'a [SkinVertex],
    /// Where each joint is.
    pub(super) stood: &'a [Mat4],
    /// Where each is at rest, which is how a hand's thumb is found.
    pub(super) rest: &'a [Mat4],
    pub(super) front: Vec3,
    pub(super) legs: &'a [[usize; 3]],
}

impl Standing<'_> {
    fn place(&self, joint: usize) -> Vec3 {
        self.stood[joint].w_axis.truncate()
    }

    /// The turn from the file's axes to an entity's, which faces `-z`.
    fn turned(&self) -> Quat {
        let [x, _, z] = self.front.to_array();
        Quat::from_rotation_y(-(-x).atan2(-z))
    }

    /// Whether `joint` is `over` or hangs from it.
    fn hangs(&self, joint: usize, over: usize) -> bool {
        let mut joint = Some(joint);
        while let Some(here) = joint {
            if here == over {
                return true;
            }
            joint = above(self.skeleton, here);
        }
        false
    }

    /// The lowest joint that all of these hang from.
    fn carrier(&self, joints: &[usize]) -> Option<usize> {
        let mut up = above(self.skeleton, *joints.first()?);
        while let Some(here) = up {
            if joints.iter().all(|&joint| self.hangs(joint, here)) {
                return Some(here);
            }
            up = above(self.skeleton, here);
        }
        None
    }

    /// Where the vertices are that follow a joint of `own` most.
    fn vertices(&self, own: impl Fn(usize) -> bool) -> Vec<Vec3> {
        let joints = &self.skeleton.joints;
        let mut found = Vec::new();
        for vertex in self.skin {
            let strongest = (0..4).max_by(|a, b| vertex.weights[*a].total_cmp(&vertex.weights[*b]));
            let joint = vertex.joints[strongest.unwrap_or(0)] as usize;
            if own(joint) {
                let bind = Mat4::from_cols_array_2d(&joints[joint].inverse_bind);
                let at = bind.transform_point3(Vec3::from(vertex.position));
                found.push(self.stood[joint].transform_point3(at));
            }
        }
        found
    }

    /// The head: the last joint of the spine that is named for one.
    fn head(&self) -> Option<usize> {
        let spine = spine(self.skeleton);
        let named = |joint: &&usize| named(self.skeleton, **joint, &["head"]);
        spine.iter().rfind(named).copied()
    }

    /// The middle of the head, and how large it is from there.
    fn face(&self, head: usize) -> (Vec3, f32) {
        let own = self.vertices(|joint| self.hangs(joint, head));
        if own.is_empty() {
            let up = above(self.skeleton, head).map_or(0.1, |neck| {
                self.place(head).distance(self.place(neck)).max(1e-3)
            });
            return (self.place(head) + Vec3::Y * up, up);
        }
        let low = own.iter().copied().fold(Vec3::INFINITY, Vec3::min);
        let high = own.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
        let size = high - low;
        (0.5 * (low + high), 0.25 * (size.x + size.y).max(size.z))
    }

    /// A socket called `name` at the world's `at`, turned as `turn`, on `joint`.
    fn socket(&self, name: &str, joint: usize, at: Vec3, turn: Quat) -> SocketRecord {
        let (_, own, _) = self.stood[joint].to_scale_rotation_translation();
        let entity = self.turned();
        SocketRecord {
            name: pack_name(name).unwrap_or_default(),
            joint: u32::try_from(joint).unwrap_or(0),
            at: self.stood[joint].inverse().transform_point3(at).to_array(),
            turn: (own.inverse() * turn).normalize().to_array(),
            stands: (entity * at).to_array(),
            stands_turn: (entity * turn).normalize().to_array(),
        }
    }

    /// The frame of a hand: `-z` along its fingers and `y` towards the thumb.
    fn palm(&self, name: &str, [_, forearm, hand]: [usize; 3]) -> SocketRecord {
        let long = self.place(forearm).distance(self.place(hand));
        // At rest a palm looks down or at the thigh, and either way the thumb points ahead.
        let rest = |joint: usize| self.rest[joint].w_axis.truncate();
        let below = |joint: &usize| above(self.skeleton, *joint) == Some(hand);
        let thumb = |joint: usize| named(self.skeleton, joint, &["thumb"]);
        let fingers: Vec<usize> = (1..self.stood.len()).filter(below).collect();
        let others = fingers.iter().filter(|&&joint| !thumb(joint));
        let others: Vec<Vec3> = others.map(|&joint| rest(joint)).collect();
        let along = if others.is_empty() {
            rest(hand) - rest(forearm)
        } else {
            others.iter().sum::<Vec3>() / others.len() as f32 - rest(hand)
        };
        let along = along.normalize_or(Vec3::NEG_Y);
        let thumb = fingers.iter().find(|&&joint| thumb(joint));
        let thumb = thumb.map_or(self.front, |&joint| rest(joint) - rest(hand));
        let up = thumb.reject_from_normalized(along);
        let up = up.normalize_or(along.any_orthonormal_vector());
        let turn = Quat::from_mat3(&glam::Mat3::from_cols(up.cross(-along), up, -along));
        // From the hand at rest to the hand as it stands.
        let turned = |all: &[Mat4]| all[hand].to_scale_rotation_translation().1;
        let turn = turned(self.stood) * turned(self.rest).inverse() * turn;
        let at = self.place(hand) - turn * Vec3::Z * long * PALM;
        self.socket(name, hand, at, turn)
    }

    /// The limbs it falls with. None for a body without a head or whose legs hang from nothing.
    fn limbs(&self, arms: &[[usize; 3]]) -> Vec<LimbRecord> {
        self.bars(arms).unwrap_or_default()
    }

    fn bars(&self, arms: &[[usize; 3]]) -> Option<Vec<LimbRecord>> {
        let ahead = |leg: &[usize; 3]| self.place(leg[0]).dot(self.front);
        let middle = self.legs.iter().map(ahead).sum::<f32>() / self.legs.len() as f32;
        // On four legs the hind ones hang from the hips and the others from the chest.
        let hind = |leg: &[usize; 3]| self.legs.len() == 2 || ahead(leg) <= middle;
        let of = |hind_ones: bool| -> Vec<usize> {
            let own = self.legs.iter().filter(|leg| hind(leg) == hind_ones);
            own.map(|leg| leg[0]).collect()
        };
        let (hind_tops, fore_tops) = (of(true), of(false));
        let hips = self.carrier(&hind_tops)?;
        let head = self.head()?;
        let shoulders: Vec<usize> = if arms.is_empty() {
            fore_tops
        } else {
            arms.iter().map(|arm| arm[0]).collect()
        };
        let mut upper = shoulders;
        upper.push(head);
        let chest = self.carrier(&upper).filter(|&chest| chest != hips);
        let mut limbs = Bars {
            body: self,
            made: Vec::new(),
        };
        let tops: Vec<Vec3> = hind_tops.iter().map(|&top| self.place(top)).collect();
        let (first, last) = (tops[0], tops[tops.len() - 1]);
        let half = 0.5 * (last - first);
        let between = 0.5 * (first + last);
        // A bar from hip to hip.
        limbs.add(
            (hips, LimbKind::Hips, 0),
            (between - 0.6 * half, between + 0.6 * half),
        );
        let neck = self.chain(chest.unwrap_or(hips), head);
        let mut trunk = 0;
        if let Some(chest) = chest {
            let below = self.chain(hips, chest);
            if let Some(&belly) = below.first() {
                let ends = (self.place(belly), self.place(chest));
                trunk = limbs.add((belly, LimbKind::Belly, trunk), ends);
            }
            let top = neck.first().copied().unwrap_or(head);
            let ends = (self.place(chest), self.place(top));
            trunk = limbs.add((chest, LimbKind::Chest, trunk), ends);
        }
        let first = neck.first().copied().unwrap_or(head);
        let (face, _) = self.face(head);
        limbs.add((first, LimbKind::Head, trunk), (self.place(first), face));
        for arm in arms {
            let [upper, forearm, hand] = arm.map(|joint| self.place(joint));
            let own = limbs.add((arm[0], LimbKind::UpperArm, trunk), (upper, forearm));
            let palm = hand + (hand - forearm) * PALM;
            limbs.add((arm[1], LimbKind::Forearm, own), (forearm, palm));
        }
        for leg in self.legs {
            let [thigh, shin, foot] = leg.map(|joint| self.place(joint));
            let from = if hind(leg) { 0 } else { trunk };
            let own = limbs.add((leg[0], LimbKind::Thigh, from), (thigh, shin));
            limbs.add((leg[1], LimbKind::Shin, own), (shin, foot));
        }
        (limbs.made.len() <= MAX_LIMBS).then(|| limbs.finished())
    }

    /// The joints under `top` on the way to `end`, from the highest, without either.
    fn chain(&self, top: usize, end: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut up = above(self.skeleton, end);
        while let Some(here) = up.filter(|&here| here != top) {
            chain.push(here);
            up = above(self.skeleton, here);
        }
        chain.reverse();
        chain
    }
}

/// The limbs so far, in the file's own axes.
struct Bars<'a, 'b> {
    body: &'a Standing<'b>,
    made: Vec<LimbRecord>,
}

impl Bars<'_, '_> {
    fn add(
        &mut self,
        (joint, kind, above): (usize, LimbKind, u32),
        (from, to): (Vec3, Vec3),
    ) -> u32 {
        self.made.push(LimbRecord {
            joint: u32::try_from(joint).unwrap_or(0),
            kind: kind as u32,
            above,
            from: from.to_array(),
            to: to.to_array(),
            radius: 0.0,
        });
        u32::try_from(self.made.len() - 1).unwrap_or(0)
    }

    /// The limbs as thick as their skin is, in an entity's axes.
    fn finished(mut self) -> Vec<LimbRecord> {
        let body = self.body;
        let joints: Vec<usize> = self.made.iter().map(|limb| limb.joint as usize).collect();
        // The limb that each joint goes with: its own or the nearest above.
        let own = |joint: usize| {
            let mut here = Some(joint);
            while let Some(joint) = here {
                if let Some(limb) = joints.iter().position(|&own| own == joint) {
                    return Some(limb);
                }
                here = above(body.skeleton, joint);
            }
            None
        };
        let entity = body.turned();
        for (index, limb) in self.made.iter_mut().enumerate() {
            let (from, to) = (Vec3::from(limb.from), Vec3::from(limb.to));
            let long = from.distance(to).max(1e-3);
            let mut away: Vec<f32> = body
                .vertices(|joint| own(joint) == Some(index))
                .iter()
                .map(|&at| {
                    let along = ((at - from).dot(to - from) / (long * long)).clamp(0.0, 1.0);
                    at.distance(from + (to - from) * along)
                })
                .collect();
            away.sort_by(f32::total_cmp);
            let skin = away.get(away.len() / 2).copied();
            let radius = skin.unwrap_or(THICK * long);
            // A trunk or a head is as thick as it is long, and a leg is not.
            let most = match LimbKind::stored(limb.kind) {
                Some(LimbKind::Hips | LimbKind::Belly | LimbKind::Chest | LimbKind::Head) => {
                    2.0 * THICKEST
                }
                _ => THICKEST * 0.5,
            };
            limb.radius = radius.clamp(THINNEST * long, most * long);
            limb.from = (entity * from).to_array();
            limb.to = (entity * to).to_array();
        }
        self.made
    }
}

/// Fill in what `body` does things with, and the places that `file` names.
///
/// # Errors
/// The file names a joint that the model does not have.
pub(super) fn fit(
    body: &Standing<'_>,
    file: Option<&FigureFile>,
    set: &mut LocomotionParts,
) -> Result<(), CookError> {
    let arms = arms(body.skeleton, body.stood, body.front);
    for (side, arm) in arms.iter().enumerate() {
        // The highest joint that hangs only this arm from what carries both.
        let both = body.carrier(&[arms[0][0], arms[1][0]]);
        let mut from = arm[0];
        while let Some(up) = above(body.skeleton, from).filter(|&up| Some(up) != both) {
            from = up;
        }
        let stored = |joint: usize| u32::try_from(joint).unwrap_or(0);
        set.arms.push(Arm {
            joints: arm.map(stored),
            from: stored(from),
            side: stored(side),
        });
        set.sockets.push(body.palm(HANDS[side], *arm));
    }
    // Everything else stands as the body does.
    let ahead = body.turned().inverse();
    if let Some(head) = body.head() {
        let (face, _) = body.face(head);
        set.sockets.push(body.socket(HEAD, head, face, ahead));
    }
    for (name, joint) in file.iter().flat_map(|file| &file.sockets) {
        let found = body.skeleton.names.iter().position(|own| own == joint);
        let found = found.ok_or_else(|| {
            CookError::Source(format!(
                "its socket {name:?} is on joint {joint:?}, and the model has no such joint"
            ))
        })?;
        let at = body.place(found);
        let socket = body.socket(name, found, at, ahead);
        set.sockets.retain(|known| known.name != socket.name);
        set.sockets.push(socket);
    }
    set.limbs = body.limbs(&arms);
    Ok(())
}
