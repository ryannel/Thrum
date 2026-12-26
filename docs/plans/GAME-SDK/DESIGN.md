# The Game SDK

This is how the public Game SDK keeps its promises: the `thrum` crate a game is written against, its derives, and the
`thrum` tool that checks, runs and exports a game. [The book](../../sdk/README.md) teaches the API and
[the glossary](../GLOSSARY.md) defines the words, so neither is repeated here. Read this before changing
`crates/thrum`, `crates/thrum-derive` or `tools/thrum-cli`.

## What it gives a game

A maker writes one Rust crate. Its rules are plain functions over portable numbers, its screen is plain functions that
only read the world, and it says nothing about clocks, devices, sockets or files. From that one description the SDK
plays the game alone, in a match, headless in a test, and from a recording, on the Mac, in Chrome and on an iPhone. A
save to the source reaches the running game with its world kept where it can be. An AI agent can do all of this through
the tool.

Everything rests on one idea: **shared rules turn admitted input into the same world everywhere**. A replay, a match, a
rewind and an input trace are each the same rules run again over the same input.

## Shape

| Where | What it holds |
|---|---|
| `crates/thrum/src/game.rs` | `Game` (the description), `boot`, and `TestGame`, the running game |
| `crates/thrum/src/scene/program.rs` | `Program`: every scene compiled to one flat, ordered list of steps |
| `crates/thrum/src/runtime.rs` | `State`, `Authority` and `Candidate`: the SDK's part of the world and the tentative tick |
| `crates/thrum/src/rule/` | Parameters, their declared access, queries and random draws |
| `crates/thrum/src/input/`, `player.rs` | Action maps, commands, offers, seats and the roster |
| `crates/thrum/src/frame/`, `frame.rs` | What frame functions take: cameras, looks, shapes, interface, pad and touch |
| `crates/thrum/src/game/play/` | The live shells and `hosted.rs`, which joins a game to the engine's frame host |
| `crates/thrum/src/game/{recording,reload,restart,save,multiplayer}` | Recordings, reload, scene re-entry, saves and matches |
| `crates/thrum-derive/` | Derives, and the digest of the rule sources taken when the game compiles |
| `tools/thrum-cli/` | The rules check, launch and reload, the tools page, the agent link and export |

**The description becomes a program once.** `Game::boot` compiles prefabs, then content, then scenes into a `Program`,
and gives it to `thrum-core`'s `GameRuntime`. Nothing about the schedule changes after that, so every startup refusal
can be found by `thrum check` without a window.

**Nothing a maker writes is ignored without a word.** Each thing that would come to nothing is answered by the first of
these that can see it. `scene/check.rs` refuses at boot what no game means, such as a phase its scene never declares or
a setting of the other kind of scene. `scene/check/unread.rs` lists what is right in some games, such as an event nobody
hears yet, and `thrum check` prints it as notes. `game/idle.rs` says once, in the log of a game being made and in a test
screen's `diagnostics`, what only the running world shows, such as an entity or a level that no picture draws. A player's copy
looks for none of it.

**There is one running game type.** `TestGame` is what a test steps, what the shells host (`RunningGame` in
`game/play/hosted.rs`, or a match around one) and what a match host with no window runs. A test therefore exercises the
code a player runs. Don't add a second runtime for a special case; add an entry to `boot`.

**Who owns what:**

| State | Owner | In the digest |
|---|---|---|
| Components, entity slots, the undo history | `thrum-core`'s world | Yes |
| Resources, scene, phase and clocks, pause, offers, roster, family tree, seed, level recipe, action maps | `State` in `runtime.rs` | Yes |
| Commands, events, spawns and edits of the tick being run | `Candidate`, copied into `Authority` only on commit | No |
| Cameras, `Screen<T>`, interface, music, local settings, bindings | `ScreenState` in `frame.rs` | Never |
| Which save slot is being written, and its result | The game's save storage in `game/save.rs` | No |
| The window, device and pace of frames | The shell, through `thrum-app` and `thrum-render` | No |

Anything a rule can read must be in the first two rows. A cache kept elsewhere must be rebuildable from them, or a
rewind, a late joiner and a reload each see a different game.

### A tick

`TestGame::step` samples the devices once, gathers commands, answers, settings and pause requests into `TickInputs`, and
asks the history to run `Program`. `start_tick` then works in a fixed order: a save being restored, a scene request, a
dev edit, pauses, shared settings, commands, the roster, offers, each seat's input, and the clocks. The scene's rules
run next in written order. Expiry, at most one scene or phase transition, and dealing the offers finish the tick.

- **After each rule its structural edits land**, so the next rule sees its spawns and despawns (`after_rule_edits`).
- **A failed tick commits nothing.** A refusal or a panic (`T0307`) leaves the last committed world as it was, and the
  error names the rule, its line and the entity in hand (`fault.rs`). A game with a tool attached waits at that tick
  for a correction, and any other ends. If a save was being restored, the tick is retried once without it, so a
  bad save cannot stop the game.
- **A pause still commits ticks.** The commit tick moves, the game's tick does not, and only rules marked
  `even_when_paused` run, on a paused tick that admits something. A paused solo game commits nothing while nobody asks
  for anything. The world records who turned the pause on and which players' modals hold it (`PauseState`). With one
  name only, the first menu to close resumed a match under another player's open one.

### A frame

`game/play/hosted.rs` is the only join with the renderer. Its `World` advances the clock and steps the game. Its
`Source` turns the committed publication page into rows. `picture` runs the scene's frame functions over the exact pair
of ticks being drawn, then adds their shapes, bursts, lights and interface.

- **What a picture asks for takes effect only when it was submitted.** `commit_submission` applies interface layout,
  pauses, camera damping and burst lifetimes for the submission the host accepted. A dropped picture changes nothing, so
  a click is never routed through a menu the player did not see.
- **Extraction patches.** `hosted/extraction.rs` visits only slots the page marks as changed, plus cuts and families
  whose visibility changed.
- **Overload is reported, not hidden.** The clock queues at most 32 ticks and reports the rest.

### What has to change together

The compiler finds only some of these.

- **A field of `State`:** its hand-written `clone_from` and `StateEncode` in `runtime.rs`, and `write_image` and
  `read_image` in `runtime/image.rs`. If a control function can see it, also the copy and `same_bits` in
  `multiplayer/prediction.rs`. A field missing from the digest lets two machines part unnoticed; one missing from the
  image is lost by a late joiner and a reload. Encode a new field only when it is used, so old recordings keep their
  digests.
- **A kind of input:** `TickInputs` in `player.rs`, `start_tick`, `Input` in `game/recording.rs` with a default for
  older files, a wire tag in `input/frame/session.rs`, `commit_session_input` in `game/multiplayer.rs`, and the clearing
  at the end of `TestGame::step`. Whether a paused game admits it is asked three times: in `start_tick`, in `execute`,
  and in `World::advance` in `hosted.rs`.
- **A look on an entity:** the columns `boot` and `register_picture_columns` publish in `game.rs`, and its dirt in
  `extraction.rs`. Without the second it is drawn once and never updates.
- **Anything that changes what a tick means:** `multiplayer/identity.rs`.

## Rules that replay everywhere

The promise is one digest from one input, on every device. Four things keep it.

1. **Portable values.** Rules use `Num` and the types built on it, whose arithmetic is `thrum-core`'s profile. Floats
   belong to frame functions.
2. **Declared access.** A rule's parameters are its whole world. `rule/access.rs` refuses two parameters that reach one
   column when one writes (`T0303`), against what exists as the rule runs.
3. **Input as the only door.** A command, an answer, a scene request, a restored save, a shared setting and a dev edit
   all arrive as input at a tick. Nothing else may write the world between ticks.
4. **Named random draws.** `Random` mixes the seed, the rule function's name, the game's tick and the run count within
   it. A new rule therefore does not shift another rule's draws. The name must identify one function, so closures and
   pointers are refused (`T0204`), as are two functions with one name (`T0206`).

A function's name is the compiler's spelling of its path, so digests agree between programs built by the same compiler
version. The match identity includes the compiler and the engine's sources for this reason (`crates/thrum-build-id`).

## The rules check

A type cannot stop a rule from reading a clock or a `HashMap`. The check lifts the game's `rules` module, or takes its
separate rules package, and builds it alone (`tools/thrum-cli/src/rules.rs` and `rules/`):

- **By syntax**, it refuses what could hide code or state from the build: `cfg`, `path`, `allow` and `expect`
  attributes, reading files or the environment, thread locals, `static mut`, unsafe code and `.f32()`. It also looks
  inside macro bodies.
- **By compiler**, it runs Clippy over the lifted crate with the engine's default features off and the portable profile
  (`tools/thrum-cli/support/portable-profile.toml`). A rule that reaches for a device type does not compile.
- **By startup**, it runs the game's own description without a window, which finds schedule, prefab, content and asset
  mistakes.

`thrum::rules_module!` puts a digest of the same sources into the game when it compiles. The game refuses to open with
no matching pass (`T0211`) and refuses a rule from outside the module (`T0208`), so nobody can play unchecked rules by
calling Cargo directly.

**There are two digests, for two questions** (`crates/thrum-build-id/src/rules.rs`). The *source* digest covers every
byte and identifies the rules in a recording and a match. The *token* digest ignores comments and layout and is the key
of a pass, so reformatting costs no Clippy run. Never use the token digest to say that two games agree.

**An isolated proof is not a pass.** The receipt under `target/checked-rules/isolated/` only says Clippy need not run
again. The pass that lets a game open is published after the candidate's own startup check. Keep the two apart.

The profile exists twice, in the tool and in `crates/thrum-derive/support/`, because each is published alone.
`scripts/repo_check.py` holds the copies equal.

## Code that reloads

On the Mac and in Chrome `thrum run` and `thrum mcp` share one path (`tools/thrum-cli/src/launch/live.rs`). `changes.rs`
waits for 60 ms of quiet, compares the saved files with the accepted edition, and picks the least work:

| Saved | What happens | Rust compiled |
|---|---|---|
| Art and sound | The cooker publishes and the renderer takes the new generation | None |
| Shader or effect | Validated, then swapped at a frame boundary | None |
| Content records | A new game is built from the loaded code and takes over the world | None |
| Game code | One build of the game crate, beside the rules check when the rules changed | The game crate |
| Features, dependencies or toolchain | The host restarts once | What changed |

Three cases leave this path. The simulator's app is relaunched and takes the world with it. A Mac game with no library
target is restarted into its scene, with no world kept. A run that hosts, joins, records or replays takes no code saves.

**An edit of the engine's own source is not noticed.** `changes.rs` watches the game's sources, its manifests and its
rules package only. The Mac host is chosen by the engine library's path, graph, features and compiler, not by its
contents (`engine_fingerprint` in `mac_reload.rs`), so the next game save can load a game built for the new engine into
the old one. Restart `thrum run` after changing an engine crate or a helper crate.

**On the Mac the engine is a shared library and the game a small one.** The host opens the window and device once and
places each rebuilt game's library in memory itself, as a JIT does (`launch/mac_reload.rs`,
`game/play/mac/host_dylib/memory.rs`), because macOS scans every new library file that `dlopen` maps, one at a time for
the whole computer. A library it cannot place, such as one with thread-local variables, goes to `dlopen`, and the
reply's `loaded_by` says which way was used. Old libraries are never unloaded, because a value they made may still need
their code when it is dropped, so each reload keeps one more in memory. Each library's `prefabs!` and `ids!` register at
load into their own set (`library.rs`), so a deleted prefab does not live on. In Chrome a hidden document in the same
tab runs the candidate's startup checks with no canvas or device, and only then does the tab reload into it.

**The host places a library in memory itself, as a JIT does** (`host_dylib/memory.rs`). `dlopen` makes macOS scan each
new file, one at a time for the whole computer, which takes seconds beside other builds. The loader reads the file's
bytes, binds its symbols, registers its unwind tables so that a panic in a rule is still caught, and runs its
constructors once. A library it cannot place, such as one with thread-local variables, goes to `dlopen`, and the
reply's `loaded_by` says which way was used.

**A save of the game's own Rust does not start Cargo** (`direct.rs`). A wrapper records the exact compiler command that
Cargo gives the game library and the isolated rules, and the tool runs it again. The rules' commands stay beside them on
disk, so the first save after a game is reopened has them, as does the save after a refused one. The entry function
compiles from the library's metadata while its code is still being generated, and the system linker leaves every symbol
for the host to find. A changed manifest, lockfile, configuration, toolchain, asset catalog or path dependency takes the
Cargo path, as does a game with a build script.

**Games share one compiled engine.** A game's Cargo sees one small crate, `crates/sdk`, whose build script tells the
compiler where the engine's compiled crates are. The engine is compiled apart from every game, with its own copies of
what it uses, into a set: a folder under `~/.thrum` for one compiler, one target and one kind of build. A set never
changes, and an edit in a checkout makes another. The tool compiles the script's own code (`crates/sdk/engine.rs`) and
finds the same set without running it, then tells Cargo the answer in the script's place. The shared library that a
saved rule links against is made once in each set. In a release the sets arrive compiled, with the tool of that version, and
`scripts/sdk_release.py` makes one. An editor learns of the engine from the `rust-project.json` that the tool writes
(`tools/thrum-cli/src/editor.rs`), because Cargo sees only the small crate. [The delivery design](../next/deliver.md) holds the reasons. The
examples in this repository name `thrum-engine` itself and compile it with themselves.

**The world moves as an image.** `game/reload.rs` writes the committed world, and the new program compares its shape:
capacity, prefabs, components, resources, then scenes, phases and whether a scene holds 3D space. If they match, the whole image is read, and entity
ids, content ids, families and the solid cells of loaded maps are checked before anything is installed. If anything
fails, the same scene is entered again from its recorded value and the first difference is named. A slider whose range
shrank is clamped and reported. In a match a reload is refused (`T0312`), because every machine must run the same rules.

**What the player keeps goes on too.** The next program starts on the running game's save slots, with the writes still on
their way, and takes over its controls and local settings with the files they are kept in (`hosted/content.rs`).

**A refused save leaves the running game alone.** The candidate is checked before the running world is touched. Files
that changed during the build refuse the candidate too (`rules/warm.rs`), because the proof would be of other sources.

## Recordings

A recording is where the run started and the input each tick admitted (`game/recording.rs`). It starts from a scene, its
seed and its save values, or from a world image when it began after a reload or a test's change. Each tick also holds a
digest. Digests are compared only when the rules' source digest is the same; under other rules the input still plays,
with no claim that the result is equal. Screen events are kept beside the input for tracing and are never part of it.

Replay enters by `step_admitted`, which never reads a device, a save slot or the screen. Keep that: a replay that
sampled anything would pass on the machine that made the recording and fail elsewhere.

- A file is limited to 128 MiB. On the Mac it is written tick by tick, as one line each. A last line cut short is left
  out when the file is read, and a file that cannot take another line ends there while play goes on.
- A development game keeps two segments in memory, of up to 4,096 ticks or 65,536 screen observations each
  (`recording/live.rs`). Mark and rewind reach back at most 120 ticks, alone and paused.
- `recording/trace.rs` answers "what did this press do?" by replaying to the tick before and watching one tick, in a
  separate game. The live game never pays for it.

## Saves

A saved type becomes bytes behind a header with a version, a layout and a checksum (`save.rs`), at most 64 KiB unless
the type asks for more. An older version is read by its own old type and converted (`#[save(from = ..)]`). The layout
is the names and types of the fields (`Data::SAVED_ID`), not how they are declared, and is checked exactly, so a changed
layout without a new version is refused. Slots from before that rule carry `SaveType::FORMER_LAYOUT` and are still read.

- **Restoring is input.** A saved game enters in pieces of at most 512 bytes, or smaller to fit a match's datagram, and
  the scene changes on the tick that has it all. A recording and a late joiner therefore see the same restore.
- **Two owners.** A game slot belongs to the host. A player's own progress (`PerPlayer<T>`) stays on that player's
  machine and travels to the host in 240-byte pieces when they join.
- **Two ways to be written.** A saved resource is written after a commit that changed it (`storage.confirmed`). A
  checkpoint is written when a rule or a frame function asks: its capture function reads the world as just committed.
- **Backends** are memory, a folder on the Mac, iPhone and Linux, IndexedDB in Chrome, and one for replay that writes
  nothing. Folder and browser writes finish later, so a game sees them as still writing. `save/disk.rs` writes a folder's
  files on a thread of its own (temporary file, sync, rename), with the last bytes given for a file winning, and the end
  of the process waits for it. Settings and bindings go the same way (`save/file.rs`).
- **What cannot be read is never overwritten.** The first write to such a slot or file moves the old contents to a name
  beside it, and the game says so once.
- Live saves refuse rewind, because a slot on disk cannot be rewound with the world.

## Matches and prediction

A match sends input. World state crosses only as an image, when a machine joins or returns, or when its digest shows
that it has parted from the host and SESSION repairs it. The host admits everyone's input and every machine runs the
same rules. `game/multiplayer/world.rs` adapts the running game to `thrum-network`'s session, which owns the protocol,
the clocks and up to sixteen seats ([SESSION](../SESSION/DESIGN.md)).

**The first image must be the same game.** `multiplayer/identity.rs` hashes the engine builds, the rule sources, the
schedule and its access, action maps, content, prefabs, scenes and save layouts. A different identity is refused at the
join.

**A small world is played ahead whole.** `multiplayer/ahead.rs` measures what a tick costs this machine and hands it to
SESSION, which [decides](../SESSION/DESIGN.md#the-world-played-ahead). It times the rows of ticks that are stepped
again, for that is what a wrong guess costs. Before there has been a row, half of a lone tick stands for it. That is
hopeful: on a busy Mac a tick in a row took from half to three times as long as a lone one, and in the middle the same.
But a world that proves too dear is given up in half a second, and one that is never tried is never found out. A guess
is an ordinary tick of the running game, and the history that rewinds a solo game takes it back, so nothing has to be
declared, copied or kept apart. What must not be guessed waits: another scene, a save, and an answer to the machine's
own tools.

**What a wrong guess looks like** is `multiplayer/prediction/`:

- **Where things are** (`whole.rs`). The world is right at once. What the player sees keeps its place and its speed, and
  its difference from the world dies away as a critically damped spring does, to a twentieth in a third of a second.
  Easing the place alone was tried, and a car that braked jerked. A thing that a rule put elsewhere at once is not
  eased. The difference is kept for the last two ticks and dies away from tick to tick, not from picture to picture, so
  that a figure walks the way the screen shows and its feet stay where they stand.
- **Which thing is which** (`births.rs`). Things are numbered in the order they are made. So another player's shot that
  a guess did not have takes the number of the player's own, and that one gets the next. The screen therefore knows a
  thing that a guess made by the rule that made it, the player it ran for and what it made. For a rule that runs for each
  player, its place among the things that hand made then settles it. A rule that runs once for everybody makes them in an
  order that anybody can change, and there the nearest within an eighth of a second is the same, as long as it is no
  farther than things move in the ticks played again. Else it is another thing and is not eased. What the screen holds of
  a thing goes with it to its new number (`frame/renumber.rs`): its place, look, trail, marks, sound and figure. Numbers
  that do not depend on who else made something were turned down. They would change every kept digest, and a shot that
  comes a tick later would still be another one. A game's own `Screen` value that holds an `Entity` cannot be found and
  put right, so the book says how to write it.
- **What happened** (`told.rs`). An event is told to the screen once, within an eighth of a second. It is known by its
  kind and all that is in it, but for its measures: every `Num`, and what is made of them. An entity in it counts as the
  thing it is and not as its number. So a bounce that comes a tick later than guessed is the same bounce, and a blow for
  another whole number of points is another blow. What was told in a tick that no picture had reached is dropped with the
  guess and told anew. One that never came has been heard, which is why `Events::confirmed` and `Res::confirmed` give a
  frame function only what the host has confirmed.
- **What was asked.** A command, a pause and an answer to an offer go with the tick the screen stood at, and an answer
  names its card by what is on it as well as by its place (`input/offer.rs`), so that one given to a guess is refused or
  right, and never means another card.

**In a crowd the player's own character runs ahead alone.** `multiplayer/prediction.rs` copies that one character, the
resources its control functions read, and its input, then runs those control functions alone for up to 64 unconfirmed
ticks. When the confirmed world disagrees, the copy is replaced and the input since is run again. The picture eases over
75 ms and never across a teleport. A control function may use its character, its input, `Random`, the level, resources
it only reads, and events it sends. One that takes a query, `Space2d`, a spawn, a rigid body or writes to a resource is
not run alone, because a copy of one character cannot answer a question about the others. Its character then waits for
the host, and the tools say so. That was once refused at startup, and it made a maker mark a line for a match that never
had a crowd.

**An event is shown at its moment.** A tick has two (`frame/events.rs`): what a rule sent because of a button or a
command it read is shown in the first picture after the tick, and everything else as the picture reaches the tick's end,
where what moved is drawn. A blow is so seen and heard in one picture at any rate, and no button answers late.

In a world played ahead a tick has the same two. The events of a character that runs ahead alone are keyed by tick,
player, rule and position (`prediction/emissions.rs`), so the confirmed one does not sound again.

### Hosted play and invite codes

A game that names a match service hosts and joins by code (`multiplayer/service.rs`), and
[MATCH-HOSTING](../MATCH-HOSTING/DESIGN.md) owns that service. The request runs away from the frame loop
(`courier.rs`). The service's address is not part of the identity, and no rule can see it. A host started by the service
keeps a launch contract (`live/contract.rs`): it binds where it was told, prints its ticket first, keeps saves only in
memory, and ends when it stands empty or runs too long. A game with no service joins by a ticket. Chrome can join and
cannot host.

Before a match starts, the solo world is kept as an image. Leaving restores it, with the saved resources and
profile as they were last written in the match (`live/screen.rs`).

## Input and the screen

Devices reach a rule only through an action map. The interface sees an event first, and what it takes never reaches the
game. A button carries a count of presses, not only whether it is held, so a quick tap between two ticks is not lost.
All of a game's shared maps together must fit the session's three axes and 256 bytes of action (`input/frame.rs`,
`T0233`). Solo play has the same limit, so a game cannot outgrow a match unnoticed.

A frame function cannot write the world. It answers an offer, sends a command or makes a request, and each becomes input
of a later tick. The standard lobby is an ordinary scene of the engine's, so its choices travel the same way.

With no window the screen's clock follows the ticks that were run, not the wall clock, so a picture taken after stepping
shows what a player would have seen at that tick.

## Content, art and levels

**Content** is typed RON under `assets/content/`, checked whole before the game starts (`content.rs`). An `Id<T>` is a
hash of the record's file name without its folder, so renaming a file makes a new record. The world digests the id as a
number. Development builds read the records from disk or from the page, so a save needs no compile. Other builds carry
them inside.

**Art** goes through [the cooker](../CONTENT-LOOP/DESIGN.md). The tool writes `src/art.rs`, a constant for every sheet,
clip, sound, track and shader (`tools/thrum-cli/src/catalog.rs`), so a misspelt asset is a compile error. A stale
catalogue is refused by `check` and `export` (`T0612`) and rewritten by `run` and by `check --cook`. Sheets of one kind
and density are packed together. A game has seven slots, because the renderer has eight and the SDK's own shapes take
one.

**A level is a recipe**, a list of maps, rectangles and segments with stable piece ids (`level.rs`). The recipe is in
the digest, and the solid shapes and drawn tiles are built from it. A scene holds 256 pieces unless it asks for more.

**Space** answers from where things are now (`space/query.rs`). Each layer has its own index, rebuilt only when that
layer's collision changed, so asking for the nearest of four heroes does not pay for ten thousand enemies. Colliders
detect and never push. [2D bodies](../SIM-2D/DESIGN.md) move only in a scene that names `physics::step`, and keep all
their state in components and one resource.

**Sound** is presentation. Frame functions say what should be heard, and `sound/output.rs` tells [the
mix](../AUDIO/DESIGN.md) only what changed. A rule asks for a sound by sending an event that a frame function hears.

## 3D scenes

- **A 3D scene is the same game.** Rules, input, saves, replay and the interface do not know the difference. One scene
  that names a `Camera3d` (`frame/camera3d.rs`) makes the whole game 3D: `is_3d` in `game.rs` picks the engine's
  3D frame host instead of the sprite one when the game is prepared, and never again. A reload that would
  change it is refused (`T0216`).
- **The seam is the publication page.** Rules write `Transform3d`, and a rule may change a `Model`: a built-in shape or
  one made from a few numbers, in a colour, a pattern or a picture. Both columns are published at commit, the transform
  with its previous value. `register_picture_columns` names them for both worlds a game can run: its own, and the one a match hands a
  guest. `game/play/hosted/solids.rs` is the only code that turns them into renderer rows, and the renderer never reads
  the world.
- **A row has a stable slot.** Row 0 is the ground, a slab under the camera that reaches past the horizon of the sky's
  round Earth and is laid anew when the camera goes far or high. Each world slot owns one row in the pool of each mesh
  and one row of the material table, so an entity can change shape or colour at any tick with nothing prepared again.
  Each row brings its pose at the page's previous tick as well as at its last one, as a sprite's does, so it blends
  over that one tick however many a picture covers. A teleport gives the row a new life, so nothing blends or smears
  across it.
- **A made shape is its numbers.** `frame/model/shape.rs` keeps each different shape once for as long as the program
  runs, and a `Model` holds the place. A save and another machine get the numbers. `hosted/made.rs` builds its mesh for
  how large it is in the picture. The meshes stand on a shelf of the scene's arena (`MeshRows::with_shelf`), which
  says at once whether one fits, and whose newcomers are whole in the next picture. One that nothing shows gives
  its room to another, and when all are shown every shape is drawn plainer. The patterns are worked out where a
  pixel is lit (`thrum-render`'s `synthetic/laid`), so no mesh is unwrapped. `laid_look` there is the
  one place that says what a pattern looks like, and a maker's own surface would be another case of it.
- **One answer to where a thing stands.** `Standing` in `frame/standing.rs` composes an attached entity's place through
  its parents, 2D or 3D: at this tick through this tick's tree, and at the last tick through the last tick's. So
  attaching and letting go neither flicker nor slide. `Showing` is one picture between the two, with what this screen
  alone does. The rows, a frame query's `Pose2d` and `Pose3d`, the cameras, the lights, the sounds and a test's readings
  all ask it. Traces and match readings ask it of the committed world, which can be ahead of the page
  (`standing::Source`).
- **A row blends in a straight line,** so each picture places over the rows what does not: a predicted character, a
  dressed sprite or model, all that is attached to them, and what swings on a turning parent.
- **A chain costs its length.** `Climb` in `entity/family.rs` works each parent out before its children and once in an
  asking. Standing, the body steps and the spaces use it. An entity that nothing carries does not go through it.
- **A row is a position and a basis.** `RenderRow` in `thrum-render/src/extract.rs` takes the position in 64-bit floats
  and the turned, sized axes apart. Portable numbers become floats here and nowhere earlier.
- **A model from a file is a copy in a list.** The tool cooks each glTF and writes its constants
  (`thrum-cli/src/catalog.rs`). `hosted/props.rs` lists the picture's copies with their clips, and `ModelInstances` in
  `thrum-asset-gpu` draws the list, one draw for each part and pass however many copies there are. Only the generated
  `art.rs` names that code, so a game without models links none of it.
- **The camera belongs to the screen.** `Solids::frame` gives the view and the sky's Sun that the last picture's frame
  functions left. No rule reads either.
- **Collision is the engine's.** `space3d.rs` and `level3d.rs` put [SIM-3D](../SIM-3D/DESIGN.md)'s portable queries and
  its walking move behind `Space3d`, `Level3d` and `Move3d`. A level is a recipe in `State`, and its collision is built
  from the recipe. What a model's file says of its shape, and what a level file holds, comes from
  [the table beside the game's code](../CONTENT-LOOP/DESIGN.md#what-the-rules-know-of-the-files).

- **A level is drawn from its recipe.** `hosted/level_models.rs` gives each piece rows that stand still beside the
  entities', and a terrain a mesh of its own, so an edit writes the pieces that changed and nothing else.
  `hosted/props.rs` shows a piece that is a file's model with the entities' models.

Limits: every entity is visited for every page. A scene's models are resident while it runs, with those of the scenes that may follow it (`game/play/hosted/loading.rs`), and a page still fetches every model's file at its start.
[The roadmap](../ROADMAP.md#2-what-an-ambitious-3d-game-misses) says what 3D games need next.

## The tool

`thrum` is a crate apart from the engine it drives. It refuses an SDK that does not match itself (`source.rs`), because
the two share the digests, the dev link and the launch options. Every command and agent tool is one entry in
`command_table.rs`, with its help and schema, and a second entry with a taken name is refused. The review, playtest,
bench and bake folders each contribute their own entries.

### The dev link

A game built with the `dev` feature answers questions over a loopback socket, or through its own page in Chrome
(`crates/thrum/src/dev/wire.rs`, `game/dev.rs`). Reads come from the committed world between ticks. **Every change is
input**: a dev edit is admitted at a tick, recorded, and reaches everyone in a match. A second way to change the world
would break replay without any test noticing. No export has the link: `export.rs` resolves the features first and
refuses a game that turned `dev` on itself. Engine scenes answer the same protocol from `thrum-app`
([HOST](../HOST/DESIGN.md#the-tools-reach-a-scene-through-one-link)).

### The tools page

The page and the agent are both clients of one broker in the tool (`tools_page.rs`, `tools_page/broker.rs`), so they can
watch one game at once. The server binds to loopback, checks the `Host` header, and takes requests only from its own
origin. It writes its address to `target/.thrum-tools` for others to find, and an agent's own game leaves that file to
the game that a person has open. The broker allows 8 clients and 32 requests
in flight, and drops a silent page after 3 seconds.

**What is tuned by hand** is one list (`tools_page/changes.rs`), kept in the broker because every client's edit passes
through it. Before a first edit the broker asks the game what the value was and which line made its owner. A second thread
(`changes/keeper.rs`) reads the maker's files, so a save of theirs never waits on the link. `written.rs` parses the source with
`syn`, follows a value through constants, `let`s, functions without arguments, the maker's own constructors and the row
of a table, and replaces the bytes of that one number. On the way it notes how many places read each name, which is
counted once for each save, and what type a number without a point has there. A line that made an entity is followed through every save since. Anything else is refused with
the place that works it out, and what would change more than was asked is refused once with what that is. A change's
number is new with every step, so nobody undoes or keeps what he has not seen. The sky, camera and exposure of a scene
have no owner in the world, so the game holds what was tuned of them (`game/dev/tuned.rs`) over a restart and a rebuild,
until the source says it.

### What the tool says about itself

Everything an agent asks the tool about itself comes from one table of commands (`command_table.rs`): `thrum <command>
--help`, `thrum describe`, the names `thrum docs` looks up, MCP's tools, and the check that a call fits its schema
before it runs. So an entry gives each flag and argument a description, its choices and its shape, and the tool's tests
refuse one that does not. A name taken twice is refused when the tool starts. A refusal has one shape
and a code from one list (`refusal.rs`), whether a command or an MCP tool gives it.

**Whether a game can do something** is answered from the book, in anybody's words (`reach.rs`). The tables of
[How do I](../../sdk/howto.md) say what to use for a task and for a word from another engine, and
[What is not built](../../sdk/not-built.md) says what is missing and what there is instead. The line of code beside a yes
is the example in the item's own documentation, which the SDK's tests compile. Words are compared by their
root, and a question that no row speaks for is held against the public items. A yes that leaves words of the question says
`partly` and names them, and rows that only share words are `nearest` and answer nothing.

The tests in `reach/` fail when a row names something the SDK lacks, a member of the wrong type included, and when it calls
something missing that has a public item, a command or a flag. A word that an item only shares, as `Weather::rain` is a
number that nothing draws, is excused for that item by name (`SHARED`). So whoever builds split screen moves its row. The
tests compare names: what is built under an unrelated name still needs somebody to read the page. What each capability has proved is [another page](../../design/MATURITY.md), for the engine's
own people.

**A client reads `tools/list` into every conversation,** so it is kept short: the tools used most, without what the server
checks anyway, and with an example in place of a deep shape (`CommandTable::listed_tools`). The tool `more` names the rest
and calls them.

### The agent link

`thrum mcp` starts a game with no window, in a Mac window or in Chrome, or attaches to one already running (`mcp.rs`).
Its game starts paused and moves only when stepped, so an agent's pictures do not depend on how fast it thinks. The
hold is the game's own pause switch, but the screen is not shown it (`ScreenState::tool_hold`), so the game's `Pause`
means the same as for a player. A recording keeps `tool_hold` beside each commit, so a trace draws the same screen.

- **An answer is about what was submitted.** `reload` returns after the game has drawn the new generation, so the next
  picture shows the change. A picture is the submitted frame, never a second rendering.
- **A tool has a player's hands** (`game/dev/hands.rs`). `screen` passes a press through the pictures a player's would:
  one shows the control, the press is routed through the interface's own hit test, the next picture's frame functions
  read it, ticks pass unless the game itself is paused, and the answer is the screen that came of it.
- **A run without a window leaves nothing on the player's machine.** It opens no sound output and no pad, and keeps its
  slots in the project. The mix is pulled by the screen's clock and dropped, so its counts are still true.
- **A picture after a jump is built up again.** A 3D picture leans on the ones before it. After four or more ticks that
  no picture showed, the history is cut and a waiting picture is taken eight frames later, unless its costs were asked
  for. A picture up to eight ticks on is drawn tick by tick instead. A held game goes on building its picture for 96
  frames while nobody asks, and then rests.
- **An experiment replays one approach.** It marks, steps up to 120 ticks with up to 32 actions, takes up to 12 stills
  and rewinds. When a save waits and nothing is kept to compare with, it plays the old build first. The same moment is then
  compared with the new code: the picture's part that changed, and every field that differs (`mcp/experiment/different.rs`).
- **The same turn is the same picture.** The two pictures can be compared because neither owes anything to what was drawn
  before it: each begins a new history, whose jitter sequence starts again at a cut. A mark keeps the screen's clock and
  a copy of the figures' bodies with their cloth, a rewind puts them back, and a reload in place hands them on. A new
  page has no bodies to go on with, so in Chrome a mark and the still that starts a turn begin them anew.
- An attached agent can read, step and edit, but cannot reload: the session that started the game owns its build.

### Export

`export.rs` builds in release from the locked graph, with content and the rules pass compiled in, into a staging folder
that replaces the old export only when it is complete. The Mac gives an app, Chrome a folder with relative addresses,
the iPhone an app, and the server a Linux host built without default features. Paths of this machine are removed.
A player fetches Chrome's program each time, so a game whose scenes are all 2D is compiled for it with
`--cfg thrum_flat`: `thrum_render::solid::Solid`, which boxes each part that draws 3D, then has no value, and the
linker leaves out what only those parts reach. A 2D game's program falls from 9.7 to 6.2 MB, and from 3.6 to 2.4 MB
with gzip. A shader that 2D scenes come to need is named in `Shader::draws_2d`, and a debug build refuses one that is not.

## Decisions

- **Rust only, with no scripting layer.** A script would be a second language with its own debugger and its own way to
  break replay. Fast reload gives what scripting was wanted for. Patching single functions was rejected too, because a
  changed layout corrupts the world silently.
- **Input-only replication.** Sending state would suit private information or an outside simulation, but it would cost
  bandwidth for every entity and a second model of what a game is. Solo play, replay and matches share one proof
  instead.
- **Rules in written order, each seeing the last one's edits.** A parallel schedule with deferred edits is faster on
  paper, and makes "why did this happen?" depend on the scheduler. The cost is a barrier after each rule.
- **A typed wall between rules and the screen.** Floats, cameras and settings live on one side and portable numbers on
  the other. Sharing one mutable world with the renderer was rejected, because the first camera read inside a rule
  breaks every match.
- **Prefabs and scenes are Rust, and tuning is content.** The compiler checks what a thing is made of, and data changes
  without a build. There is no visual editor format to keep in step.
- **The first character belongs to a player**, so a solo game becomes a match without rewriting its movement.
- **A feature adds names and changes none.** The core (scenes, rules, resources, offers, frame functions) is settled. If
  a request needs a core meaning changed, take it to the owner.
- **What a leading engine gives its users, Thrum provides.** A game should not build it alone. Compare with Godot,
  Unity, Unreal and Bevy before deciding whether a request belongs to the engine or the game.

## What was tried and failed

- **Time limits on steps of the rules check** failed correct games on a busy Mac. The check has none.
- **Passing the rules digest through the compiler's environment** in development made Cargo rebuild on every rule edit.
  Development games read the pass from disk or the page.
- **Compiling a copied file with an old modification time** reused a stale build. The game's code hash is now an input
  of the development build.
- **Keeping the world when only a map's name matched** let a save move walls under the player. Solid cells are compared.
- **Comparing components before prefabs** blamed an engine column when a game deleted its last prefab.
- **Building Chrome's library and its small `main` as two targets** left both stale on every save. A plain forwarding
  `main` is compiled as one development library.
- **Stripping every wasm symbol** removed the section `wasm-bindgen` reads to choose its calling convention. Only debug
  information is stripped.
- **Resetting the interface after a reload** drew text at half size on a dense display. The last display metrics are
  kept.
- **Letting the wall clock drive a stepped session** piled every short effect of 600 ticks into one picture.

## Known limits

- **A comment can change a world's layout.** The `Data` derive writes a field's doc comments, attributes and visibility
  into `SCHEMA_ID`, which names a world's columns, so editing one makes a reload enter the scene again and refuses a
  recording that starts from a world image. Saves and a recording's inputs use `SAVED_ID`, which leaves them out.
- **A binding's kind is not checked.** `#[bind(..)]` refuses a name that does not exist, but `Keys::WASD` on a `Button`
  compiles and never fires.
- **The world steps on the frame thread** (`World::is_threaded` is false), so a heavy tick also costs a picture.
- **A level with too many tiles shows holes.** Drawn tiles share a pool of the entity capacity plus 2,048 and the
  particle capacity (`TileRows` in `extraction.rs`). The game counts the ones it leaves out and says so once.
- **A ray, sweep or `move_shape` tests every body on its layers.** Only area questions and
  `nearest` with a radius use the grid.
- **In a crowd, prediction covers one character.** Its shots, its contact with other players and its rigid body wait for
  the host there.
- **An iPhone** cannot host a match and writes no recording to a file.
