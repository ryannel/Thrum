# AI-first engine and game development

Thrum is built for AI discoverability, headless tooling, and extreme iteration speed first — giving coding agents and
human designers the same view of the game, reliable public interfaces, and automated checks that catch regressions
before human review. For code and test rules see
[CONTRIBUTING.md](../../CONTRIBUTING.md) and [thrum-engineering](../../.agents/skills/thrum-engineering/SKILL.md).

## Instructions vs. tools

Put guidance close to where it applies and enforce invariants in code, types, and checks rather than prose:

- **Short root instructions (`AGENTS.md`):** project identity, authoritative paths, and limits an agent cannot infer
  from the repository alone.
- **Task skills (`SKILL.md` + references):** non-obvious judgement, adopted code shapes, and diagnosis routes.
- **Types, public SDK, and linters:** narrow public surfaces (`crates/thrum`), ownership/visibility boundaries,
  `rustfmt`, Clippy, and `.config/architecture.toml` dependency guards.
- **Automated checks and headless capture:** `./dev check`, scheduled `main` checks (`gpu-tests`, `workspace-tests`,
  `long-tests`, `exact-images`, `cross-target`, `audio-module`), deterministic replay, and T2 engine capture.

## How work runs

Work comes from [the roadmap](../plans/ROADMAP.md) under the rules in [AGENTS.md](../../AGENTS.md). One agent takes one item
in its own worktree, proves it and pushes. Somebody who did not build it judges what a player would see.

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
     target, reviewed independently against the bar a shipped game sets.
  3. *Asynchronous owner steering:* owner feedback adjusts the bar without pausing ongoing builds.
- **Truthful target claims:** visual and hardware claims come only from the named target (or an explicitly labelled
  proxy), never from headless state checks or intended descriptions.
