//! What turns a driver's wish into four wheels: steering that knows how far the tyres hold, an
//! engine, brakes, the air, and the help that catches a slide.
//!
//! Everything here is worked out once a tick from how the last one left the car.
use thrum_core::profile::{Number as N, Vector, direction_turn, normalize_turn, rotate_vector};
use thrum_sim3d::Vector3;

use super::wheel::{Asked, Fitted};
use crate::{Axle, Body, Car};

const TAU: N = N::literal(std::f32::consts::TAU);
/// Metres a second in 100 km/h.
const HUNDRED: N = N::literal(27.78);
/// What gravity is where a car's own numbers are given: its brakes, and the air that holds it down.
const GRAVITY: N = N::literal(9.81);

/// The most the front wheels turn, in radians, and how fast they get there.
const LOCK: N = N::literal(0.61);
const TURNS: N = N::literal(6.0);
/// The speeds between which steering goes over from an angle of the wheels to a share of what the
/// tyres hold, in metres a second.
const STEERS: (N, N) = (N::literal(4.0), N::literal(12.0));
/// How far past the way they are going a full stick turns the front wheels: a tyre's best slide.
const ASKS: N = N::literal(0.14);
/// The shares of a tyre's grip that gas and brake may always have, however little is left.
const GAS_SHARE: N = N::literal(0.45);
const BRAKE_SHARE: N = N::literal(0.35);
/// The share of the braking that a front wheel does, and a back one.
const BRAKES: (N, N) = (N::literal(0.34), N::literal(0.16));
/// The same of what slows a car with nothing pressed, in metres a second a second.
const COASTS: (N, N) = (N::literal(0.3), N::literal(0.2));
/// How much more the back tyres grip than the front, or a car spins in every bend.
const REAR_GRIPS: N = N::literal(1.1);
/// How far over the road the tyres push, in metres. The lower, the more a car leans out of a bend,
/// and on the road itself they roll it over before they slide. So what would roll a car over is at
/// least this many times what its tyres have, and a tall one is pushed higher up.
const LIFT: N = N::literal(0.22);
const STANDS: N = N::literal(1.3);
/// Seconds on its roof before a car is rolled back, and before it gives up.
const LIES: N = N::literal(2.0);
pub(super) const GIVES_UP: N = N::literal(8.0);

/// An angle in radians, from half a turn back to half a turn on.
pub(super) fn angle(across: N, ahead: N) -> N {
    let turn = direction_turn(Vector {
        x: ahead,
        y: across,
    });
    let half = N::literal(0.5);
    (if turn > half { turn - N::ONE } else { turn }) * TAU
}

fn sine_and_cosine(angle: N) -> (N, N) {
    let ahead = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let turned = rotate_vector(normalize_turn(angle / TAU), ahead);
    (turned.y, turned.x)
}

fn share(x: N) -> N {
    x.clamp(N::ZERO, N::ONE)
}

fn squared(x: N) -> N {
    x * x
}

/// The pull at a stand, in metres a second a second, with which a car whose pull falls as the
/// square of its speed is at 100 km/h in this time.
fn launch(top: N, seconds: N) -> N {
    let to = HUNDRED.min(top * N::literal(0.95));
    let step = to / N::literal(32.0);
    let slower = (0..32).fold(N::ZERO, |sum, at| {
        let speed = step * (N::from_i32(at) + N::literal(0.5)) / top;
        sum + step / (N::ONE - speed * speed)
    });
    slower / seconds
}

/// How the ground that carries a car moves where it stands.
#[derive(Clone, Copy, Default)]
pub(super) struct Carried {
    pub(super) linear: Vector3,
    pub(super) angular: Vector3,
}

/// A car as a tick finds it.
pub(super) struct Driven<'a> {
    pub(super) body: &'a Body,
    pub(super) carried: Carried,
    /// How hard gravity pulls it, and the way that is up.
    pub(super) gravity: N,
    pub(super) up: Vector3,
    /// The lowest point of its body, in the body's axes.
    pub(super) lowest: N,
    pub(super) tick: N,
    pub(super) substep: N,
}

/// What pushes a car beside its wheels, as accelerations.
#[derive(Clone, Copy, Default)]
pub(super) struct Shove {
    pub(super) linear: Vector3,
    pub(super) angular: Vector3,
}

/// How a car goes over what carries it, in its own axes. Everything to the right is above zero.
struct Going {
    ahead: N,
    right: N,
    /// How fast it goes, whichever way.
    fast: N,
    /// How fast it turns, in radians a second.
    turning: N,
    /// The angle between where it points and where it goes.
    slide: N,
}

impl Going {
    fn new(driven: &Driven<'_>, up: Vector3) -> Self {
        let Driven { body, carried, .. } = driven;
        let linear = body.linear - carried.linear;
        let own = body.turn.unrotate(linear);
        let (ahead, right) = (-own.z, own.x);
        Self {
            ahead,
            right,
            fast: linear.length(),
            turning: -(body.angular - carried.angular).dot(up),
            slide: angle(right, ahead),
        }
    }
}

/// What the pedals come to.
struct Pedals {
    /// The engine's pull, in metres a second a second. Below zero it backs up.
    pull: N,
    brake: N,
    /// Whether it stands with nothing pressed, and holds where it is.
    stands: bool,
    /// Whether nothing drives it, so that it rolls out.
    coasts: bool,
}

impl Pedals {
    fn new(car: &Car, going: &Going, launch: N) -> Self {
        let (gas, brake) = (share(car.wish.gas), share(car.wish.brake));
        let half = N::literal(0.5);
        let still = gas == N::ZERO && brake == N::ZERO;
        let backs = gas == N::ZERO && brake > N::ZERO && going.ahead < half;
        // Gas stops a car that rolls back before it drives it on.
        let turns_round = gas > N::ZERO && going.ahead < -half;
        let pull = if backs {
            let slower = share(N::ONE - going.ahead.abs() / N::literal(9.0));
            -(brake * launch * N::literal(0.6) * slower)
        } else if turns_round {
            N::ZERO
        } else {
            // One that something else made faster than its engine can is not braked by its gas.
            let quick = squared(going.ahead.max(N::ZERO) / car.top_speed);
            gas * launch * (N::ONE - N::literal(0.7) * quick).max(N::ZERO)
        };
        Self {
            pull,
            brake: if backs {
                N::ZERO
            } else if turns_round {
                gas
            } else {
                brake
            },
            stands: still && going.fast < N::ONE,
            coasts: gas == N::ZERO && !backs,
        }
    }
}

/// Work out what a car asks of its wheels in a tick, and what else pushes it. Uses up the wish.
pub(super) fn drive(car: &mut Car, driven: &Driven<'_>) -> (Shove, [Asked; 4]) {
    let body = driven.body;
    let up = body.turn.rotate(Vector3::AXES[1]);
    let going = Going::new(driven, up);
    let launch = launch(car.top_speed, car.to_hundred);
    let pedals = Pedals::new(car, &going, launch);
    steer(car, driven, &going);
    let asked = ask(car, driven, &pedals);
    let shove = if pedals.stands && up.dot(driven.up) > N::literal(0.5) {
        car.over = N::ZERO;
        Shove::default()
    } else {
        let mut shove = push(car, driven, &going, up, launch);
        roll_back(car, driven, &going, up, &mut shove);
        shove
    };
    (shove, asked)
}

/// Turn the front wheels. Near a stand the stick is their angle. At speed it is a share of the
/// best slide on top of the way that the front is going, which steers against a slide by itself.
fn steer(car: &mut Car, driven: &Driven<'_>, going: &Going) {
    let stick = car.wish.steer.clamp(-N::ONE, N::ONE);
    let front = car.base * N::literal(0.5) + driven.body.local_centre().z;
    let way = if going.ahead > N::ONE {
        angle(going.right + going.turning * front, going.ahead)
    } else {
        N::ZERO
    };
    let (slow, quick) = (stick * LOCK, way + stick * ASKS);
    let over = share((going.ahead - STEERS.0) / (STEERS.1 - STEERS.0));
    let wants = (slow + (quick - slow) * over).clamp(-LOCK, LOCK);
    let most = driven.tick * TURNS;
    car.steered = car.steered + (wants - car.steered).clamp(-most, most);
}

/// How each wheel sits on the car, whose body's lowest point is this high in its own axes.
pub(super) fn fit(car: &Car, body: &Body, lowest: N) -> [Fitted; 4] {
    let ahead = (N::ZERO, N::ONE);
    let turned = sine_and_cosine(car.steered);
    [0, 1, 2, 3].map(|at| Fitted {
        mount: car.mount(at, lowest) - body.local_centre(),
        turned: if at < 2 { turned } else { ahead },
        radius: car.radius,
        width: car.width,
        travel: car.travel,
    })
}

fn ask(car: &Car, driven: &Driven<'_>, pedals: &Pedals) -> [Asked; 4] {
    let (body, h) = (driven.body, driven.substep);
    let mass = body.mass();
    let centre = body.local_centre();
    let speed = car.reading.speed.abs();
    let half = N::literal(0.5);
    // What each axle and each side carries at rest, by where the middle of the mass is.
    let part = |off: N, apart: N| (half + off / apart).clamp(N::literal(0.1), N::literal(0.9));
    let (behind, right) = (part(centre.z, car.base), part(centre.x, car.track));
    let fitted = fit(car, body, driven.lowest);
    let engaged = match car.driven {
        Axle::Both => N::literal(0.25),
        Axle::Front | Axle::Rear => half,
    };
    // How far the middle of the mass is over the road, and the most that may be over the push.
    let high = car.clearance + centre.y - driven.lowest;
    let over = car.track * half / (car.grip * REAR_GRIPS * STANDS).max(N::literal(0.1));
    let lift = LIFT.max((high - over) * car.steady);
    [0, 1, 2, 3].map(|at| {
        let rear = at >= 2;
        let of = |(front, back): (N, N)| if rear { back } else { front };
        let wheel = &car.wheels[at];
        let grip = car.grip * of((N::ONE, REAR_GRIPS));
        // What the tyre has, and what holding the car to the side leaves of it.
        let most = grip * (wheel.press + wheel.stop) / h;
        let side = (wheel.side / h).abs().min(most);
        let left = (squared(most) - squared(side)).max(N::ZERO).sqrt();
        let steadied = |asks: N, least: N| {
            let most = left.max(most * least);
            asks + (asks.clamp(-most, most) - asks) * car.steady
        };
        let pulls = match car.driven {
            Axle::Front => !rear,
            Axle::Rear => rear,
            Axle::Both => true,
        };
        let pull = if pulls {
            steadied(pedals.pull * mass * engaged, GAS_SHARE)
        } else {
            N::ZERO
        };
        let full = car.grip * N::literal(1.1) * mass * GRAVITY;
        let brakes = pedals.brake * full * of(BRAKES);
        let brakes = if speed > N::literal(2.0) {
            steadied(brakes, BRAKE_SHARE)
        } else {
            brakes
        };
        let coasts = if pedals.coasts {
            mass * of(COASTS)
        } else {
            N::ZERO
        };
        let locked = car.wish.handbrake && rear || pedals.stands;
        let axle = if rear { behind } else { N::ONE - behind };
        let flank = if at % 2 == 1 { right } else { N::ONE - right };
        Asked {
            fitted: fitted[at],
            carries: mass * driven.gravity * axle * flank,
            inertia: mass * N::literal(0.001),
            grip,
            keeps: car.keeps,
            drive: pull * car.radius,
            brake: if locked {
                N::literal(1.5) * mass * GRAVITY * car.radius
            } else {
                (brakes + coasts) * car.radius
            },
            lift,
            // A handbrake locks its wheels.
            steady: if locked { N::ZERO } else { car.steady },
        }
    })
}

/// The air, and what helps the driver: turning is damped, a slide past the most it may have is
/// turned back, and a car in the air points the way it goes and comes level.
fn push(car: &Car, driven: &Driven<'_>, going: &Going, up: Vector3, launch: N) -> Shove {
    let body = driven.body;
    let (fast, slide, turning) = (going.fast, going.slide, going.turning);
    let n = N::literal;
    let mut shove = Shove::default();
    if fast > N::ONE {
        let slows = launch * n(0.3) * squared(fast / car.top_speed);
        let way = (body.linear - driven.carried.linear) / fast;
        shove.linear = way * -slows;
    }
    let down = car.wheels.iter().filter(|wheel| wheel.on.is_some()).count();
    let points_ahead = slide.abs() < n(1.75);
    let mut turn = N::ZERO;
    if down > 0 {
        // Past its top speed, down a cliff or off a boost, it is held no harder than at it.
        let presses = GRAVITY * squared(share(going.ahead.abs() / car.top_speed));
        shove.linear = shove.linear - up * presses;
        turn = -(turning * n(0.75) * car.grip.min(N::ONE));
        if !car.wish.handbrake {
            // How fast the way it goes is itself turning.
            let bend = if fast > N::ONE {
                let side = car.wheels.iter().fold(N::ZERO, |sum, w| sum + w.side);
                side / driven.substep * body.inverse_mass() / fast
            } else {
                N::ZERO
            };
            let quick = share((fast - N::literal(20.0)) / N::literal(40.0));
            turn = turn + (bend - turning) * (N::literal(4.0) * quick * car.steady);
            let most = n(0.52) - n(0.35) * share((fast - N::literal(30.0)) / N::literal(50.0));
            let past = slide.abs() - most;
            if fast > N::literal(5.0) && points_ahead && past > N::ZERO {
                let side = if slide > N::ZERO { N::ONE } else { -N::ONE };
                let wants = bend + side * (past * N::literal(5.0));
                let more = (wants - turning) * N::literal(8.0) * side;
                turn = turn + more.clamp(N::ZERO, N::literal(12.0)) * side * car.steady;
            }
        }
    }
    if down < 2 && fast > N::literal(8.0) && up.dot(driven.up) > n(0.5) && points_ahead {
        let six = N::literal(6.0);
        let round = (slide * N::literal(3.0) - turning) * six;
        turn = turn + round.clamp(-six, six) * car.steady;
        let lean = up.cross(driven.up);
        let spin = body.angular - up * body.angular.dot(up);
        shove.angular = (lean * six - spin * N::literal(3.0)) * car.steady;
    }
    shove.angular = shove.angular - up * turn;
    shove
}

/// Lift a car that has lain on its roof or its side for two seconds, and roll it over its nose's
/// own line back onto its wheels.
fn roll_back(car: &mut Car, driven: &Driven<'_>, going: &Going, up: Vector3, shove: &mut Shove) {
    let n = N::literal;
    let upright = up.dot(driven.up);
    let asked = car.wish.gas > N::ZERO || car.wish.brake > N::ZERO;
    if upright < n(0.3) && going.fast < N::literal(2.0) {
        car.over = car.over + driven.tick;
        if car.over >= GIVES_UP {
            // It is stuck. Whoever still wants to drive it has it tried again.
            car.over = if asked { LIES } else { GIVES_UP };
        }
    } else if upright > n(0.8) || going.fast > N::literal(6.0) {
        car.over = N::ZERO;
    }
    if car.over <= LIES || car.over >= GIVES_UP {
        return;
    }
    let body = driven.body;
    let ahead = -body.turn.rotate(Vector3::AXES[2]);
    let lean = up.cross(driven.up).dot(ahead);
    let flat = upright < n(-0.9) && lean.abs() < n(0.3);
    let way = if flat || lean >= N::ZERO {
        N::ONE
    } else {
        -N::ONE
    };
    let spin = body.angular.dot(ahead);
    shove.angular = shove.angular + ahead * ((way * n(2.5) - spin) * N::literal(40.0));
    if upright < n(0.5) {
        let rises = body.linear.dot(driven.up);
        let lifts = driven.gravity * n(1.1) - rises * N::literal(4.0);
        shove.linear = shove.linear + driven.up * lifts;
    }
}
