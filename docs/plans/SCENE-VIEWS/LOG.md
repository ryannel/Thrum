# SCENE-VIEWS log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/SCENE-VIEWS/LOG.md`).

- 2026-12-03 CONTENT-LOOP WP9 design review, Must Fix 1. The secondary entity draw shares the main
  draw's row binding for the selected publication. CONTENT-LOOP WP9.1 proves this for a patterned row
  from the same camera on the texture switch frame. [Ruling](../ARCHITECTURE.md#row-base-colour)

- 2026-12-12 User, as the lead's task gives it: "Ray-traced reflections on water: yes, try them, under the same quality-settings rule." The plan's assumption that ray-traced reflection is not planned is reversed. Nothing of this module is built or changed: `RAY-TRACING` WP8 and `WATERS` WP39 build it, and a secondary view still traces no rays. [Track 11](../ARCHITECTURE.md#track-11-water-to-the-bar-of-grand-theft-auto-vi)

- 2026-12-13 WP5 takes the [ANIMATION WP3 proposal](../../../.orchestrate/evidence/ANIMATION/WP3/shadow-fit.md).
  The lateral fit is available before caster admission. Depth still follows the selected casters.

- 2026-12-14 WP5.1 exposes the current Sun layers at ordinary and secondary upload and carries their keys
  into both caster callbacks. [Mac CPU tests and trace](../../../.orchestrate/evidence/SCENE-VIEWS/WP5/proof.md)
  verified lateral coverage and texel scale against the final caster matrices across cuts, changed requests
  and depth extension. ANIMATION WP3 owns herd pose selection.

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). D6 → WP6. Headings only.
