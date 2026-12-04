# 3. Pin the SDK in your game

A game depends on one engine package. For a version available in your registry,
this is enough to use the released GPU backend:

```toml
[dependencies]
thrum-engine = "0.1.0"
```

Rust code imports `thrum` with either source. A registry template turns on
`pinned-metal` and adds the two patch lines below. Remove the feature and the
patch table together to use the released backend on Mac and Chrome.

For a Git-based SDK, use this dependency line and its patches. Replace each
`REVISION` with the full ID printed by `thrum --version`. The Git tool's
templates fill these lines in.

```toml
[dependencies]
thrum = { package = "thrum-engine", git = "https://github.com/ryannel/Thrum.git", rev = "REVISION", features = ["pinned-metal"] }

[patch.crates-io]
wgpu-core = { git = "https://github.com/ryannel/Thrum.git", rev = "REVISION" }
wgpu-hal = { git = "https://github.com/ryannel/Thrum.git", rev = "REVISION" }
```

Commit the game's `Cargo.lock` once Cargo resolves it. To update a Git-based
game, move all three revision values together. To update a registry game,
update the dependency version and, if enabled, the patches for that version.
Install the matching [tool](install.md). `thrum check` reports the resolved
backend and refuses an opt-in without its patches. When moving a game from the
released backend to the pinned Mac backend, add the feature and both patches.
If Cargo reports a wgpu version conflict, keep the game's lockfile and update
only wgpu's core selection:

```sh
cargo update -p wgpu-core --precise 30.0.1
thrum check
```

The Chrome runner never needs the Metal patches, even if the feature is present.

[Add your first sprite](sprites.md)
