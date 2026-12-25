//! What arms, backs and feet do on people of other builds: both hands on a rifle that aims, a
//! magazine changed on the way, a blow from any side, and steps that say what is under them.
use thrum::{Layer, TestGame, prelude::*};

use super::{
    Walk, Walker,
    acts::{Place, dot, less, long},
    people::MANNEQUIN,
    rules::{METAL, STEPS, Thrown, range},
    with_people,
};

const AIM: ModelClip = ModelClip::new("mannequin", "Rifle_Aim", 0.1);
const RELOAD: ModelClip = ModelClip::new("mannequin", "Rifle_Reload", 1.6);
const WOUNDED: Stance = Stance::new("mannequin", "WOUNDED");
const STILL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const PARTS: [Socket; 3] = [
    Socket::new("mannequin", "LEFT_HAND", [-0.2, 0.9, 0.0], STILL),
    Socket::new("mannequin", "RIGHT_HAND", [0.2, 0.9, 0.0], STILL),
    Socket::new("mannequin", "HEAD", [0.0, 1.7, 0.0], STILL),
];

struct Armed {
    game: TestGame,
    hero: Entity,
    parts: [Entity; 3],
}

impl Armed {
    fn new() -> Result<Self> {
        let rules = with_people(super::module(), "crate::figures::rules");
        let mut game = Game::new("Range").add(rules).scene(range).test()?;
        let hero = game.single::<With<Walker>>()?;
        game.set(hero, Model::new(MANNEQUIN))?;
        let parts = PARTS.map(|socket| {
            let shown = Model::sphere(0.01).material(Color::RED);
            game.spawn((socket.place(), socket, shown)).expect("a part")
        });
        game.run(move |mut entities: Entities<'_>| {
            for (part, socket) in parts.into_iter().zip(PARTS) {
                entities.attach(part).to(hero).keep_local(socket.place());
            }
        })?;
        STEPS.take();
        let mut own = Self { game, hero, parts };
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

    fn go(&mut self, ticks: u16, stick: Vec2) -> Result {
        for _ in 0..ticks {
            self.game.steer(Walk::GO, stick);
            self.game.step()?;
            self.game.screen().advance(seconds(1.0 / 60.0))?;
        }
        Ok(())
    }

    /// Where the left hand, the right hand and the head are.
    fn places(&mut self) -> [Place; 3] {
        self.parts.map(|part| {
            let pose = self.game.screen().model_pose(part);
            pose.expect("it is drawn").position
        })
    }

    /// From the right hand to the left one, which is the way the barrel goes.
    fn barrel(&mut self) -> Place {
        let [left, right, _] = self.places();
        less(left, right)
    }

    fn at(&mut self) -> Result<Place> {
        Ok(self.game.get::<Transform3d>(self.hero)?.position.f32())
    }
}

/// How far a direction is to the left of ahead, and how far up, in degrees.
fn ways([x, y, z]: Place) -> [f32; 2] {
    [
        (-x).atan2(-z).to_degrees(),
        y.atan2(x.hypot(z)).to_degrees(),
    ]
}

#[test]
fn both_hands_stay_on_a_rifle_that_follows_its_aim_through_a_walk() -> Result {
    let mut own = Armed::new()?;
    own.figure(|figure, _| {
        (figure.left_arm, figure.right_arm) = (Some(AIM), Some(AIM));
        figure.aim_at(vec3(0, 1.4, -40));
    })?;
    own.go(50, Vec2::ZERO)?;
    let ahead = own.barrel();
    let long_was = long(ahead);
    for target in [
        [-20.0, 1.4, -20.0],
        [20.0, 1.4, -30.0],
        [4.0, 12.0, -20.0],
        [0.0, -6.0, -12.0],
    ] {
        let [x, y, z] = target;
        own.figure(move |figure, _| figure.aim_at(vec3(num(x), num(y), num(z))))?;
        for step in 0..3 {
            // Standing, and then going past it.
            own.game.hold(Walk::AIM);
            own.go(40, vec2(num(0.1) * step, 0))?;
            let barrel = own.barrel();
            assert!(
                (long(barrel) - long_was).abs() < 0.01,
                "a hand left the rifle"
            );
            let at = own.at()?;
            let to = less(target, [at[0], at[1] + 1.4, at[2]]);
            let [was, now, wants] = [ahead, barrel, to].map(ways);
            for way in 0..2 {
                let off = now[way] - was[way] - wants[way];
                assert!(
                    off.abs() < 7.0,
                    "{target:?}: {off} degrees off, {now:?} for {wants:?}"
                );
            }
        }
        own.game.release(Walk::AIM);
    }
    Ok(())
}

#[test]
fn a_magazine_is_changed_on_the_way_and_the_hand_comes_back() -> Result {
    let mut own = Armed::new()?;
    own.figure(|figure, _| {
        (figure.left_arm, figure.right_arm) = (Some(AIM), Some(AIM));
        figure.stance = WOUNDED;
    })?;
    let north = vec2(0, num(0.15));
    own.go(60, north)?;
    let held = long(own.barrel());
    own.figure(|figure, tick| figure.play(RELOAD, tick))?;
    own.go(48, north)?;
    let look = own.game.screen().figure(own.hero).expect("it walks");
    assert_eq!(look.act.as_deref(), Some("Rifle_Reload"));
    assert_eq!(look.clip, "Wounded_Walk");
    let [left, right, _] = own.places();
    assert!(left[1] < right[1] - 0.2, "{left:?} and {right:?}");
    own.go(80, north)?;
    assert!((long(own.barrel()) - held).abs() < 0.02);
    Ok(())
}

#[test]
fn a_back_bends_the_way_a_blow_went_and_comes_upright_again() -> Result {
    let mut own = Armed::new()?;
    let [_, _, stood] = own.places();
    for push in [[4.0, 0.0, 0.0], [0.0, 0.0, 4.0], [0.0, 0.0, -4.0]] {
        let (who, [x, y, z]) = (own.hero, push);
        let push3 = vec3(num(x), num(y), num(z));
        own.game.spawn((Thrown { who, push: push3 },))?;
        let (mut most, mut feet) = (0.0_f32, 0.0_f32);
        for _ in 0..30 {
            own.go(1, Vec2::ZERO)?;
            let [_, _, head] = own.places();
            most = most.max(dot(less(head, stood), push) / 4.0);
            let look = own.game.screen().figure(who).expect("it stands");
            feet = feet.max(look.planted().map(|foot| foot.slide).fold(0.0, f32::max));
        }
        assert!((0.1..0.6).contains(&most), "{push:?}: {most} m");
        assert!(feet < 0.01, "its feet slid {feet} m");
        own.go(70, Vec2::ZERO)?;
        let [_, _, head] = own.places();
        assert!(long(less(head, stood)) < 0.03, "{head:?} and {stood:?}");
    }
    Ok(())
}

#[test]
fn every_foot_that_comes_down_says_where_and_on_what() -> Result {
    let mut own = Armed::new()?;
    // It stands on the plate too.
    own.figure(|figure, _| *figure = Figure::new())?;
    own.go(200, vec2(0, num(-0.3)))?;
    let mut steps = STEPS.take();
    // Once it is on its way, one foot comes down after the other.
    steps.retain(|step| step.place.z > 1);
    assert!(steps.len() >= 5, "{} steps", steps.len());
    let far = own.at()?;
    assert!(far[2] > 4.0, "{far:?}");
    for (at, pair) in steps.windows(2).enumerate() {
        assert_ne!(pair[0].foot, pair[1].foot, "step {at}");
        let way = long(less(pair[1].place.f32(), pair[0].place.f32()));
        assert!(
            (0.1..1.2).contains(&way),
            "step {at} is {way} m from the last"
        );
    }
    for step in &steps {
        assert_eq!(step.who, own.hero);
        // The plate goes from 2 to 4 m, and is 2 cm high.
        let [_, height, z] = step.place.f32();
        let on: Option<Layer> = step.under.layer;
        if (2.05..3.95).contains(&z) {
            assert_eq!(on, Some(METAL), "{step:?}");
            assert!((height - 0.02).abs() < 0.02, "{step:?}");
        } else if !(1.9..4.1).contains(&z) {
            assert_ne!(on, Some(METAL), "{step:?}");
        }
        assert!(
            step.normal.y > num(0.99) && step.facing.z > num(0.9),
            "{step:?}"
        );
    }
    Ok(())
}

#[test]
fn what_is_of_another_model_is_said_once_and_left_out() -> Result {
    let mut own = Armed::new()?;
    own.figure(|figure, tick| {
        figure.right_arm = Some(super::acts::CARRY);
        figure.play(RELOAD, tick);
    })?;
    own.go(3, Vec2::ZERO)?;
    let all = own.game.screen().diagnostics().join("\n");
    assert_eq!(all.matches("T0626").count(), 1, "{all}");
    assert!(all.contains("Carry") && all.contains("mannequin"), "{all}");
    Ok(())
}
