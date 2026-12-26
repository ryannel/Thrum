# Thrum — contributor instructions

**Thrum has moved.** Work goes on in [thrum-engine/thrum](https://github.com/thrum-engine/thrum), whose `AGENTS.md` says where to
pick up: the vision, the state, what is in hand and what waits for the owner. On the owner's Mac its clone is
`/Users/ryannel/Workspace/thrum-engine`. Change nothing here. This repository keeps what came before 26 December 2026, and the
rest of this page was true until then.

Thrum is an AI-first, native-first Rust 2D and 3D game engine. These pages say what to work on and where it is:

- [The vision](docs/plans/VISION.md) holds the goal. Only the owner changes it, and every decision is held against it.
- [The roadmap](docs/plans/ROADMAP.md) holds the priorities: what is true now, what comes next and how it is proved.
- [Where things live](docs/plans/ARCHITECTURE.md) maps each job to its crates and its design.
- [The SDK book](docs/sdk/README.md) teaches making a game. Start there if you are making one.

## How work runs

- **Take the highest roadmap item nobody is on.** It has one outcome and one proof. Write no plan, log or status record:
  commit messages and the roadmap are the record.
- **Read what you touch, not the library.** [thrum-engineering](.agents/skills/thrum-engineering/SKILL.md) holds the shapes
  the code has adopted, and [CONTRIBUTING](CONTRIBUTING.md) the commands and tests. A design explains why; correct it in
  place when your change makes it untrue. Use the words in [the glossary](docs/plans/GLOSSARY.md).
- **`./dev quick` while you work.** It formats, lints and tests what your edit changed and says what it left out. Run
  `./dev check` once before you push, or `./dev check-docs` when you changed only documents. After a rendering change also
  run `./dev gpu-tests --changed`; `./dev slow` runs every slower tier
  ([the three commands](CONTRIBUTING.md#the-three-commands)).
- **Run Cargo as `./dev cargo`.** It has the compiler the checks use and builds incrementally. A plain `cargo` may be another
  compiler, and then everything is built twice.
- **Commit working steps.** The owner authorises pushing verified checkpoints to `main`. Publish or deploy nothing else.
- **Keep building.** Ask the owner only about the vision, spending, publishing, licensing, deploying or something that
  can't be undone, and carry on with other work meanwhile.
- **Look at the picture.** Judge visual work in motion, in the running scene, and have somebody who didn't build it look too
  ([visual review](docs/design/AI-DEVELOPMENT.md#visual-review-and-human-steering)). When asked to walk the test battery,
  follow [the visual battery](docs/CAPTURE.md#visual-battery).
- **Open no window on the owner's screens.** A run that does not test its window runs off-screen: `thrum shot`, `thrum mcp`'s
  `offscreen` target or engine capture. A run that does needs `python3 scripts/background_launch.py -- <command>`, built
  beforehand. Never wake the display or hold it awake yourself, and the Mac never locks
  ([windows and display sleep](docs/CAPTURE.md#unattended-appkit-windows)).
- **When you delegate,** name the model and effort, the outcome, the files that agent owns and the proof. Check the combined
  result yourself.

## Engine rules

- [CONTRACTS](docs/design/CONTRACTS.md) owns the rules shared between crates. Change one with its producers and consumers
  together. Each kind of state has one owner.
- [The maturity ledger](docs/design/maturity.json) says what each capability has proved. A landing edits a row in place only
  when what the row says changes ([the five rules](docs/design/MATURITY.md#what-a-landing-writes)).
- Make full use of each device's hardware, with a portable fallback, and promote a faster path only by a measured win
  ([the hardware-native decision](docs/design/decisions/HARDWARE-NATIVE-ENGINE.md)).
- Work out what is expensive or repeated often before choosing a representation
  ([the performance policy](docs/design/AI-PERFORMANCE.md#performance-investment-from-the-first-design)).
- Register crates and the crates they may use in `.config/architecture.toml`. Keep public boundaries narrow.
- The engine builds, tests and ships on its own, and engine crates hold no game types. `examples/v1-game` is the engine's
  proving ground. The V1 game itself lives in `/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game` and is checked
  with `python3 scripts/game_gate.py v1-game`.

## Repository hygiene

- Work only in this repository and preserve unrelated changes. The one named exception is
  `/Users/ryannel/Workspace/thrum-projects/thrum-games` for work on the V1 showcase game.
- Experiments go in `tmp/<task>/`, and records and captures in `.orchestrate/evidence/<MODULE>/`. Git holds neither. Data a
  check reads goes in `tests/fixtures/<module>/` or beside the crate's tests, and where something was copied from in
  `docs/provenance/<MODULE>.md`. Clean up what you made, including outside the repository
  ([the storage rules](docs/ASSET-LIFECYCLE.md)).
- Use no GPL or share-alike code or data.
- Broadsides is evidence to judge, not a design to follow. Its code and assets may be copied in once a Thrum design wants
  them ([the port decision](docs/design/decisions/SEA-AND-CLOUD-PORT.md)). Never change Broadsides itself.
