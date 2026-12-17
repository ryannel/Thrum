# Working on this game

The game description is in `src/lib.rs`. Keep world-changing functions in the declared
rules module at `src/rules.rs`. Put your authored sheets and images under `assets/`.

Use `thrum check` to validate startup and the rules. Use `thrum run` on macOS and
`thrum run --web` for Chrome. The tool cooks the assets and writes `src/art.rs`.

Use `thrum mcp` to start a solo game with `{"target":"offscreen"}`. Step to a useful tick.
After saving, call `reload` and inspect `world`, `tick` and `reason` before using old IDs.
Step once for a new rule to act, or call `picture` immediately for a visual edit.
Set `"auto_reload":true` at start to check for saves before each step and picture.

Follow a committed input through UI, rules and the screen with MCP `trace_input`.
Pass `tick` and `pictures: true`, or run `thrum trace play.thrum-rec --tick 42 --pictures target/trace` on a saved run.
For an action you sent with MCP `input`, omit the trace's `input` argument.
A fresh `key:S` probe checks what the keyboard would do, including while paused.
Use `thrum trace --live --tick 42` in the game folder for the running session.
