//! A match in 3D: predicted characters, a wall the rules raise, and a late joiner who is told of
//! both, with no window.

use thrum::{RulesModule, prelude::*};

const GROUND: Layer = Layer::new("ground");
const HUM: SoundAsset = SoundAsset::new("match3d/hum");
const TICK: f64 = 1.0 / 60.0;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}

#[derive(Component)]
struct Hero {
    fall: Num,
}

#[derive(Resource, Default)]
struct Works(u32);

mod rules {
    use super::{GROUND, HUM, Hero, Walk, Works};
    use thrum::prelude::*;

    /// A hill. Half a second in every hero gets a hat with a lamp that hums, and a second in a wall goes up across the way.
    pub(super) fn build(mut level: LevelMut3d<'_>) {
        let hill = [[0, 0, 0, 0], [0, 1, 1, 0], [0, 1, 1, 0], [0, 0, 0, 0]];
        level.load(&Terrain::from_heights(hill, 4), GROUND);
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rule parameters are lent by value"
    )]
    pub(super) fn raise(
        mut level: LevelMut3d<'_>,
        mut works: ResMut<'_, Works>,
        heroes: Query<'_, Entity, With<Hero>>,
        mut entities: Entities<'_>,
    ) {
        works.0 += 1;
        if works.0 == 30 {
            for hero in &heroes {
                let hat = entities.spawn((
                    Transform3d::ORIGIN,
                    Model::sphere(0.2),
                    Light3d::point(Color::WHITE, 5),
                    Sound::looping(HUM),
                ));
                let on_top = Transform3d::at(0, 1, 0);
                entities.attach(hat).to(hero).keep_local(on_top);
            }
        }
        if works.0 == 60 {
            level.add_box(vec3(4, 1, 0), vec3(0.5, 4, 12), GROUND);
        }
    }

    pub(super) fn hero(joined: Joined) -> impl Spawn {
        (
            Transform3d::at(-5, 1, joined.player.index()),
            Collider3d::capsule(0.35, 1.8).standing(),
            Hero { fall: Num::ZERO },
            Model::capsule(0.35, 1.8).standing(),
        )
    }

    pub(super) fn walk(
        at: &mut Transform3d,
        hero: &mut Hero,
        shape: &Collider3d,
        walk: &Walk,
        level: Level3d<'_>,
        tick: Tick,
    ) {
        hero.fall -= tick.dt() * 20;
        let velocity = vec3(walk.x * 5, hero.fall, 0);
        let moved = level
            .move_shape(at.position, shape, velocity * tick.dt())
            .on(GROUND);
        hero.fall = moved.slide(velocity).y;
        at.follow(&moved);
    }
}

fn game() -> Game {
    Game::new("Hill match")
        .add(RulesModule::declared(
            module_path!(),
            "crate::match3d::rules",
            Some("hill rules"),
            None,
            (None, None, "it", None),
        ))
        .resource(Works::default())
        .multiplayer(Multiplayer::players(1..=4))
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default());
            scene.on_enter(rules::build);
            scene.rules(rules::raise);
            scene.players().spawn(rules::hero).control(rules::walk);
        })
}

#[test]
fn a_predicted_walk_over_a_hill_agrees_and_a_late_joiner_meets_the_raised_wall() -> Result {
    // With the hero alone in a crowd, and with all of a small world.
    for cost in [seconds(0.005), Seconds::ZERO] {
        walk_over_the_hill(cost)?;
    }
    Ok(())
}

fn walk_over_the_hill(cost: Seconds) -> Result {
    let mut table = TestMatch::setup(game).tick_cost(cost).start_match()?;
    table.step_for(seconds(0.1))?;
    let guest = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(0.5))?;
    let hero = table.peer(guest).my_character()?;
    let worn = move |family: Family<'_>| family.children(hero).next().expect("a hat");
    let hat = table.peer(guest).run(worn)?;
    table.peer(guest).steer(Walk::X, 1);
    let mut top = Num::ZERO;
    let mut ahead = 0.0_f32;
    for _ in 0..150 {
        table.step_for(seconds(TICK))?;
        assert!(table.digests_agree());
        let confirmed = table.host().get::<Transform3d>(hero)?.position;
        top = top.max(confirmed.y);
        // The guest sees its own hero ahead of the match, and the hat, its lamp and its hum on it.
        let peer = table.peer(guest);
        peer.screen().picture(true)?;
        let [x, y, z] = peer.screen().model_pose(hero).expect("a hero").position;
        let seen = peer.screen().model_pose(hat).expect("a hat").position;
        let off = [seen[0] - x, seen[1] - y - 1.0, seen[2] - z];
        assert!(off.iter().all(|axis| axis.abs() < 1e-3), "{off:?}");
        let lamps = peer.screen().lights3d();
        let lamp = lamps.iter().find(|lamp| lamp.entity == Some(hat));
        let hums = peer.screen().sounding();
        let hum = hums.iter().find(|hum| hum.entity == hat);
        let hum = hum.and_then(|hum| hum.at3d).map(Vec3::f32);
        for at in [lamp.map(|lamp| lamp.at), hum] {
            let at = at.expect("a lamp and a hum");
            assert!(at.iter().zip(seen).all(|(a, b)| (a - b).abs() < 1e-3));
        }
        ahead = ahead.max(x - confirmed.x.f32());
    }
    assert!(ahead > 0.3, "the hero never ran ahead: {ahead}");
    // Over the hill, and stopped by the wall that went up on the way.
    let at = table.host().get::<Transform3d>(hero)?.position;
    assert!(top > num(0.99), "{top:?}");
    assert!((at.x - 3.39).abs() < 0.02, "{at:?}");

    let late = table.join(Link::delayed(seconds(0.06)))?;
    let mut seated = 0;
    for _ in 0..60 {
        table.step_for(seconds(TICK))?;
        if seated > 0 || table.peer(late).my_player().is_ok() {
            seated += 1;
            assert!(table.digests_agree());
        }
    }
    assert!(seated > 20);
    assert_eq!(table.peer(late).level3d().piece_count(), 2);
    Ok(())
}
