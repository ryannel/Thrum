# Engine-output capture and unattended windows

This guide covers submitted-output capture on Mac, Chrome WebGPU, and the iOS simulator, unattended Mac virtual-display
leases, the visual test battery, and weather/scene capture runners.

## Mac engine capture

`scripts/capture_v1_runtime.py` records the V1 game through the renderer's submitted-output tap (requires a real Metal
adapter, Python 3, Swift/CoreGraphics, FFmpeg/FFprobe, and `zstd`). It never requests Screen Recording permission or
alters console lock; unavailable hardware or incomplete captures exit nonzero (`75` for incomplete/unjudged runtime
records).

```sh
rustup run stable cargo build --locked --offline --release -p v1-game
rustup run stable cargo build --locked --offline -p thrum-cook
target/debug/thrum-cook cook examples/v1-game/assets/showcase tmp/t2-capture-m0/valley
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP to agent_loop.py}" lock gpu --worktree . -- \
  python3 scripts/capture_v1_runtime.py --binary target/release/v1-game \
    --store tmp/t2-capture-m0/valley --output tmp/t2-capture-m0/pan --case pan --mode realtime
```

Do not run compilers or cookers alongside qualification/cost runs (the GPU lock does not serialise disk traffic).

## Unattended AppKit windows

A game run that does not test its window runs off-screen (MCP `start` defaults to `offscreen`, `thrum shot <file>`, T2
engine capture, or `thrum-app`'s off-screen adapter) and needs no display. Use `scripts/background_launch.py` only when
a run needs a real Mac window, surface presentation, or screen recording. Always build before taking a lease:

```sh
cargo build --locked -p v1-game
python3 scripts/background_launch.py -- cargo run --locked -p v1-game
# For `thrum run` or MCP `start`, prebuild before leasing:
(cd /path/to/game && python3 /path/to/thrum/scripts/lease_build.py prebuild -- thrum run)
python3 scripts/background_launch.py -- sh -c 'cd /path/to/game && exec thrum run'
```

Check scripts that lease around `thrum run` or MCP `start` use `lease_build.prebuild` before the lease and
`lease_build.guard` inside it (failing if the first build compiles anything). Every script that leases a run area must
be registered in `tests/fixtures/platform-runtime-mac/lease-sites.json`.

### Shared virtual display, pointer guard, and display sleeper

- **Shared display (`scripts/display_host.py`):** every unattended window shares one per-user virtual display
  (`Thrum Shared Display`, 3456×2234 HiDPI split into four 1728×1117 run areas, state in
  `~/Library/Application Support/Thrum/virtual-display/`). The wrapper sets `THRUM_DISPLAY=Thrum Shared Display#area=N:x,y,w,h`.
  When all four areas are busy, a lease waits up to 5 minutes before exiting `75`. The display stays online until
  logout, restart, or `display_host.py stop` (never removed between leases).
- **Lease lifecycle & limits:** leases end when the launcher pipe closes, an ancestor process exits (`run_gone`), or
  the limit expires (`limit`, default and max 30 minutes via `--limit SECONDS`; exit `124`). The helper holds a
  display-sleep assertion because leased windows stop presenting if the built-in panel sleeps
  (`tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json`). Ordering a game window behind the owner's
  windows on the built-in screen does not work: WP18's measurement outcome is `keep` because AppKit marks occluded
  windows non-presenting (`tests/fixtures/platform-runtime-mac/covered-window-measurement.json`).
- **Creation budget & load gate:** a boot allows at most five display creations (`creations.json`) and refuses creation
  when `colorsync.displayservices` is overloaded. Refusals exit `75` with JSON naming the reason; the remedy is a
  restart (or logout/login), never a retry. A lease can tighten a running host: each lease passes its checkout's budget
  and threshold, and the host keeps the lower value for the rest of the boot.
- **Pointer guard (`scripts/pointer_guard.py`):** started automatically whenever the shared display is online. It places
  the shared display so it meets the owner's displays at one corner point (never sharing an edge), and any pointer that
  enters the shared display is moved to the nearest point of the owner's screens within a second; a pointer on an
  owner's screen is never moved. Needs no OS grants.
- **Display sleeper (`scripts/display_sleeper.py`) and wake gate:** started automatically by leases and `status`. It
  calls `pmset displaysleepnow` once the built-in panel is lit, Screen Sharing is disconnected, nothing prevents display
  sleep, owner input is older than the **owner-away time** (macOS's own display-sleep timer unless overridden), and the
  **wake gate** is free for the **sleep margin** (30 s). Configure `margin_s`, `gather_s`, and optional `owner_away_s`
  in `display-sleeper/settings.json` inside the host folder.
- **Panel waking & gathering:** a run that needs a real window takes a lease and wakes nothing itself. A lease finding
  the built-in panel asleep waits for the **gather time** (60 s, `gather_s` in `display-sleeper/settings.json`) so
  concurrent leases start together on one wake inside the wake gate; callers should add `gather_s` to their timeouts.
- **Waking the panel by hand:** only for work that shows on the built-in panel, or a run that stalled because the display
  slept, and only for that run. The Mac never locks: `CGSSessionScreenIsLocked` reads true while the display sleeps or
  idles. Wake it with `caffeinate -u -t 3`. If the flag is still true, run `pmset displaysleepnow`, wait three seconds and
  run `caffeinate -u -t 3` again. Never ask the owner to unlock it, and let it sleep afterwards.
- **Night report (`scripts/night_report.py`):** reads `pmset -g log` (or `--log FILE`) to audit what lit the display
  overnight and verify unattributed lit stretches stay within `margin_s + 30 s`.

**Display host commands:**
- `python3 scripts/display_host.py status` — shows creation count, budget/threshold, host/areas, `pointer_guard`, and
  `display_sleeper`. Its `pointer_guard` part says whether a pointer guard is running, corner placement, and returns.
  Its `display_sleeper` part says whether a display sleeper is running, margins/times, wait state, and `leases_waiting`.
- `python3 scripts/display_host.py stop` — ends the host and removes the display (only when no lease is held).
- `python3 scripts/display_host.py audit [PATH ...]` — flags checkouts using an older virtual-display protocol;
  the audit compares each checkout's budget/threshold against the current checkout, names a checkout whose leases start
  no pointer guard, and flags one whose leases start no display sleeper or wake gate (exits `1` if any found). Any named
  builder checkout must rebase onto `main` before opening a window.

**Explicit screens & attended sittings:**
- To target an existing screen: `THRUM_BACKGROUND=1 THRUM_DISPLAY=2 python3 scripts/background_launch.py --existing -- <cmd>`
  (`THRUM_DISPLAY=0` lists screens and exits). Background windows have no Dock icon and stay behind ordinary windows.
- For attended built-in ProMotion cadence, fullscreen/Spaces, or 1× smoothness sittings, run outside a virtual-display
  lease with `env -u THRUM_DISPLAY -u THRUM_VIRTUAL_DISPLAY_ID THRUM_BACKGROUND=0 THRUM_REQUIRE_BUILTIN_DISPLAY=1 …`
  (the built-in panel must be awake and active; verify display ID with `scripts/qualify_mac_m2.py --preflight-display ID`).

## Modes and controls

- **Modes:** `--mode still` (one settled submission), `--mode fixed` (synthetic camera/timebase samples; never proves
  live smoothness), `--mode realtime` (actual monotonic elapsed time, recording oversleep/stalls).
- **Admission (Mac realtime):** defaults to `--admission omit` (required for cadence/observer-cost qualification).
  `--admission wait` drains staging slots before admitting the next frame (retains every submitted frame; used by
  exact-image realtime arms). Incomplete records (`complete: false`) exit `75` with no silent retry.
- **Sources & params:** `--params PATH` loads a parameter file; `--source sdr` (default RGBA8) or `--source scene-linear`
  (RGBA16Float, 8-byte exact). Both record the 8-word GPU exposure packet.
- **Common `--case` values:** `pan` (120 Hz 1920×1080 yaw pan), `running`, `checkpoint --params FILE`, `route --route FILE`,
  `exit-route --route FILE`, `exit-drift`, `off` (capture disabled), `variants`, diagnostic stalls (`render-stall`,
  `input-stall`, `writer-slow`), and cloud cases (`clouds-still`, `clouds-drift`, `clouds-wind`, `clouds-cycle`,
  `clouds-life`, `clouds-inspect --cloud-take PATH`, `clouds-route --route PATH`). Add `--observer-only` for capture-off
  timing arms.
- **Cloud & weather controls:** `THRUM_CLOUDS=shade|sky|front|world-light|off`, `THRUM_CLOUD_PRESET=clear|fair|broken|overcast`,
  `THRUM_CLOUD_WIND`, `THRUM_CLOUD_TIME_SCALE` (1–60), `THRUM_CLOUD_FRONT_QUALITY` (0–2), `THRUM_CLOUD_INITIAL_TIME`,
  `THRUM_PARAMS`, and `--cloud-store PATH`. Water scene equivalents: `THRUM_WATER_CLOUDS=front`, `THRUM_WATER_FRONT_TIME`,
  `THRUM_WATER_WEATHER_SPEED` (1/8/60), `THRUM_WATER_FRONT_AIR=spatial|average`, `THRUM_WATER_WALK=lake|sea|river`,
  `THRUM_WATER_QUALITY=low|medium|high|ultra`.
- **UI & proving selections:**
  - *Status / menu:* `THRUM_SCENE=interface` + `THRUM_INTERFACE_TEXT=status|menu` + `THRUM_FONT_STORE=...`; review via
    `scripts/review_interface_status.py` and `scripts/review_interface_menu.py`.
  - *Placed cloud library:* `python3 scripts/capture_cloud_library.py --help`.

### Visual battery

The visual battery tests Thrum across player journeys on Metal and hardware Chrome WebGPU to rank engine defects by
player impact (`python3 scripts/visual_battery.py list`; suites: default 13-journey player round, `--suite transition`,
`--suite engine` without external River Bend, `--suite classic`).

```sh
out="$(git rev-parse --path-format=absolute --git-common-dir)/orchestrate/evidence/CLOUDS/visual-rounds/player-03"
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin"
export THRUM_SCENE_OUTPUT="$PWD/tmp/visual-rounds/web"
python3 scripts/river_bend.py prepare ../valley-showcase
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP}" lock --worktree . gpu -- python3 scripts/visual_battery.py capture "$out" --suite transition --target metal
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP}" lock --worktree . chrome -- python3 scripts/visual_battery.py capture "$out" --suite transition --target chrome
python3 scripts/visual_battery.py build "$out" --suite transition --previous "$(dirname "$out")/player-02"
```

**Review & ranking workflow:**
1. Open `watch.html` before reading any prior findings; give the same unlabelled movies to a second independent reviewer.
   Watch every journey in motion at 1× (`B` switches backend, arrows step, `N` marks the moment).
2. Save a unique `review-<agent>.json` in the round directory (`issues` entries with `key`, `view`, `tick`, `impact`
   1–5, `seen`, `expect`; 5 = breaks illusion, 4 = immediately distracts, 3 = obvious on replay, 2 = local distraction,
   1 = close inspection). Map synonym keys in `aliases.json` and confirmed asset/fixture issues in `fixture-notes.json`.
3. Run `python3 scripts/visual_battery.py rank "$out" --shared` to update
   [FINDINGS.md](../.orchestrate/evidence/CLOUDS/visual-rounds/FINDINGS.md) and open `ranked.html` to replay the top
   engine issues. After fixes, recapture in a fresh round directory with `--previous "$out"`.

### Weather passages

Preview weather passages interactively with `THRUM_WEATHER_PASSAGE=<name> ./dev scene examples/water` (web:
`?passage=<name>&quality=high`). Named passages include `tower`, `squall`, `veil`, `winds`, `closing`, `lifting`,
`streets`, `ridge`, `clear`, `overcast`, plus local mist/lake cases (`mist`, `hollow`, `drift`, `crossing`). Suffixes
adjust a passage: `.control`, `.seed39`, `.solar`, `.at<seconds>`, `.rate<1..60>`, `.walk`.

Capture individual motion takes with `scripts/capture_weather.py` (default 960×540 @ 30 fps; `--full` for 2560×1440):

```sh
python3 scripts/capture_weather.py tower --target metal --seconds 50 --output tmp/weather/tower
python3 scripts/capture_weather.py squall.at1270.walk --target chrome --seconds 20 --output tmp/weather/rain
```

### Weather comparison runner

Use `scripts/weather_battery.py` (`--list` for all events/views) to capture paired Metal/Chrome weather passages,
verify receipts against the independent CPU `survey.json` replay, and build a side-by-side `watch.html`:

```sh
python3 scripts/weather_battery.py --output tmp/sky --event ridge --target metal
python3 scripts/weather_battery.py --output tmp/sky --event ridge --target chrome
python3 scripts/weather_battery.py --output tmp/sky --event ridge --review   # or --verify
```

Print the headless CPU survey without a GPU via `cargo run --release -p water-scene --example weather_survey -- squall 1800 30`.
See [the clouds design](plans/CLOUDS/DESIGN.md#a-storm-moving-across-the-valley) for how the weather is modelled.

### Weather in play

Measure capture-off live weather cost at 2560×1440 (1×, `--mode cadence` without GPU timestamps vs. `--mode passes`
with GPU timestamps; never sum overlapping Apple GPU pass intervals) via `scripts/weather_budget.py`:

```sh
python3 scripts/weather_budget.py --target metal --output tmp/sky/live
python3 scripts/weather_budget.py --target chrome --output tmp/sky/live
```

Use `--passage`, `--quality`, `--scale`, `--height`, and `--recipe apple-tile|portable` to isolate subsets; keep each
configuration in its own output directory. For built-in panel cloud cadence on an unlocked Mac, use
`python3 scripts/cloud_cost.py cadence --scene wind` and `hold --scene wind`.

### Navigation selection

Run the forest navigation overlay with `THRUM_SCENE=forest` and `THRUM_NAVIGATION=1` (or `routes` for the keeper/stray
gate scenario; Chrome: `--navigation on`, `--navigation-from TICKS`). Generate bound valley routes with
`python3 scripts/nav_valley_routes.py BINDING OUTPUT [--routes|--wildlife]` and capture with `--case forest-route`.
Cook and verify navigation tile stores with `cargo run --release -p v1-game --example nav_valley_store -- cook BINDING STORE`
and `python3 scripts/nav_conformance.py store --output RECORD`. For wildlife herd/flock scenes, use `THRUM_WILDLIFE=1`
(`--wildlife on` in Chrome).

## Artifacts, bounds, and retention

- **`runtime.json` & `manifest.json`:** join opportunities, submissions, ticks, interpolation/lead metadata, device/presenter
  generations, GPU/CPU timings, source/shader/cooked digests, and read-only permission/console witnesses.
- **Lossless spool (`frames.zst`):** XOR-delta + Zstd level 1 with pre-encoding per-frame SHA-256 hashes (capped at
  1,024 full-size records, 16 GiB free/output preflight; `THRUM_CAPTURE_ENCODING=raw` for raw diagnostic control). Use
  `--defer` between back-to-back captures, then finalize:
  ```sh
  python3 scripts/capture_v1_runtime.py --output tmp/t2-capture-m0/pan --finalize --verify-only
  ```
  Omit `--verify-only` to generate PNGs, `timeline.ffconcat`, `preview-1x.mp4`, and `contact.png`.
- **Diagnostic pacing/profiling:** use `--profile` for separate CPU-sampled arms, and `THRUM_CAPTURE_PACING=active` for
  controlled OFF/ON observer-cost comparisons (never subtract noisy sleep-paced callback medians).
- **Retention:** keep bulk archives local under `tmp/` through review ([ASSET-LIFECYCLE.md](ASSET-LIFECYCLE.md)), promote
  only compact excerpts/hashes to `.orchestrate/evidence/`, and delete reconstructible expanded PNGs after verification.

## Chrome WebGPU

```sh
sh examples/v1-game/web/build.sh
rustup run stable cargo build --locked --offline -p thrum-cook
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP}" lock gpu --worktree . -- \
  node scripts/capture_v1_browser.mjs --mode realtime --output tmp/t2-capture-m1/my-route
python3 scripts/package_v1_browser.py --output tmp/t2-capture-m1/my-route
```

Requires Node 24+, real hardware WebGPU (software GPUs are refused), Chrome, and Xcode Swift for the local permission-isolated
launcher app. Supports `--mode fixed|realtime`, `--scene exit`, `--clouds shade|sky|front|off`, `--cloud-view FILE`,
and diagnostic controls (`--control stall|resize|saturation|slow|loss|off`, where negative controls pass when
`complete: false` and `negative_control_pass: true`). Output is preflighted and capped at 16 GiB; DOM chrome and OS
composition are excluded from captured pixels.

## iOS simulator submitted-output workflow

```sh
ORCHESTRATE_SCRIPT="${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP}" \
  python3 "$ORCHESTRATE_LOOP" lock simulator --worktree . -- \
  python3 scripts/capture_v1_simulator.py --case all --output tmp/t2-capture-m2/my-route
python3 scripts/package_v1_simulator.py --session tmp/t2-capture-m2/my-route/01-pan
```

Holds the exclusive `simulator` lock (keep within the 30-minute hold limit; pass `--no-build` to reuse a built app and
cooker). Runs a clean app install via the [shared simulator lifecycle](plans/SESSION/DESIGN.md#simulator-lifecycle-in-the-proof-harnesses-wp5)
and records submitted foreground engine pixels (UIKit/OS composition excluded; preflights 20 GiB free, capped at 8 GiB /
1,024 records). Simulator runs verify function, lifecycle, touch, and rotation — never physical iPhone performance.
