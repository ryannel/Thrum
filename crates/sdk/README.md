# Thrum

A game engine for 2D and 3D games in Rust. This is the one crate a game names:

```toml
[dependencies]
thrum = { path = "../thrum/crates/sdk" }
```

It holds no engine code. Its build script compiles the engine once for each compiler and target, in `~/.thrum`,
and every game on the computer uses that. `thrum docs` prints the book.
