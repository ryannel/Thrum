//! What a 2D scene and a 3D scene can use.
//!
//! A window is prepared for sprites or for models, so a game is one of them in every scene. A
//! setting or a parameter that belongs to the other kind would do nothing.

use std::any::TypeId;

use crate::{
    Camera2d, Camera3d, Error, Result,
    frame::{FrameCallback, NeedKind},
};

use super::{super::Definition, named, short};

/// A scene names something that its pictures or its rules never use.
const UNUSED: &str = "T0221";

/// Hold every scene's settings and parameters against the kind of game it is in.
pub(crate) fn scenes<Names>(scenes: &[(Names, Definition)], looks: bool) -> Result {
    dimensions(scenes)?;
    let deep = scenes.iter().any(|(_, scene)| scene.is_3d());
    let shows = deep || scenes.iter().any(|(_, scene)| scene.camera.is_some());
    if looks && !deep {
        return Err(Error::refused(
            UNUSED,
            "Game::look",
            "a Look says how a 3D scene is drawn, and no scene of the game is 3D",
            "Take .look(..) out, or give the scene a Camera3d with scene.camera(..).",
        ));
    }
    for (_, scene) in scenes {
        settings(scene, deep)?;
        steps(scene)?;
        for frame in &scene.frames {
            screen(scene, frame, deep)?;
            if shows {
                draws(scene, frame, deep)?;
            }
        }
    }
    Ok(())
}

/// Refuse a game with a 2D scene and a 3D one, as a window is prepared for sprites or for models.
fn dimensions<Names>(scenes: &[(Names, Definition)]) -> Result {
    let mut all = scenes.iter().map(|(_, scene)| scene);
    let flat = all.clone().find(|scene| scene.camera.is_some());
    let deep = all.find(|scene| scene.is_3d());
    let (Some(flat), Some(deep)) = (flat, deep) else {
        return Ok(());
    };
    let what = if deep.camera3d.is_some() {
        "Camera3d"
    } else {
        "sky, a ground, acoustics or a lens, which only a 3D scene has"
    };
    let problem = if std::ptr::eq(flat, deep) {
        format!("the scene has a Camera2d and a {what}")
    } else {
        format!(
            "the scene has a Camera2d and scene {} has a {what}; one game is 2D or 3D throughout",
            named(deep.label)
        )
    };
    Err(Error::refused(
        "T0215",
        named(flat.label),
        problem,
        "Give every scene that shows a world a Camera3d, or every one a Camera2d. A scene with only an interface, such as a menu, needs no camera.",
    ))
}

/// Refuse a setting of 2D pictures in a 3D game.
fn settings(scene: &Definition, deep: bool) -> Result {
    if !deep {
        return Ok(());
    }
    let flat = [
        (
            scene.background.is_some(),
            "scene.background(..)",
            "Choose what is behind the world with scene.sky(..), such as Sky::clear() or Sky::dusk().",
        ),
        (
            scene.lighting.is_some(),
            "scene.lighting(..)",
            "Light the scene with scene.sky(..) and give lamps a Light3d.",
        ),
        (
            scene.shader.is_some(),
            "scene.shader(..)",
            "Take it out. A 3D scene is coloured by its materials, its sky and the game's Look.",
        ),
    ];
    for (named_here, call, remedy) in flat {
        if named_here {
            return Err(Error::refused(
                UNUSED,
                named(scene.label),
                format!("{call} sets a 2D picture, and the game's scenes are 3D"),
                remedy,
            ));
        }
    }
    if scene.camera3d.is_some_and(Camera3d::starts_no_look) {
        return Err(Error::refused(
            UNUSED,
            named(scene.label),
            "the camera's .first_look(..) says where a look starts, and the camera has no look",
            "Name the action that turns the view with .look(..), such as .look(Walk::LOOK), or take .first_look(..) out.",
        ));
    }
    Ok(())
}

/// Refuse physics settings that neither a step nor a rule or frame function of the scene reads.
fn steps(scene: &Definition) -> Result {
    let kinds = [
        (TypeId::of::<crate::Physics2d>(), "physics2d", "physics"),
        (TypeId::of::<crate::Physics3d>(), "physics3d", "physics3d"),
    ];
    for (kind, call, module) in kinds {
        let set = scene.resources.iter().any(|value| value.id() == kind);
        if set && !crate::physics::steps(scene, kind) && !super::unread::reads(scene, kind) {
            return Err(Error::refused(
                UNUSED,
                named(scene.label),
                format!("scene.{call}(..) sets how bodies move, and the scene never moves them"),
                format!("Add {module}::step to scene.rules(..), after the rules that push."),
            ));
        }
    }
    Ok(())
}

/// Refuse a camera or a control line for a character that no player ever has.
///
/// The caller says it after the program compiles, whose refusals of the same line come first.
pub(crate) fn characters(scene: &Definition) -> Result {
    let given =
        scene.player_spawn.is_some() || super::signatures(scene).any(crate::player::mutates_roster);
    if given {
        return Ok(());
    }
    // A frame function that takes the camera may give it another thing to follow.
    let steered = |kind| scene.frames.iter().any(|frame| frame.takes_screen(kind));
    let follows = scene.camera.is_some_and(Camera2d::follows_my_character)
        && !steered(TypeId::of::<Camera2d>())
        || scene.camera3d.is_some_and(Camera3d::follows_my_character)
            && !steered(TypeId::of::<Camera3d>());
    let controls = scene.main.iter().find(|(_, rule)| rule.control);
    let problem = match (follows, controls) {
        (true, _) => {
            "the camera follows my character, and the scene gives no player one".to_owned()
        }
        (_, Some((_, rule))) => format!(
            "{} controls a player's character, and the scene gives no player one",
            rule.invoke.name
        ),
        _ => return Ok(()),
    };
    Err(Error::refused(
        "T0222",
        named(scene.label),
        problem,
        "Say what each player plays as with scene.players().spawn(..), or hand over an entity from a rule with PlayersMut::possess.",
    ))
}

/// Refuse a screen value whose change would do nothing in this scene.
fn screen(scene: &Definition, frame: &FrameCallback, deep: bool) -> Result {
    let takes = |kind| frame.takes_screen(kind);
    let refused = |value: &str, problem: &str, remedy: &'static str| {
        Err(Error::refused(
            "T0218",
            named(scene.label),
            format!("{} takes Screen<{value}>, and {problem}", frame.name),
            remedy,
        ))
    };
    if deep && takes(TypeId::of::<Camera2d>()) {
        return refused(
            "Camera2d",
            "the game's scenes are 3D",
            "Take Screen<Camera3d> instead.",
        );
    }
    if !deep && takes(TypeId::of::<Camera3d>()) {
        return refused(
            "Camera3d",
            "no scene of the game is 3D",
            "Make the scene 3D with scene.camera(Camera3d::..), or take Screen<Camera2d>.",
        );
    }
    if !deep && takes(TypeId::of::<crate::Sky>()) {
        return refused(
            "Sky",
            "no scene of the game is 3D",
            "Make the scene 3D with scene.camera(Camera3d::..). A 2D scene has scene.background(..).",
        );
    }
    if scene.acoustics.is_none() && takes(TypeId::of::<crate::Acoustics>()) {
        return refused(
            "Acoustics",
            "the scene does not say its acoustics",
            "Add scene.acoustics(Acoustics::open()) to the scene.",
        );
    }
    if scene.lens.is_none() && takes(TypeId::of::<crate::Lens>()) {
        return refused(
            "Lens",
            "the scene has no lens",
            "Add scene.lens(Lens::clean()) to the scene.",
        );
    }
    Ok(())
}

/// Refuse a parameter that draws in the other kind of game.
fn draws(scene: &Definition, frame: &FrameCallback, deep: bool) -> Result {
    let (wrong, kind, instead) = if deep {
        (
            NeedKind::Flat,
            "3D",
            "Draw effects, lights, lines and marks with Draw3d, dress a model with Shown<Model>, or put it on the screen with Ui.",
        )
    } else {
        (
            NeedKind::Deep,
            "2D",
            "Draw effects, lights and shapes with Draw2d, dress a sprite with Shown<Sprite> or a light with Shown<Light2d>, or make the scene 3D with scene.camera(Camera3d::..).",
        )
    };
    let Some(need) = frame.needs.iter().find(|need| need.kind == wrong) else {
        return Ok(());
    };
    // `thrum::Shown<thrum::Sprite>` reads as its writer spells it.
    let taken = need.name.split_inclusive(['<', '>']).map(short);
    Err(Error::refused(
        UNUSED,
        named(scene.label),
        format!(
            "{} takes {}, and the game's scenes are {kind}, where it shows nothing",
            frame.name,
            taken.collect::<String>()
        ),
        instead,
    ))
}
