//! Checks how linked player and bot prefabs enter a scene.

extern crate thrum_engine as thrum;

use thrum::prelude::*;

#[derive(Component)]
struct Child(u32);

#[derive(Resource)]
struct Placement(u32);

#[derive(Resource, Default)]
struct Observed {
    early: u32,
    late: u32,
    departed: u32,
}

#[derive(Resource, Default)]
struct CharacterRequest {
    respawn: bool,
    possess: Option<Entity>,
}

#[derive(Scene)]
struct Arena;

prefabs! { const HERO: Prefab = "hero"; }

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn spawn(joined: Joined, placement: Res<'_, Placement>) -> impl Spawn + use<> {
    HERO.at(joined.player.index(), 0)
        .child((Child(placement.0 + joined.player.index()),))
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn early(
    events: Events<'_, CharacterSpawned>,
    left: Events<'_, PlayerLeft>,
    scores: Res<'_, PerPlayer<u32>>,
    mut seen: ResMut<'_, Observed>,
    players: Players<'_>,
    children: Query<'_, &Child>,
) {
    seen.early = u32::try_from(events.read().count()).expect("fixture count fits in u32");
    for event in events.read() {
        assert_eq!(players.character(event.player), Some(event.character));
    }
    assert!(children.count() >= u32::try_from(players.count()).expect("fixture count fits in u32"));
    for event in left.read() {
        assert_eq!(scores.get(event.player), None);
        seen.departed = *scores
            .departed(event.player)
            .expect("the fixture has a character at this point");
    }
    if left.read().next().is_none() {
        seen.departed = 0;
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn late(events: Events<'_, CharacterSpawned>, mut seen: ResMut<'_, Observed>) {
    seen.late = u32::try_from(events.read().count()).expect("fixture count fits in u32");
}

fn change_character(mut players: PlayersMut<'_>, mut request: ResMut<'_, CharacterRequest>) {
    if std::mem::take(&mut request.respawn) {
        players.respawn(Player::FIRST);
    }
    if let Some(entity) = request.possess.take() {
        assert!(players.possess(Player::FIRST, entity));
    }
}

fn score(players: Players<'_>, mut values: ResMut<'_, PerPlayer<u32>>) {
    for player in players.iter() {
        assert_eq!(values.departed(player), None);
        values[player] += 1;
    }
}

fn arena(scene: &mut Scene<Arena>) {
    scene.rules(early);
    scene.players().spawn(spawn);
    scene.rules((change_character, score, late));
}

fn main() -> Result {
    scene_entry_runs_in_written_order_and_delivers_each_arrival_through_first_tick()?;
    let mut game = Game::new("arrivals")
        .resource(Placement(20))
        .resource(Observed::default())
        .resource(CharacterRequest::default())
        .resource(PerPlayer::<u32>::default())
        .component::<Child>()
        .prefab(HERO, ())
        .scene(|_: &mut Scene| {})
        .scene(arena)
        .test()?;
    let first = Player::FIRST;
    let second = game.join()?;
    game.step()?;
    assert_eq!(game.events::<PlayerJoined>().len(), 2);
    game.go_to(Arena)?;
    let first_hero = game.character(first)?;
    let second_hero = game.character(second)?;
    let read_child = |game: &mut thrum::TestGame, hero| -> Result<u32> {
        let child = game.run(move |entities: Entities<'_>| {
            entities
                .children(hero)
                .next()
                .expect("the fixture has a character at this point")
        })?;
        Ok(game.get::<Child>(child)?.0)
    };
    assert_eq!(read_child(&mut game, first_hero)?, 20);
    assert_eq!(read_child(&mut game, second_hero)?, 21);
    game.step()?;
    assert_eq!(game.resource::<Observed>()?.early, 2);
    assert_eq!(game.resource::<Observed>()?.late, 2);
    assert_eq!(game.events::<CharacterSpawned>().len(), 2);
    assert_eq!(game.events::<PlayerJoined>(), []);
    game.step()?;
    assert_eq!(game.resource::<Observed>()?.early, 0);
    let third = game.join()?;
    let bot = game.add_bot()?;
    game.step()?;
    assert_eq!(game.resource::<Observed>()?.early, 2);
    let third_hero = game.character(third)?;
    assert_eq!(read_child(&mut game, third_hero)?, 22);
    let bot_hero = game.character(bot)?;
    let bot_child = game.run(move |entities: Entities<'_>| {
        entities
            .children(bot_hero)
            .next()
            .expect("the fixture has a character at this point")
    })?;
    assert_eq!(game.get::<Child>(bot_child)?.0, 23);
    let person = game.join()?;
    assert_eq!(person.index(), bot.index());
    game.step()?;
    assert!(!game.alive(bot_hero));
    assert!(!game.alive(bot_child));
    assert_eq!(game.resource::<Observed>()?.departed, 1);
    let values = game.resource::<PerPlayer<u32>>()?;
    assert_eq!(values.departed(bot), Some(&1));
    assert_eq!(values.get(person), Some(&1));
    game.step()?;
    assert_eq!(game.resource::<Observed>()?.departed, 0);
    assert_eq!(game.resource::<PerPlayer<u32>>()?.departed(bot), None);
    let digest = game.digest();
    game.rewind(3)?;
    while game.replay_next()? {}
    assert_eq!(game.digest(), digest);

    drop(game.events::<CharacterSpawned>());
    game.set_resource(CharacterRequest {
        respawn: true,
        possess: None,
    })?;
    game.step()?;
    let hero = game.character(first)?;
    assert_ne!(hero, first_hero);
    assert_eq!(read_child(&mut game, hero)?, 20);
    assert_eq!(game.resource::<Observed>()?.early, 0);
    assert_eq!(game.resource::<Observed>()?.late, 1);
    assert_eq!(
        game.events::<CharacterSpawned>(),
        [CharacterSpawned {
            player: first,
            character: hero
        }]
    );
    let other = game.spawn((Child(9),))?;
    game.set_resource(CharacterRequest {
        respawn: false,
        possess: Some(other),
    })?;
    game.step()?;
    assert_eq!(game.character(first)?, other);
    assert!(game.alive(hero));
    assert_eq!(game.resource::<Observed>()?.late, 0);
    assert_eq!(game.events::<CharacterSpawned>(), []);
    Ok(())
}

fn scene_entry_runs_in_written_order_and_delivers_each_arrival_through_first_tick() -> Result {
    #[derive(Phase)]
    enum Round {
        Prepare,
    }

    fn replace(mut players: PlayersMut<'_>) {
        players.respawn(Player::FIRST);
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends rule parameters by value"
    )]
    fn before(players: Players<'_>, arrivals: Events<'_, CharacterSpawned>) {
        assert_eq!(players.character(Player::FIRST), None);
        assert!(arrivals.read().next().is_none());
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends rule parameters by value"
    )]
    fn after(
        players: Players<'_>,
        arrivals: Events<'_, CharacterSpawned>,
        mut poses: Query<'_, &Transform2d>,
    ) {
        let character = players
            .character(Player::FIRST)
            .expect("the fixture has a character at this point");
        assert_eq!(poses.under(character).count(), 1);
        assert_eq!(
            arrivals
                .read()
                .map(|event| event.character)
                .collect::<Vec<_>>(),
            [character]
        );
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends rule parameters by value"
    )]
    fn after_respawn(players: Players<'_>, arrivals: Events<'_, CharacterSpawned>) {
        let events: Vec<_> = arrivals.read().collect();
        assert_eq!(events.len(), 2);
        assert_ne!(events[0].character, events[1].character);
        assert_eq!(players.character(Player::FIRST), Some(events[1].character));
    }

    fn first_tick(tick: Tick, players: Players<'_>, arrivals: Events<'_, CharacterSpawned>) {
        if tick.number() == Tick::test(1).number() {
            after_respawn(players, arrivals);
        } else {
            assert!(arrivals.read().next().is_none());
        }
    }

    let mut game = Game::new("scene entry order")
        .prefab(HERO, ())
        .scene(|scene: &mut Scene| {
            scene.on_enter(before);
            scene
                .players()
                .spawn(|| HERO.at(0, 0).child((Transform2d::at(1, 0),)));
            scene.on_enter(after);
            scene.phases(Round::Prepare);
            scene
                .phase(Round::Prepare)
                .on_enter((after, replace, after_respawn));
            scene.rules(first_tick);
        })
        .test()?;
    let landing = game.events::<CharacterSpawned>();
    assert_eq!(landing.len(), 2);
    game.step()?;
    assert_eq!(game.events::<CharacterSpawned>(), []);
    game.step()?;
    assert_eq!(game.events::<CharacterSpawned>(), []);
    Ok(())
}
