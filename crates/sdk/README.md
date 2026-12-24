# Thrum

A game engine for 2D and 3D games in Rust. This is the one crate a game names:

```toml
[dependencies]
thrum = { path = "../thrum/crates/sdk" }
```

Its build script finds the compiled engine in `~/.thrum`, and every game on the computer uses that one. From a checkout
or a Git revision the script compiles it, once for each compiler and target. A release from a registry brings it already
compiled, through the `thrum` command. `thrum docs` prints the book.
