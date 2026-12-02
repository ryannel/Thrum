# 1. Install Thrum

Install stable Rust with Cargo and Clippy. Choose a full commit ID from the Thrum
repository and use that ID in place of `REVISION`. If you already have a game,
use the ID in its manifest rather than the top of the engine's main branch.

```sh
cargo install --locked --git https://github.com/ryannel/Thrum.git --rev REVISION thrum-cli
thrum --version
```

Cargo installs the command as `thrum`. Its version display identifies the engine
revision the tool is built for. No Python or engine checkout is needed.

[Make a game from a template](new.md)
