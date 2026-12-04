# Thrum

Thrum is a Rust game SDK with deterministic rules that can run with or without a window.

The package is `thrum-engine`. In Rust, import it as `thrum`.

```toml
[dependencies]
thrum-engine = "0.1.0"
```

Once the release is available in your registry, install the matching authoring tool:

```sh
cargo install thrum-cli --version 0.1.0
thrum new first --template 2d
```

From inside `first`, run `thrum check`, then `thrum run` on Mac or
`thrum run --web` for Chrome. The template opts into the pinned Mac backend.
To use the released wgpu backend, remove `pinned-metal` and the
`[patch.crates-io]` table from the game manifest.

The same rules can run in a test without a window:

```
use thrum::prelude::*;

let first = Game::new("First game").scene(|_: &mut Scene| {});
let mut game = first.test()?;
game.step()?;
# Ok::<(), thrum::Error>(())
```

- `play` (default) adds the platform game runner and rendering.
- `ui` (default) draws the interface. Rules and interface descriptions still build without it.
- `dev` enables the tool's local connection for inspecting a development game.
- `pinned-metal` opts into native Mac pipeline preparation. It requires the two patches
  written by the template and changes nothing on the browser target.
