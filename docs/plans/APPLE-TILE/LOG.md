# APPLE-TILE log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/APPLE-TILE/LOG.md`).

- 2026-12-20 Planner added WP20 after WP19 for [track 15 D1](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages).
  Stored depth and an opt-in continuation let contributors write identity without changing ordinary pipelines.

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

- 2026-12-21 APPLE-TILE WP20 added the forward depth and winning-primitive identity observation seam in `thrum-render` (`ForwardObservationRequest`/`Selection`/`Refusal`/`Destination`/`Result`, optional `SceneSurface::forward_identity`, `SceneContribution` identity hooks with nested `SceneContributions` forwarding, `PassKey::ForwardIdentity`, and `PassKey::ForwardObservationCopy`).
  Verified: CPU graph (WP20.1), CPU selection/forwarding (WP20.2), and Metal GPU tests on Portable and Apple Tile with `creation-counters` (WP20.3); combined two WP3 `display/tests/input.rs` tests into one to keep the device-test count flat. Held sky/light sources and WP19 references are untouched.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/WP20/README.md)
- 2026-12-23 Planner, `exact-images` failed twice at `portable-sdr-approach` on `bbd50d17b` after passing on `5a6af602f`.
  The [ruling](../ARCHITECTURE.md#ruling-on-the-filtered-sun-shadow) excludes the broad filter's false shade
  and incidental rounding. [WP21](DESIGN.md#closing-the-sun-leak-wp21) requires geometry for every moved region
  and equality elsewhere. WP19's intervening shader edit defeated an earlier reversal, so the control must
  recover all five sets on the final repair revision, including Chrome pixels checked against the old digests.
  The lead holds WP21 for the visual battery Codex session to land with the repair or drop if nothing moves.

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
