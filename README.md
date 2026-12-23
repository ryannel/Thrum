# Thrum

An AI-first, native-first game engine in Rust, for 2D and 3D. A person or an agent can find what the engine offers, change a
game and see the result in seconds, and look inside it while it runs. Games run natively on Apple hardware, using what each
device can do, and in Chrome on WebGPU.

- **Rules that replay.** A game's rules are plain Rust functions. The same rules run in a test, on the Mac, in Chrome and in
  an online match, and a recording plays back exactly.
- **Agents as players and builders.** `thrum mcp` starts a game, steps it, reads and edits its world, and photographs it.
- **A strong picture.** Physical skies, volumetric clouds, water, forests, dynamic lights and ray tracing where the device
  has it.

2D games are in good shape. 3D is strong in the renderer and new in the public SDK.
[The roadmap](docs/plans/ROADMAP.md) says what is being worked on, and [the vision](docs/plans/VISION.md) where it is going.

## Make a game

Making your own game? Start with [Make a game with Thrum](docs/sdk/README.md). You need stable Rust, and no checkout of the
engine. Put a full commit ID from this repository in place of `REVISION`, because nothing is in a registry yet.

```sh
cargo install --locked --git https://github.com/ryannel/Thrum.git --rev REVISION thrum-cli
thrum new starboard
cd starboard
thrum run
```

`thrum docs` prints the same book in the terminal.

## Work on the engine

Install stable Rust through `rustup`, and Python 3.11 or later.

```sh
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
rustup target add --toolchain stable wasm32-unknown-unknown aarch64-apple-ios-sim
./dev starter
```

`./dev starter` opens a rock on lit ground under a physical sky, with sliders for the Sun, and reloads its assets when you
save them. Add `--web` for the same scene in Chrome. On Windows use Git Bash for `./dev`, or `./dev.ps1` from PowerShell.

Read [the contributor instructions](AGENTS.md) and [how to build, test and check](CONTRIBUTING.md), then
[where things live](docs/plans/ARCHITECTURE.md). [Engine scenes](docs/ENGINE-SCENES.md) covers scenes written against the
engine's own crates. `examples/v1-game` is the engine's proving ground, with frozen content that its checks compare against.
The V1 game itself lives in the games repository, and `python3 scripts/game_gate.py v1-game mac --exit` builds and checks it
against this checkout.

## More to read

[All documentation](docs/README.md) · [Engine design](docs/design/README.md) ·
[What each capability has proved](docs/design/maturity.json) ([how to read it](docs/design/MATURITY.md)) ·
[Where imported work came from](docs/provenance/IMPORT.md)
