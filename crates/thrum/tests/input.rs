use thrum::TestGame;
use thrum::prelude::*;

#[derive(Actions)]
struct Steer {
    #[bind(Keys::WASD)]
    walk: Stick,
    #[bind(Key::Space)]
    jump: Button,
}

#[derive(Resource, Default)]
struct Buttons([Button; 4]);

#[derive(Component)]
struct Drone(Player);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn observe(inputs: Inputs<'_, Steer>, mut buttons: ResMut<'_, Buttons>) {
    for (player, input) in inputs.iter() {
        buttons.0[player.index() as usize] = input.jump;
    }
}

#[test]
fn repeated_neutral_and_returning_frames_count_presses_once() -> Result {
    let mut game = Game::new("input")
        .resource(Buttons::default())
        .scene(|scene: &mut Scene| scene.rules(observe))
        .test()?;
    assert_eq!(game.players().iter().collect::<Vec<_>>(), [Player::FIRST]);
    game.hold(Steer::JUMP);
    let read = |game: &TestGame| game.resource::<Buttons>().unwrap().0[0];
    game.step()?;
    assert_eq!(
        read(&game),
        Button {
            held: true,
            pressed: true,
            presses: 1,
            released: false
        }
    );
    assert_eq!(game.events::<PlayerJoined>()[0].player, Player::FIRST);
    game.stall_input(2);
    game.step()?;
    assert_eq!(read(&game), Button::held(true));
    game.step()?;
    assert_eq!(
        read(&game),
        Button {
            released: true,
            ..Button::default()
        }
    );
    game.step()?;
    assert_eq!(read(&game), Button::held(true));
    game.release(Steer::JUMP);
    game.step()?;
    assert!(read(&game).released);
    game.stall_input(2);
    game.press(Steer::JUMP);
    game.step_ticks(2)?;
    assert!(!read(&game).pressed);
    game.step()?;
    assert_eq!(
        read(&game),
        Button {
            pressed: true,
            presses: 1,
            ..Button::default()
        }
    );
    game.press(Steer::JUMP);
    game.press(Steer::JUMP);
    game.step()?;
    assert_eq!(read(&game).presses, 2);
    game.step()?;
    assert_eq!(
        read(&game),
        Button {
            released: true,
            ..Button::default()
        }
    );
    let digest = game.digest();
    game.rewind(6)?;
    while game.replay_next()? {}
    assert_eq!(game.digest(), digest);
    game.step()?;
    assert_eq!(read(&game), Button::default());
    assert_eq!(Axis::of(1) * num(3.0), num(3.0));
    assert!(Axis::of(0) < Num::ONE && Num::ZERO < Axis::of(1));
    assert_eq!(Stick::RIGHT * 2, vec2(2, 0));
    assert_eq!(Stick::UP, vec2(0, 1));
    Ok(())
}

#[derive(Actions)]
struct View {
    #[sent]
    facing: Heading,
}

#[test]
fn departed_input_cannot_change_the_new_stays_buttons_or_frame_loss() -> Result {
    let mut game = Game::new("input after seat reuse")
        .resource(Buttons::default())
        .scene(|scene: &mut Scene| scene.rules(observe))
        .test()?;
    let former = Player::FIRST;
    game.step()?;
    game.leave(former);
    let next = game.join()?;
    assert_eq!(former.index(), next.index());
    game.player(next).hold(Steer::JUMP);
    game.player(former).release(Steer::JUMP);
    game.step()?;

    let read = |game: &TestGame| game.resource::<Buttons>().unwrap().0[0];
    assert_eq!(read(&game).presses, 1);
    game.player(former).release(Steer::JUMP);
    game.player(former).stall_input(3);
    game.step()?;
    assert_eq!(read(&game), Button::held(true));

    game.player(next).stall_input(2);
    game.player(former).stall_input(0);
    game.step()?;
    assert_eq!(read(&game), Button::held(true));
    game.step()?;
    assert_eq!(
        read(&game),
        Button {
            released: true,
            ..Button::default()
        }
    );
    game.step()?;
    assert_eq!(read(&game), Button::held(true));
    let digest = game.digest();
    game.rewind(4)?;
    while game.replay_next()? {}
    assert_eq!(game.digest(), digest);
    Ok(())
}

#[derive(Resource)]
struct HeadingSeen(Angle);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn read_heading(input: Inputs<'_, View>, mut seen: ResMut<'_, HeadingSeen>) {
    seen.0 = input.of(Player::FIRST).facing.angle();
}

#[test]
fn a_sent_heading_is_fixed_in_the_action_and_held_through_neutral_frames() -> Result {
    let mut game = Game::new("heading")
        .resource(HeadingSeen(Angle::ZERO))
        .scene(|scene: &mut Scene| scene.rules(read_heading))
        .test()?;
    let angle = Angle::degrees(37);
    game.steer(View::FACING, angle);
    game.step()?;
    assert_eq!(game.resource::<HeadingSeen>()?.0, angle);
    game.stall_input(2);
    game.step_ticks(2)?;
    assert_eq!(game.resource::<HeadingSeen>()?.0, angle);
    Ok(())
}

fn spawn(joined: Joined) -> impl Spawn {
    (Transform2d::at(joined.player.index() * 10, 0),)
}

fn walk(at: &mut Transform2d, input: &Steer, mut emit: Emit<'_, Moved>) {
    at.position += input.walk * 1;
    emit.send(Moved(at.position));
}

#[derive(Event)]
struct Moved(Vec2);

#[derive(Resource, Default)]
struct Moves(u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn after_move(events: Events<'_, Moved>, mut moves: ResMut<'_, Moves>) {
    moves.0 = u32::try_from(events.read().count()).expect("at most four characters");
}

#[test]
fn characters_control_possession_and_seat_identity_follow_the_roster() -> Result {
    let mut game = Game::new("characters")
        .component::<Drone>()
        .resource(PerPlayer::<u32>::default())
        .resource(Moves::default())
        .scene(|scene: &mut Scene| {
            scene.players().spawn(spawn).control(walk);
            scene.rules(after_move);
        })
        .test()?;
    let first = Player::FIRST;
    let second = game.join()?;
    assert!(game.character(second).is_err());
    game.steer(Steer::WALK, (1, 0));
    game.player(second).steer(Steer::WALK, (0, -1));
    game.step()?;
    assert_eq!(game.players().host(), first);
    assert_eq!(game.players().iter().collect::<Vec<_>>(), [first, second]);
    let a = game.character(first)?;
    let b = game.character(second)?;
    assert_eq!(game.get::<Transform2d>(a)?.position, vec2(1, 0));
    assert_eq!(game.get::<Transform2d>(b)?.position, vec2(10, -1));
    assert_eq!(
        game.events::<Moved>(),
        [Moved(vec2(1, 0)), Moved(vec2(10, -1))]
    );
    assert_eq!(game.resource::<Moves>()?.0, 2);
    let drone = game.spawn((Transform2d::at(2, 3), Drone(first)))?;
    let gone = game.spawn((Transform2d::at(0, 0),))?;
    game.despawn(gone)?;
    assert!(!game.run(move |mut players: PlayersMut<'_>| players.possess(first, b))?);
    assert!(!game.run(move |mut players: PlayersMut<'_>| players.possess(first, a))?);
    assert!(!game.run(move |mut players: PlayersMut<'_>| players.possess(first, gone))?);
    game.step()?;
    assert_eq!(game.get::<Player>(a)?, first);
    assert_eq!(game.get::<Player>(b)?, second);
    assert_eq!(game.get::<Transform2d>(a)?.position, vec2(2, 0));
    assert_eq!(game.get::<Transform2d>(b)?.position, vec2(10, -2));
    assert_eq!(game.get::<Transform2d>(drone)?.position, vec2(2, 3));
    assert!(game.run(move |mut players: PlayersMut<'_>| players.possess(first, drone))?);
    assert_eq!(
        game.run(move |query: Query<'_, Entity>| query.of_player(first))?,
        Some(drone)
    );
    assert!(game.get::<Player>(a).is_err());
    assert_eq!(game.get::<Player>(drone)?, first);
    game.step()?;
    assert_eq!(game.get::<Transform2d>(drone)?.position, vec2(3, 3));
    assert_eq!(game.get::<Transform2d>(a)?.position, vec2(2, 0));
    game.away(second);
    game.step()?;
    assert_eq!(game.events::<PlayerAway>()[0].player, second);
    assert_eq!(game.get::<Transform2d>(b)?.position, vec2(10, -3));
    game.back(second);
    game.step()?;
    assert_eq!(game.events::<PlayerBack>()[0].player, second);
    assert_eq!(game.get::<Transform2d>(b)?.position, vec2(10, -4));
    game.run(move |mut scores: ResMut<'_, PerPlayer<u32>>| {
        scores[second] = 7;
    })?;
    let name = game.players().name(second);
    game.leave(second);
    let newcomer = game.join()?;
    game.step()?;
    assert_eq!(newcomer.index(), second.index());
    assert_ne!(newcomer, second);
    assert_eq!(game.players().status(second), PlayerStatus::Gone);
    assert_eq!(
        game.events::<PlayerLeft>(),
        [PlayerLeft {
            player: second,
            name
        }]
    );
    assert_eq!(game.resource::<PerPlayer<u32>>()?.get(second), None);
    assert_eq!(game.resource::<PerPlayer<u32>>()?.get(newcomer), Some(&0));
    assert_eq!(
        game.run(move |query: Query<'_, Entity>| query.of_player(second))?,
        None
    );
    assert!(!game.alive(b));
    Ok(())
}

#[derive(Phase)]
enum Stage {
    Walk,
    Run,
}

#[derive(Resource)]
struct Distance(Num);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn first(at: &mut Transform2d, phase: Phase<'_, Stage>, distance: Res<'_, Distance>) {
    assert!(phase.is(Stage::Walk));
    at.position.x += distance.0;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn second(at: &mut Transform2d, phase: Phase<'_, Stage>, distance: Res<'_, Distance>) {
    assert!(phase.is(Stage::Run));
    at.position.y += distance.0;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn respawn(mut players: PlayersMut<'_>, input: Inputs<'_, Steer>) {
    if input.of(Player::FIRST).jump.pressed {
        players.respawn(Player::FIRST);
    }
}

#[test]
fn ordered_phase_controls_respawn_and_away_removal() -> Result {
    let mut game = Game::new("phases")
        .resource(Distance(num(2.0)))
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Walk);
            scene.rules(respawn);
            scene
                .players()
                .spawn(spawn)
                .control(first)
                .during(Stage::Walk)
                .when_away(Away::Remove);
            scene.players().control(second).during(Stage::Run);
        })
        .test()?;
    let player = Player::FIRST;
    let character = game.character(player)?;
    game.step()?;
    assert_eq!(game.get::<Transform2d>(character)?.position, vec2(2, 0));
    game.go_to_phase(Stage::Run)?;
    game.step()?;
    assert_eq!(game.get::<Transform2d>(character)?.position, vec2(2, 2));
    game.despawn(character)?;
    game.press(Steer::JUMP);
    game.step()?;
    let next = game.character(player)?;
    assert_ne!(next, character);
    assert_eq!(game.get::<Transform2d>(next)?.position, vec2(0, 2));
    game.press(Steer::JUMP);
    game.step()?;
    assert!(!game.alive(next));
    let next = game.character(player)?;
    game.away(player);
    game.step()?;
    assert!(!game.alive(next));
    assert!(game.character(player).is_err());
    game.back(player);
    game.step()?;
    assert_eq!(
        game.get::<Transform2d>(game.character(player)?)?.position,
        vec2(0, 2)
    );
    Ok(())
}

fn bots(mut players: PlayersMut<'_>, mut input: BotInputs<'_, Steer>, tick: Tick) {
    if tick.number() == Tick::test(1).number() {
        assert_eq!(players.add_bot().expect("free bot seat").index(), 3);
        assert_eq!(players.add_bot().expect("free bot seat").index(), 2);
        assert_eq!(players.add_bot().expect("free bot seat").index(), 1);
        assert!(players.add_bot().is_none());
    }
    for player in players
        .iter()
        .filter(|player| input.is_bot(*player))
        .collect::<Vec<_>>()
    {
        input.set(
            player,
            Steer {
                walk: Stick::LEFT,
                jump: Button::held(tick.number() <= Tick::test(4).number()),
            },
        );
    }
}

#[test]
fn bots_use_high_seats_and_people_can_replace_them() -> Result {
    let mut game = Game::new("bots")
        .resource(Buttons::default())
        .scene(|scene: &mut Scene| {
            scene.rules(bots);
            scene.players().spawn(spawn).control(walk);
            scene.rules(observe);
        })
        .test()?;
    game.step()?;
    let bot = game.players().iter().nth(1).unwrap();
    assert_eq!(game.players().status(bot), PlayerStatus::Bot);
    assert_eq!(game.events::<PlayerJoined>().len(), 4);
    assert!(!game.resource::<Buttons>()?.0[1].held);
    game.step()?;
    assert!(game.resource::<Buttons>()?.0[1].pressed);
    let character = game.character(bot)?;
    assert_eq!(game.get::<Transform2d>(character)?.position, vec2(9, 0));
    game.step_ticks(2)?;
    assert_eq!(game.resource::<Buttons>()?.0[1], Button::held(true));
    game.step()?;
    assert!(game.resource::<Buttons>()?.0[1].released);
    let person = game.join()?;
    assert_eq!(person.index(), 1);
    let third = game.join()?;
    let fourth = game.join()?;
    assert_eq!([third.index(), fourth.index()], [2, 3]);
    assert!(game.join().unwrap_err().to_string().contains("full"));
    game.step()?;
    assert!(!game.alive(character));
    assert_eq!(game.players().count(), 4);
    assert_eq!(game.events::<PlayerLeft>().len(), 3);
    assert_eq!(game.count::<With<Player>>(), 4);
    let digest = game.digest();
    game.rewind(4)?;
    while game.replay_next()? {}
    assert_eq!(game.digest(), digest);
    Ok(())
}

#[test]
fn between_tick_bots_cannot_take_a_reserved_players_seat() -> Result {
    let mut game = Game::new("reserved seats")
        .resource(Buttons::default())
        .scene(|scene: &mut Scene| {
            scene.players().spawn(spawn).control(walk);
            scene.rules(observe);
        })
        .test()?;
    game.join()?;
    game.join()?;
    game.step()?;
    game.events::<PlayerJoined>();

    let person = game.join()?;
    assert_eq!(person.index(), 3);
    game.player(person).press(Steer::JUMP);
    assert_eq!(
        game.run(|mut players: PlayersMut<'_>| players.add_bot())?,
        None
    );
    assert_eq!(game.players().count(), 3);
    assert_eq!(game.events::<PlayerJoined>(), []);

    game.step()?;
    assert_eq!(game.players().status(person), PlayerStatus::Here);
    assert_eq!(game.get::<Player>(game.character(person)?)?, person);
    assert_eq!(
        game.events::<PlayerJoined>(),
        [PlayerJoined { player: person }]
    );
    assert_eq!(
        game.resource::<Buttons>()?.0.map(|button| button.presses),
        [0, 0, 0, 1]
    );
    let digest = game.digest();
    game.rewind(1)?;
    assert!(game.replay_next()?);
    assert_eq!(game.digest(), digest);
    assert_eq!(game.players().status(person), PlayerStatus::Here);
    assert_eq!(game.resource::<Buttons>()?.0[3].presses, 1);
    game.step()?;
    assert_eq!(game.resource::<Buttons>()?.0[3].presses, 0);
    Ok(())
}

#[test]
fn between_tick_bots_use_the_highest_unreserved_free_seat() -> Result {
    let mut game = Game::new("reserved bot seat")
        .scene(|_: &mut Scene| {})
        .test()?;
    let queued = game.add_bot()?;
    let immediate = game
        .run(|mut players: PlayersMut<'_>| players.add_bot())?
        .expect("another seat is free");
    assert_eq!([queued.index(), immediate.index()], [3, 2]);
    assert_eq!(game.players().status(queued), PlayerStatus::Gone);
    assert_eq!(game.players().status(immediate), PlayerStatus::Bot);
    game.step()?;
    assert_eq!(game.players().status(queued), PlayerStatus::Bot);
    assert_eq!(game.players().status(immediate), PlayerStatus::Bot);
    Ok(())
}

fn drive_away(mut inputs: BotInputs<'_, Steer>) {
    if inputs.is_bot(Player::FIRST) {
        inputs.set(
            Player::FIRST,
            Steer {
                walk: Stick::LEFT,
                jump: Button::held(true),
            },
        );
    }
}

#[test]
fn an_away_seat_can_be_driven_as_a_bot_until_the_person_returns() -> Result {
    let mut game = Game::new("away bot")
        .scene(|scene: &mut Scene| {
            scene.rules(drive_away);
            scene
                .players()
                .spawn(spawn)
                .control(walk)
                .when_away(Away::Bot);
        })
        .test()?;
    let entity = game.character(Player::FIRST)?;
    game.steer(Steer::WALK, (1, 0));
    game.step()?;
    game.away(Player::FIRST);
    game.step()?;
    assert_eq!(game.get::<Transform2d>(entity)?.position, Vec2::ZERO);
    game.back(Player::FIRST);
    game.step()?;
    assert_eq!(game.get::<Transform2d>(entity)?.position, vec2(1, 0));
    Ok(())
}

#[test]
fn composed_player_values_follow_joins_departures_and_seat_reuse() -> Result {
    #[derive(Resource, Default)]
    struct Tables(Option<([PerPlayer<u32>; 2],)>);

    let mut game = Game::new("composed player values")
        .resource(Tables(Some(
            ([PerPlayer::default(), PerPlayer::default()],),
        )))
        .scene(|_: &mut Scene| {})
        .test()?;
    let first = game.join()?;
    game.step()?;
    game.run(move |mut tables: ResMut<'_, Tables>| {
        for table in &mut tables.0.as_mut().unwrap().0 {
            assert_eq!(table.get(Player::FIRST), Some(&0));
            *table.get_mut(first).unwrap() = 31;
        }
    })?;

    game.leave(first);
    let second = game.join()?;
    assert_eq!(first.index(), second.index());
    game.step()?;
    let tables = game.resource::<Tables>()?;
    for table in &tables.0.as_ref().unwrap().0 {
        assert_eq!(table.get(first), None);
        assert_eq!(table.departed(first), Some(&31));
        assert_eq!(table.get(second), Some(&0));
    }
    game.step()?;
    for table in &game.resource::<Tables>()?.0.as_ref().unwrap().0 {
        assert_eq!(table.departed(first), None);
    }
    Ok(())
}
