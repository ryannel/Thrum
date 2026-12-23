# Documentation

| To | Read |
|---|---|
| Make a game | [The game maker's book](sdk/README.md), which `thrum docs` also prints |
| Choose what to work on | [The vision](plans/VISION.md) and [the roadmap](plans/ROADMAP.md) |
| Find the code for a job | [Where things live](plans/ARCHITECTURE.md) and [the repository's layout](REPOSITORY.md) |
| Know why something is built as it is | [Engine design](design/README.md) and each module's `plans/<MODULE>/DESIGN.md` |
| Know what a capability has proved | [The maturity ledger](design/maturity.json) and [how to read it](design/MATURITY.md) |
| Write a scene against the engine itself | [Engine scenes](ENGINE-SCENES.md) |

## How one part works

- **Pictures:** [rain and puddles](sdk/rain.md), [cooked meshes on entities](COOKED-MESH-ROWS.md),
  [sampling cooked products](COOKED-LEASES.md), [mesh stages](MESH-STAGES.md),
  [ray-traced shadows and occlusion](RAY-TRACING.md), [effects](EFFECTS.md), [sprite sheets](SPRITE-SHEETS.md) and
  [sprite scenes](SPRITE-SCENES.md)
- **Rules and movement:** [the 2D rules profile](SIM2D-RULES.md) and [3D collision](SIM3D.md)
- **Interface and sound:** [the game interface](GAME-INTERFACE.md) and [sound](SOUND.md)
- **Online play:** [message links](TRANSPORT.md), [sessions](SESSION.md) and [match hosting](MATCH-HOSTING.md)

## Proving and shipping

- [Capture](CAPTURE.md) covers pictures, videos, unattended windows and the visual battery. [Paired timing](PAIRED-TIMING.md)
  says which of two builds draws faster on a named walk.
- [The release page](RELEASE-PAGE.md) covers what a visitor downloads. `python3 scripts/sdk_site.py --out <folder>` builds the
  book as a static website, `python3 scripts/sdk_site_proof.py site` plays it in Chrome, and publishing it is the owner's
  step.
- [Asset lifecycle](ASSET-LIFECYCLE.md) says where work, evidence and builds are kept. [AI asset tools](asset-tools/README.md)
  is background for agents that make assets, and [import provenance](provenance/IMPORT.md) says where copied work came from.
