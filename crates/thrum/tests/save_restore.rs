use thrum::{TestGame, TestSetup, prelude::*};

#[derive(Scene, Default)]
struct Room;

#[derive(Scene)]
struct BadRoom;

#[derive(Phase)]
enum Stage {
    Play,
}

#[derive(Resource, Default)]
struct Readback {
    enters: u32,
    expired: u32,
    ordinary: u32,
    changed_duration: bool,
    short: Timer,
    long: Timer,
    cooldown: Cooldown,
}

#[derive(Save)]
struct OldRun {
    clock: PhaseClock,
    short: Timer,
    long: Timer,
    cooldown: Cooldown,
}

#[derive(Save)]
#[save(version = 2, from = OldRun, max_kib = 1)]
struct Run {
    clock: PhaseClock,
    short: Timer,
    long: Timer,
    cooldown: Cooldown,
    converted: bool,
}

impl From<OldRun> for Run {
    fn from(old: OldRun) -> Self {
        Self {
            clock: old.clock,
            short: old.short,
            long: old.long,
            cooldown: old.cooldown,
            converted: true,
        }
    }
}

#[derive(Save)]
#[save(version = 3)]
struct Newer(u32);

#[derive(Save)]
struct Big([u32; 310]);

fn old(phase: Phase<'_, Stage>, read: Res<'_, Readback>) -> OldRun {
    OldRun {
        clock: phase.clock(),
        short: read.short,
        long: read.long,
        cooldown: read.cooldown,
    }
}

fn capture(phase: Phase<'_, Stage>, read: Res<'_, Readback>) -> Run {
    let mut value = Run::from(old(phase, read));
    value.converted = false;
    value
}

fn resume(
    restored: Restored<'_, Run>,
    mut phase: PhaseMut<'_, Stage>,
    mut read: ResMut<'_, Readback>,
) {
    if let Some(run) = restored.get() {
        assert!(phase.resume(Stage::Play, run.clock));
        read.short = run.short;
        read.long = run.long;
        read.cooldown = run.cooldown;
        if run.converted {
            read.ordinary += 100
        }
    }
}

fn reject(restored: Restored<'_, Run>, mut read: ResMut<'_, Readback>) -> Result {
    read.ordinary = 999;
    if restored.get().is_some() {
        return Err(Error::invalid("entry", "refused checkpoint"));
    }
    Ok(())
}

fn menu(mut ui: Ui<'_>, mut request: Request<'_>, frame: Frame, read: Res<'_, Readback>) {
    ui.top_left(|ui| {
        ui.text(format!("Gate {:.2}", frame.fraction(&read.cooldown)));
        if ui.button("Resume").clicked() {
            request.scene(Room).restoring::<Run>(Slot::AUTO);
        }
        if ui.button("Bad scene").clicked() {
            request.scene(BadRoom).restoring::<Run>(Slot::AUTO);
        }
    });
}

fn setup(zero: bool) -> TestSetup {
    Game::new("Resume")
        .tick_rate(1)
        .resource(Readback::default())
        .save(capture)
        .save(old)
        .scene(move |scene: &mut Scene<Room>| {
            scene.accepts::<Room>();
            scene.accepts::<BadRoom>();
            scene.on_enter(resume);
            if zero {
                scene.on_enter(|save: Restored<'_, Run>, mut phase: PhaseMut<'_, Stage>| {
                    if save.get().is_none() {
                        assert!(phase.resume(
                            Stage::Play,
                            PhaseClock::at(seconds(0)).ending_in(seconds(0))
                        ));
                    }
                });
            }
            scene.phases(Stage::Play);
            scene
                .phase(Stage::Play)
                .on_enter(|mut r: ResMut<'_, Readback>| r.enters += 1)
                .lasts(|r: Res<'_, Readback>| seconds(if r.changed_duration { 20 } else { 10 }))
                .then_run(|mut r: ResMut<'_, Readback>| r.expired += 1);
            scene.rules(|mut r: ResMut<'_, Readback>| r.ordinary += 1);
            scene.each_frame(menu);
        })
        .scene(|scene: &mut Scene<BadRoom>| scene.on_enter(reject))
        .test_setup()
}

fn clocks(game: &mut TestGame) -> Result<(PhaseClock, Seconds, Num, Seconds, Num, Seconds, Num)> {
    game.run(
        |phase: Phase<'_, Stage>, read: Res<'_, Readback>, tick: Tick| {
            (
                phase.clock(),
                read.short.left(tick),
                read.short.fraction(tick),
                read.long.left(tick),
                read.long.fraction(tick),
                read.cooldown.left(tick),
                read.cooldown.fraction(tick),
            )
        },
    )
}

#[test]
fn old_save_keeps_the_phase_deadline_timer_fractions_and_picture() -> Result {
    let mut original = setup(false).start()?;
    original.run(|mut read: ResMut<'_, Readback>, tick: Tick| {
        read.long = Timer::after(tick, seconds(8));
        read.cooldown = Cooldown::ready_after(tick, seconds(10));
    })?;
    original.step_ticks(2)?;
    original.run(|mut read: ResMut<'_, Readback>, tick: Tick| {
        read.short = Timer::after(tick, seconds(4));
    })?;
    original.step_ticks(2)?;
    original.run(|mut read: ResMut<'_, Readback>| read.changed_duration = true)?;
    let saved = original.save::<OldRun>()?;
    let mut loaded = setup(false).with_save(Slot::AUTO, saved).start()?;
    loaded.run(|mut read: ResMut<'_, Readback>| read.changed_duration = true)?;
    loaded.screen().click("Resume")?;
    loaded.step()?;
    assert_eq!(loaded.resource::<Readback>()?.enters, 1);
    assert_eq!(loaded.resource::<Readback>()?.ordinary, 101);
    assert_eq!(clocks(&mut loaded)?.0.left(), Some(seconds(6)));
    loaded.step_ticks(5)?;
    assert_eq!(loaded.resource::<Readback>()?.expired, 0);
    loaded.step()?;
    assert_eq!(loaded.resource::<Readback>()?.expired, 1);

    // Check relative elapsed time where the new run's current tick is below
    // both elapsed offsets. The committed frame's ring uses the same clocks.
    let mut src = setup(false).start()?;
    src.run(|mut r: ResMut<'_, Readback>, tick: Tick| {
        r.long = Timer::after(tick, seconds(8));
        r.cooldown = Cooldown::ready_after(tick, seconds(8));
    })?;
    src.step_ticks(4)?;
    src.run(|mut r: ResMut<'_, Readback>, tick: Tick| r.short = Timer::after(tick, seconds(4)))?;
    src.step_ticks(2)?;
    let before = clocks(&mut src)?;
    assert_eq!(
        (before.1, before.2, before.3, before.4),
        (
            seconds(2),
            Num::ONE / Num::from(2),
            seconds(2),
            Num::from(3) / Num::from(4)
        )
    );
    assert!(src.screen().has_text("Gate 0.62"));
    let mut dst = src;
    let value = dst.save::<Run>()?;
    dst.restore(Room, value)?;
    assert_eq!(clocks(&mut dst)?, before);
    assert!(dst.screen().has_text("Gate 0.62"));
    dst.step()?;
    Ok(())
}

#[test]
fn spent_and_due_clocks_are_distinct_after_restore() -> Result {
    let mut source = setup(true).start()?;
    let zero = source.save::<Run>()?;
    assert_eq!(zero.clock.left(), Some(seconds(0)));
    source.step()?;
    assert_eq!(source.resource::<Readback>()?.expired, 1);
    let spent = source.save::<Run>()?;
    assert_eq!(spent.clock.left(), None);

    let mut common = setup(false).start()?;
    common.restore(Room, spent)?;
    common.step_ticks(10)?;
    assert_eq!(common.resource::<Readback>()?.expired, 0);
    common.restore(Room, zero)?;
    assert_eq!(common.resource::<Readback>()?.expired, 0);
    common.step()?;
    assert_eq!(common.resource::<Readback>()?.expired, 1);
    common.step_ticks(10)?;
    assert_eq!(common.resource::<Readback>()?.expired, 1);
    Ok(())
}

#[test]
fn rejected_restores_do_not_escape_the_step_or_change_the_scene() -> Result {
    let mut source = setup(false).start()?;
    source.step_ticks(4)?;
    let save = source.save::<Run>()?;
    for (setup, button, reason) in [
        (
            setup(false).with_save(Slot::AUTO, save),
            "Bad scene",
            "refused checkpoint",
        ),
        (
            setup(false).with_save_bytes(Slot::AUTO, b"damage".to_vec()),
            "Resume",
            "truncated",
        ),
        (
            setup(false).with_save(Slot::AUTO, Newer(2)),
            "Resume",
            "newer save version",
        ),
        (
            setup(false).with_save(Slot::AUTO, Big([0; 310])),
            "Resume",
            "size limit",
        ),
    ] {
        let mut game = setup.start()?;
        game.screen().click(button)?;
        game.step()?;
        assert!(game.in_scene::<Room>());
        assert_eq!(game.resource::<Readback>()?.ordinary, 1);
        assert!(
            matches!(game.save_status(Slot::AUTO), SaveStatus::Failed(why) if why.contains(reason))
        );
        game.step()?;
        assert_eq!(game.resource::<Readback>()?.ordinary, 2);
    }
    Ok(())
}
