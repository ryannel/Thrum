//! A checked game refuses, as it starts, each function that is not one of its rules module's, by whatever way it
//! was registered.

use thrum::{prelude::*, rules_module};

mod rules {
    pub(super) fn score() {}
}

#[derive(Phase)]
enum Stage {
    Play,
}

fn outside() {}

fn arrives() -> impl Spawn {}

fn ready() -> bool {
    true
}

fn length() -> Seconds {
    seconds(1)
}

fn refused(scene: fn(&mut Scene)) -> Error {
    let game = Game::new("Checked").add(rules_module!(crate::outside_rules::rules));
    let started = game.scene(scene).test();
    started.err().expect("a function from outside is refused")
}

/// What was registered, the function's name, and a scene that registers it.
type Way = (&'static str, &'static str, fn(&mut Scene));

#[test]
fn every_way_to_register_a_function_refuses_one_from_outside_the_rules_module() {
    let ways: [Way; 6] = [
        ("rule", "outside", |scene| scene.rules(outside)),
        ("control", "outside", |scene| {
            scene.players().control(outside);
        }),
        ("scene.players().spawn", "arrives", |scene| {
            scene.players().spawn(arrives);
        }),
        ("on_enter", "outside", |scene| scene.on_enter(outside)),
        ("condition", "ready", |scene| {
            scene.rules(rules::score.when(ready));
        }),
        ("lasts", "length", |scene| {
            scene.phases(Stage::Play);
            scene.phase(Stage::Play).lasts(length);
        }),
    ];
    for (way, name, scene) in ways {
        let error = refused(scene);
        assert_eq!(error.code(), "T0208", "{way}: {error}");
        let error = error.to_string();
        for part in [
            way,
            &format!("outside_rules::{name}"),
            "crate::outside_rules::rules",
            "Define the function in the declared rules module",
        ] {
            assert!(error.contains(part), "{way} says no {part}: {error}");
        }
    }
}

#[test]
fn a_function_pointer_is_refused_since_it_has_no_name() {
    let error = refused(|scene| {
        let functions: [fn(); 1] = [rules::score];
        scene.rules(functions[0]);
    });
    assert_eq!(error.code(), "T0207", "{error}");
    assert!(error.to_string().contains("Register the function by name"));
}
