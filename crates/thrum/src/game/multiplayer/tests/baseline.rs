use crate::game::multiplayer::tests::fixture_game;
use thrum_core::{
    WorldEpoch,
    profile::StateBytes,
    sim::{InputFrame, RuleSetIdentity},
};
use thrum_network::session::{Client, ClientState, Controls, RosterEvents, SLOTS, Settings, World};
use thrum_transport::{
    Profile,
    memory::{Conditioner, Memory},
};

use super::super::world::{MatchWorld, Role};
use crate::{input::frame::session::Sample, prelude::*};

const IDENTITY: RuleSetIdentity = RuleSetIdentity([19; 32]);
const WALL: Layer = Layer::new("world");

#[derive(Resource, Default)]
struct Age(u32);

#[derive(Command)]
struct SetAge(u32);

fn commanded(mut commands: Commands<'_, SetAge>, mut age: ResMut<'_, Age>) {
    for (_, value) in commands.read() {
        age.0 = value.0;
    }
}

#[derive(Component)]
pub(super) struct Hero {
    pub(super) health: u32,
}

#[derive(Settings)]
pub(super) struct Feel {
    #[slider(0.0..=10.0, default = 1.0)]
    pub(super) speed: Num,
}

#[derive(Content)]
struct Terrain {
    tiles: Tilemap,
}

#[derive(Actions)]
struct Flight {
    #[bind(Key::Space)]
    fire: Button,
    #[bind(Keys::WASD)]
    walk: Stick,
}

fn hop(at: &mut Transform2d, input: &Flight, level: Level2d<'_>) {
    if input.fire.pressed {
        at.position.y += Num::ONE;
    }
    let step = input.walk * num(0.25);
    if step != Vec2::ZERO {
        at.position = level
            .move_shape(at.position, &Collider2d::circle(0.25), step)
            .on(WALL)
            .position;
    }
}

fn tick(
    mut age: ResMut<'_, Age>,
    mut level: LevelMut2d<'_>,
    mut offers: Offers<'_, u8>,
    terrain: Content<'_, Terrain>,
) {
    age.0 += 1;
    if age.0 == 3 {
        level
            .load(&terrain.get(test_id("arena")).tiles)
            .drawn_with("snow");
        level.add_rect(Rect::new(vec2(7, 0), vec2(8, 2)), WALL);
        offers.open(Offer::to(Player::FIRST).choices([1, 2]));
    }
}

fn character(joined: Joined) -> impl Spawn {
    (
        Transform2d::at(joined.player.index(), 1),
        Hero { health: 80 },
    )
}

fn game() -> Game {
    tiled(Tileset::new("cobble").solid('#', WALL).draws('#', "wall"))
}

fn tiled(tiles: Tileset) -> Game {
    let mut game = Game::new("Match baseline")
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=4))
        .component::<Hero>()
        .resource(Age::default())
        .settings::<Feel>()
        .scene(move |scene: &mut Scene| {
            scene.tiles(tiles);
            scene.players().spawn(character).control(hop);
            scene.rules((tick, commanded));
        });
    game.description.fixtures.push(crate::content::Fixture::of(
        "arena".into(),
        Terrain {
            tiles: Tilemap::from_rows(["#"]),
        },
    ));
    game
}

pub(super) fn world(role: Role) -> MatchWorld {
    MatchWorld::new(
        game().test().unwrap(),
        IDENTITY,
        Settings::default().image_limit as usize,
        role,
    )
}

#[test]
fn a_test_match_late_join_steers_into_the_host_wall_and_draws_the_selected_tile() {
    use super::super::{Link, TestMatch};

    let mut table = TestMatch::new(|| fixture_game(game())).unwrap();
    table.step_for(seconds(0.25)).unwrap();
    let peer = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.6)).unwrap();
    let hero = table.peer(peer).my_character().unwrap();
    let player = table.peer(peer).my_player().unwrap();
    table.peer(peer).steer(Flight::WALK, vec2(1, 0));
    table.step_for(seconds(1)).unwrap();
    table.peer(peer).steer(Flight::WALK, Vec2::ZERO);
    table.step_for(seconds(0.5)).unwrap();
    let blocked = table.peer(peer).get::<Transform2d>(hero).unwrap().position;
    assert!(blocked.x > 6 && blocked.x < 7, "{blocked:?}");
    assert_eq!(blocked.y, 1);
    assert_eq!(table.host().character(player).unwrap(), hero);
    assert_eq!(
        table.host().get::<Transform2d>(hero).unwrap().position,
        blocked
    );
    assert_eq!(table.peer(peer).get::<Hero>(hero).unwrap().health, 80);
    assert_tile_submission(table.peer(peer));
    assert!(table.digests_agree());
    println!(
        "TestMatch guest stopped at {blocked:?} and selected snow/wall at a common confirmed endpoint"
    );
}

#[test]
fn the_baseline_is_atomic_and_restores_the_wall_offer_roster_and_digest() {
    let mut authority = world(Role::Listen);
    authority.game.step_ticks(11).unwrap();
    authority.game.pause();
    authority.game.step().unwrap();
    assert_eq!(authority.game.send(SetAge(91)), Delivery::Queued);
    authority.game.step().unwrap();
    let tick = authority.tick();
    let mut image = StateBytes::new(authority.limit);
    authority.image(&mut image).unwrap();
    let bytes = image.into_bytes().unwrap();

    let mut peer = world(Role::Replica {
        windowed_host: true,
    });
    peer.game.screen.set_value("replica-only screen state");
    let before = peer.digest();
    assert!(peer.restore(tick - 1, &bytes).is_err());
    assert!(peer.restore(tick, &bytes[..bytes.len() - 1]).is_err());
    peer.identity = RuleSetIdentity([20; 32]);
    assert!(peer.restore(tick, &bytes).is_err());
    assert_eq!(peer.tick(), 0);
    assert_eq!(peer.digest(), before);
    peer.identity = IDENTITY;
    peer.restore(tick, &bytes).unwrap();

    assert_eq!(peer.tick(), tick);
    assert_eq!(
        peer.game.screen.value::<&str>(),
        Some("replica-only screen state")
    );
    assert_eq!(peer.game.resource::<Age>().unwrap(), Age(11));
    assert_eq!(
        peer.game.level2d().bounds(),
        authority.game.level2d().bounds()
    );
    assert_eq!(
        peer.game.offer::<u8>(Player::FIRST).unwrap().choices(),
        [1, 2]
    );
    assert_eq!(peer.game.level2d().solid_at(vec2(7.5, 1)), Some(WALL));
    assert_eq!(peer.game.level2d().solid_at(vec2(0.5, 0.5)), Some(WALL));
    let hit = peer
        .game
        .level2d()
        .sweep_circle(vec2(6, 1), vec2(9, 1), num(0.25));
    assert!(hit.first_hit().is_some());
    assert_tile_submission(&peer.game);
    println!(
        "Restored wall hit and snow/wall submission at confirmed tick {tick}, digest {:016x}",
        peer.digest()
    );
    assert_eq!(peer.digest(), authority.digest());
    authority.game.unpause();
    peer.game.unpause();
    authority.game.step().unwrap();
    peer.game.step().unwrap();
    assert_eq!(peer.game.resource::<Age>().unwrap(), Age(91));
    assert_eq!(peer.digest(), authority.digest());
}

fn assert_tile_submission(game: &crate::TestGame) {
    let tiles = game.authority.program.level(0).0;
    let mut submissions = Vec::new();
    for (_, draw) in game.authority.state.level.drawn_layers(tiles) {
        draw.visit(
            tiles,
            &game.authority.program.content,
            |sheet, tile, at, _, _| {
                submissions.push((sheet.to_owned(), tile.to_owned(), at));
            },
        );
    }
    assert_eq!(
        submissions,
        [("snow".into(), "wall".into(), vec2(0.5, 0.5))]
    );
}

struct FaultOnce {
    inner: MatchWorld,
    at: Option<u64>,
}

impl World for FaultOnce {
    type Action = Sample;
    type Error = Error;

    fn tick(&self) -> u64 {
        self.inner.tick()
    }
    fn identity(&self) -> RuleSetIdentity {
        self.inner.identity()
    }
    fn digest(&self) -> u64 {
        self.inner.digest()
    }
    fn image(&self, out: &mut StateBytes) -> Result {
        self.inner.image(out)
    }
    fn restore(&mut self, tick: u64, bytes: &[u8]) -> Result {
        self.inner.restore(tick, bytes)
    }

    fn step(&mut self, frames: &[InputFrame<Sample>; SLOTS], events: RosterEvents) -> Result {
        self.inner.step(frames, events)?;
        if self.at == Some(self.tick()) {
            self.at = None;
            self.inner.game.set_resource(Age(40_000))?;
        }
        Ok(())
    }
}

#[test]
fn a_real_session_late_join_installs_the_sdk_world_and_repairs_divergence() {
    let settings = Settings {
        digest_interval: 4,
        ..Settings::default()
    };
    let period = u64::from(settings.tick_us);
    let mut host = world(Role::Listen).host(settings, [1; 16], 0).unwrap();
    host.start(0);
    for now in 1..=16 {
        host.advance(now * period, now);
    }
    let mut memory = Memory::new(Profile::default(), Conditioner::default()).unwrap();
    memory.advance(16 * period / 1_000);
    let [peer, authority] = memory.connect().unwrap();
    host.connect(authority, 16 * period).unwrap();
    let replica = world(Role::Replica {
        windowed_host: true,
    });
    let wire = replica.wire();
    let mut client = Client::adaptive(
        FaultOnce {
            inner: replica,
            at: Some(50),
        },
        wire,
        peer,
        16 * period,
    );
    let mut saw_baseline = false;
    let mut saw_fault = false;
    let mut compared_after = false;
    let mut history = std::collections::BTreeMap::new();
    for step in 17..=180 {
        let now = step * period;
        memory.advance(now / 1_000);
        host.advance(now, step);
        history.insert(host.world().tick(), host.world().digest());
        while host.take_divergence().is_some() {
            saw_fault = true;
        }
        memory.advance(now / 1_000);
        client.advance(now, |_| Controls::axes([0.0; 3])).unwrap();
        let world = &client.world().inner;
        if world.epoch() != WorldEpoch(0) && !saw_baseline {
            assert!(world.tick() >= 16);
            assert_eq!(world.game.level2d().bounds().max.x, 8);
            saw_baseline = true;
        }
        if saw_fault && world.epoch().0 >= 2 && matches!(client.state(), ClientState::Playing) {
            assert_eq!(history.get(&world.tick()), Some(&world.digest()));
            compared_after = true;
            break;
        }
    }
    assert!(
        saw_baseline && saw_fault && compared_after,
        "baseline={saw_baseline} fault={saw_fault} compared={compared_after} host={}/{} client={}/{:?} epochs={}",
        host.world().tick(),
        host.roster().occupied,
        client.world().tick(),
        client.state(),
        client.world().inner.epoch().0
    );
    let world = &client.world().inner;
    assert_eq!(world.game.players().count(), 2);
    for player in world.game.players().iter() {
        let entity = world.game.character(player).unwrap();
        assert_eq!(world.game.get::<Hero>(entity).unwrap().health, 80);
        assert_eq!(
            world.game.get::<Transform2d>(entity).unwrap().position,
            vec2(player.index(), 1)
        );
    }
    println!(
        "Late join installed two heroes and repaired divergence at confirmed tick {}, digest {:016x}",
        world.tick(),
        world.digest()
    );
}

#[test]
fn the_session_refuses_a_different_identity_before_installing_a_baseline() {
    fn count(mut age: ResMut<'_, Age>) {
        age.0 += 1;
    }

    fn scheduled(interval: Seconds) -> Game {
        Game::new("Cadence")
            .add(crate::RulesModule::declared(
                module_path!(),
                module_path!(),
                Some("cadence-rehearsal"),
                None,
                (None, None, "cadence-rehearsal", None),
            ))
            .resource(Age::default())
            .multiplayer(Multiplayer::players(1..=2))
            .scene(move |scene: &mut Scene| {
                scene.rules(count.every(interval));
            })
    }

    assert_rule_set_refused(scheduled(seconds(1)), scheduled(seconds(2)));
    println!("SESSION refused the same callback at a different cadence before play");
}

#[test]
fn hello_compares_effective_rule_phases() {
    #[derive(Phase, Copy)]
    enum Stage {
        Active,
        Waiting,
    }

    fn count(mut age: ResMut<'_, Age>) {
        age.0 += 1;
    }

    fn scheduled(stage: Stage, stacked: bool) -> Game {
        fixture_game(
            Game::new("Phases")
                .resource(Age::default())
                .multiplayer(Multiplayer::players(1..=2))
                .scene(move |scene: &mut Scene| {
                    scene.phases(Stage::Active);
                    scene.phase(Stage::Waiting);
                    if stacked {
                        scene.rules(count.during((Stage::Waiting, Stage::Active)).during(stage));
                    } else {
                        scene.rules(count.during(stage));
                    }
                }),
        )
    }
    let active = scheduled(Stage::Active, false);
    let stacked = scheduled(Stage::Active, true);
    assert_eq!(declared_identity(&active), declared_identity(&stacked));
    assert_rule_set_refused(active, scheduled(Stage::Waiting, false));
    println!("SESSION refused the same callback in a different phase before play");
}

#[test]
fn hello_compares_the_tilesets_gameplay_glyph_recipe() {
    use crate::__derive::Declaration;
    static LAMP: Declaration =
        Declaration::new("match test lamp", module_path!(), "LAMP", <()>::SCHEMA_ID);
    static COIN: Declaration =
        Declaration::new("match test coin", module_path!(), "COIN", <()>::SCHEMA_ID);
    let lamp = Prefab::<()>::__declared(&LAMP);
    let coin = Prefab::<()>::__declared(&COIN);

    let base = || Tileset::new("cobble").draws('#', "wall");
    let host = || fixture_game(tiled(base().solid('#', WALL)));
    let cosmetic = fixture_game(tiled(
        Tileset::new("snow").draws('#', "ice").solid('#', WALL),
    ));
    assert_eq!(declared_identity(&host()), declared_identity(&cosmetic));
    for different in [
        base(),
        base().one_way('#', WALL),
        base().solid('#', Layer::new("other")),
        base().solid('#', WALL).tile_size(2),
        base().solid('#', WALL).marks('#', Mark::new("start")),
    ] {
        assert_rule_set_refused(host(), fixture_game(tiled(different)));
    }
    let spawning = |prefab| fixture_game(tiled(base().solid('#', WALL).spawns('#', prefab)));
    assert_ne!(
        declared_identity(&spawning(lamp)),
        declared_identity(&spawning(coin)),
        "two prefabs reached through the same glyph callback must have different identities"
    );
    println!(
        "SESSION refused absent collision, one-way, layer, tile size and mark changes before play"
    );
}

#[test]
fn hello_compares_scene_rules_outside_the_main_callback_list() {
    #[derive(Scene)]
    struct Finished;

    fn configured(away: Away, limit: usize, early: bool, accepts: bool, cell: u32) -> Game {
        fn entered(mut age: ResMut<'_, Age>) {
            age.0 += 1;
        }
        fixture_game(
            Game::new("Scene registration")
                .multiplayer(Multiplayer::players(1..=2))
                .component::<Hero>()
                .resource(Age::default())
                .scene(move |scene: &mut Scene| {
                    if early {
                        scene.players().spawn(character).when_away(away);
                    }
                    scene.on_enter(entered);
                    if !early {
                        scene.players().spawn(character).when_away(away);
                    }
                    if accepts {
                        scene.accepts::<Finished>();
                    }
                    scene.level_shapes(limit);
                    scene.space2d(Space2d::cells(cell));
                })
                .scene(|_: &mut Scene<Finished>| {}),
        )
    }

    for different in [
        configured(Away::Remove, 256, false, false, 4),
        configured(Away::Idle, 8, false, false, 4),
        configured(Away::Idle, 256, true, false, 4),
        configured(Away::Idle, 256, false, true, 4),
        configured(Away::Idle, 256, false, false, 8),
    ] {
        assert_rule_set_refused(configured(Away::Idle, 256, false, false, 4), different);
    }
    println!(
        "SESSION refused away behavior, level capacity, spawn order, scene requests and space changes before play"
    );
}

fn declared_identity(game: &Game) -> RuleSetIdentity {
    super::super::identity::describe(game)
        .unwrap()
        .finish(
            &crate::prefab::Catalog::default(),
            &crate::content::Catalog::default(),
        )
        .unwrap()
}

pub(in crate::game::multiplayer) fn assert_rule_set_refused(host_game: Game, guest_game: Game) {
    let settings = Settings::default();
    let period = u64::from(settings.tick_us);
    let make_world = |declaration: Game, role| {
        let game = declaration.test().unwrap();
        let identity = game.match_identity().unwrap();
        MatchWorld::new(game, identity, settings.image_limit as usize, role)
    };
    let mut host = make_world(host_game, Role::Listen)
        .host(settings, [3; 16], 0)
        .unwrap();
    let mut memory = Memory::new(Profile::default(), Conditioner::default()).unwrap();
    let [peer, authority] = memory.connect().unwrap();
    host.connect(authority, 0).unwrap();
    let foreign = make_world(
        guest_game,
        Role::Replica {
            windowed_host: true,
        },
    );
    let mut client = super::client(foreign, peer, 0);
    host.start(0);
    for step in 1..=90 {
        let now = step * period;
        memory.advance(now / 1_000);
        host.advance(now, step);
        client.advance(now, |_| Controls::axes([0.0; 3])).unwrap();
        if matches!(client.state(), ClientState::Refused(_)) {
            break;
        }
    }
    assert!(matches!(
        client.state(),
        ClientState::Refused(thrum_network::session::Refusal::RuleSet)
    ));
    assert_eq!(client.world().epoch(), WorldEpoch(0));
    assert_eq!(client.world().tick(), 0);
    assert_eq!(host.world().game.players().count(), 1);
}

#[test]
fn a_reliable_command_reaches_the_committed_world_once_over_a_conditioned_link() {
    let settings = Settings::default();
    let period = u64::from(settings.tick_us);
    let mut host = world(Role::Listen).host(settings, [31; 16], 0).unwrap();
    let mut memory = Memory::new(Profile::default(), Conditioner::default()).unwrap();
    let [peer, authority] = memory.connect().unwrap();
    host.connect(authority, 0).unwrap();
    let mut client = super::client(
        world(Role::Replica {
            windowed_host: true,
        }),
        peer,
        0,
    );
    let mut command_id = None;
    let mut committed = None;
    let mut receipt = None;
    let mut digests = std::collections::BTreeMap::new();
    host.start(0);
    for tick in 1..=140 {
        let now = tick * period;
        memory.advance(now / 1_000);
        host.advance(now, tick);
        let endpoint = host.world().tick();
        let age = host.world().game.resource::<Age>().unwrap().0;
        if age >= 300 {
            let admitted = *committed.get_or_insert(endpoint);
            assert_eq!(u64::from(age), 300 + endpoint - admitted);
        }
        digests.insert(endpoint, host.world().digest());
        memory.advance(now / 1_000);
        client.advance(now, |_| Controls::axes([0.0; 3])).unwrap();
        if client.state() == &ClientState::Playing && command_id.is_none() {
            let game = &client.world().game;
            // Only the payload travels. The receiving world names the
            // sender using the sending slot and its committed stay.
            let message = crate::input::command::Message::new(Player::FIRST, SetAge(300)).unwrap();
            let action = Sample::command(&message, &game.authority.program).unwrap();
            command_id = Some(client.command(&action).unwrap());
        }
        while let Some(result) = client.result() {
            use thrum_network::session::{Disposition, Input};
            if let (Input::Command(sequence), Disposition::Committed(at)) =
                (result.input, result.disposition)
            {
                assert_eq!(Some(sequence), command_id);
                assert!(receipt.replace(at).is_none());
            }
        }
    }
    assert!(receipt.is_some());
    assert_eq!(receipt, committed);
    client.settle();
    let guest = client.world();
    let at = guest.tick();
    assert_eq!(digests.get(&at), Some(&guest.digest()));
    assert_eq!(
        u64::from(guest.game.resource::<Age>().unwrap().0),
        300 + at - receipt.unwrap()
    );
    println!(
        "ordered command committed once at {receipt:?}, guest confirmed {at} with digest {:016x}",
        guest.digest()
    );
}

#[derive(Component)]
struct Enemy(u16);

fn crowded() -> Game {
    game().component::<Enemy>().max_entities(1_024)
}

fn gameplay_bytes(enemies: u16) -> ([u64; 2], [u64; 2]) {
    let settings = Settings::default();
    let period = u64::from(settings.tick_us);
    let mut authority = crowded().test().unwrap();
    authority
        .run(move |mut entities: Entities<'_>| {
            for id in 0..enemies {
                entities.spawn((Enemy(id), Transform2d::at(u32::from(id), 20)));
            }
        })
        .unwrap();
    let world = |game, role| MatchWorld::new(game, IDENTITY, settings.image_limit as usize, role);

    let mut host = world(authority, Role::Listen)
        .host(settings, [5; 16], 0)
        .unwrap();
    let mut memory = Memory::new(
        Profile::default(),
        Conditioner {
            delay_ms: 2,
            jitter_ms: 0,
            loss_ppm: 0,
            ..Conditioner::default()
        },
    )
    .unwrap();
    let [peer, authority] = memory.connect().unwrap();
    host.connect(authority.clone(), 0).unwrap();
    let mut client = super::client(
        world(
            crowded().test().unwrap(),
            Role::Replica {
                windowed_host: true,
            },
        ),
        peer.clone(),
        0,
    );
    host.start(0);

    let mut starting = None;
    let mut ending = None;
    for step in 1..=240 {
        let now = step * period;
        let ms = now / 1_000;
        memory.advance(ms);
        host.advance(now, step);
        client.advance(now, |_| Controls::axes([0.0; 3])).unwrap();
        if matches!(step, 120 | 240) {
            assert!(matches!(client.state(), ClientState::Playing));
            assert_eq!(
                client.world().game.count::<With<Enemy>>(),
                u32::from(enemies)
            );
            let counts = [authority.counters(ms), peer.counters(ms)]
                .map(|report| report.lanes.map(|lane| lane.sent_bytes));
            if step == 120 {
                starting = Some(counts);
            } else {
                ending = Some(counts);
            }
        }
        assert!(host.take_divergence().is_none());
    }
    let [home, guest] = ending.unwrap();
    let [home_start, guest_start] = starting.unwrap();
    (
        std::array::from_fn(|lane| home[lane] - home_start[lane]),
        std::array::from_fn(|lane| guest[lane] - guest_start[lane]),
    )
}

#[test]
fn post_baseline_traffic_does_not_scale_with_700_extra_enemies() {
    let empty = gameplay_bytes(0);
    let crowded = gameplay_bytes(700);
    assert!(
        empty.0[1] > 0 && empty.1[1] > 0,
        "the route must have carried gameplay"
    );
    assert_eq!(empty, crowded);
    println!("Gameplay traffic for 0 and 700 enemies: {empty:?} on each run");
}
