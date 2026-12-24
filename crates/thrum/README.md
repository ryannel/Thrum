# Thrum

Thrum is a Rust game SDK with deterministic rules that can run with or without a window.

This is the engine's own crate, `thrum_engine`. A game does not name it. It names [the `thrum` crate](../sdk/README.md),
which brings this one compiled. The examples below and in the items' documentation read as a game's code does.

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
- `pinned-metal` opts into native Mac pipeline preparation. It needs this repository's patches to wgpu and changes
  nothing on the browser target.
