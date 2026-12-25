//! What is said of a failure in a game's own code, word for word.

#![expect(
    clippy::needless_pass_by_value,
    reason = "a rule takes its parameters by value"
)]

use thrum::{prelude::*, seconds};

#[derive(Component)]
struct Barrel(u32);

/// A game with three barrels, holding 5, 0 and 5, and this rule.
fn barrels<M>(rule: impl Rules<M> + Copy + Send + Sync + 'static) -> thrum::TestGame {
    let scene = move |scene: &mut Scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            for held in [5, 0, 5] {
                entities.spawn((Barrel(held),));
            }
        });
        scene.rules(rule);
    };
    Game::new("Barrels")
        .component::<Barrel>()
        .scene(scene)
        .test()
        .expect("the game starts")
}

fn why<M>(rule: impl Rules<M> + Copy + Send + Sync + 'static) -> String {
    let mut game = barrels(rule);
    let before = game.digest();
    let error = game.step().expect_err("the rule fails");
    assert_eq!(game.digest(), before, "a tick that failed is not kept");
    error.to_string()
}

#[test]
fn a_panic_names_the_rule_the_line_the_values_the_entity_and_the_way_on() {
    fn pour(mut barrels: Query<'_, &mut Barrel>) {
        let sizes = [1, 2, 3];
        for barrel in &mut barrels {
            barrel.0 = sizes[barrel.0 as usize];
        }
    }
    let line = line!() - 3;
    assert_eq!(
        why(pour),
        format!(
            "T0307: rule it::faults::a_panic_names_the_rule_the_line_the_values_the_entity_and_the_way_on::pour \
             at tick 1, {}:{line}:24, with entity 1 in hand: \
             panicked: index out of bounds: the len is 3 but the index is 5. \
             Take it with `.get(..)`, which gives an Option, or correct what the index is made from.",
            file!()
        )
    );
}
#[test]
fn the_entity_in_hand_is_the_one_of_the_loops_that_failed() {
    fn share(mut barrels: Query<'_, &mut Barrel>) {
        // This loop ends early, and has nothing to do with what fails later.
        assert!(barrels.iter().any(|barrel| barrel.0 == 5));
        for barrel in &mut barrels {
            barrel.0 = 10 / barrel.0;
        }
    }
    fn pairs(barrels: Query<'_, &Barrel>) {
        for one in &barrels {
            for other in &barrels {
                assert_eq!(one.0, other.0);
            }
        }
    }
    fn together(mut barrels: Query<'_, &mut Barrel>) {
        barrels.par_each(|barrel| barrel.0 = 10 / barrel.0);
    }
    fn lost(barrels: Query<'_, &Barrel>, mut entities: Entities<'_>) {
        let bare = entities.spawn(());
        let _held = barrels.get(bare).unwrap().0;
    }
    fn found(barrels: Query<'_, &Barrel>, mut entities: Entities<'_>) {
        if barrels.get(entities.spawn(())).is_none() {
            let full = barrels.iter().find(|barrel| barrel.0 > 9);
            let _held = full.unwrap().0;
        }
    }

    let said = why(share);
    assert!(
        said.contains(", with entity 2 in hand: panicked: attempt to divide by zero. "),
        "{said}"
    );

    let said = why(pairs);
    assert!(
        said.contains(
            ", with entities 2 and 1 in hand: panicked: assertion `left == right` failed"
        ),
        "{said}"
    );

    let said = why(together);
    assert!(said.contains("tests/faults.rs:"), "{said}");
    assert!(
        said.contains(", with entity 2 in hand: panicked: attempt to divide by zero. "),
        "{said}"
    );

    let said = why(lost);
    assert!(
        said.contains("(the query it asked last does not hold entity 4). What this line expects"),
        "{said}"
    );

    // A query that another line asked has nothing to do with it.
    let said = why(found);
    assert!(said.contains("on a `None` value. What this"), "{said}");
}

#[test]
fn a_refusal_names_the_line_that_made_it_and_says_everything_once() {
    fn fill(mut barrels: Query<'_, &mut Barrel>) -> Result {
        for barrel in &mut barrels {
            if barrel.0 == 0 {
                return Err(Error::invalid("barrel", "is empty"));
            }
        }
        Ok(())
    }
    let line = line!() - 5;
    let said = why(fill);
    let begins = "T0401: rule it::faults::a_refusal_names_the_line_that_made_it_and_says_everything_once::fill at tick 1";
    assert_eq!(
        said,
        format!(
            "{begins}, {}:{line}:28, with entity 2 in hand: barrel: is empty. Correct the value and retry.",
            file!()
        )
    );
}

#[test]
fn a_frame_function_that_fails_is_named_like_a_rule() {
    fn show(barrels: Query<'_, &Barrel>) {
        for barrel in &barrels {
            assert!(barrel.0 > 0, "nothing to show");
        }
    }
    let mut game = Game::new("Shown")
        .component::<Barrel>()
        .scene(|scene: &mut Scene| {
            scene.on_enter(|mut entities: Entities<'_>| _ = entities.spawn((Barrel(0),)));
            scene.each_frame(show);
        })
        .test()
        .unwrap();
    game.step().unwrap();
    let said = game.screen().advance(seconds(0.1)).unwrap_err().to_string();
    assert!(
        said.starts_with("T0307: frame function it::faults::"),
        "{said}"
    );
    assert!(said.contains("::show after tick 1, "), "{said}");
    assert!(
        said.contains(", with entity 1 in hand: panicked: nothing to show. "),
        "{said}"
    );
}

#[test]
fn a_refused_operation_names_the_line_that_asked_for_it() {
    fn build(mut level: LevelMut3d<'_>) {
        level.add(Model::cuboid(1, 0, 1), Vec3::ZERO, Layer::new("ground"));
    }
    fn single(barrels: Single<'_, &Barrel>) {
        assert!(barrels.0 > 0);
    }

    let line = line!() - 6;
    let said = why(build);
    let at = format!("::build at tick 1, {}:{line}:15: ", file!());
    assert!(
        said.starts_with("T0609: rule it::faults::") && said.contains(&at),
        "{said}"
    );

    let said = why(single);
    assert!(
        said.contains(": Single<&it::faults::Barrel> matches 3 entities, 1, 2 and 3. "),
        "{said}"
    );
}
