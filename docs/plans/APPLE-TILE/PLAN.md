# APPLE-TILE plan

The Apple tile recipe and backend dataflow (gate G3t), governed by
[the boundary decision](../../design/decisions/G3T-METAL-BOUNDARY.md) and C04, C06, C07, C08 and C12.
[Design](DESIGN.md) · [brief](BRIEF.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md)

Work packages run in the order WP0, WP1, WP2, WP3, WP10, WP11, WP12, WP13; the IDs are kept for consumers, and M4–M9 were removed
as deferred work. Read [Sequence and dependencies](DESIGN.md#sequence-and-dependencies) and
[Proof and builder handoff](DESIGN.md#proof-and-builder-handoff) before starting any work package.

## Open for the user

- Assumption: Rounding alone cannot justify a WP21 replacement. Even the smallest stored difference must follow from closing the proved leak.

<a id="m0-proof-route-counters-and-capture-probe-pending"></a>

## WP0 A repeatable offscreen valley proves the comparison path: done
[review](../../../.orchestrate/evidence/APPLE-TILE/WP0-review.md)

## WP1 The valley selects a recipe and stores only actual future inputs

Criteria: D1.1–D1.5 in the done-when file.

- [x] Add truthful registry/override, per-variant storage and ready fallback; preserve COOKED-DRAW facts/selection. Prove Mac/Chrome exact bytes and simulator diagnostic function.
- [x] Retain actual target proof and run scoped checks plus `./dev check` before claiming.

## WP2 The existing frame lifecycle runs through one split graph

Criteria: D2.1–D2.5 in the done-when file.

- [x] Resolve review MF1 by rerunning both exact matrices on the jitter-gated release build, retaining revision, clean-diff and binary identity with unchanged WP0 baselines.
- [x] Merge graph and late surface binding; preserve refusal/loss/background/history rules. Complete attended OS-window matched-state reference comparisons and functional recovery.
- [x] Retain actual target proof and run scoped checks plus `./dev check` before claiming.

## WP3 G4 can replace the pre-tone linear input without changing SDR output

Criteria: D3.1–D3.4 in the done-when file. D3.5 moved to WP10 as D10.5 on 14 November 2026.

- [x] Settle review MF1 with fresh both-recipe OS-window observations on the exact reviewed binary in an unlocked session, retaining matched paused references, input, resize and replacement recovery.
- [x] Expose one colour/exposure input with exact identity substitution; keep tone/intermediate/present arithmetic. Migrate pass-name timing and prove attended window function.
- [x] Retain actual target proof and run scoped checks plus `./dev check` before claiming.

## WP10 A stateful native segment composes inside one submission

Criteria: D10.1–D10.5 in the done-when file.

- [ ] Start with exact same-submit copy/select fixture and twin. Then prove route/history, held lifetime, discard/reset and diagnostic simulator background race.
- [ ] Retain actual target proof and run scoped checks plus `./dev check` before claiming.

## WP11 Native providers survive replacement and expose truthful timing

Criteria: D11.1–D11.3 in the done-when file.

- [ ] Use bounded extent fixtures and prepared twins for replacement/rejection/errors, complete generation retention and explicit clock-domain timing.
- [ ] Retain actual target proof and run scoped checks plus `./dev check` before claiming.

## WP12 An integrated record states qualified wins and remaining targets

Criteria: D12.1–D12.6 in the done-when file.

- [ ] Rerun retained mechanisms and full workload, actual final Mac window, exact Chrome baseline, and COOKED-DRAW-dependent simulator function; record sustained costs and owed qualifications.
- [ ] Retain actual target proof and run scoped checks plus `./dev check` before claiming.

## WP13 The native Metal step runs any provider through one interface, and the copy/select witness is the first

[The design](DESIGN.md#the-native-segment-and-its-providers-wp13) says what the segment keeps and what a provider
supplies. The lifecycle to lift out is in `crates/thrum-render/src/synthetic/native_witness.rs`, the raw recording
in `crates/thrum-render/src/apple_tile.rs`, and their callers in `runtime.rs` and `synthetic/scene_graph.rs`.
`APPLE-PRESENTATION` WP8 looks for the interface in `crates/thrum-render/src/apple_tile/`. The frame sample's
native outcome and the witness's report are read by the governor, submitted capture, `thrum-app`'s qualification,
the game's capture and the iOS shell: keep each working. `APPLE-PRESENTATION` WP8's unmerged checkpoint
(`build/apple-presentation` at `2252c56af`) changes `examples/v1-game-ios/src/ios/render.rs` and `witness.rs`, so
change there only what a rename forces. D13.2's second provider is test data: make it as small as its five cases
allow, and keep it out of ordinary builds where the code lets you. The witness's twin resets after every dropped
candidate today and must go on doing so, by the declaration the design gives it, while the second provider's
twin keeps its history through a refused acquisition.

## WP14 The native matrices can run exact checkpoints and elapsed motion separately

[The matrix selections](DESIGN.md#fixed-comparisons-and-realtime-motion-wp14) are the interface for
BASELINE-GUARD WP4. Keep the combined run as the default for existing callers. Apply the native pin update
in this landing under [the ruling](../ARCHITECTURE.md#ruling-on-exact-images-and-realtime-motion).

## WP15 Fixed capture cancellation waits for its worker to be ready

WP14's CPU cancellation fixture starts a driver, a fixed child and a worker. It gives the worker five
seconds to publish its PIDs, gives the driver three seconds to exit, and lets the worker finish on its
own after thirty seconds. The first attempt at `17eb0a5b0165` failed before it sent the signal.
Exercise delayed readiness and an exit before readiness through the fixture, using controlled events.
[Cancellation protocol](DESIGN.md#cancellation-of-a-ready-fixed-capture-wp15).

## WP16 The Apple renderer prepares and records recurring commands within less render-worker time

Start at the scene encoder, the preceding encoder's finish in `apple_tile/segment.rs`, and the frame host’s
ordered submit. Measure both routes on one admission path. Record the serial comparison and the selected
recipe's fallback, including work shifted to helpers, submit or the GPU. [Encoding design](DESIGN.md#render-worker-command-encoding-wp16)

Stop rules, for every work package:
- D2.5, D10.5 and D12.3 need attended setup: an unlocked active Mac session and Screen Recording permission for the
  OS capture process. Missing setup leaves those rows open while unblocked work proceeds; never automate a grant.
- WP12's cooked simulator scene waits on `COOKED-DRAW`; never build a substitute.
- Never silently refresh a baseline, and never widen a comparison metric in place of exact bytes.

## WP17 The reviewed Sun storage and low-Sun shadows become the default with exact references

Review the two producer candidates on their integrated shipping selection before promoting the default.
Record the disposition of all five sets and share the hashes with ATMOSPHERE.
[Owner review and landing](DESIGN.md#reviewing-the-exit-sun-references-wp17)

## WP18 The reviewed exit lighting and SDR highlights ship with verified references

Compare matched samples from the individual and combined repairs. Activate the reviewed defaults with
their exact-reference disposition and give SHOWCASE the shipping revision.
[Activation and verification](DESIGN.md#promoting-the-integrated-exit-repairs-wp18)

## WP19 The exact-image check on main passes again, with references that follow the shared receiver light

Before replacing anything, verify the old references with all of `2a54df887` reversed and all of
`33d0b7320`'s `crates/thrum-render/src` changes reversed. With only `2a54df887` reversed, verify that
the claimed revision's images still match exactly. Both builds are scratch. Refresh from the claimed
revision alone. Leave renderer, water, air, weather and display files out of the landing.
[Refresh and its limit](DESIGN.md#following-the-shared-receiver-light-wp19)

## WP20 A capture can keep the depth and code of the surface that won the forward draw

[The interface](DESIGN.md#winning-depth-and-identity-wp20) starts at `synthetic/scene_graph.rs`,
`synthetic/forward.rs` and `contribution.rs`. Check the day depth selection in `synthetic/target_storage.rs`
and the list forwarding in `contribution/list.rs`. The caller in this package is a small test using the
renderer. T2-CAPTURE WP6 owns the tap and Chrome run. Leave the held sky and light sources and WP19's
references alone.

## WP21 The exact images match the repaired Sun shadow on Mac and in Chrome

The lead holds this package for the owner's visual battery Codex session alone, outside orchestrate's
builders and the [40 places](../NORTH-STAR.md#the-40-places). After independent design approval, use
the [final shader repair and its control](DESIGN.md#closing-the-sun-leak-wp21). Prepare the refresh on
the repair branch for one landing under the [ruling](../ARCHITECTURE.md#ruling-on-the-filtered-sun-shadow).
If the repair has landed, follow it immediately. Drop WP21 if no reference moves.
