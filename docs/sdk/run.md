# Run on the Mac, in Chrome and on the simulator

`thrum run` builds the game, cooks its art and starts it. Run it from the game's folder. While the
game runs, the tool watches the game's files: a saved sheet image is recooked and a saved sound plays
next time, so you see a change without restarting.

## Run on the Mac

The Mac window is the default target, so these two lines do the same thing:

```sh
thrum run
thrum run --mac
```

In the template's ship game use A/D or the left and right arrow keys. F1 opens the tools page, which
[Tune a running game](tools.md) describes.

The first game you build on a Mac compiles the engine, which takes a few minutes. Thrum keeps that
build in `~/Library/Caches/thrum/engine`, and every other game on the same Thrum revision starts from
it. The folder holds up to 10 GiB and drops builds nobody has used for two weeks. You can delete it at
any time. Set these variables to change it:

| Variable | What it does |
|---|---|
| `THRUM_ENGINE_CACHE` | Keeps the builds in this folder instead. `off` makes each game build its own engine. |
| `THRUM_ENGINE_CACHE_GIB` | Sets how large the folder may grow. |

If you use a compiler cache such as `sccache` through `RUSTC_WRAPPER` or Cargo's configuration, Thrum
still calls it.

### What a game's program takes

`thrum run` starts the program it built. Started by hand, that program opens its window, so ask it
first: `--help` lists every argument it takes and starts nothing. An argument it doesn't know is
refused by name, before a window, a sound or a file is opened. What follows a lone `--` is left for the
game's own code to read. The engine's examples answer the same way.

## Run in Chrome

To play in Chrome, add the `wasm32-unknown-unknown` Rust target and install the matching
`wasm-bindgen-cli`. If either is missing the tool prints the installation command. Open the loopback
address the tool prints.

```sh
thrum run --web
```

Two games can need different versions of `wasm-bindgen`. Thrum checks the one on `PATH` first. If it
doesn't match the game, Thrum looks for the exact version under
`$CARGO_HOME/thrum/web/<version>/bin`. Cargo home defaults to `$HOME/.cargo`. Run the printed
`cargo install` command once for a missing version, then retry the same launch. You can keep the other
game's tool and both lockfiles. The same lookup applies to `thrum mcp`.

## Run on the iPhone simulator

`thrum run --ios` builds the game for the iPhone simulator and starts it on the iPhone simulator that
is already running. It needs three things, and names whichever is missing:

- the Rust target, added with `rustup target add aarch64-apple-ios-sim`;
- Xcode with its iOS Simulator SDK, selected with `xcode-select`;
- a booted iPhone simulator: open one in Simulator.app.

```sh
thrum run --ios
```

Touch works as on a phone, and the tool restarts the app when you save a change. To make a project
for a real iPhone, see [Ship a game and host its matches](ship.md).

## Start in a chosen scene

A game starts in its first scene. `--scene` starts it in another, named by its type, so you can work
on the results page without playing a whole run first. Give a scene with fields its values in
brackets, and quote the whole value for the shell:

```sh
thrum run --scene Results
thrum run --web --scene 'Results(points: 12)'
```

A field the value leaves out takes its default, if it has one. The tool refuses a name no scene has. A
scene named without the values it needs is refused with its fields, their types and an example you can
copy:

```text
T0601: scene Results: it is entered with values, and none were given: points: u32. Write it as 'Results(points: 3)', quoted for the shell.
```

`--scene` works on the Mac, in Chrome and on the simulator, and can't be combined with `--replay` or a
match.

## Run with no window

`thrum run --offscreen` runs a solo game on the Mac with no window, drawing its pictures off the
screen. It prints `THRUM_TOOLS_URL=` and the address of its tools page, and an agent attaches to it
with `thrum mcp`, as [Look into a running game with an agent](agent.md) shows. Use it for work that
needs the game running but no one to watch it.

```sh
thrum run --offscreen
thrum run --offscreen --scene Results
```

It refuses `--replay`, `--host` and `--join`: it is always a fresh solo session. It starts paused at its
first tick and stays there until an agent steps or resumes it with `thrum mcp`'s `time` tool, so
`thrum trace --live --tick 42` finds only the ticks it has played. It keeps the game's cooked content open while it
runs, so stop it before `thrum shot frame.png` or another `thrum run` in the same folder, or that command
is refused with "store is locked by another cooker".

## Take a picture of the game

`thrum shot frame.png` starts the game off the screen, plays three quarters of a second and saves that
picture as `frame.png`. The path is read from the folder the command runs in, and the folders it
names are made, so `thrum shot target/shots/title.png` works in a new game. A path it can't write
fails with the whole path and the system's reason.
`--size 1170x2532 --density 3` takes the picture a phone would show, so a menu can be looked at on every
screen the game is played on; without them it is 960 by 540 pixels on a display of one pixel to a point.
It takes `--scene` and `--replay` like `thrum run`, so a picture can show any scene,
or a recording three quarters of a second in. A recording a test saved replays the same way as one
`--record` made, so a test that walks the player somewhere and saves its run sets up the picture:
`thrum shot frame.png --replay target/walk.run`. Like `thrum run`, it cooks new or changed art first. To picture a later tick of a recording, such as one a
test saved, use `thrum trace target/survival.run --tick 150 --pictures target/trace`, which
[Look into a running game with an agent](agent.md) explains.

```sh
thrum shot frame.png
thrum shot results.png --scene Results
thrum shot phone.png --size 1170x2532 --density 3
```

## Keep saves in another folder

On the Mac a game keeps its save slots in `~/Library/Application Support/Thrum/<package>`.
`--slot-directory <folder>` uses another folder for this run, such as an empty one to play as a new
player, or a copy of a player's slots to see their problem. It works only for the Mac window.

```sh
thrum run --slot-directory fresh-saves
```

## Record a run and replay it

`--record <file>` records solo play on the Mac and `--replay <file>` plays it back on the Mac or in
Chrome. On the Mac, `--replay-start <tick>` after the replay jumps to that committed tick first.

```sh
thrum run --mac --record roof.run
thrum run --web --replay roof.run
thrum run --replay roof.run --replay-start 1800
```

[Save progress and replays](saves.md) explains what a recording holds and how a test replays one.

[Test a game with no window](testing.md)
