# Patterns

The shape the codebase has adopted for each recurring job, why, and the older shapes not to copy. `./dev check` holds the
mechanical ones with counting rules (`scripts/shape_rules.py`): the sites that exist are in `.config/shape-baseline.json`,
the count may only fall, and `python3 scripts/shape_rules.py tighten` records a lower one. A finding such as H11 is from
the code review of 14 November 2026.

Contents: [Errors](#errors) · [Data shared with WGSL](#data-shared-with-wgsl) · [Shader source](#shader-source) ·
[Naming GPU work](#naming-gpu-work) · [Device setup](#device-setup) · [Tests](#tests) · [Configuration](#configuration) ·
[Crossing crate boundaries](#crossing-crate-boundaries) · [Renderer layering](#renderer-layering) ·
[Platform shells](#platform-shells) · [Scripts and benches](#scripts-and-benches) · [Names](#names)

## Errors

Rule: `string-errors` refuses `Result<_, String>` on public functions and on methods of public traits.

Each public boundary has one error enum, as `crates/thrum-asset/src/error.rs` does. A variant names the decision the
caller has to make (reject the input, retry, treat it as a fault), not where the error happened. `Display` writes a
message a person can act on, and `source()` returns any wrapped error. A `String` can't be matched, so callers guess
(H11).

Don't copy: `Result<_, String>`, an enum with no `Display` or `Error`, or `Box<dyn Error>` outside binaries and tools.
Convert a boundary you are already changing.

## Data shared with WGSL

- A record a shader reads is a `#[repr(C)]` struct deriving `bytemuck::Pod` and `Zeroable`, written whole with
  `bytemuck::bytes_of`, as in `crates/thrum-asset/src/layout.rs`.
- A test parses the WGSL with `wgpu::naga` and checks the struct's size and offsets against Rust. Copy the one at the end
  of `crates/thrum-render/src/synthetic/view.rs`.
- A WGSL struct that several shaders use is declared once and included.
- Each buffer has one writer.
- A constant both sides use is generated into a prelude from the Rust value, as `Profile::shader` does in
  `crates/thrum-render/src/atmosphere/spectrum.rs`.

A layout that drifts doesn't fail; it shades wrongly and says nothing (H07, H09, M06). Don't copy
`put(data, offset, value.to_le_bytes())` or `[u8; N]` records packed at literal offsets.

## Shader source

Rules: `shader-text-edit` counts `.replace(` and `.replacen(` in non-test files that mention WGSL, and
`shader-brackets` counts a shift, `&`, `|` or `^` beside another operator with no brackets, a comparison too for the
last three, and `&&` beside `||`. Only Chrome refuses such a shader.

A `.wgsl` file sits beside the module that owns it and is loaded with `include_str!`. A variant is a separate entry point
or a generated constant. Don't copy variants made with `String::replace`, WGSL cut from another module's file at comment
markers (M27), or tests that rebuild a production shader list by hand. A text edit fails at run time, on the device, the
first time somebody renames what it matched.

## Naming GPU work

A pass name is a `const PASS: &str` in the module that owns the pass, and the graph, the timing buckets and the benches
use that constant. Pipelines, stages and resources inside a module have typed keys or named fields, as `GpuMesh` and
`Pipelines` in `thrum-asset-gpu`. Don't copy role integers, hex tags, or a `Vec<wgpu::Buffer>` indexed by literals: when
two tables drift, the graph drops a barrier the shader needs (H05, H08, H17).

## Device setup

Rule: `device-request` counts adapter and device requests outside the capabilities module and the test-support package.

`DeviceRecipe` selects features and limits by profile and returns the device, queue, capabilities and fault watch.
Pipelines are created through `DeviceSite::render` and `compute` (`runtime/creation.rs`), which record each one.

## Tests

- Unit tests go in `#[cfg(test)] mod tests;`, with the body in `foo/tests.rs` once it passes a screen or two. `tests/`
  tests the public API. Support shared by several test files is a normal module, `tests/support/`.
- Production code carries no test-only function, field or branch. To inject a fault, pass a trait whose production
  implementation costs nothing.
- Rules: `path-attribute` refuses `#[path]`. `whole-file-gpu-gate` refuses an OS condition that removes tests from a
  harness; use `cfg(any(test, target_os = "..."))`, or a `// platform-only tests: <reason>` comment above a platform
  shell's module. `test-readback` and `test-deadline` count hand-written readbacks and deadlines: use the kit below.
  `test-crate-edges` keeps the test-support crate a dev-dependency.

<a id="the-smallest-world"></a>

**The smallest world.** Use the smallest grid, store, or count of ticks and frames where the behaviour appears and every
assertion could still fail. Build it once in the test. Rule: `limit-exempt` counts the tests that `.config/nextest.toml`
excuses from the limit on one test; make a slow test fast instead.

<a id="logic-without-a-device"></a>

**Logic without a device.** A selection, a layout, a state machine, a refusal or arithmetic shared with a shader is a CPU
test, and is registered nowhere. A GPU test covers what only a device shows: a pipeline is accepted, submitted output
equals what the CPU side states, a device's lifecycle holds. It draws to the kit's target for the fewest frames that show
it:

```rust
let Some(gpu) = thrum_test_support::gpu("draws_the_quad", None) else { return };
let (device, queue) = gpu.portable(None); // or `open(..)`, or the crate's own test device
let target = thrum_test_support::target::new(&device, thrum_test_support::target::Depth::Without);
// draw to target.colour.view; a test driving a host passes target::SIZE to it
let texels = target.read(&device, &queue);
```

`gpu` is the one way in: it reports a skip, fails under `THRUM_REQUIRE_GPU=1`, and fails in a CPU run with the command that lists
the test in [.config/device-tests.tsv](../../../../.config/device-tests.tsv). Pass `Some(wgpu::Backend::Metal)` when the test
asserts Metal. Rule: `device-tests` refuses a line whose test is gone; `python3 scripts/device_tests.py tidy` sorts the
file and drops lines that name CPU tests.

A helper that only Metal tests call carries `#[cfg(target_os = "macos")]` itself, with its imports, because
`macos_gpu_test!` gates only the test's body. `./dev slow cross-target` finds one that doesn't.

**The kit**, `thrum-test-support`:
- `open(test, backend, profile, &restriction)`: the recipe's device, queue and capabilities, or a reported skip.
- `readback::buffer`, `readback::texture`, and `Readback` with `wait` for a read inside the encoder under test.
- `target::new`, the one small render target, with `read`.
- `wait::until(what, limit, || -> Option<T>)`, which fails at its deadline.
- `Scratch::new(name)`, `ppm::write`, and `CountingAllocator` with `allocations::count`.

<a id="simulated-time"></a>

**Simulated time.** The clock takes time as an argument, so a test passes the times it wants: `TickClock::new(config,
Duration::ZERO)`, `ClockedWorld::advance(now)`, or a fixed number of ticks. It never sleeps or reads `Instant::now()` to
make time pass. For a resident world, start a `clock::ResidentClock` at the prepared time and acknowledge each due tick
before drawing. To wait on a submission, use `progress::Pending::new(operation, identity).wait(...)`.

<a id="an-existing-test-binary"></a>

**One test program a package.** Each test target links the whole package again after every edit, and is one more program
for macOS to scan. Add the test to a module's unit tests, or as a module of the package's `it` target: a file in `tests/`
and `mod <file>;` in `tests/it.rs`, with `#[cfg(feature = "…")]` above it if it needs a Cargo feature. Every case runs in
a process of its own, so it may keep a device, set an environment variable or count process-wide without disturbing
another; `it.rs` holds the package's one global allocator, `thrum_test_support::CountingAllocator`, where a test counts
allocations. A target that truly cannot share the program, such as a wasm32 page, says why above its `[[test]]`:
`# Apart: <reason>`. Rule: `test-binary` refuses one that does not. A library or program with no unit test says
`test = false`, and a library with no doc example `doctest = false`, or every check builds and starts an empty one; rule
`test-flags`.

<a id="a-doc-example"></a>

**A doc example.** Rustdoc compiles a library's examples as one program, so the SDK's two thousand take half a minute. One
that cannot join it, and still compiles alone, makes rustdoc compile every example alone, a quarter of an hour, and
nothing says so. An example that names its own crate root, as `rules_module!(crate::rules)` does, opens with
` ```standalone_crate `. Rule: `doc-example`.

<a id="a-long-test"></a>

**A long test.** When only a full-size run shows the fault, mark it `#[ignore = "long: <why this length>"]`, name its
module in `.config/long-tests.txt`, and keep a small test of the behaviour itself. `./dev slow long-tests` runs it.

<a id="starting-child-programs"></a>

**Starting child programs.** macOS scans every new executable file once, through one queue for the whole Mac, and under
load a test waits many seconds for it. Never write or copy an executable for a test to run:

- pass a written script to `/bin/sh` or `python3` as an argument;
- where a path must be executed, such as a `PATH` shim, symlink it to a tracked script and vary it by environment;
- warm a Cargo-built binary once in a setup script in `.config/nextest.toml`.

## Configuration

Rule: `library-env` refuses `std::env::var`, `var_os` and `vars` in a library's non-test source.

A host parses its settings once, at startup, into a typed struct and passes the values down. The variable's name is a
public constant, as `CAPTURE_VARIABLE` in `thrum-app`. A setting read deep in a library can't be found, typed or tested
(M08, M16).

## Crossing crate boundaries

Rule: `package-reach` refuses an `include` or `#[path]` that leaves its package, and any dependency of an engine crate on
an example. `game-names` refuses the showcase's names in the engine.

An engine crate depends only on what `.config/architecture.toml` allows. A fixture two crates need lives in the crate
that owns the data, behind its API, or in a registered dev-only crate (H02, M72, M73). Diagnostics for the engine belong
to the engine, not to a game's public library (H20).

## Renderer layering

Rule: `layering` counts what the frame runtime and the presenter name in the scene renderer (`synthetic`), and what the
graph and the pass timing name in the scene renderer and the atmosphere, outside tests. Reuse an interface the layer
already owns.

## Platform shells

The Mac shell (`thrum-app/src/app`), the browser shell (`thrum-app/src/web`) and the iOS shell
(`examples/v1-game-ios`) each step frames, recover a lost device, and pause, and their copies have drifted (H15, M02,
M03). Make a fix to shared behaviour in every shell, look for a feature in the other shells first, and put policy that
isn't about the platform beside `ClockState` in `thrum-core`.

## Scripts and benches

Rules: `script-caller` counts files under `scripts/` that nothing names, `bench-runner` counts `[[bench]]` targets
that nothing runs, and `display-wake` counts the scripts' own calls of `caffeinate`.

A script is named by what runs it: `./dev` or `tools/xtask`, a CI workflow, Rust source, a suite, another script in use,
or a document outside `docs/plans/`. `./dev check` runs every `scripts/test_*` by itself. A bench is named by a script, a
command, a workflow or a document. When you remove a last caller, delete what it leaves behind.

A Chrome without a window draws while the display sleeps, so its script leaves the display alone. A run that tests a
window takes its lease from `scripts/background_launch.py`, which wakes the display if it has to.

## Names

Rule: `history-names` counts old planning codes in paths, environment variables, Cargo targets and descriptions.

Name a thing for what it does: `asset_reload`, not `g5_reload`. When you rename, rename the item, its file, its comments
and every caller together. `synthetic` is the production scene renderer; its rename is planned work, not a piecemeal job.
