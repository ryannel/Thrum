# Working on this game

Read Thrum's book with `thrum docs`, which prints the chapters for the SDK version this tool was
built for. `thrum docs <name>` answers about a chapter, an SDK item, an error code or a command,
such as `thrum docs rules`, `thrum docs Query` or `thrum docs T0305`, and `thrum docs --search <words>`
finds the right name. Before you plan on something, ask whether a game can do it, in any words:
`thrum describe capabilities split screen` answers yes with what to use, or no with what there is instead. Check the game with
`thrum check`, and look into a running game with `thrum mcp`, whose `catalog` tool returns the
game's own scenes, components, actions and settings.

Add `--message-format json` to a command for one JSON document. A refusal always has `error` and
`error_code`.

`scene.pause_menu(PauseMenu::new())` gives the player a pause and their options: sound, keys, picture and
accessibility. Values the player should choose go in `.options::<..>()` or `.local_options::<..>()`, which that menu
shows and keeps. `.settings::<..>()` is for values you tune, and an exported game never shows them.

The game description is in `src/lib.rs`. Keep world-changing functions in the declared
rules module at `src/rules.rs`. Put your authored sheets and images under `assets/`.

Use `thrum check` to validate startup and the rules. Use `thrum run` on macOS and
`thrum run --web` for Chrome. The tool cooks the assets and writes `src/art.rs`, and
`thrum check --cook` does so with no window.

Use `thrum mcp` to start a solo game with `{"target":"offscreen"}`. It has no window and no loudspeaker, and keeps its saves
under `target`. Read the screen with `screen` and `{}`, and play with `{"key":["Enter"]}`, `{"click":"Resume"}` or
`{"pad":["START"]}`. Step to a useful tick.
To hear the game, run `thrum listen` or call `listen` with `{"ticks":300}`: how loud, what clips, what was heard and what
hid it. `thrum docs sound` has stand-ins for sounds you have no recording of.
To compare a turn, call `experiment` with `{"frames":[0,3,6],"actions":[{"map":"Pilot","field":"steer","edit":{"kind":"steer","x":1},"ticks":6}]}`,
using your game's action names. It returns submitted pictures and rewinds the paused world.
Save a change, then call `experiment` with `{"pairs":true}` for both versions or `{}` for the new pictures.
Use `{"frames":[0]}` for a still. Keep the winning change in source.
To find out what a rule or a number does to play, write a scenario in `src/playtests.rs`, register it with
`.playtest(..)` and run `thrum playtest --compare feel.jump_speed=14,16`, or call MCP `playtest`. It plays every
seed with no window, says which value is better and how sure that is, and records the seeds worth opening.
`thrum docs Playtest` shows a scenario.
To use the automatic watcher in `thrum run`, start with `{"target":"attach"}` in this folder and pause first.

For a manual check in an owned session, call `reload` and inspect `world`, `tick` and `reason` before using old IDs.
Step once for a new rule to act, or call `picture` immediately for a visual edit.
Set `"auto_reload":true` at start to check for saves before each step and picture.

Follow a committed input through UI, rules and the screen with MCP `trace_input`.
For one live turn, pass just `{"tick":42,"ticks":44}` for the starting controls, changes and digests.
Read this before rewinding. The changes use the same zero-based offsets as `experiment`.
Pass `tick` and `pictures: true`, or run `thrum trace play.thrum-rec --tick 42 --pictures target/trace` on a saved run.
For an action you sent with MCP `input`, omit the trace's `input` argument.
A fresh `key:S` probe checks what the keyboard would do, including while paused.
Use `thrum trace --live --tick 42` in the game folder for the running session.
