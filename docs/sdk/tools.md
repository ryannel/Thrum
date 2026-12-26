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

The strip under the page's title [holds the play so far](#go-back-and-keep-what-just-happened).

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

## Go back, and keep what just happened

Something odd happened, and it is over. Press **F2** in the game, or **Keep the last 30 s** on the tools page.
The last half minute is kept as a [take](compare.md#point-at-a-moment) and the game goes on. What you get is one line,
a **marker** of the tick in the picture that is taken then, a few ticks after the key:

```text
thrum1:7a7a16af…:07e1253a…:f0:t1870:0.4
```

F2 puts it on your clipboard. Paste it to your agent beside your own words, and the agent stands at that tick in a
game of its own, in the same world, with everything you did before it. If you
[pointed at a thing](#point-at-a-thing-in-the-game) on the way, the marker names that too.

You can also go back yourself. **Pause** the game on the page and drag the strip: the game stands at any tick of the
last five minutes, as it was. **Play** shows what you did from there again and then hands the game back. **Play on
from here** forgets what came after and lets you try something else. A match can't go back, because its ticks are made
by every machine in it. What your game saved stays as it was until you play on another way
([its slots then](saves.md#saves-of-a-game-that-went-back)).

Your own agent, or `thrum takes --keep` in the game's folder, keeps the same thing. `--seconds` takes up to 300. To
give a play to somebody else, [send it](run.md#send-a-play-to-somebody).

F2 is yours when an action of the game is bound to it.

## Find out what is slow

For a repeatable tuning session, make a [top-down game](new.md).

```sh
thrum new crowd --template top-down
cd crowd
```

Replace `src/lib.rs` and `src/rules.rs` with the examples below. The game
keeps the template's top-down view and gives it 2,000 enemies of one prefab.
It deliberately adds both a costly rule and one bad starting value. Leave
the generated runner in `src/main.rs` as it is.

```rust
// src/lib.rs
use thrum::prelude::*;

mod rules;

pub fn game() -> Game {
    Game::new("Crowd")
        .add(rules_module!(crate::rules))
        .max_entities(2048)
        .settings::<rules::Tuning>()
        .scene((rules::arena, screen))
        .add(rules::prefabs)
}

fn screen(scene: &mut Scene) {
    scene.camera(Camera2d::fit(24.0, 17.0));
}
```

```rust
// src/rules.rs
use thrum::prelude::*;

#[derive(Component)]
struct Health {
    points: u32,
}

#[derive(Resource, Default)]
struct Scratch(u32);

#[derive(Settings)]
pub(super) struct Tuning {
    #[slider(0.0..=2.0, default = 1.0, step = 0.1, label = "Crowd speed")]
    speed: Num,
}

prefabs! {
    const ENEMY: Prefab = "enemy";
}

pub(super) fn prefabs(game: Game) -> Game {
    game.prefab(ENEMY, (
        Health { points: 100 },
        Shape2d::circle(0.12).color(Color::rgb(0.92, 0.43, 0.29)),
    ))
}

pub(super) fn arena(scene: &mut Scene) {
    scene.resource(Scratch::default());
    scene.on_enter(populate);
    scene.rules((drift, redundant_scan));
}

fn populate(mut entities: Entities<'_>) {
    for index in 0..2000_u32 {
        let points = if index == 1817 { 1000 } else { 51 + index % 50 };
        let x = num(-10.0) + Num::from(index % 50) * num(0.38);
        let y = num(-7.0) + Num::from(index / 50) * num(0.35);
        entities.spawn(ENEMY.at(x, y).with(Health { points }));
    }
}

fn drift(mut enemies: Query<'_, &mut Transform2d, With<Health>>, tuning: Res<'_, Tuning>, tick: Tick) {
    for enemy in &mut enemies {
        enemy.position.x += tuning.speed * tick.dt();
        if enemy.position.x > 10.0 {
            enemy.position.x = num(-10.0);
        }
    }
}

fn redundant_scan(mut scratch: ResMut<'_, Scratch>) {
    let mut value = scratch.0.wrapping_add(1);
    for _ in 0..1_000_000 {
        value ^= value << 13;
        value ^= value >> 17;
        value ^= value << 5;
    }
    scratch.0 = value;
}
```

Run it with `thrum run` or `thrum run --web`, then press F1. Open
**Profile** and watch several ticks. The highlighted `redundant_scan`
row is the slow one. It loops a million times and only writes
`Scratch`, which no gameplay rule reads. Remove it from the rule list
and compare the next run. Check the frame table separately. A slow rule
costs simulation time, whereas an expensive render pass can slow the
picture even when the rules are fast.

## Find the enemy with the wrong value

In **Entities**, select the `enemy` prefab. There should be 2,000 rows.
Select `Health` in **Fields from** and sort **Health.points** highest
first. The first row has 1,000 points, while the next row has 100, the
prefab's default. No name or appearance identifies the outlier. The
sort covers all rows, and the table names its committed tick.

Choose that row to watch all its component fields as the game runs.
Use **Review ticks** to look back through recent committed reads, then
**Back to live** to resume watching. In the live view, change
`Health.points` to `100` and press Enter. That fixes the running world
at the tick that admits the edit, not your source or prefab. Fix the
starting value in `populate` to keep it fixed next run, or press
[**Keep**](#undo-or-keep-what-you-changed) where one number of your source gives it. You can also
edit a position. It is drawn between committed poses, just like a
move made by a rule.

## Read what the game says

The **Log** tab shows what went wrong and what your rules say with
[`log!`](rules.md#say-something-from-a-rule). Each line of your source has one row, with how often it spoke
and what it said last. Search by rule, entity, tick or words: `c` in **Entity** leaves what was said about
that one thing. What a `println!` or a `dbg!` wrote is listed below.

When a rule fails, the page says so whichever tab is open, and the game waits at the tick before for a
correction.

## Point at a thing in the game

Often you see the wrong thing before you know its name. Press **Point in the
game** in the tools page and move the pointer over the running game, in its
window or its Chrome tab. A frame goes round whatever is under the pointer, with
its name and the line of your code that made it. The game goes on, and your
pointer does not play while you point.

Click a thing to choose it. **Entities** then opens on it, with every field open
to change, and above them what it is: where it was made, the file and the mesh
behind it, what lies behind it and which lamps light it. A model, a sprite, a
tile, a shape, the ground, an effect and a line of the interface can all be
chosen. What is no entity has no fields, and says where it was made.

Press **Esc** in the game, or **Stop pointing** in the page, to play on.

An [agent beside you](why.md#ask-what-the-person-points-at) can read what you
chose, so you can say "make this one taller". It can also point back: a frame
with a different colour is the agent's.

## See what a character has in mind

**Minds** shows when a 3D game has a `Walker3d` or a `Senses3d`. It lists what each one has in mind,
and refreshes four times a second: its order and the line of your rule that gave it, how that goes,
whom it knows and for how long, why it does not see the others, and what it did before. While the view
is open the game draws the same: the ground that walkers know, everybody's way, what each one sees,
which is red while that is somebody, and the places it remembers.

So a guard who stands there while the hero walks past shows why at once. His `looks` says that the hero
is hidden, or outside his cone, or that nothing in the scene is on the layers he looks for.
[Characters with a mind of their own](minds.md) teaches the words.

## Tune the controls already in your game

Open **Settings** to see your game's controls and their ranges. A control
marked **World · shared** reaches the rules at a committed tick. A control
marked **This screen · local** changes this game screen, without changing
the world. The tools page and the panel beside the game show the same
values.

In the example, drag **Crowd speed** to zero to stop the drift, then
raise it to see the crowd move again. This control is shared, so the
rule reads the new value once the world admits it.

Under them stand the light, the look and the camera of a 3D scene that runs: how high the sun is
and where, the haze, the moon, the exposure, and how the camera stands. They are what the scene function
gave with `sky`, `camera` and `look`, and moving one moves it for that scene until you undo it or keep it.
A frame function that sets the same one sets it again in every picture, and the list below says so.

These values are yours. `Game::settings` and `Game::local_settings` register
what you tune, and every start takes the values in your source, so
[keep a good one there](#undo-or-keep-what-you-changed) when you have found it. An exported page or app has no
panel, no profiler and no way to change them. What a player should be able
to change is an option: `Game::options` and `Game::local_options` take the
same `#[derive(Settings)]`, keep the player's choice on their machine and put
it in [the options menu](menus.md#offer-the-games-own-options).

## Undo or keep what you changed

As soon as you change a value, in **Settings** or of an entity, a list stands above the views. An agent at
the same game has the same list, with what it changed too. Each line says what was changed, from what to
what, by whom, and which line of your source gives that value now.

- **Undo** puts the value back to what it was before the last person changed it. Press it again to
  take back who came before.
- **Keep** writes the number into that line, the way the line is written: `5.0` becomes `3.5`, a hexadecimal
  colour stays one, and `const JUMP` changes where `JUMP` is. Nothing else in the file moves, and the
  game takes the save as it takes any of yours. A haze that your scene never named gets a call of its own,
  as `.haze(0.3)`. The exposure needs `.look(Look::standard())` on your `Game` to go into, and a sky or a camera
  its line in the scene, so add that first where the list says so.

| It is given by | What Keep changes |
|---|---|
| `#[slider(.., default = 5.0)]`, a toggle or a choice | The default |
| `Transform3d::at(4, 5, -6)`, `Health { points: 51 }`, `.lumens(5_000)` where the entity is spawned | That argument, field or call |
| `for [x, y, z] in LAMPS` | The one row of `LAMPS` that made this entity |
| A constant or a function of your source | The constant, or the line inside the function |
| `Health::full(100)`, which you wrote yourself | What `full` puts into that field: the `100`, or the number inside `full` |
| Only the prefab | The prefab, after it has told you how many others are of it |

Some lines ask before they are written, and **Keep** is then **Keep all the same**: you edited the
number since you moved the slider, the constant, the `let` or the function is used elsewhere too, or the line
made more than one entity. If somebody else moved the value while you looked at it, the button is refused and the list
shows the new value first.

An entity that is gone by now says so, and **Undo** takes its line off the list. **Keep** still writes the
number for the next one that the line makes. The list holds 256 changes, and says so when it has to leave one out.

What cannot be written back says why. A value that your code works out, such as `num(2.0) * 3`, has no one
number to change, and the line names the file and the expression. A `const PERCH: i32` takes no `2.5`, and
**Keep** writes no text. The same goes for a position that a rule has moved
since, and for a thing that a rule made from a number it was handed. Closing the game with changes that you
neither undid nor kept lists them in the terminal, so you can still write them down.

## Draw over the game

In a 3D game, **Settings** begins with what can be drawn over its picture:

- **Minds** shows where its [walkers](minds.md) can go, the way each one means to take, what each one sees and the places
  they remember. The view of that name draws the same while it is open, and says it in words.
- **Joints and wheels** shows what holds what, how near it is to breaking, what presses what and how each wheel of a
  [car](cars.md) grips. [The joints chapter](joints.md#see-what-holds-what) says what each mark means.

A box is there only if a rule of the game has something for it to show. It changes the picture in the game's own window
and never the world, so it is in no recording. It goes when you clear the box or the game ends.
