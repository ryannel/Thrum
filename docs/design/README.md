# Thrum engine design

Start with [the vision](../plans/VISION.md), [the north star](../plans/NORTH-STAR.md) (active release), and
[the module list](../plans/ARCHITECTURE.md). Where an older specification here disagrees with those or with a
module's `../plans/<MODULE>/DESIGN.md`, the module's design and plans win.

## Live authorities

- **[C4 contracts](CONTRACTS.md):** shared invariants across modules.
- **[Maturity ledger](maturity.json) & [rules](MATURITY.md):** one row per capability separating implementation,
  correctness, visuals, and device state.
- **[AI performance](AI-PERFORMANCE.md) & [performance philosophy](decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md):**
  cost accounts, tripwires, and dedicated tuning phases.
- **[Hardware-native decision](decisions/HARDWARE-NATIVE-ENGINE.md):** registry-selected native recipes, portable
  fallbacks, and promotion by measured win.
- **[AI development](AI-DEVELOPMENT.md):** visual review, human steering, and workflow rules.
- **[Graded examples](GRADED-EXAMPLES.md):** past review verdicts the owner confirmed or overturned.
- **[Design digests](design-digests.json):** SHA-256 pins of current design documents (`./dev refresh-design-hashes`).

## Active goals and decisions

- **[Lighting and camera](decisions/LIGHTING-AND-CAMERA.md):** unified dynamic GI, reflections, translucency, and
  post-processing design.
- **[Creative development & 3D physics](NEXT-GOAL-CREATIVE-DEVELOPMENT.md):** AI-native iteration, 3D dynamics,
  non-blocking light baking, and future open creation tools consolidation.
- **[Forest valley showcase](NEXT-GOAL-FOREST-SHOWCASE.md)** · **[Anti-gravity racer](NEXT-GOAL-RACER-GAME.md)** ·
  **[Swarm-survival game](NEXT-GOAL-SWARM-GAME.md)** · **[Sea & cloud port decision](decisions/SEA-AND-CLOUD-PORT.md)**.

## Pre-build architecture and historical records (Nov 2026)

These early-November design-programme documents remain as background reference (their live equivalents live in
[the SDK book](../sdk/README.md) and `../plans/<MODULE>/DESIGN.md`):

- **Requirements & system map:** [ARCHITECTURE-BRIEF.md](ARCHITECTURE-BRIEF.md), [SYSTEM-DESIGN.md](SYSTEM-DESIGN.md),
  [COMPOSITION.md](COMPOSITION.md), [ARCHITECTURE-DECISIONS.md](ARCHITECTURE-DECISIONS.md),
  [BASELINE-SPEC.md](BASELINE-SPEC.md), [FOUNDATION-SPEC.md](FOUNDATION-SPEC.md), [RENDER-SPEC.md](RENDER-SPEC.md),
  [PLAY-ENVIRONMENT-SPEC.md](PLAY-ENVIRONMENT-SPEC.md), [NETWORK-SPEC.md](NETWORK-SPEC.md),
  [ENGINE-EXPERIENCE.md](ENGINE-EXPERIENCE.md), [I1-HEADLESS.md](I1-HEADLESS.md), [STORAGE-LIFECYCLE.md](STORAGE-LIFECYCLE.md).
- **Pre-build reviews, walkthroughs & surveys:** [DESIGN-PROGRAMME.md](DESIGN-PROGRAMME.md),
  [CONSTRUCTION-PACKAGES.md](CONSTRUCTION-PACKAGES.md), [SIMPLIFICATION-REVIEW.md](SIMPLIFICATION-REVIEW.md),
  [PLAN-REVIEW.md](PLAN-REVIEW.md), [INTEGRATION-REVIEW.md](INTEGRATION-REVIEW.md),
  [WHOLE-ENGINE-REVIEW.md](WHOLE-ENGINE-REVIEW.md), [ARCHITECTURE-AUDIT.md](ARCHITECTURE-AUDIT.md),
  [ENGINE-STRUCTURE-RESEARCH.md](ENGINE-STRUCTURE-RESEARCH.md), [CAPABILITY-SURVEY.md](CAPABILITY-SURVEY.md),
  [HOST-AND-PLATFORMS.md](HOST-AND-PLATFORMS.md), [SKILL-WORKFLOW.md](SKILL-WORKFLOW.md),
  [SKILL-FORWARD-REVIEW.md](SKILL-FORWARD-REVIEW.md), [SCENARIO-WALKTHROUGHS.md](SCENARIO-WALKTHROUGHS.md),
  [FIRST-USE-WALKTHROUGHS.md](FIRST-USE-WALKTHROUGHS.md), [FROM-SCRATCH-WALKTHROUGHS.md](FROM-SCRATCH-WALKTHROUGHS.md),
  [PERFORMANCE-WALKTHROUGHS.md](PERFORMANCE-WALKTHROUGHS.md), [LIFECYCLE-WALKTHROUGHS.md](LIFECYCLE-WALKTHROUGHS.md),
  [TRAVELLER-APP.md](TRAVELLER-APP.md), plus `modules/` and `research/`.
