# Repository layout

| Path | Responsibility |
| --- | --- |
| `crates/` | Engine libraries with explicit ownership; currently provisional simulation, content runtime, render and network modules |
| `examples/` | Kit scenes that teach the public API and the engine's proving ground (`examples/v1-game`, frozen qualification content; engine work proves itself in its own crate or in the proving ground). Games live outside Thrum: the V1 showcase game lives in the games repository `/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game` and is verified against any engine checkout through `python3 scripts/game_gate.py v1-game`. The shared UIKit shell lives in `crates/thrum-app`. |
| `examples/v1-game/tests/fixtures/` | Frozen exact-image references and qualification inputs for the engine proving ground |
| `tests/fixtures/<module>/` | Test data a repository-level check or script reads, such as the showcase motion inputs and the `RENDER-2D` cost receipts, outside the recorded build inputs; data a Rust test reads sits beside that crate's tests |
| `tools/xtask/` | Host-only contributor command runner, never an engine runtime dependency |
| `scripts/` | Small repository/document validation tools |
| `.config/architecture.toml` | Registered workspace packages and allowed dependency edges |
| `.agents/skills/` | Focused engine-design and repository workflows |
| `docs/plans/` | The vision, the roadmap, the map of where things live, and a folder for each module with its design. The `DONE.json` files belong to the queue that closed on 23 December 2026 and are frozen, because repository checks read them |
| `docs/design/` | Contracts, accepted decisions, specifications and the maturity ledger |
| `docs/evidence/` | Frozen: the merge refuses a new or changed file here. It holds the last records a script still reads until they move to fixtures, and copies `evidence_store.py restore` writes, which Git ignores. Run records and reviews go in the working folder, `.orchestrate/evidence/<MODULE>/` |
| `docs/asset-tools/` | Context for agents that make assets: what the AI asset tools can do and where they fall short, with the research behind it. Read when making assets; not a method or a gate |
| `docs/provenance/` | Import origins and historical context, not working dependencies, and each module's record of what it copied or translated, from where and under what licence, as `<MODULE>.md` |
| `tmp/<task>/` | Ignored, owned disposable work with a bounded lifetime |
| `target/` | Ignored reproducible Cargo output |

Add another `examples/<name>/` only when an actual complete public-API game or demo exists. Add selected authored assets with
that game's own package and exact pins when needed. Do not create empty directories/crates for every
planned capability. Engine code must not depend on contributor tools, scratch work or example internals.

Plans, source and test data belong in Git; evidence does not. Bulk masters require a deliberately configured
LFS or durable store before they are claimed recoverable. No shared global cache or remote asset store
is configured. See [the lifecycle rules](ASSET-LIFECYCLE.md).
