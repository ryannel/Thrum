# EFFECT-GRAPH log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/EFFECT-GRAPH/LOG.md`).

- 2026-11-27 Builder, WP7 second review. Preparation refuses retained storage writes from a draw with a
  transient colour attachment, and requires one backing texture per declared draw resource. Mac declaration
  and Metal attachment regressions passed, along with all four pinned checks.
  [Target evidence](../../../.orchestrate/evidence/EFFECT-GRAPH/WP7/second-review/README.md).
- 2026-11-27 Builder, WP7 third review. Preparation names and refuses a persistent-colour draw that writes
  transient storage, because detached capture skips that draw. Metal verified the refusal and all 128 pixels
  of the all-transient control in both submitted colour and detached capture. All four pinned checks passed.
  [Target evidence](../../../.orchestrate/evidence/EFFECT-GRAPH/WP7/third-review/README.md).
- 2026-11-27 Builder, WP7 fourth review. A draw that writes the registered sky overlay now triggers the
  same lighting refresh as a compute producer. Metal verified that the skip keeps the prior outputs and
  that writing refreshes overlay lighting, diffuse irradiance and all reflection mips before forward.
  All four pinned checks passed. [Target evidence](../../../.orchestrate/evidence/EFFECT-GRAPH/WP7/fourth-review/README.md).

- 2026-11-30 The V1 resume case reported a real elapsed-time world overload on the first run and passed on the second. WP8 applies WP5's controlled clock and readiness to WP4.9's submitted Metal frames.
  The deadline in `e22761bdc` allows more time to collect frames after a drop. It leaves elapsed
  host time driving the resident world. From the last passing workspace tip `55c61b791` to
  `f4096dc5fffe`, the only source change was APPLE-PRESENTATION WP20. Its shared completion path
  extracts the existing ordering rule into `take_completed`. Slot diagnostics start disabled on
  these hosts.
  The focused required-Metal case also exceeded ten seconds during planning. WP8 bounds its submissions by the lifecycle states and distinct interpolating ticks needed for the origin check.
- 2026-11-30 Builder, WP8. The V1 resident resume test waits for lifecycle replies and tick publications
  on a stepped clock. The submitted Metal case passed on its first attempt in 1.065 s under overlapping
  builds. At both observation gaps it recovered one resume origin at all three leads and kept each
  completed sample tied to its submitted view after the render owner observed a newer publication.
  [Target evidence](../../../.orchestrate/evidence/EFFECT-GRAPH/WP8/README.md).
