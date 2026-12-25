//! What a rule builds out of several things it has only just spawned stands where it was put.
use thrum::prelude::*;

prefabs! {
    const LAMP: Prefab = "lamp";
}

const GLASS: Part = Part::new("glass");

pub(super) fn play() -> Result {
    let quarter = Angle::degrees(90);
    let mut game = Game::new("newborn")
        .prefab(
            LAMP,
            PrefabDef::new((Transform3d::at(1, 0, 0),)).part(GLASS, (Transform3d::at(0, 2, 0),)),
        )
        .scene(|_: &mut Scene| {})
        .test()?;
    let ship = game.spawn((Transform3d::at(100, 0, 0), Transform2d::at(7, 0)))?;
    let said = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let told = std::sync::Arc::clone(&said);
    game.run(move |mut entities: Entities<'_>| {
        let mut told = told.lock().expect("one reader");
        let mut place = |entities: &Entities<'_>, name: &'static str, entity: Entity| {
            told.push((name, entity, entities.world3d(entity)));
        };
        let post = entities.spawn((Transform3d::at(5, 0, -3).turned_y(quarter),));
        place(&entities, "a tuple", post);
        let lamp = entities.spawn(LAMP.at_point(entities.world3d(post).position + Vec3::UP));
        place(&entities, "a prefab", lamp);
        let glass = entities.part(lamp, GLASS);
        place(&entities, "its part", glass);
        entities.insert(post, Transform3d::at(6, 0, -3).turned_y(quarter));
        place(&entities, "after an insert", post);
        let arm = entities.spawn((Transform3d::at(0, 1, 0),));
        entities
            .attach(arm)
            .to(post)
            .keep_local(Transform3d::at(1, 0, 0));
        place(&entities, "attached", arm);
        entities.attach(lamp).to(arm).keep_world();
        place(&entities, "kept in the world", glass);
        entities.detach(arm).at(Transform3d::at(9, 9, 9));
        place(&entities, "taken along", glass);
        entities
            .attach(post)
            .to(ship)
            .keep_local(Transform3d::ORIGIN);
        place(&entities, "on something older", post);
        assert_eq!(entities.world2d(post), Transform2d::at(7, 0));
        assert_eq!(entities.world3d(ship).position, vec3(100, 0, 0));
    })?;
    let said = said.lock().expect("the rule is done");
    let near = |name: &str, x: i32, y: i32, z: i32| {
        let (_, _, at) = said.iter().find(|row| row.0 == name).expect("asked");
        assert!(
            at.position.distance(vec3(x, y, z)) < 0.001,
            "{name}: {at:?}"
        );
    };
    near("a tuple", 5, 0, -3);
    near("a prefab", 5, 1, -3);
    near("its part", 5, 3, -3);
    near("after an insert", 6, 0, -3);
    near("attached", 6, 0, -4);
    near("kept in the world", 5, 3, -3);
    near("on something older", 100, 0, 0);
    // What the rule was told last is what the world has.
    for name in ["taken along", "on something older"] {
        let &(_, entity, told) = said.iter().find(|row| row.0 == name).expect("asked");
        let is = game.run(move |family: Family<'_>| family.world3d(entity))?;
        assert!(
            is.position.distance(told.position) < 0.001,
            "{name}: {told:?}, {is:?}"
        );
    }
    Ok(())
}
