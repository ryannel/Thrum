# Play the same game alone or together

Start with a crowd whose rules already work for each player. The game declaration adds the
`multiplayer` feature, a seat limit and the standard lobby. The arena uses the same registered rules in
solo play and in a match.

```sh
thrum new swarm --template multiplayer
cd swarm
thrum check
thrum run --mac
```

Choose **Play alone** in the lobby. Step out of the crowd with WASD or the arrow keys.

## Start a match

In a fresh Mac lobby, choose **Host**. The roster shows how many seats are held and the seat limit.
Choose **Copy match ticket** and paste the complete ticket into a message to the other players.
In another Mac lobby, choose **Join** and paste that ticket. If joining
is refused, the lobby explains why and offers **Try again** or **Back**. A Chrome player can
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

A windowless host uses the same game. Its first seated player presses **Start**. Set `--port`
if you need the host to listen on a specific port.

```sh
thrum serve
thrum serve --port 7777
```

The multiplayer template puts the renderer in its default `play` feature. `thrum serve` builds
without those default features. Neither the host's runtime nor its rules need a rendering device.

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
