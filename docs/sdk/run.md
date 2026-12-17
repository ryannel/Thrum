# 6. Run on the Mac and in Chrome

On a Mac, run from the game's folder. The default target is the Mac window.

```sh
thrum run --mac
```

To play in Chrome, add the `wasm32-unknown-unknown` Rust target and install the
matching `wasm-bindgen-cli`. If either is missing the tool prints the
installation command. Open the loopback address the tool prints.

```sh
thrum run --web
```

Two games can need different versions of `wasm-bindgen`. Thrum checks the
one on `PATH` first. If it doesn't match the game, Thrum looks for the exact
version under `$CARGO_HOME/thrum/web/<version>/bin`. Cargo home defaults to
`$HOME/.cargo`. Run the printed `cargo install` command once for a missing
version, then retry the same launch. You can keep the other game's tool and
both lockfiles. The same lookup applies to `thrum mcp`.

In the ship template use A/D or the left and right arrow keys. The tool watches
the authored assets and recooks a saved sheet image. Use the same game entry
point to take an offscreen picture of a submitted Mac frame.

```sh
thrum shot frame.png
```

## Record a run and replay it

From a game with checked rules, record solo play on Mac and replay the same
admitted inputs in Chrome.

```sh
thrum run --mac --record roof.run
thrum run --web --replay roof.run
```

Use the same recording in a test with `game().play_recording("roof.run")?`.
It returns the test game at the final committed tick. With the original rules,
it checks the digest at every committed tick. After a compatible rule edit,
the test can check what those same inputs do under the new rules. Replay uses
the recording's starting progress and does not write to the live slots.

## Save a checkpoint and keep player progress

Register a capture with `Game::save` or `Game::save_if`. A rule can request it
with `Saving::request::<T>`, and a pause menu can use `Saves::can_save::<T>`
and `Saves::save::<T>`. Check `Saves::status(slot)` before telling the player
the write has finished. To continue, use
`request.scene(course).restoring::<T>(slot)` and read the save with
`Restored<T>` in the scene's entry rule.

Use `Game::profile::<T>(slot)` for a player's own progress and
`Game::saved::<T>(slot)` for a saved game resource. Solo play reads both before
the first tick and writes changes from committed ticks. Chrome keeps the slots
in its storage for that origin. Keep save versions and their conversions in
the rules module so a later build can read an older slot.
