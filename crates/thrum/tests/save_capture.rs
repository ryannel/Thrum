use thrum::{RulesModule, TestGame, prelude::*};

const OTHER: Slot = Slot::new("other");

#[derive(Resource, Default)]
struct Hero {
    height: i32,
    spawn_height: Num,
    allowed: bool,
    draw: u64,
    request: bool,
}

mod rules {
    use super::*;

    #[derive(Save)]
    pub(super) struct Run(pub(super) Num, pub(super) u64);

    #[derive(Save)]
    pub(super) struct Other(pub(super) i32);

    pub(super) fn take(hero: Single<'_, &Transform2d, With<Player>>, mut random: Random) -> Run {
        Run(hero.position.y, u64::from(random.below(u32::MAX)))
    }

    pub(super) fn other(hero: Res<'_, Hero>) -> Other {
        Other(hero.height * 2)
    }

    pub(super) fn allowed(hero: Res<'_, Hero>) -> bool {
        hero.allowed
    }

    pub(super) fn chance(mut random: Random) -> bool {
        u64::from(random.below(u32::MAX)) & 1 == 1
    }

    pub(super) fn draw(mut hero: ResMut<'_, Hero>, mut random: Random, mut saving: Saving<'_>) {
        hero.draw = u64::from(random.below(u32::MAX));
        if hero.request {
            saving.request::<Run>(Slot::AUTO);
            saving.request::<Other>(OTHER);
        }
    }

    #[derive(Scene, Default)]
    pub(super) struct Playing;

    pub(super) fn resume(restored: Restored<'_, Run>, mut hero: ResMut<'_, Hero>) {
        hero.spawn_height = restored.get().map_or(Num::ZERO, |run| run.0);
    }

    pub(super) fn player(hero: Res<'_, Hero>) -> impl Spawn {
        (Transform2d::at(0, hero.spawn_height),)
    }
}

fn menu(mut ui: Ui<'_>, saves: Saves<'_>) {
    ui.modal("Pause", |ui| {
        ui.text(if saves.can_save::<rules::Run>() {
            "Can save"
        } else {
            "Cannot save"
        });
        let both = (
            saves.can_save::<rules::Other>(),
            saves.can_save::<rules::Other>(),
        );
        assert_eq!(both.0, both.1);
        if ui.button("Save").clicked() {
            saves.save::<rules::Run>(Slot::AUTO);
        }
    });
}

fn game() -> Result<TestGame> {
    Game::new("Pause capture")
        .add(RulesModule::declared(
            module_path!(),
            "crate::save_capture::rules",
            Some("capture-tests"),
            None,
            (None, None, "it", None),
        ))
        .resource(Hero::default())
        .save_if(rules::take, rules::allowed)
        .save_if(rules::other, rules::chance)
        .scene(|scene: &mut Scene<rules::Playing>| {
            scene.accepts::<rules::Playing>();
            scene.rules(rules::draw);
            scene.on_enter(rules::resume);
            scene.players().spawn(rules::player);
            scene.each_frame(menu);
        })
        .test()
}

fn hero(game: &mut TestGame, height: i32, allowed: bool, request: bool) -> Result {
    let player = game.character(Player::FIRST)?;
    game.set(player, Transform2d::at(0, height))?;
    game.run(move |mut hero: ResMut<'_, Hero>| {
        hero.height = height;
        hero.allowed = allowed;
        hero.request = request;
    })
}

#[test]
fn menu_save_and_its_condition_cannot_change_the_committed_world() -> Result {
    let (mut game, mut control) = (game()?, game()?);
    for game in [&mut game, &mut control] {
        hero(game, 19, true, false)?;
        game.pause();
        game.step()?;
    }
    let before = game.digest();
    let tick = game.committed_tick();
    let captured = game.save::<rules::Run>()?;
    assert!(game.screen().has_text("Can save"));
    game.screen().click("Save")?;
    assert!(game.screen().has_text("Can save"));
    assert_eq!(game.save_status(Slot::AUTO), SaveStatus::Written { at: 1 });
    assert_eq!(
        game.slot::<rules::Run>(Slot::AUTO),
        Loaded::Ready(captured.clone())
    );
    assert_eq!(game.digest(), before);
    assert_eq!(game.committed_tick(), tick);
    for game in [&mut game, &mut control] {
        game.unpause();
        game.step()?;
    }
    for _ in 0..3 {
        assert_eq!(game.digest(), control.digest());
        assert_eq!(
            game.resource::<Hero>()?.draw,
            control.resource::<Hero>()?.draw
        );
        game.step()?;
        control.step()?;
    }

    hero(&mut game, 99, false, false)?;
    game.pause();
    game.step()?;
    assert!(game.screen().has_text("Cannot save"));
    game.screen().click("Save")?;
    assert_eq!(
        game.slot::<rules::Run>(Slot::AUTO),
        Loaded::Ready(captured.clone())
    );
    hero(&mut game, 100, false, true)?;
    game.unpause();
    game.step()?;
    assert_eq!(
        game.slot::<rules::Run>(Slot::AUTO),
        Loaded::Ready(captured.clone())
    );
    game.restore(rules::Playing, captured)?;
    assert_eq!(
        game.get::<Transform2d>(game.character(Player::FIRST)?)?
            .position,
        vec2(0, 19)
    );
    Ok(())
}

#[test]
fn the_rule_capture_reads_the_committed_tick_and_only_its_type() -> Result {
    let mut game = game()?;
    hero(&mut game, 27, true, true)?;
    // The second capture uses a stable random condition. Leave it requested
    // until its condition admits one tick, without changing the saved value.
    for _ in 0..20 {
        game.step()?;
        if matches!(game.slot::<rules::Other>(OTHER), Loaded::Ready(_)) {
            break;
        }
    }
    assert_eq!(
        game.slot::<rules::Other>(OTHER),
        Loaded::Ready(rules::Other(54))
    );
    let Loaded::Ready(run) = game.slot::<rules::Run>(Slot::AUTO) else {
        panic!("no run")
    };
    assert_eq!(run.0, num(27.0));
    assert_eq!(game.save::<rules::Run>()?, run);
    Ok(())
}

#[test]
fn startup_refuses_a_capture_outside_the_rules_module() {
    fn outside() -> rules::Other {
        rules::Other(0)
    }
    let failed = Game::new("Wrong capture")
        .add(RulesModule::declared(
            module_path!(),
            "crate::save_capture::rules",
            Some("capture-tests"),
            None,
            (None, None, "it", None),
        ))
        .save(outside)
        .scene(|_: &mut Scene| {})
        .test();
    let Err(error) = failed else {
        panic!("outside capture accepted")
    };
    assert!(
        error
            .to_string()
            .contains("outside the declared rules module")
    );
}
