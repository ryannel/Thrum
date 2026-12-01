use thrum::prelude::*;

use crate::support::{build_game, check_game};

fn assert_text(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "missing {part:?} in {text}");
    }
}

#[test]
fn required_input_is_a_compile_error() {
    let output = check_game(
        r#"
        use thrum::prelude::*;
        #[derive(Component)] struct Shot;
        #[derive(Component)] struct Velocity;
        prefabs! { const SHOT: Prefab<(Shot, Velocity)> = "shot"; }
        fn fire(mut entities: Entities<'_>) { entities.spawn(SHOT.at(0, 0)); }
        fn main() {}
    "#,
    );
    assert!(!output.status.success());
    assert_text(
        &String::from_utf8_lossy(&output.stderr),
        &[
            "T0110",
            "Shot",
            "Velocity",
            "missing required components",
            "Prefab::with",
        ],
    );
}

#[test]
fn other_spawn_overrides_do_not_satisfy_required_inputs() {
    for inputs in [".with(Health(2)).with(Shot)", ".with((Health(2), Shot))"] {
        let source = format!(
            r#"
            use thrum::prelude::*;
            #[derive(Component)] struct Health(u32);
            #[derive(Component)] struct Shot;
            #[derive(Component)] struct Velocity;
            prefabs! {{ const SHOT: Prefab<(Shot, Velocity)> = "shot"; }}
            fn main() -> Result {{
                let mut game = Game::new("missing velocity").prefab(SHOT, (Health(1),))
                    .scene(|_: &mut Scene| {{}}).test()?;
                game.spawn(SHOT.at(0, 0){inputs})?;
                Ok(())
            }}
        "#,
        );
        let output = build_game(&source);
        assert!(!output.status.success());
        assert_text(
            &String::from_utf8_lossy(&output.stderr),
            &[
                "T0110",
                "missing required components",
                "Velocity",
                "Prefab::with",
            ],
        );
    }
}

#[test]
fn linked_declaration_with_a_defined_sibling_is_refused_at_startup() {
    assert_missing_declaration(
        env!("CARGO_BIN_EXE_sdk-fixture-undefined-prefab"),
        &["sibling"],
    );
}

#[test]
fn linked_declaration_from_an_unused_block_is_refused_at_startup() {
    assert_missing_declaration(
        env!("CARGO_BIN_EXE_sdk-fixture-undefined-prefab-alone"),
        &[],
    );
}

#[test]
fn linked_declaration_used_as_a_base_is_refused_at_startup() {
    assert_missing_declaration(
        env!("CARGO_BIN_EXE_sdk-fixture-undefined-prefab"),
        &["base"],
    );
}

#[test]
fn linked_declaration_used_as_a_part_is_refused_at_startup() {
    assert_missing_declaration(
        env!("CARGO_BIN_EXE_sdk-fixture-undefined-prefab"),
        &["part"],
    );
}

fn assert_missing_declaration(binary: &str, args: &[&str]) {
    let output = crate::fixture(binary, args);
    let block = format!(
        "prefabs! block {} at ",
        std::path::Path::new(binary)
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .expect("fixture binary")
            .replace('-', "_")
    );
    assert_text(
        &String::from_utf8_lossy(&output.stdout),
        &[
            "T0210",
            "lost",
            "LOST",
            &block,
            "declared without a definition",
            "Game::prefab",
        ],
    );
}

#[test]
fn prefab_components_are_checked_against_rule_parameters_at_startup() {
    let output = crate::fixture(env!("CARGO_BIN_EXE_sdk-fixture-prefab-overlap"), &[]);
    assert_text(
        &String::from_utf8_lossy(&output.stdout),
        &[
            "T0303",
            "conflicting",
            "left",
            "right",
            "Health",
            "prefab bat",
            "one writes",
            "disjoint",
        ],
    );
}

#[test]
fn tuple_part_overlap_names_the_owning_prefab() {
    let output = crate::fixture(env!("CARGO_BIN_EXE_sdk-fixture-tuple-part-overlap"), &[]);
    assert_text(
        &String::from_utf8_lossy(&output.stdout),
        &[
            "T0303",
            "conflicting",
            "writer",
            "reader",
            "Charge",
            "prefab field pack",
            "disjoint",
        ],
    );
}

#[test]
fn startup_overlap_includes_disabled_ancestors() {
    let output = crate::fixture(
        env!("CARGO_BIN_EXE_sdk-fixture-disabled-ancestor-overlap"),
        &[],
    );
    assert_text(
        &String::from_utf8_lossy(&output.stdout),
        &[
            "T0303",
            "conflicting",
            "writer",
            "reader",
            "Charge",
            "prefab relic",
            "disjoint",
        ],
    );
}

#[derive(Resource, Default)]
struct Pair(Option<(Entity, Entity)>);

fn setup(mut entities: Entities<'_>, mut pair: ResMut<'_, Pair>) {
    let parent = entities.spawn((Transform2d::at(10, 0).scaled(0),));
    let child = entities.spawn((Transform2d::at(1, 2),));
    pair.0 = Some((parent, child));
}

#[test]
fn invalid_family_edits_leave_the_tick_and_places_unchanged() -> Result {
    for (kind, required) in [
        ("part", ["T0309", "eye", "no such part", "PrefabDef::part"]),
        ("cycle", ["T0310", "Entity", "cycle", "descendants"]),
        ("zero", ["T0311", "Entity", "scale 0", "Use keep_local"]),
        ("tiny", ["T0311", "Entity", "1/10,000", "Use keep_local"]),
        ("residual", ["T0312", "Entity", "residual", "exceeds bound"]),
    ] {
        let mut game = Game::new("refusal")
            .max_entities(8)
            .resource(Pair::default())
            .scene(move |scene: &mut Scene| {
                scene.on_enter(setup);
                match kind {
                    "part" => scene.rules(|pair: Res<'_, Pair>, family: Family<'_>| {
                        family.part(
                            pair.0.expect("fixture provides this value").0,
                            Part::new("eye"),
                        );
                    }),
                    "cycle" => scene.rules(|pair: Res<'_, Pair>, mut entities: Entities<'_>| {
                        let (parent, child) = pair.0.expect("fixture provides this value");
                        entities
                            .attach(child)
                            .to(parent)
                            .keep_local(Transform2d::ORIGIN);
                        entities
                            .attach(parent)
                            .to(child)
                            .keep_local(Transform2d::ORIGIN);
                    }),
                    _ => scene.rules(|pair: Res<'_, Pair>, mut entities: Entities<'_>| {
                        let (parent, child) = pair.0.expect("fixture provides this value");
                        entities.attach(child).to(parent).keep_world();
                    }),
                }
            })
            .test()?;
        let (parent, child) = game
            .resource::<Pair>()?
            .0
            .expect("fixture provides this value");
        if kind == "tiny" {
            game.set(
                parent,
                Transform2d::at(10, 0).scaled(Num::ONE / Num::from(20_000)),
            )?;
        } else if kind == "residual" {
            // The old transform is finite, but inverting the parent overflows.
            game.set(
                parent,
                Transform2d::at(3, 0).scaled(Num::ONE / Num::from(10_000)),
            )?;
            let huge = (0..9).fold(Num::ONE, |value, _| value * Num::from(10_000));
            game.set(child, Transform2d::at(huge, 2))?;
        }
        let before = game.digest();
        let local = game.get::<Transform2d>(child)?;
        let error = game.step().expect_err(kind);
        assert_text(&error.to_string(), &required);
        if matches!(kind, "zero" | "tiny" | "residual") {
            assert_text(
                &error.to_string(),
                &[&format!("child {child:?}"), &format!("parent {parent:?}")],
            );
        }
        assert_eq!(game.digest(), before);
        assert!(game.get::<Transform2d>(child)?.same_encoding(&local));
        game.run(move |family: Family<'_>| {
            assert_eq!(family.parent(child), None);
            assert!(family.world2d(child).same_encoding(&local));
        })?;
    }
    Ok(())
}

#[test]
fn a_missing_named_part_refuses_the_prefab_tick() {
    let output = crate::fixture(env!("CARGO_BIN_EXE_sdk-fixture-missing-part"), &[]);
    assert_text(
        &String::from_utf8_lossy(&output.stdout),
        &["T0309", "inspect", "eye", "no such part", "PrefabDef::part"],
    );
}
