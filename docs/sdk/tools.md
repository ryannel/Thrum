# Tune a running game

Run your game from its project folder. Use the first command for a Mac window
or the second for a Chrome game.

```sh
thrum run
thrum run --web
```

With the game active, press F1. The tools open in a separate browser window.
You can also open the same page from another terminal in the game's folder.

```sh
thrum tools
```

The page connects to this local development run. It is not part of an exported
game. To keep F1 available for your game, choose a different key in the game
description. Pass `None` if you want to open the tools only by command.

```rust
use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Crowd")
        .scene(|_: &mut Scene| {})
        .dev_key(Some(Key::F2))
}
```

## Find out what is slow

Start with the [top-down template](new.md) and try the scene at a crowd size
that feels slow. Open **Profile**. The tick table names the rules in the
order the scene runs them. The highlighted row took the most time in that
tick. Watch several ticks before deciding what to change. Check the frame
table too. A slow rule costs simulation time, whereas an expensive render
pass can slow the picture even when the rules are fast.

## Find the enemy with the wrong value

In **Entities**, select the enemy prefab. Filter by an enemy component if
you need to narrow the group. Select the components you want in **Fields
from** and click a field's column heading to sort. For example, with health
in the table, sort it highest first to find a value above the prefab's
usual maximum. The heading gives the sort direction and the table names its
committed tick. The sort includes the whole group, not just the visible rows.

Choose an entity to watch all of its component fields as the game runs.
The watch has its own committed tick. A field need not be used by a frame
function to appear here. Edit a field and press Enter to try a value. The
world changes at the tick that admits the edit, and its movement is drawn
between committed poses just like a move made by a rule. The edit changes
the running game, not your source or prefab.

## Tune the controls already in your game

Open **Settings** to see your game's controls and their ranges. A control
marked **World · shared** reaches the rules at a committed tick. A control
marked **This screen · local** changes this game screen, without changing
the world. The tools page and your game's own settings panel show the same
values.
