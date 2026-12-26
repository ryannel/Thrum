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

The first game you build on a Mac compiles the engine, which takes a few minutes. Every other game
[uses that same engine](manifest.md#the-engine-is-compiled-once).

When something in the engine misbehaves, `thrum run --log warn` prints what it logs.
[Its other forms](manifest.md#use-cargo-as-you-always-do) name a part of the engine and a level.

### What a game's program takes

`thrum run` starts the program it built. Started by hand, that program opens its window, so ask it
first: `--help` lists every argument it takes and starts nothing. An argument it doesn't know is
refused by name, before a window, a sound or a file is opened. What follows a lone `--` is left for the
game's own code to read. The engine's examples answer the same way.

## Run in Chrome

To play in Chrome, run `rustup target add wasm32-unknown-unknown` in the game's folder, which names its
own Rust, and install the matching `wasm-bindgen-cli`. If either is missing the tool prints the
installation command. Open the loopback address the tool prints.

```sh
thrum run --web
```

Two versions of Thrum can need different versions of `wasm-bindgen`. Thrum checks the one on `PATH` first. If it
doesn't match the game, Thrum looks for the exact version under
`$CARGO_HOME/thrum/web/<version>/bin`. Cargo home defaults to `$HOME/.cargo`. Run the printed
`cargo install` command once for a missing version, then retry the same launch. You can keep the other
game's tool and both lockfiles. The same lookup applies to `thrum mcp`.

## Run on the iPhone simulator

`thrum run --ios` builds the game for the iPhone simulator and starts it on the iPhone simulator that
is already running. It needs three things, and names whichever is missing:

- the Rust target, added with `rustup target add aarch64-apple-ios-sim` in the game's folder;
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

A field the value leaves out is what the scene's own `Default` says. A scene without one takes the default of
the field's type, if it has one. The tool refuses a name no scene has. A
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
needs the game running but no one to watch it. It plays no sound, but [hears it](sound.md#listen-to-the-game), and keeps its saves in the project's `target`
folder, [apart from the player's own](agent.md#leave-no-trace-on-the-player).

```sh
thrum run --offscreen
thrum run --offscreen --scene Results
```

It refuses `--replay`, `--host` and `--join`: it is always a fresh solo session. It starts paused at its
first tick and stays there until an agent steps or resumes it with `thrum mcp`'s `time` tool, so
`thrum trace --live --tick 42` finds only the ticks it has played.

## Work beside an open game

Leave your game open. Any other command works in the same folder meanwhile: `thrum shot frame.png`,
`thrum takes --record fixed`, `thrum playtest`, `thrum view`, a second `thrum run`, and every agent's own
`thrum mcp`, with a game of its own or two [side by side](compare.md#play-two-versions-side-by-side). They share what is
already compiled and cooked, so a file you save is cooked once however many of them are running. Those that start
together after a save cook and compile it in turn, and each runs what it compiled. One that waits longer than a second for
its turn says so. None of them stops your game or moves it.

`thrum takes --record` plays a game of its own from empty save slots, so your progress neither shows in the take nor changes.

`thrum tools`, `thrum trace --live --tick 42` and an agent's `start` with `target` of `attach` mean the game in your window. They
mean an agent's own game only while you have none open.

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
[Find out why it did that](why.md) explains.

```sh
thrum shot frame.png
thrum shot results.png --scene Results
thrum shot phone.png --size 1170x2532 --density 3
```

## Hear it with no loudspeaker

`thrum listen` plays the game without a window or a picture and says what a player would have heard: how loud, what
clips, what was drowned and by what, with the sound as a WAV file. It takes `--scene`, and `--plan`, `--replay` or
`--take` for what the player does. [Listen to the game](sound.md#listen-to-the-game) explains the answer.

## Film what a player does

`--plan <file.json>` plays the game first, with the keys and the mouse of a script. A path such as
`thrown.png` is then the last picture, and a path with no extension is a folder that keeps every
picture:

```text
{"rate": 120, "seconds": 3, "script": [
  {"at": 0.2, "for": 0.8, "key": "W"},
  {"at": 0.6, "for": 0.5, "move": [260, -60]},
  {"at": 1.3, "button": "left"}
]}
```

```sh
thrum shot thrown.png --plan throw.json
thrum shot throw --plan throw.json --size 1280x720
```

- `rate` is the pictures a second, 60 unless you say. The script counts in seconds, so it plays the same at
  30 and at 120, and the two films show what a slow screen does to a throw. The world ticks at its own rate.
- `key` is named as the game binds it, `button` is `left`, `right` or `middle`, and each is down for `for`
  seconds, a tenth when it isn't said.
- `move` pushes the mouse right and down by so many counts, spread over `for`. A game that binds
  `Mouse::look()` has the pointer, as in a window the player has clicked; 100 counts turn it 15 degrees unless
  the player's look settings say otherwise.
- `point` puts the pointer at a pixel of the picture, for a button on the screen or an aim in 2D.
- `every` keeps the last picture of every so many and leaves the others out: `"every": 40` for one after each
  40 pictures. A folder of those takes a game through many moments in one run, each drawn as well as a single
  picture is.
- The film ends at `seconds` or after `frames` pictures, or half a second after the script does. A minute is the
  most.

The folder holds `0000.png` onward and `frames.json`, which says the tick of each picture and each press.
Filming into it again takes the earlier film's pictures out first, so it always holds one film. A folder of
numbered pictures with no `frames.json` is refused and left as it was.
`ffmpeg -framerate 120 -i throw/%04d.png throw.mp4` makes one file of it. A plan with a name it doesn't
know is refused with the line of the script, and so is a line that starts after the last picture or presses a
key that an earlier line still holds. A recording brings its own input, so with `--replay` a plan has a `rate`
and a length and no script.

## Keep saves in another folder

On the Mac a game keeps its save slots in `~/Library/Application Support/Thrum/<package>`.
`--slot-directory <folder>` uses another folder for this run, such as an empty one to play as a new
player, or a copy of a player's slots to see their problem. It works on the Mac, in a window or with `--offscreen`,
which otherwise keeps its own slots in the project's `target` folder.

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

## Send a play to somebody

A take can go to another copy of the game as one small file: a colleague's Mac, or the page you published.
Pack it from its [marker](tools.md#go-back-and-keep-what-just-happened):

```sh
thrum takes --pack "thrum1:..."
```

It prints the file, `target/sent/roof-t1870.thrum-play` for a game called `roof`, or the one you name with `--out`.
The file holds the world where the take begins, every input up to the marked tick and what was pointed at. It holds
no picture and none of your source. Whoever gets it opens it in one of these ways:

- `thrum run --replay roof-t1870.thrum-play` plays it in a window of their copy.
- On an [exported page](ship.md#the-web-folder), they drop the file on the page. Or put it beside the page and send the
  address with `?play=roof-t1870.thrum-play` behind it.
- `./roof --thrum-replay roof-t1870.thrum-play` plays it in an exported Mac app's program.
- `thrum takes --unpack roof-t1870.thrum-play` adds it to their takes and prints a marker of their own for the same
  tick, for an agent to stand on.

The play stops at the marked tick. Any key, button or tap goes on from there with whoever watched. It changes
none of their saves.

If their copy has other rules, they are told so before anything is shown, because the same input can then go another
way. A play of another game is refused by name.

[Save progress and replays](saves.md) explains what a recording holds and how a test replays one.

[Test a game with no window](testing.md)
