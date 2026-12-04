# Thrum

A native-first Rust 3D engine built to learn, practise the craft, and push how far AI-driven engineering can take performance and visual quality. Native platforms use each device's hardware directly; browsers run a portable WebGPU tier at showcase quality. Single-player fidelity leads, while local and multiplayer play share the same authoritative rules.

## Status

The V1 showcase runs the same cooked valley, physical sky and six-stop route on both Mac Metal recipes and in hardware Chrome WebGPU, with 8,500 grounded props and 1,500 moving balloons. A thin shell runs in the iPhone simulator. The public starter and creator tools run on Mac and Chrome.

V1 exit qualification is open. The built-in panel has an OS-presented record for two Apple windowed 120 Hz takes and the achieved full-screen cadence on both Mac recipes. Chrome has a separate visible-window page callback record. Apple headroom two retains detail in the setting Sun, while the Portable Mac and Chrome SDR rows still flatten its centre. The night ground and the lighting steps around dawn and dusk remain under visual review. SHOWCASE WP12 owns the close form of the rock west of the lookout. SHOWCASE WP14 owns the isolated stones on nearly uniform sand during ordinary departure. A physical iPhone, another display, a sustained thermal run and non-Apple hardware remain unqualified.

See [vision and scope](docs/plans/VISION.md) and the [status page](docs/plans/STATUS.md) for current milestones.

## Quick Start

Making your own game? Start with [Make a game with Thrum](docs/sdk/README.md).

### Make your first scene

On macOS (after completing [Setup](#setup) below), run:

```sh
./dev starter
```

This opens a cooked rock on lit ground under a physically based sky, with sun sliders and asset hot reload, in about 40 lines of game code. Run the same scene in Chrome on hardware WebGPU with:

```sh
./dev starter --web
```

Turn on **Frame profiler** in the Mac panel or Chrome page to inspect CPU stages and named GPU passes. See the [starter README](examples/starter/README.md) to copy and run your own scene (`./dev scene <folder>`), and the [creator guide](docs/design/ENGINE-EXPERIENCE.md#what-g6-built) for what is implemented today versus the longer-term SDK design.

### Run the V1 valley scene (macOS)

```sh
cargo run --locked -p thrum-cook -- cook examples/v1-game/assets/showcase tmp/v1-valley
THRUM_ASSET_STORE=tmp/v1-valley THRUM_SCENE=valley cargo run --locked -p v1-game
```

For watched live edits on Mac and Chrome, see [Live cooked assets](docs/design/ENGINE-EXPERIENCE.md#live-cooked-assets).

## Setup

Install stable Rust via `rustup` (with `rustfmt` and `clippy`) and Python 3.11+:

```sh
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
rustup target add --toolchain stable wasm32-unknown-unknown aarch64-apple-ios-sim
rustup run stable cargo fetch --locked
./dev check
```

On Windows, use Git Bash for `./dev` or run `./dev.ps1 check` from PowerShell. Set `THRUM_PYTHON=python` if Python is not installed as `python3`.

## Documentation

- **Planning & Status:** [Vision & scope](docs/plans/VISION.md) · [Architecture & modules](docs/plans/ARCHITECTURE.md) · [Status](docs/plans/STATUS.md) · [Maturity ledger](docs/design/MATURITY.md)
- **Design & Decisions:** [Engine design](docs/design/README.md) · [Hardware-native decision](docs/design/decisions/HARDWARE-NATIVE-ENGINE.md)
- **Subsystems:** [Sound](docs/SOUND.md) · [Cooked sprite sheets](docs/SPRITE-SHEETS.md) · [Cooked product leases](docs/COOKED-LEASES.md)
- **Contributing:** [Contributing](CONTRIBUTING.md) · [Repository layout](docs/REPOSITORY.md) · [Provenance](docs/provenance/IMPORT.md)
