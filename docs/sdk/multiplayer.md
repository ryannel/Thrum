# Play the same game alone or together

Start with a crowd whose rules already work for each player. The game declaration adds a
seat limit and the standard lobby. The arena uses the same registered rules in
solo play and in a match.

```sh
thrum new swarm --template multiplayer
cd swarm
thrum check
thrum run --mac
```

Choose **Play alone** in the lobby. Step out of the crowd with WASD, the arrow keys or a pad's stick.
Somebody else can press **Start** on a second pad and [play at the same screen](together.md).

## Start a match

In a fresh Mac lobby, choose **Host**. The roster shows how many seats are held and the seat limit.
Choose **Copy match ticket** and paste the complete ticket into a message to the other players.
In another Mac lobby, choose **Join** and paste that ticket. If joining
is refused, the lobby explains why and offers **Back**, and **Try again** when that could help. A Chrome player can
open the game with the ticket using the command below. Once the players are seated, the host
presses **Start**.

When testing two development windows from the same project, give the second one a separate
Cargo target directory so each tool can cook its own asset store. Both use the same game sources.

```sh
CARGO_TARGET_DIR=target/peer thrum run --mac
```

You can also open a Mac lobby already hosting.

```sh
thrum run --mac --host
```

To join from the command line, run one of these commands from the same game build. Set `TICKET`
to the entire string printed by the host.

```sh
thrum run --mac --join "$TICKET"
thrum run --web --join "$TICKET"
```

The default host address is local to this Mac. To accept another machine on your network, use
`--bind` with the Mac's reachable address and an available port. A ticket identifies the particular
host and its certificate. It does not publish the game or make a private address reachable.

A host with no window runs the same game too: `thrum serve` prints a ticket the same way, and its
first seated player presses **Start**. [Ship a game and host its matches](ship.md) covers its flags.
For friends who are not on your network, name a match service and share an invite code instead, as
[Invite friends to a match](invites.md) shows.

## One controller

The host commits the admitted input. After the initial world arrives, each peer steps the same
registered rules from that admitted input. Do not send a crowd of moving bodies each frame. Keep the
controller separate from crowd queries. Only the local character needs an immediate response, while
the crowd and other players are shown at a confirmed tick. A controller that reads the rest of the
crowd must be explicitly `.unpredicted()` and will show confirmed movement instead.

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
struct Arena;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS)]
    direction: Stick,
}

fn describe() -> Game {
    Game::new("Swarm")
        .multiplayer(Multiplayer::players(1..=4))
        .lobby(Lobby::standard().starts(Arena))
        .scene(arena)
}

fn arena(scene: &mut Scene<Arena>) {
    scene.players().spawn(hero).control(steer);
}

fn hero(joined: Joined) -> impl Spawn {
    (Transform2d::at(joined.player.index(), 0), Shape2d::triangle(0.85))
}

fn steer(at: &mut Transform2d, walk: &Walk, tick: Tick) {
    at.position += walk.direction * (Num::from(7) * tick.dt());
}
```

In the generated game, `game()` additionally declares its checked `rules` module. Leave the host and
peer rules together in that module so `thrum check` can verify them. Use a match rehearsal to exercise
a late join without needing three windows.

```rust
use thrum::prelude::*;

fn join_late(game: fn() -> Game) -> Result {
    let mut table = TestMatch::new(game)?;
    table.host().start()?;
    table.step_for(seconds(5))?;
    let peer = table.join(Link::delayed(seconds(0.12)))?;
    table.step_for(seconds(2))?;
    let character = table.peer(peer).my_character()?;
    assert!(table.peer(peer).alive(character));
    assert!(table.digests_agree());
    Ok(())
}
```

## Seats and players

A match has up to four seats, numbered from zero, and the seat limit comes from `Multiplayer::players`.
A `Player` is one stay in a seat: when someone leaves and another person sits down, the newcomer is a new
`Player`, even in the same seat, so nothing meant for the first person reaches the second.
`player.index()` is the seat's number. Solo play is a match of one, with `Player::FIRST` in seat zero.

A rule or frame function reads the seats with `Players`. Each player's character carries its `Player` as
a component, so a query can find whose character is whose.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Hero {
    hits: u32,
}

fn hud(mut ui: Ui<'_>, players: Players<'_>, heroes: Query<'_, (&Player, &Hero)>) {
    ui.top_left(|ui| {
        ui.text(format!("{} players", players.count()));
        for player in players.iter() {
            let state = match players.status(player) {
                PlayerStatus::Here => "here",
                PlayerStatus::Away { .. } => "away",
                PlayerStatus::Bot => "bot",
                PlayerStatus::Gone => "gone",
            };
            let name = players.name(player);
            ui.text(format!("{} {} ({state})", player.index() + 1, name.as_str()));
        }
        for (player, hero) in &heroes {
            ui.text(format!("Seat {} hits {}", player.index() + 1, hero.hits));
        }
    });
}
```

Notice:

- `PlayerStatus` is `Here` for a person playing, `Away { since }` while a dropped person's seat is held,
  `Bot` for a seat a rule plays, and `Gone` once a stay has ended.
- `players.host()` is the host's player, and `players.character(player)` the entity it controls now.
- `players.name(player)` is a short `Text` of up to 24 bytes; read it with `as_str()`.

A rule changes the roster through `PlayersMut`: `add_bot` and `remove_bot` seat and unseat a bot
(see [Read the player's controls](input.md)), `respawn` asks the scene's spawn for a fresh character, and
`possess` hands a player an entity no one controls, such as a vehicle.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Health(u32);

#[derive(Component)]
struct Car;

fn fallen(heroes: Query<'_, (&Player, &Health)>, mut players: PlayersMut<'_>) {
    let down: Vec<Player> =
        heroes.iter().filter(|(_, health)| health.0 == 0).map(|(player, _)| *player).collect();
    for player in down {
        players.respawn(player);
    }
}

fn board(cars: Query<'_, Entity, With<Car>>, mut players: PlayersMut<'_>) {
    if let Some(car) = cars.iter().next() {
        let _boarded = players.possess(players.host(), car);
    }
}
```

## Describe each player's character

`scene.players()` returns a `PlayerLine`, which describes what each player gets in this scene. Every line
can say four things:

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
struct Arena;

#[derive(Phase)]
enum Round {
    Countdown,
    Fight,
}

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS)]
    direction: Stick,
}

fn arena(scene: &mut Scene<Arena>) {
    scene.phases(Round::Countdown);
    scene.phase(Round::Countdown).lasts(seconds(3)).then(Round::Fight);
    scene
        .players()
        .spawn(hero)
        .control(steer)
        .during(Round::Fight)
        .when_away(Away::Remove);
}

fn hero(joined: Joined) -> impl Spawn {
    (Transform2d::at(joined.player.index() * 2, 0), Shape2d::circle(0.5))
}

fn steer(at: &mut Transform2d, walk: &Walk, tick: Tick) {
    at.position += walk.direction * (Num::from(6) * tick.dt());
}
```

Notice:

- `spawn` takes a prefab or a function of `Joined` that returns the character. It runs for each player
  already seated when the scene starts and for each one who joins later.
- `control` names the control function run once for each character, in seat order. Its parameters are
  the character's own components and the player's actions.
- `during` limits the control function to one phase; here no one moves during the countdown.
- `when_away` says what happens to the character of a player whose connection dropped: `Away::Idle`
  (the default) keeps it standing with no input, `Away::Remove` takes it out until the player is back,
  and `Away::Bot` lets a rule drive it through `BotInputs`.
- `unpredicted` (taught above) shows a control function's result only once it is confirmed.

## React when players come and go

The roster changes between ticks, and rules hear of each change as an event: `PlayerJoined`,
`PlayerLeft` (with the name the player used), `PlayerAway`, `PlayerBack`, and `CharacterSpawned` each
time the scene's spawn gives a player a character.

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
struct Log {
    joined: u32,
    left: u32,
    away: u32,
}

#[derive(Component)]
struct Shield(u32);

fn arena(scene: &mut Scene) {
    scene.resource(Log::default());
    scene.rules((roster_log, shield_newcomers));
}

fn roster_log(
    joined: Events<'_, PlayerJoined>,
    left: Events<'_, PlayerLeft>,
    away: Events<'_, PlayerAway>,
    back: Events<'_, PlayerBack>,
    mut log: ResMut<'_, Log>,
) {
    log.joined += joined.read().count() as u32;
    log.left += left.read().count() as u32;
    log.away += away.read().count() as u32;
    log.away -= (back.read().count() as u32).min(log.away);
}

fn shield_newcomers(spawned: Events<'_, CharacterSpawned>, mut shields: Query<'_, &mut Shield>) {
    for event in spawned.read() {
        if let Some(shield) = shields.get_mut(event.character) {
            shield.0 = 3;
        }
    }
}
```

A dropped player is away, not gone. Their seat is held for the match's grace, 30 seconds unless the game
sets `Multiplayer::grace`, and a return inside it is a `PlayerBack` with the same player and character.
After the grace the stay ends with `PlayerLeft`. The longest grace is 65,535 ticks, about 18 minutes at 60
ticks a second, and `thrum check` refuses a longer one.

A player who chooses to leave gives the seat back at once. When the host leaves or quits, the match ends, and
the lobby of every other player says so.

## Keep a value for each player

A `PerPlayer<T>` resource keeps one value per seated player and follows the roster by itself: a joining
player starts with `T::default()`, and a leaving player's value stays readable through `departed` for the
tick they leave.

```rust
use thrum::prelude::*;

fn arena(scene: &mut Scene) {
    scene.resource(PerPlayer::<u32>::default());
    scene.rules(score_gems);
}

#[derive(Event)]
struct Collected {
    by: Player,
}

fn score_gems(gems: Events<'_, Collected>, mut scores: ResMut<'_, PerPlayer<u32>>) {
    for gem in gems.read() {
        if let Some(score) = scores.get_mut(gem.by) {
            *score += 1;
        }
    }
}

fn leader(scores: &PerPlayer<u32>) -> Option<Player> {
    scores.iter().max_by_key(|(_, score)| **score).map(|(player, _)| player)
}
```

## Choose what the lobby offers

`Lobby::standard()` makes a `StandardLobby`, the lobby scene the game opens in. It offers **Play alone**,
**Host** and **Join**, then shows the seats and **Start**. Its options say what starting means:

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
struct Arena {
    hard: bool,
}

#[derive(Resource, Default)]
struct Setup {
    hard: bool,
}

#[derive(Save)]
struct Journey {
    wave: u16,
}

fn describe() -> Game {
    Game::new("Swarm")
        .multiplayer(Multiplayer::players(1..=4))
        .lobby(
            Lobby::standard()
                .ready_up()
                .host_panel(difficulty)
                .starts_with(from_setup)
                .continues::<Journey>(Slot::AUTO),
        )
        .scene(|_: &mut Scene<Arena>| {})
}

fn difficulty(ui: &mut Ui<'_>, setup: &mut Setup) {
    let label = if setup.hard { "Hard" } else { "Normal" };
    if ui.button(label).clicked() {
        setup.hard = !setup.hard;
    }
}

fn from_setup(setup: &Setup) -> Arena {
    Arena { hard: setup.hard }
}
```

Notice:

- `starts(scene)` names the scene **Start** enters; `starts_with` chooses it from the host's setup.
- `host_panel` draws a panel only the host can change. Each change reaches every player in order, so all
  of them start the same scene.
- `ready_up` adds **Ready** and **Not ready**, and the roster shows who is ready.
- `continues::<T>(slot)` offers **Continue** when the host's slot holds a compatible save;
  `continues_with` picks the scene from it. [Save progress and replays](saves.md) covers saves.

## Host and join from your own screen

You can draw your own match buttons. A frame function asks for `Session` and reads its `SessionState`:
`Alone`, `Hosting` (with the ticket and invite to share, and the number of seats held), `Joining` (with
a line of progress), `Playing`, or `Closed` (with a reason to show the player).

```rust
use thrum::prelude::*;

fn match_menu(mut ui: Ui<'_>, mut session: Session<'_>) {
    if let Some(ticket) = session.dropped_ticket() {
        session.join(ticket);
    }
    ui.right(|ui| match session.state().clone() {
        SessionState::Alone => {
            if session.can_host() && ui.button("Host a match").clicked() {
                session.host();
            }
        }
        SessionState::Hosting { ticket, players, .. } => {
            ui.text(format!("{players} seated"));
            if let Some(ticket) = ticket {
                ui.text(ticket);
            }
        }
        SessionState::Joining { progress } => {
            ui.text(progress);
        }
        SessionState::Playing => {
            if ui.button("Leave").clicked() {
                session.leave();
            }
        }
        SessionState::Closed { reason } => {
            ui.text(reason);
            if ui.button("Back").clicked() {
                session.leave();
            }
        }
    });
}
```

Notice:

- `can_host` is true on the Mac, which can host itself, and anywhere the game names a match service.
- `join` takes a full ticket, or an invite code or link when the game names a service.
  `dropped_ticket` is text the player pasted or a link they opened.
- `leave` returns to solo play as it was before the match, with the [progress](saves.md#keep-a-players-progress)
  the player made in the match.

## Let players pause a match

A match keeps running by default, even behind one player's menu, since pausing stops everyone. Allow it
with `Multiplayer::pause`: `Pausing::Host` lets the host's player pause when the host has a window, and
`Pausing::Anyone` lets any player pause. `Pausing::Nobody` is the default.

```rust
use thrum::prelude::*;

fn describe() -> Game {
    Game::new("Co-op")
        .multiplayer(Multiplayer::players(1..=4).pause(Pausing::Anyone))
        .scene(|scene: &mut Scene| {
            scene.each_frame(menu);
        })
}

fn menu(mut ui: Ui<'_>, pause: Pause<'_>) {
    if pause.is_on() && let Some(player) = pause.by() {
        ui.text(format!("Paused by player {}", player.index() + 1));
    }
}
```

A pausing modal or `Pause::on` asks for the pause as in solo play. In a match the host admits it only from
a player the game allows. The pause setting is part of the game's rules, so two builds that differ in
it do not play together.

- **A match stays paused until the last pausing modal closes.** Each player whose pausing modal is open
  holds the pause, so when every player picks from a hand of cards, the match plays on once the last
  has picked. A player who is away or has left holds nothing; if they come back with the modal still
  open, it holds again.
- **`Pause::on()` is a switch.** Any player who may pause can turn it off with `Pause::off()`, whoever
  turned it on. Turning it off ends no player's pausing modal: the match stays paused until the last
  one closes. `TestGame::pause` and `TestGame::unpause` work the same switch.
- `pause.is_on()` is true while the switch is on or any modal holds. `pause.by()` is who turned the
  switch on, or else the player whose modal has held longest, so a player who has picked can be shown
  who the match is waiting for.
- **A modal shown because the game is paused must not be `.pausing()`.** It would hold the pause it
  shows, on every screen, and the match could never resume. Keep whether your pause menu is open in a
  `Screen<bool>`, as [the interface chapter's](interface.md#make-a-menu-of-your-own) does, or show an ordinary
  modal while `pause.is_on()`.

## What rules may not use

Every machine in a match steps the same rules from the same input, and the host compares their worlds.
That only works if a rule's result depends on nothing but its inputs. `thrum check` builds the rules
module with the portable rules profile and refuses, with the line and a suggestion, a rule that uses:

- `f32` or `f64` arithmetic or their methods, such as `sqrt` or `sin`. Use `Num`, `Vec2` and `Angle`
  ([Numbers, time and space](numbers.md));
- `HashMap`, `HashSet`, `BinaryHeap` or `RandomState`, whose order differs between runs. Use
  `BTreeMap`, `BTreeSet` or a sorted list;
- atomics, `Mutex`, `RwLock`, `Condvar`, `Once`, `OnceLock` or `LazyLock`, a `static mut`, or
  `thread_local!`: state outside the world that a rewind or another machine cannot see. Keep changing
  state in components and resources;
- `unsafe` blocks or functions;
- the clock (`Instant`, `SystemTime`), threads, files, sockets, processes, standard input or environment
  variables. Use the tick for time and pass outside data in as rule input;
- build choices and lint switches: `#[cfg]`, `#[cfg_attr]`, `cfg!`, `#[path]`, `#[allow]`,
  `#[expect]`, `include!`, `include_str!`, `include_bytes!`, `env!` and `option_env!`. The same rule
  source must run on every target.

Frame functions, menus and drawing are outside the rules and may use any Rust.

## Test a match

`TestMatch` runs a host and its peers in one test, over simulated links and simulated time.
`TestMatch::new(game)` starts it with no fixtures; `TestMatch::setup(game)` returns a `TestMatchSetup` to
give the host a seed, a first scene, saves or content first. `join` connects a new peer and returns its
`Peer`.

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
struct Arena;

fn drop_and_return(game: fn() -> Game) -> Result {
    let mut table = TestMatch::setup(game).seed(7).in_scene(Arena).start_match()?;
    let peer = table.join(Link::delayed(seconds(0.05)))?;
    table.step_for(seconds(1))?;
    let player = table.peer(peer).my_player()?;
    let hero = table.peer(peer).my_character()?;

    table.disconnect(peer);
    table.step_for(seconds(1))?;
    assert!(matches!(table.host().players().status(player), PlayerStatus::Away { .. }));

    table.reconnect(peer)?;
    table.step_for(seconds(1))?;
    assert_eq!(table.peer(peer).my_character()?, hero);
    assert!(table.digests_agree());
    Ok(())
}
```

`digests_agree` compares every connected world. `table.set`, `table.spawn`, `table.set_resource` and
`table.run` change every machine between the same two ticks.

Rules that only need a roster are quicker to test in a solo game, whose `join`, `add_bot`, `away`,
`back` and `leave` change the roster at the next tick:

```rust
use thrum::prelude::*;

fn roster_events(game: fn() -> Game) -> Result {
    let mut game = game().test()?;
    let friend = game.join()?;
    game.step()?;
    assert_eq!(game.events::<PlayerJoined>(), [PlayerJoined { player: friend }]);
    game.away(friend);
    game.step()?;
    assert!(matches!(game.players().status(friend), PlayerStatus::Away { .. }));
    Ok(())
}
```

### Check what each screen shows

A peer shows its own character where its player's input has already taken it, before the host confirms
the move, and everyone else where the host last confirmed them. `TestGame::shown` reads the pose a screen
would draw, as a `Pose2d`, the `MatchPose` for 2D games, with `position`, `turn` and `scale` in drawing
units.

```rust
use thrum::prelude::*;

fn predicted(table: &mut TestMatch, peer: Peer) -> Result {
    let hero = table.peer(peer).my_character()?;
    let shown: Pose2d = table.peer(peer).shown(hero)?;
    let confirmed = table.host().get::<Transform2d>(hero)?;
    println!("drawn at {:?}, confirmed near x = {}", shown.position, confirmed.position.x.to_i32());
    Ok(())
}
```

[Play together at one screen](together.md)
