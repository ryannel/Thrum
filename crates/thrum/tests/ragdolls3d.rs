//! People who fall, through the SDK's public names and with no window: what a `Ragdoll` does to its
//! entity and to what it falls on. How it looks is in `tools/thrum-cli/tests/figures/falls.rs`.

#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use thrum::TestGame;
use thrum::prelude::*;

const STONE: Layer = Layer::new("stone");
const PEOPLE: Layer = Layer::new("people");

/// The limbs of the third-person template's person, by the millimetre.
const LIMBS: Limbs = Limbs::new(
    "person",
    &[
        [0.0, 0.0, -0.054, 0.911, 0.004, 0.054, 0.911, 0.004, 0.13],
        [1.0, 0.0, 0.0, 1.032, 0.009, 0.0, 1.202, 0.009, 0.127],
        [2.0, 1.0, 0.0, 1.202, 0.009, 0.0, 1.437, 0.006, 0.152],
        [3.0, 2.0, 0.0, 1.437, 0.006, 0.0, 1.656, -0.022, 0.11],
        [4.0, 2.0, -0.175, 1.357, 0.009, -0.21, 1.104, 0.022, 0.05],
        [5.0, 4.0, -0.21, 1.104, 0.022, -0.224, 0.807, -0.048, 0.042],
        [4.0, 2.0, 0.175, 1.357, 0.009, 0.21, 1.104, 0.022, 0.05],
        [5.0, 6.0, 0.21, 1.104, 0.022, 0.224, 0.807, -0.048, 0.042],
        [6.0, 0.0, -0.09, 0.911, 0.004, -0.099, 0.493, -0.035, 0.126],
        [7.0, 8.0, -0.099, 0.493, -0.035, -0.095, 0.085, 0.0, 0.061],
        [6.0, 0.0, 0.09, 0.911, 0.004, 0.099, 0.493, -0.035, 0.126],
        [7.0, 10.0, 0.099, 0.493, -0.035, 0.095, 0.085, 0.0, 0.061],
    ],
);

#[derive(Component)]
struct Heard;

/// Whom contacts named, in the order of the ticks.
#[derive(Resource, Default)]
struct Touched(List<Entity, 64>);

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(STONE));
    scene.rules((walkers3d::step, physics3d::step, listen));
}

fn listen(
    contacts: Events<'_, Contact3d>,
    heard: Query<'_, Entity, With<Heard>>,
    mut touched: ResMut<'_, Touched>,
) {
    for contact in contacts.read() {
        let Some(b) = contact.b else {
            continue;
        };
        let a = contact.a;
        for (one, other) in [(a, b), (b, a)] {
            if heard.get(one).is_some() && touched.0.iter().all(|known| *known != other) {
                let _full = touched.0.push(other);
            }
        }
    }
}

fn game() -> Game {
    Game::new("Falls").resource(Touched::default()).scene(yard)
}

fn person(at: Vec3) -> impl Spawn {
    let shape = Collider3d::capsule(0.3, 1.7).standing().on(PEOPLE);
    (
        Transform3d::at(at.x, at.y, at.z),
        shape,
        Ragdoll::new(LIMBS),
    )
}

fn tell(
    game: &mut TestGame,
    who: Entity,
    tell: impl Fn(&mut Ragdoll) + Send + Sync + 'static,
) -> Result {
    game.run(move |mut dolls: Query<'_, &mut Ragdoll>| {
        if let Some(doll) = dolls.get_mut(who) {
            tell(doll);
        }
    })
}

fn stood(game: &TestGame, who: Entity) -> Result<Transform3d> {
    game.get(who)
}

fn lies(game: &TestGame, who: Entity) -> Result<bool> {
    Ok(game.get::<Ragdoll>(who)?.is_still())
}

#[test]
fn somebody_falls_knocks_a_crate_over_the_floor_and_gets_up() -> Result {
    let mut game = game().test()?;
    let who = game.spawn(person(vec3(0, 0, 0)))?;
    let shape = Collider3d::cuboid(0.4, 0.4, 0.4);
    let crate_ = game.spawn((
        Transform3d::at(0, 0.2, -1.1),
        shape,
        Body3d::dynamic().mass(6),
        Heard,
    ))?;
    game.step_ticks(30)?;
    assert_eq!(stood(&game, who)?.position, Vec3::ZERO, "it stands");
    tell(&mut game, who, |doll| {
        doll.fall(vec3(0, 0, -2));
        doll.push(vec3(0, 1.3, 0.2), vec3(0, 0, -90));
    })?;
    game.step()?;
    let doll = game.get::<Ragdoll>(who)?;
    assert!(doll.is_down() && !doll.is_up() && !doll.is_still());
    let hips = doll.hips().expect("it is down");
    assert!((hips.y - num(0.9)).abs() < num(0.1), "{hips:?}");
    game.step_until(seconds(6), |game| lies(game, who))?;
    let doll = game.get::<Ragdoll>(who)?;
    assert!(doll.hips().expect("it is down").y < num(0.7));
    let at = stood(&game, who)?.position;
    assert!(at.y.abs() < num(0.02) && at.z < num(-0.4), "{at:?}");
    // It hit the crate, and the crate knows who it was.
    assert!(stood(&game, crate_)?.position.z < num(-1.2));
    let touched = game.resource::<Touched>()?;
    assert!(
        touched.0.iter().any(|known| *known == who),
        "{:?}",
        touched.0
    );
    // A still one is left alone, and its component stays as it is.
    let digest = game.digest();
    let was = game.get::<Ragdoll>(who)?;
    game.step_ticks(60)?;
    assert_eq!(game.get::<Ragdoll>(who)?, was);
    assert_ne!(game.digest(), digest, "time goes on");
    tell(&mut game, who, Ragdoll::rise)?;
    game.step_ticks(20)?;
    assert!(!game.get::<Ragdoll>(who)?.is_up() && !lies(&game, who)?);
    game.step_until(seconds(3), |game| Ok(game.get::<Ragdoll>(who)?.is_up()))?;
    let up = stood(&game, who)?;
    assert!(up.position.y.abs() < num(0.02), "{up:?}");
    Ok(())
}

/// He falls from the origin with a body of his own and gets up metres away, with a crate asleep half
/// way and another a step from where he lies.
fn gets_up_among_crates(own: &Body3d) -> Result {
    let mut game = game().test()?;
    let shape = Collider3d::capsule(0.3, 1.7).standing().on(PEOPLE);
    let who = game.spawn((Transform3d::ORIGIN, shape, Ragdoll::new(LIMBS), *own, Heard))?;
    game.step_ticks(10)?;
    tell(&mut game, who, |doll| {
        doll.fall(vec3(0, 0, -5));
        doll.push(vec3(0, 1.3, 0), vec3(0, 0, -200));
    })?;
    game.step_until(seconds(10), |game| lies(game, who))?;
    let lay = stood(&game, who)?.position;
    assert!(lay.z < -3, "{lay:?}");
    let mut boxes = Vec::new();
    for at in [lay * num(0.3), lay + vec3(1, 0, 0)] {
        let shape = Collider3d::cuboid(0.6, 0.6, 0.6);
        let body = Body3d::dynamic().mass(10);
        boxes.push(game.spawn((Transform3d::at(at.x, 0.3, at.z), shape, body))?);
    }
    game.step_ticks(60)?;
    let places = |game: &TestGame| -> Result<Vec<Vec3>> {
        let places = boxes.iter().map(|&own| Ok(stood(game, own)?.position));
        places.collect()
    };
    let were = places(&game)?;
    tell(&mut game, who, Ragdoll::rise)?;
    while !game.get::<Ragdoll>(who)?.is_up() {
        game.step()?;
        assert_eq!(places(&game)?, were, "nobody touched them");
    }
    // He is back in the world where he stands, and has not gone there.
    let up = stood(&game, who)?.position;
    game.step_ticks(30)?;
    assert_eq!(places(&game)?, were, "nobody touched them");
    let body = game.get::<Body3d>(who)?;
    assert!(body.velocity().length() < num(0.01), "{body:?}");
    let stands = stood(&game, who)?.position;
    assert!((stands - up).length() < num(0.03), "{up:?} {stands:?}");
    let ball = Body3d::dynamic().moving(vec3(5, 0, 0));
    let from = Transform3d::at(up.x - 1, 1, up.z);
    let ball = game.spawn((from, Collider3d::sphere(0.1), ball))?;
    game.step_ticks(30)?;
    assert!(stood(&game, ball)?.position.x < up.x, "it met him");
    let touched = game.resource::<Touched>()?;
    assert!(touched.0.iter().any(|known| *known == ball));
    Ok(())
}

#[test]
fn a_kinematic_body_comes_back_where_he_stands_and_sweeps_nothing_on_the_way() -> Result {
    gets_up_among_crates(&Body3d::kinematic())
}

#[test]
fn a_dynamic_body_comes_back_where_he_stands_and_sweeps_nothing_on_the_way() -> Result {
    gets_up_among_crates(&Body3d::dynamic().upright().mass(70))
}

#[test]
fn a_fall_replays_from_a_rewind_and_in_a_new_game() -> Result {
    let mut own = game().test()?;
    let who = own.spawn(person(vec3(0, 0.4, 0)))?;
    let run = |game: &mut TestGame| -> Result<Vec<u64>> {
        let mut digests = Vec::new();
        for _ in 0..90 {
            game.step()?;
            digests.push(game.digest());
        }
        Ok(digests)
    };
    tell(&mut own, who, |doll| doll.fall(vec3(3, 0, 1)))?;
    let digests = run(&mut own)?;
    own.rewind(60)?;
    for &digest in &digests[30..] {
        own.step()?;
        assert_eq!(own.digest(), digest);
    }
    let mut other = game().test()?;
    let who = other.spawn(person(vec3(0, 0.4, 0)))?;
    tell(&mut other, who, |doll| doll.fall(vec3(3, 0, 1)))?;
    assert_eq!(run(&mut other)?, digests);
    Ok(())
}

#[test]
fn who_is_held_by_something_cannot_fall() -> Result {
    let mut game = game().test()?;
    let cart = game.spawn((Transform3d::ORIGIN,))?;
    let who = game.spawn(person(vec3(0, 0, 0)))?;
    game.run(move |mut entities: Entities<'_>| {
        entities.attach(who).to(cart).keep_world();
    })?;
    tell(&mut game, who, |doll| doll.fall(Vec3::ZERO))?;
    let error = game.step().expect_err("it hangs from a cart");
    let text = error.to_string();
    assert!(
        text.contains("Ragdoll") && text.contains("attached"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_guard_who_falls_goes_on_with_his_order_once_he_is_up() -> Result {
    let mut game = game().test()?;
    let shape = Collider3d::capsule(0.3, 1.7).standing().on(PEOPLE);
    let mut walker = Walker3d::new();
    walker.walk_to(vec3(0, 0, -8));
    let senses = Senses3d::of(PEOPLE);
    let ragdoll = Ragdoll::new(LIMBS);
    let who = game.spawn((Transform3d::ORIGIN, shape, walker, senses, ragdoll))?;
    // Somebody whom he sees before him.
    game.spawn((
        Transform3d::at(1, 0, -4),
        Collider3d::capsule(0.3, 1.7).standing().on(PEOPLE),
    ))?;
    game.step_ticks(60)?;
    let sees =
        |game: &TestGame| -> Result<bool> { Ok(game.get::<Senses3d>(who)?.sees().is_some()) };
    assert!(sees(&game)?);
    let velocity = game.get::<Walker3d>(who)?.velocity();
    assert!(velocity.z < -1, "{velocity:?}");
    tell(&mut game, who, move |doll| doll.fall(velocity))?;
    game.step_until(seconds(6), |game| lies(game, who))?;
    let at = stood(&game, who)?.position;
    assert!(!sees(&game)?);
    game.step_ticks(60)?;
    assert_eq!(stood(&game, who)?.position, at);
    assert_eq!(game.get::<Walker3d>(who)?.going(), Going::Waiting);
    tell(&mut game, who, Ragdoll::rise)?;
    let arrived = |game: &TestGame| Ok(game.get::<Walker3d>(who)?.going() == Going::Arrived);
    game.step_until(seconds(15), arrived)?;
    assert!(stood(&game, who)?.position.z < num(-7.8));
    Ok(())
}

/// Somebody keeps his `Body3d` while his limbs take its place in the world, so a joint made to him then
/// lets go as one that he had when he fell, whichever end he is on.
#[test]
fn a_joint_to_somebody_who_is_down_lets_go() -> Result {
    #[derive(Resource, Default)]
    struct LetGo(List<Entity, 8>);
    fn count(broken: Events<'_, Broke3d>, mut let_go: ResMut<'_, LetGo>) {
        for broke in broken.read() {
            let _full = let_go.0.push(broke.entity);
        }
    }
    let let_go = |game: &TestGame| -> Result<Vec<Entity>> {
        Ok(game.resource::<LetGo>()?.0.iter().copied().collect())
    };
    let mut game = Game::new("Tied")
        .resource(Touched::default())
        .resource(LetGo::default())
        .scene(|scene: &mut Scene| {
            yard(scene);
            scene.rules(count);
        })
        .test()?;
    let who = game.spawn((
        Transform3d::at(0, 0, 0),
        Collider3d::capsule(0.3, 1.7).standing().on(PEOPLE),
        Ragdoll::new(LIMBS),
        Body3d::dynamic().upright(),
    ))?;
    let crate_ = |x| {
        (
            Transform3d::at(x, 0.2, 0),
            Collider3d::cuboid(0.4, 0.4, 0.4),
            Body3d::dynamic(),
            Tether3d::new(Vec3::ZERO, 4).to(who),
        )
    };
    let had = game.spawn(crate_(2))?;
    game.step_ticks(5)?;
    tell(&mut game, who, |doll| doll.fall(Vec3::ZERO))?;
    game.step_ticks(5)?;
    assert_eq!(let_go(&game)?, [had]);
    let late = game.spawn(crate_(3))?;
    let his = game.spawn((
        Transform3d::at(0, 0, 0),
        Tether3d::new(Vec3::ZERO, 4).of(who).to(had),
    ))?;
    game.step_ticks(5)?;
    assert!(game.get::<Ragdoll>(who)?.is_down());
    assert_eq!(let_go(&game)?, [had, late, his]);
    assert!(game.get::<Tether3d>(late)?.broken());
    Ok(())
}
