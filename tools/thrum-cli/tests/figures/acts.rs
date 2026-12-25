//! People do things while they walk: they wave, hold, look and aim, and take and drop things.
use thrum::{TestGame, prelude::*};

use super::{
    Walk, Walker,
    rules::{Orders, PERSON, stage},
    walk, with_people,
};

fn game() -> Game {
    let rules = with_people(super::module(), "crate::figures::rules");
    Game::new("Yard").add(rules).scene(stage)
}

const WAVE: ModelClip = ModelClip::new("person", "Wave", 1.9);
pub(super) const CARRY: ModelClip = ModelClip::new("person", "Carry", 0.1);
const TAKE: ModelClip = ModelClip::new("person", "Take", 1.0);
const CROUCHED: Stance = Stance::new("person", "CROUCHED");
const STILL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const RIGHT_HAND: Socket = Socket::new("person", "RIGHT_HAND", [0.25, 0.75, -0.03], STILL);
const LEFT_HAND: Socket = Socket::new("person", "LEFT_HAND", [-0.25, 0.75, -0.03], STILL);
const HEAD: Socket = Socket::new("person", "HEAD", [0.0, 1.55, -0.06], STILL);

/// A person whose right hand and head can be asked for.
struct Acting {
    game: TestGame,
    hero: Entity,
    hand: Entity,
    head: Entity,
}

pub(super) type Place = [f32; 3];

pub(super) fn less(a: Place, b: Place) -> Place {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

pub(super) fn long(a: Place) -> f32 {
    a.iter().map(|axis| axis * axis).sum::<f32>().sqrt()
}

/// What one picture shows of it.
#[derive(Clone, Copy)]
struct Seen {
    body: Place,
    hand: Place,
    head: Place,
    /// The way the face looks.
    looks: Place,
}

impl Acting {
    fn new(person: ModelAsset, sockets: [Socket; 2]) -> Result<Self> {
        let mut game = game().test()?;
        let hero = game.single::<With<Walker>>()?;
        game.set(hero, Model::new(person))?;
        let [hand, head] = sockets.map(|socket| {
            let shown = Model::sphere(0.01).material(Color::RED);
            game.spawn((socket.place(), socket, shown)).expect("a part")
        });
        game.run(move |mut entities: Entities<'_>| {
            for (part, socket) in [hand, head].into_iter().zip(sockets) {
                entities.attach(part).to(hero).keep_local(socket.place());
            }
        })?;
        let mut own = Self {
            game,
            hero,
            hand,
            head,
        };
        own.go(20, Vec2::ZERO)?;
        Ok(own)
    }

    fn figure(&mut self, tell: impl Fn(&mut Figure, Tick) + Send + Sync + 'static) -> Result {
        let hero = self.hero;
        self.game
            .run(move |mut people: Query<'_, &mut Figure>, tick: Tick| {
                if let Some(figure) = people.get_mut(hero) {
                    tell(figure, tick);
                }
            })
    }

    fn seen(&mut self) -> Seen {
        let mut place = |entity: Entity| {
            let pose = self.game.screen().model_pose(entity).expect("it is drawn");
            (pose.position, pose.rotation.forward().f32())
        };
        let (hand, _) = place(self.hand);
        let (head, looks) = place(self.head);
        let (body, _) = place(self.hero);
        Seen {
            body,
            hand,
            head,
            looks,
        }
    }

    /// Go on, check every foot, and see that neither the hand nor the head jumps about the body.
    fn go(&mut self, ticks: u16, stick: Vec2) -> Result<Vec<Seen>> {
        let mut all = Vec::new();
        for _ in 0..ticks {
            walk_one(&mut self.game, stick)?;
            for _ in 0..2 {
                self.game.screen().advance(seconds(1.0 / 120.0))?;
                all.push(self.seen());
            }
        }
        for (at, pair) in all.windows(2).enumerate() {
            for part in [|seen: &Seen| seen.hand, |seen: &Seen| seen.head] {
                let own = |seen: &Seen| less(part(seen), seen.body);
                let went = long(less(own(&pair[1]), own(&pair[0])));
                assert!(went * 120.0 < 9.0, "picture {at}: {} m/s", went * 120.0);
            }
        }
        Ok(all)
    }
}

/// One tick, before its two pictures.
fn walk_one(game: &mut TestGame, stick: Vec2) -> Result {
    game.steer(Walk::GO, stick);
    game.step()
}

fn person() -> Result<Acting> {
    Acting::new(PERSON, [RIGHT_HAND, HEAD])
}

pub(super) fn dot(a: Place, b: Place) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[test]
fn a_person_waves_as_it_walks_and_its_feet_do_not_know() -> Result {
    let left = || Acting::new(PERSON, [LEFT_HAND, HEAD]);
    let (mut waves, mut plain) = (left()?, left()?);
    let ways = [vec2(0, 1), vec2(1, 0)];
    let mut highest: f32 = 0.0;
    for (at, way) in ways.into_iter().enumerate() {
        if at == 0 {
            waves.figure(|figure, tick| figure.play(WAVE, tick))?;
            plain.figure(|_, _| {})?;
        }
        for _ in 0..70 {
            for own in [&mut waves, &mut plain] {
                own.go(1, way * num(0.3))?;
            }
            let feet = |own: &mut Acting| {
                let look = own.game.screen().figure(own.hero).expect("it walks");
                look.feet
            };
            for (a, b) in feet(&mut waves).iter().zip(feet(&mut plain)) {
                assert_eq!(a.planted, b.planted);
                assert!(long(less(a.place, b.place)) < 1e-4, "{a:?} and {b:?}");
            }
            let seen = waves.seen();
            highest = highest.max(seen.hand[1] - seen.head[1]);
        }
    }
    assert!(highest > 0.0, "the hand is {highest} m over the face");
    // The clip is over, and the two are one again.
    let [a, b] = [&mut waves, &mut plain].map(Acting::seen);
    assert!(long(less(a.hand, b.hand)) < 1e-3);
    assert!(long(less(a.looks, b.looks)) < 1e-3);
    let tick = tick_of(&mut waves.game)?;
    assert!(!waves.game.get::<Figure>(waves.hero)?.acts(tick));
    Ok(())
}

fn tick_of(game: &mut TestGame) -> Result<Tick> {
    game.run(|tick: Tick| tick)
}

#[test]
fn an_arm_holds_its_pose_through_a_walk_and_a_wave_of_it_comes_back_to_it() -> Result {
    let mut own = person()?;
    own.figure(|figure, _| figure.right_arm = Some(CARRY))?;
    own.go(40, Vec2::ZERO)?;
    let held = |seen: &Seen| less(seen.hand, seen.head);
    let still = own.seen();
    let place = held(&still);
    assert!(place[1] > -0.5, "the hand is up: {place:?}");
    // It sways with the chest, and does not swing as a walking arm does.
    let walked = own.go(90, vec2(0, num(0.3)))?;
    let sways = |all: &[Seen]| {
        let ahead = all.iter().map(|seen| held(seen)[2]);
        let (low, high) = ahead.fold((9.0f32, -9.0f32), |(low, high), z| {
            (low.min(z), high.max(z))
        });
        high - low
    };
    let carried = sways(&walked[60..]);
    assert!(carried < 0.12, "it sways by {carried} m");
    own.figure(|figure, _| figure.right_arm = None)?;
    let free = own.go(90, vec2(0, num(0.3)))?;
    let swings = sways(&free[60..]);
    assert!(swings > 2.0 * carried, "{swings} and {carried}");
    // A clip that moves the arm has it, and gives it back.
    own.figure(|figure, tick| {
        figure.right_arm = Some(CARRY);
        figure.play(TAKE, tick);
    })?;
    own.go(80, Vec2::ZERO)?;
    let again = held(&own.seen());
    assert!(long(less(again, place)) < 0.03, "{again:?} and {place:?}");
    Ok(())
}

#[test]
fn a_head_turns_to_what_it_looks_at_as_far_as_a_neck_goes() -> Result {
    let mut own = person()?;
    // To its right, a little up.
    own.figure(|figure, _| figure.look_at(vec3(3, 2, -3)))?;
    own.go(60, Vec2::ZERO)?;
    let seen = own.seen();
    let to = less([3.0, 2.0, -3.0], seen.head);
    let off = dot(seen.looks, to) / long(to);
    assert!(off > 0.995, "it looks {:?} for {to:?}", seen.looks);
    // Behind it, a neck stops at 70 degrees, on the side it was on.
    own.figure(|figure, _| figure.look_at(vec3(-1, 1.6, 4)))?;
    own.go(60, Vec2::ZERO)?;
    let [x, _, z] = own.seen().looks;
    let turned = x.atan2(-z).to_degrees();
    assert!((60.0..72.0).contains(&turned), "it is turned {turned}");
    own.figure(|figure, _| figure.look_at(None::<Entity>))?;
    own.go(60, Vec2::ZERO)?;
    assert!(own.seen().looks[2] < -0.98);
    Ok(())
}

#[test]
fn a_crouched_person_is_lower_and_goes_by_its_own_steps() -> Result {
    let mut own = person()?;
    let tall = own.seen().head[1];
    own.figure(|figure, _| figure.stance = CROUCHED)?;
    own.go(60, vec2(0, num(0.2)))?;
    let look = own.game.screen().figure(own.hero).expect("it walks");
    assert_eq!(look.clip, "Crouch_Walk");
    let low = own.seen().head[1];
    assert!(low < tall - 0.15, "{low} under {tall}");
    own.figure(|figure, _| figure.stance = Stance::UPRIGHT)?;
    own.go(60, Vec2::ZERO)?;
    assert!((own.seen().head[1] - tall).abs() < 0.02);
    // The feet never skate, whichever stance and between them.
    walk(&mut own.game, 60, |_| vec2(0, num(0.2)))?;
    own.figure(|figure, _| figure.stance = CROUCHED)?;
    walk(&mut own.game, 90, |_| vec2(0, num(0.2)))?;
    Ok(())
}

/// A torch lies on a table, is taken, carried and thrown away. It is where the hand is in every
/// picture, and never jumps on its way there or away.
#[test]
fn a_torch_is_taken_carried_and_thrown_without_a_jump() -> Result {
    let mut own = person()?;
    let (hand, hero) = (own.hand, own.hero);
    let table = Transform3d::at(0.4, 0.9, -0.6);
    let shown = Model::sphere(0.02).material(Color::RED);
    let torch = own.game.spawn((table, shown, Orders::default()))?;
    let place = |own: &mut Acting| {
        own.game
            .screen()
            .model_pose(torch)
            .expect("a torch")
            .position
    };
    own.figure(|figure, tick| {
        figure.right_arm = Some(CARRY);
        figure.play(TAKE, tick);
    })?;
    own.go(24, Vec2::ZERO)?;
    let mut last = place(&mut own);
    let mut moves = |own: &mut Acting, ticks: u16, way: Vec2, most: f32| -> Result {
        for _ in 0..ticks {
            walk_one(&mut own.game, way)?;
            for _ in 0..2 {
                own.game.screen().advance(seconds(1.0 / 120.0))?;
                let now = place(own);
                let speed = long(less(now, last)) * 120.0;
                assert!(speed < most, "it went {speed} m/s");
                last = now;
            }
        }
        Ok(())
    };
    let order = |to, drop| Orders { to, drop };
    own.game.set(torch, order(Some(hand), false))?;
    moves(&mut own, 30, Vec2::ZERO, 7.0)?;
    let seen = own.seen();
    assert!(long(less(place(&mut own), seen.hand)) < 1e-3);
    moves(&mut own, 60, vec2(0, num(0.3)), 7.0)?;
    let seen = own.seen();
    assert!(long(less(place(&mut own), seen.hand)) < 1e-3);
    // To a rule the hand is where it is while the figure stands.
    let stood = own.game.get::<Transform3d>(hero)?;
    let ruled = own
        .game
        .run(move |family: Family<'_>| family.world3d(torch).position)?;
    let side = stood.rotation.rotate(RIGHT_HAND.place().position);
    assert!((ruled - stood.position - side).length() < num(1e-3));
    own.game.set(torch, order(None, true))?;
    moves(&mut own, 30, Vec2::ZERO, 7.0)?;
    let lies = own.game.get::<Transform3d>(torch)?.position.f32();
    assert!(long(less(place(&mut own), lies)) < 1e-3);
    Ok(())
}
