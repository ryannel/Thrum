# GAME-UI log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/GAME-UI/LOG.md`).

- 2026-12-20 Second batch of the demo games' requests, from all three games (story 6, systems 6, swarm E2), on
  the owner's words of 19 December: "be careful to assess each feature request and test to see if it belongs in
  the Thrum engine. Test this against whether it belongs in the game or in the engine, use leading game engines
  as your reference for how to decide and lean on a planner to help you make the call." Judged by Godot,
  Unity, Unreal and Bevy: a style on interface text, images, a game's own fonts and text in the world are
  engine work, planned as WP7 to WP9 under [seam ruling 6](../ARCHITECTURE.md#seam-rulings-for-game-ui). The
  tree, the runs and the font product already hold all of it; the SDK's `Ui` reached two looks. A fade and a
  credit roll over time are the game's. No item or design text of WP1 to WP6 changed.
- 2026-12-20 References chosen for WP8's titles: Hollow Knight's area titles, for lettering that stands over
  the scene with no box, and Celeste's chapter cards and credits, for type crisp at every size. Hades' boon
  cards were set aside: they are the bar for a choice (U6), not for a title.
- 2026-12-20 Revision after the design review of WP7 to WP9. MF1: WP8.2 no longer asks for twice the width at
  density 2; at each density it reads each glyph's ink and offset against that density's cooked sheet, advances
  and kerning. MF2: WP9 now depends on `GAME-SDK:WP100`, in the items, the plan file and module list row 24,
  and adds the font's sheet to WP100's slot report, building none of its own. Suggestions 1 to 6 taken; 7 and
  `Style::small()` left. [What changed for each](../../../.orchestrate/evidence/GAME-UI/design-revision.md)
- 2026-12-20 WP7 built: `Style` on `ui.text`, `title`, `status` and `time` through the `TextView` they now
  return, `ui.styled` for a block, and `texts()` on the test screen. The embedded font was recooked with the
  default set so `·` draws (978 KB compressed, was 340 KB). `ui.text` returning its view breaks a closure or
  match arm that ended in it; one test and two guide examples now end in statements. Verified: the seven
  `ui_style` tests, unstyled paint byte-identical to dc8b7adfd's, and the outside game's readings on Metal
  and in hardware Chrome. Probably true, not measured: the larger font costs no frame time.
  [Notes and evidence](../../../.orchestrate/evidence/GAME-UI/WP7/NOTES.md)

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). U1 → WP10. Headings only.
