---
name: thrum-engineering
description: "How Thrum's engine code is laid out and written: where each responsibility lives, the shapes the codebase has adopted for recurring jobs and why, and the rules every change keeps. Use when writing, changing or reviewing Rust, WGSL, tests or tools in this repository, or when designing a feature of the engine."
---

# Thrum engineering

Thrum is an AI-first, native-first Rust 2D and 3D game engine. Agents write and maintain nearly all of it — pushing
harder on hardware-native performance and AI discoverability than a human team could maintain alone — so it stays
workable only if an agent landing cold in any file can guess where things are and how they work. This skill gives you
that map, the shapes the codebase has adopted for recurring jobs, and the engine facts you could not work out alone.
[AGENTS.md](../../../AGENTS.md) covers how work runs and [the roadmap](../../../docs/plans/ROADMAP.md) what to work on.

## Extend the shape that exists

Most of the code's problems come from one habit: each change copied the nearest working example, so the same
job is now done three to five ways. GPU data is packed by hand in every GPU crate. Errors come in five shapes. Device
setup is written once per host. Each copy then drifted from the others. One drift means the sea can never prepare
on iPhone: the iOS shell asks for fewer storage buffers than the sea needs.

So, before you write code that does a recurring job (the table below lists them), find how the codebase does it
now, starting from the reference file. Extend that. When you find two shapes for one job, use the adopted one. Don't add
a third. If the adopted shape really doesn't fit, say why in the code's own comment and in the commit; a quiet new
variant becomes the next agent's template.

Clean up older shapes inside the code your task already touches. A repo-wide migration is its own piece of work, not a
side effect of a fix.

## Where things are

[Where things live](../../../docs/plans/ARCHITECTURE.md) maps each job to its crates and its design. The parts most work
touches:

| Path | What lives there |
|---|---|
| `crates/thrum`, `thrum-derive` | The public Game SDK and its macros. A game depends on this and on no other engine crate |
| `tools/thrum-cli` | The `thrum` command: new, run, reload, check, shot, export, docs and the agent link `thrum mcp` |
| `crates/thrum-core` | Simulation: world, schedule, clock, publication pages, snapshot ring, world lanes. No rendering or I/O |
| `crates/thrum-sim2d`, `thrum-sim3d`, `thrum-dynamics2d`, `thrum-dynamics3d` | Portable collision, movement and rigid bodies |
| `crates/thrum-render` | GPU runtime (`DeviceSite`, frame graph, `FrameHost`, presentation, timing, capabilities), the scene renderer, atmosphere and GPU visibility |
| `crates/thrum-asset`, `thrum-asset-gpu`, `thrum-cook` | Cooked formats and loading; their GPU residency and draws; the authoring-only cooker, never a runtime dependency |
| `crates/thrum-app` | Platform shells: the native macOS window and render thread, the browser WebGPU shell, the sky kit |
| `examples/v1-game` | The engine's proving ground, with frozen content its checks compare against. Not the game, which lives in `/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game` |
| `examples/starter`, `stones`, `lighthouse` | Small scenes on the sky kit |
| `tools/xtask`, `dev`, `scripts/` | `./dev` commands (xtask) and the Python check and capture tools they call |
| `docs/plans/<MODULE>/DESIGN.md` | Why a module is built as it is. These win over older documents in `docs/design/` |
| `tmp/<task>/` | Ignored scratch work. Bulk output follows `docs/ASSET-LIFECYCLE.md` |

One name misleads: `thrum-render`'s `synthetic` module is the production scene renderer.

Engine crates never depend on a game, an example or a tool. That includes compile-time reach: a `#[path]`,
`include_str!` or `include_bytes!` that points outside the crate's own folder is a hidden dependency that neither
Cargo nor `architecture.toml` sees. The same goes for one engine crate reading another's private files.

## The adopted shapes

Each row names the shape to extend and a file to copy from. [Patterns](references/patterns.md) gives the reason for
each, the older shapes you will meet and should not copy, and what to do where no shared helper exists yet. Read
the matching section before you write code that does one of these jobs.

| Job | Adopted shape | Reference |
|---|---|---|
| Errors | One enum per public boundary, with `Display` and `std::error::Error`, a doc line per variant, and `source()` for wrapped errors. No `Result<_, String>` in a `pub fn` | `crates/thrum-asset/src/error.rs` |
| Data shared with WGSL | A `#[repr(C)]` `bytemuck::Pod` struct written whole, and a naga test that checks the WGSL struct's size and offsets | `crates/thrum-asset/src/layout.rs`; test in `crates/thrum-render/src/synthetic/view.rs` |
| Constants shared with WGSL | Generated into a WGSL prelude from the Rust value | `Profile::shader` in `crates/thrum-render/src/atmosphere/spectrum.rs` |
| Skipping dear work for some pixels | The test that skips it first reads every slope (`dpdx`, `dpdy`) the work needs. Metal moves slopes that only the skipped work reads into the branch, and the edges of shapes are then shaded at random | `faces_sun` in `crates/thrum-render/src/synthetic.wgsl` |
| Pipelines | Created through `DeviceSite::render` / `compute`, which records each creation | `crates/thrum-render/src/runtime/creation.rs` |
| Pass names | A named `const PASS: &str` in the owning module, used by the graph, timing and benches | `crates/thrum-render/src/visibility.rs` |
| Device request | `DeviceRecipe` selects the profile, applies restrictions, and returns the device, capability record and fault watch | `crates/thrum-render/src/capabilities/device.rs` |
| Modules | `foo.rs` plus a `foo/` folder; no `mod.rs` (lint-enforced) | any crate |

**Writing a test.** [Patterns' Tests](references/patterns.md#tests) has the layout and GPU test admission.
- Prove a behaviour on [the smallest world](references/patterns.md#the-smallest-world) that shows it, and test
  [logic on the CPU](references/patterns.md#logic-without-a-device). Open a device only for what a GPU alone can show.
- `./dev quick` runs a new CPU test with nothing to register. It opens no GPU, and neither does `./dev check`: run
  `./dev gpu-tests --changed` before you push a rendering change, and `./dev gpu-tests --short` after a change to a
  shared render or GPU crate.
- A case that fails under load and passes alone is too slow or waits on the clock: make it smaller.
- [Step simulated time](references/patterns.md#simulated-time), never wait on the clock.
- A test file is a module of the package's [one test program](references/patterns.md#an-existing-test-binary).
- A full-size or long run is [a long test](references/patterns.md#a-long-test). Add one only when nothing smaller shows the fault.
- When [starting child programs](references/patterns.md#starting-child-programs), pass a new script to an already-scanned interpreter or symlink/hard-link to a tracked or once-warmed executable; never write or copy a per-test executable to run directly.

| Job | Adopted shape | Reference |
|---|---|---|
| Construction | `new(..) -> Result<Self, E>` that validates up front; a documented `*Config` struct for many settings | `CookConfig` in `crates/thrum-cook/src/cooker.rs` |
| Names | Say what the thing does (`transmittance`, `PublicationPage`). Planning IDs (`G2S`, `G5`, `WP7`) stay out of code | — |
| GPU labels | Spaced plain words: `"camera visibility"` | `crates/thrum-render/src/visibility.rs` |
| Maths | `glam` for vectors and matrices | `crates/thrum-render/Cargo.toml` |

## Engine rules

**One owner for each kind of state.** Before you add a producer, look for the existing owner: the one sky and
atmosphere, the frame contract, the capability registry, cooked products, the maturity ledger. A shared invariant
belongs in `docs/design/CONTRACTS.md`. Change a contract together with its producers and consumers, in one landing.

**Engine crates hold no game schema.** A crate under `crates/` never names a game's controls, scenes or types. A
game reaches the engine through public APIs, and the engine reaches a game only through traits the game implements.

**Match rigour to what the code touches.**

| What the code touches | On a violation |
|---|---|
| Authoritative world state, saves, wire input, security boundaries | Refuse with a typed error, leave state unchanged, and test the failure path |
| Presentation, effects, audio, frame resources | Degrade: clamp or drop, count it, and `debug_assert!` in development. Never stall a tick or fail a frame |
| Authored content | Validate with tolerances; importers repair what they safely can (weld, drop degenerates) and warn |

**Use the hardware, keep a fallback.** Native leads and uses every feature the device has; the browser runs the
portable recipe and never limits native. Accelerated paths are selected from the capability registry, keep a
portable fallback that the same tests exercise, and are promoted only by a measured win
(`docs/design/decisions/HARDWARE-NATIVE-ENGINE.md`).

**AAA look, fast execution, proportional proof.** Aim for shipped high-end game visuals as fast as possible —
plausible, atmospheric, and temporally stable rather than academic physical accuracy for its own sake. Rendering and
visual work passes when it looks as good as a shipped high-end game in motion against its inspection list and runs
fast. Use physical or `f64` references as diagnostics when output looks wrong, never as accuracy gates that slow down
rendering. Keep strict correctness proofs where silent failures are costly: networking, simulation determinism, cooked
formats, and module contracts. Match the weight of a proof to the risk it covers.

**Cost is designed, then measured.** The owner's policy is best-practice decisions up front, tripwires while
building, tuning later. Use measured performance tripwires. Per-frame and per-tick code reuses its buffers, uploads
only what changed, and doesn't read back from the GPU to make progress.

**Dependencies.** A new crate or external dependency gets an entry in `.config/architecture.toml` and an exact
`=version`. Look for a proven crate before building a general subsystem; build your own where a specialised path is
the point and can show its win.

**Done.** Work with `./dev quick`. A code change is done when `./dev check` passes; documentation-only work uses `./dev check-docs`. Claims
about devices, frame time or visuals come only from runs on the targets in `ORCHESTRATE.md`. Status is the
capability's one-line row in `docs/design/maturity.json`, with implementation, correctness, visuals and device kept
apart and `rests_on` naming what proved them; a landing edits it only when it changes what the row
says, by the five rules in `docs/design/MATURITY.md`.

## Designing a feature

Write the smallest version a game can use, prove it, then widen it. A design is a page that says what is true now, not a
plan of packages. These are the lessons that cost the most to learn.

- **Name a visible cue before a mechanism.** "Realistic water" becomes things a player sees, such as a Kelvin wedge
  that keeps its angle as the boat slows, each with the speeds, scales and lighting it must hold across. A cue has
  to read at the game's own camera: true-to-scale wakes and foam once shipped unreadable there.
- **Show the mechanism can make the cue before work builds on it.** A short CPU script of the core equations, at
  the shipped constants, is often the cheapest proof. Hours of tuning once went into a wake whose wave model could
  not form a Kelvin wedge at varying speed, which such a script showed in minutes.
- **Prefer the modern technique.** Existing code, an earlier prototype that looked better, or the Broadsides port
  is evidence of a look, not a technique choice; it may be heavy by design. No GPL or share-alike code or data comes
  into Thrum.
- **Use the engine's existing owners** (the sky and atmosphere, the frame contract, the capability registry,
  cooked products), and name an owner for any shared mechanism a module needs, such as device loss, the host loop,
  capture or shader composition. Unowned mechanisms are how the code came to do one job five ways.
- **Build for AI discoverability, world-class SDK ergonomics, and extreme iteration speed.** Keep public APIs in
  `crates/thrum` readable, expressive, powerful, and intuitive; expose capabilities and diagnostics headlessly through
  the CLI and MCP; and never put slow work (baking, asset generation, heavy checks) on the interactive edit–play loop.
- **Design for several games, not one:** 2D, 3D, and online games built on the public SDK plus web/native showcases and
  teaching demos. A profile selects features and quality; it never creates a second copy of shared world state, and
  turning a feature off removes its work, not only its output.
- `docs/plans/` wins over older documents in `docs/design/`. Keep a design reading as what is true now: revise it
  in place rather than appending amendments.

## Which reference to read

- [Patterns](references/patterns.md): before you write code that does one of the jobs in the tables above.
- [Rust code](references/rust-code.md): when you design a public type, an error enum, a decoder or test support.
- [Building](references/building.md): when you build a feature: proving it in a scene, capture, and which claim needs
  which evidence.
- [Performance](references/performance.md): when you design or change performance-sensitive code, or make a
  performance claim.
- [System diagnosis](references/system-diagnosis.md): when a visual or behavioural cue stays wrong after a local fix.
- [Review](references/review.md): when you review a design or a change, including the failures this engine has already
  paid for.
