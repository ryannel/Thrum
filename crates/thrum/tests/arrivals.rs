use thrum::prelude::*;

#[derive(Phase)]
enum Round {
    Prepare,
    Play,
}

fn replace(mut players: PlayersMut<'_>) {
    players.respawn(Player::FIRST);
}

fn spawn() -> impl Spawn {
    (Transform2d::ORIGIN,)
}

#[test]
fn arriving_players_and_bots_land_with_their_children_and_events() {
    let result = crate::prefabs::rustc(include_str!("fixtures/player_arrivals.rs.in"), true);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn every_departure_from_the_same_seat_keeps_its_value_for_the_tick() -> Result {
    let mut game = Game::new("seat churn")
        .resource(PerPlayer::<u32>::default())
        .scene(|_: &mut Scene| {})
        .test()?;
    let first = game.join()?;
    game.step()?;
    game.run(move |mut values: ResMut<'_, PerPlayer<u32>>| values[first] = 31)?;
    game.leave(first);
    let second = game.join()?;
    assert_eq!(first.index(), second.index());
    game.leave(second);
    game.step()?;
    assert_eq!(
        game.events::<PlayerLeft>()
            .iter()
            .map(|event| event.player)
            .collect::<Vec<_>>(),
        [first, second]
    );
    let values = game.resource::<PerPlayer<u32>>()?;
    assert_eq!(values.departed(first), Some(&31));
    assert_eq!(values.departed(second), Some(&0));
    assert_eq!(values.get(first), None);
    assert_eq!(values.get(second), None);
    game.step()?;
    let values = game.resource::<PerPlayer<u32>>()?;
    assert_eq!(values.departed(first), None);
    assert_eq!(values.departed(second), None);
    Ok(())
}

#[test]
fn expiry_respawn_lands_before_the_next_expiry_rule() -> Result {
    #[derive(Resource, Default)]
    struct Seen(Option<Entity>);

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rule parameters are lent by value"
    )]
    fn observe(
        players: Players<'_>,
        events: Events<'_, CharacterSpawned>,
        mut seen: ResMut<'_, Seen>,
    ) {
        let character = players.character(Player::FIRST).unwrap();
        assert_eq!(
            events
                .read()
                .map(|event| event.character)
                .collect::<Vec<_>>(),
            [character]
        );
        seen.0 = Some(character);
    }

    let mut game = Game::new("expiry respawn")
        .resource(Seen::default())
        .scene(|scene: &mut Scene| {
            scene.players().spawn(spawn);
            scene.phases(Round::Play);
            scene
                .phase(Round::Play)
                .lasts(seconds(2.0 / 60.0))
                .then_run((replace, observe));
        })
        .test()?;
    game.step()?;
    let original = game.character(Player::FIRST)?;
    assert_eq!(game.events::<CharacterSpawned>().len(), 1);
    game.step()?;
    let replacement = game.character(Player::FIRST)?;
    assert_ne!(original, replacement);
    assert!(game.get::<Transform2d>(original).is_err());
    assert_eq!(game.resource::<Seen>()?.0, Some(replacement));
    assert_eq!(game.events::<CharacterSpawned>().len(), 1);
    let digest = game.digest();
    game.rewind(1)?;
    game.step()?;
    assert_eq!(game.digest(), digest);
    assert_eq!(game.character(Player::FIRST)?, replacement);
    assert_eq!(game.events::<CharacterSpawned>().len(), 1);
    game.step()?;
    assert_eq!(game.events::<CharacterSpawned>(), []);
    game.run(replace)?;
    let manual = game.character(Player::FIRST)?;
    assert_ne!(manual, replacement);
    assert_eq!(
        game.events::<CharacterSpawned>(),
        [CharacterSpawned {
            player: Player::FIRST,
            character: manual
        }]
    );
    Ok(())
}

#[test]
fn phase_entry_respawn_lands_before_the_following_rule() -> Result {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "rule parameters are lent by value"
    )]
    fn observe(players: Players<'_>, events: Events<'_, CharacterSpawned>) {
        let character = players.character(Player::FIRST).unwrap();
        assert_eq!(
            events
                .read()
                .map(|event| event.character)
                .collect::<Vec<_>>(),
            [character]
        );
    }

    let mut game = Game::new("phase entry respawn")
        .scene(|scene: &mut Scene| {
            scene.players().spawn(spawn);
            scene.phases(Round::Prepare);
            scene
                .phase(Round::Prepare)
                .lasts(seconds(2.0 / 60.0))
                .then(Round::Play);
            scene.phase(Round::Play).on_enter((replace, observe));
        })
        .test()?;
    game.step()?;
    let original = game.character(Player::FIRST)?;
    assert_eq!(game.events::<CharacterSpawned>().len(), 1);
    game.step()?;
    let replacement = game.character(Player::FIRST)?;
    assert_ne!(original, replacement);
    assert!(game.get::<Transform2d>(original).is_err());
    assert_eq!(game.events::<CharacterSpawned>().len(), 1);
    let digest = game.digest();
    game.rewind(1)?;
    assert!(game.replay_next()?);
    assert_eq!(game.digest(), digest);
    assert_eq!(game.character(Player::FIRST)?, replacement);
    assert_eq!(game.events::<CharacterSpawned>().len(), 1);
    game.step()?;
    assert_eq!(game.events::<CharacterSpawned>(), []);
    Ok(())
}
