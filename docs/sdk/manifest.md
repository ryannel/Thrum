# 3. Pin the SDK in your game

A game in its own repository depends on `thrum` alone. Until Thrum is packaged,
the manifest pins the SDK and its two patched GPU backend crates to one Git
revision. Replace each `REVISION` with the full commit ID printed by
`thrum --version`. New templates already fill these lines in.

```toml
[dependencies]
thrum = { git = "https://github.com/ryannel/Thrum.git", rev = "REVISION" }

[patch.crates-io]
wgpu-core = { git = "https://github.com/ryannel/Thrum.git", rev = "REVISION" }
wgpu-hal = { git = "https://github.com/ryannel/Thrum.git", rev = "REVISION" }
```

Commit the game's `Cargo.lock` once Cargo resolves it. To move forward, move all
three revision values together, update the lockfile with Cargo and install the
tool at the same new revision using the [install command](install.md). The tool
reports both identities if they do not agree.

[Add your first sprite](sprites.md)
