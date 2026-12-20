# Engine Proving Ground (`v1-game`)

**This package is engine test content, not the V1 showcase game.**

It holds the engine's proving ground and frozen qualification content: the grid, field and valley scenes, the frozen valley sources (`assets/showcase/`), presets (`params/`), routes (`routes/`), web capture pages (`web/`), and engine-module rigs and tests that Thrum's registered exact baselines and engine work packages read. It keeps the folder and package name `v1-game` while open engine checks still name it (it will be renamed to `examples/proving-ground` in `GAME-SPLIT` WP5).

## Where the V1 showcase game lives

The V1 showcase game itself lives in the games repository at `/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game` and builds against Thrum through its public API alone. Run and check it against any Thrum checkout through the game gate:

```sh
python3 scripts/game_gate.py v1-game boundary
python3 scripts/game_gate.py v1-game test
python3 scripts/game_gate.py v1-game exit
```

Engine work packages prove themselves in their own crates' tests or in this proving ground, never in a game.
