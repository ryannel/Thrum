# ATMOSPHERE log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/ATMOSPHERE/LOG.md`).

- 2026-12-20 APPLE-TILE WP19 refreshed all five sets under the [shared receiver light ruling](../ARCHITECTURE.md#ruling-on-the-shared-receiver-light).
  The opaque forward changes in `33d0b7320` moved the registered samples. On `78180c886`, reversing
  `2a54df887` alone reproduced the claimed bytes. Also reversing the renderer changes from
  `33d0b7320` reproduced the old references. The full verifier passed on the refreshed candidate.
  [Comparisons and verifier records](../../../.orchestrate/evidence/APPLE-TILE/WP19/current/README.md)

  | Set | Previous pin | New pin |
  |---|---|---|
  | `apple-tile-native` | `866d95b7a1df1939c7aaa0b574e2bf2a72cc5f83ca00a04defcb5d98bc1cf562` | `155db8484561eb6cef31f869e17fddba4f82f127688fa46cc65201d8ddd5e1ae` |
  | `chrome-day-sdr` | `81a37f0ca25d1177e33c1dae7170cae4e73332efe6c3e5dba2e6ce2083555871` | `9b34062551242f6d628eb2f3eeb0e63d6525adad418ed14834d964e345b577a8` |
  | `chrome-day-scene-linear` | `4b42e6477ba5ea22411531d934f0561ac459e7f5b4fcaf88a6d1c67c38102e5a` | `6a5605f5abcb768162bce1d525b096e8bfc7573ab5b9c0909fd837b4e4132105` |
  | `chrome-night-sdr` | `5b5d0368efadeb84e1f71a3151f83818ae1e56a57023990761ae921c6c17df8f` | `bf8771f06cc0dac7a8bf621c99b0ba3455b8d3dcfc18b9b118c21cc648d6366d` |
  | `chrome-night-scene-linear` | `26faa57d5885ec2ecf817ccb247a1fddd83e3c7be3a26f1e50ef1f8b28fe549c` | `deec2261d8c2adffb7bbd86792df374d2dacc7b92731116af2af1d859b7dd448` |

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  The lead's hold is lifted for WP24, WP28 and WP33. WP33 (the review's items 8 and 9) is new, trial first.
  Checked against main: WP24's counts and WP28's three visibility taps are unchanged there, so both are ready as written.
  WP24 goes first because it touches none of the battery session's files. WP27 is marked later, behind the two cloud trials
  of `CLOUDS` WP56: it tunes the trace those trials may replace, and the settings it adds already exist in `ShadeConfig`.
- 2026-12-22 Planner: revised WP33 after [its design review](../../../.orchestrate/evidence/ATMOSPHERE/design-review.md) ([detail](../../../.orchestrate/evidence/ATMOSPHERE/WP33/design-revision.md)).
  1. The named airs and the ground colour are built whatever the trial finds. It picks only the default, and distance is judged only if that changed.
  2. WP33.2 adds Metal cases for the ground's share of the light, the opaque overlay and the probe's miss.
  3. This design and `LIGHTING`'s both say that a missed ray returns the sky's radiance, with the ground colour below the horizon.
  Suggestions 1 to 5 and 7 are taken. Suggestion 6 waits on `CREATOR` WP7.
- 2026-12-23 Planner: revised WP33 after [the next design review](../../../.orchestrate/evidence/ATMOSPHERE/design-review.md), which had one Must Fix finding: the two walks that judged distance have no land past 800 m.
  Distance is now judged in the valley, with ridges at 7 km, and on the lake without weather, with peaks at 3.4 km. The second asks for no air, so it shows the default itself.
  In the trial the lake and the coast without weather replace the two walks, so all five ranked views have land 2 to 7 km off. The river bend walk stays in the takes for the light in shade.
  WP33.4 now also asks whether the farthest land is paler than in the parent. The larger terrain without weather is an existing switch (`--off` in `scripts/capture_weather.py`), so no scene is added.
  Suggestions 1 to 3 are taken: the recorded ranking decides, the overcast coast is the view for solid cloud, and the valley is the bare one. Suggestion 4 waits on `CREATOR` WP7 and on WP27's and WP28's next change.

- 2026-12-23 APPLE-TILE WP21. The Sun filter in `914071927` spread contact shadow onto exposed ground and box faces.
  On `a2078f00c`, near and far comparisons share only covered receivers and resolvable penumbras. The isolated
  control matched all 1,966 old samples. The repair changes only leaked direct Sun on fully shaded terrain
  under the sphere and box 5061. We kept both night references and all identities. The [full verifier](../../../.orchestrate/evidence/APPLE-TILE/WP21/verifier.json)
  passed on `c47747fcf` with two new native images and two new Chrome day manifests.
  [Ruling](../ARCHITECTURE.md#ruling-on-the-filtered-sun-shadow) · [Masks and geometry](../../../.orchestrate/evidence/APPLE-TILE/WP21/README.md)

  | Baseline | Old pin | New pin |
  | --- | --- | --- |
  | `apple-tile-native` | `155db8484561eb6cef31f869e17fddba4f82f127688fa46cc65201d8ddd5e1ae` | `c1c82b235399ff4497b032fe7493e57a0b84351be73f56e9d80ee36dedd5c8b1` |
  | `chrome-day-sdr` | `9b34062551242f6d628eb2f3eeb0e63d6525adad418ed14834d964e345b577a8` | `5059e392d329dda8f9d79c6ad56078db2fd84a2a909095adc38954c9e0b42be1` |
  | `chrome-day-scene-linear` | `6a5605f5abcb768162bce1d525b096e8bfc7573ab5b9c0909fd837b4e4132105` | `017e7a12861091e4fcfd6d1bf50b01e863da641e7c43ff183f57795df9335d63` |
- 2026-12-23 Builder, WP24. The quality control `atmosphere.reflection filter` chooses the original taps (1, still the default) or a mip chain of level 0 (0).
  Verified ([evidence](../../../.orchestrate/evidence/ATMOSPHERE/WP24/README.md)): on the M3 Max the seven levels take about 0.16 ms instead of 0.69 ms, clear and under cloud.
  The look matches on both Mac recipes and in Chrome, without the faint rings the original draws near a low Sun. Levels 3 to 6 share a texel's taps across 16 to 64 invocations; summed in one, they cost more than the original.
  Not measured again: the governed Metal variant, which stays because it serves the original filter.
  **Proposal for the planner: make 0 the default.** It moves the reflected sky in `apple-tile-native` and probably the four Chrome sets (not run), which are `APPLE-TILE`'s,
  so rule 1 of [the exact baselines](../ARCHITECTURE.md#exact-baselines) needs a ruling and a refreshing work package first; `APPLE-TILE` WP21 holds them now.
  Seen, not caused here: direct sunlight goes out in one frame as the Sun's centre reaches the horizon, with both filters.
