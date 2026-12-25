use std::sync::{Arc, Mutex};

use thrum::{TestGame, prelude::*};

#[derive(Resource, Default)]
struct Carry(Option<(Entity, Entity)>);

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn move_parent_and_attach(
    ids: Res<'_, Carry>,
    mut poses: Query<'_, (&mut Transform2d, &mut Transform3d)>,
    mut entities: Entities<'_>,
    family: Family<'_>,
) {
    let (parent, child) = ids.0.expect("fixture provides the parent and child");
    let before2 = family.world2d(parent);
    let before3 = family.world3d(parent);
    let (two, three) = poses.get_mut(parent).expect("fixture provides both poses");
    two.position.x = Num::from(20);
    three.position.x = Num::from(20);
    assert_eq!(entities.world2d(parent), before2);
    assert_eq!(family.world3d(parent), before3);
    assert_ne!(two.position.x, before2.position.x);
    assert_ne!(three.position.x, before3.position.x);
    let (read_two, read_three) = poses.get(parent).expect("the query sees its own writes");
    assert_eq!(
        (read_two.position.x, read_three.position.x),
        (Num::from(20), Num::from(20))
    );
    entities.attach(child).to(parent).keep_world();
}

#[test]
fn keep_world_uses_the_parent_pose_that_commits() -> Result {
    let mut game = Game::new("moving parent")
        .resource(Carry::default())
        .scene(|scene: &mut Scene| scene.rules(move_parent_and_attach))
        .test()?;
    let quarter = Angle::degrees(90);
    let parent = game.spawn((
        Transform2d::at(10, 0).turned(quarter).scaled(2),
        Transform3d::at(10, 0, 0).turned_y(quarter).scaled(2),
    ))?;
    let child2 = Transform2d::at(2, 4);
    let child3 = Transform3d::at(2, 4, 6);
    let child = game.spawn((child2, child3))?;
    game.run(move |mut ids: ResMut<'_, Carry>| ids.0 = Some((parent, child)))?;
    game.step()?;
    let digest = game.digest();
    game.run(move |family: Family<'_>| {
        assert_eq!(family.parent(child), Some(parent));
        assert_eq!(family.world2d(parent).position.x, Num::from(20));
        assert_eq!(family.world3d(parent).position.x, Num::from(20));
        assert!(family.world2d(child).same_encoding(&child2));
        assert!(family.world3d(child).same_encoding(&child3));
    })?;
    game.rewind(1)?;
    game.step()?;
    assert_eq!(game.digest(), digest);
    Ok(())
}

#[test]
fn detaching_before_retirement_keeps_the_child_eligible_for_despawn() -> Result {
    let mut game = Game::new("ordered retirement")
        .scene(|_: &mut Scene| {})
        .test()?;
    let parent = game.spawn(())?;
    let child = game.spawn((Transform2d::at(2, 3),))?;
    game.run(move |mut entities: Entities<'_>| {
        entities.attach(child).to(parent).keep_world();
    })?;
    game.run(move |mut entities: Entities<'_>| {
        entities.detach(child).keep_world();
        assert!(entities.despawn(parent));
        assert!(entities.despawn(child));
        assert!(!entities.despawn(child));
    })?;
    assert!(!game.alive(parent) && !game.alive(child));
    Ok(())
}

#[test]
fn structure_and_transform_components_follow_call_order() -> Result {
    let mut game = Game::new("ordered transform edits")
        .scene(|_: &mut Scene| {})
        .test()?;
    let owner = game.spawn((Transform2d::at(10, 0),))?;
    let child = game.spawn((Transform2d::ORIGIN,))?;
    let local = Transform2d::at(1, 0);
    let inserted = Transform2d::at(4, 0);
    game.run(move |mut entities: Entities<'_>| {
        entities.attach(child).to(owner).keep_local(local);
        entities.insert(child, inserted);
    })?;
    assert_eq!(game.get::<Transform2d>(child)?, inserted);
    game.run(move |mut entities: Entities<'_>| {
        entities.insert(child, inserted);
        entities.attach(child).to(owner).keep_local(local);
    })?;
    assert_eq!(game.get::<Transform2d>(child)?, local);
    game.run(move |family: Family<'_>| {
        assert_eq!(family.parent(child), Some(owner));
        assert_eq!(family.world2d(child), Transform2d::at(11, 0));
    })?;
    game.run(move |mut entities: Entities<'_>| {
        entities.detach(child).at(local);
        entities.remove::<Transform2d>(child);
    })?;
    assert!(game.get::<Transform2d>(child).is_err());
    Ok(())
}

#[test]
fn detaching_a_3d_origin_preserves_the_encoding() -> Result {
    let mut game = Game::new("drop a socket")
        .scene(|_: &mut Scene| {})
        .test()?;
    let owner = game.spawn((Transform3d::at(4, 2, 0)
        .turned_y(Angle::degrees(90))
        .scaled(2),))?;
    let child = game.spawn((Transform3d::ORIGIN,))?;
    game.run(move |mut entities: Entities<'_>| {
        entities
            .attach(child)
            .to(owner)
            .keep_local(Transform3d::ORIGIN);
    })?;
    let before = game.run(move |family: Family<'_>| family.world3d(child))?;
    game.run(move |mut entities: Entities<'_>| entities.detach(child).keep_world())?;
    game.run(move |family: Family<'_>| {
        assert_eq!(family.parent(child), None);
        assert!(family.world3d(child).same_encoding(&before));
    })?;
    Ok(())
}

#[test]
fn disable_and_enable_respect_pending_retirement() -> Result {
    let mut game = Game::new("ordered disabling")
        .scene(|_: &mut Scene| {})
        .test()?;
    let owner = game.spawn(())?;
    let retained = game.spawn(())?;
    let retiring = game.spawn(())?;
    let awake = game.spawn(())?;
    game.run(move |mut entities: Entities<'_>| {
        for child in [retained, retiring, awake] {
            entities
                .attach(child)
                .to(owner)
                .keep_local(Transform2d::ORIGIN);
        }
    })?;
    game.run(move |mut entities: Entities<'_>| {
        assert!(entities.disable(retiring));
        entities.detach(retained).keep_world();
        assert!(entities.despawn(owner));
        assert!(!entities.enable(retiring));
        assert!(!entities.disable(awake));
        assert!(entities.disable(retained));
    })?;
    assert!(!game.alive(retiring));
    assert!(!game.alive(awake));
    assert_eq!(game.find::<Disabled>(), [retained]);
    Ok(())
}

#[derive(Component)]
struct PickUp(Timer);

#[derive(Resource, Default)]
struct Actors(Option<[Entity; 5]>);

fn begin(mut entities: Entities<'_>, mut ids: ResMut<'_, Actors>) {
    let quarter = Angle::degrees(90);
    let root = entities.spawn((
        Transform2d::at(10, 20).turned(quarter).scaled(2),
        Transform3d::at(10, 20, 30).turned_y(quarter).scaled(2),
        PickUp(Timer::IDLE),
    ));
    let middle = entities.spawn((
        Transform2d::at(1, 2).turned(quarter).scaled(2),
        Transform3d::at(1, 2, 3).turned_y(quarter).scaled(2),
        PickUp(Timer::IDLE),
    ));
    let leaf = entities.spawn((
        Transform2d::at(2, 3),
        Transform3d::at(2, 3, 4),
        PickUp(Timer::IDLE),
    ));
    let loose = entities.spawn((Transform2d::at(8, 26), Transform3d::at(18, 28, 26)));
    let fraction = entities.spawn((Transform2d::at(Num::ONE / Num::from(10), 20),));
    entities
        .attach(middle)
        .to(root)
        .keep_local(Transform2d::at(1, 2).turned(quarter).scaled(2));
    entities
        .attach(leaf)
        .to(middle)
        .keep_local(Transform2d::at(2, 3));
    ids.0 = Some([root, middle, leaf, loose, fraction]);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn edit(tick: Tick, mut entities: Entities<'_>, ids: Res<'_, Actors>) {
    let [root, middle, leaf, loose, fraction] = ids.0.expect("fixture provides this value");
    if tick.seconds() == seconds(1) {
        let before2 = entities.world2d(loose);
        let before3 = entities.world3d(loose);
        assert_eq!(entities.children(root).collect::<Vec<_>>(), [middle]);
        assert_eq!(
            entities.world2d(leaf),
            Transform2d::at(-2, 10)
                .turned(Angle::degrees(180))
                .scaled(4)
        );
        assert_eq!(
            entities.world3d(leaf),
            Transform3d::at(8, 36, 12)
                .turned_y(Angle::degrees(180))
                .scaled(4)
        );
        entities.attach(loose).to(root).keep_world();
        entities.attach(fraction).to(root).keep_world();
        assert_eq!(entities.parent(loose), None);
        assert!(entities.world2d(loose).same_encoding(&before2));
        assert!(entities.world3d(loose).same_encoding(&before3));
        assert!(entities.disable(root));
        assert!(!entities.disable(root));

        let reserved = entities.spawn((Transform2d::at(1, 1), PickUp(Timer::IDLE)));
        entities
            .attach(reserved)
            .to(middle)
            .keep_local(Transform2d::at(1, 1));
        assert_eq!(entities.children(middle).collect::<Vec<_>>(), [leaf]);
    } else if tick.seconds() == seconds(2) {
        assert_eq!(
            entities.children(root).collect::<Vec<_>>(),
            [middle, loose, fraction]
        );
        assert_eq!(entities.children(middle).len(), 2);
        assert_eq!(entities.parent(leaf), Some(middle));
        assert!(
            entities
                .world2d(loose)
                .same_encoding(&Transform2d::at(8, 26))
        );
        assert!(
            entities
                .world3d(loose)
                .same_encoding(&Transform3d::at(18, 28, 26))
        );
        let delta = entities.world2d(fraction).position.x - Num::ONE / Num::from(10);
        let bound = Num::from(10) / Num::from(1 << 17);
        assert!((-bound..=bound).contains(&delta));
        entities.detach(loose).keep_world();
        entities.detach(fraction).at(Transform2d::at(5, 3));
        assert!(entities.enable(root));
        assert!(!entities.enable(root));
        assert_eq!(entities.parent(loose), Some(root));
    } else if tick.seconds() == seconds(3) {
        assert_eq!(entities.parent(loose), None);
        assert_eq!(entities.parent(fraction), None);
        assert!(
            entities
                .world2d(loose)
                .same_encoding(&Transform2d::at(8, 26))
        );
        assert!(
            entities
                .world3d(loose)
                .same_encoding(&Transform3d::at(18, 28, 26))
        );
        assert_eq!(entities.world2d(fraction), Transform2d::at(5, 3));
        assert!(entities.despawn(root));
        assert!(!entities.despawn(leaf));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn inspect(
    tick: Tick,
    ordinary: Query<'_, (Entity, &PickUp)>,
    sleeping: Query<'_, (Entity, &PickUp), Disabled>,
) {
    if tick.seconds() == seconds(1) {
        assert!(ordinary.is_empty());
        assert_eq!(sleeping.count(), 4);
        assert!(sleeping.iter().all(|(_, pickup)| pickup.0 == Timer::IDLE));
    } else if tick.seconds() == seconds(2) {
        assert_eq!(ordinary.count(), 4);
        assert!(sleeping.is_empty());
    } else if tick.seconds() == seconds(3) {
        assert!(ordinary.is_empty());
        assert!(sleeping.is_empty());
    }
}

#[test]
fn transforms_and_barriers_replay_bit_for_bit() -> Result {
    let mut game = Game::new("family")
        .max_entities(8)
        .tick_rate(1)
        .resource(Actors::default())
        .scene(|scene: &mut Scene| {
            scene.on_enter(begin);
            scene.rules((edit, inspect));
        })
        .test()?;
    let [root, middle, leaf, loose, fraction] = game
        .resource::<Actors>()?
        .0
        .expect("fixture provides this value");
    let before = game.digest();
    game.step()?;
    let first = game.digest();
    game.step()?;
    let second = game.digest();
    game.step()?;
    let third = game.digest();
    assert!(!game.alive(root) && !game.alive(middle) && !game.alive(leaf));
    assert!(game.alive(loose) && game.alive(fraction));
    game.rewind(3)?;
    assert_eq!(game.digest(), before);
    for expected in [first, second, third] {
        game.step()?;
        assert_eq!(game.digest(), expected);
    }
    Ok(())
}

#[test]
fn the_parent_changes_the_digest_with_identical_components() -> Result {
    let mut game = Game::new("parent digest")
        .max_entities(4)
        .scene(|_: &mut Scene| {})
        .test()?;
    let first = game.spawn(())?;
    let second = game.spawn(())?;
    let local = Transform2d::at(1, 2);
    let child = game.spawn((local,))?;
    game.run(move |mut entities: Entities<'_>| entities.attach(child).to(first).keep_local(local))?;
    let digest = game.digest();
    game.run(move |mut entities: Entities<'_>| {
        entities.attach(child).to(second).keep_local(local);
    })?;
    assert_ne!(game.digest(), digest);
    assert!(game.get::<Transform2d>(child)?.same_encoding(&local));
    game.run(move |mut entities: Entities<'_>| entities.attach(child).to(first).keep_local(local))?;
    assert_eq!(game.digest(), digest);
    Ok(())
}

#[test]
fn prefab_under_lands_at_the_next_rule() {
    crate::fixture("spawn_under", &[]);
}

/// What a rule builds out of several things it has only just spawned stands where it was put.
#[test]
fn a_rule_reads_where_it_has_just_spawned_something() {
    crate::fixture("newborn", &[]);
}

/// A rope of `links`, each a metre further, and where the rule that spawned it was told that its end is.
fn rope(links: i32, keep_world: bool) -> Result<(Entity, Vec3, TestGame)> {
    let mut game = Game::new("rope").scene(|_: &mut Scene| {}).test()?;
    let end = Arc::new(Mutex::new(None));
    let told = Arc::clone(&end);
    game.run(move |mut entities: Entities<'_>| {
        let mut last = entities.spawn((Transform3d::ORIGIN,));
        for place in 1..=links {
            let link = entities.spawn((Transform3d::at(place, 0, 0),));
            let attached = entities.attach(link).to(last);
            if keep_world {
                attached.keep_world();
            } else {
                attached.keep_local(Transform3d::at(1, 0, 0));
            }
            last = link;
        }
        *told.lock().expect("one rule") = Some((last, entities.world3d(last).position));
    })?;
    let (end, told) = end.lock().expect("one rule").expect("the rule ran");
    Ok((end, told, game))
}

/// Each place is worked out once, or a rope that keeps its place would double its cost with each link.
#[test]
fn a_long_chain_that_a_rule_builds_ends_where_the_rule_was_told() -> Result {
    for keep_world in [false, true] {
        let (end, told, mut game) = rope(150, keep_world)?;
        let is = game.run(move |family: Family<'_>| family.world3d(end))?;
        assert_eq!(told, vec3(150, 0, 0), "keep_world: {keep_world}");
        assert_eq!(is.position, told, "keep_world: {keep_world}");
    }
    Ok(())
}

#[test]
fn a_place_follows_every_later_move_of_what_carries_it() -> Result {
    let mut game = Game::new("crane").scene(|_: &mut Scene| {}).test()?;
    game.run(|mut entities: Entities<'_>| {
        let spawned = [1, 2, 3].map(|x| entities.spawn((Transform3d::at(x, 0, 0),)));
        let [mast, arm, hook] = spawned;
        // From the end to the root, asking on the way.
        entities.attach(hook).to(arm).keep_world();
        assert_eq!(entities.world3d(hook).position, vec3(3, 0, 0));
        entities
            .attach(arm)
            .to(mast)
            .keep_local(Transform3d::at(0, 5, 0));
        assert_eq!(entities.world3d(hook).position, vec3(2, 5, 0));
        entities.insert(mast, Transform3d::at(10, 0, 0));
        assert_eq!(entities.world3d(hook).position, vec3(11, 5, 0));
        entities.detach(hook).keep_world();
        entities.insert(mast, Transform3d::at(20, 0, 0));
        assert_eq!(entities.world3d(hook).position, vec3(11, 5, 0));
        assert_eq!(entities.world3d(arm).position, vec3(20, 5, 0));
    })
}

#[test]
fn a_ring_of_new_things_moves_nothing_and_is_refused() -> Result {
    let mut game = Game::new("ring").scene(|_: &mut Scene| {}).test()?;
    let error = game
        .run(|mut entities: Entities<'_>| {
            let spawned = [1, 2, 3].map(|x| entities.spawn((Transform3d::at(x, 0, 0),)));
            let [first, second, third] = spawned;
            entities.attach(second).to(first).keep_world();
            entities.attach(third).to(second).keep_world();
            entities.attach(first).to(third).keep_world();
            assert_eq!(entities.world3d(first).position, vec3(1, 0, 0));
            assert_eq!(entities.world3d(third).position, vec3(3, 0, 0));
        })
        .expect_err("a ring has no root");
    assert_eq!(error.code(), "T0310", "{error}");
    Ok(())
}

#[test]
fn the_place_of_something_gone_is_refused_and_not_the_origin() -> Result {
    let mut game = Game::new("gone").scene(|_: &mut Scene| {}).test()?;
    let gone = game.spawn((Transform3d::at(4, 0, 0),))?;
    game.despawn(gone)?;
    let error = game
        .run(move |family: Family<'_>| family.world3d(gone))
        .expect_err("nothing is there");
    assert!(
        error
            .to_string()
            .contains("was not in the world when the rule began"),
        "{error}"
    );
    let error = game
        .run(move |entities: Entities<'_>| entities.world2d(gone))
        .expect_err("nothing is there");
    assert_eq!(error.code(), "T0313");
    Ok(())
}
