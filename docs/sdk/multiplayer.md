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

To test a match alone, run `thrum run --mac` in two terminals of the same project.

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

## What answers at once

Every machine in a match holds the whole world and steps the same registered rules from the same input, which the host
admits. So only what the players' hands do crosses the line, and there is nothing for you to send or to keep in step. A
line takes time, though. What a guest does is with the host after one trip and back after another, a tenth of a second
or more.

Nobody has to wait for that. A guest's machine plays the world ahead of the host. It steps your rules on what its own
player does now, and on the others going on as they were last seen to. When the host's word says otherwise, it goes back
to the last tick the host confirmed and plays up to the present again before the next picture. A car, a kicked ball, a
thrown box, a door or a shot answers its player's hand in the next picture or the one after, over a slow line as over a
fast one. A rule does nothing for it and need not know.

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
        .multiplayer(Multiplayer::players(1..=16))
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

### What a wrong guess looks like

What somebody else does next can only be guessed, and a turn of theirs is news that comes late. When a guess was wrong
the world is right again at once, and the picture makes little of it:

- **Nothing jumps.** A thing that turns out to stand elsewhere keeps its place and its speed on the screen, and glides
  to where it belongs in about a third of a second. A thing your rule puts somewhere else at once goes there at once.
- **You hear of an event once.** A frame function reads an event as soon as it happens here. When the tick is played
  again it is not told a second time, even if the bounce now comes a little sooner or further on, so a sound plays once
  and a burst bursts once. It is known as the same one by who and what is in it. A `Num`, a place or a rotation may
  differ. A whole number, a `bool` or an enum may not: a blow for 12 that was guessed at 10 is heard again. Send such a
  value as a `Num`, or read it from the world.
- **A shot stays the shot it was.** Its number, the `Entity`, can change when another player turns out to have fired
  just before. Its place, look, trail, mark and sound go with it, and an event you read names it by its number now. An
  `Entity` that you keep in a `Screen` value is not put right. Look things up in each picture, or keep one that
  `confirmed()` gave you.
- **Another scene and a save wait for the host.** Neither can be taken back.

Now and then a screen has heard a bounce that never came. That is no loss for a bounce, and it is for a goal. What must
not be taken back once it is shown, a frame function reads with `confirmed()`, on an event or on a resource. It comes
the length of two trips later and is always true.

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
struct Score(u32);

#[derive(Event)]
struct Goal;

const CHEER: SoundAsset = SoundAsset::new("sounds/cheer");

fn pitch(scene: &mut Scene) {
    scene.each_frame(board);
}

fn board(mut ui: Ui<'_>, score: Res<'_, Score>, goals: Events<'_, Goal>, mut audio: Audio<'_>) {
    ui.top_center(|ui| ui.text(format!("{}", score.confirmed().0)));
    for _ in goals.confirmed() {
        audio.play(CHEER);
    }
}
```

On the host, alone and in a rule, `confirmed()` reads what `read()` and the value itself do.

### A crowd is too much to play ahead

To mend a wrong guess, a machine steps the last ticks again, some ten of them at 100 ms there and back. A small world
has time for that many times over: a yard with two cars takes 0.02 ms a tick on a Mac in a release build, and one with
sixteen cars 0.09 ms. Under `thrum run`, beside much other work, the first took some 0.1 ms. A crowd of thousands has
not. So each guest's machine measures what a tick costs it, and plays the whole world ahead only while mending takes no
more than half of a tick's time. When it takes more for half a second, only the player's own character runs ahead, by
its control function alone. The crowd and the other players are then shown at a tick the host has confirmed. You choose
nothing. Making a tick cheaper is what gets a large world back.

A control function can be run alone when it reads its own character, its player's actions, events, resources and the
level. One that queries the crowd or takes a `Body2d` or a `Body3d` needs the rest of the world, and in a crowd its
character answers when the host has confirmed it. So in a game with a crowd, keep the control function apart from the
rules that ask about the crowd. `.unpredicted()` on a control line says that its character should not be run alone even
when it could be.

`thrum run` says in the terminal when a guest's machine plays less than the whole world ahead, with the cost and the
reason, and the [`network` tool](agent.md#the-tools-used-less-often) has the same under `ahead`:

```text
Only this player's character is played ahead of the host: a tick of the whole world costs 1.90 ms here, and a wrong
guess would cost 19.00 ms for its 10 ticks, where 4.17 ms are allowed.
```

## Seats and players

A match has up to sixteen seats, numbered from zero, and the seat limit comes from `Multiplayer::players`.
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
- `unpredicted` keeps a character from being run alone in [a crowd](#a-crowd-is-too-much-to-play-ahead).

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

## Room for sixteen

A match costs the line by what its players do and not by what is in the world. These are the bytes each second at 60
ticks, while everybody's stick moves all the time, and a player who holds still costs next to nothing:

| Players | Each guest sends | Each guest gets | The host sends |
|---|---|---|---|
| 2 | 8 kB | 13 kB | 13 kB |
| 4 | 8 kB | 19 kB | 57 kB |
| 8 | 8 kB | 27 kB | 190 kB |
| 16 | 8 kB | 26 kB | 390 kB |

Sixteen take a little over 3 megabits a second from the machine that hosts them, which is more than some homes can send.
[A host with no window](ship.md) can run elsewhere. Sixteen people sit at sixteen machines, because
[one screen](together.md) has room for four.

## What every guest can see

Each machine holds the whole world, and a player can look into their own machine. With a changed game a guest can read
everything in it: the cards in another player's hand, who stands behind the wall, what the next chest holds, and the
seed of the draws to come. They can change none of it. The host admits only what a player's own controls and choices
could have said, and a machine whose world differs is put right.

Between friends, in a race or in a game played together that is no matter. Where hiding is the game, and a stranger wins
something by looking, it is. The picture can only be honest: draw what this player may know, and leave the rest out. It
stops nobody who changes the game.

Keeping a secret takes a host that sends each guest only what that guest may know. A guest's machine could then no
longer step the whole world, because its rules would lack what it is not told. It would have to be sent where each
visible thing is, many times a second, at a cost that grows with what is in view, and could play ahead only what it can
see. Thrum does not do this, so don't build a game for stakes on a hidden hand.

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
  `Screen<bool>`, as [the menu chapter's](menus.md#make-a-menu-of-your-own) does, or show an ordinary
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

`Link::delayed` takes the time one way. `shaken` lets each message come up to that much sooner or later, and `losing`
drops a share of them, so a rough line at home is
`Link::delayed(seconds(0.05)).shaken(seconds(0.03)).losing(0.05)`. A peer in a test plays the whole world ahead. For a
test of your crowd, say what a tick costs with `TestMatch::setup(game).tick_cost(seconds(0.005))`, and the peers choose
as a machine would that takes so long.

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

A peer shows everything where the players' input has already taken it, before the host confirms it. `TestGame::shown`
reads the pose a screen would draw, as a `Pose2d`, the `MatchPose` for 2D games, with `position`, `turn` and `scale` in
drawing units.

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
