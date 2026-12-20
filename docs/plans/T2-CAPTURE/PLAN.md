# T2-CAPTURE plan

Engine capture for every visual work package. [Design](DESIGN.md) · [brief](BRIEF.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md)

## Open for the human
- Assumption: only the realtime arms of the Apple tile matrices wait for the ring by default. Every other motion capture still drops a frame when the ring is full, because a capture that holds the renderer back cannot show how smoothly the game runs. A module whose capture only needs every frame can choose to wait.
- Assumption: only the Mac capture gains exit 75 for an incomplete runtime record. Chrome's captures in the check run on a fixed clock and already wait for each frame.
- Assumption: a validated Chrome capture can pass after TERM or KILL during requested shutdown if all owned processes are confirmed gone, cleanup succeeds, and the launcher records both denied permission preflights.

## WP0 Mac engine images and runtime motion without a desktop capture grant: done
[review](../../../.orchestrate/evidence/T2-CAPTURE/WP0-review.md)

## WP1 Chrome WebGPU images and runtime motion without desktop capture: done
[review](../../../.orchestrate/evidence/T2-CAPTURE/WP1-review.md)

## WP2 iOS simulator engine motion without desktop capture: done
[review](../../../.orchestrate/evidence/T2-CAPTURE/WP2-review.md)

## WP3 A motion capture on a busy Mac keeps every frame it drew, and one that falls short is tried again, not blamed on a commit

Read [a full ring, and a run that could not judge](DESIGN.md#a-full-ring-and-a-run-that-could-not-judge) and
[the ruling](../ARCHITECTURE.md#ruling-on-a-capture-that-drops-frames) first. Start with WP3.1's `omit` control
under load, because the design rests on its cause: if frames are lost while staging slots are free, end `BLOCKED`
with that record.

The opportunity loop and the completeness rule are in `examples/v1-game/src/window/capture.rs`, the elapsed
clock and the `Offscreen` driver in `crates/thrum-app/src/offscreen/`, and the tap in
`crates/thrum-render/src/runtime/submitted_capture.rs`. `scripts/capture_v1_runtime.py` turns the runtime record
into the manifest and the exit status, and `run_t2` in `scripts/apple_tile_m0.py` is how the matrices call it.
Many scripts under `scripts/` and `.orchestrate/evidence/` call that wrapper or `run_t2`; none may start reading an
incomplete capture as a pass. The run that failed was pruned from the shared scratch, so
[the handoff](../../../.orchestrate/evidence/REVIEW-ENGINE/WP3-handoff.md) holds its numbers and the load has to be made again.

`APPLE-TILE` owns the matrices and `BASELINE-GUARD` owns the verifier, its scratch rule and the registry. The
ruling lists the only changes allowed there. Those files are pinned, so the reference guard in `./dev check`
fails until the registry holds the pins it prints and the refresh the ruling names.

WP3.5 passes from the shared run after the merge: set it `pass` with the evidence `main-branch check
exact-images` and do not run `verify --full` yourself. The two proof commands load the GPU on purpose, so run
each under the `gpu` lock and no longer than it needs.

## WP4 A completed Chrome capture survives slow shutdown and leaves no browser or profile

Follow [owned Chrome shutdown after capture](DESIGN.md#owned-chrome-shutdown-after-capture). Start with the
LaunchServices path shared by `scripts/capture_v1_browser.mjs` and `scripts/capture_browser_launcher.swift`.
Coordinate the change with the cleanup helper in `scripts/check_v1_browser.mjs` and its direct-child and
LaunchServices callers. Drive the shutdown cases deterministically with stand-in processes so the proof
doesn't depend on recreating the machine load. The shared `exact-images` run on main supplies WP4.3.

## WP5 Capture verdicts remain reliable when builders load the Mac

Start with the genuine `test_real_capture_command` hash-case timeout in the 26 November workspace run
`20261126-151256-a644e5a534f4-48091-129`. The later 180-second and 3,000-second messages also appear in
passing runs. [The design](DESIGN.md#capture-verdict-tests-under-builder-load-wp5) distinguishes those
deliberate controls from the cost of exercising them. Keep the suite in xtask's ordinary discovery. Record the
suite duration and load before and after the change using the targeted unittest run. Use those observations
to report the cost removed without making elapsed seconds a correctness assertion.

## WP6 Keep depth and identity with the submitted view across resize, discard and loss
