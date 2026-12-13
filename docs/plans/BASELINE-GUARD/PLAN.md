# BASELINE-GUARD plan

The exact-image check runs on changed main every four hours and traces a confirmed regression to its commit.
The two-hour detection estimate and the 30-minute interval proposed for claim checks predate the owner's
21 November schedule change. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [the rules](../ARCHITECTURE.md#exact-baselines)

## Open for the human

- Assumption: the key-narrowing work of the earlier WP2, nine commits on the branch `build/baseline-guard`, is set aside and not merged. No proof is asked before a merge now, so a proof that survives more rebases saves nothing. The branch is kept as the record.
- Assumption: the run on main holds `chrome` as well as `gpu` (the task said `gpu`), because it drives Chrome and the settings give Chrome one run at a time. Chrome items can wait up to 16 minutes behind it.
- Assumption: `simulator` is declared an exclusive resource, and the 15 `ios-sim` items moved to it from `gpu`. The owner approved `gpu: 2, chrome: 1`; with `gpu` shared, two simulator checks could otherwise run on the one simulator at once.
- Assumption: when the run on main names a first failing commit and no fix has merged an hour later, the lead reverts that commit, as the approved report says, unless the failure log shows a cause outside the repository.
- Assumption: no builder is paused for a timing. Every timing is a tripwire taken under load, in a module's last work package too, and figures for a quiet machine wait for one window batched for every module, if they are still wanted. Only a sitting a design asks for by name, as `SHOWCASE` WP8's for stutter at 1x, pauses the others. From 15 to 18 November every last work package asked for a paused sitting, and `CULLING` WP3 and `SCENE-VIEWS` WP3 each stopped on it.
- Assumption: the guard stays its own module, so it does not sit on `APPLE-TILE`'s critical path.
- Assumption: macOS, the GPU driver, Chrome, Node and `wasm-bindgen` stay outside what any check pins. An update that moves an image shows as main failing, and the script may then name the first commit after the last pass, so the name is a lead for whoever reads the failure log.
- Assumption: the guard pins the files that choose the comparisons and decide equality, listed in the design, and not the PNG decoder they call from `scripts/run_v1_showcase.py`. `SHOWCASE`'s file changed in 19 commits in two weeks, and pinning it would ask a refresh record of each. The design lists it under what the guard does not stop.
- Assumption: the exact images keep being drawn from the build with `proving` on, on the Mac and in Chrome, because the capture page exists only there. No exact baseline draws the normal bundle, the one without test hooks. `GAME-SPLIT` WP3.3 checks what that bundle ships, not its pixels.
- Assumption: `GAME-SPLIT` WP3 is not held for the wrong Wasm hashes in the verifier's record. Its builder may not change the verifier, the fault moved no image, and the fix is WP3 here. The other choice keeps `GAME-SPLIT` WP3 failing review until WP3 here has merged.

- Assumption: one daily opportunity in the lead's quiet batch covers motion on a changed main tip. A release
  runs the motion check on its own revision. The ordinary exact-image schedule stays at four hours.

## WP1 A change that alters a registered exact image, on the Mac or in Chrome, is refused before it reaches main: done
[review](../../../.orchestrate/evidence/BASELINE-GUARD/WP1-review.md)

## WP2 A commit that changes a registered reference image or its comparison is refused at the merge unless it records the refresh: done
[review](../../../.orchestrate/evidence/BASELINE-GUARD/WP2-review.md)

## WP3 A passing exact-image record names the Wasm file that Chrome ran, and a run whose capture ran another fails: done
[review](../../../.orchestrate/evidence/BASELINE-GUARD/WP3-review.md)

## WP4 Exact images run on busy main and elapsed motion runs in a scheduled quiet window: done
[review](../../../.orchestrate/evidence/BASELINE-GUARD/WP4-review.md)

## WP5 A scheduler killed during native motion leaves the release revision pending: done
[review](../../../.orchestrate/evidence/BASELINE-GUARD/WP5-review.md)

## WP6 The quiet-window test passes on orchestrate 3.5.1 and drives the hourly runner through orchestrate's documented commands

Main's `workspace-tests` check fails until this merges, so keep it small: change the hourly-runner part of
`test_quiet_dispatch_and_verdict` as [the design](DESIGN.md#the-hourly-runner-in-the-quiet-window-test-wp6)
says and leave its other assertions alone. The scheduler needs no change. The test file is not a comparison
file, so no pin moves.

No item has a `check`, because orchestrate refuses `main-check <name>` inside an item check, for a fixture
repository too. Run the test and the whole file in your own shell with `ORCHESTRATE_SCRIPT` set to the
installed script, and keep the file's verbose output as the design says. The merge's `./dev check` runs the
file again on the merged work.

A [trial](../../../.orchestrate/evidence/BASELINE-GUARD/WP6-planning/public_trial.py) on a scratch repository
shows the route on 3.5.0 and 3.5.1 in about nine seconds: a `gap 1h` line holds the second `--start` at
`scheduled`, SIGTERM to the listed PID frees the check within about a second, and `--start` answers
`ALREADY_RUNNING` while another process holds the check. The hour counts from the first run's start. Use
what serves the items. The command reads the fixture repository's own settings file, where the test today
changes the loaded settings in the process (local merge, no setup command, the check's command).

Adding the configured command to the seeded record makes today's test pass on 3.5.1, and with it all 28
tests pass ([log](../../../.orchestrate/evidence/BASELINE-GUARD/WP6-planning/suite-3.5.1-with-seed.log)).
That confirms the cause, and it is not the fix, because the next change to the runner would break it again.

## WP7 The scheduled exact-image test gives the same verdict under load

Repair only `CaptureTiers.test_scheduled_exact_verdict` in `scripts/test_exact_baselines.py` and its
[CPU verifier](../../../tests/fixtures/baseline-guard/scheduled-verifier.py). Follow the
[checkpoint protocol](DESIGN.md#the-scheduled-exact-test-wp7). Leave production timing, pins and the
installed scheduler unchanged. Run the focused item with the installed script. As in WP6, run the full
file outside item checks with `python3 -m unittest discover -v -s scripts -p test_exact_baselines.py`
and `ORCHESTRATE_SCRIPT` set. Keep the event order and suite output in the WP7 evidence folder.
