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

A player never sees the panel of values you tune, the profiler or the tools page: an export has no way to open
them. What a player can change is in [the game's options menu](menus.md#give-the-game-its-options-menu).
Put it on your scenes before you ship.

The folder also holds `.thrum-export.json`: what was built, by which tool, with which of the SDK's
features, and the size of each part.

## What an export checks first

An export never ships a game you could not run. Before it builds anything it refuses:

- a game whose art or sound changed since the last `thrum run`. Run `thrum run` once, which cooks the
  change and rewrites `src/art.rs`, then export again;
- a game whose rules fail their check. Run `thrum check` and fix what it names.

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

While the page fetches the game it shows the game's name, from `Game::new`, and a bar, in the panel, ink
and accent colours of its [theme](interface.md). When it cannot go on it says why in the same place: the
browser has no WebGPU, the address is not HTTPS, or a file of the folder is missing.

The page also opens [a play that somebody sent](run.md#send-a-play-to-somebody): drop the file on it, or name one that
lies in the folder with `?play=<file>`. A play that was made with other rules than the page has is announced in words
first, and one that `thrum run`'s tools stepped or edited along the way is refused at that tick.

Chrome on a Mac is the browser that Thrum's pages are checked in. Edge and Chrome on other computers share its engine and
should play them. Nobody has tried Safari or Firefox, and a phone's browser neither, so try yours before you promise it.

The program is optimised as one, your code together with the engine, which makes this build slower than the
others. To choose otherwise, set `lto` and `codegen-units` under `[profile.release]` in your game's `Cargo.toml`.

Serve the folder compressed. The program, `game_bg.wasm`, is large: a 3D game's was 12.6 MB in
December 2026, and 4.5 MB as gzip sends it. Many hosts do so by themselves, and the
export's last line says what to ask of one that does not and how to see whether it works.

## The Xcode project

The project builds and runs as exported, with no edit. To run it on the simulator from the terminal:

```sh
cd export/ios
xcodebuild -project Swarm.xcodeproj -target Swarm -sdk iphonesimulator -configuration Release build
```

Put your own name in its bundle identifier, choose your development team in Xcode, and run it on your
iPhone or send it to the App Store from there.

## Try a host with no window

A match host does not need a window or a graphics device: it steps the rules and keeps the match. Run one
on this Mac with `thrum serve`. It builds the game, checks the rules, and prints the match's ticket once
players can join. Players join with that ticket, and the first seated player presses **Start**.

```sh
thrum serve
thrum serve --port 7777
thrum serve --bind 192.168.1.20:7777
```

By default the host listens on this Mac only, on a free port. `--port` keeps the local address and chooses
the port. `--bind` names the whole address, so players on your network can reach it; give one or the
other, not both.

Two more flags help you look into a host:

```sh
thrum serve --slot-directory target/host-saves
thrum serve --match-trace target/host-trace.jsonl
```

- `--slot-directory` names the folder the host keeps its saves in. Without it, a host keeps them in
  `~/Library/Application Support/Thrum/<package>` on the Mac and `~/.local/share/thrum/<package>` on
  Linux, so a host started later can continue the same checkpoint. Point it at a scratch folder to start
  from no save.
- `--match-trace` writes one line of JSON for each tick the host confirms: the tick, the world's digest,
  the scene, and each seat's player, status, character and position. If a player's world ever disagrees
  with the host's, the trace also records the tick and the parts that differed. It is the first thing to
  read when a match misbehaves.

The windowless host does not record, and `thrum serve` refuses `--record`. To record a match, host it
from a Mac window with `thrum run --mac --host --record <file>`, which records
the match as that window saw it.

## Host matches for your players

To let friends find each other's matches by invite code, a game names a match service, as
[Invite friends to a match](invites.md) shows. The service starts one host per match, and the host it
starts is the one `thrum export --server` builds.

```sh
thrum export --server
```

The export is a `host/` folder: `host/game` is the game's windowless host built for Linux, and `host/host`
is the program the service starts. It is a Linux program, so on a Mac the export builds it in a Linux
container, which needs Docker running. Put the `host/` folder, as it is, into the match service's
package, set the package's addresses, and start it.

The host keeps the service's rules on its own. `host/host` passes the settings the service gives it on to
`host/game`, which binds the address it is given, reports its ticket, keeps its saves in memory only, and
ends when its match has stood empty or run for its longest time. To keep a trace of a hosted match, set
`THRUM_HOST_TRACE` in the package's settings to a file the host may write, such as
`/tmp/host-trace.jsonl`; it writes the same lines as `--match-trace`.

[Numbers, time and space](numbers.md)
