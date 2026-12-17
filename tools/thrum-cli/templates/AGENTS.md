# Working on this game

The game description is in `src/lib.rs`. Keep world-changing functions in the declared
rules module at `src/rules.rs`. Put your authored sheets and images under `assets/`.

Use `thrum check` to validate startup and the rules. Use `thrum run` on macOS and
`thrum run --web` for Chrome. The tool cooks the assets and writes `src/art.rs`.

Use `thrum mcp` to inspect a development game, step its rules, or take a picture.

Follow a committed input through UI, rules and the screen with MCP `trace_input`.
Pass `tick` and `pictures: true`, or run `thrum trace play.thrum-rec --tick 42 --pictures target/trace` on a saved run.
Use `thrum trace --live --tick 42` in the game folder for the running session.
