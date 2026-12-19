# Ship a game and host its matches

`thrum run` builds a game for making it: it watches your files, reloads your code and talks to the tools
page. What you give a player is an export. Each export is a release build with all of that left out, and
it carries its own copy of your cooked art and sound, so it runs wherever it is copied to.

```sh
thrum export --mac
thrum export --web
thrum export --ios
thrum export --server
```

Each command writes one folder, `export/mac`, `export/web`, `export/ios` or `export/server` in your game's
folder, and replaces the one from your last export of that kind. Name another folder with `--out`, for
example `thrum export --web --out ../site/games/swarm`. A new game's `.gitignore` already leaves `export/`
out of Git.

| Command | What you get | What you do with it |
|---|---|---|
| `thrum export --mac` | `<game>.app`, with the game and its cooked store inside | Double-click it. Copy it to another folder or another of your Macs |
| `thrum export --web` | `index.html`, the game's `.wasm` and script, the cooked store as plain files, and the sound mix when the game has sound | Put the folder on any static web host, under any path, and send the link |
| `thrum export --ios` | An Xcode project with the game built for iPhones and for the simulator | Open it in Xcode, or build it with `xcodebuild` |
| `thrum export --server` | A `host/` folder with the game's windowless match host for Linux, `host/game`, and the `host/host` a match service starts | Put the `host/` folder in a match service's package |

The folder also holds `.thrum-export.json`: what was built, by which tool, with which of the SDK's
features, and the size of each part.

## What an export checks first

An export never ships a game you could not run. Before it builds anything it refuses:

- a game whose art or sound changed since the last `thrum run`. Run `thrum run` once, which cooks the
  change and rewrites `src/art.rs`, then export again;
- a game whose rules fail their check. Run `thrum check` and fix what it names;
- a game that turns on the SDK's `dev` feature itself in `Cargo.toml`. Remove `dev` from the SDK's
  features: `thrum run` turns it on while you work, and an export leaves it off.

Nothing is written when an export is refused.

## The Mac app

The app is sealed with an ad-hoc signature, which is enough to open it on the Mac that built it. To send
it to other people, sign it with your own Apple developer identity and notarise it, as for any Mac app.

## The web folder

Every address inside the folder is relative, so it plays at `https://example.com/`,
`https://example.com/games/swarm/` or any other path. Copy the whole folder: the page reads its art from
the `store` folder beside it. Browsers allow WebGPU and matches only on HTTPS pages, and on `localhost`
while you try it out. To try the folder on this Mac, serve it with any static server:

```sh
cd export/web
python3 -m http.server 8000 --bind 127.0.0.1
```

and open `http://localhost:8000/`. A game with sound starts it at the player's first key or tap, as browsers
require.

## The Xcode project

The project builds and runs as exported, with no edit. To run it on the simulator from the terminal:

```sh
cd export/ios
xcodebuild -project Swarm.xcodeproj -target Swarm -sdk iphonesimulator -configuration Release build
```

Put your own name in its bundle identifier, choose your development team in Xcode, and run it on your
iPhone or send it to the App Store from there.

## Host matches for your players

A game made from the multiplayer template finds matches through a match service, which starts one host
per match. Name the service, and the public address of your web export, in your game:

```rust
use thrum::prelude::*;

fn describe() -> Game {
    Game::new("Swarm")
        .multiplayer(
            Multiplayer::players(1..=4)
                .service("https://matches.example.com")
                .page("https://example.com/games/swarm/"),
        )
        .scene(|_: &mut Scene| {})
}
```

The lobby then hosts by asking the service, and shows an invite code and **Copy invite link**. The invite
link is the page's address with the code after a `#`, so a friend who opens it plays in Chrome straight
away, and a friend in the Mac or iPhone app pastes it or types the code. The addresses are not part of the
game's rules: changing them never stops two builds from playing together.

`thrum export --server` builds the host the service starts. It is a Linux program, so on a Mac the export
builds it in a Linux container, which needs Docker running. The match service comes as an operator's
package with its own container recipe: put the exported `host/` folder in the package as it is, set the
package's addresses, and start it. [Hosting matches](../MATCH-HOSTING.md) explains the package, its
settings, the HTTPS proxy in front of it and the ports players reach.

The host keeps the service's launch contract on its own: `host/host` passes the settings the service gives
it on to `host/game`, which binds the address it is given, reports its ticket, and ends when its match is
empty or over. To keep a record of a match's confirmed ticks for
diagnosis, set `THRUM_HOST_TRACE` in the package's settings to a file the host may write, such as
`/tmp/host-trace.jsonl`.

To try a match on this Mac without a service, `thrum serve` runs the same host with a window-free
build, and `thrum run --mac --host` hosts from a game window.
