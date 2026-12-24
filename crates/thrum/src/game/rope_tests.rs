//! What placing attached things costs, counted in places worked out and not in time.
use crate::{Result, TestGame, physics, physics3d, prelude::*};

/// The links of the short rope. The long one has twice as many.
const LINKS: i32 = 100;

#[derive(Component)]
struct Head;

fn turn2d(mut heads: Query<'_, &mut Transform2d, With<Head>>) {
    for at in &mut heads {
        at.position.x += num(0.1);
        at.turn = at.turn + Angle::degrees(5);
    }
}

fn turn3d(mut heads: Query<'_, &mut Transform3d, With<Head>>) {
    for at in &mut heads {
        at.position.x += num(0.1);
        at.turn_y(Angle::degrees(5));
    }
}

/// Reads the space, so that it is built from every collider.
fn feel2d(space: Space2d<'_>) {
    let _ = space.nearest(Vec2::ZERO).count();
}

fn feel3d(space: Space3d<'_>) {
    let _ = space.nearest(Vec3::ZERO).count();
}

#[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
fn wave2d(heads: Query<'_, Entity, With<Head>>, mut shown: Shown<'_, Sprite>) {
    for head in &heads {
        shown.of(head).offset([0.0, 0.5]);
    }
}

#[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
fn wave3d(heads: Query<'_, Entity, With<Head>>, mut shown: Shown<'_, Model>) {
    for head in &heads {
        shown.of(head).offset([0.0, 0.5, 0.0]);
    }
}

#[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
fn read2d(poses: Query<'_, &Pose2d>) {
    assert!(poses.iter().all(|pose| pose.position[0].is_finite()));
}

#[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
fn read3d(poses: Query<'_, &Pose3d>) {
    assert!(poses.iter().all(|pose| pose.position[0].is_finite()));
}

/// Things that are each seen, lit, heard, touched and stepped. When `hung`, each is attached to the
/// one before it, and the first to a head that moves and turns in every tick and in every picture.
pub(in crate::game) fn things(links: i32, hung: bool, flat: bool) -> Game {
    let hum = Sound::looping(SoundAsset::new("rope/hum"));
    let out = num(0.2);
    let lay2d = move |mut entities: Entities<'_>| {
        let art = Sprite::new(SpriteAsset::new("rope/head"));
        let mut before = hung.then(|| entities.spawn((Transform2d::ORIGIN, art, Head)));
        for link in 0..links {
            let seen = Shape2d::circle(0.1).color(Color::RED);
            let lamp = Light2d::point(Color::WHITE, 1);
            let body = (Body2d::kinematic(), Collider2d::circle(0.1));
            let at = Transform2d::at(out * link, 0);
            let link = entities.spawn((at, seen, lamp, hum, body.0, body.1));
            if let Some(before) = &mut before {
                let on = Transform2d::at(out, 0);
                entities.attach(link).to(*before).keep_local(on);
                *before = link;
            }
        }
    };
    let lay3d = move |mut entities: Entities<'_>| {
        let art = Model::sphere(0.2);
        let mut before = hung.then(|| entities.spawn((Transform3d::ORIGIN, art, Head)));
        for link in 0..links {
            let seen = Model::sphere(0.1);
            let lamp = Light3d::point(Color::WHITE, 1);
            let body = (Body3d::kinematic(), Collider3d::sphere(0.1));
            let at = Transform3d::at(out * link, 0, 0);
            let link = entities.spawn((at, seen, lamp, hum, body.0, body.1));
            if let Some(before) = &mut before {
                let on = Transform3d::at(out, 0, 0);
                entities.attach(link).to(*before).keep_local(on);
                *before = link;
            }
        }
    };
    Game::new("Rope")
        .component::<Head>()
        .max_entities(512)
        .tick_rate(10)
        .scene(move |scene: &mut Scene| {
            if flat {
                scene.camera(Camera2d::exactly(16.0, 9.0));
                scene.lighting(Lighting2d::ambient(Color::NIGHT));
                scene.on_enter(lay2d);
                scene.rules((turn2d, feel2d, physics::step));
                scene.each_frame(wave2d);
                scene.each_frame(read2d);
            } else {
                scene.camera(Camera3d::looking_at([0.0, 1.0, 12.0], [0.0; 3]));
                scene.on_enter(lay3d);
                scene.rules((turn3d, feel3d, physics3d::step));
                scene.each_frame(wave3d);
                scene.each_frame(read3d);
            }
        })
}

/// That a rope of 200 costs twice what one of 100 does, a few places for each link, and that
/// nothing is worked out in a world where nothing is attached.
pub(in crate::game) fn assert_in_proportion(
    what: &str,
    mut cost: impl FnMut(i32, bool) -> Result<usize>,
) -> Result {
    let [short, long] = [cost(LINKS, true)?, cost(2 * LINKS, true)?];
    let links = LINKS as usize;
    println!(
        "{what}: {short} places for {links} links, {long} for {}",
        2 * links
    );
    assert!(short >= links, "{what} places no link: {short}");
    assert!(long <= 2 * short + 10, "{what}: {short}, then {long}");
    assert!(short <= 10 * links, "{what}: {short}");
    assert_eq!(cost(2 * LINKS, false)?, 0, "{what} of loose things");
    Ok(())
}

/// What one tick and then one picture halfway to it cost a rope that has settled.
fn costs(links: i32, hung: bool, flat: bool) -> Result<[usize; 2]> {
    let mut game = things(links, hung, flat).test()?;
    game.step_ticks(3)?;
    game.screen().advance(seconds(0.05))?;
    let settled = TestGame::attached_places();
    game.step()?;
    let stepped = TestGame::attached_places();
    game.screen().advance(seconds(0.05))?;
    rows(&game);
    Ok([stepped - settled, TestGame::attached_places() - stepped])
}

/// Ask for every entity's two places, as the rows of a tick do.
fn rows(game: &TestGame) {
    let page = game.runtime.latest().expect("a page");
    let standing = game.standing(&page);
    page.visit(|handle, _| {
        let entity = Entity(page.stable_id(handle.slot).expect("a live entity").0);
        let _ = standing.ends::<Transform2d>(handle, entity);
        let _ = standing.ends::<Transform3d>(handle, entity);
    });
}

#[test]
fn a_rope_costs_in_proportion_to_its_length_and_loose_things_nothing() -> Result {
    for (flat, name) in [(true, "2D"), (false, "3D")] {
        for (part, what) in [(0, "tick"), (1, "picture")] {
            assert_in_proportion(&format!("{name} {what}"), |links, hung| {
                Ok(costs(links, hung, flat)?[part])
            })?;
        }
    }
    Ok(())
}

/// The engine sizes a body that a rule changed where its entity stands, so a rule that changes every
/// link of a rope asks for every link's place.
#[test]
fn a_rule_that_changes_every_link_costs_in_proportion_to_them() -> Result {
    type Change = fn(&mut TestGame) -> Result;
    let changes: [(bool, Change); 4] = [
        (true, |game| {
            game.run(|mut bodies: Query<'_, &mut Body2d>| {
                bodies
                    .iter_mut()
                    .for_each(|body| body.set_velocity(vec2(0, 1)));
            })
        }),
        (true, |game| {
            game.run(|mut colliders: Query<'_, &mut Collider2d>| {
                colliders
                    .iter_mut()
                    .for_each(|collider| *collider = Collider2d::circle(0.15));
            })
        }),
        (false, |game| {
            game.run(|mut bodies: Query<'_, &mut Body3d>| {
                bodies
                    .iter_mut()
                    .for_each(|body| body.set_velocity(vec3(0, 1, 0)));
            })
        }),
        (false, |game| {
            game.run(|mut colliders: Query<'_, &mut Collider3d>| {
                colliders
                    .iter_mut()
                    .for_each(|collider| *collider = Collider3d::sphere(0.15));
            })
        }),
    ];
    for (index, (flat, change)) in changes.into_iter().enumerate() {
        let cost = |links: i32| -> Result<usize> {
            let mut game = things(links, true, flat).test()?;
            game.step_ticks(3)?;
            // On a grown parent a body has another size than its own transform gives it.
            game.run(move |mut heads: Query<'_, &mut Transform3d, With<Head>>| {
                assert_eq!(heads.is_empty(), flat, "the rope is laid");
                heads.iter_mut().for_each(|at| at.scale = num(1.5));
            })?;
            game.step()?;
            let before = TestGame::attached_places();
            change(&mut game)?;
            Ok(TestGame::attached_places() - before)
        };
        let [short, long] = [cost(LINKS)?, cost(2 * LINKS)?];
        println!("change {index}: {short} places for {LINKS} links, then {long}");
        assert!(
            long <= 2 * short + 10,
            "change {index}: {short}, then {long}"
        );
        assert!(short <= 2 * LINKS as usize, "change {index}: {short}");
        // Only a 2D body that a rule set going is known by its own transform.
        assert_eq!(short == 0, index == 0, "change {index}: {short}");
    }
    Ok(())
}
