#![expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]

use super::{BAT, CELL, ELITE_BAT, GEM, Gem, Health, Shot, prefabs};
use thrum::{TestGame, TestSetup, prelude::*};

#[derive(Scene, Default)]
struct Room;

#[derive(Component)]
struct Age(Timer);

#[derive(Save)]
struct Record {
    relics: Kept<(Transform2d, Age)>,
    bats: Kept<(Transform2d, Health, Age)>,
    shots: Kept<(Shot, Transform2d)>,
}

#[derive(Save)]
struct OldRelics {
    relics: Kept<Transform2d>,
}

#[derive(Save)]
#[save(version = 2, from = OldRelics)]
struct Relics {
    relics: Kept<Transform2d>,
}

impl From<OldRelics> for Relics {
    fn from(old: OldRelics) -> Self {
        Self {
            relics: old.relics.renamed("old gem", GEM),
        }
    }
}

fn simple_relics(keep: Keep<'_>) -> OldRelics {
    OldRelics {
        relics: keep.all(GEM),
    }
}

fn capture_relics(keep: Keep<'_>) -> Relics {
    Relics {
        relics: keep.all(GEM),
    }
}

fn resume_relics(mut entities: Entities<'_>, restored: Restored<'_, Relics>) {
    if let Some(value) = restored.get() {
        entities.respawn(value);
    }
}

fn incompatible_prefab_names() -> Result {
    use thrum::__derive::Declaration;

    // Historical declarations are not linked to the current game. This also
    // models an older cell that did not require a spawn component.
    static OLD_GEM: Declaration = Declaration::new(
        "old gem",
        module_path!(),
        "OLD_GEM",
        Prefab::<()>::__requirement(),
    );
    static OLD_CELL: Declaration = Declaration::new(
        "cell",
        module_path!(),
        "OLD_CELL",
        Prefab::<()>::__requirement(),
    );

    let setup = || {
        prefabs(
            Game::new("Relics")
                .save(simple_relics)
                .save(capture_relics)
                .scene(|scene: &mut Scene<Room>| {
                    scene.accepts::<Room>();
                    scene.on_enter(resume_relics);
                }),
        )
        .test_setup()
    };
    let mut source = setup().start()?;
    source.spawn(GEM.at(4, 7))?;
    let captured = source.save::<OldRelics>()?;
    let mut renamed = setup()
        .with_save(
            Slot::AUTO,
            OldRelics {
                relics: captured
                    .relics
                    .clone()
                    .renamed("gem", Prefab::<()>::__declared(&OLD_GEM)),
            },
        )
        .start()?;
    assert!(
        matches!(renamed.slot::<OldRelics>(Slot::AUTO), Loaded::Failed(why) if why.contains("relics") && why.contains("old gem") && why.contains("no prefab"))
    );
    let Loaded::Ready(converted) = renamed.slot::<Relics>(Slot::AUTO) else {
        panic!("the conversion must rename the old gem");
    };
    renamed.restore(Room, converted)?;
    assert!(
        !matches!(renamed.save_status(Slot::AUTO), SaveStatus::Failed(_)),
        "{:?}",
        renamed.save_status(Slot::AUTO)
    );
    let positions = renamed
        .run(|gems: Query<'_, &Transform2d, With<Gem>>| gems.iter().copied().collect::<Vec<_>>())?;
    assert_eq!(positions, [Transform2d::at(4, 7)]);

    let missing = setup()
        .with_save(
            Slot::AUTO,
            OldRelics {
                relics: captured
                    .relics
                    .renamed("gem", Prefab::<()>::__declared(&OLD_CELL)),
            },
        )
        .start()?;
    assert!(
        matches!(missing.slot::<OldRelics>(Slot::AUTO), Loaded::Failed(why) if why.contains("relics") && why.contains("cell") && why.contains("missing required component") && why.contains("Shot"))
    );
    Ok(())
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

#[expect(
    clippy::print_stdout,
    reason = "the fixture reports the encoded size to its test"
)]
pub(super) fn prove() -> Result {
    run()?;
    incompatible_prefab_names()?;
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
