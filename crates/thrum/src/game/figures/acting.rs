//! What a figure does besides going, as its screen reads it from the rules' [`Figure`] and its
//! model's clips, and what it holds.
use std::sync::Arc;

use glam::{Mat4, Vec3};
use thrum_animation::acts::{Act, Asked, Ends};
use thrum_animation::{Label, Locomotion};
use thrum_asset::animation::{Clip, SocketRecord};

use thrum_sim3d::Shape;

use crate::{
    Collider3d, Entity, Figure, Model, ModelClip, Num, Transform3d,
    frame::{
        figure::{LookTarget, Seen},
        model::Solid,
        standing::Standing,
    },
    space3d::from_point,
};

/// What one model can do, by the identities that a game's constants have.
#[derive(Clone, Default)]
pub(super) struct Able {
    names: Vec<(String, u128)>,
    clips: Vec<(u128, Arc<Clip>)>,
    stances: Vec<(u128, Label)>,
    sockets: Vec<(u128, SocketRecord)>,
}

impl Able {
    /// What the model `model` can do, whose clips are `clips` in the order of `names`.
    pub(super) fn new(
        model: u128,
        gaits: &Locomotion,
        names: &[(String, u128)],
        clips: &[Arc<Clip>],
    ) -> Self {
        let set = gaits.set();
        let stance = |own: &thrum_asset::animation::StanceRecord| {
            (ModelClip::id(model, own.name()), Label::new(own.name()))
        };
        let socket = |own: &SocketRecord| (ModelClip::id(model, own.name()), *own);
        Self {
            names: names.to_vec(),
            clips: names
                .iter()
                .map(|(_, id)| *id)
                .zip(clips.iter().cloned())
                .collect(),
            stances: set.stances().iter().map(stance).collect(),
            sockets: set.sockets().iter().map(socket).collect(),
        }
    }

    pub(super) fn clip(&self, id: u128) -> Option<&Arc<Clip>> {
        let mut clips = self.clips.iter();
        clips.find(|(own, _)| *own == id).map(|(_, clip)| clip)
    }

    /// Whether they are of one cook.
    pub(super) fn same(&self, other: &Self) -> bool {
        let clips = |able: &Self| able.clips.len();
        clips(self) == clips(other)
            && self.clips.iter().zip(&other.clips).all(|(own, other)| {
                own.0 == other.0
                    && own.1.duration().to_bits() == other.1.duration().to_bits()
                    && own.1.samples() == other.1.samples()
            })
    }

    /// What a clip is called in the model's file.
    pub(super) fn name(&self, id: u128) -> Option<String> {
        let mut names = self.names.iter();
        names
            .find(|(_, own)| *own == id)
            .map(|(name, _)| name.clone())
    }

    fn stance(&self, id: u128) -> Option<Label> {
        let mut stances = self.stances.iter();
        stances
            .find(|(own, _)| *own == id)
            .map(|(_, stance)| *stance)
    }

    pub(super) fn socket(&self, id: u128) -> Option<&SocketRecord> {
        let mut sockets = self.sockets.iter();
        sockets
            .find(|(own, _)| *own == id)
            .map(|(_, socket)| socket)
    }
}

/// A clip that plays at one tick.
#[derive(Clone, Copy)]
struct Acting {
    clip: u128,
    /// Which playing of it this is.
    key: u128,
    seconds: f32,
    rate: f32,
    ends: Ends,
    whole: bool,
    blend: f32,
}

/// What the rules have a figure do at one tick.
#[derive(Clone, Copy, Default)]
pub(super) struct Doing {
    stance: Option<u128>,
    /// The left arm's first.
    arms: [Option<u128>; 2],
    act: Option<Acting>,
    /// In the world.
    look: Option<Vec3>,
    aim: Option<Vec3>,
}

/// What a figure looks or aims at of an entity.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum At {
    /// Its face, or its middle.
    Eyes,
    /// Its chest, or its middle.
    Chest,
}

impl Doing {
    /// What `figure` does with `model` at the tick `clock` of the game's own clock. `place` says
    /// where to look at an entity.
    pub(super) fn read(
        figure: &Figure,
        model: &Model,
        (clock, rate): (u64, u32),
        place: impl Fn(Entity, At) -> Option<Vec3>,
    ) -> Self {
        let does = figure.does();
        let target = |target: LookTarget, at: At| match target.0? {
            Seen::Entity(entity) => place(entity, at),
            Seen::Point(point) => Some(Vec3::from_array(point.f32())),
        };
        // A clip on the model has the whole body, and a moment's does over it.
        let on_model = model.played.map(|played| {
            let playing = played.acting(clock, rate);
            let clip = playing.clip.clip.id;
            Acting {
                clip,
                key: clip.rotate_left(9) ^ u128::from(playing.looping),
                seconds: playing.seconds,
                rate: playing.speed,
                ends: if playing.looping {
                    Ends::Loops
                } else {
                    Ends::Stays
                },
                whole: true,
                blend: playing.blend,
            }
        });
        let own = does.act.filter(|act| !act.over(clock, rate));
        let own = own.map(|act| Acting {
            clip: act.play.clip.clip.id,
            key: act.play.clip.clip.id.rotate_left(9)
                ^ (u128::from(act.since) << 8 | u128::from(2 + u8::from(act.whole))),
            seconds: act.seconds(clock, rate),
            rate: act.play.speed.float(),
            ends: Ends::Leaves,
            whole: act.whole,
            blend: act.play.blend.float(),
        });
        Self {
            stance: does.stance.name.map(|stance| stance.id),
            arms: [does.left_arm, does.right_arm].map(|clip| clip.map(|clip| clip.clip.id)),
            act: own.or(on_model),
            look: target(does.look, At::Eyes),
            aim: target(does.aim, At::Chest),
        }
    }

    pub(super) fn stance(&self, able: &Able) -> Option<Label> {
        able.stance(self.stance?)
    }

    /// The clip that plays.
    pub(super) fn act(&self) -> Option<u128> {
        self.act.map(|act| act.clip)
    }

    /// The clip that has the whole body, which the renderer plays when `able` does not have it.
    pub(super) fn beyond(&self, able: &Able) -> bool {
        self.act
            .is_some_and(|act| act.whole && able.clip(act.clip).is_none())
    }

    /// The same for a body, `back` seconds before this tick, with the places in its model's space.
    pub(super) fn asked(
        &self,
        able: &Able,
        (set, under): (usize, u128),
        to_model: &Mat4,
        back: f32,
    ) -> Asked {
        let inside = |point: Vec3| to_model.transform_point3(point);
        Asked {
            act: self.act.and_then(|act| {
                Some(Act {
                    clip: Arc::clone(able.clip(act.clip)?),
                    key: act.key,
                    seconds: act.seconds - back * act.rate,
                    rate: act.rate,
                    ends: act.ends,
                    whole: act.whole,
                    blend: act.blend,
                })
            }),
            arms: self.arms.map(|clip| able.clip(clip?).cloned()),
            aim: self.aim.map(inside),
            look: self.look.map(inside),
            under,
            set,
        }
    }
}

/// Where somebody looks who looks at an entity: a figure's face or its chest, and the middle of
/// anything else. One that ducks has a lower collider, and is looked at there.
pub(super) fn sight(standing: Standing<'_>, target: Entity, at: At) -> Option<Vec3> {
    let stood = standing.stands::<Transform3d>(target)?;
    let place = Vec3::from_array(stood.position.f32());
    let handle = standing.handle(target)?;
    let collider = standing.read::<Collider3d>(handle);
    let spans = collider.and_then(|collider| {
        let parts = collider.parts().iter();
        parts.map(|part| span(part.placed(stood))).reduce(|a, b| {
            let [low, high] = [a[0].min(b[0]), a[1].max(b[1])];
            [low, high]
        })
    });
    if standing.read::<Figure>(handle).is_none() {
        return Some(spans.map_or(place, |[low, high]| (low + high) * 0.5));
    }
    let asset = standing
        .read::<Model>(handle)
        .and_then(|model| match model.solid {
            Solid::Asset(asset) => Some((asset, model.stretch(asset))),
            _ => None,
        });
    let tall = asset.map(|(asset, by)| (asset.size().y * by.y * stood.scale).float());
    let top = spans.map(|[_, high]| high.y - place.y);
    let tall = tall.into_iter().chain(top).reduce(f32::min)?;
    let share = if at == At::Eyes { 0.93 } else { 0.72 };
    Some(place + Vec3::Y * tall * share)
}

/// The lowest and the highest corner of a shape.
fn span(shape: Shape) -> [Vec3; 2] {
    let at = |point| Vec3::from_array(from_point(point).f32());
    let round = |ends: [Vec3; 2], radius: f32| {
        let [a, b] = ends;
        [a.min(b) - radius, a.max(b) + radius]
    };
    match shape {
        Shape::Sphere { center, radius } => round([at(center); 2], Num(radius).float()),
        Shape::Capsule { ends, radius } => round(ends.map(at), Num(radius).float()),
        Shape::Cuboid { center, half_edges } => {
            let reach = half_edges.map(|edge| at(edge).abs());
            let reach = reach[0] + reach[1] + reach[2];
            [at(center) - reach, at(center) + reach]
        }
        Shape::Hull { .. } => {
            let (low, high) = shape.bounds();
            [at(low), at(high)]
        }
        Shape::Triangle { corners } => {
            let [a, b, c] = corners.map(at);
            [a.min(b).min(c), a.max(b).max(c)]
        }
    }
}
