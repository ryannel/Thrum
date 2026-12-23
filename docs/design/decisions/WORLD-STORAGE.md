# The world is stored in Thrum's own columns

**The choice.** `thrum-core` keeps entities in columns it owns (`crates/thrum-core/src/sim/column_store.rs`), not in a
library such as hecs or Bevy's ECS. A game registers its component types and reaches them through typed queries and
checked handles. No storage type, row number or library name reaches a game, a save, a cooked file or a match.

**What the engine needs of storage, and a library did not give together:**

- **A tick that commits whole or not at all,** with an undo record that holds only the old values of what changed
  (`undo.rs`). Rewinding a few ticks costs what those ticks changed and not the size of the world.
- **Published pages** that copy only changed rows ([C02](../CONTRACTS.md#c02-time-and-committed-state--f1-coordinator-w1-world)).
- **One order on every machine.** Lists that leave the store, digests and image bytes follow slot order. An ECS that
  orders entities by archetype changes the order when an entity gains a component.
- **Moving things packed together.** A world may name one component whose activity sorts rows, so that still entities are not
  visited (`select_activity_partition` in `schedule.rs`; the proving ground uses it and the SDK does not). A row that moves
  is not a change to its entity, so compare entities by slot and generation and never by row.

**What lost.** hecs carried an early version and was correct. In a prototype with 10,000 and 100,000 entities, a tick with
its page took 17 and 143 µs at the 95th percentile in owned columns, and 27 and 246 µs in hecs (M3 Max, November 2026).
That prototype left out handles, scheduling and full pages, so it shows the direction and not the engine's speed. Bevy's
ECS brought a scheduler and many dependencies that would sit beside ours. Keeping whole copies of the world for rollback cost
far more than the tick itself.

**Threads are an option, and the answer never depends on them.** An SDK game's rules run one after another, and each sees
what the last one wrote (`new_published_with_rule_boundaries` in `runtime.rs`). Only the rows inside one rule's `par_each`
spread over native workers. A game on `thrum-core` alone can also run systems together, in waves worked out from what each
declares. A browser runs everything on the calling thread. `ExecutionMode::RayonForced` is for tests: it splits what
`Rayon` leaves whole, and both must commit what `Serial` does (`crates/thrum-core/tests/g2s_chunked_kernel.rs`). So merge
results in a stable order, and never add up floats in the order that workers finish.

- A `par_each` under 128 rows stays on the caller in every mode (`runtime/scoped_workers.rs`). A test of threads needs more.
- Splitting page capture never won a measurement, so asking for Rayon does not turn it on (`PARALLEL_CAPTURE_CROSSOVER` in
  `runtime.rs`).
- Extracting the picture on a third thread of its own was built and removed. No game used it, and it was a third owner of
  scheduling beside the world and the renderer.

**What would change this.** A library that gives atomic ticks, sparse undo, stable order and changed-row publication, and
wins on a whole tick of a real game. Or a game with so many combinations of components that columns as long as the world
waste its memory: a column is sized for every slot, whether or not the entity has the component.
