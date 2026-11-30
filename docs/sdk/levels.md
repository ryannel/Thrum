# Levels and character moves in 2D

Skylark is a windowless platformer that uses the same SDK as an application.
Its [rules](../../examples/skylark/src/rules.rs) read a [RON level](../../examples/skylark/assets/content/levels/rooftops.ron)
through a typed `Id<LevelDef>`. Run its rules with:

```sh
cargo nextest run --locked --offline -p skylark --no-default-features --test it
```

Put each record in `assets/content/<folder>/<id>.ron` at the game's working directory.
Register the type and folder with `Game::content::<T>("folder")`, and use `ids!` for IDs named in Rust.
A validator can take other `Content<U>` tables. It runs at startup after the SDK has loaded the tables
and checked record references. `TestSetup::with_content` goes through the same checks.

Write a `Mark`, `Layer` or `Part` as a quoted name in RON, such as `"start"`. The name matches the
same value declared in Rust. Write `Text<N>` as a quoted string. It keeps up to `N` bytes on a
UTF-8 character boundary, as `Text::from` does.
Write a `TickNumber` as a nonnegative whole tick count, such as `120`. A `Rot3` uses the angle
syntax `Degrees(90)` or `Turns(0.25)` for a rotation about the Y axis.
Write a `PhaseClock` as `(elapsed: 2.5, remaining: Some(4.25))` with durations in seconds.
Use `None` for a clock with no scheduled end. Write an idle `Timer` as `Idle` and a ready
`Cooldown` as `Ready`.

A scene's `Tileset` gives each glyph its meaning. Use `LevelMut2d::load` in an enter function and
`add_tiles` to place another map at an offset. Columns and rows in `Placed::cell` start at the upper
left. World-space positions are measured from the lower left. Glyph spawn functions run in row order
and may read `Placed` and other read-only parameters. In a checked game, define them in the declared
rules module. When a spawn function takes a borrowed rule parameter, an owned result can be written
`-> impl Spawn + use<>` in Rust 2024.

Use the character's own `Collider2d` with `Level2d::move_shape` for fixed collision or
`Space2d::move_shape` for fixed collision and entities together. Select the layers and exclude the
mover if its own layer is searched. Call `at.follow(&moved)` to apply the move and
`moved.slide(velocity)` to remove the blocked component of velocity. The next rule can sweep the
actual motion, including its timed slide and any rest at the end. Use `at.teleport(point)` to start a
new path from the destination.

`add_rect` and `add_segment` give a `LevelPiece`. For maps, use `add_tiles(...).piece()` or
`add_tiles(...).drawn_with(sheet)` when overriding the drawing sheet. A rule can hold the piece in a
resource and remove it later. The level recipe is part of rewindable world state.

## When something goes wrong

| Code | Example | Fix |
| --- | --- | --- |
| `T0208` | A named glyph spawn is outside the declared rules module. | Move its definition into that module. |
| `T0600` | A content folder is missing or two files have the same record name. | Correct the path or rename the duplicate record. |
| `T0601` | A numeric field has text in RON or is declared as `f32` in Rust. | Use a RON decimal and a `Num` field. |
| `T0602` | An ID says `"fondry"` but the file is `foundry.ron`. | Use the existing name or provide the missing file. |
| `T0603` | A content field names a prefab that has no matching declaration. | Use an existing prefab with the field's required input type. |
| `T0604` | A map uses `?` and its tileset has no meaning for it. | Declare the glyph or change the map. |
| `T0605` | The game validator expects one start but finds two. | Correct the record so the validator accepts it. |
| `T0606` | A rule tries to load a map made inline. | Put the map in a registered content record or test fixture. |
| `T0607` | A rule adds a piece after all level slots are used. | Remove a piece or increase `scene.level_shapes`. |
| `T0608` | `level.mark(START)` finds zero or two starts. | Add exactly one start or use `level.marks` for repeated marks. |
| `T0609` | A rectangle has reversed bounds. | Supply valid geometry in the 2D query domain. |
| `T0610` | An ordinary rule takes `Placed`. | Take `Placed` in the function registered by `Tileset::spawns`. |
