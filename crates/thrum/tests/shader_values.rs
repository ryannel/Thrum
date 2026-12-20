//! Values a game gives its sprite shader (RENDER-2D WP15): this screen's state, set by frame
//! functions through `Screen<ShaderInputs>`, read by the test screen picture by picture, and
//! never part of the world.

use std::sync::Mutex;

use thrum::{TestGame, prelude::*};

// The constants the catalog writes for `assets/dusk.wgsl`, whose Inputs has four fields.
mod art {
    pub(super) const DUSK: thrum::ShaderAsset = thrum::ShaderAsset::new("dusk");
    pub(super) mod dusk {
        pub(crate) const LEVEL: thrum::ShaderInput<f32> =
            thrum::__derive::shader_input("dusk", "level");
        pub(crate) const DRIFT: thrum::ShaderInput<[f32; 2]> =
            thrum::__derive::shader_input("dusk", "drift");
        pub(crate) const GLOW: thrum::ShaderInput<[f32; 3]> =
            thrum::__derive::shader_input("dusk", "glow");
        pub(crate) const TINT: thrum::ShaderInput<[f32; 4]> =
            thrum::__derive::shader_input("dusk", "tint");
    }
}

/// What the next picture's frame function sets. Each test runs its own game in sequence
/// under the lock, so one plan serves them all.
#[derive(Clone, Copy, Default)]
struct Plan {
    level: Option<f32>,
    drift: Option<[f32; 2]>,
    glow: Option<[f32; 3]>,
    tint: Option<[f32; 4]>,
}

static PLAN: Mutex<Plan> = Mutex::new(Plan {
    level: None,
    drift: None,
    glow: None,
    tint: None,
});
static SERIAL: Mutex<()> = Mutex::new(());

fn plan(next: Plan) {
    *PLAN.lock().expect("plan") = next;
}

fn dress(mut inputs: Screen<'_, ShaderInputs>) {
    let plan = std::mem::take(&mut *PLAN.lock().expect("plan"));
    if let Some(level) = plan.level {
        inputs.set(art::dusk::LEVEL, level);
    }
    if let Some(drift) = plan.drift {
        inputs.set(art::dusk::DRIFT, drift);
    }
    if let Some(glow) = plan.glow {
        inputs.set(art::dusk::GLOW, glow);
    }
    if let Some(tint) = plan.tint {
        inputs.set(art::dusk::TINT, tint);
    }
}

#[derive(Component)]
struct Walker;

fn bodies(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::at(0, 0), Walker));
}

fn walk(mut walkers: Query<'_, &mut Transform2d, With<Walker>>) {
    for at in &mut walkers {
        at.position.x += num(0.125);
    }
}

fn shaded(scene: &mut Scene) {
    scene.shader(art::DUSK);
    scene.on_enter(bodies);
    scene.rules(walk);
    scene.each_frame(dress);
}

/// The same game with no shader: its frame function still runs, and its values reach nothing.
fn bare(scene: &mut Scene) {
    scene.on_enter(bodies);
    scene.rules(walk);
    scene.each_frame(dress);
}

fn game(scene: fn(&mut Scene)) -> Result<TestGame> {
    Game::new("Dusk").component::<Walker>().scene(scene).test()
}

#[test]
fn each_value_is_in_the_picture_that_set_it_and_every_later_one_until_set_again() -> Result {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut game = game(shaded)?;
    plan(Plan::default());
    game.screen().picture(true)?;
    // A field never set is zero, of every width.
    assert_eq!(game.screen().shader_input(art::dusk::LEVEL), 0.0);
    assert_eq!(game.screen().shader_input(art::dusk::DRIFT), [0.0; 2]);
    assert_eq!(game.screen().shader_input(art::dusk::GLOW), [0.0; 3]);
    assert_eq!(game.screen().shader_input(art::dusk::TINT), [0.0; 4]);
    plan(Plan {
        level: Some(0.5),
        drift: Some([1.0, -2.0]),
        glow: Some([0.25, 0.5, 0.75]),
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().shader_input(art::dusk::LEVEL), 0.5);
    assert_eq!(game.screen().shader_input(art::dusk::DRIFT), [1.0, -2.0]);
    assert_eq!(
        game.screen().shader_input(art::dusk::GLOW),
        [0.25, 0.5, 0.75]
    );
    assert_eq!(game.screen().shader_input(art::dusk::TINT), [0.0; 4]);
    // No frame function sets them now: they stay, through ticks and pictures.
    for _ in 0..3 {
        game.step()?;
        game.screen().picture(true)?;
        assert_eq!(game.screen().shader_input(art::dusk::LEVEL), 0.5);
        assert_eq!(
            game.screen().shader_input(art::dusk::GLOW),
            [0.25, 0.5, 0.75]
        );
    }
    plan(Plan {
        level: Some(1.0),
        tint: Some([0.1, 0.2, 0.3, 0.4]),
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().shader_input(art::dusk::LEVEL), 1.0);
    assert_eq!(game.screen().shader_input(art::dusk::DRIFT), [1.0, -2.0]);
    assert_eq!(
        game.screen().shader_input(art::dusk::TINT),
        [0.1, 0.2, 0.3, 0.4]
    );
    Ok(())
}

#[test]
fn every_value_is_zero_again_when_the_scene_is_entered_again() -> Result {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut game = game(shaded)?;
    plan(Plan {
        level: Some(0.75),
        tint: Some([1.0; 4]),
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().shader_input(art::dusk::LEVEL), 0.75);
    game.go_to(())?;
    plan(Plan::default());
    game.screen().picture(true)?;
    assert_eq!(game.screen().shader_input(art::dusk::LEVEL), 0.0);
    assert_eq!(game.screen().shader_input(art::dusk::TINT), [0.0; 4]);
    Ok(())
}

#[test]
fn the_shaders_clocks_are_the_frames_two_clocks_and_the_scene_clock_stands_in_a_pause() -> Result {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut game = game(shaded)?;
    plan(Plan::default());
    for _ in 0..6 {
        game.step()?;
    }
    game.screen().advance(seconds(0.25))?;
    game.screen().picture(true)?;
    let [time, scene_time] = game.screen().shader_clocks();
    assert!(time > 0.0 && scene_time > 0.0, "{time} {scene_time}");
    game.pause();
    game.step()?;
    game.screen().advance(seconds(0.5))?;
    game.screen().picture(true)?;
    let [paused_time, paused_scene] = game.screen().shader_clocks();
    game.screen().advance(seconds(0.5))?;
    game.screen().picture(true)?;
    let [later_time, later_scene] = game.screen().shader_clocks();
    // The screen's clock runs through a pause; the scene's stands.
    assert!(
        later_time >= paused_time + 0.49,
        "{paused_time} {later_time}"
    );
    assert_eq!(later_scene, paused_scene);
    Ok(())
}

#[test]
fn the_world_after_120_ticks_is_the_same_as_the_same_game_with_no_shader() -> Result {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut shaded = game(shaded)?;
    let mut plain = game(bare)?;
    for tick in 0..120_u16 {
        plan(Plan {
            level: Some(f32::from(tick) / 120.0),
            drift: Some([f32::from(tick), 1.0]),
            ..Plan::default()
        });
        shaded.step()?;
        shaded.screen().advance(seconds(1.0 / 60.0))?;
        shaded.screen().picture(true)?;
        plain.step()?;
        plain.screen().advance(seconds(1.0 / 60.0))?;
        plain.screen().picture(true)?;
    }
    assert!(shaded.screen().shader_input(art::dusk::LEVEL) > 0.9);
    assert_eq!(shaded.digest(), plain.digest());
    Ok(())
}
