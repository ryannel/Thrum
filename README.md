# Thrum

An AI-first, native-first Rust 2D and 3D game engine built for AI discoverability, extreme iteration speed, effortless headless development, a world-class Game SDK, AAA-calibre visual fidelity, and uncompromising hardware-native performance wherever a game runs. Native platforms use each device's hardware directly; Chrome runs a portable WebGPU tier at showcase quality. Single-player fidelity leads, while local and multiplayer play share the same authoritative rules.

## Status

The V1 showcase runs the same cooked valley, physical sky, and six-stop route on both Mac Metal recipes and in hardware Chrome WebGPU, with 8,500 grounded props and 1,500 moving balloons. A thin shell runs in the iPhone simulator. The public starter and creator tools run on Mac and Chrome.

V1 exit qualification passed builder review on Mac Apple Tile/MetalFX/EDR, Mac Portable/TAAU/SDR, and hardware Chrome WebGPU/TAAU/SDR: the six fixed stops and realtime flythrough/day-cycle motion pass visual review (graded clear-Sun disk on Apple headroom two and both SDR rows, readable night ground depth, smooth dawn/dusk transitions, and stable Chrome distant scatter), and GPU culling matches Direct across all three rows. The built-in panel has OS-presented records for two Apple windowed 120 Hz takes (`119.734` and `119.956 Hz`) and achieved full-screen cadence (`59.401 Hz` Apple, `49.828 Hz` Portable at shipping 60 Hz), plus Chrome's visible-window page callback record (`8.3 ms` median). `APPLE-PRESENTATION` WP17 owes the post-V1 full-screen 120 Hz run at the 67% output floor. `SHOWCASE` WP12 owns the close form of the rock west of the lookout and `SHOWCASE` WP14 owns the isolated stones on nearly uniform sand during ordinary departure. A physical iPhone, another display, a sustained thermal run, and non-Apple hardware remain unqualified.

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

### Run the V1 showcase game

The V1 showcase game lives in the games repository `/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game` and builds against Thrum through its public API alone. Run or verify it against this engine checkout through the game gate:

```sh
python3 scripts/game_gate.py v1-game mac --exit
python3 scripts/game_gate.py v1-game chrome --exit
python3 scripts/game_gate.py v1-game exit
```

`examples/v1-game` in this repository is the engine's proving ground with frozen qualification content (not the game); engine work packages prove themselves in their own crates or in the proving ground. For watched live edits on Mac and Chrome, see [Live cooked assets](docs/design/ENGINE-EXPERIENCE.md#live-cooked-assets).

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

- **Planning & Status:** [Vision & scope](docs/plans/VISION.md) · [Architecture & modules](docs/plans/ARCHITECTURE.md) · [Status](docs/plans/STATUS.md) · [Maturity ledger](docs/design/maturity.json) ([its rules](docs/design/MATURITY.md))
- **Design & Decisions:** [Engine design](docs/design/README.md) · [Hardware-native decision](docs/design/decisions/HARDWARE-NATIVE-ENGINE.md)
- **Subsystems:** [Sound](docs/SOUND.md) · [Cooked sprite sheets](docs/SPRITE-SHEETS.md) · [Cooked product leases](docs/COOKED-LEASES.md) · [Mesh stages](docs/MESH-STAGES.md)
- **Contributing:** [Contributing](CONTRIBUTING.md) · [Repository layout](docs/REPOSITORY.md) · [Provenance](docs/provenance/IMPORT.md)
