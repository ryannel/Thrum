//! People who fall: limbs on joints instead of one body, driven by [`step`](super::step).
//!
//! The component keeps its model's limbs, and while it is down where each of them is, as
//! [`Body3d`](crate::Body3d) keeps its body. So a save, a rewind and a late joiner have all of it. The limbs are
//! `thrum-dynamics3d`'s, and to the rest of a world whoever they are of is one entity.
use thrum_core::{
    StableId,
    profile::{Number as N, StateDecode, StateEncode},
};
use thrum_dynamics3d::{
    BodyEntry, JointEntry, Vector3,
    limbs::{self, Limb, LimbKind, LimbState, MOST_LIMBS},
};

use super::{Joints, Rows, STEP3D_NAME, from_point, point, refused, rotation_of, turn_of};
use crate::{
    Data, Entity, Family, Level3d, Model, Num, Rot3, Seconds, Transform3d, Vec3,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    frame::model::{ModelClip, Name, Solid},
    num, vec3,
};

/// The limbs that a model falls with, as the asset catalog has them for each model with legs and a
/// head. [`Ragdoll::new`] takes them.
///
/// ```
/// use thrum::prelude::*;
/// const LIMBS: Limbs = Limbs::new("post", &[
///     [0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 1.0, 0.0, 0.12],
///     [3.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.7, 0.0, 0.1],
/// ]);
/// let _ = Ragdoll::new(LIMBS);
/// ```
#[derive(Clone, Copy, PartialEq)]
pub struct Limbs {
    pub(crate) name: Name,
    count: u8,
    all: [Limb; MOST_LIMBS],
}

impl Limbs {
    /// Name a model's limbs. The catalog writes this: for each what it is, the one it hangs from,
    /// both its ends in metres from the ground under a model that stands, and how thick it is.
    ///
    /// ```
    /// const HIPS: thrum::Limbs =
    ///     thrum::Limbs::new("post", &[[0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 1.0, 0.0, 0.12]]);
    /// ```
    ///
    /// # Panics
    /// Something other than the catalog wrote it, and it is no body's.
    pub const fn new(model: &'static str, limbs: &[[f32; 9]]) -> Self {
        assert!(!limbs.is_empty() && limbs.len() <= MOST_LIMBS);
        let mut all = [Limb::NONE; MOST_LIMBS];
        let mut at = 0;
        while at < limbs.len() {
            let [kind, above, ax, ay, az, bx, by, bz, radius] = limbs[at];
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the catalog writes small whole numbers"
            )]
            let (kind, above) = (LimbKind::numbered(kind as u8), above as u8);
            let Some(kind) = kind else {
                panic!("a limb of no known kind");
            };
            assert!(at == 0 || (above as usize) < at);
            all[at] = Limb {
                kind,
                above,
                from: Vector3::new(N::literal(ax), N::literal(ay), N::literal(az)),
                to: Vector3::new(N::literal(bx), N::literal(by), N::literal(bz)),
                radius: N::literal(radius),
            };
            at += 1;
        }
        #[expect(clippy::cast_possible_truncation, reason = "at most sixteen")]
        let count = limbs.len() as u8;
        Self {
            name: Name {
                id: ModelClip::id(schema_id(model, &[]), "LIMBS"),
                label: Some("LIMBS"),
            },
            count,
            all,
        }
    }

    pub(crate) fn all(&self) -> &[Limb] {
        &self.all[..usize::from(self.count)]
    }
}

/// What a [`Ragdoll`] is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Up,
    Down,
    /// It gets up from its back, or else from its front.
    Rises {
        back: bool,
    },
}

/// What rules asked of it since the last step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Asked {
    fall: Option<Vec3>,
    /// The sum of the pushes, and where the last was.
    push: Option<[Vec3; 2]>,
    rise: bool,
}

/// A body that can fall: while it is down its limbs are the physics step's, and else the entity is
/// as its rules have it.
///
/// Give it to an entity with a [`Figure`](crate::Figure), with the limbs from its model's module of
/// the asset catalog. [`fall`](Self::fall) lets it go at the speed it had, [`push`](Self::push)
/// strikes it, and [`rise`](Self::rise) has it get up from however it lies. From one to the other
/// its picture never jumps. While it is not [up](Self::is_up) the entity's `Transform3d` is the
/// ground under its hips, which `physics3d::step` writes, so leave its walking be. A `Body3d` that
/// it has is out of the world meanwhile, and comes back at rest where it stands once it is up.
///
/// ```
/// use thrum::prelude::*;
/// # const PERSON: ModelAsset = ModelAsset::new("person", [-0.4, 0.0, -0.2], [0.4, 1.8, 0.2]);
/// # const LIMBS: Limbs = Limbs::new("person", &[[0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 1.0, 0.0, 0.12]]);
/// #[derive(Component)] struct Walks(Vec3);
/// #[derive(Event)] struct Blow { who: Entity, at: Vec3, push: Vec3 }
/// fn guard() -> impl Spawn {
///     (Transform3d::ORIGIN, Model::new(PERSON), Figure::new(), Ragdoll::new(LIMBS), Walks(Vec3::ZERO))
/// }
/// fn struck(blows: Events<Blow>, mut guards: Query<(&Walks, &mut Ragdoll)>) {
///     for blow in blows.read() {
///         if let Some((walks, body)) = guards.get_mut(blow.who) {
///             body.fall(walks.0);
///             body.push(blow.at, blow.push);
///         }
///     }
/// }
/// fn come_round(mut guards: Query<&mut Ragdoll>) {
///     for body in &mut guards {
///         if body.is_still() { body.rise(); }
///     }
/// }
/// ```
#[derive(Clone, Copy, PartialEq)]
pub struct Ragdoll {
    limbs: Limbs,
    /// How soon its muscles have let go, in seconds.
    limp: Num,
    asked: Asked,
    phase: Phase,
    /// How long it has been down, or has been getting up.
    seconds: Num,
    /// How many times as large as its limbs it fell.
    scale: Num,
    states: [LimbState; MOST_LIMBS],
}

/// How long its muscles take to let go.
const FADES: N = N::literal(0.4);
/// How long it takes to get up.
const RISES: Seconds = Seconds::lit(2.4);
/// Where it stands up from its back, ahead of where its hips were, in the length of its legs.
const AHEAD: N = N::literal(0.35);

impl Ragdoll {
    /// How long one takes to get up.
    /// ```
    /// assert!(thrum::Ragdoll::RISE > thrum::Seconds::ZERO);
    /// ```
    pub const RISE: Seconds = RISES;

    /// One that is up, with its model's limbs from the asset catalog.
    /// ```
    /// use thrum::prelude::*;
    /// # const LIMBS: Limbs = Limbs::new("person", &[[0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 1.0, 0.0, 0.12]]);
    /// assert!(Ragdoll::new(LIMBS).is_up());
    /// ```
    #[must_use]
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "a game gives it the constant of its catalog"
    )]
    pub fn new(limbs: Limbs) -> Self {
        Self {
            limbs,
            limp: num(0.5),
            asked: Asked::default(),
            phase: Phase::Up,
            seconds: Num::ZERO,
            scale: Num::ONE,
            states: [LimbState::default(); MOST_LIMBS],
        }
    }

    /// How long its muscles go on after it falls: half a second unless this says otherwise. They
    /// curl it up, so that it goes down like somebody who was hit. At none it drops like a cloth.
    /// ```
    /// use thrum::prelude::*;
    /// # const LIMBS: Limbs = Limbs::new("person", &[[0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 1.0, 0.0, 0.12]]);
    /// let _asleep = Ragdoll::new(LIMBS).limp_after(0);
    /// ```
    #[must_use]
    pub fn limp_after(mut self, seconds: impl Into<Num>) -> Self {
        self.limp = seconds.into().max(Num::ZERO);
        self
    }

    /// Fall, going at `velocity` in metres a second: the one it walked at. One that is down goes on
    /// falling as it does.
    /// ```
    /// use thrum::prelude::*;
    /// fn trip(body: &mut Ragdoll, velocity: Vec3) { body.fall(velocity); }
    /// ```
    pub fn fall(&mut self, velocity: Vec3) {
        if self.phase != Phase::Down {
            self.asked.fall = Some(velocity);
        }
        self.asked.rise = false;
    }

    /// Strike the limb nearest to a point of the world, in newton seconds: a shove has 50, and a
    /// kick 100. It does nothing to one that is up and is not told to fall in the same tick. Those
    /// of one tick add up where the last one is.
    /// ```
    /// use thrum::prelude::*;
    /// fn shot(body: &mut Ragdoll, velocity: Vec3, hit: &Hit3d) {
    ///     body.fall(velocity);
    ///     body.push(hit.point, -hit.normal * 40);
    /// }
    /// ```
    pub fn push(&mut self, at: Vec3, impulse: Vec3) {
        let sum = self.asked.push.map_or(Vec3::ZERO, |[sum, _]| sum);
        self.asked.push = Some([sum + impulse, at]);
    }

    /// Get up from however it lies. It turns the way it gets up, and stands after
    /// [`RISE`](Self::RISE). One that is up already stays so.
    /// ```
    /// use thrum::prelude::*;
    /// fn revive(body: &mut Ragdoll) { if body.is_still() { body.rise(); } }
    /// ```
    pub fn rise(&mut self) {
        self.asked.rise = self.phase == Phase::Down;
    }

    /// Whether it is on its feet, so that rules may walk it. It is not while it gets up.
    /// ```
    /// use thrum::prelude::*;
    /// # const LIMBS: Limbs = Limbs::new("person", &[[0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 1.0, 0.0, 0.12]]);
    /// let mut body = Ragdoll::new(LIMBS);
    /// body.fall(Vec3::ZERO);
    /// assert!(!body.is_up());
    /// ```
    #[must_use]
    pub fn is_up(&self) -> bool {
        self.phase == Phase::Up && self.asked.fall.is_none()
    }

    /// Whether it is down, and not getting up.
    /// ```
    /// fn dropped(body: &thrum::Ragdoll) -> bool { body.is_down() }
    /// ```
    #[must_use]
    pub fn is_down(&self) -> bool {
        self.phase == Phase::Down || self.asked.fall.is_some()
    }

    /// Whether it lies and no longer moves.
    /// ```
    /// fn may_rise(body: &thrum::Ragdoll) -> bool { body.is_still() }
    /// ```
    #[must_use]
    pub fn is_still(&self) -> bool {
        self.phase == Phase::Down && self.states().iter().all(LimbState::is_asleep)
    }

    /// For how many seconds it fell and moved, or has been getting up. It stops counting once the
    /// body lies still, and is none while it is up.
    /// ```
    /// use thrum::prelude::*;
    /// fn stunned(body: &Ragdoll) -> bool { body.is_down() && body.seconds() < 3 }
    /// ```
    #[must_use]
    pub fn seconds(&self) -> Num {
        self.seconds
    }

    /// Where its hips are while it is down, for a camera or a rescuer.
    /// ```
    /// use thrum::prelude::*;
    /// fn aid(body: &Ragdoll, at: &Transform3d) -> Vec3 { body.hips().unwrap_or(at.position) }
    /// ```
    #[must_use]
    pub fn hips(&self) -> Option<Vec3> {
        (self.phase == Phase::Down).then(|| from_point(self.states[0].position))
    }

    fn states(&self) -> &[LimbState] {
        &self.states[..self.limbs.all().len()]
    }

    /// Whether a step has nothing to do with it.
    fn rests(&self) -> bool {
        self.phase == Phase::Up && self.asked == Asked::default()
    }

    /// What a picture shows of it.
    pub(crate) fn shown(&self) -> Shown {
        match self.phase {
            Phase::Up => Shown::Up,
            Phase::Down => Shown::Down(self.states().iter().map(Lies::from).collect()),
            Phase::Rises { back } => Shown::Rises {
                back,
                seconds: self.seconds.float(),
            },
        }
    }

    pub(crate) fn name(&self) -> Name {
        self.limbs.name
    }
}

/// How a picture has somebody who may fall.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Shown {
    #[default]
    Up,
    /// The limbs in their order.
    Down(std::sync::Arc<[Lies]>),
    Rises {
        back: bool,
        seconds: f32,
    },
}

/// Where a limb is, as a picture reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lies {
    pub(crate) at: [f32; 3],
    /// Its turn as X, Y, Z and W.
    pub(crate) turn: [f32; 4],
    /// Its speed and its spin.
    pub(crate) goes: [[f32; 3]; 2],
}

impl From<&LimbState> for Lies {
    fn from(state: &LimbState) -> Self {
        let own = |vector| from_point(vector).f32();
        let turn = state.turn;
        Self {
            at: own(state.position),
            turn: [turn.x, turn.y, turn.z, turn.w].map(|part| Num(part).float()),
            goes: [own(state.linear), own(state.angular)],
        }
    }
}

/// Somebody that a step moves.
struct Fallen {
    entity: Entity,
    doll: Ragdoll,
    /// Where it stands.
    at: Transform3d,
    /// It has a `Body3d`, which is out of the world.
    bodied: bool,
    /// Where its bodies and joints are in the step.
    first: [usize; 2],
}

/// What the step keeps of them between calls: work, and nothing a later tick depends on.
#[derive(Default)]
pub(super) struct Scratch {
    fallen: Vec<Fallen>,
}

/// What to do about a body that cannot fall.
const REMEDY: &str = "Let one fall that is attached to nothing, whose Transform3d has a scale above zero, and take its limbs from its own model's module of the asset catalog.";

impl Scratch {
    /// Take what the rules asked, and see who is down.
    pub(super) fn begin(
        &mut self,
        joints: &Joints<'_>,
        bodies: &Rows<'_, '_, '_, '_>,
        (level, family): (&Level3d<'_>, &Family<'_>),
    ) -> crate::Result {
        self.fallen.clear();
        let limp = joints.limp.iter();
        let limp = limp.map(|(entity, doll, at, model)| (entity, doll, Some(*at), model, false));
        let bodied = joints.bodied.iter();
        let bodied = bodied.map(|(entity, doll, model)| {
            let at = bodies.get(entity).map(|(_, _, at, _)| *at);
            (entity, doll, at, model, true)
        });
        for (entity, doll, at, model, bodied) in limp.chain(bodied) {
            if doll.rests() {
                continue;
            }
            let refuse = |why: &str| {
                let why = format!("its Ragdoll: {why}");
                refused(STEP3D_NAME, Some(entity), &why, REMEDY)
            };
            let Some(at) = at else {
                return Err(refuse("its Body3d has no Collider3d"));
            };
            let mut own = Fallen {
                entity,
                doll: *doll,
                at,
                bodied,
                first: [0; 2],
            };
            if family.tree().parent(entity).is_some() {
                return Err(refuse("it is attached to another entity"));
            }
            own.take_up(model, level).map_err(refuse)?;
            self.fallen.push(own);
        }
        // Both lists are in entity order.
        self.fallen.sort_unstable_by_key(|own| own.entity);
        Ok(())
    }

    /// Whether an entity's own body is out of the world: while it is down, and while it gets up.
    pub(super) fn has(&self, entity: Entity) -> bool {
        let found = self.fallen.binary_search_by_key(&entity, |own| own.entity);
        found.is_ok_and(|at| self.fallen[at].doll.phase != Phase::Up)
    }

    /// Put the limbs after the bodies and the joints that the world has itself.
    pub(super) fn give(
        &mut self,
        bodies: &mut Vec<BodyEntry>,
        joints: &mut Vec<JointEntry>,
        tick: N,
    ) -> crate::Result {
        for own in &mut self.fallen {
            let Fallen { entity, doll, .. } = own;
            if doll.phase != Phase::Down {
                continue;
            }
            own.first = [bodies.len(), joints.len()];
            let left = (doll.limp.0 + FADES - doll.seconds.0) / FADES;
            let tone = left.max(N::ZERO).min(N::ONE);
            let tone = if doll.limp > Num::ZERO { tone } else { N::ZERO };
            limbs::give(
                StableId(entity.0),
                doll.limbs.all(),
                doll.states(),
                (doll.scale.0, tone, tick),
                (bodies, joints),
            )
            .map_err(|why| {
                let why = format!("its Ragdoll: {why}");
                refused(STEP3D_NAME, Some(*entity), &why, REMEDY)
            })?;
        }
        Ok(())
    }

    /// Give back what the step changed, with the ground under each as where its entity is.
    pub(super) fn write(
        &mut self,
        joints: &mut Joints<'_>,
        rows: &mut Rows<'_, '_, '_, '_>,
        (bodies, held): (&[BodyEntry], &[JointEntry]),
        tick: N,
    ) {
        const GIVEN: &str = "one the step was given";
        for own in &mut self.fallen {
            own.step(bodies, held, tick);
            let Fallen {
                entity,
                doll,
                at,
                bodied,
                ..
            } = *own;
            if bodied {
                let (_, row, _) = joints.bodied.get(entity).expect(GIVEN);
                if *row == doll {
                    continue;
                }
                *joints.bodied.get_mut(entity).expect(GIVEN).1 = doll;
                let (_, body, own, _) = rows.get_mut(entity).expect(GIVEN);
                // It goes along, so that the step does not take the way back into the world for a
                // rule's move and sweep over all that is on it.
                (body.state.position, body.state.turn) = (point(at.position), turn_of(at.rotation));
                (body.state.linear, body.state.angular) = (Vector3::ZERO, Vector3::ZERO);
                body.state.clear_applied();
                body.state.wake();
                body.acceleration = Vec3::ZERO;
                (own.position, own.rotation) = (at.position, at.rotation);
            } else {
                let (_, row, ..) = joints.limp.get(entity).expect(GIVEN);
                if *row == doll {
                    continue;
                }
                let (_, row, own, _) = joints.limp.get_mut(entity).expect(GIVEN);
                *row = doll;
                (own.position, own.rotation) = (at.position, at.rotation);
            }
        }
    }
}

/// How high the lowest limb reaches down.
fn lowest<'a>(
    limbs: impl Iterator<Item = (&'a Limb, Vector3, thrum_dynamics3d::Turn)>,
    scale: N,
) -> N {
    let ends = limbs.map(|(limb, at, turn)| {
        let half = (limb.to - limb.from).length() * scale * N::literal(0.5);
        let up = turn.rotate(Vector3::new(N::ZERO, half, N::ZERO)).y.abs();
        at.y - up - limb.radius * scale
    });
    ends.reduce(N::min).unwrap_or(N::ZERO)
}

impl Fallen {
    /// Do what the rules asked.
    fn take_up(&mut self, model: Option<&Model>, level: &Level3d<'_>) -> Result<(), &'static str> {
        let asked = std::mem::take(&mut self.doll.asked);
        if let Some(velocity) = asked.fall {
            let stretch = model.map_or(Num::ONE, |model| match model.solid {
                Solid::Asset(asset) => model.stretch(asset).y,
                _ => Num::ONE,
            });
            let scale = self.at.scale * stretch;
            if scale <= Num::ZERO || !Num(scale.0).0.is_finite() {
                return Err("it has no size");
            }
            let doll = &mut self.doll;
            let stood = (point(self.at.position), turn_of(self.at.rotation), scale.0);
            doll.states = limbs::stood(doll.limbs.all(), stood, point(velocity));
            doll.scale = scale;
            doll.seconds = Num::ZERO;
            doll.phase = Phase::Down;
        }
        if self.doll.phase != Phase::Down {
            return Ok(());
        }
        if let Some([impulse, at]) = asked.push {
            self.doll.strike(point(at), point(impulse));
        }
        if asked.rise {
            self.rise(level);
        }
        Ok(())
    }

    /// Start to get up where it lies, facing the way that it gets up.
    fn rise(&mut self, level: &Level3d<'_>) {
        let doll = &mut self.doll;
        let trunk = doll.limbs.all().iter();
        let chest = trunk.clone().position(|limb| limb.kind == LimbKind::Chest);
        let chest = chest.unwrap_or(0);
        let head = trunk.clone().position(|limb| limb.kind == LimbKind::Head);
        // How the chest is turned from how it stands.
        let stands = turn_of(Rot3::IDENTITY);
        let (_, upright) = limbs::stands(&doll.limbs.all()[chest], (Vector3::ZERO, stands, N::ONE));
        let turned = rotation_of(doll.states[chest].turn) * rotation_of(upright).inverse();
        let ahead = turned.forward();
        let back = ahead.y > Num::ZERO;
        let hips = from_point(doll.states[0].position);
        let head = head.map_or(hips + turned.rotate(Vec3::UP), |head| {
            from_point(doll.states[head].position)
        });
        // Whoever lies on the back sits up to face the feet, and whoever lies on the front goes on
        // the way of the head.
        let way = if back { hips - head } else { head - hips };
        let way = vec3(way.x, 0, way.z).normalized_or_zero();
        let facing = if way == Vec3::ZERO {
            vec3(ahead.x, 0, ahead.z)
        } else {
            way
        };
        self.at.rotation = Rot3::facing(facing);
        let ground = |over: Vec3| {
            let up = Vec3::UP * Num(doll.scale.0);
            let down = level.ray(over + up * num(0.4), over - up * num(0.8));
            down.first_hit().map(|hit| hit.point)
        };
        let clear = |to: Vec3| {
            let up = Vec3::UP * (doll.scale * num(0.5));
            level.ray(hips + up, to + up).first_hit().is_none()
        };
        let legs = doll.limbs.all().iter();
        let leg = |kind| {
            let mut own = legs.clone().filter(move |limb| limb.kind == kind);
            own.next()
                .map_or(N::ZERO, |limb| (limb.to - limb.from).length())
        };
        let legs = leg(LimbKind::Thigh) + leg(LimbKind::Shin);
        let ahead = hips + facing.normalized_or_zero() * (Num(AHEAD * legs) * doll.scale);
        let ahead = Some(ahead).filter(|&ahead| back && clear(ahead));
        let floor =
            |over: Vec3| ground(over).filter(|at| (at.y - self.at.position.y).abs() < num(0.35));
        let place = ahead.and_then(floor).or_else(|| ground(hips));
        self.at.position = place.unwrap_or(vec3(hips.x, self.at.position.y, hips.z));
        doll.phase = Phase::Rises { back };
        doll.seconds = Num::ZERO;
        doll.states = [LimbState::default(); MOST_LIMBS];
    }

    /// Read its limbs back, or go on getting up.
    fn step(&mut self, bodies: &[BodyEntry], joints: &[JointEntry], tick: N) {
        let doll = &mut self.doll;
        match doll.phase {
            Phase::Up => {}
            Phase::Rises { .. } => {
                doll.seconds.0 = doll.seconds.0 + tick;
                if doll.seconds >= RISES.num() {
                    doll.phase = Phase::Up;
                    doll.seconds = Num::ZERO;
                }
            }
            Phase::Down => {
                let count = doll.limbs.all().len();
                let [body, joint] = self.first;
                let owner = StableId(self.entity.0);
                let states = &mut doll.states[..count];
                limbs::take(owner, states, &bodies[body..], &joints[joint..]);
                if doll.is_still() {
                    return;
                }
                doll.seconds.0 = doll.seconds.0 + tick;
                self.at.position = self.under();
            }
        }
    }

    /// The ground under its hips, as low as its lowest limb.
    fn under(&self) -> Vec3 {
        let doll = &self.doll;
        let (limbs, scale) = (doll.limbs.all(), doll.scale.0);
        let level = turn_of(Rot3::IDENTITY);
        let stood = |limb: &Limb| limbs::stands(limb, (Vector3::ZERO, level, scale));
        let stands = limbs.iter().map(|limb| {
            let (at, turn) = stood(limb);
            (limb, at, turn)
        });
        let lies = limbs.iter().zip(&doll.states);
        let lies = lies.map(|(limb, state)| (limb, state.position, state.turn));
        // It starts where it stood, with its ankles over the ground.
        let left = (N::ONE - doll.seconds.0 / FADES).max(N::ZERO);
        let low = lowest(lies, scale) - lowest(stands, scale) * left;
        let (hips, _) = stood(&limbs[0]);
        let hips = self.at.rotation.rotate(from_point(hips));
        let at = from_point(doll.states[0].position);
        vec3(at.x - hips.x, Num(low), at.z - hips.z)
    }
}

impl Ragdoll {
    /// Strike the limb nearest to a point.
    fn strike(&mut self, at: Vector3, impulse: Vector3) {
        let limbs = self.limbs.all();
        let scale = self.scale.0;
        let away = |limb: &Limb, state: &LimbState| {
            let half = (limb.to - limb.from).length() * scale * N::literal(0.5);
            let way = state.turn.rotate(Vector3::new(N::ZERO, N::ONE, N::ZERO));
            let along = (at - state.position).dot(way).max(-half).min(half);
            (at - state.position - way * along).length() - limb.radius * scale
        };
        let nearest = limbs
            .iter()
            .zip(&self.states)
            .map(|(limb, state)| away(limb, state))
            .enumerate()
            .reduce(|near, next| if next.1 < near.1 { next } else { near });
        if let Some((nearest, _)) = nearest {
            let limb = limbs[nearest];
            self.states[nearest].strike(&limb, scale, impulse, at);
            for state in &mut self.states[..usize::from(self.limbs.count)] {
                state.wake();
            }
        }
    }

    fn encode(&self, writer: &mut DataWriter<'_, '_>) {
        self.limbs.name.write(writer);
        self.limbs.count.encode(writer.digest);
        for limb in self.limbs.all() {
            (limb.kind as u8).encode(writer.digest);
            limb.above.encode(writer.digest);
            for end in [limb.from, limb.to] {
                from_point(end).write(writer);
            }
            limb.radius.encode(writer.digest);
        }
        self.limp.write(writer);
        self.asked.fall.write(writer);
        self.asked.push.write(writer);
        self.asked.rise.write(writer);
        let phase: u8 = match self.phase {
            Phase::Up => 0,
            Phase::Down => 1,
            Phase::Rises { back: false } => 2,
            Phase::Rises { back: true } => 3,
        };
        phase.encode(writer.digest);
        if self.phase != Phase::Up {
            self.seconds.write(writer);
        }
        if self.phase == Phase::Down {
            self.scale.write(writer);
            for state in self.states() {
                state.encode(writer.digest);
            }
        }
    }
}

impl Data for Ragdoll {
    const SCHEMA: &'static str =
        "thrum::physics3d::Ragdoll(limbs, limp, asked, phase, seconds, scale, states)";

    fn same_encoding(&self, other: &Self) -> bool {
        let digest = |own: &Self| {
            let mut digest = thrum_core::profile::Digest::default();
            own.encode(&mut DataWriter::new(&mut digest));
            digest.finish()
        };
        // Equal ones may still differ in a zero's sign.
        self == other && digest(self) == digest(other)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.encode(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let name = reader.field("model")?;
        let count: u8 = reader.field("count")?;
        if count == 0 || usize::from(count) > MOST_LIMBS {
            return Err(InvalidData);
        }
        let mut all = [Limb::NONE; MOST_LIMBS];
        for (at, limb) in all[..usize::from(count)].iter_mut().enumerate() {
            let kind = LimbKind::numbered(reader.field("kind")?).ok_or(InvalidData)?;
            let above: u8 = reader.field("above")?;
            let [from, to] = [reader.field::<Vec3>("from")?, reader.field::<Vec3>("to")?];
            let radius: Num = reader.field("radius")?;
            if (at > 0 && usize::from(above) >= at) || radius < Num::ZERO {
                return Err(InvalidData);
            }
            *limb = Limb {
                kind,
                above,
                from: point(from),
                to: point(to),
                radius: radius.0,
            };
        }
        let mut own = Self::new(Limbs { name, count, all });
        own.limp = reader.field("limp")?;
        own.asked = Asked {
            fall: reader.field("fall")?,
            push: reader.field("push")?,
            rise: reader.field("rise")?,
        };
        own.phase = match reader.field::<u8>("phase")? {
            0 => Phase::Up,
            1 => Phase::Down,
            2 => Phase::Rises { back: false },
            3 => Phase::Rises { back: true },
            _ => return Err(InvalidData),
        };
        if own.phase != Phase::Up {
            own.seconds = reader.field("seconds")?;
        }
        if own.phase == Phase::Down {
            own.scale = reader.field("scale")?;
            for state in &mut own.states[..usize::from(count)] {
                *state = LimbState::decode(reader.0).map_err(|_| InvalidData)?;
            }
        }
        Ok(own)
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        let phase = match self.phase {
            Phase::Up => "up",
            Phase::Down if self.is_still() => "still",
            Phase::Down => "falling",
            Phase::Rises { back: true } => "rising from its back",
            Phase::Rises { back: false } => "rising from its front",
        };
        let limbs = self.limbs.all().iter().zip(self.states());
        let limbs = limbs.map(|(limb, state)| {
            serde_json::json!({
                "limb": format!("{:?}", limb.kind),
                "at": from_point(state.position).dev_read(),
                "speed": Num(state.linear.length()).dev_read(),
            })
        });
        let limbs: Vec<_> = limbs.filter(|_| self.phase == Phase::Down).collect();
        serde_json::json!({
            "is": phase,
            "seconds": self.seconds.dev_read(),
            "limp_after": self.limp.dev_read(),
            "limbs": limbs,
        })
    }

    #[cfg(feature = "dev")]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        match field {
            [name] if name == "limp_after" => {
                self.limp = Num::dev_decode(value)?.max(Num::ZERO);
                Ok(())
            }
            _ => Err(crate::dev::field_missing(field)),
        }
    }
}

impl std::fmt::Debug for Limbs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Limbs({})", self.count)
    }
}

impl std::fmt::Debug for Ragdoll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut told = f.debug_struct("Ragdoll");
        told.field("is", &self.phase)
            .field("seconds", &self.seconds);
        if let Some(hips) = self.hips() {
            told.field("hips", &hips).field("still", &self.is_still());
        }
        told.finish_non_exhaustive()
    }
}

impl crate::Component for Ragdoll {}
impl crate::data::WritableComponent for Ragdoll {}
impl crate::data::FrameComponent for Ragdoll {}
