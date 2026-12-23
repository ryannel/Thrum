# Thrum — contributor instructions

Thrum is an AI-first, native-first Rust 2D and 3D game engine built for AI discoverability, extreme iteration speed,
AAA-calibre visual fidelity, and hardware-native performance. Start at
[README](README.md), then the ambitions in [the vision document](docs/plans/VISION.md) and your module in
[the module list](docs/plans/ARCHITECTURE.md). The V1 showcase game lives in the games repository
`/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game` and is built and verified against any Thrum checkout through
`python3 scripts/game_gate.py v1-game`. `examples/v1-game` is the engine's proving ground with frozen
qualification content; engine work packages prove themselves in their own crates or in the proving ground,
never in a game. Future SDK commands in design documents are proposals, not commands to run.

## How work runs

Use the agreed terms in [the glossary](docs/plans/GLOSSARY.md) in code, documentation and conversation.

- The [project settings](ORCHESTRATE.md) configure the orchestrate skills. The lead runs `plan` to start
  a planner, `review` to start a reviewer, and `build` for an unattended build. The builder skill covers
  building and proving one work package.
  [thrum-engineering](.agents/skills/thrum-engineering/SKILL.md) holds the engine rules they use.
- For code changes, read [CONTRIBUTING](CONTRIBUTING.md) and use `./dev check`; documentation-only work uses
  `./dev check-docs`, and `./dev help` lists the implemented commands. Ordinary fixes need only their owning design,
  the relevant contracts and affected consumers, not the whole design library.
- Keep building. Agents review visual output themselves (images and sequences) and independently, following
  [visual review and human steering](docs/design/AI-DEVELOPMENT.md#visual-review-and-human-steering). Owner digests
  are asynchronous: never wait for a reply to a progress report. Stop to ask only for direction changes, spending,
  publishing or irreversible actions, and continue with unblocked work meanwhile.
- For unattended Mac windows use `python3 scripts/background_launch.py -- cargo run --locked -p v1-game`
  or pass your own native command after `--`. The wrapper leases one run area of the shared virtual
  display, which a per-user display host creates and keeps until logout or restart, and whose pointer guard keeps
  the owner's pointer off it; it waits when every area is
  held, and ends the run after 30 minutes (`--limit SECONDS` for less) or when its launching shell exits. A boot
  may create the display five times (the display creation budget), and the host refuses a creation while the
  ColorSync daemons are overloaded (the load gate): the lease exits 75 naming the reason; the remedy is a restart,
  never a retry. `python3 scripts/display_host.py status`, `stop` (only with no lease held) and `audit` report,
  end the host and name stale checkouts; a builder whose checkout the audit names takes `main` before it opens a
  window. It is for runs that need the real window: a game run that does not test its window runs
  off-screen (MCP's `offscreen` target, `thrum shot`, T2 engine capture). Build before the wrapper, not inside it. Orchestrate roles default to the background window policy, and native check/capture
  tools lease their area. Games lease through this checkout's wrapper. Use foreground windows only for attended qualification.
  See [unattended AppKit windows](docs/CAPTURE.md#unattended-appkit-windows).
- Let the Mac's display sleep; the display sleeper (`scripts/display_sleeper.py`) puts it back to sleep once nothing
  holds it and the owner is away. A run that needs a real window takes a lease and wakes nothing itself: a lease
  that finds the panel asleep wakes it, after gathering with the leases that ask within the gather time (60 s,
  `gather_s` in the sleeper's `settings.json`, which the lead changes), and `display_host.py status` shows the gather
  time and `leases_waiting`. Don't wake it or hold it awake by default: temporary virtual displays, offscreen
  captures and headless Chrome don't need the built-in panel. Wake it only for work that shows on the built-in panel
  (attended panel sittings) or a run that has stalled because the display slept, hold it for that run only, then let
  it sleep. The Mac never locks: `CGSSessionScreenIsLocked` reads true while the display sleeps or idles. Wake it
  with `caffeinate -u -t 3`; if the flag is still true, cycle the display with `pmset displaysleepnow`, wait three
  seconds, then run `caffeinate -u -t 3` again. Never end `BLOCKED` for a locked Mac or ask the owner to unlock it.
- If work is delegated, name the model and effort (medium by default) and give the delegate the shared contracts, file
  ownership, affected consumers and completion criteria. Integrate and verify the combined result sequentially.
- Local commits are verified checkpoints. The owner authorises pushing verified checkpoints to `main`, as
  ORCHESTRATE.md's `Merge` line says. Don't publish or deploy anything else without authorisation.

## Walk the visual test battery

The battery tests Thrum. Rank engine defects by their impact on the player. Improve a test asset only
when it helps expose or verify engine behaviour. Keep art feedback separate from the engine ranking.

When asked to “walk the test battery” or rank visual issues, follow the
[visual battery procedure](docs/CAPTURE.md#visual-battery). Use the requested round or the latest complete
`player-*` round in `.orchestrate/evidence/CLOUDS/visual-rounds/`. The original six visits remain available with `--suite classic`.
In a worktree without the evidence link, use `$(git rev-parse --path-format=absolute --git-common-dir)/orchestrate/evidence/`.
Report the recorded revision. If the requested build has no matching round, capture both backends in a fresh directory.

1. Open `watch.html` before reading findings. Give a second reviewer the same unlabelled movies.
   Watch every journey independently in motion at 1× and judge how natural
   and correct the movement looks to a player. Check suspected defects
   at the same tick on Metal and Chrome WebGPU. Save a unique `review-<agent>.json` in the round directory
   with the scene, backend, tick, impact (1–5), visible symptom and expected result.
2. With `out` set to that directory, run `python3 scripts/visual_battery.py rank "$out" --shared` to contribute
   to the [shared findings and reproduction steps](.orchestrate/evidence/CLOUDS/visual-rounds/FINDINGS.md).
   Reuse existing issue keys after independent review. Group synonyms and rerank. Priority follows median visual impact, independent
   reviewer count, then scenes affected. Give release scenes priority on ties.
3. Replay the top three engine issues in `ranked.html`. Report each with a timestamped evidence link,
   affected backends and a visible test for success. For a ranking request, stop there. When asked to fix them,
   fix the top three, capture both targets, compare with `--previous`, then walk the whole battery again and rerank.
   Send missing engine capabilities to the Thrum Delivery Lead in Claude Code for planning, then build the agreed features.

## Engine rules

- [C4 contracts](docs/design/CONTRACTS.md) own shared invariants. Resolve changes with producers and consumers before
  building dependent features. Keep one authority for each kind of state.
- [The maturity ledger](docs/design/maturity.json) owns capability status: one short row for each capability, with
  implementation, correctness, visuals and device kept apart and a pointer to the work packages that prove them. A
  landing edits a row in place only when it changes what the row says, by
  [the five rules](docs/design/MATURITY.md#what-a-landing-writes); repository checks prove none of the states.
- The goal is full use of each device's hardware. Follow
  [the hardware-native decision](docs/design/decisions/HARDWARE-NATIVE-ENGINE.md): registry-selected recipes and
  accelerated paths, a portable fallback, promotion only by measured win.
- For capability design or performance-sensitive code, use
  [the performance policy](docs/design/AI-PERFORMANCE.md#performance-investment-from-the-first-design): account for
  expensive and frequently repeated work before choosing representations. Specialised internals are welcome when
  verifiable and worthwhile; preserve public semantics, stability and quality. Routine edits need scoped checks.
- Register real crates and permitted workspace dependencies in `.config/architecture.toml`. Keep public boundaries
  narrow; avoid speculative packages and dependencies.

## Repository hygiene

- Work only in this repository and preserve unrelated changes. The one named exception is `/Users/ryannel/Workspace/thrum-projects/thrum-games` for work on the V1 showcase game.
- Keep experiments in `tmp/<task>/`. Run records and review captures go in the working folder,
  `.orchestrate/evidence/<MODULE>/`, which Git does not hold; data a check reads is test data in
  `tests/fixtures/<module>/` or beside the crate's tests; a provenance record is tracked at
  `docs/provenance/<MODULE>.md`. The merge refuses a new or changed file under `docs/evidence/`. Follow
  [the storage rules](docs/ASSET-LIFECYCLE.md) for bulk outputs, profiling and temporary Python environments, and clean
  up owned recordings and environments at closeout, including tool-created scratch outside the repository.

## Broadsides

Broadsides is a resource, not a design authority or a build dependency. Designs start from first principles and aim
for the best system for Thrum; what Broadsides built, and [the port decision](docs/design/decisions/SEA-AND-CLOUD-PORT.md)
that describes it, are evidence to judge, not a template. Once a design is settled, Broadsides code, shaders and assets
may be copied in and reused as is wherever they serve it. Don't modify Broadsides itself or apply its TS/foundation
workflow here.
