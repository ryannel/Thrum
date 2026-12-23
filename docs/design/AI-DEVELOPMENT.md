# AI-first engine and game development

Thrum is built for AI discoverability, headless tooling, and extreme iteration speed first — giving coding agents and
human designers the same view of the game, reliable public interfaces, and automated checks that catch regressions
before human review. For active workflow settings see [ORCHESTRATE.md](../../ORCHESTRATE.md); for code/test rules see
[CONTRIBUTING.md](../../CONTRIBUTING.md) and [thrum-engineering](../../.agents/skills/thrum-engineering/SKILL.md).

## Instructions vs. tools

Put guidance close to where it applies and enforce invariants in code, types, and checks rather than prose:

- **Short root instructions (`AGENTS.md`):** project identity, authoritative paths, and limits an agent cannot infer
  from the repository alone.
- **Task skills (`SKILL.md` + references):** non-obvious judgement, adopted code shapes, and diagnosis routes.
- **Types, public SDK, and linters:** narrow public surfaces (`crates/thrum`), ownership/visibility boundaries,
  `rustfmt`, Clippy, and `.config/architecture.toml` dependency guards.
- **Automated checks and headless capture:** `./dev check`, scheduled `main` checks (`gpu-tests`, `workspace-tests`,
  `long-tests`, `exact-images`, `cross-target`), deterministic replay, and T2 engine capture.

## How work runs

Delivery runs through the orchestrate skills configured in [ORCHESTRATE.md](../../ORCHESTRATE.md):

- **Planners** break goals into modules (`DESIGN.md`, `PLAN.md`, `DONE.json`) with clear mechanisms, interfaces, and
  checkable acceptance items.
- **Builders** implement one work package in an isolated worktree, verify it on target, and merge verified checkpoints
  to `main`.
- **Reviewers** judge finished work from a clean context — checking behaviour, architecture, and visual output in
  motion.

Every launch names its model and reasoning effort via `ORCHESTRATE.md`. Routine safe local work runs unattended; stop
to ask the owner only for changes to the vision or release scope, swaps into the first-release list, spending,
publishing, licensing, deploying, or irreversible actions — and continue unblocked work meanwhile.

## The development interface agents need

Whether working on the engine or building a game through the [Game SDK](../sdk/README.md), agents need fast,
self-describing, headless operations through the local CLI and MCP:

- **Discover:** version, targets, public APIs, capabilities, schemas, defaults, and tool commands.
- **Inspect:** committed world state, entity/component data, physics/lighting/nav diagnostics, asset revisions, and
  per-pass frame cost.
- **Change & build:** fast edit → cook → run loops with explicit revisions and clear errors; never silently activate
  stale builds or bakes.
- **Run, observe & collaborate:** isolated headless or windowed runs, deterministic replay, visual/audio capture,
  and shared playable views with copyable moment markers so human and agent always look at the exact same state.

Diagnostics carry clear IDs, source locations, and causes; bulk captures stay on disk linked from compact reports.

## Visual review and human steering

Agents judge visual output themselves so the owner steers direction and taste without becoming a bottleneck.

- **AAA look in motion, fast execution:** rendering work aims for shipped high-end game quality (such as *Red Dead
  Redemption 2* skies and *Sea of Thieves* water) as fast as possible — prioritising plausible, atmospheric, temporally
  stable visuals over academic physical accuracy. Physical/`f64` references are diagnostics for finding causes when
  output looks wrong, never pass gates.
- **Whole look first:** every visual review watches the running game in motion at 1× and asks first whether it would
  pass as the same feature in a shipped high-end game. Stills alone cannot certify animation, water, clouds, or pacing.
- **Layered verification:**
  1. *Automated checks & exact baselines:* catch NaNs, clipping, broken shaders, and unintended pixel changes
     (deliberate shader improvements refresh baselines in the same landing).
  2. *Inspection list & clean-context reviewer:* T2 engine capture (`still`, `fixed`, or `realtime`) on the named
     target, reviewed independently against the work package's shipped-game bar.
  3. *Asynchronous owner steering:* owner feedback adjusts the bar or records overturned verdicts in
     [GRADED-EXAMPLES.md](GRADED-EXAMPLES.md) without pausing ongoing builds.
- **Truthful target claims:** visual and hardware claims come only from the named target (or an explicitly labelled
  proxy), never from headless state checks or intended descriptions.
