# Invite friends to a match

A match ticket names one host's address and certificate. It works on your own network, but it is long,
and a friend across the internet usually cannot reach a Mac at home. A match service solves both: it starts
a host for each match on a machine players can reach, and gives each match an eight-character invite code.
A friend types the code, or opens the invite link, and the game asks the service for the ticket itself.
This chapter shows how a game names its service, what players see, and how to test it without one.
[Ship a game and host its matches](ship.md) shows how to build the host a service starts.

## Name the match service and the game's page

Add the service's address to the game's `Multiplayer` line. Add the page, the full public address of the
game's web export, so the lobby can make invite links as well as codes.

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
struct Arena;

fn describe() -> Game {
    Game::new("Swarm")
        .multiplayer(
            Multiplayer::players(1..=4)
                .service("https://matches.example.com")
                .page("https://example.com/games/swarm/"),
        )
        .lobby(Lobby::standard().starts(Arena))
        .scene(|_: &mut Scene<Arena>| {})
}
```

Notice:

- Both addresses must be absolute, starting with `https://` or `http://`, and the page must not carry a
  `#` fragment, because the invite code becomes one. The game refuses to start with a malformed address and
  names it.
- The addresses are not part of the game's rules. No rule can read them, and changing them never stops two
  builds of the game from playing together.
- Leave out `page` and the lobby still hosts and joins by code; it offers no link.

## Host a match and share the invite

With a service named, **Host** in the standard lobby asks the service to start a match, on the Mac, in
Chrome and on the iPhone alike. While it asks, the lobby says "Asking the match service…". Then it shows
"Invite code" with the code in large letters, easy to read aloud, and a button that copies the invite:
**Copy invite link** when the game names a page, **Copy invite code** when it does not.

An invite link is the page's address with the code after a `#`, such as
`https://example.com/games/swarm/#K7QW3M9X`. A friend who opens it plays in Chrome straight away. A friend
in the Mac or iPhone app chooses **Join** and pastes the link or the code. Codes use the letters and
digits that are hard to confuse, so `0`, `1`, `I` and `O` never appear; a pasted code may be in lower case
and may contain dashes or spaces.

A player whose game restarts, or whose page reloads, returns to the same seat: the game keeps its place in
the match on the machine, and opening the same code again within the match's grace (30 seconds unless the
game sets `Multiplayer::grace`) seats it as the same player with the same character.

## Read the invite in your own screen

A frame function reads the invite from `Session`. `Invite::code` is the code, and `Invite::link` is the
link, or `None` when the game names no page.

```rust
use thrum::prelude::*;

fn invite_panel(mut ui: Ui<'_>, session: Session<'_>) {
    let Some(invite) = session.invite() else { return };
    ui.top_right(|ui| {
        ui.text("Invite your friends");
        ui.title(invite.code());
        if let Some(link) = invite.link() {
            ui.text(link);
        }
    });
}
```

`session.invite()` is there while this screen hosts or plays in a match it found through the service.

## Join from the command line

With `--ios`, `--join` takes an invite link, an invite code or a full match ticket, and opens the game on
the simulator already joining:

```sh
thrum run --ios --join "https://example.com/games/swarm/#K7QW3M9X"
thrum run --ios --join K7QW3M9X
```

On the Mac and in Chrome, `--join` takes the full ticket a host printed, as
[Play the same game alone or together](multiplayer.md) shows. To join those by code, choose **Join** in
the lobby and paste the code, or open the invite link in Chrome.

## What the lobby says when the service refuses

A service can refuse to start or find a match. The standard lobby shows one line for each refusal, so you
never write these yourself:

| The service answers | The lobby says |
|---|---|
| `full` | The match service has no room for another match. Try again later. |
| `too_many_requests` | Too many requests reached the match service. Try again shortly. |
| `host_did_not_start` | The match service could not start a match. Try again shortly. |
| `other_build` | This match runs a different version of the game. Update to the host's version to join. |
| `no_such_match` | No match has that code. Check the code and try again. |
| `too_large` | This game asked too much of the match service at once. Update the game, or tell its makers. |
| `too_slow` | The request was too slow to reach the match service. Try again shortly. |
| `not_understood` | The match service did not understand this game. Update the game, or tell its makers. |
| `busy` | The match service is busy. Try again shortly. |
| no answer, or a page that is not the service's | The match service could not be reached. Try again shortly. |
| a certificate this device does not trust | This device does not trust the match service's certificate. Tell the game's makers. |

Each line comes with **Back**. When asking again could help, it also offers **Host again** or
**Join again**, which repeats the same request. For another build of the game, a request the service
cannot read, or an untrusted certificate, asking again cannot help, so the lobby offers only **Back**.

Once a match is found, the host itself can still refuse a join: "The match is full. Try again when a seat
is free." when every seat is taken, or "This match has ended. Host a new one, or join another."

## Test against a service in a test

A test needs no real service. `TestService` runs one inside the test: it answers like the real one and
starts the match's host, with no window, at the first **Host**. Give it to `TestMatch::setup(game).service`.

```rust
use thrum::prelude::*;

fn host_by_code(game: fn() -> Game) -> Result {
    let service = TestService::new();
    let mut table = TestMatch::setup(game).service(&service).start_match()?;
    let creator = table.host_by_service(Link::default())?;
    table.step_for(seconds(0.5))?;
    assert!(table.peer(creator).screen().has_text("Invite code"));
    assert_eq!(service.requests(), 1);
    Ok(())
}

fn join_by_code(game: fn() -> Game, code: &str) -> Result<Peer> {
    let service = TestService::new();
    let mut table = TestMatch::setup(game).service(&service).start_match()?;
    table.host_by_service(Link::default())?;
    let friend = table.join_by_code(code, Link::delayed(seconds(0.05)))?;
    table.step_for(seconds(1))?;
    assert!(table.digests_agree());
    Ok(friend)
}
```

Notice:

- `host_by_service` presses **Host** on a new machine, which becomes the match's first seat.
  `join_by_code` opens a code or an invite link on another machine. Each returns the `Peer` to read with
  `table.peer(..)`.
- The game passed in must name a service with `Multiplayer::service`; a test that forgets is refused with
  a message that says so.
- `join_by_code_with(other_game, code, link)` joins from another description of the game, to test what a
  player on an older build sees. `restart(peer)` restarts a peer's game and opens its code again, to test
  returning to a seat.

Make the service refuse with one of its words to test what your players see:

```rust
use thrum::prelude::*;

fn busy_then_fine(game: fn() -> Game) -> Result {
    let service = TestService::new();
    let mut table = TestMatch::setup(game).service(&service).start_match()?;
    service.refuse("busy")?;
    assert!(table.host_by_service(Link::default()).is_err());
    let lobby = table.attempt().expect("the lobby that asked");
    assert!(lobby.screen().has_text("The match service is busy. Try again shortly."));
    service.answer();
    let creator = table.ask_again()?;
    table.step_for(seconds(0.5))?;
    assert!(table.peer(creator).screen().has_text("Invite code"));
    Ok(())
}
```

`refuse` takes any word from the table above and fails for any other. `unreachable` stops answering,
`answer_unreadably` answers with a page that is not the service's, and `answer` returns to answering.
`table.attempt()` is the machine left at its lobby by the last request that found no match, and
`ask_again` presses its **Host again** or **Join again**.

[Give a game sound](sound.md)
