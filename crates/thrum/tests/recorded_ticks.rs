use thrum::{Delivery, RulesModule, prelude::*};

#[derive(Command)]
struct Mark;

#[derive(Resource, Default)]
struct Count(u32);

mod rules {
    use super::*;

    pub(super) fn mark<const INCREMENT: u32>(
        mut commands: Commands<'_, Mark>,
        mut count: ResMut<'_, Count>,
    ) {
        if commands.read().next().is_some() {
            count.0 += INCREMENT;
        }
    }
}

fn description<const INCREMENT: u32>(digest: &'static str) -> Game {
    Game::new("Paused commands")
        .add(RulesModule::declared(
            module_path!(),
            "crate::recorded_ticks::rules",
            Some(digest),
            None,
            (None, None, "it", None),
        ))
        .resource(Count::default())
        .scene(|scene: &mut Scene| scene.rules(rules::mark::<INCREMENT>.even_when_paused()))
}

#[test]
fn replay_preserves_which_commands_arrived_together_and_empty_paused_ticks() -> Result {
    for together in [true, false] {
        let mut game = description::<1>("original").test()?;
        game.start_recording()?;
        let mut digests = vec![(0, game.digest())];
        game.pause();
        assert_eq!(game.send(Mark), Delivery::Queued);
        if together {
            assert_eq!(game.send(Mark), Delivery::Queued);
        }
        game.step()?;
        digests.push((1, game.digest()));
        if !together {
            assert_eq!(game.send(Mark), Delivery::Queued);
            game.step()?;
            digests.push((2, game.digest()));
        }
        for tick in 1..=10 {
            let committed = digests.last().unwrap().0;
            game.step()?;
            digests.push((committed + 1, game.digest()));
            assert_eq!(
                game.resource::<Count>()?.0,
                if together { 1 } else { 2 },
                "empty pause {tick}"
            );
        }
        let run = game.finish_recording().unwrap();
        assert_eq!(run.digests().collect::<Vec<_>>(), digests);
        let location = thrum_test_support::Scratch::new("recorded-ticks");
        let file = location.path().join("run.json");
        run.write(&file)?;
        let replay = description::<1>("original").play_recording(&file)?;
        assert_eq!(replay.committed_tick(), game.committed_tick());
        assert_eq!(replay.resource::<Count>()?.0, if together { 1 } else { 2 });
        assert_eq!(replay.digest(), game.digest());
        if together {
            let successor = description::<2>("successor").play_recording(&file)?;
            assert_eq!(successor.committed_tick(), game.committed_tick());
            assert_eq!(successor.resource::<Count>()?.0, 2);
            assert_ne!(successor.digest(), game.digest());
        }
    }
    Ok(())
}

#[test]
fn a_sketch_is_refused_with_the_step_to_check_its_rules() -> Result {
    let mut game = description::<1>("original").test()?;
    game.start_recording()?;
    let run = game.finish_recording().unwrap();
    let location = thrum_test_support::Scratch::new("recorded-sketch");
    let file = location.join("run.json");
    run.write(&file)?;
    let Err(error) = Game::new("Sketch")
        .scene(|_: &mut Scene| {})
        .play_recording(file)
    else {
        panic!("sketch played a recording");
    };
    assert!(error.to_string().contains("thrum check"));
    Ok(())
}
