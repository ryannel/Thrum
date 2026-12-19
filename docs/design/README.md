# Thrum engine design

The design programme for a native-first, production-grade 3D engine on Mac, PC, browser and mobile app stores that makes full use
of each device's hardware; see the [hardware-native decision](decisions/HARDWARE-NATIVE-ENGINE.md). Purpose, V1 exit and
gates live in [the vision and scope document](../plans/VISION.md#why) and the build order in [the module list](../plans/ARCHITECTURE.md); where an older design here disagrees, they win. Existing implementations are candidates for later reconciliation, not the target.

- **Start here: [building a game](ENGINE-EXPERIENCE.md)** — project, world, target and run.
- [Visual review and human steering](AI-DEVELOPMENT.md#visual-review-and-human-steering): inspection lists, the evaluator and asynchronous owner steering.
- [Brief and conversation coverage](ARCHITECTURE-BRIEF.md): E01–E21 requirements, scope and retained ambitions.
- [Integrated design](SYSTEM-DESIGN.md), [composition](COMPOSITION.md) and [selected decisions](ARCHITECTURE-DECISIONS.md): core and 30 owners.
- [C4 contracts](CONTRACTS.md): shared invariants; modules link consequences rather than duplicate protocols.
- [Baseline](BASELINE-SPEC.md): initial scope, devices and workload admission; [construction order](CONSTRUCTION-PACKAGES.md).
- Owning mechanisms: [foundation](FOUNDATION-SPEC.md), [render](RENDER-SPEC.md), [play/environment](PLAY-ENVIRONMENT-SPEC.md), [network](NETWORK-SPEC.md).
- [Water commission and wider-provider design](modules/WATER.md): reviewed bounded dynamics/whitewater/optics, shared contracts, cost/proof plan and explicit remaining family gaps.
- [I1 headless slice](I1-HEADLESS.md): selected action/world/replica mechanism, cost account and [local evidence](../../.orchestrate/evidence/i1-headless/QUALIFICATION.md).
- [Maturity ledger](maturity.json) and [its rules](MATURITY.md): one row for each capability, with its implementation, correctness, visuals and device states and the work packages that prove them. Design digests are in [design-digests.json](design-digests.json).
- [Simplification findings and resolutions](SIMPLIFICATION-REVIEW.md): coordinated closure; [earlier review](PLAN-REVIEW.md).
- Creator acceptance: [scenarios](SCENARIO-WALKTHROUGHS.md), [first use](FIRST-USE-WALKTHROUGHS.md), [from scratch](FROM-SCRATCH-WALKTHROUGHS.md).
- [AI development](AI-DEVELOPMENT.md#how-work-runs): how work runs, the level-named skills and checks. Historical: [skill rationale](SKILL-WORKFLOW.md) and [programme](DESIGN-PROGRAMME.md).
- [Performance investment map](AI-PERFORMANCE.md#capability-investment-map), [design/process policy](AI-PERFORMANCE.md#performance-investment-from-the-first-design) and [campaign walkthroughs](PERFORMANCE-WALKTHROUGHS.md): deep optimization throughout construction, with trusted whole-engine evaluation.
- [Storage lifecycle](STORAGE-LIFECYCLE.md) and [journeys](LIFECYCLE-WALKTHROUGHS.md): assets, promotion, recovery and cleanup.
- Research: [modern engines](ENGINE-STRUCTURE-RESEARCH.md), [capability survey](CAPABILITY-SURVEY.md), [decision audit](ARCHITECTURE-AUDIT.md).
- [Earlier host assessment](HOST-AND-PLATFORMS.md) is historical; a custom host is selected.

Capability designs live in `modules/`; the design of each module the loop builds lives with its plan in `../plans/<MODULE>/DESIGN.md`; source/decision investigations are in `research/`. The maturity
ledger names, for each capability, its responsibility, its modules and the work packages its states rest on or wait on. Raw trials/captures stay
in `tmp/`; this directory contains durable decisions and compact evidence. No design status implies runtime proof.

Current repository commands are in `./dev help`; the next work is on [the status page](../plans/STATUS.md).
Imported reviews retain their original scope; [provenance](../provenance/IMPORT.md) explains relocated evidence and historical hashes.
