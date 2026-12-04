# 1. Install Thrum

Install stable Rust with Cargo and Clippy. For a release available in your
registry, install the same version your game uses.

```sh
cargo install thrum-cli --version 0.1.0
```

The registry release has not been published yet. To use the checkout workflow,
choose a full commit ID from the Thrum repository in place of `REVISION`. If you
already have a Git-based game, use the revision in its manifest.

```sh
cargo install --locked --git https://github.com/ryannel/Thrum.git --rev REVISION thrum-cli
thrum --version
```

Cargo installs the command as `thrum`. Its version display identifies the engine
revision the tool is built for. No Python or engine checkout is needed.

[Make a game from a template](new.md)
