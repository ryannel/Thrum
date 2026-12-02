# 5. Write your first rule

Put world-changing functions in `src/rules.rs`. A rule receives just the data
it needs. This one moves the player-controlled ship horizontally. It uses
`Num` and the tick duration so the same input gives the same movement in a
test, on the Mac and in Chrome.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Pilot {
    #[bind(Keys::A_D, Keys::LEFT_RIGHT)]
    steer: Axis,
}

fn steer(ship: &mut Transform2d, pilot: &Pilot, tick: Tick) {
    ship.position.x += pilot.steer * Num::from(9) * tick.dt();
}
```

The template declares the module with `rules_module!(crate::rules)` and
attaches the function with the scene player's `control` method.
Run the startup and portable-rules checks without opening a window.

```sh
thrum check
```

[Run on the Mac and in Chrome](run.md)
