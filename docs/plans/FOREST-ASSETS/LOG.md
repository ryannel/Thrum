# FOREST-ASSETS log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/FOREST-ASSETS/LOG.md`).

- 2026-12-11 Owner approved the AI asset tools guide; the lead's words: "add the AI asset tools guide for the agents that make valley assets (FOREST-ASSETS, VEGETATION, FAUNA, and any other module that makes assets) ... Keep the guide as written: it conveys intent, the outcome and each tool's capabilities, shortcomings and common mitigations, and leaves method to the agents. The owner was explicit that over-specifying hurts them, so do not turn it into steps, gates or required tools in any design or done-when file; point the affected designs at it in a line." Planner: the guide is tracked unchanged at [docs/asset-tools](../../asset-tools/README.md) with its three research references beside it, linked from the asset lifecycle rules and the docs index, and the design's Sources and tools section points at it in one line. No item, work package or interface changed. Adopting a third-party skill (`google-gemini/gemini-skills`, a reviewed subset of `EL4CTEO/blender-skills`) is left to the builder who needs it, who pins a commit and reads its scripts first; any API spend still needs the owner. VEGETATION's and FAUNA's designs are not pointed at it yet, because this task was limited to FOREST-ASSETS.

- 2026-12-13 Owner said "Yes, please prioritise what it needs as well. We're going to start building the valley show case but I'm going to work directly with another agent to do that." The owner and that agent will use Thrum's SDK in `/Users/ryannel/Workspace/valley-showcase`. Closed the standing queue, parked WP7 in progress and WP8 before it started, and kept WP6 parked. V1 qualification, tests, records and historic captures are unchanged.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP6 is reopened with its items unchanged and a limit of two failed reviews. WP7 (one failed review, unmerged at `0bf625184481`)
  and WP8 (not started) are dropped by the owner. WP7's handoff stays in the evidence folder.

- 2026-12-23 WP6 authored the herd: a buck, a hind on his skeleton and a hawk with a joint for each flight feather,
  each with a rig ANIMATION's cooker admits. Verified: two clean restores reproduce one root for each target without a
  credential. The cooker finds the authored strides of 0.98, 1.62 and 3.35 m, and planted hooves stay within 0.1 mm.
  Every skin stays above ground when bedded. WP3 restores to its own pins for both targets from its own commit
  `ead990baa`. On main it no longer does, because ANIMATION WP13 changed how skin normals cook.
  Choices: WP3's forms were sculpted afresh, the deer turns by walking an arc because the default set is exactly
  four loops, and only lie-down and get-up carry authored contacts.
  The deer's long strides exposed four faults in `thrum-animation`, fixed there with tests. A leg kept a change's
  difference past the moment its new gait landed it, so a hoof fell half a metre in one tick. A folded leg in an activity
  lowered the ground every other clip stood on. A standing animal's first hoof skimmed instead of stepping. A fast
  leg's speed carried through a change flung it forward, so a gait now changes where its legs come nearest the next
  one's, within a cycle of being asked, and sheds that speed first. No hoof now moves more than 5 mm in the tick it is
  set down. Probable: the 4 to 7 frames a second of the realtime takes come from the machine's load, so motion was also
  judged from takes stepped at 30 frames a second.
  [Restore and scene](../../../examples/v1-game/assets/forest-herd-source/README.md),
  [captures](../../../.orchestrate/evidence/FOREST-ASSETS/WP6/index.md)

- 2026-12-23 WP6 after its first failed review: the deer were sculpted again with muscle, about 30,000 one-triangle blades of fur
  each (the engine has no normal map for a moving skin), straight loaded forelegs and hind legs that lie beside the belly.
  Hooves slid at a change of gait because `thrum-animation` let the change's decaying difference carry them; such a foot
  now steps, and so does one a tight turn leaves splayed to the side. Verified: two builds give one root for both targets, strict restores pass, and each repair but the look has a check the failed
  version does not pass. Not measured: the fur's cost in a frame; a distant deer still carries every blade.
  [Captures and causes](../../../.orchestrate/evidence/FOREST-ASSETS/WP6/index.md)
