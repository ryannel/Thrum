//! One screen's bodies for its figures.
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    path::Path,
    sync::{Arc, OnceLock},
};

use glam::{Mat4, Quat, Vec3};
use thrum_animation::acts::{Acts, Asked, End, Flinch};
use thrum_animation::cloth::{Garment, Stands};
use thrum_animation::{Body, Foothold, Label, Locomotion, MidPose, Pose, Published, Support, Tier};
use thrum_asset::animation::Clip;
use thrum_core::Handle;

#[cfg(feature = "dev")]
use super::lately::{ASKED, Lately, Step};
use super::{
    Models,
    acting::{Able, Doing, sight},
    cloths::{self, Clothes, Moment},
    falling::{Falling, WALKS},
    hands::{self, Change, Easing, Grip, Hand, Holding},
    stage::{Footing, RISING, Shown, Stage, borne, identity},
    tread::Tread,
};
#[cfg(feature = "multiplayer")]
use crate::game::multiplayer::prediction::births::Renumbered;
use crate::{
    ClothLook, ClothPart, Collider3d, Entity, Figure, FigureLook, FootLook, Footstep, Model, Rot3,
    Socket, TestGame, Transform3d,
    frame::{
        camera3d::View,
        look::Looks,
        model::{Blow, ModelDressing, Solid},
        standing::{Carried, Showing, Source, Standing},
    },
    physics3d::Shown as Fell,
    vec3,
};

/// Samples kept for each figure while no picture is drawn.
const QUEUED: usize = 16;
/// A body walks straight over at most this many ticks that it was not told of, and past them it
/// starts again where it is.
const MISSING: u64 = 12;
/// The drawn body turns to the way the rules face it with this half-life, in seconds.
const TURN_HALF_LIFE: f32 = 0.07;
/// The fastest a body turns, in radians a second: two turns.
const FASTEST_TURN: f32 = 2.0 * std::f32::consts::TAU;
/// A figure counts as this many times as tall when its detail is chosen: a planted foot is what the
/// eye follows, so it is worth more pixels than its size.
const WORTH: f32 = 2.0;
/// Things that changed hands are remembered up to so many, while no picture is drawn.
const MOST_CHANGES: usize = 256;
/// How far a body's skin is from its joints at most, in the metres of its file.
const LIMB: f32 = 0.35;
/// What a figure does on a ladder.
const CLIMB: Label = Label::new("climb");

type Matrix = [[f32; 4]; 4];

/// What a screen asks of its figures. Only [`install`] names the type behind it, so a game whose
/// catalog has no model with gaits holds none of its code.
pub(super) trait Host: Send {
    /// The same bodies, for a game whose committed world is the one these stand in. Its next
    /// [`sample`](Self::sample) at the same tick finds them there, and they go on from it.
    #[cfg(any(feature = "dev", debug_assertions))]
    fn copy(&self) -> Box<dyn Host>;
    #[cfg(feature = "multiplayer")]
    fn renumber(&mut self, renumbered: &Renumbered);
    /// Go on with the rows that each entity's values are in now.
    #[cfg(feature = "multiplayer")]
    fn find(&mut self, rows: &dyn Fn(Entity) -> Option<Handle>);
    /// Note where the figures are at a tick just committed, and what there is to stand on.
    fn sample(&mut self, noted: Noted<'_>);
    /// Walk every body up to the picture's tick, and say how far each is turned from its rules.
    fn advance(&mut self, picture: Picture<'_>, turning: &mut HashMap<Entity, f32>);
    /// Pose every body where the picture shows it.
    fn pose(&mut self, showing: Showing<'_>);
    /// Say where the last picture has every hand and what is on its way into one, and give the feet
    /// that came down since the one before.
    fn export(&mut self, looks: &mut Looks);
    /// Take what a model was cooked with from the renderer, which holds it already.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "ios", target_arch = "wasm32")),
        expect(dead_code, reason = "a window's renderer holds the gaits")
    )]
    fn gaits(&mut self, model: u128, cooked: Cooked);
    /// Read the gaits that nobody lent from the cooked store, once. `tell` says what cannot be.
    fn read_gaits(&mut self, models: &Models, tell: bool);
    /// The model whose gaits a figure still waits for.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "ios", target_arch = "wasm32")),
        expect(dead_code, reason = "a window asks")
    )]
    fn waits(&self, entity: Entity) -> Option<u128>;
    /// How the last picture has a figure.
    fn drawn(&self, entity: Entity) -> Option<Drawn<'_>>;
    /// What the last picture showed of a figure.
    fn look(&self, entity: Entity) -> Option<FigureLook>;
    /// The worst steps of the last seconds, of one figure or of all.
    #[cfg(feature = "dev")]
    fn worst(&self, who: Option<Entity>, most: usize) -> Vec<Step>;
    /// How a cloth of a figure hung in it.
    fn cloth(&mut self, entity: Entity, part: ClothPart) -> Option<ClothLook>;
}

/// What a screen tells its figures of a tick just committed.
#[derive(Clone, Copy)]
pub(super) struct Noted<'a> {
    standing: Standing<'a>,
    found: &'a [(Handle, Entity, Figure)],
    colliders: &'a [(Handle, Entity, Collider3d)],
    holding: &'a Holding,
    /// Those that are down or get up.
    fallen: &'a [(Entity, Fell)],
    /// From one tick to the next.
    seconds: f32,
    /// Ticks in a second.
    rate: u32,
}

/// What the cook made of one model that walks.
#[derive(Clone)]
pub(super) struct Cooked {
    pub(super) gaits: Arc<Locomotion>,
    pub(super) garments: Vec<Arc<Garment>>,
    pub(super) able: Arc<Able>,
}

impl Cooked {
    /// Whether they are of one cook.
    fn same(&self, other: &Self) -> bool {
        self.gaits.set().bytes() == other.gaits.set().bytes()
            && self
                .garments
                .iter()
                .map(|garment| garment.rig().bytes())
                .eq(other.garments.iter().map(|garment| garment.rig().bytes()))
            && self.able.same(&other.able)
    }
}

/// Every model's.
type Gaits = BTreeMap<u128, Cooked>;

/// How one figure's model is drawn.
#[derive(Clone, Copy)]
pub(crate) struct Drawn<'a> {
    /// The turn about the up axis from the file's own front to the way an entity faces.
    pub(crate) front: f32,
    /// Its joints in the skeleton's order, in the model's own space, and after them the frames of
    /// its cloths' points when they swing.
    pub(crate) joints: &'a [Matrix],
    /// How far it goes from the model's origin, where that is further than its clips take it.
    pub(crate) reach: f32,
    /// Whether those frames of its cloths' points are there.
    pub(crate) worn: bool,
}

/// The picture that the bodies are walked up to.
#[derive(Clone, Copy)]
pub(crate) struct Picture<'a> {
    pub(crate) showing: Showing<'a>,
    /// Seconds from one tick to the next.
    pub(crate) dt: f32,
    pub(crate) seen: Option<(View, f32)>,
}

type Make = fn() -> Box<dyn Host>;
static HOST: OnceLock<Make> = OnceLock::new();

/// Have this program walk its figures. The generated catalog calls it when it has a model that can.
pub(in crate::game) fn install() {
    let _first = HOST.set(|| Box::new(People::default()));
}

/// A host, in a program that walks its figures.
pub(super) fn make() -> Option<Box<dyn Host>> {
    HOST.get().map(|make| make())
}

/// Where a figure is at one tick and what bears it.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) at: Vec3,
    /// The way the rules face it, about the up axis.
    heading: f32,
    pub(super) support: Support,
    /// The entity it stands on, or stood on when it left the ground, and 0 for the level.
    on: u64,
    climbs: bool,
}

/// What a body is built for: another model, size or footing asks for another body.
#[derive(Clone, PartialEq)]
struct Build {
    handle: Handle,
    model: u128,
    /// The model's own file coordinates in the entity's, before the file's front is turned.
    placed: Mat4,
    /// The entity's own scale, which is in it.
    scale: f32,
    /// What it stands on. What it does from tick to tick is left out.
    figure: Figure,
}

#[derive(Clone)]
struct Sample {
    tick: u64,
    /// Counts the ticks in which the world moved.
    clock: u64,
    stage: Arc<Stage>,
    place: Place,
    build: Build,
    /// It went to another place at once, or came to be.
    cut: bool,
    doing: Doing,
    fell: Fell,
    /// What it took and let go of at this tick.
    changes: Vec<Change>,
}

/// A point of a foot that is down, in the frame of what it stands on.
#[derive(Clone, Copy)]
struct Print {
    point: usize,
    on: u64,
    /// Where the body holds it, and where the first picture of it had it.
    held: Vec3,
    first: Vec3,
}

/// The body of one figure and what it stands with.
#[derive(Clone)]
struct Walker {
    body: Body,
    rig: Arc<Locomotion>,
    build: Build,
    front: f32,
    clock: u64,
    stage: Arc<Stage>,
    /// The same, as its body reads it.
    shown: Arc<Shown>,
    place: Place,
    /// How far its deck took it since the last tick, and turned it.
    rode: (Vec3, f32),
    /// The way it is drawn at the last two ticks, and how fast it turns.
    headings: [f32; 2],
    turning: f32,
    /// How fast it went over the ground in the last tick, in metres a second.
    speed: f32,
    tier: Tier,
    mid: MidPose,
    pose: Pose,
    joints: Vec<Matrix>,
    clothes: Option<Box<dyn Clothes>>,
    /// How far it went in the last tick.
    went: Vec3,
    /// How far it goes from the model's origin where its clothes fly or it lies, or zero.
    reach: f32,
    /// Whether its clothes swing in this picture.
    worn: bool,
    able: Arc<Able>,
    /// What it does besides going, as its rules have it and as its body does it.
    doing: Doing,
    acts: Acts,
    falling: Falling,
    /// The tick of the world by which a character that runs ahead of it last fell.
    #[cfg(feature = "multiplayer")]
    fell: Option<u64>,
    tread: Tread,
    /// Where its hands had what it took and let go of at the start of the last tick, by the thing.
    grips: Vec<(Entity, Reached)>,
    /// Where each foot came down, as pictures had it.
    prints: Vec<Option<Print>>,
    /// Where the last picture had the heel and the ball of each foot that was down, over the ground
    /// at the end of its tick.
    soles: Vec<Option<[Vec3; 2]>>,
    look: Option<FigureLook>,
    /// Corrections of the player's own character it has followed, when it is that.
    corrections: Option<u64>,
}

/// Where one hand of a [`Change`] had its thing.
#[derive(Clone, Copy)]
enum Reached {
    To(Carried),
    From(Carried),
}

#[derive(Clone, Default)]
struct Person {
    samples: VecDeque<Sample>,
    hands: Vec<Hand>,
    /// The tick of the world by which a character that runs ahead of it last took something.
    #[cfg(feature = "multiplayer")]
    handed: Option<u64>,
    /// The last place that was sampled, for telling a jump from a step.
    last: Option<Place>,
    /// It was down then, or getting up.
    down: bool,
    walker: Option<Walker>,
    alpha: f32,
}

#[derive(Clone, Default)]
struct People {
    stage: Arc<Stage>,
    bodies: BTreeMap<Entity, Person>,
    gaits: Gaits,
    /// What the renderer lent last.
    lent: BTreeMap<u128, Arc<Locomotion>>,
    /// The windowless store has been read.
    read: bool,
    tick: Option<u64>,
    clock: Option<u64>,
    /// The bodies come from another game, which stood where this one does.
    copied: bool,
    /// What changed hands, until a picture has shown the tick at which it did.
    changes: VecDeque<(u64, Change)>,
    easing: Vec<Easing>,
    #[cfg(feature = "dev")]
    lately: Lately,
    /// The picture's own moment on the game's clock, and the seconds of a tick.
    shows: (u64, f32, f32),
    /// The feet that came down since the last picture.
    steps: Vec<Footstep>,
}

/// `angle` between minus and plus half a turn.
fn wrapped(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

/// The way a turn faces about the up axis, in radians.
fn heading(rotation: Rot3) -> f32 {
    let [x, _, z] = rotation.forward().f32();
    (-x).atan2(-z)
}

/// How much larger a placement draws a model than its file has it, over its three axes.
fn size(placed: Mat4) -> f32 {
    placed.determinant().abs().cbrt()
}

/// The height of the floor over where a figure stands, when it stands on one.
fn floor(support: Support) -> Option<f32> {
    (support == Support::Ground).then_some(0.0)
}

impl Build {
    /// From the model's space to the world's axes, about where it stands, turned so far from its
    /// file.
    fn turned(&self, by: f32) -> Mat4 {
        Mat4::from_rotation_y(by) * self.placed
    }
}

/// The model's file coordinates in its entity's own, as the entity's scale has it.
fn placed(model: &Model, scale: f32) -> Option<(u128, Mat4)> {
    let Solid::Asset(asset) = model.solid else {
        return None;
    };
    let by = Vec3::from_array(model.stretch(asset).f32()) * scale;
    let mut placed = Mat4::from_scale(by);
    if model.standing.on_foot {
        let [low, high] = [asset.low, asset.high].map(|corner| Vec3::from_array(corner.f32()));
        let foot = ((low + high) * 0.5).with_y(low.y);
        placed *= Mat4::from_translation(-foot);
    }
    Some((asset.name.id, placed))
}

impl Place {
    fn new(at: &Transform3d, support: Support, on: u64, climbs: bool) -> Self {
        Self {
            at: Vec3::from_array(at.position.f32()),
            heading: heading(at.rotation),
            support,
            on,
            climbs,
        }
    }

    /// Where a figure is at `at` and what bears it, given where it was `seconds` ago.
    fn found(
        at: &Transform3d,
        (stage, build, shape): (&Stage, &Build, Option<&Collider3d>),
        last: Option<(Self, &Stage)>,
        seconds: f32,
    ) -> Self {
        let rises = last.is_some_and(|(last, before)| {
            let from = stage.moved(last.on, before).transform_point3(last.at);
            (at.position.y.float() - from.y) / seconds > RISING
        });
        let stood = last.is_some_and(|(last, _)| last.support == Support::Ground);
        let layers = build.figure.layers();
        let on = stage.support(layers.as_ref(), at.position, shape, [stood, rises]);
        // In the air it goes on with what it left, as somebody who jumps on a train does.
        let deck = on.or(last.map(|(last, _)| last.on)).unwrap_or(0);
        Self::new(at, borne(on), deck, false)
    }

    /// The same place, as a body is told it.
    fn published(self, heading: f32) -> Published {
        let at = Published::new(self.at, heading).supported(self.support);
        let at = at.turning(wrapped(self.heading - heading));
        at.doing(self.climbs.then_some(CLIMB))
    }

    fn between(self, to: Self, share: f32) -> Self {
        Self {
            at: self.at.lerp(to.at, share),
            heading: self.heading + wrapped(to.heading - self.heading) * share,
            ..to
        }
    }
}

impl Walker {
    fn new(
        Cooked {
            gaits: rig,
            garments,
            able,
        }: &Cooked,
        entity: Entity,
        sample: &Sample,
        dt: f32,
    ) -> Self {
        let place = sample.place;
        let forward = rig.forward();
        // The turn that brings the file's own front to an entity's, which is -z.
        let front = -(-forward.x).atan2(-forward.z);
        let shown = Arc::<Shown>::default();
        shown.show(&sample.stage);
        let footing = Footing {
            stage: Arc::clone(&shown),
            on: sample.build.figure.layers(),
        };
        let body = Body::on(
            rig,
            identity(entity),
            Mat4::from_rotation_y(front) * sample.build.placed,
            dt,
            0,
            place
                .published(place.heading)
                .in_stance(sample.doing.stance(able)),
            Some(Arc::new(footing)),
        );
        let mut walker = Self {
            body,
            rig: Arc::clone(rig),
            build: sample.build.clone(),
            front,
            clock: sample.clock,
            stage: Arc::clone(&sample.stage),
            shown,
            place,
            rode: (Vec3::ZERO, 0.0),
            headings: [place.heading; 2],
            turning: 0.0,
            speed: 0.0,
            tier: Tier::Near,
            mid: MidPose::default(),
            pose: Pose::default(),
            joints: Vec::new(),
            clothes: cloths::dress(garments, size(sample.build.placed)),
            went: Vec3::ZERO,
            reach: 0.0,
            worn: false,
            able: Arc::clone(able),
            doing: sample.doing,
            acts: Acts::new(dt),
            falling: Falling::default(),
            #[cfg(feature = "multiplayer")]
            fell: None,
            tread: Tread::new(entity, rig.set().legs().len()),
            grips: Vec::new(),
            prints: vec![None; rig.set().legs().len()],
            soles: Vec::new(),
            look: None,
            corrections: None,
        };
        walker.falling.take(&sample.fell, rig, front, dt);
        let asked = walker.asked(0.0);
        if !asked.rests() {
            walker.acts = Acts::doing(rig, &asked, dt);
        }
        walker
    }

    /// From the model's own space to the world's at the end of the last tick.
    fn stands(&self) -> Mat4 {
        Mat4::from_translation(self.place.at) * self.build.turned(self.headings[1] + self.front)
    }

    fn published(&self, place: Place, heading: f32) -> Published {
        let stance = self.doing.stance(&self.able);
        place.published(heading).in_stance(stance)
    }

    /// What its body is asked to do, `back` seconds before the last tick.
    fn asked(&self, back: f32) -> Asked {
        let to_model = self.stands().inverse();
        let lies = (self.body.set(), self.falling.under());
        self.doing.asked(&self.able, lies, &to_model, back)
    }

    /// The pose of the body and all that it does, `alpha` of the way through the last tick.
    fn whole_pose(&mut self, alpha: f32, flinches: &[Flinch], pose: &mut Pose) {
        let drawn = self.drawn(alpha);
        let falls = (self.acts.under(), (&*self.rig, self.tall()));
        if !self.falling.pose(falls.0, falls.1, alpha, &drawn, pose) {
            lie(&self.body, &self.rig, self.tier, &mut self.mid, alpha, pose);
        }
        self.acts.pose(&self.rig, alpha, flinches, pose);
    }

    /// From the model's own space to the world's as a picture `alpha` of the way through the last
    /// tick has it.
    fn drawn(&self, alpha: f32) -> Mat4 {
        let at = self.place.at - self.went * (1.0 - alpha);
        let turned = self.build.turned(self.heading(alpha) + self.front);
        Mat4::from_translation(at) * turned
    }

    /// How many times as large as its file it is.
    fn tall(&self) -> f32 {
        self.build.placed.y_axis.length()
    }

    /// The height of the floor over its place, for what it wears.
    fn floor(&self) -> Option<f32> {
        // One that is down has its place at the ground under it.
        if self.falling.is_up() {
            floor(self.place.support)
        } else {
            Some(0.0)
        }
    }

    /// Go along with what moved under and beside it until `stage`.
    fn ride(&mut self, stage: &Arc<Stage>) {
        let before = std::mem::replace(&mut self.stage, Arc::clone(stage));
        self.shown.show(stage);
        if !stage.moves(self.place.at) && !before.moves(self.place.at) {
            return;
        }
        let by = stage.moved(self.place.on, &before);
        self.body.ride(&by, |id| stage.moved(id, &before));
        let to = by.transform_point3(self.place.at);
        let turned = by.x_axis;
        let turned = (-turned.z).atan2(turned.x);
        self.rode = (to - self.place.at, turned);
        self.place.at = to;
        self.place.heading += turned;
        self.headings[1] += turned;
    }

    /// Walk to where the figure is `ticks` later.
    fn walk(&mut self, to: Place, ticks: u64, dt: f32) {
        let from = self.place;
        for tick in 1..=ticks {
            #[expect(clippy::cast_precision_loss, reason = "at most a dozen ticks")]
            let place = from.between(to, tick as f32 / ticks as f32);
            #[expect(clippy::cast_precision_loss, reason = "at most a dozen ticks")]
            let back = (ticks - tick) as f32 * dt;
            self.step(place, back, dt);
        }
    }

    /// Take whether it is down, and where its limbs are, as its rules have it at the next tick.
    fn fall(&mut self, fell: &Fell, dt: f32) {
        self.falling.take(fell, &self.rig, self.front, dt);
    }

    /// Do what it does besides going for one tick.
    fn act(&mut self, back: f32) {
        let asked = self.asked(back);
        if asked.rests() && self.acts.rests() {
            return;
        }
        // Its place as it begins to get up is another, and nothing of it went there.
        let first = if self.falling.began_to_rise() {
            1.0
        } else {
            0.0
        };
        let ends = [first, 1.0].map(|alpha| self.drawn(alpha));
        let (rig, tall) = (&*self.rig, self.tall());
        let (body, falling, tier, mid) = (&self.body, &self.falling, self.tier, &mut self.mid);
        self.acts.advance(rig, &asked, &mut |under, end, pose| {
            let (alpha, drawn) = match end {
                End::Start => (0.0, &ends[0]),
                End::End => (1.0, &ends[1]),
            };
            if !falling.pose(under, (rig, tall), alpha, drawn, pose) {
                lie(body, rig, tier, mid, alpha, pose);
            }
        });
    }

    /// Note where the hands had what the figure takes and lets go of at this tick, at its start.
    fn grip(&mut self, changes: &[Change], figure: Entity) {
        let own = |grip: &Option<Grip>| grip.filter(|grip| grip.hand.figure == figure);
        let grips: Vec<_> = changes
            .iter()
            .flat_map(|change| {
                let to = own(&change.to).map(|grip| (change.thing, grip, true));
                let from = own(&change.from).map(|grip| (change.thing, grip, false));
                [to, from].into_iter().flatten()
            })
            .collect();
        if grips.is_empty() {
            return;
        }
        let mut pose = std::mem::take(&mut self.pose);
        self.whole_pose(0.0, &[], &mut pose);
        let stood = Carried {
            at: self.place.at - self.went,
            turn: Quat::from_rotation_y(self.headings[0]),
        };
        let (turned, scale) = (self.build.turned(self.front), self.build.scale);
        for (thing, grip, takes) in grips {
            let Some(socket) = self.able.socket(grip.hand.socket) else {
                continue;
            };
            let hand = hands::carried(socket, &pose, &turned, scale);
            let at = hands::gripped(stood, hand, &grip, scale);
            let reached = if takes {
                Reached::To(at)
            } else {
                Reached::From(at)
            };
            self.grips.push((thing, reached));
        }
        self.pose = pose;
    }

    fn step(&mut self, place: Place, back: f32, dt: f32) {
        // A critically damped turn, no faster than a body turns.
        let [_, heading] = self.headings;
        let stiff = 2.0 * std::f32::consts::LN_2 / TURN_HALF_LIFE;
        let off = wrapped(heading - place.heading);
        let pull = self.turning + off * stiff;
        let fade = (-stiff * dt).exp();
        let next = place.heading + (off + pull * dt) * fade;
        let turned = wrapped(next - heading);
        let most = FASTEST_TURN * dt;
        let turn = turned.clamp(-most, most);
        self.turning = if turned.abs() <= most {
            (self.turning - pull * stiff * dt) * fade
        } else {
            turn / dt
        };
        let (carried, swung) = std::mem::take(&mut self.rode);
        self.headings = [heading - swung, heading + turn];
        let step = place.at - self.place.at;
        self.speed = if place.support == Support::Held {
            0.0
        } else {
            step.with_y(0.0).length() / dt
        };
        self.place = place;
        self.went = step + carried;
        if self.falling.began_to_rise() {
            // It is to stand another way, and its limbs lie where they lay: no part of it turned.
            self.headings = [place.heading; 2];
            self.turning = 0.0;
            let (rig, drawn) = ((&*self.rig, self.tall()), self.drawn(1.0));
            self.falling.keep(rig, &drawn);
        }
        let next = self.published(place, self.headings[1]);
        if self.tier == Tier::Near {
            self.body.advance(&self.rig, next);
        } else {
            self.body.coast(&self.rig, next);
        }
        self.act(back);
        self.tread.step(
            (&self.body, &self.rig, self.tier),
            &self.stage,
            (&self.place, self.build.figure.layers().as_ref()),
            [-step.y / dt, self.speed],
            (self.headings[1], self.acts.whole(), dt),
        );
        if self.tier != Tier::Near || self.beyond() {
            self.undress();
        } else if self.swings() {
            let mut pose = std::mem::take(&mut self.pose);
            self.whole_pose(1.0, &[], &mut pose);
            self.pose = pose;
            let floor = self.floor();
            let clothes = self.clothes.as_mut().expect("it swings");
            let mut moment = Moment {
                stands: Stands {
                    joints: &self.pose.model,
                    turned: self.build.turned(self.headings[1] + self.front),
                    floor,
                },
                by: self.went,
                turned: swung + turn,
                dt,
            };
            if self.falling.began_to_rise() {
                // They lie on the limbs, about another place.
                moment.turned = 0.0;
                clothes.put(moment);
            } else {
                clothes.step(moment);
            }
        }
    }

    /// Whether the renderer plays its model's clip, which this has not.
    fn beyond(&self) -> bool {
        self.doing.beyond(&self.able)
    }

    fn swings(&self) -> bool {
        self.clothes.as_ref().is_some_and(|clothes| clothes.swing())
    }

    /// Leave its clothes to the bones until they start again.
    fn undress(&mut self) {
        if let Some(clothes) = &mut self.clothes {
            clothes.stop();
        }
    }

    /// Start clothes that do not swing yet, as if they had come along in the last tick.
    fn dress(&mut self, dt: f32) {
        if self.tier != Tier::Near || self.beyond() {
            return self.undress();
        }
        if self.clothes.is_none() || self.swings() {
            return;
        }
        let mut before = Pose::default();
        self.whole_pose(0.0, &[], &mut before);
        let mut pose = std::mem::take(&mut self.pose);
        self.whole_pose(1.0, &[], &mut pose);
        self.pose = pose;
        let floor = self.floor();
        let Some(clothes) = &mut self.clothes else {
            return;
        };
        let playing = &self.rig.set().loops()[self.body.playing()];
        let pace = playing.own_speed() * size(self.build.placed);
        let [from, to] = self
            .headings
            .map(|heading| self.build.turned(heading + self.front));
        clothes.start(
            (
                playing.name(),
                if pace > 0.0 { self.speed / pace } else { 0.0 },
            ),
            Stands {
                joints: &before.model,
                turned: from,
                floor,
            },
            Moment {
                stands: Stands {
                    joints: &self.pose.model,
                    turned: to,
                    floor,
                },
                by: self.went,
                turned: 0.0,
                dt,
            },
        );
    }

    /// Go on from elsewhere at once, in the same stride and the same folds.
    fn put(&mut self, place: Place, dt: f32) {
        let turned = wrapped(place.heading - self.headings[1]);
        self.headings = [place.heading; 2];
        self.turning = 0.0;
        self.place = place;
        self.went = Vec3::ZERO;
        self.rode = (Vec3::ZERO, 0.0);
        self.prints.fill(None);
        let at = self.published(place, place.heading);
        self.body.put(&self.rig, at);
        if self.swings() {
            let mut pose = std::mem::take(&mut self.pose);
            self.whole_pose(1.0, &[], &mut pose);
            self.pose = pose;
            let floor = self.floor();
            let clothes = self.clothes.as_mut().expect("it swings");
            clothes.put(Moment {
                stands: Stands {
                    joints: &self.pose.model,
                    turned: self.build.turned(place.heading + self.front),
                    floor,
                },
                by: Vec3::ZERO,
                turned,
                dt,
            });
        }
    }

    /// How a picture `alpha` of the way through the last tick turns it.
    fn heading(&self, alpha: f32) -> f32 {
        let [from, to] = self.headings;
        from + (to - from) * alpha
    }

    /// What the last picture showed of it. Only a reader pays for the rays under its feet.
    fn look(&self) -> Option<FigureLook> {
        let mut look = self.look.clone()?;
        for (foot, own) in look.feet.iter_mut().enumerate() {
            own.gap = self.gap(foot);
        }
        Some(look)
    }

    /// How far the lower end of a planted foot is over the ground.
    fn gap(&self, foot: usize) -> f32 {
        let over = self.soles.get(foot).into_iter().flatten().flatten();
        let over = over.filter_map(|&point| self.body.clearance(point));
        over.reduce(f32::min).unwrap_or_default()
    }

    /// How large the figure is in the picture, in pixels, or `None` behind it.
    fn size(&self, (view, height): (View, f32)) -> Option<f32> {
        let tall = self.rig.leg_reach() * 2.0 * self.build.placed.y_axis.length();
        let away = self.place.at - Vec3::from_array(view.eye);
        let ahead = away.dot(Vec3::from_array(view.forward()));
        if ahead < -tall {
            return None;
        }
        let half = (view.fov.to_radians() * 0.5).tan();
        Some(tall * height * 0.5 / (half * ahead.max(view.near)))
    }

    /// Choose how finely the body is posed.
    fn choose(&mut self, seen: Option<(View, f32)>) {
        let tier = match seen {
            // A test's picture has no size, and asks of every foot.
            None => Tier::Near,
            Some(seen) => self
                .size(seen)
                .map_or(Tier::Far, |pixels| self.tier.select(pixels * WORTH)),
        };
        self.tier = tier;
    }

    /// Pose it `alpha` of the way through its last tick, unless a frame function `plays` a clip on
    /// it. The blows are in the world.
    fn pose(
        &mut self,
        alpha: f32,
        plays: bool,
        blows: impl Iterator<Item = Blow>,
        root: impl Fn() -> Option<Mat4>,
    ) {
        self.look = None;
        self.reach = 0.0;
        self.worn = false;
        self.joints.clear();
        if plays || self.beyond() {
            return;
        }
        let facing = self.heading(alpha);
        let to_model = Quat::from_rotation_y(facing + self.front).inverse();
        let flinches: Vec<_> = blows
            .map(|blow| Flinch {
                push: to_model * Vec3::from_array(blow.push),
                since: blow.since,
            })
            .collect();
        let mut pose = std::mem::take(&mut self.pose);
        self.whole_pose(alpha, &flinches, &mut pose);
        self.pose = pose;
        let model = &self.pose.model;
        self.joints.extend(model.iter().map(Mat4::to_cols_array_2d));
        if let Some(clothes) = self.clothes.as_mut().filter(|clothes| clothes.swing()) {
            // The points are about where it stands at the end of the tick, and the picture has it
            // on its way there.
            let back = Mat4::from_translation(self.went * (alpha - 1.0));
            let drawn = back * self.build.turned(facing + self.front);
            let furthest = clothes.frames(alpha, drawn.inverse(), &mut self.joints);
            self.reach = (furthest + self.went.length()) / size(self.build.placed);
            self.worn = true;
        }
        if !self.falling.is_up() || self.acts.under() != WALKS {
            // Lying, it is as wide as it is tall, and its box was made of it as it stands.
            let away = model.iter().map(|joint| joint.w_axis.truncate().length());
            let furthest = away.fold(0.0, f32::max) + LIMB;
            self.reach = self.reach.max(furthest);
        }
        let Some(root) = root() else {
            return;
        };
        let turned = root * Mat4::from_rotation_y(self.front) * self.build.placed;
        let legs = self.rig.set().legs();
        self.soles.clear();
        let feet = legs.iter().enumerate().map(|(leg, bones)| {
            let place = turned.transform_point3(model[bones.foot() as usize].w_axis.truncate());
            let holds = self.body.stands_on(leg).filter(|_| !self.acts.whole());
            let print = &mut self.prints[leg];
            let Some(Foothold {
                point,
                place: held,
                on,
            }) = holds.filter(|_| self.tier == Tier::Near)
            else {
                *print = None;
                self.soles.push(None);
                return FootLook {
                    planted: false,
                    place: place.to_array(),
                    slide: 0.0,
                    gap: 0.0,
                };
            };
            // What it stands on is on its way too.
            let to_go = self.stage.still_to_go(on, alpha);
            let points = Body::soles(&self.rig, leg, &self.pose);
            let points = points.map(|at| to_go.transform_point3(turned.transform_point3(at)));
            self.soles.push(Some(points));
            let own = self.stage.frame(on).inverse();
            let [held, here] = [held, points[point]].map(|at| own.transform_point3(at));
            // It lands once, however many pictures show it.
            let same = |print: &Print| {
                (print.point, print.on) == (point, on) && print.held.distance(held) < 0.005
            };
            let first = print.filter(same).map_or(here, |print| print.first);
            *print = Some(Print {
                point,
                on,
                held,
                first,
            });
            FootLook {
                planted: true,
                place: place.to_array(),
                slide: (here - first).with_y(0.0).length(),
                gap: 0.0,
            }
        });
        let feet = feet.collect();
        let facing = Quat::from_rotation_y(self.heading(alpha)) * Vec3::NEG_Z;
        self.look = Some(FigureLook {
            clip: self.rig.set().loops()[self.body.playing()]
                .name()
                .to_owned(),
            act: self.doing.act().and_then(|act| self.able.name(act)),
            speed: self.speed,
            facing: facing.to_array(),
            in_air: self.place.support == Support::Air,
            feet,
        });
    }
}

/// The pose of a body's walk alone.
fn lie(body: &Body, rig: &Locomotion, tier: Tier, mid: &mut MidPose, alpha: f32, pose: &mut Pose) {
    if tier == Tier::Near {
        body.pose(rig, alpha, pose);
    } else {
        mid.interpolate(rig, body.clip(rig, alpha), pose);
        pose.globals(rig.parents());
    }
}

impl Person {
    /// Its entity's values are in the rows of `handle`.
    fn stands_at(&mut self, handle: Handle) {
        let builds = self.samples.iter_mut().map(|sample| &mut sample.build);
        for known in builds.chain(self.walker.as_mut().map(|walker| &mut walker.build)) {
            known.handle = handle;
        }
    }

    /// It is `entity` now, and what it holds has other numbers too.
    #[cfg(feature = "multiplayer")]
    fn renumber(&mut self, entity: Entity, renumbered: &Renumbered) {
        self.hands = std::mem::take(&mut self.hands)
            .into_iter()
            .filter_map(|hand| hand.renumbered(renumbered))
            .collect();
        for sample in &mut self.samples {
            let changes = &mut sample.changes;
            changes.retain_mut(|change| change.renumber(renumbered));
        }
        if let Some(walker) = &mut self.walker {
            renumbered.keys(&mut walker.grips);
            walker.tread.who = entity;
        }
    }

    /// Stand in the same place of another game, with what that one has there to stand on.
    fn stand_in(&mut self, build: Build, stage: &Arc<Stage>) {
        self.stands_at(build.handle);
        if let Some(sample) = self.samples.back_mut() {
            sample.build = build;
            sample.stage = Arc::clone(stage);
        }
    }

    /// Walk through every sample up to `tick`.
    fn advance(
        &mut self,
        entity: Entity,
        gaits: &Gaits,
        tick: u64,
        dt: f32,
        seen: Option<(View, f32)>,
    ) {
        let coasted = self.walker.as_ref().is_some_and(|w| w.tier != Tier::Near);
        if let Some(walker) = &mut self.walker {
            walker.choose(seen);
        }
        while self
            .samples
            .front()
            .is_some_and(|sample| sample.tick <= tick)
        {
            let sample = self.samples.pop_front().expect("a sample");
            self.take(entity, gaits, &sample, dt);
            // The last one stays, for a body that is built only when its gaits have loaded.
            if self.samples.front().is_none_or(|next| next.tick > tick) {
                self.samples.push_front(sample);
                break;
            }
        }
        if let Some(walker) = &mut self.walker {
            if coasted && walker.tier == Tier::Near {
                walker.body.stand(&walker.rig);
            }
            walker.dress(dt);
        }
    }

    fn take(&mut self, entity: Entity, gaits: &Gaits, sample: &Sample, dt: f32) {
        let Some(cooked) = gaits.get(&sample.build.model) else {
            self.walker = None;
            return;
        };
        if let Some(walker) = self.walker.as_mut().filter(|walker| {
            walker.build == sample.build
                && Arc::ptr_eq(&walker.rig, &cooked.gaits)
                && walker.corrections.is_none()
                && sample.clock >= walker.clock
                && sample.clock - walker.clock <= MISSING + 1
        }) {
            let ticks = sample.clock - walker.clock;
            walker.clock = sample.clock;
            walker.doing = sample.doing;
            if ticks > 0 {
                walker.fall(&sample.fell, dt);
            }
            walker.ride(&sample.stage);
            if sample.cut && ticks > 0 {
                walker.put(sample.place, dt);
            } else {
                walker.walk(sample.place, ticks, dt);
            }
            if ticks > 0 {
                walker.grip(&sample.changes, entity);
            }
            return;
        }
        let mut walker = Walker::new(cooked, entity, sample, dt);
        walker.tier = self.walker.as_ref().map_or(Tier::Near, |last| last.tier);
        // At its own first tick, so that it hangs the same whichever picture is the first.
        walker.dress(dt);
        self.walker = Some(walker);
    }
}

impl People {
    /// Start what changed hands by the tick `clock` on its way.
    fn ease(&mut self, clock: u64) {
        while let Some((at, change)) = self.changes.front().copied() {
            if at > clock {
                break;
            }
            self.changes.pop_front();
            let grips = self.bodies.values().filter_map(|person| {
                let walker = person.walker.as_ref()?;
                Some(walker.grips.iter())
            });
            let mut own = [None; 2];
            for (_, reached) in grips.flatten().filter(|(thing, _)| *thing == change.thing) {
                match reached {
                    Reached::To(at) => own[0] = Some(*at),
                    Reached::From(at) => own[1] = Some(*at),
                }
            }
            let [to, from] = own;
            // A body that this screen does not have holds it where the world does.
            if to.is_none() && from.is_none() {
                continue;
            }
            self.easing.retain(|easing| easing.thing != change.thing);
            self.easing.push(Easing::new(&change, from, to, at));
        }
        for person in self.bodies.values_mut() {
            if let Some(walker) = &mut person.walker {
                walker.grips.clear();
            }
        }
    }
}

#[cfg(feature = "dev")]
impl People {
    /// Note how the picture just posed has every foot, for whoever looks for a bad step.
    fn keep_steps(&mut self, tick: u64) {
        let mut planted = 0;
        let turn = self.lately.turn;
        for (&who, person) in &mut self.bodies {
            let Some(walker) = &mut person.walker else {
                continue;
            };
            let Some(mut look) = walker.look.take() else {
                continue;
            };
            for foot in 0..look.feet.len() {
                if look.feet[foot].planted {
                    if (turn..turn + ASKED).contains(&planted) {
                        look.feet[foot].gap = walker.gap(foot);
                    }
                    planted += 1;
                }
            }
            self.lately.note(who, &look, tick);
            walker.look = Some(look);
        }
        self.lately.turn = if turn + ASKED < planted {
            turn + ASKED
        } else {
            0
        };
        let bodies = &self.bodies;
        self.lately.keep(|who| bodies.contains_key(&who));
    }
}

impl Host for People {
    #[cfg(any(feature = "dev", debug_assertions))]
    fn copy(&self) -> Box<dyn Host> {
        Box::new(Self {
            copied: true,
            ..self.clone()
        })
    }

    fn sample(&mut self, noted: Noted<'_>) {
        let Noted {
            standing,
            found,
            colliders,
            holding,
            fallen,
            seconds,
            rate,
        } = noted;
        let state = standing.state();
        let tick = standing.tick();
        let copied = std::mem::take(&mut self.copied) && self.tick == Some(tick);
        if !copied && self.tick.is_some_and(|last| tick <= last) {
            // The world went back, and what the bodies remember is still to come.
            self.bodies.clear();
            self.changes.clear();
            self.easing.clear();
        }
        self.tick = Some(tick);
        // A pause commits ticks in which the game's own clock stands still.
        let clock = state.tick_number(tick);
        if self.clock.replace(clock) == Some(clock) && !self.bodies.is_empty() && !copied {
            return;
        }
        let stage = Stage::new(&self.stage, standing, colliders, found, copied);
        let stage = Arc::new(stage);
        let before = std::mem::replace(&mut self.stage, Arc::clone(&stage));
        let changes = holding.changes.iter().map(|change| (clock, *change));
        self.changes.extend(changes);
        if self.changes.len() > MOST_CHANGES {
            self.changes.drain(..self.changes.len() - MOST_CHANGES);
        }
        let found: Vec<_> = found
            .iter()
            .filter(|(_, entity, _)| !state.tree.is_disabled(*entity))
            .collect();
        for &&(handle, entity, figure) in &found {
            let Some(model) = standing.read::<Model>(handle) else {
                continue;
            };
            let ends = standing.ends::<Transform3d>(handle, entity);
            let Some((id, placed)) = placed(&model, ends.now.scale.float()) else {
                continue;
            };
            let person = self.bodies.entry(entity).or_default();
            let climbs = figure.climbing;
            let build = Build {
                handle,
                model: id,
                placed,
                scale: ends.now.scale.float(),
                figure: figure.at_rest(),
            };
            person.hands = holding.of(entity).to_vec();
            if copied && !person.samples.is_empty() {
                person.stand_in(build, &stage);
                continue;
            }
            let fell = fallen.binary_search_by_key(&entity, |fallen| fallen.0);
            let fell = fell.map_or(Fell::Up, |at| fallen[at].1.clone());
            // Until the tick at which it falls it walks, over whatever it walks on.
            let down = fell != Fell::Up;
            let held = climbs || (std::mem::replace(&mut person.down, down) && down);
            let place = if held || standing.parent(entity).is_some() {
                Place::new(&ends.now, Support::Held, 0, climbs)
            } else {
                let shape = standing.read::<Collider3d>(handle);
                let last = person.last.map(|last| (last, &*before));
                Place::found(&ends.now, (&stage, &build, shape.as_ref()), last, seconds)
            };
            person.last = Some(place);
            if person.samples.len() == QUEUED {
                person.samples.pop_front();
            }
            let doing = Doing::read(&figure, &model, (clock, rate), |target, at| {
                sight(standing, target, at)
            });
            let own = |grip: &Option<Grip>| grip.is_some_and(|grip| grip.hand.figure == entity);
            let changes = holding.changes.iter();
            person.samples.push_back(Sample {
                tick,
                clock,
                stage: Arc::clone(&stage),
                place,
                build,
                cut: standing.cut(entity),
                doing,
                fell,
                changes: changes
                    .filter(|change| own(&change.to) || own(&change.from))
                    .copied()
                    .collect(),
            });
        }
        // One that is gone, or whose model is no longer a rigged one, leaves no body behind.
        let noted = |person: &Person| {
            let last = person.samples.back();
            last.is_some_and(|last| Arc::ptr_eq(&last.stage, &stage))
        };
        self.bodies.retain(|_, person| noted(person));
    }

    #[cfg(feature = "multiplayer")]
    fn renumber(&mut self, renumbered: &Renumbered) {
        renumbered.keys(&mut self.bodies);
        for (&entity, person) in &mut self.bodies {
            person.renumber(entity, renumbered);
        }
        self.changes
            .retain_mut(|(_, change)| change.renumber(renumbered));
        self.easing.retain_mut(|easing| {
            let now = renumbered.of(easing.thing);
            easing.thing = now.unwrap_or(easing.thing);
            now.is_some()
        });
        #[cfg(feature = "dev")]
        self.lately.renumber(renumbered);
    }

    #[cfg(feature = "multiplayer")]
    fn find(&mut self, rows: &dyn Fn(Entity) -> Option<Handle>) {
        for (&entity, person) in &mut self.bodies {
            if let Some(handle) = rows(entity) {
                person.stands_at(handle);
            }
        }
    }

    fn advance(&mut self, picture: Picture<'_>, turning: &mut HashMap<Entity, f32>) {
        turning.clear();
        let standing = picture.showing.standing;
        let tick = standing.tick();
        for (&entity, person) in &mut self.bodies {
            #[cfg(feature = "multiplayer")]
            if let Some(run) = person
                .samples
                .back()
                .and_then(|last| standing.runs(last.build.handle, entity, picture.showing.alpha))
            {
                person.run(entity, &self.gaits, &picture, run);
                person.turn(entity, picture.showing, turning);
                continue;
            }
            person.advance(entity, &self.gaits, tick, picture.dt, picture.seen);
            // A picture of a tick in which nothing moved shows the end of the last that did.
            let whole = person.samples.front().is_none_or(|last| last.tick != tick);
            person.alpha = if whole { 1.0 } else { picture.showing.alpha };
            person.turn(entity, picture.showing, turning);
        }
        let clock = standing.state().tick_number(tick);
        self.shows = (clock, picture.showing.alpha, picture.dt);
        self.ease(clock);
        for person in self.bodies.values_mut() {
            if let Some(walker) = &mut person.walker {
                walker.tread.take(&mut self.steps);
            }
        }
    }

    fn pose(&mut self, showing: Showing<'_>) {
        for (&entity, person) in &mut self.bodies {
            let Some(walker) = &mut person.walker else {
                continue;
            };
            let handle = walker.build.handle;
            let models = showing.looks.map(|looks| &looks.models);
            let dressing = models.and_then(|models| models.get(entity));
            let plays = dressing.is_some_and(ModelDressing::plays);
            let blows = models.into_iter().flat_map(|models| models.blows(entity));
            walker.pose(person.alpha, plays, blows, || {
                let stood = showing.shown::<Transform3d>(handle, entity)?;
                let axis =
                    |x, y, z| Vec3::from_array(stood.pose.rotation.rotate(vec3(x, y, z)).f32());
                Some(Mat4::from_cols(
                    axis(1, 0, 0).extend(0.0),
                    axis(0, 1, 0).extend(0.0),
                    axis(0, 0, 1).extend(0.0),
                    Vec3::from_array(stood.pose.position).extend(1.0),
                ))
            });
        }
        #[cfg(feature = "dev")]
        self.keep_steps(showing.standing.tick());
    }

    fn export(&mut self, looks: &mut Looks) {
        looks.sockets.clear();
        for person in self.bodies.values() {
            let Some(walker) = person.walker.as_ref().filter(|w| !w.joints.is_empty()) else {
                continue;
            };
            let (turned, scale) = (walker.build.turned(walker.front), walker.build.scale);
            for hand in &person.hands {
                if let Some(socket) = walker.able.socket(hand.socket) {
                    let at = hands::carried(socket, &walker.pose, &turned, scale);
                    looks.sockets.insert(hand.entity, at);
                }
            }
        }
        let (clock, alpha, dt) = self.shows;
        looks.eased.clear();
        self.easing
            .retain(|easing| match easing.left(clock, alpha, dt) {
                Some(left) => {
                    looks.eased.insert(easing.thing, left);
                    true
                }
                None => false,
            });
        if !(self.steps.is_empty() && looks.steps.is_empty()) {
            looks.steps = self.steps.drain(..).collect();
        }
    }

    fn gaits(&mut self, model: u128, cooked: Cooked) {
        let lent = self.lent.insert(model, Arc::clone(&cooked.gaits));
        if lent.is_some_and(|last| Arc::ptr_eq(&last, &cooked.gaits)) {
            return;
        }
        // When the renderer first has them depends on the machine. What was read from the store
        // until then is the same, and a body that walks with it goes on.
        if self.gaits.get(&model).is_none_or(|own| !own.same(&cooked)) {
            self.gaits.insert(model, cooked);
        }
    }

    fn read_gaits(&mut self, models: &Models, tell: bool) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        let Some(store) = &models.store else {
            return;
        };
        for (id, name) in &models.known {
            let Ok(name) = name else {
                continue;
            };
            if self.gaits.contains_key(id) {
                continue;
            }
            let cloths = models.cloths.get(id).map_or(&[][..], Vec::as_slice);
            let clips = models.clips.get(id).map_or(&[][..], Vec::as_slice);
            match open(store, name, cloths, clips) {
                Ok((gaits, garments, own)) => {
                    let able = Arc::new(Able::new(*id, &gaits, clips, &own));
                    let cooked = Cooked {
                        gaits,
                        garments,
                        able,
                    };
                    self.gaits.insert(*id, cooked);
                }
                Err(_) if !tell => {}
                Err(why) => crate::notice::say(&format!(
                    "Figure: the gaits of model {name:?} cannot be read from the cooked store: {why}. Run thrum check."
                )),
            }
        }
    }

    fn drawn(&self, entity: Entity) -> Option<Drawn<'_>> {
        let walker = self.bodies.get(&entity)?.walker.as_ref()?;
        Some(Drawn {
            front: walker.front,
            joints: &walker.joints,
            reach: walker.reach,
            worn: walker.worn,
        })
    }

    fn waits(&self, entity: Entity) -> Option<u128> {
        let person = self.bodies.get(&entity)?;
        let sample = person.samples.front()?;
        let model = sample.build.model;
        (person.walker.is_none() && !self.gaits.contains_key(&model)).then_some(model)
    }

    #[cfg(feature = "dev")]
    fn worst(&self, who: Option<Entity>, most: usize) -> Vec<Step> {
        self.lately.worst(who, most)
    }

    fn look(&self, entity: Entity) -> Option<FigureLook> {
        self.bodies.get(&entity)?.walker.as_ref()?.look()
    }

    fn cloth(&mut self, entity: Entity, part: ClothPart) -> Option<ClothLook> {
        let walker = self.bodies.get_mut(&entity)?.walker.as_mut()?;
        let drawn = walker.worn && walker.build.model == part.model;
        let clothes = walker.clothes.as_mut().filter(|_| drawn)?;
        clothes.look(part.name, walker.place.at)
    }
}

impl Person {
    /// Say how far the picture turns the figure from where the rules have it at that moment.
    fn turn(&self, entity: Entity, showing: Showing<'_>, turning: &mut HashMap<Entity, f32>) {
        let Some(walker) = &self.walker else {
            return;
        };
        let Some(place) = showing.place::<Transform3d>(walker.build.handle, entity) else {
            return;
        };
        // A carried figure is turned by what carries it.
        let carried = walker.place.support == Support::Held && !walker.place.climbs;
        if carried && walker.falling.is_up() {
            return;
        }
        let turn = wrapped(walker.heading(self.alpha) - heading(place.pose.rotation));
        if turn.abs() > 1e-5 {
            turning.insert(entity, turn);
        }
    }

    /// Follow the character that this screen runs ahead of the match.
    #[cfg(feature = "multiplayer")]
    fn run(
        &mut self,
        entity: Entity,
        gaits: &Gaits,
        picture: &Picture<'_>,
        run: crate::game::multiplayer::prediction::presentation::Run,
    ) {
        let Some(newest) = self.samples.pop_back() else {
            return;
        };
        self.samples.clear();
        let Some(cooked) = gaits.get(&newest.build.model) else {
            self.walker = None;
            self.samples.push_back(newest);
            return;
        };
        let standing = picture.showing.standing;
        let shape = standing.read::<Collider3d>(newest.build.handle);
        let stage = Arc::clone(&newest.stage);
        let found = |at: &Transform3d, last: Option<Place>, ticks: u64| {
            if newest.place.support == Support::Held {
                return Place::new(at, Support::Held, 0, newest.place.climbs);
            }
            #[expect(clippy::cast_precision_loss, reason = "at most a dozen ticks")]
            let seconds = picture.dt * ticks.max(1) as f32;
            // What it stood on has taken its last place along already.
            let last = last.map(|last| (last, &*stage));
            Place::found(at, (&stage, &newest.build, shape.as_ref()), last, seconds)
        };
        let coasted = self.walker.as_ref().is_some_and(|w| w.tier != Tier::Near);
        let current = self.walker.as_mut().filter(|walker| {
            walker.build == newest.build
                && Arc::ptr_eq(&walker.rig, &cooked.gaits)
                && (walker.corrections.is_none()
                    || run.tick.saturating_sub(walker.clock) <= MISSING + 1)
        });
        if let Some(walker) = current {
            walker.choose(picture.seen);
            walker.doing = newest.doing;
            if walker.fell != Some(newest.clock) {
                walker.fall(&newest.fell, picture.dt);
                walker.fell = Some(newest.clock);
            }
            walker.ride(&stage);
            // One that was the world's until now goes on from where the screen has it.
            let taken = walker.corrections.is_none();
            let ticks = if taken {
                1
            } else {
                run.tick.saturating_sub(walker.clock)
            };
            let moved = |to: &Transform3d, walker: &Walker| {
                Vec3::from_array(to.position.f32()) - walker.place.at
            };
            if taken || walker.corrections != Some(run.corrections) {
                let by = moved(if ticks == 0 { &run.to } else { &run.from }, walker);
                if ticks <= 1 {
                    walker.body.carry(by);
                    walker.place.at += by;
                }
                walker.corrections = Some(run.corrections);
            }
            if ticks > 0 && run.cut {
                walker.put(found(&run.to, None, 1), picture.dt);
            } else if ticks > 0 {
                let to = found(&run.to, Some(walker.place), ticks);
                walker.walk(to, ticks, picture.dt);
                if coasted && walker.tier == Tier::Near {
                    walker.body.stand(&walker.rig);
                }
            }
            walker.clock = run.tick;
            if self.handed != Some(newest.clock) {
                walker.grip(&newest.changes, entity);
                self.handed = Some(newest.clock);
            }
            walker.dress(picture.dt);
        } else {
            let sample = Sample {
                clock: run.tick,
                place: found(&run.to, None, 1),
                build: newest.build.clone(),
                stage: Arc::clone(&stage),
                changes: Vec::new(),
                fell: newest.fell.clone(),
                ..newest
            };
            let mut walker = Walker::new(cooked, entity, &sample, picture.dt);
            walker.corrections = Some(run.corrections);
            walker.dress(picture.dt);
            self.walker = Some(walker);
        }
        self.samples.push_back(newest);
        self.alpha = run.alpha;
    }
}

/// What a store has of a model: its gaits, its cloths and its clips.
type Read = (Arc<Locomotion>, Vec<Arc<Garment>>, Vec<Arc<Clip>>);

/// A browser's test has no disk to read gaits from.
#[cfg(target_arch = "wasm32")]
fn open(_: &Path, _: &str, _: &[String], _: &[(String, u128)]) -> Result<Read, String> {
    Err("a browser has no store on disk".to_owned())
}

/// Read a model's gaits, cloths and clips, and the skeleton they are for, from a cooked store.
#[cfg(not(target_arch = "wasm32"))]
fn open(
    store: &Path,
    name: &str,
    cloths: &[String],
    clips: &[(String, u128)],
) -> Result<Read, String> {
    use thrum_asset::{
        AssetStore, Profile,
        animation::{ClothRig, LocomotionSet, Skeleton, Skin},
    };
    let store = AssetStore::new(store);
    let words = |error: thrum_asset::AssetError| error.to_string();
    let head = store.read_head().map_err(words)?;
    let head = head.ok_or("nothing is cooked")?;
    let manifest = store.load_manifest(&head).map_err(words)?;
    let product = |part: &str| {
        let part = format!("{name}#{part}");
        let entry = manifest.resolve(&part, &[Profile::Portable]);
        let entry = entry.ok_or_else(|| format!("{part} is not in it"))?;
        store.map(&entry.product).map_err(words)
    };
    let skeleton = Skeleton::open(product("skeleton")?).map_err(words)?;
    let set = LocomotionSet::open(product("figure")?).map_err(words)?;
    let gaits = Locomotion::new(Arc::new(set), &skeleton).map_err(words)?;
    let mut garments = Vec::new();
    if !cloths.is_empty() {
        let skin = Skin::open(product("skin")?).map_err(words)?;
        for cloth in cloths {
            let rig = ClothRig::open(product(&format!("cloth.{cloth}"))?).map_err(words)?;
            let garment = Garment::new(rig, &skeleton, &skin).map_err(words)?;
            garments.push(Arc::new(garment));
        }
    }
    let clip = |(clip, _): &(String, u128)| {
        let clip = Clip::open(product(&format!("clip.{clip}"))?).map_err(words)?;
        Ok(Arc::new(clip))
    };
    let clips = clips.iter().map(clip).collect::<Result<_, String>>()?;
    Ok((Arc::new(gaits), garments, clips))
}

impl TestGame {
    /// The host of this game's figures, made when the first one is seen.
    pub(super) fn walk_figures(
        &mut self,
        found: &[(Handle, Entity, Figure)],
        colliders: &[(Handle, Entity, Collider3d)],
        sockets: &[(Handle, Entity, Socket)],
        fallen: &[(Entity, Fell)],
    ) {
        let figures = &mut self.screen.figures;
        if figures.host.is_none() {
            if found.is_empty() {
                return;
            }
            figures.host = make();
        }
        let Some(mut host) = figures.host.take() else {
            return;
        };
        let rate = self.authority.program.rate();
        #[expect(clippy::cast_precision_loss, reason = "a rate is a small number")]
        let seconds = 1.0 / rate as f32;
        let holding = self.holding(found, sockets);
        host.sample(Noted {
            standing: self.committed(),
            found,
            colliders,
            holding: &holding,
            fallen,
            seconds,
            rate,
        });
        self.screen.figures.host = Some(host);
    }

    /// What the figures hold at the tick just committed.
    fn holding(
        &self,
        found: &[(Handle, Entity, Figure)],
        sockets: &[(Handle, Entity, Socket)],
    ) -> Holding {
        let page = self.runtime.latest();
        let page = page.filter(|page| page.id().tick == self.runtime.tick());
        let Some(page) = page.filter(|_| !sockets.is_empty()) else {
            return Holding::default();
        };
        let state = &self.authority.state;
        let page = self
            .screen
            .standing(state, &self.runtime, Source::Page(&page));
        let walks = |entity: Entity| {
            let known = found.binary_search_by_key(&entity, |found| found.1);
            known.is_ok()
        };
        Holding::new(sockets, page, walks)
    }

    /// Bring every figure to the picture's moment and pose it.
    pub(in crate::game) fn draw_figures(
        &mut self,
        page: &thrum_core::sim::PublicationPage,
        alpha: f32,
        dt: f32,
        viewport: Option<[f32; 2]>,
    ) {
        // A world that was handed over whole, as a match hands one, has had no tick here yet.
        if self.screen.figures.sampled != Some(self.runtime.tick()) {
            self.sample_figures();
        }
        let Some(mut host) = self.screen.figures.host.take() else {
            return;
        };
        // The renderer lends its gaits from its second picture on. Until then, and in a test, they
        // come from the store.
        host.read_gaits(&self.screen.figures.models, !self.hosted);
        let mut turning = std::mem::take(&mut self.screen.looks.get_mut().turning);
        let seen = self.screen.view3d.zip(viewport.map(|[_, height]| height));
        let picture = Picture {
            showing: self.standing_on(page).showing(alpha, None),
            dt,
            seen,
        };
        host.advance(picture, &mut turning);
        self.screen.looks.get_mut().turning = turning;
        let looks: std::cell::Ref<'_, Looks> = self.screen.looks.borrow();
        host.pose(self.standing_on(page).showing(alpha, Some(&looks)));
        drop(looks);
        host.export(self.screen.looks.get_mut());
        self.screen.figures.host = Some(host);
    }

    fn standing_on<'a>(&'a self, page: &'a thrum_core::sim::PublicationPage) -> Standing<'a> {
        self.screen
            .standing(&self.authority.state, &self.runtime, Source::Page(page))
    }
}
