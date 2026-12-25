//! Counts directory-sized allocations in windowless family rules.

use std::cell::Cell;
use thrum::prelude::*;

thread_local! {
    static WATCH_BYTES: Cell<usize> = const { Cell::new(0) };
    static ROOT_SIZED: Cell<usize> = const { Cell::new(0) };
}

/// The program's allocator says how much it was asked for.
pub(crate) fn observe(bytes: usize) {
    let _ = WATCH_BYTES.try_with(|watch| {
        if bytes == watch.get() {
            ROOT_SIZED.set(ROOT_SIZED.get() + 1);
        }
    });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn arm(query: Query<'_, Entity>) {
    let count = query.count() as usize;
    assert!(count >= 32);
    ROOT_SIZED.set(0);
    WATCH_BYTES.set(count * size_of::<(Entity, u32)>());
}

fn control() {
    WATCH_BYTES.set(0);
    assert_eq!(ROOT_SIZED.get(), 0);
}

fn family(_: Family<'_>) {
    control();
}

fn structural(_: Entities<'_>) {
    control();
}

#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
pub(crate) fn play() -> Result {
    for count in [32, 128, 256] {
        let mut game = Game::new("shared live directory")
            .max_entities(count)
            .scene(move |scene: &mut Scene| {
                scene.on_enter(move |mut entities: Entities<'_>| {
                    for _ in 0..count {
                        entities.spawn(());
                    }
                });
                scene.rules((arm, control, arm, family, arm, structural));
            })
            .test()?;
        game.step_ticks(2)?;
        println!(
            "{count} independent roots: zero directory-sized allocations for Family, Entities and the control"
        );
    }
    Ok(())
}
