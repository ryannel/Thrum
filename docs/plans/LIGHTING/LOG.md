# LIGHTING log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/LIGHTING/LOG.md`).

- 2026-12-23 Planner, WP8 (L1). The battery session found the lamp highlight crossing the jamb in all 36 blocked Metal samples around `player.door` tick 846. [WP8](DESIGN.md#lamp-shadows-without-rays-wp8) cuts direct diffuse, specular and transmitted light in the cluster loop. Removed WP2 and WP5 from L1 because the direct term is independent of bounce.
  - Chose cached cube faces with a count and resolution setting. WP8.1–2 cover method selection, reuse and invalidation. WP8.3–8 require direct controls, the walk and moving door at 1× and cost records on portable Metal and hardware Chrome. Tracing stays with RAY-TRACING and cluster limits with WP14.
  - Owner, 22 December 2026, “If it finds any missing features it will ask you to plan them ... and then it should work as the builder its self.” Held for the visual battery Codex session by parking WP8 before WP5, outside the 40 places. The review at `a7facf3a4` concerns WP19 alone. Its finding and suggestions stay with that revision. No existing items changed.

- 2026-12-23 Planner: settled the one Must Fix finding of the design review at `a7facf3a4`, in WP19. The table now names what draws the rain yard's grass and
  pines, and ruling 8 for the first release and row 6 of the north star open those files. Reading every other scene against the code closed four more gaps:
  distant trees, rain and Sun in WP19.3, how wet a point is, and the launch choice that turns the factor off. Both suggestions taken.
  WP19.2 to WP19.4 changed, and nothing outside WP19. [Detail](../../../.orchestrate/evidence/LIGHTING/wp19-scene-check.md)

- 2026-12-23 WP4 review 1 fixes, on `b5c616d53` (captured before a rebase as `fa0d0265c`, the same renderer and examples). The march runs in the last frame's image, clipped to it, one pixel at a time after skipping 8×8 depth tiles it cannot meet.
  - Fixed: a hit must stand above the surface's own plane (`distant-wet-ground-reflects-itself`); no step is skipped at the image's edge (`metal-sphere-reflection-torn`); a ray starts where its surface was last frame, and the reflection fades as the surface or the hit moves from 1% to 3% of the image's height in a frame (`no-fade-on-motion`). CPU guards cover all three; Metal guards cover open ground and motion.
  - Verified: guards, new captures (`.orchestrate/evidence/LIGHTING/WP4/mac/inspection.md`, `.orchestrate/evidence/LIGHTING/WP4/chrome/inspection.md`), and costs. The wet strip's forward pass rises 1.43× on Metal and 1.53× in Chrome; the dry valley's 1.42× and 1.28×, up from 0.94× and 1.00×. On Metal that is the mirror sphere's own rays: with none marching, the same shader cost 1.15 ms against 1.11 ms. The same cause in Chrome is probable, not measured.
  - Left: a thin strip of sky reflection beside a post where the wall behind it is hidden, which WP9's rays could fill. WP1's bounce leaves a soft smudge behind the moving block's foot, with reflections off too.
  - Proposed item, now guarded in `thrum-render`: "A smooth object crossing the view at 20 m/s shows no reflection of its own last frame, and a reflection of a hit that moved further than a stated distance fades to the environment."
  - For the planner: the march needs the surface's motion, so `compose_reflections` splices a fourth statement into the light step's text. The shader rule prefers separate entry points and counts only `.replace(`, not this split and join. A hook in the light step would remove all four.

- 2026-12-23 Planner, WP20. The battery session found the outdoor horizon under the roof in both `player.store` takes at `73c0bf9d7`, even with WP4. [Local reflections](DESIGN.md#local-reflections-without-rays-wp20) fill screen misses from box-projected room captures on both targets before WP2 or WP5. Added the optional C08 case, the LIGHTING request and a proposed glossary entry.
  - WP20.1–3 guard admission, projection, weights and refresh. WP20.4–9 cover the original walk, crossing, door, time, absence and costs on Metal and Chrome. Parked for the owner's visual battery Codex session alone under the 22 December instruction, outside the 40 places.
  - The [latest review](../../../.orchestrate/evidence/LIGHTING/design-review.md) at `847c1cef4e6e` passed with no outstanding Must Fix. Left its lamp inspection and launch handoff suggestions to their packages under the owner's scope. No previous package or item changed. WP20 awaits independent approval.

- 2026-12-23 Planner. Replaced the completed WP1–WP3 handoffs in the plan with their final reviews. The 20–22 December entries above record the WP1 hold, WP2 regression and WP3 landing.
  WP1's handoff pointed to `ATMOSPHERE` WP14.2 for an example of injecting preparation failure. When WP2.6 cleared the earlier item results, the captures and costs for WP2.1–5 at `b2d4285fe` remained reusable for unchanged Mac output and work. The records are in `.orchestrate/evidence/LIGHTING/WP2/`.
