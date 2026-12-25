//! Cars: four wheels let down on whatever is under a body, turned by what its driver asks.
//!
//! Once a tick each car works out what it asks of its wheels (`drive.rs`) and gathers what is near
//! them. In every sub-step each wheel then finds where it stands and pushes there (`wheel.rs`),
//! before the contacts. What a wheel stands on is pushed back, wakes, and sleeps with the car.
mod drive;
mod wheel;

use thrum_core::{StableId, profile::Number as N};
use thrum_sim3d::{FixedPrimitive, Shape, Vector3};

use self::{
    drive::{Carried, Driven, Shove, angle, drive, fit},
    wheel::{Ground, Springs, Turning},
};
use super::{
    BodyEntry, BodyStep, LevelInput, Settings, StepError,
    islands::join,
    solver::{Motion, Rates},
};
use crate::{
    Body, BodyKind, Car, CarEntry, CarReading, ContactPartner, Contacts, Turn, Wish,
    body::BodyShape, joint::TAU,
};

/// How much further than a car's way looks its wheels look for ground, in metres.
const NEAR: N = N::literal(0.05);

/// A car that was given, and the rank of its body if that can be driven.
#[derive(Clone, Copy)]
struct Link {
    index: usize,
    rank: Option<usize>,
}

/// A car at work: as the step is to leave it, and what pushes it beside its wheels.
struct Live {
    index: usize,
    rank: usize,
    car: Car,
    shove: Shove,
    wheels: [Turning; 4],
}

/// The cars of a step.
#[derive(Default)]
pub(super) struct Cars {
    /// Every car, in identity order.
    links: Vec<Link>,
    live: Vec<Live>,
    /// What each wheel may stand on.
    near: Vec<Ground>,
    next_kept: Vec<CarEntry>,
}

impl Cars {
    /// Push every car for a sub-step.
    pub(super) fn solve(&mut self, motions: &mut [Motion], rates: &Rates) {
        if self.live.is_empty() {
            return;
        }
        let springs = Springs::new(rates);
        for live in &mut self.live {
            let motion = &mut motions[live.rank];
            motion.linear = motion.linear + live.shove.linear * rates.h;
            motion.angular = motion.angular + live.shove.angular * rates.h;
            for (turning, wheel) in live.wheels.iter().zip(&mut live.car.wheels) {
                turning.solve(wheel, &self.near, motions, &springs, rates);
                let rolled = wheel.rolled + wheel.spin * rates.h;
                wheel.rolled = rolled - (rolled / TAU).floor() * TAU;
            }
        }
    }
}

/// The lowest point of a shape, in its own axes.
fn lowest(shape: &BodyShape) -> N {
    let mut parts = Vec::new();
    // A shape that cannot be placed at the middle of the world was refused before this.
    let placed = shape.place_parts(Vector3::ZERO, Turn::IDENTITY, &mut parts);
    debug_assert!(placed.is_ok(), "the step refuses a shape that is not valid");
    let bottoms = parts.iter().map(|part| part.shape.bounds().0.y);
    bottoms.reduce(N::min).unwrap_or(N::ZERO)
}

/// The share of its grip that a tyre has on a surface of this friction, by the rule of any two
/// surfaces. All of it on one of the usual friction, and no more on a rougher one: the tyre is what
/// gives way there.
fn slick(friction: N) -> N {
    (friction / N::literal(0.6)).sqrt().min(N::ONE)
}

/// How far around a wheel's way to look for ground.
fn widened(settings: &Settings, body: &Body) -> N {
    let reach = body.shape().max_reach_from(body.local_centre());
    NEAR + body.angular.length() * reach * settings.tick
}

/// A car's body as the tick finds it.
fn driven<'a>(settings: &Settings, body: &'a Body, carried: Carried) -> Driven<'a> {
    let pull = settings.gravity * body.gravity_scale;
    let gravity = pull.length();
    Driven {
        body,
        carried,
        gravity,
        up: if gravity > N::ZERO {
            -pull / gravity
        } else {
            Vector3::AXES[1]
        },
        lowest: lowest(body.shape()),
        tick: settings.tick,
        substep: settings.substep(),
    }
}

impl BodyStep {
    /// Put the cars in identity order, find their bodies and refuse one that cannot be.
    pub(super) fn order_cars(&mut self, cars: &[CarEntry]) -> Result<(), StepError> {
        let links = &mut self.cars.links;
        links.clear();
        for (index, CarEntry { id, car }) in cars.iter().enumerate() {
            car.check().map_err(|_| StepError::Car(*id))?;
            let rank = self.ids.binary_search(id).ok();
            links.push(Link {
                index,
                rank: rank.filter(|&rank| self.dynamic[rank]),
            });
        }
        links.sort_unstable_by_key(|link| cars[link.index].id);
        for pair in links.windows(2) {
            if cars[pair[0].index].id == cars[pair[1].index].id {
                return Err(StepError::Car(cars[pair[0].index].id));
            }
        }
        Ok(())
    }

    /// Find the sleeping cars to wake: one is new, changed, gone or asked for something, or what
    /// it stands on moves or is gone. A car sleeps in one island with what it stands on. Returns
    /// whether any car is not as the last step left it.
    pub(super) fn wake_cars(
        &mut self,
        cars: &[CarEntry],
        contacts: &Contacts,
        stirred: &mut Vec<usize>,
    ) -> bool {
        let mut changed = false;
        let mut kept = contacts.cars.iter().peekable();
        let mut gone = |id: StableId, stirred: &mut Vec<usize>| {
            changed = true;
            if let Ok(rank) = self.ids.binary_search(&id)
                && self.asleep[rank]
            {
                stirred.push(rank);
            }
        };
        for link in &self.cars.links {
            let entry = &cars[link.index];
            while let Some(was) = kept.next_if(|kept| kept.id < entry.id) {
                gone(was.id, stirred);
            }
            let was = kept.next_if(|kept| kept.id == entry.id);
            let Some(rank) = link.rank.filter(|&rank| self.asleep[rank]) else {
                continue;
            };
            if was != Some(entry) {
                gone(entry.id, stirred);
            }
            for on in entry.car.wheels.iter().filter_map(|wheel| wheel.on) {
                let under = match on {
                    ContactPartner::Body(id) => self.ids.binary_search(&id).ok(),
                    ContactPartner::LevelPiece(piece) => {
                        if !self.surroundings.pieces.has(piece) {
                            stirred.push(rank);
                        }
                        continue;
                    }
                };
                match under {
                    Some(under) if self.asleep[under] => join(&mut self.parents, rank, under),
                    Some(under) if self.waves[under] == 0 => {}
                    _ => stirred.push(rank),
                }
            }
        }
        for was in kept {
            gone(was.id, stirred);
        }
        changed
    }

    /// Whether a car's body moves in this tick.
    fn is_driven(&self, rank: usize) -> bool {
        self.waves[rank] != 0
    }

    /// Find the sleeping bodies that the wheels of a moving car are about to stand on.
    pub(super) fn find_run_over(
        &self,
        settings: &Settings,
        bodies: &[BodyEntry],
        cars: &[CarEntry],
        struck: &mut Vec<usize>,
    ) {
        if !self.asleep.contains(&true) {
            return;
        }
        for link in &self.cars.links {
            let Some(rank) = link.rank.filter(|&rank| self.is_driven(rank)) else {
                continue;
            };
            let body = &bodies[self.order[rank]].body;
            let (goes, widen) = (body.linear * settings.tick, widened(settings, body));
            for fitted in fit(&cars[link.index].car, body, lowest(body.shape())) {
                let axes = fitted.axes(body.centre(), &Motion::new(body));
                let (min, max) = fitted.bounds(&axes, goes, widen);
                self.index.visit_bounds(min, max, |slot| {
                    let under = self.placement.slot_ranks[slot as usize];
                    let sensor = bodies[self.order[under]].body.sensor;
                    if self.asleep[under] && !sensor && !self.is_apart(rank, under) {
                        struck.push(under);
                    }
                });
            }
        }
    }

    /// Whether a joint holds two bodies apart from each other's shapes.
    fn is_apart(&self, a: usize, b: usize) -> bool {
        let pair = (a.min(b), a.max(b));
        self.joints.apart.binary_search(&pair).is_ok()
    }

    /// How the bodies that a car stood on move, on the whole.
    fn carried(&self, bodies: &[BodyEntry], car: &Car) -> Carried {
        let mut sum = Carried::default();
        let mut down = 0;
        for wheel in car.wheels.iter().filter(|wheel| wheel.on.is_some()) {
            down += 1;
            if let Some(ContactPartner::Body(id)) = wheel.on
                && let Ok(rank) = self.ids.binary_search(&id)
                && bodies[self.order[rank]].body.kind() != BodyKind::Static
            {
                let body = &bodies[self.order[rank]].body;
                let arm = wheel.point - body.centre();
                sum.linear = sum.linear + body.linear + body.angular.cross(arm);
                sum.angular = sum.angular + body.angular;
            }
        }
        if down == 0 {
            return sum;
        }
        let each = N::ONE / N::from_i32(down);
        Carried {
            linear: sum.linear * each,
            angular: sum.angular * each,
        }
    }

    /// Set to work every car whose body moves, and gather what its wheels may stand on.
    pub(super) fn start_cars(
        &mut self,
        settings: &Settings,
        bodies: &[BodyEntry],
        cars: &[CarEntry],
        level: Option<LevelInput<'_>>,
    ) {
        let mut work = std::mem::take(&mut self.cars);
        work.live.clear();
        work.near.clear();
        for link in &work.links {
            let Some(rank) = link.rank.filter(|&rank| self.is_driven(rank)) else {
                continue;
            };
            let mut car = cars[link.index].car;
            let body = &bodies[self.order[rank]].body;
            let driven = driven(settings, body, self.carried(bodies, &car));
            let (shove, asked) = drive(&mut car, &driven);
            car.wish = Wish::default();
            let widen = widened(settings, body);
            let near = &mut work.near;
            let wheels = asked.map(|asked| {
                let axes = asked.fitted.axes(body.centre(), &self.motions[rank]);
                let bounds = asked
                    .fitted
                    .bounds(&axes, body.linear * settings.tick, widen);
                let first = near.len();
                self.gather_ground(bodies, rank, level, bounds, near);
                Turning {
                    rank,
                    centre: body.centre(),
                    asked,
                    near: first..near.len(),
                }
            });
            for wheel in &mut car.wheels {
                wheel.load = N::ZERO;
            }
            work.live.push(Live {
                index: link.index,
                rank,
                car,
                shove,
                wheels,
            });
        }
        self.stats.cars = work.live.len();
        self.cars = work;
    }

    /// Gather the level and the bodies in a box, but for the car's own body.
    fn gather_ground(
        &self,
        bodies: &[BodyEntry],
        rank: usize,
        level: Option<LevelInput<'_>>,
        (min, max): (Vector3, Vector3),
        near: &mut Vec<Ground>,
    ) {
        if let Some(level) = level {
            let visit = level.level;
            visit.visit_primitives(min, max, level.layers, |id, primitive| {
                let ground = |shape| Ground {
                    shape,
                    on: ContactPartner::LevelPiece(level.piece_id(id.piece)),
                    rank: self.order.len(),
                    centre: Vector3::ZERO,
                    slick: slick(level.material(id.piece).friction),
                };
                match primitive {
                    FixedPrimitive::Box { center, half_edges } => {
                        near.push(ground(Shape::Cuboid { center, half_edges }));
                    }
                    FixedPrimitive::Triangle(corners) => {
                        near.push(ground(Shape::Triangle { corners }));
                    }
                    FixedPrimitive::TerrainCell([a, b, c, d]) => {
                        for corners in [[a, b, c], [a, c, d]] {
                            near.push(ground(Shape::Triangle { corners }));
                        }
                    }
                }
            });
        }
        self.index.visit_bounds(min, max, |slot| {
            let slot = slot as usize;
            let under = self.placement.slot_ranks[slot];
            let body = &bodies[self.order[under]].body;
            if under != rank && !body.sensor && !self.is_apart(rank, under) {
                near.push(Ground {
                    shape: self.placement.colliders[slot].shape,
                    on: ContactPartner::Body(self.ids[under]),
                    rank: under,
                    centre: body.centre(),
                    slick: slick(body.friction),
                });
            }
        });
    }

    /// Read what each car did in the tick.
    pub(super) fn read_cars(&mut self, settings: &Settings) {
        let mut work = std::mem::take(&mut self.cars);
        for live in &mut work.live {
            let car = &mut live.car;
            for wheel in &mut car.wheels {
                wheel.load = wheel.load / settings.tick;
            }
            let motion = &self.motions[live.rank];
            let carried = self.carried_after(car);
            let own = motion.turn.unrotate(motion.linear - carried);
            let (ahead, right) = (-own.z, own.x);
            let moves = own.length() > N::ONE;
            car.reading = CarReading {
                speed: ahead,
                drift: if moves { angle(right, ahead) } else { N::ZERO },
                ..read_gear(car, ahead)
            };
        }
        self.cars = work;
    }

    /// How fast what a car stands on goes as the tick ends.
    fn carried_after(&self, car: &Car) -> Vector3 {
        let mut sum = Vector3::ZERO;
        let mut down = 0;
        for wheel in &car.wheels {
            down += i32::from(wheel.on.is_some());
            if let Some(ContactPartner::Body(id)) = wheel.on
                && let Ok(rank) = self.ids.binary_search(&id)
            {
                sum = sum + self.motions[rank].linear;
            }
        }
        if down == 0 {
            sum
        } else {
            sum * (N::ONE / N::from_i32(down))
        }
    }

    /// Join the islands of the cars and what they stand on, and keep awake a car on something that
    /// moves by itself, or on its roof and about to be rolled back.
    pub(super) fn join_driven(&mut self) {
        for live in &self.cars.live {
            if live.car.is_rolled_back() {
                self.still[live.rank] = None;
            }
            for wheel in &live.car.wheels {
                let Some(ContactPartner::Body(id)) = wheel.on else {
                    continue;
                };
                let Ok(under) = self.ids.binary_search(&id) else {
                    continue;
                };
                if self.dynamic[under] {
                    join(&mut self.parents, live.rank, under);
                } else if self.waves[under] != 0 {
                    self.still[live.rank] = None;
                }
            }
        }
    }

    /// Give back the cars as the step leaves them, with a copy of each that sleeps.
    pub(super) fn commit_cars(&mut self, cars: &mut [CarEntry], contacts: &mut Contacts) {
        let work = &mut self.cars;
        for live in &work.live {
            cars[live.index].car = live.car;
        }
        work.next_kept.clear();
        for link in &work.links {
            let entry = &mut cars[link.index];
            if link.rank.is_some_and(|rank| self.asleep[rank]) {
                entry.car.wish = Wish::default();
                work.next_kept.push(*entry);
            }
        }
        std::mem::swap(&mut contacts.cars, &mut work.next_kept);
    }
}

impl Car {
    /// Whether it lies on its roof or its side, and the step is still to put it back on its wheels.
    fn is_rolled_back(&self) -> bool {
        self.over > N::ZERO && self.over < drive::GIVES_UP
    }
}

/// The gear for a speed, and how fast the engine turns in it. It goes up as the engine is at its
/// fastest, and down later than it went up, so that it does not hunt between two.
fn read_gear(car: &Car, ahead: N) -> CarReading {
    let gears = N::from_i32(i32::from(car.gears));
    if ahead < N::literal(-0.5) {
        return CarReading {
            gear: 0,
            revs: (-ahead / N::from_i32(9)).min(N::ONE),
            ..CarReading::default()
        };
    }
    let at = ahead.max(N::ZERO) / car.top_speed * gears;
    let mut gear = car.reading.gear.clamp(1, car.gears);
    let number = N::from_i32(i32::from(gear));
    if at > number + N::literal(0.05) && gear < car.gears {
        gear += 1;
    } else if at < number - N::literal(1.25) && gear > 1 {
        gear -= 1;
    }
    CarReading {
        gear,
        revs: (at / N::from_i32(i32::from(gear))).min(N::ONE),
        ..CarReading::default()
    }
}
