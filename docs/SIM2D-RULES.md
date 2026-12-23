# Portable rules, in 2D and 3D

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

A rule package is a crate whose arithmetic and state are held to the rules profile, so that it steps the same world on
the Mac, in Chrome and on an iPhone. This page says how to add one to the engine and how to prove that it agrees. A game
made with the SDK gets the same checks from `thrum check` and needs none of this.
[Why the profile is as it is](plans/SIM-2D/DESIGN.md#the-rules-profile) is in the design, and the calls of
`thrum-sim2d`, `thrum-sim3d` and `thrum-core`'s `profile` are in their rustdoc.

## Add a rule package

1. Register the manifest in `.config/architecture.toml` with `rule_package = true` and its
   `allowed_workspace_dependencies`: `thrum-core`, `thrum-sim2d`, `thrum-sim3d` and other rule packages. No outside
   crate is allowed. Files, sockets and page code belong in a separate runner package.
2. Give the crate the profile's lints and check it:

   ```sh
   rustup target add --toolchain stable wasm32-unknown-unknown aarch64-apple-ios-sim
   python3 scripts/sim2d_profile.py sync
   python3 scripts/sim2d_profile.py check
   ```

   `sync` copies `.config/sim2d-profile/clippy.toml` into each package, and `check` lints each on three targets in
   development and release. `controls` proves the lints still refuse what they should. `./dev check` runs them.
3. Implement `StateEncode` for each component and resource, every field in a fixed order, and register components with
   `register_profile`.
4. Return the whole staged resource state from `TickGame::profile_resources`. The default returns nothing, and then a
   resource that is not finite is committed without a word.

### What is refused, in tests too

| Refused | Use instead |
|---|---|
| Arithmetic and methods on raw `f32` and `f64` | `Number`; `Number::literal` for a constant |
| Sine, powers, fused multiply-add | unit pairs and quaternions; `rotate_vector` and `direction_turn` for an angle |
| A raw stick value | `Number::from_axis` |
| `HashMap`, `HashSet`, `BinaryHeap`, hash seeds | sorted vectors and explicit keys |
| Clocks, threads, atomics, locks, `thread_local!`, `env!` | the tick, and state in the world |
| `usize`, pointers or raw floats as saved state | fixed-width integers and `Number` |
| Unsafe code, build scripts, proc macros, switched-off lints | nothing; move it out of the package |

The guard catches accidents. It cannot see an encoding that forgets a field, or a sort that leaves ties open. Read for
those yourself.

### What a rule must do itself

- Rebuild `CircleIndex` and `ColliderIndex` from the current world each tick, in ascending slot order.
- Treat the 2D cell size, the sub-step count and a query's order as part of the rule set, the same for every player.
- Take random draws with `random(seed, tick, entity, stream)`, and a different `stream` for each purpose.
- Keep `Contacts` in the world beside the bodies.

## Prove it on every target

Add a `conformance` table to the package's entry, shaped like `packages.crowd-2d.conformance`. It names the runner, the
sizes to run, the retained traces, and the **witnesses**: counts that must not be zero, so that a trace in which nothing
happened cannot pass. The runner answers `COUNT TICKS` with the flags `--straight`, `--wire`, `--control`, `--mixed` and
`--parallel`, and on Wasm exports the same as functions that return JSON. Copy `examples/crowd-2d-run`.

```sh
python3 scripts/sim2d_conformance.py run --package crowd-2d --target mac-metal
python3 scripts/sim2d_conformance.py run --package crowd-2d --target chrome-webgpu
python3 scripts/sim2d_conformance.py run --package crowd-2d --target ios-sim
python3 scripts/sim2d_conformance.py control --package crowd-2d --target chrome-webgpu
```

A run steps the world with rewinds and compares it with a retained run that had none. `--wire` sends the input through
the network's own coding first. The `control` run uses the platform's sine and must diverge.

To retain a trace, record a candidate, read it, and copy it to its registered path yourself. `record` will not
overwrite:

```sh
python3 scripts/sim2d_conformance.py record --package crowd-2d --trace crowd --output tmp/sim2d/candidate.txt
```

A retained trace changes only when a rule was meant to change. Never loosen a comparison to make one pass.

3D collision, rigid bodies and deformables have their own runners with the same three targets:

```sh
python3 scripts/sim3d_conformance.py vectors --target mac-metal
python3 scripts/sim3d_conformance.py walk --target mac-metal
python3 scripts/dynamics3d_conformance.py run --case wp5 --target mac-metal
python3 scripts/deformables_conformance.py run --target mac-metal
```

Rigid bodies have three cases, `wp3`, `wp4` and `wp5`: run each.

Chrome needs Node, Chrome and the matching `wasm-bindgen`. The simulator needs Xcode and proves function, never speed.
[Contributing](../CONTRIBUTING.md) has the set-up.
