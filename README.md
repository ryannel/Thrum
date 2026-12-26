# Thrum

> **Thrum has moved to [thrum-engine/thrum](https://github.com/thrum-engine/thrum).** Since 26 December 2026 all work happens
> there. This repository keeps the history up to that day, and a game that names it goes on building.

An AI-first, native-first game engine in Rust, for 2D and 3D. A person or an agent can find what the engine offers, change a
game and see the result in seconds, and look inside it while it runs. Games run natively on Apple hardware, using what each
device can do, and in Chrome on WebGPU.

- **Rules that replay.** A game's rules are plain Rust functions. The same rules run in a test, on the Mac, in Chrome and in
  an online match, and a recording plays back exactly.
- **Agents as players and builders.** `thrum mcp` starts a game, steps it, reads and edits its world, and photographs it.
- **A strong picture.** Physical skies, volumetric clouds, water, forests, dynamic lights and ray tracing where the device
  has it.

2D games are in good shape. 3D is strong in the renderer and new in the public SDK.
[The roadmap](docs/plans/ROADMAP.md) says what comes next.

## Make a game

Making your own game? Start with [Make a game with Thrum](docs/sdk/README.md). You need Rust from
[rustup](https://rustup.rs) and no checkout of the engine. Nothing is in a registry yet, so put a full commit ID from this
repository in place of `REVISION`.

```sh
cargo install --locked --git https://github.com/ryannel/Thrum.git --rev REVISION thrum-cli
thrum new starboard
cd starboard
thrum run
```

**An agent** needs only the installed tool. `thrum describe capabilities split screen` says whether a game can do something,
in any words, `thrum docs <word>` answers about one thing or prints a chapter of the book, and `thrum mcp` plays and inspects the running game.

## Work on the engine

Install [`rustup`](https://rustup.rs), and Python 3.11 or later. On Windows, use Git Bash for `./dev`, or `./dev.ps1`.

```sh
rustup toolchain install   # the Rust that rust-toolchain.toml names
rustup target add wasm32-unknown-unknown aarch64-apple-ios-sim
./dev starter      # a lit scene that reloads as you edit it; add --web for Chrome
./dev quick        # checks what you changed
```

1. [AGENTS.md](AGENTS.md) is how work runs here, for people and agents alike.
2. [The roadmap](docs/plans/ROADMAP.md) says what to pick up, and [where things live](docs/plans/ARCHITECTURE.md) which crate
   and which design it is in.
3. [CONTRIBUTING.md](CONTRIBUTING.md) has the commands, the tests and the checks.

[All documentation](docs/README.md) is one page of links.
[Where imported work came from](docs/provenance/IMPORT.md) is recorded too.
