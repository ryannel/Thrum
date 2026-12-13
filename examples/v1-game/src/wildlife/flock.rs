//! The flock: flyers with the flock terms in three dimensions that follow
//! a point circling the stand, kept in an altitude band over the ground, the
//! canopy the stand stands in for, and the ground a look ahead finds.

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateEncode, folded_random},
    sim::Executor,
};
use thrum_npc::{
    Band, GatherCounts, Group, Limits, NeighbourPass, Weighted, altitude_band, arrive, combine,
    keep_apart, keep_together, match_heading, seek,
};
use thrum_sim3d::{Collider, ColliderIndex, FixedLevel, Shape, Vector3};

use super::{Errand, dt, flat, n, num};
use crate::navigation::NavValley;

/// Stable ids of the flock's birds start here.
const FIRST_ID: u64 = 9_001;
/// Points round the circuit.
const CIRCUIT: usize = 16;
/// Cosine and sine of a sixteenth of a turn, as binary32 literals.
const STEP_COS: f32 = 0.923_879_5;
const STEP_SIN: f32 = 0.382_683_43;

/// How many birds, where they circle and how high.
#[derive(Clone, Copy, Debug)]
pub struct FlockPlan {
    /// Birds.
    pub count: u32,
    /// Middle of the circuit, across the ground.
    pub centre: [f32; 2],
    /// Radius of the circuit.
    pub radius: f32,
    /// Seconds for the point the flock follows to go once round.
    pub period: f32,
    /// The stand's lowest and highest corner across the ground: the canopy covers it.
    pub canopy: [[f32; 2]; 2],
    /// Height of the canopy above the ground.
    pub canopy_height: f32,
    /// Heights above the ground, or the canopy over the stand, the flock keeps between.
    pub band: [f32; 2],
    /// The keyed random function's seed for starts, paces and weights.
    pub seed: u64,
}

impl FlockPlan {
    /// The proving ground's flock: 56 birds circling the stand and out over the ridge.
    #[must_use]
    pub fn circling() -> Self {
        Self {
            count: 56,
            centre: [24.0, 8.0],
            radius: 17.0,
            period: 16.0,
            canopy: [[9.0, -3.0], [32.0, 20.0]],
            canopy_height: 4.0,
            band: [7.0, 14.0],
            seed: 0x464c_4f43_0003,
        }
    }
}

/// A bird's own pace and weights, drawn once.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tuning {
    speed: Number,
    /// Follow, keep apart, match heading, keep together.
    weights: [Number; 4],
    /// How far ahead of or behind the circling point this bird aims.
    lead: Number,
}

/// One bird.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bird {
    /// The character.
    pub id: StableId,
    /// Where it is.
    pub position: Vector3,
    /// Its committed velocity.
    pub velocity: Vector3,
    /// The perch it is sent to, if any: it flies there and sits facing the perch's way.
    pub perch: Option<Errand>,
    /// Whether it sits on its perch.
    pub perched: bool,
    tuning: Tuning,
}

/// What one tick of the flock did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlockCounts {
    /// This tick's neighbour pass.
    pub gather: GatherCounts,
    /// Ground questions the look ahead asked this tick.
    pub ground_questions: u64,
    /// Birds the floor guard lifted this tick.
    pub guarded: u64,
}

/// How near its perch a bird comes before it sits on it.
const PERCH_REACH: f32 = 0.2;

/// A bird's velocity towards its perch: it slows as it comes in, turning by at most what its
/// limits allow.
fn to_perch(me: &Bird, at: Vector3) -> Vector3 {
    let speed = me.tuning.speed * num(0.7);
    let wanted = arrive(me.position, at, speed, n(5), dt());
    let limits = Limits::new(speed, n(8), Number::ONE / n(2), dt()).expect("perching limits");
    limits.apply(me.velocity, wanted)
}

/// The least part of its own pace a bird flies at across the ground.
const LEAST_PACE: f32 = 0.5;

/// The level part of a bird's next velocity. The change towards the wanted
/// velocity is capped at `change`, as `Limits` caps it, so the steering terms'
/// tick-to-tick scatter in a dense flock smooths out. Its part along the
/// heading sets the pace, held between [`LEAST_PACE`] of `speed` and `speed`;
/// its part across turns the bird. When the target is behind, braking the
/// least pace holds back turns the bird towards the wanted side instead, so a bird whose target is behind
/// wheels round rather than slowing to a hover and snapping about.
fn fly_level(previous: Vector3, wanted: Vector3, speed: Number, change: Number) -> Vector3 {
    let least = speed * num(LEAST_PACE);
    let was = Vector3::new(previous.x, Number::ZERO, previous.z);
    let mut goal = Vector3::new(wanted.x, Number::ZERO, wanted.z);
    if goal.length() > speed {
        goal = goal / goal.length() * speed;
    }
    let tiny = Number::ONE / n(100);
    if was.length() <= tiny {
        return if goal.length() > tiny {
            goal / goal.length() * least
        } else {
            Vector3::new(least, Number::ZERO, Number::ZERO)
        };
    }
    let pace = was.length();
    let heading = was / pace;
    let left = Vector3::new(-heading.z, Number::ZERO, heading.x);
    let mut step = goal - was;
    if step.length() > change {
        step = step / step.length() * change;
    }
    let free = pace + step.dot(heading);
    let next = free.max(least).min(speed);
    // Only a target behind turns the held braking across; a bird that only
    // wants to go slower keeps its least pace.
    let held = if goal.dot(heading) < Number::ZERO {
        (next - free).max(Number::ZERO)
    } else {
        Number::ZERO
    };
    let side = if goal.dot(left) < Number::ZERO {
        -Number::ONE
    } else {
        Number::ONE
    };
    let across = step.dot(left) + held * side;
    let turned = heading * next + left * across;
    turned / turned.length() * next
}

/// The flock and its passes' scratch.
pub struct Flock {
    plan: FlockPlan,
    circuit: [Vector3; CIRCUIT],
    birds: Vec<Bird>,
    ticks: u64,
    counts: FlockCounts,
    colliders: Vec<Collider>,
    members: Vec<(u32, Vector3)>,
    index: ColliderIndex,
    pass: NeighbourPass,
    wanted: Vec<Vector3>,
}

fn group() -> Group {
    Group {
        radius: n(8),
        count: 7,
    }
}

impl Flock {
    /// The flock spread round the start of its circuit, flying along it.
    #[must_use]
    pub fn new(valley: &NavValley, plan: FlockPlan) -> Self {
        let fixed = valley.fixed(false);
        let mut circuit = [Vector3::ZERO; CIRCUIT];
        let (cos, sin) = (num(STEP_COS), num(STEP_SIN));
        let (mut x, mut z) = (num(plan.radius), Number::ZERO);
        for point in &mut circuit {
            *point = Vector3::new(
                num(plan.centre[0]) + x,
                Number::ZERO,
                num(plan.centre[1]) + z,
            );
            (x, z) = (x * cos - z * sin, x * sin + z * cos);
        }
        let mut flock = Self {
            plan,
            circuit,
            birds: Vec::new(),
            ticks: 0,
            counts: FlockCounts::default(),
            colliders: Vec::new(),
            members: Vec::new(),
            index: ColliderIndex::default(),
            pass: NeighbourPass::default(),
            wanted: Vec::new(),
        };
        let start = flock.carrot(0, Number::ZERO);
        let along = flock.carrot(0, Number::ONE) - start;
        let along = flat(along) / flat(along).length();
        for i in 0..plan.count {
            let id = StableId(u128::from(FIRST_ID + u64::from(i)));
            let draw = |stream: u32| folded_random(plan.seed, 0, id.0, stream) - Number::ONE / n(2);
            let tuning = Tuning {
                speed: n(8) + draw(0) * n(3),
                weights: [1, 2, 3, 4]
                    .map(|stream| Number::ONE + draw(stream) * (Number::ONE / n(2))),
                lead: draw(5) * n(6),
            };
            let offset = Vector3::new(draw(6) * n(14), draw(7) * n(4), draw(8) * n(14));
            let mut position = start + offset;
            let surface = flock.surface(fixed, position.x, position.z);
            position.y = surface + num(f32::midpoint(plan.band[0], plan.band[1])) + offset.y;
            flock.birds.push(Bird {
                id,
                position,
                velocity: along * tuning.speed,
                perch: None,
                perched: false,
                tuning,
            });
        }
        flock
    }

    /// The point the flock follows `seconds` after `tick`, on straight runs between the circuit's points.
    fn carrot(&self, tick: u64, seconds: Number) -> Vector3 {
        let period = num(self.plan.period);
        let time = n(i32::try_from(tick % 1_000_000).unwrap_or(0)) * dt() + seconds;
        let laps = time / period;
        let turn = (laps - laps.floor()) * n(i32::try_from(CIRCUIT).expect("sixteen"));
        let whole = turn.floor();
        let part = turn - whole;
        let at = |k: Number| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "below sixteen"
            )]
            let k = f32::from_bits(k.to_bits()) as usize % CIRCUIT;
            self.circuit[k]
        };
        let (a, b) = (at(whole), at(whole + Number::ONE));
        a + (b - a) * part
    }

    /// The height the flock's band is measured from: the ground, or the
    /// canopy over the stand.
    fn surface(&self, level: &FixedLevel, x: Number, z: Number) -> Number {
        let ground = super::ground(level, x, z).unwrap_or(Number::ZERO);
        let [[x0, z0], [x1, z1]] = self.plan.canopy;
        let over = x >= num(x0) && x <= num(x1) && z >= num(z0) && z <= num(z1);
        if over {
            ground + num(self.plan.canopy_height)
        } else {
            ground
        }
    }

    /// One tick: the neighbour pass, steering, then each bird moves by its intent.
    ///
    /// # Panics
    /// Panics on a flock of more than `u32::MAX` birds.
    pub fn tick(&mut self, level: &FixedLevel) {
        self.ticks += 1;
        let executor = Executor::serial();
        self.colliders.clear();
        self.members.clear();
        for (slot, bird) in self.birds.iter().enumerate() {
            let slot = u32::try_from(slot).expect("a small flock");
            self.colliders.push(Collider {
                slot,
                shape: Shape::Sphere {
                    center: bird.position,
                    radius: Number::ONE / n(4),
                },
            });
            self.members.push((slot, bird.position));
        }
        self.index.build(&self.colliders).expect("flock index");
        let mut counts = FlockCounts {
            gather: self
                .pass
                .gather_3d(group(), &self.index, &self.members, executor)
                .expect("neighbour pass"),
            ..FlockCounts::default()
        };
        let band = Band {
            floor: num(self.plan.band[0]),
            ceiling: num(self.plan.band[1]),
        };
        self.wanted.clear();
        for (i, me) in self.birds.iter().enumerate() {
            if let Some(perch) = me.perch {
                self.wanted.push(if me.perched {
                    Vector3::ZERO
                } else {
                    to_perch(me, perch.at)
                });
                continue;
            }
            let tuning = me.tuning;
            let speed = tuning.speed;
            let list = self.pass.list(i);
            let places = list.iter().map(|e| self.birds[e.slot as usize].position);
            let velocities = list.iter().map(|e| self.birds[e.slot as usize].velocity);
            let [follow, apart, heading, together] = tuning.weights;
            // The highest of the surface below and one and two seconds ahead.
            let ahead = flat(me.velocity);
            let surface = [Number::ZERO, Number::ONE, n(2)]
                .into_iter()
                .map(|s| {
                    let p = me.position + ahead * s;
                    self.surface(level, p.x, p.z)
                })
                .fold(n(-10_000), Number::max);
            counts.ground_questions += 3;
            let carrot = self.carrot(self.ticks, tuning.lead + n(2));
            let target = Vector3::new(carrot.x, me.position.y, carrot.z);
            let terms = [
                Weighted {
                    weight: follow,
                    velocity: seek(me.position, target, speed),
                },
                Weighted {
                    weight: apart * n(2),
                    velocity: keep_apart(me.position, places.clone(), n(3), speed),
                },
                Weighted {
                    weight: heading / n(2),
                    velocity: match_heading(velocities),
                },
                Weighted {
                    weight: together / n(2),
                    velocity: keep_together(me.position, places, n(8), speed),
                },
                Weighted {
                    weight: n(4),
                    velocity: altitude_band(me.position, surface, band, speed),
                },
            ];
            let limits = Limits::new(speed, n(10), Number::ONE / n(3), dt()).expect("flock limits");
            // A bird flies on: Limits sets its climb or descent, and across
            // the ground it turns its heading by at most the turn limit at a
            // pace no lower than half its own, so it never hovers,
            // brakes to reverse or snaps round.
            let wanted = combine(&terms);
            let climb = limits.apply(me.velocity, wanted).y;
            let flown = fly_level(me.velocity, wanted, speed, n(10) * dt())
                + Vector3::new(Number::ZERO, climb, Number::ZERO);
            self.wanted.push(flown);
        }
        let mut birds = std::mem::take(&mut self.birds);
        for (bird, velocity) in birds.iter_mut().zip(&self.wanted) {
            let mut velocity = *velocity;
            if let Some(perch) = bird.perch {
                // Bound for a perch or on it: no floor guard, it comes down to the post's top.
                let next = bird.position + velocity * dt();
                if bird.perched || (next - perch.at).length() <= num(PERCH_REACH) {
                    bird.perched = true;
                    bird.position = perch.at;
                    bird.velocity = Vector3::ZERO;
                } else {
                    bird.position = next;
                    bird.velocity = velocity;
                }
                continue;
            }
            let mut position = bird.position + velocity * dt();
            // The floor guard: steering looks ahead for rising ground, and a
            // bird it was too slow for is lifted to the guard height, its
            // descent stopped, rather than flying into a hillside.
            let guard = self.surface(level, position.x, position.z) + n(2);
            if position.y < guard {
                position.y = guard;
                velocity.y = velocity.y.max(Number::ZERO);
                counts.guarded += 1;
            }
            bird.position = position;
            bird.velocity = velocity;
        }
        self.birds = birds;
        self.counts = counts;
    }

    /// Send a bird to a perch: it leaves the flock, flies there and sits.
    pub fn send(&mut self, j: usize, perch: Errand) {
        let bird = &mut self.birds[j];
        bird.perch = Some(perch);
        bird.perched = false;
    }

    /// Send a bird from its perch back to the flock: it takes off up and out the way it faces.
    pub fn send_back(&mut self, j: usize) {
        let bird = &mut self.birds[j];
        let Some(perch) = bird.perch.take() else {
            return;
        };
        if bird.perched {
            bird.velocity = perch.facing * n(3) + Vector3::new(Number::ZERO, n(3), Number::ZERO);
        }
        bird.perched = false;
    }

    /// The birds.
    #[must_use]
    pub fn birds(&self) -> &[Bird] {
        &self.birds
    }

    /// What the last tick did.
    #[must_use]
    pub fn counts(&self) -> FlockCounts {
        self.counts
    }

    /// The height a bird at a place must keep above: the ground, or the canopy over the stand.
    pub fn floor_at(&self, level: &FixedLevel, x: Number, z: Number) -> Number {
        self.surface(level, x, z)
    }
}

impl StateEncode for Flock {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.ticks.encode(digest);
        for bird in &self.birds {
            bird.id.0.encode(digest);
            [bird.position.x, bird.position.y, bird.position.z].encode(digest);
            [bird.velocity.x, bird.velocity.y, bird.velocity.z].encode(digest);
            bird.perch
                .map_or([Number::ZERO; 3], |p| [p.at.x, p.at.y, p.at.z])
                .encode(digest);
            bird.perched.encode(digest);
        }
    }
}
