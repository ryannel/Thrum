# Contributing to Thrum

Use Rust from [rustup](https://rustup.rs) and Python 3.11+. [rust-toolchain.toml](rust-toolchain.toml) names one exact
compiler for `./dev` (or `./dev.ps1` on PowerShell), every script and every new game, so none changes by itself.
`./dev compiler` says which it is and whether the tools agree. `./dev compiler 1.101.0` moves them all: it copies that
compiler if this computer has it under another name, and else downloads it.

**Run Cargo as `./dev cargo <command>`**, for example `./dev cargo test -p thrum-render`. It has the compiler the checks
use, and for the packages you name with `-p` the features that `./dev quick` builds with, so nothing is built twice. It
builds incrementally. Each `./dev` start keeps that state under 8 GiB a checkout and removes what older builds left. To
build a package with its own features alone, add `--release`, `--no-default-features` or `--profile dev`.

**Once, on a clean clone:**
```sh
./dev compiler install
rustup target add wasm32-unknown-unknown aarch64-apple-ios-sim x86_64-pc-windows-msvc
cargo install --locked cargo-nextest   # requires 0.9.150+
./dev cargo fetch --locked
```
*(`./dev check-mobile-core` also needs `aarch64-apple-ios` and `aarch64-linux-android`; `scripts/check_cross_target.sh` needs `aarch64-apple-ios` and `x86_64-unknown-linux-gnu`.)*

## What do you want to do?

| To | Go to |
| --- | --- |
| Check an edit | [The three commands](#the-three-commands) |
| Write a test | [Tests and the check](#tests-and-the-check), then [patterns](.agents/skills/thrum-engineering/references/patterns.md#tests) |
| See what the engine draws, or walk the visual battery | [Seeing the engine](docs/CAPTURE.md) |
| Open a real Mac window without disturbing its owner | [Unattended windows](docs/CAPTURE.md#unattended-appkit-windows) |
| Show that a change is faster | [Paired timing](docs/PAIRED-TIMING.md) |
| Try a changed engine or template in a game of its own | [A game on this checkout](#a-game-on-this-checkout) |
| Keep a turn of a game, point at a moment in it, or run its rules thousands of times | [Takes, markers and trials](docs/plans/PLAY-REVIEW/DESIGN.md) |
| See what a rendering change did to the picture, or accept it | [Reference pictures](#reference-pictures) |
| Change the checks, a repository rule or the test kit | [How a change is checked](docs/plans/GATE-TIME/DESIGN.md) |

## The three commands

| When | Command | What it does |
| --- | --- | --- |
| While working | `./dev quick` | Formats what changed, lints and tests the changed packages with incremental compilation and with the features on that hide some of their code, runs their doc tests when the change rewrites documentation or a public item, runs the guards that read the changed files, and says in one line what it left out |
| Before a push | `./dev check` | Every guard, `rustfmt`, Clippy on the workspace, wasm and feature builds, the Windows type-check, the CPU tests and doc tests of the packages the branch changed, and the script suites that read a changed file. A change to the SDK or a crate beneath it also steps the example worlds whose timelines are kept. The tests of other packages that depend on what changed wait for `./dev slow check-all` |
| When a change needs it | `./dev slow` | The GPU tests, the long tests, every CPU test, the reference pictures, the cross-target builds, the browser's sound mix against the Mac's, exported games opened in Chrome, the book's programs, edits saved into the running starter and the time a saved asset takes to the picture, in one table. Name tiers to run only those; `--continue` runs whatever the table shows as not passed |

Run `./dev slow gpu-tests` after changing a shader or GPU code, or `./dev gpu-tests --changed` for the changed packages
alone, and `./dev pictures` to see what the change did to the picture. Edits to documents alone need `./dev check-docs`. `./dev help` lists every command.

A command answers 0 for a pass, 1 for a failure and 75 for unjudged: the Mac was too busy, or a device was not to be had.
Run an unjudged tier again when the Mac is quieter.

**Other checks:**
- **One of the examples, playing:** `cargo play` in its folder, with `--web` for Chrome or `--offscreen` for no window. Saved
  art, content, shaders and effects show in the running game. Saved Rust opens it again where it was.
- **In Chrome:** `sh examples/v1-game/web/build.sh`, then `node scripts/check_v1_browser.mjs --case all --output tmp/browser-check`.
- **A game's rules:** `thrum check` in the game's folder.
- **The SDK:** `python3 scripts/sdk_mcp.py <offscreen|mac-metal|chrome-webgpu>`, the same for a 3D scene with
  [sdk_scene3d.py](scripts/sdk_scene3d.py) and [sdk_models.py](scripts/sdk_models.py) (whose props are
  `scripts/model_props.py`), `python3 scripts/sdk_pick.py <offscreen|chrome-webgpu|person>`, which asks what the pixels of
  two games are, `python3 scripts/sdk_match_build_identity.py`,
  [sdk_recording.py](scripts/sdk_recording.py), and `python3 scripts/sdk_release_name.py` after renaming the package.
- **Shadows against a finite Sun:** `python3 scripts/atmosphere_finite_disk.py`.

## A game on this checkout

A game outside the repository uses the engine as it is in your checkout, uncommitted edits too, with one line in its
`Cargo.toml`:

```toml
[dependencies]
thrum = { path = "/path/to/thrum/crates/sdk" }
```

The tool built here writes that line by itself, so this makes a new game from a changed template, on a changed engine:

```sh
./dev cargo build -p thrum-cli
target/debug/thrum new /tmp/starboard --template 3d
cd /tmp/starboard && /path/to/thrum/target/debug/thrum run --offscreen
```

An edit under `crates/` shows in the next build of every such game, and only the changed crates are compiled again. The
engine compiled for games is not the one `./dev` compiles, so the first game takes a few minutes. It is kept in
`~/.thrum`, or in the folder `THRUM_HOME` names. [Pin the SDK](docs/sdk/manifest.md) has the rest.

### A release on this Mac

Two scripts show how the engine arrives for somebody who has no copy of it. Nothing leaves the Mac:

```sh
python3 scripts/sdk_release.py tmp/release           # the two crates and the downloads, 15 minutes the first time
python3 scripts/sdk_arrival.py tmp/release start     # from an empty account to a picture; --other has another Rust
```

`sdk_arrival.py` also tries an editor in every template, a damaged and a stopped download with a full disk, and an engine
compiled from the source in the crate. After a change to the tool alone, `sdk_release.py --again` takes a few minutes.
Both work in `/private/tmp`: delete `/private/tmp/thrum-release` when you are done. [The delivery design](docs/plans/next/deliver.md)
says why it is made so.

## Code

Start from [the roadmap](docs/plans/ROADMAP.md), [where things live](docs/plans/ARCHITECTURE.md), the owning design and
[CONTRACTS.md](docs/design/CONTRACTS.md). Follow [thrum-engineering](.agents/skills/thrum-engineering/references/building.md).

- **Boundaries:** simulation rules know nothing of rendering, transport or platform I/O. Local and remote inputs share
  one validation and authority path.
- **Crates and dependencies:** add a crate only for a clear boundary or a platform. Register its `Cargo.toml` in
  [.config/architecture.toml](.config/architecture.toml). Pin a third-party crate with `=version` and a policy entry
  (licence, purpose, target cost).
- **Lints:** Clippy `all` and `pedantic` run with warnings denied. Use `#[expect(lint, reason = "...")]` on the narrowest
  item; `#[allow]` is refused. Production code has no `unsafe` without an approved exception, no `unwrap` and no
  printing.
- **Size:** functions up to 200 lines, production files up to 2,500 code lines, test files up to 4,000. Split by
  responsibility.
- **Performance:** follow the design's [cost account](docs/design/AI-PERFORMANCE.md#the-cost-account-in-each-owning-design)
  before choosing a data layout. A unit test makes no timing claim.

## Tests and the check

Adding a CPU test needs no registration: write it, and `./dev quick` runs it. [Patterns](.agents/skills/thrum-engineering/references/patterns.md#tests)
says how to write a good one.

- **Integration tests** go in the package's `it` target: `tests/<subject>.rs`, with `mod <subject>;` in `tests/it.rs`.
  A second target gives its reason in `Cargo.toml`, as `# Apart: <reason>`.
- **Ten seconds** is what one test may take, and thirty is where it is stopped. Use the smallest world that shows the
  fault.
- **A library or program with no unit test** says `test = false` in its `Cargo.toml`, and a library with no doc example
  `doctest = false`. The check names one that should, or should no longer.
- **A test that needs a GPU** has a line in [.config/device-tests.tsv](.config/device-tests.tsv). Without one it fails in
  `./dev quick` and `./dev check` with the command that adds it. After merging a branch that still lists CPU tests there, run
  `python3 scripts/device_tests.py tidy`.
- **A long test** is `#[ignore = "long: <why this length>"]`, with its module in `.config/long-tests.txt`.
- **A test that reads another package's files**, `docs/` or `tests/fixtures/` declares the edge in
  `tools/xtask/src/selection.rs`, so a change there reaches it. The guard names a missing one. A new script suite needs
  no entry. `./dev selection` shows what a change selects.
- **A changed frame graph** fails the test that holds its record, `tests/records/*.txt`, with the difference and the
  command that rewrites the record: `THRUM_UPDATE_RECORDS=1 ./dev gpu-tests --case '<binary> <case>'`. The record's own
  diff is what gets reviewed. State a rule, such as an option that is off adding nothing, as an assertion beside it.
- **A dependency's new feature** may need a line in `tools/dev-features/Cargo.toml`, which keeps the engine at one build
  whichever packages a command names. `./dev quick` gives the line.
- **A shape count that fell** is recorded with `python3 scripts/shape_rules.py tighten`.

```sh
./dev cargo nextest run --locked --offline -p thrum-core --test it -E 'test(/^clock::/)'   # one file
CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true THRUM_REQUIRE_GPU=1 \
  ./dev cargo test --locked --offline --release -p v1-game --test it -- --ignored --exact exit_scene::<test>   # one long test
```

The `./dev` GPU commands, the pictures and paired timing take the GPU by themselves. The capture and weather scripts do
not: start them, and any script of your own that draws for long, with `python3 scripts/device_lock.py gpu -- <command>`,
or `chrome`. A few of those draw at the same time, beside one run of GPU tests. Start whatever you measure under `quiet`
instead: it waits until nothing draws, and holds everybody else off until it ends. Build before you take either;
`thrum view`, `shot` and `run` started through it compile before their turn by themselves.

## Files and captures

Run records and captures stay out of Git, in `tmp/<task>/` or `.orchestrate/evidence/<MODULE>/`. Data that a check reads
is test data, in `tests/fixtures/<module>/` or beside the tests. A copied file's origin goes in
`docs/provenance/<MODULE>.md`. [Storage](docs/ASSET-LIFECYCLE.md), [captures](docs/CAPTURE.md) and
[the maturity ledger](docs/design/MATURITY.md#what-a-landing-writes) have their own rules.

## Reference pictures

`./dev pictures` draws a small set of pictures on Metal and in Chrome and compares each with its reference in
[tests/fixtures/pictures](tests/fixtures/pictures). It ends in a table of what changed and by how much, with the old
picture, the new one and the difference side by side in `target/pictures/changes/`. A picture passes when nobody could
tell it from its reference, so a change in rounding costs nothing. `./dev pictures yard street` draws only those.

Look at what changed. If you meant it, `./dev pictures --accept` makes what the last run drew the new references, or only
the ones you name. Commit them with the change and say in the message what moved and why. If you did not mean it, the
change is the fault: never loosen the comparison to pass ([the rules](docs/plans/ARCHITECTURE.md#reference-pictures),
[how it compares](docs/plans/GATE-TIME/DESIGN.md#reference-pictures)).
