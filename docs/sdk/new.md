# Make a game from a template

Start in a directory where you keep your projects. The `new` command writes a new
directory named after the game. It refuses to overwrite an existing one, and the
name must be a Cargo package name: a letter, then letters, digits, `-` or `_`.

```sh
thrum new starboard --template 2d
cd starboard
thrum check
thrum run
```

Without `--template` you get the `2d` template. There are eight:

| Template | What it starts with |
|---|---|
| `thrum new starboard --template 2d` | A ship you steer left and right with the keys. |
| `thrum new runner --template platformer` | Two tile levels, jumping, checkpoints and a level file. |
| `thrum new crowd --template top-down` | A hero, a following crowd and a status display. |
| `thrum new island --template 3d` | A 3D island to climb, seen from behind, with embers to gather and a beacon to light. |
| `thrum new marble --template 3d-empty` | A floor, a Sun, a camera and one ball that falls: a 3D game with nothing to take out first. |
| `thrum new cloister --template first-person` | A 3D courtyard seen through the eyes, with sparks to throw at its lanterns. |
| `thrum new night --template stealth` | A walled court at night, seen from behind: carry a bell out of the house, through its two doors, past two guards who look and listen. |
| `thrum new arena --template multiplayer` | A game that plays alone or as a match of several players. |

The game is named after its folder: `thrum new marble-run` makes Marble Run. The name is in `Game::new` in
`src/lib.rs`, so change it there.

Each game has the same layout:

- `src/lib.rs` describes the game: its scenes, what each scene starts with, and
  the frame functions that draw the interface.
- `src/rules.rs` is the rules module. Every function that changes the world
  lives here, so the same rules run in a test, on the Mac, in Chrome and in a match.
- `assets/` holds the art and content you edit. The tool cooks it when the game
  runs and writes `src/art.rs`, which names each sheet and clip.
- `tests/game.rs` starts the game without a window, so `cargo test` checks it.
- `Cargo.toml` pins the SDK to the revision the tool was built for.
- `Cargo.lock` starts from the versions this engine is tested with. Commit it
  after the first `thrum check`, which drops what the game does not use.
- `rust-toolchain.toml` names the exact Rust this version of Thrum is tested
  with, for `thrum`, a plain `cargo` and your editor alike. rustup downloads it
  if you do not have it, and a newer Rust on your Mac changes nothing.
- `rust-project.json` tells [your editor](manifest.md#your-editor-knows-the-engine)
  about the engine. `thrum` writes it, once the engine has been compiled here.
- `AGENTS.md` tells an agent working on the game where to start: `thrum docs`
  for this book, `thrum check` and `thrum mcp`.

[Pin the SDK in your game](manifest.md)
