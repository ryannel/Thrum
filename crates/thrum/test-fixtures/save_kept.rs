use super::*;
use thrum::{TestGame, TestSetup};

#[derive(Scene, Default)]
struct Room;

#[derive(Component)]
struct Age(Timer);

#[derive(Component)]
struct Carried;

#[derive(Save)]
struct Record {
    relics: Kept<(Transform2d, Age)>,
    bats: Kept<(Transform2d, Health, Age)>,
    shots: Kept<(Shot, Transform2d)>,
}

fn capture(keep: Keep<'_>) -> Record {
    Record {
        relics: keep.all(GEM),
        bats: keep.all((BAT, ELITE_BAT)),
        shots: keep.all(CELL),
    }
}

fn save(mut saving: Saving<'_>) {
    saving.request::<Record>(Slot::AUTO);
}

fn start(joined: Joined) -> impl Spawn {
    assert_eq!(joined.player, Player::FIRST);
    // This is a prefab the save also keeps for other roots.
    GEM.at(30, 2).with(Age(Timer::IDLE))
}

fn entry(mut entities: Entities<'_>, restored: Restored<'_, Record>) {
    if let Some(record) = restored.get() {
        entities.respawn(record);
    }
}

fn game() -> TestSetup {
    prefabs(
        Game::new("Kept run")
            .max_entities(1050)
            .tick_rate(1)
            .save(capture)
            .scene(|scene: &mut Scene<Room>| {
                scene.accepts::<Room>();
                scene.players().spawn(start);
                scene.on_enter(entry);
                scene.rules(save);
            }),
    )
    .test_setup()
}

fn run() -> Result {
    let mut game = game().start()?;
    let hero = game.character(Player::FIRST)?;
    let (parent, child, relic, elite) =
        game.run(move |mut entities: Entities<'_>, tick: Tick| {
            let age = Age(Timer::after(tick, seconds(5)));
            let relic = entities.spawn(GEM.at(4, 0).under(hero).with(age));
            entities.insert(relic, Carried);
            let parent = entities.spawn(BAT.at(7, 8).with(age).child(GEM.at_local(2, 1).with(age)));
            let elite = entities.spawn(ELITE_BAT.at(12, 4).with(age).with(Health(18)).disabled());
            entities.spawn(CELL.with(Shot(11)).at(1, 0));
            entities.spawn(CELL.with(Shot(29)).at(2, 0));
            (parent, hero, relic, elite)
        })?;
    game.step()?;
    let before = game.run(move |family: Family<'_>| {
        assert!(family.alive(parent) && family.alive(child) && family.alive(elite));
        assert_eq!(family.parent(relic), Some(child));
        family.world2d(relic)
    })?;
    assert_eq!(before.position, vec2(34, 2));
    let a = game.save::<Record>()?;
    let b = game.save::<Record>()?;
    assert_eq!(a, b);
    game.restore(Room, a)?;
    let hero = game.character(Player::FIRST)?;
    let (bats, gems, disabled, shots) = inspect(&mut game, hero, before)?;
    assert_eq!((bats, gems, disabled, shots), (1, 2, 1, vec![11, 29]));

    game.run(|mut e: Entities<'_>| {
        e.spawn(BAT.at(6, 6));
    })?;
    let previous = game.save_bytes(Slot::AUTO)?;
    game.step()?;
    assert_eq!(game.save_bytes(Slot::AUTO)?, previous);
    assert!(
        matches!(game.save_status(Slot::AUTO), SaveStatus::Failed(why) if why.contains("bat") && why.contains("entity") && why.contains("Age"))
    );
    Ok(())
}

#[expect(clippy::type_complexity, reason = "a minimal saved fixture readback")]
fn inspect(
    game: &mut TestGame,
    hero: Entity,
    before: Transform2d,
) -> Result<(usize, usize, usize, Vec<u32>)> {
    game.run(
        move |family: Family<'_>,
              tick: Tick,
              active: Query<'_, (Entity, &Transform2d, &Health, &Age)>,
              disabled: Query<'_, (&Health, &Age), Disabled>,
              gems: Query<'_, (Entity, &Transform2d, &Age), With<Gem>>,
              shots: Query<'_, &Shot>| {
            let (parent, _, health, age) = active.iter().next().expect("active bat");
            assert_eq!(health.0, 4);
            // The restore and the new game clock do not consume the saved wait.
            assert_eq!(age.0.left(tick), seconds(4));
            assert_eq!(family.children(parent).count(), 4);
            let gems = gems
                .iter()
                .filter(|(entity, _, _)| *entity != hero)
                .map(|(entity, pose, _)| {
                    if family.parent(entity).is_some() {
                        assert_eq!(family.parent(entity), Some(parent));
                        assert_eq!(*pose, Transform2d::at(2, 1));
                    } else {
                        assert_eq!(*pose, before);
                    }
                })
                .count();
            let hidden = disabled
                .iter()
                .map(|(health, _)| assert_eq!(health.0, 18))
                .count();
            (
                active.iter().count(),
                gems,
                hidden,
                shots.iter().map(|shot| shot.0).collect(),
            )
        },
    )
}

pub(super) fn prove() -> Result {
    run()?;
    let mut scale = game().start()?;
    scale.run(|mut entities: Entities<'_>| {
        for n in 0..1000 {
            entities.spawn(CELL.with(Shot(n)).at(1, 0));
        }
    })?;
    scale.step()?;
    let bytes = scale
        .save_bytes(Slot::AUTO)?
        .expect("1000 entities fit the slot");
    assert!(bytes.len() < Record::MAX_BYTES);
    println!(
        "1000 kept entities: {} bytes including header, payload limit {}",
        bytes.len(),
        Record::MAX_BYTES
    );
    Ok(())
}
