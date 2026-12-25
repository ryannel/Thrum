//! Points and lengths, one pass a sub-step (XPBD, Macklin and others, "Small Steps", 2019).

use thrum_core::profile::{Digest, Number, StateEncode as _};
use thrum_sim3d::Vector3;

use crate::{Length, Limb, Net, Share, limb::Cone, net::add_outer};

const fn number(value: f32) -> Number {
    Number::literal(value)
}

/// Metres a second, each second.
const GRAVITY: Number = number(9.81);
/// The share of its speed a point loses in a second.
const DAMPING: Number = number(0.4);
/// How fast the air speeds up a square metre of a kilogram that lies across it, for each metre a
/// second of wind and each more than [`STILL_AIR`].
const AIR: Number = number(0.17);
/// The drag of still air, as so much wind. Without it a curtain goes on swinging for ever.
const STILL_AIR: Number = number(2.0);
/// The most of its speed across itself that cloth takes from the air in one sub-step.
const MOST_AIR: Number = number(0.5);
/// A point slower than this comes to rest, in metres a second.
const REST: Number = number(0.03);
/// How soon it does, a second.
const REST_RATE: Number = number(20.0);
/// How hard a thread resists being squeezed, in newtons a metre: real cloth buckles there.
const SQUEEZE: Number = number(3_000.0);
/// A point hangs at most this much further from the nearest held one than its way along the cloth.
const LEASH: Number = number(1.02);
/// How much a limb rubs, and the floor.
const RUB: Number = number(0.3);
const FLOOR_RUB: Number = number(0.5);
/// How far over the floor cloth lies, in metres.
const FLOOR_REACH: Number = number(0.01);
/// Pairs of a point and a limb are gathered with this much to spare, in metres.
const SPARE: Number = number(0.03);
/// The most of a wearer's change of speed that cloth feels, in metres a second each second. A
/// character in a game starts, stops and lands harder than people can, and wool that felt it all
/// would fly up over the shoulders inside out.
const FELT: Number = number(6.0);

/// What cloth is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fabric {
    /// Kilograms a square metre.
    pub weight: Number,
    /// How hard it resists a fold between points 6 cm apart, in newtons a metre.
    pub bend: Number,
    /// How much of the air it catches, 0 to 1.
    pub air: Number,
}

impl Fabric {
    /// Cloaks: heavy and soft.
    pub const WOOL: Self = Self {
        weight: number(0.5),
        bend: number(1_000.0),
        air: Number::ONE,
    };

    /// The fabric of this name, as files write it.
    pub fn named(name: &str) -> Option<Self> {
        (name == "WOOL").then_some(Self::WOOL)
    }
}

/// Where a wearer went in a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Went {
    /// How far.
    pub by: Vector3,
    /// The sine and the cosine of the part of its turn that cloth does not feel, about the up axis.
    pub turned: [Number; 2],
    /// It was put elsewhere, and the cloth with it, by `turned` and without feeling any of it.
    pub put: bool,
}

impl Went {
    /// It stayed where it was.
    pub const NOWHERE: Self = Self {
        by: Vector3::ZERO,
        turned: [Number::ZERO, Number::ONE],
        put: false,
    };
}

/// Whoever wears a cloth, at one tick. All places are in metres from where the wearer stands.
#[derive(Debug, Clone, Copy)]
pub struct Wearer<'a> {
    /// Where it went since the last tick.
    pub went: Went,
    /// Its limbs, as many as the net keeps out of.
    pub limbs: &'a [Limb],
    /// Where it takes the points the net holds, in that order.
    pub held: &'a [Vector3],
    /// How far cloth keeps from its limbs.
    pub reach: Number,
    /// The wind, in metres a second.
    pub wind: Vector3,
    /// The height of the floor, if it stands on one.
    pub floor: Option<Number>,
}

#[inline]
pub(crate) fn length(of: Vector3) -> Number {
    of.dot(of).sqrt()
}

/// `of` with a length of one, or zero.
pub(crate) fn unit(of: Vector3) -> Vector3 {
    let long = length(of);
    if long > number(1e-12) {
        of / long
    } else {
        Vector3::ZERO
    }
}

fn turn([sine, cosine]: [Number; 2], of: Vector3) -> Vector3 {
    Vector3::new(
        of.x * cosine + of.z * sine,
        of.y,
        of.z * cosine - of.x * sine,
    )
}

fn between(from: Vector3, to: Vector3, share: Number) -> Vector3 {
    from + (to - from) * share
}

/// A limb in one sub-step: where it is, and how far each end goes in it.
#[derive(Debug, Clone, Copy)]
struct Moving {
    cone: Cone,
    goes: [Vector3; 2],
}

/// Where the points of one cloth are.
#[derive(Debug, Clone)]
pub struct Cloth {
    /// From where the wearer stands at the last tick.
    places: Vec<Vector3>,
    speeds: Vec<Vector3>,
    /// Where the points were a tick ago, from where the wearer stands now.
    before: Vec<Vector3>,
    /// The wearer's speed as the cloth feels it.
    felt: Vector3,
    held: Vec<Vector3>,
    limbs: Vec<Limb>,
    // Room that a step reuses.
    was: Vec<Vector3>,
    normals: Vec<Vector3>,
    near: Vec<(u32, u32)>,
    near_faces: Vec<(u32, u32)>,
    marks: Vec<u64>,
    moving: Vec<Moving>,
}

impl Cloth {
    /// A cloth whose points are at `places` and go at `speed` with their wearer, as it feels it.
    ///
    /// # Panics
    /// `places` is not one for each point, or `wearer` does not have the net's limbs and held points.
    pub fn new(net: &Net, places: &[Vector3], speed: Vector3, wearer: &Wearer<'_>) -> Self {
        assert_eq!(places.len(), net.points(), "a place for each point");
        assert_eq!(wearer.limbs.len(), net.limbs, "the net's limbs");
        assert_eq!(wearer.held.len(), net.held.len(), "the net's held points");
        let mut places = places.to_vec();
        for (&point, &at) in net.held.iter().zip(wearer.held) {
            places[point as usize] = at;
        }
        Self {
            speeds: vec![speed; places.len()],
            before: places.clone(),
            felt: speed,
            held: wearer.held.to_vec(),
            limbs: wearer.limbs.to_vec(),
            was: Vec::new(),
            normals: Vec::new(),
            near: Vec::new(),
            near_faces: Vec::new(),
            marks: Vec::new(),
            moving: Vec::new(),
            places,
        }
    }

    /// Where each point is, from where the wearer stands.
    pub fn places(&self) -> &[Vector3] {
        &self.places
    }

    /// Where each point was a tick ago, from where the wearer stands now.
    pub fn before(&self) -> &[Vector3] {
        &self.before
    }

    /// How fast each point goes, in metres a second.
    pub fn speeds(&self) -> &[Vector3] {
        &self.speeds
    }

    /// The speed of its wearer as it feels it, in metres a second.
    pub fn felt(&self) -> Vector3 {
        self.felt
    }

    /// Its wearer's limbs at the last tick.
    pub fn limbs(&self) -> &[Limb] {
        &self.limbs
    }

    /// Whether every point is somewhere.
    pub fn is_finite(&self) -> bool {
        let of = self.places.iter().chain(&self.speeds);
        of.flat_map(|of| [of.x, of.y, of.z])
            .all(|number| number.is_finite())
    }

    /// Fold every number that a later step reads into `digest`.
    pub fn digest(&self, digest: &mut Digest<'_>) {
        for of in self.places.iter().chain(&self.speeds).chain([&self.felt]) {
            for number in [of.x, of.y, of.z] {
                number.encode(digest);
            }
        }
    }

    /// Bring the cloth to the tick at which its wearer is as given, `dt` seconds after the last, in
    /// sub-steps of which there are `pace` in a second.
    ///
    /// # Panics
    /// `wearer` does not have the net's limbs and held points.
    pub fn step(&mut self, net: &Net, fabric: &Fabric, wearer: &Wearer<'_>, dt: Number, pace: i32) {
        assert_eq!(wearer.limbs.len(), net.limbs, "the net's limbs");
        assert_eq!(wearer.held.len(), net.held.len(), "the net's held points");
        self.carry(&wearer.went, dt);
        if wearer.went.put {
            self.hang_from(net, wearer);
            return;
        }
        self.face(net);
        self.gather(net, wearer, dt);
        let count = (dt * Number::from_i32(pace)).round().to_i32().max(1);
        let steps = Number::from_i32(count);
        let h = dt / steps;
        let matter = Matter::new(net, fabric, h);
        for step in 1..=count {
            let share = Number::from_i32(step) / steps;
            self.fly(net, &matter, wearer, h);
            for ((&point, &from), &to) in net.held.iter().zip(&self.held).zip(wearer.held) {
                self.places[point as usize] = between(from, to, share);
            }
            self.pull(net, &matter);
            self.keep_out(net, wearer, share, Number::ONE / steps);
            let (rate, calm) = (Number::ONE / h, REST_RATE * h);
            for ((speed, &at), &was) in self.speeds.iter_mut().zip(&self.places).zip(&self.was) {
                *speed = (at - was) * rate;
                let pace = length(*speed);
                if pace < REST {
                    *speed = *speed * (Number::ONE - calm * (Number::ONE - pace / REST));
                }
            }
        }
        self.limbs.copy_from_slice(wearer.limbs);
        self.held.copy_from_slice(wearer.held);
    }

    /// Take all that the last tick left to where the wearer stands now, and along with what it did
    /// beyond what cloth feels.
    fn carry(&mut self, went: &Went, dt: Number) {
        let turned = |of: Vector3| turn(went.turned, of);
        self.before.clear();
        if went.put {
            self.felt = turned(self.felt);
            for (place, speed) in self.places.iter_mut().zip(&mut self.speeds) {
                *place = turned(*place);
                *speed = turned(*speed);
            }
            return;
        }
        self.before
            .extend(self.places.iter().map(|&place| place - went.by));
        let gained = went.by / dt - self.felt;
        let most = FELT * dt;
        let size = length(gained);
        self.felt = if size > most {
            self.felt + gained * (most / size)
        } else {
            went.by / dt
        };
        let along = self.felt * dt;
        let carried = |of: Vector3| turned(of) - along;
        let limbs = self.limbs.iter_mut().flat_map(|limb| &mut limb.ends);
        for place in self.places.iter_mut().chain(&mut self.held).chain(limbs) {
            *place = carried(*place);
        }
        for speed in &mut self.speeds {
            *speed = turned(*speed);
        }
    }

    /// Go along with the held points, which may be elsewhere on a wearer who stands another way: all
    /// points by as much, so that the cloth hangs from there as it did.
    fn hang_from(&mut self, net: &Net, wearer: &Wearer<'_>) {
        let count = Number::from_i32(i32::try_from(net.held.len()).unwrap_or(i32::MAX));
        let held = net.held.iter().zip(wearer.held);
        let by = held.fold(Vector3::ZERO, |sum, (&point, &at)| {
            sum + (at - self.places[point as usize]) / count
        });
        for place in &mut self.places {
            *place = *place + by;
        }
        for (&point, &at) in net.held.iter().zip(wearer.held) {
            self.places[point as usize] = at;
        }
        self.before.clone_from(&self.places);
        self.limbs.copy_from_slice(wearer.limbs);
        self.held.copy_from_slice(wearer.held);
    }

    /// The way each point faces.
    fn face(&mut self, net: &Net) {
        normals(net, &self.places, &mut self.normals);
    }

    /// Find the pairs of a point and a limb, and of a face and a limb, that can meet in this tick.
    fn gather(&mut self, net: &Net, wearer: &Wearer<'_>, dt: Number) {
        self.near.clear();
        self.near_faces.clear();
        self.marks.clear();
        self.marks.resize(self.places.len(), 0);
        for (index, (to, from)) in (0_u32..).zip(wearer.limbs.iter().zip(&self.limbs)) {
            let goes = |end: usize| length(to.ends[end] - from.ends[end]);
            let reach = goes(0).max(goes(1)) + SPARE + wearer.reach;
            let cone = to.cone();
            for (point, (&at, &speed)) in (0_u32..).zip(self.places.iter().zip(&self.speeds)) {
                if net.free[point as usize] && cone.touch(at).deep > -(reach + length(speed) * dt) {
                    self.near.push((index, point));
                    self.marks[point as usize] |= 1 << index;
                }
            }
        }
        for (index, face) in (0_u32..).zip(&net.faces) {
            let mut limbs = face
                .iter()
                .fold(0, |limbs, &point| limbs | self.marks[point as usize]);
            while limbs != 0 {
                self.near_faces.push((limbs.trailing_zeros(), index));
                limbs &= limbs - 1;
            }
        }
    }

    /// Move each free point by its speed, gravity and the air.
    fn fly(&mut self, net: &Net, matter: &Matter, wearer: &Wearer<'_>, h: Number) {
        self.was.clone_from(&self.places);
        let fall = Vector3::new(Number::ZERO, -GRAVITY * h, Number::ZERO);
        for (point, place) in self.places.iter_mut().enumerate() {
            if !net.free[point] {
                continue;
            }
            let mut speed = (self.speeds[point] + fall) * matter.keeps;
            let normal = self.normals[point];
            let blows = (wearer.wind - speed).dot(normal);
            let takes = (matter.air * (blows.abs() + STILL_AIR)).min(MOST_AIR);
            speed = speed + normal * (blows * takes);
            *place = *place + speed * h;
        }
    }

    /// Bring every length back to its own, one after another.
    fn pull(&mut self, net: &Net, matter: &Matter) {
        for &Length {
            points,
            rest,
            bends,
        } in &net.lengths
        {
            let [a, b] = points.map(|point| point as usize);
            let [free_a, free_b] = [net.free[a], net.free[b]];
            let shares = match (free_a, free_b) {
                (true, true) => [matter.light; 2],
                (true, false) => [matter.light, Number::ZERO],
                (false, true) => [Number::ZERO, matter.light],
                (false, false) => continue,
            };
            let way = self.places[b] - self.places[a];
            let long = length(way);
            let gives = match (long < rest, bends) {
                (_, true) => matter.bends,
                (true, false) => matter.squeezes,
                (false, false) => Number::ZERO,
            };
            let resists = (shares[0] + shares[1] + gives) * long;
            if resists > number(1e-12) {
                let by = way * ((long - rest) / resists);
                self.places[a] = self.places[a] + by * shares[0];
                self.places[b] = self.places[b] - by * shares[1];
            }
        }
        for leash in &net.leashes {
            let [point, held] = leash.points.map(|point| point as usize);
            let way = self.places[point] - self.places[held];
            let most = leash.rest * LEASH;
            let square = way.dot(way);
            if square > most * most {
                self.places[point] = self.places[held] + way * (most / square.sqrt());
            }
        }
    }

    /// Push points, and the middles of faces, out of the limbs and the floor.
    fn keep_out(&mut self, net: &Net, wearer: &Wearer<'_>, share: Number, part: Number) {
        self.moving.clear();
        self.moving.extend(
            self.limbs
                .iter()
                .zip(wearer.limbs)
                .map(|(from, to)| Moving {
                    cone: from.toward(to, share).thicker(wearer.reach).cone(),
                    goes: [0, 1].map(|end| (to.ends[end] - from.ends[end]) * part),
                }),
        );
        // Where a body lies there is no room under it. What it lies on stays between it and the
        // floor: pushed down by one and up by the other it would be squeezed out and stand up.
        let low = wearer.floor.map(|floor| floor + FLOOR_REACH);
        let into_floor = |place: Vector3, out: Vector3| {
            out.y < Number::ZERO && low.is_some_and(|low| place.y < low)
        };
        for &(limb, point) in &self.near {
            let (limb, point) = (limb as usize, point as usize);
            let Moving { cone, goes } = &self.moving[limb];
            let touch = cone.touch(self.places[point]);
            let deep = touch.deep - net.room(limb, point);
            if deep <= Number::ZERO {
                continue;
            }
            let place = self.places[point] + touch.out * deep;
            if into_floor(place, touch.out) {
                continue;
            }
            // Rub: hold back what goes along the limb, by no more than a share of the push.
            let slid = place - self.was[point] - between(goes[0], goes[1], touch.along);
            let slid = slid - touch.out * slid.dot(touch.out);
            let far = length(slid);
            self.places[point] = if far > number(1e-9) {
                place - slid * (RUB * deep / far).min(Number::ONE)
            } else {
                place
            };
        }
        let third = Number::ONE / Number::from_i32(3);
        for &(limb, face) in &self.near_faces {
            let limb = limb as usize;
            let [a, b, c] = net.faces[face as usize].map(|point| point as usize);
            let middle = (self.places[a] + self.places[b] + self.places[c]) * third;
            let touch = self.moving[limb].cone.touch(middle);
            let room = net.room(limb, a).max(net.room(limb, b));
            let deep = touch.deep - room.max(net.room(limb, c));
            if deep > Number::ZERO && !into_floor(middle + touch.out * deep, touch.out) {
                for point in [a, b, c] {
                    if net.free[point] {
                        self.places[point] = self.places[point] + touch.out * deep;
                    }
                }
            }
        }
        let Some(low) = low else {
            return;
        };
        for (point, place) in self.places.iter_mut().enumerate() {
            let deep = low - place.y;
            if deep <= Number::ZERO || !net.free[point] {
                continue;
            }
            place.y = low;
            let mut slid = *place - self.was[point];
            slid.y = Number::ZERO;
            let far = length(slid);
            if far > number(1e-9) {
                *place = *place - slid * (FLOOR_RUB * deep / far).min(Number::ONE);
            }
        }
    }

    /// Write for each point the affine move that takes the file's cloth round it to where it is
    /// `share` of the way through the last tick, by rows, from where the wearer stands now.
    pub fn frames(&self, net: &Net, share: Number, frames: &mut Vec<[[Number; 4]; 3]>) {
        let places: Vec<_> = self
            .before
            .iter()
            .zip(&self.places)
            .map(|(&from, &to)| between(from, to, share))
            .collect();
        frames_of(net, &places, frames);
    }

    /// Where the points of a finer net of the same cloth are, and how fast they go, from this one's.
    /// `shares` says which of this net's points each of them follows.
    pub fn finer(&self, net: &Net, shares: &[Share], finer: &Net) -> (Vec<Vector3>, Vec<Vector3>) {
        let mut frames = Vec::new();
        frames_of(net, &self.places, &mut frames);
        shares
            .iter()
            .zip(&finer.rest)
            .map(|(share, &rest)| {
                let (mut place, mut speed) = (Vector3::ZERO, Vector3::ZERO);
                for (&point, &weight) in share.points.iter().zip(&share.weights) {
                    let [x, y, z] = &frames[point as usize];
                    let row =
                        |[a, b, c, d]: &[Number; 4]| *a * rest.x + *b * rest.y + *c * rest.z + *d;
                    place = place + Vector3::new(row(x), row(y), row(z)) * weight;
                    speed = speed + self.speeds[point as usize] * weight;
                }
                (place, speed)
            })
            .unzip()
    }

    /// Give each free point its place and speed, as [`Cloth::finer`] has them, as if it had come
    /// straight there in the last `dt` seconds.
    ///
    /// # Panics
    /// There is not one of each for every point.
    pub fn set(&mut self, net: &Net, places: &[Vector3], speeds: &[Vector3], dt: Number) {
        assert_eq!(places.len(), self.places.len(), "a place for each point");
        assert_eq!(speeds.len(), self.speeds.len(), "a speed for each point");
        for (point, &free) in net.free.iter().enumerate() {
            if free {
                self.places[point] = places[point];
            }
            self.speeds[point] = speeds[point];
            self.before[point] = self.places[point] - speeds[point] * dt;
        }
    }

    /// How much longer each of its threads is than in the file, as a share: under zero, shorter.
    pub fn stretches(&self, net: &Net) -> impl Iterator<Item = Number> {
        let threads = net.lengths.iter().filter(|length| !length.bends);
        threads.map(|thread| {
            let [a, b] = thread.points.map(|point| self.places[point as usize]);
            length(b - a) / thread.rest - Number::ONE
        })
    }
}

fn normals(net: &Net, places: &[Vector3], normals: &mut Vec<Vector3>) {
    normals.clear();
    normals.resize(places.len(), Vector3::ZERO);
    for face in &net.faces {
        let [a, b, c] = face.map(|point| places[point as usize]);
        let normal = (b - a).cross(c - a);
        for &point in face {
            normals[point as usize] = normals[point as usize] + normal;
        }
    }
    for normal in normals {
        *normal = unit(*normal);
    }
}

fn frames_of(net: &Net, places: &[Vector3], frames: &mut Vec<[[Number; 4]; 3]>) {
    let mut faced = Vec::new();
    normals(net, places, &mut faced);
    let mut sums = vec![[Vector3::ZERO; 3]; places.len()];
    for face in &net.faces {
        for (corner, &point) in face.iter().enumerate() {
            let [point, other] = [point, face[(corner + 1) % 3]].map(|point| point as usize);
            let way = places[other] - places[point];
            let rest = net.rest[other] - net.rest[point];
            add_outer(&mut sums[point], way, rest);
            add_outer(&mut sums[other], way, rest);
        }
    }
    frames.clear();
    frames.extend(places.iter().enumerate().map(|(point, &place)| {
        let (normal, inverse) = net.fits[point];
        let mut sum = sums[point];
        add_outer(&mut sum, faced[point] * (net.upright * net.unit), normal);
        let least = net.upright * number(1e-3);
        for (column, axis) in sum.iter_mut().zip(Vector3::AXES) {
            *column = *column + axis * (least * net.unit);
        }
        let column = |by: Vector3| sum[0] * by.x + sum[1] * by.y + sum[2] * by.z;
        let [x, y, z] = inverse.map(column);
        let rest = net.rest[point];
        let at = place - (x * rest.x + y * rest.y + z * rest.z);
        [
            [x.x, y.x, z.x, at.x],
            [x.y, y.y, z.y, at.y],
            [x.z, y.z, z.z, at.z],
        ]
    }));
}

/// A fabric on one net, in sub-steps of one length.
struct Matter {
    /// What it keeps of its speed.
    keeps: Number,
    /// How much of the wind's speed it takes, for each metre a second of it.
    air: Number,
    /// One over the mass of a point.
    light: Number,
    /// How much a bend gives, and a squeezed thread, over the square of the sub-step.
    bends: Number,
    squeezes: Number,
}

impl Matter {
    fn new(net: &Net, fabric: &Fabric, h: Number) -> Self {
        let points = Number::from_i32(i32::try_from(net.points()).unwrap_or(i32::MAX));
        let rate = Number::ONE / (h * h);
        Self {
            keeps: (Number::ONE - DAMPING * h).max(Number::ZERO),
            air: fabric.air * AIR / fabric.weight * h,
            light: points / (fabric.weight * net.area).max(number(1e-6)),
            bends: rate / fabric.bend.max(number(1e-3)),
            squeezes: rate / fabric.bend.max(SQUEEZE),
        }
    }
}
