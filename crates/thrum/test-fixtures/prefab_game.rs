//! Checks required fields, defaults, variants, and authored prefab children.

extern crate thrum_engine as thrum;

use thrum::prelude::*;

mod save_kept;

prefabs! {
    const BAT: Prefab = "bat";
    const ELITE_BAT: Prefab = "elite bat";
    const GEM: Prefab = "gem";
    const SHOT: Prefab<(Shot, Velocity)> = "shot";
    const CELL: Prefab<Shot> = "cell";
    const CHARGED: Prefab<Shot> = "charged";
    const LARGE_CELL: Prefab<Shot> = "large cell";
    const RELIC: Prefab = "relic";
}

const EYE: Part = Part::new("eye");
const BACK: Part = Part::new("back");

#[derive(Component)]
struct Health(u32);
#[derive(Component)]
struct Appearance {
    tint: u32,
    layer: u32,
}
#[derive(Component)]
struct Gem;
#[derive(Component)]
struct Shot(u32);
#[derive(Component)]
struct Velocity(Vec2);
#[derive(Component)]
struct DefaultOnly(u32);
#[derive(Component)]
struct SpawnOnly(u32);
#[derive(Resource, Default)]
struct Actors(Option<[Entity; 4]>);

fn prefabs(game: Game) -> Game {
    game.prefab(
        ELITE_BAT,
        BAT.variant()
            .with(Health(8))
            .tweak(|look: &mut Appearance| look.tint = 9),
    )
    .prefab(
        BAT,
        PrefabDef::new((Health(3), Appearance { tint: 2, layer: 4 }))
            .with(Health(4))
            .with(DefaultOnly(17))
            .child(GEM.at_local(1, 0))
            .part(
                EYE,
                GEM.at_local(0, 2)
                    .tweak(|pose: &mut Transform2d| pose.scale = Num::from(2)),
            )
            .part(BACK, ()),
    )
    .prefab(GEM, (Gem,))
    .prefab(SHOT, ())
    .prefab(CELL, ())
    .prefab(
        LARGE_CELL,
        CHARGED
            .variant()
            .tweak(|pose: &mut Transform2d| pose.scale = Num::from(3)),
    )
    .prefab(
        CHARGED,
        PrefabDef::new((Health(1), Transform2d::at(1, 2).turned(Angle::degrees(90))))
            .child(RELIC.at_point(vec3(2, 0, 4))),
    )
    .prefab(
        RELIC,
        (Transform3d::at(1, 2, 3)
            .turned_y(Angle::degrees(90))
            .scaled(2),),
    )
}

fn populate(mut entities: Entities<'_>, mut actors: ResMut<'_, Actors>) {
    let bat = entities.spawn(BAT.at(2, 3));
    let elite = entities.spawn(
        ELITE_BAT
            .at_point(vec2(4, 5))
            .with(Health(10))
            .with(SpawnOnly(11))
            .tweak(|look: &mut Appearance| look.layer = 7),
    );
    let gem = entities.spawn(GEM.at_point(vec2(8, 9)));
    let shot = entities.spawn(
        SHOT.with((Shot(12), Velocity(vec2(6, 0))))
            .at_point(vec2(4, 5)),
    );
    actors.0 = Some([bat, elite, gem, shot]);
}

fn main() -> Result {
    if std::env::args().nth(1).as_deref() == Some("save-kept") {
        return save_kept::prove();
    }
    let mut game = prefabs(
        Game::new("prefabs")
            .max_entities(16)
            .resource(Actors::default())
            .component::<SpawnOnly>()
            .scene(|scene: &mut Scene| scene.on_enter(populate)),
    )
    .test()?;
    game.step()?;
    let [bat, elite, gem, shot] = game
        .resource::<Actors>()?
        .0
        .expect("the fixture spawned this entity");
    assert_eq!(game.get::<Health>(bat)?, Health(4));
    assert_eq!(game.get::<Health>(elite)?, Health(10));
    assert_eq!(game.get::<DefaultOnly>(elite)?, DefaultOnly(17));
    assert_eq!(
        game.get::<Appearance>(bat)?,
        Appearance { tint: 2, layer: 4 }
    );
    assert_eq!(
        game.get::<Appearance>(elite)?,
        Appearance { tint: 9, layer: 7 }
    );
    assert_eq!(game.get::<SpawnOnly>(elite)?, SpawnOnly(11));
    assert_eq!(game.get::<Shot>(shot)?, Shot(12));
    assert_eq!(game.get::<Velocity>(shot)?, Velocity(vec2(6, 0)));
    assert_eq!(game.get::<Transform2d>(gem)?, Transform2d::at(8, 9));
    assert_eq!(game.get::<Transform2d>(bat)?, Transform2d::at(2, 3));
    let children = game.run(move |tree: Family<'_>| {
        let children: Vec<_> = tree.children(bat).collect();
        assert_eq!(children.len(), 3);
        assert_eq!(tree.part(bat, EYE), children[1]);
        assert_eq!(tree.part(bat, BACK), children[2]);
        assert_eq!(tree.world2d(children[0]), Transform2d::at(3, 3));
        assert_eq!(tree.world2d(children[1]), Transform2d::at(2, 5).scaled(2));
        children
    })?;
    assert_eq!(game.get::<Transform2d>(children[0])?, Transform2d::at(1, 0));
    assert_eq!(
        game.get::<Transform2d>(children[1])?,
        Transform2d::at(0, 2).scaled(2)
    );
    assert!(game.despawn(bat)?);
    assert!(children.into_iter().all(|child| !game.alive(child)));
    let more = game.spawn(ELITE_BAT.at(6, 7))?;
    assert_eq!(game.get::<Health>(more)?, Health(8));
    assert_eq!(
        game.get::<Appearance>(more)?,
        Appearance { tint: 9, layer: 4 }
    );
    assert_eq!(game.get::<Transform2d>(more)?, Transform2d::at(6, 7));
    let replaced = game.spawn(GEM.at(2, 3).with(Transform2d::at(7, 8).scaled(2)))?;
    let tweaked = game.spawn(
        GEM.at_point(vec3(2, 3, 4))
            .tweak(|pose: &mut Transform3d| pose.scale = Num::from(2)),
    )?;
    let placed_last = game.spawn(GEM.at(2, 3).with(Transform2d::at(7, 8)).at(5, 6))?;
    assert_eq!(
        game.get::<Transform2d>(replaced)?,
        Transform2d::at(7, 8).scaled(2)
    );
    assert_eq!(
        game.get::<Transform3d>(tweaked)?,
        Transform3d::at(2, 3, 4).scaled(2)
    );
    assert_eq!(game.get::<Transform2d>(placed_last)?, Transform2d::at(5, 6));
    ordered_spawn_edits()?;
    point_placement_and_required_inputs()?;
    allocations()?;
    flat_transform_writes()?;
    reuse_a_cancelled_birth()?;
    changes_after_a_spawn()?;
    retry_after_tweak_panic()
}

fn ordered_spawn_edits() -> Result {
    let mut game = prefabs(Game::new("ordered spawn edits").scene(|_: &mut Scene| {})).test()?;
    let turn = Angle::degrees(90);
    let moved = game.spawn(
        GEM.at(1, 2)
            .tweak(|pose: &mut Transform2d| pose.position.x = Num::from(9))
            .scaled(3)
            .tweak(|pose: &mut Transform2d| pose.position.y = Num::from(7))
            .turned(turn),
    )?;
    assert_eq!(
        game.get::<Transform2d>(moved)?,
        Transform2d::at(9, 7).scaled(3).turned(turn)
    );
    let replaced = game.spawn(
        GEM.at_point(vec3(1, 2, 3))
            .with(Transform3d::at(7, 8, 9).scaled(2))
            .turned(turn),
    )?;
    assert_eq!(
        game.get::<Transform3d>(replaced)?,
        Transform3d::at(7, 8, 9).scaled(2).turned_y(turn)
    );
    let cell = game.spawn(CELL.at(3, 4).with(Shot(5)).with(Transform2d::at(8, 9)))?;
    assert_eq!(game.get::<Shot>(cell)?, Shot(5));
    assert_eq!(game.get::<Transform2d>(cell)?, Transform2d::at(8, 9));
    let shot = game.spawn(SHOT.at(1, 2).with((Shot(6), Velocity(vec2(5, 0)))))?;
    assert_eq!(game.get::<Shot>(shot)?, Shot(6));
    assert_eq!(game.get::<Velocity>(shot)?, Velocity(vec2(5, 0)));
    Ok(())
}

fn point_placement_and_required_inputs() -> Result {
    let mut game = prefabs(
        Game::new("point placement and required inputs")
            .component::<Health>()
            .scene(|_: &mut Scene| {}),
    )
    .test()?;
    let turn = Angle::degrees(90);
    let placed = game.spawn(LARGE_CELL.at(4, 5).with(Health(7)).with(Shot(42)))?;
    let unmoved = game.spawn(LARGE_CELL.with(Shot(42)).with(Health(7)))?;
    for entity in [placed, unmoved] {
        assert_eq!(game.get::<Shot>(entity)?, Shot(42));
        assert_eq!(game.get::<Health>(entity)?, Health(7));
    }
    assert_eq!(
        game.get::<Transform2d>(placed)?,
        Transform2d::at(4, 5).turned(turn).scaled(3)
    );
    assert_eq!(
        game.get::<Transform2d>(unmoved)?,
        Transform2d::at(1, 2).turned(turn).scaled(3)
    );
    let child = game.run(move |tree: Family<'_>| {
        tree.children(placed)
            .next()
            .expect("the fixture spawned this entity")
    })?;
    assert_eq!(
        game.get::<Transform3d>(child)?,
        Transform3d::at(2, 0, 4).turned_y(turn).scaled(2)
    );

    let placed = game.spawn(RELIC.at_point(vec3(4, 5, 6)))?;
    let unmoved = game.spawn(RELIC.with(()))?;
    assert_eq!(
        game.get::<Transform3d>(placed)?,
        Transform3d::at(4, 5, 6).turned_y(turn).scaled(2)
    );
    assert_eq!(
        game.get::<Transform3d>(unmoved)?,
        Transform3d::at(1, 2, 3).turned_y(turn).scaled(2)
    );

    let ordered = game.spawn(
        SHOT.at(0, 0)
            .with(Health(7))
            .with(Velocity(vec2(4, 5)))
            .with(Shot(3))
            .with(Shot(6)),
    )?;
    assert_eq!(game.get::<Shot>(ordered)?, Shot(6));
    assert_eq!(game.get::<Velocity>(ordered)?, Velocity(vec2(4, 5)));
    assert_eq!(game.get::<Health>(ordered)?, Health(7));
    let bundled = game.spawn(
        SHOT.at(0, 0)
            .with((Velocity(vec2(5, 6)), Health(8), Shot(7))),
    )?;
    assert_eq!(game.get::<Shot>(bundled)?, Shot(7));
    assert_eq!(game.get::<Velocity>(bundled)?, Velocity(vec2(5, 6)));
    assert_eq!(game.get::<Health>(bundled)?, Health(8));

    let overridden = game.spawn(
        GEM.with(Transform2d::at(7, 8).scaled(2))
            .turned(turn)
            .at(5, 6),
    )?;
    assert_eq!(
        game.get::<Transform2d>(overridden)?,
        Transform2d::at(5, 6).turned(turn).scaled(2)
    );
    Ok(())
}

// Count allocation inside spawn calls as a small wave grows to world capacity.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

struct CountAllocations;

thread_local! {
    static ALLOCATIONS: Cell<Option<usize>> = const { Cell::new(None) };
}

#[expect(
    unsafe_code,
    reason = "the test allocator forwards unchanged requests to System"
)]
// SAFETY: Every request is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for CountAllocations {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_allocation();
        // SAFETY: The caller made this allocation request through GlobalAlloc.
        unsafe { System.alloc(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count_allocation();
        // SAFETY: The pointer and layouts are forwarded to their allocator.
        unsafe { System.realloc(pointer, layout, size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: The pointer and layout are forwarded to their allocator.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountAllocations = CountAllocations;

fn count_allocation() {
    let _ = ALLOCATIONS.try_with(|count| {
        if let Some(current) = count.get() {
            count.set(Some(current + 1));
        }
    });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn spawn_repeatedly(
    tick: Tick,
    existing: Query<'_, Entity, WithDisabled>,
    mut entities: Entities<'_>,
) {
    for entity in &existing {
        entities.despawn(entity);
    }
    let wave = if tick.seconds() < seconds(7) { 1 } else { 4 };
    for _ in 0..wave {
        ALLOCATIONS.set(Some(0));
        entities.spawn(
            SHOT.with((Shot(3), Velocity(vec2(1, 0))))
                .at(0, 0)
                .tweak(|shot: &mut Shot| shot.0 += 1)
                .child(GEM.at_point(vec2(3, 4)).disabled()),
        );
        assert_eq!(ALLOCATIONS.replace(None), Some(0));
    }
}

fn flat_transform_writes() -> Result {
    let write = |mut query: Query<'_, &mut Transform2d>, _entities: Entities<'_>| {
        ALLOCATIONS.set(Some(0));
        for pose in &mut query {
            pose.position.x += Num::ONE;
        }
        assert_eq!(ALLOCATIONS.replace(None), Some(0));
    };
    let mut game = prefabs(Game::new("flat transforms").max_entities(256).scene(
        move |scene: &mut Scene| {
            scene.on_enter(|mut entities: Entities<'_>| {
                for _ in 0..256 {
                    entities.spawn((Transform2d::ORIGIN,));
                }
            });
            scene.rules(write);
        },
    ))
    .test()?;
    game.step_ticks(2)?;
    let digest = game.digest();
    game.rewind(1)?;
    game.step()?;
    assert_eq!(game.digest(), digest);
    Ok(())
}

fn allocations() -> Result {
    let mut game = prefabs(
        Game::new("spawn allocation guard")
            .max_entities(8)
            .tick_rate(1)
            .scene(|scene: &mut Scene| scene.rules(spawn_repeatedly)),
    )
    .test()?;
    game.step_ticks(8)?;
    assert_eq!(game.count::<WithDisabled>(), 8);
    let digest = game.digest();
    game.rewind(1)?;
    game.step()?;
    assert_eq!(game.digest(), digest);
    Ok(())
}

fn reuse_a_cancelled_birth() -> Result {
    let mut game = prefabs(
        Game::new("reuse a cancelled birth")
            .max_entities(1)
            .scene(|_: &mut Scene| {}),
    )
    .test()?;
    let (cancelled, landed) = game.run(|mut entities: Entities<'_>| {
        let queued = entities.spawn(
            SHOT.with((Shot(1), Velocity(vec2(1, 0))))
                .at(1, 0)
                .disabled(),
        );
        assert!(entities.despawn(queued));
        ALLOCATIONS.set(Some(0));
        let landed = entities.spawn(SHOT.with((Shot(2), Velocity(vec2(1, 0)))).at(2, 0));
        assert_eq!(ALLOCATIONS.replace(None), Some(0));
        (queued, landed)
    })?;
    assert!(!game.alive(cancelled));
    assert_eq!(game.get::<Shot>(landed)?, Shot(2));
    Ok(())
}

fn retry_after_tweak_panic() -> Result {
    let mut game = prefabs(
        Game::new("tweak rollback")
            .max_entities(4)
            .scene(|_: &mut Scene| {}),
    )
    .test()?;
    let before = game.digest();
    let failure = game
        .run(|mut entities: Entities<'_>| {
            entities.spawn(
                SHOT.with((Shot(3), Velocity(vec2(1, 0))))
                    .tweak(|_: &mut Shot| panic!("intentional tweak failure")),
            );
        })
        .expect_err("the tweak refuses the edit");
    assert_eq!(failure.code(), "T0307");
    assert_eq!(game.digest(), before);
    let shot = game.spawn(
        SHOT.with((Shot(10), Velocity(vec2(2, 0))))
            .tweak(|shot: &mut Shot| shot.0 += 1),
    )?;
    assert_eq!(game.get::<Shot>(shot)?, Shot(11));
    Ok(())
}

fn changes_after_a_spawn() -> Result {
    let mut game = prefabs(
        Game::new("changed prefab births")
            .component::<SpawnOnly>()
            .scene(|_: &mut Scene| {}),
    )
    .test()?;
    let (declared, patched) = game.run(|mut entities: Entities<'_>| {
        let declared = entities.spawn(BAT.at(1, 1));
        entities.insert(declared, SpawnOnly(5));
        entities.remove::<Appearance>(declared);
        entities.insert(declared, Transform2d::at(6, 6));
        let patched = entities.spawn(BAT.at(2, 2).with(Health(8)).with(SpawnOnly(1)));
        entities.insert(patched, Health(9));
        entities.remove::<SpawnOnly>(patched);
        (declared, patched)
    })?;
    assert_eq!(game.get::<SpawnOnly>(declared)?, SpawnOnly(5));
    assert!(game.get::<Appearance>(declared).is_err());
    assert_eq!(game.get::<Health>(declared)?, Health(4));
    assert_eq!(game.get::<Transform2d>(declared)?, Transform2d::at(6, 6));
    assert_eq!(game.get::<Health>(patched)?, Health(9));
    assert!(game.get::<SpawnOnly>(patched).is_err());
    assert_eq!(game.get::<Transform2d>(patched)?, Transform2d::at(2, 2));
    Ok(())
}
