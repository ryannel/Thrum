# When something goes wrong

A refusal from the SDK reads `CODE: what: why. What to do.`, as in
`T0201: Score: this world does not provide the resource. Register the value
with Game::resource or scene.resource.` The last sentence is the remedy, and it
is usually all you need. This chapter says what each code means and where to
read more. In Rust the refusal is a `thrum::Error`: `Error::Refused` carries a
`Diagnostic`, and `error.code()` returns the code.

```rust
use thrum::prelude::*;

fn report(result: thrum::Result) {
    if let Err(error) = result {
        eprintln!("{} {error}", error.code());
    }
}
```

`thrum check --message-format json` prints the same refusals as JSON, one
object per finding, with a `code`, a source `file`, `line` and `column`, and a
`suggested_fix` when there is one.

## When `thrum check` refuses the rules

The rules module must give the same answer on every machine of a match, so
`thrum check` compiles it with the portable rules profile and refuses what could
differ between machines. Each finding names the line and a remedy.

| The finding names | Do this instead |
|---|---|
| `f32`, `f64` or float arithmetic | Use `Num` and `Vec2` ([numbers](numbers.md)). |
| `HashMap`, `HashSet`, `BinaryHeap`, `RandomState` | Use `BTreeMap`, `BTreeSet` or a sorted list; use `Random` for chance. |
| `Instant`, `SystemTime` | Use the tick: `Tick`, `Timer` and `Cooldown`. |
| atomics, locks, `thread_local`, `static mut` | Keep changing state in components or resources. |
| `unsafe` | Use safe Rust and pass state into the rule. |
| other outside reads, such as files | Read outside the rule and pass the data in as content or a resource. |
| a `#[cfg]` or `#[allow]` on a rule | Use the same rule source on every target. |

A Rust compile error in the game is printed as rustc prints it, under the
command that built the game.

## Codes

### Describing the game: T01 and T02

| Code | Meaning | Remedy |
|---|---|---|
| T0101 | A component, resource, event or setting holds a type the world cannot carry, such as `f32` or a union. | Use a fixed-width integer, `Num` or a type that derives `Data` ([numbers](numbers.md)). |
| T0102 | A rule takes something that is not a rule parameter, or `Params` is derived on the wrong shape. | Take `Ui` and other screen parameters in a `scene.each_frame` function. Give a `Params` struct one lifetime. |
| T0103 | The first scene has no default value. | Derive `Default` on it, or register a scene that has one first. |
| T0110 | A prefab spawn lacks components the prefab requires. | Supply them with `Prefab::with` or `.with` before spawning ([prefabs](prefabs.md)). |
| T0200 | The tick rate is zero or too high. | Use a positive rate of at most a billion ticks a second. |
| T0201 | A rule reads a resource the world does not have. | Register it with `Game::resource` or `scene.resource` ([rules](rules.md)). |
| T0202 | A rule takes the same component twice and one access writes. | Drop the duplicate access. |
| T0203 | Two parameters of one rule reach the same data and one writes. | Drop one, or use one parameter for both. |
| T0204 | A closure takes `Random`. | Write a named function: only a named function has a portable identity. |
| T0205 | `scene.phases(..)` is called twice. | Declare the starting phase once ([rules](rules.md)). |
| T0206 | Two functions taking `Random` share a name. | Rename one of them. |
| T0207 | A rule, deal or control is registered as a closure or function pointer. | Write a named function in the rules module and register it by name. |
| T0208 | A registered function is defined outside the rules module. | Move it into `src/rules.rs` ([rules](rules.md)). |
| T0209 | A recording is asked of a game with no checkable rules module. | Add `.add(rules_module!(crate::rules))` and run `thrum check`. |
| T0210 | A prefab in a `prefabs!` block is declared wrongly. | Correct the declaration the message names. |
| T0211 | Two prefabs share a name. | Give each prefab a unique name. |
| T0212 | A prefab's base or child refers back to itself. | Remove the cycle. |
| T0213 | A prefab default holds a non-finite number. | Use finite values. |
| T0214 | A scene's camera says `.inside_level()` and the scene has no level. | Give the scene a level with `scene.tiles(..)`, or name the rectangle with `.inside(rect)`. |
| T0230 | A rule reads an action map that does not derive `Actions`. | Derive `Actions` for shared input. Read a `LocalActions` map only in a frame function ([input](input.md)). |
| T0231 | An action map field has no input source or the map is not a plain struct, or a command is larger than the command size limit. | Add `#[bind(..)]` or `#[sent]` to each named field, or send less in one command ([input](input.md)). |
| T0232 | A rule writes a component only the SDK may write, such as `Player`. | Store the player's identity in a component of the game's own. |
| T0233 | The action maps need more input than one input frame holds. | Use fewer or smaller actions. |
| T0234 | A control function's character lacks a component it reads. | Spawn or possess a character that has it ([multiplayer](multiplayer.md)). |
| T0235 | A parameter that needs a player's character is on an ordinary rule. | Use it on a `scene.players()` control or spawn line. |
| T0236 | Two parameters reach the same character component and one writes. | Drop one access. |
| T0237 | A query reaches its own character's component and one access writes. | Change the query or the character parameter. |
| T0238 | A scene registers two `players().spawn(..)` lines. | Keep one character spawn line. |
| T0239 | Two control lines can run in the same phase. | Give each phase one control line. |
| T0240 | A spawn function or condition takes a parameter that writes. | Only read the world there, and move the write to an ordinary rule. |
| T0241 | A control function reads something a match cannot predict, its character's `Body2d` among them. | Add `.unpredicted()` to the control line, or move the read into a rule ([bodies](bodies.md)). |
| T0242 | An `Aim` field has a wrong `#[aim(..)]` range or a source that cannot turn it, or `#[aim]` is on another kind of field. | Write `#[aim(pitch = -80.0..=80.0)]` on an `Aim` bound to `Mouse::look()`, `Touch::look()` or a stick ([input](input.md#look-up-down-and-around)). |
| T0243 | Two looks in one action map turn with the same device, and one is an `Aim`. | Keep one look on each device, or move one to a map with its own context. |
| T0250 | A scene's rules name `physics::step` twice. | Name the step once ([bodies](bodies.md)). |
| T0251 | A body cannot be made: it has no collider, its collider has an offset, its polygon has more than eight points or is not convex, or a polygon has no body. | Correct the prefab or the spawn the message names ([bodies](bodies.md)). |

### While rules run: T03 and T04

| Code | Meaning | Remedy |
|---|---|---|
| T0301 | A rule uses a component the game never registered. | Name it in a rule signature or register it with `Game::component`. |
| T0302 | A spawn would exceed the world's entity capacity. | Raise `Game::max_entities` or despawn first. |
| T0303 | Two queries of one rule reach the same component and one writes. | Make the queries match disjoint entities. |
| T0304 | `Single` matched no entity or several. | Make exactly one match, or use `Query`. |
| T0305 | The first scene, or a requested scene, was never registered. | Add it with `Game::scene`. |
| T0307 | A rule panicked. | Fix the rule; the tick is refused and the world kept. |
| T0308 | A world value holds a non-finite `Num`. | Supply a finite value. |
| T0309 | A part was asked of an entity whose prefab has no such part. | Declare it with `PrefabDef::part` ([prefabs](prefabs.md)). |
| T0310 | Collision geometry is invalid. | Use finite positions and sizes that are not negative ([levels](levels.md)). |
| T0311 | Attaching while keeping the world pose would need an extreme parent scale. | Keep parent scales between 1/10,000 and 10,000. |
| T0312 | Attaching while keeping the world pose cannot keep it exactly enough. | Attach without keeping the world pose, or change the parent. |
| T0313 | An attachment names a despawned entity. | Use a live entity. |
| T0401 | A rule returned `Error::invalid` for one of its values. | Correct the value the message names. |

### In a test: T05

| Code | Meaning | Remedy |
|---|---|---|
| T0501 | `step_until` reached its time limit with the condition still false. | Check the condition or allow more time ([testing](testing.md)). |
| T0502 | A test read a component of an entity that is gone or lacks it. | Read a live entity that has it. |
| T0503 | A test read a phase that is not running. | Enter a scene with that phase. |
| T0505 | A test rewound outside the history it keeps. | Rewind within the current run. |
| T0506 | A player joined a full game. | Wait for a seat to become free. |
| T0507 | A test drove a player with no spawned character. | Use a current player with a character. |

### Content and assets: T06

| Code | Meaning | Remedy |
|---|---|---|
| T0600 | A content folder cannot be read. | Keep content under `assets/content` ([rules](rules.md)). |
| T0601 | A content record has an invalid field. | Correct the field the message names. |
| T0602 | A test asked for a content record nobody declared. | Use a declared ID or add the record to the test's content. |
| T0603 | A content name in a record is malformed. | Correct the name. |
| T0604 | A tile map uses a glyph its tile set does not declare. | Declare the glyph ([levels](levels.md)). |
| T0605 | A content record fails its validator. | Correct the record to meet it. |
| T0606 | A tile map has no identity in the game's content. | Keep the map in a content record. |
| T0607 | A level has used all its piece slots. | Remove a piece or raise the scene's limit. |
| T0608 | A level mark that must appear once appears more or less often. | Place exactly one. |
| T0609 | A level's collision shapes are invalid. | Use finite shapes inside the level. |
| T0610 | A rule reads `Placed` but is not a glyph spawn. | Register it as a tile set spawn. |
| T0612 | `src/art.rs` is older than the assets. | Run `thrum run`, or `thrum shot frame.png` with no window, to cook them again; `thrum check` only checks them. |
| T0613 | The game has no cooked assets yet. | Run `thrum run`, or `thrum shot frame.png` with no window, to cook them. |
| T0614 | A sprite names an asset the cooked store lacks. | Add the art under `assets/` and run the game ([sprites](sprites.md)). |
| T0615 | Music layers in the code and the cooked store differ. | Cook and rebuild together with `thrum run` ([sound](sound.md)). |
| T0617 | The scene's shader is missing from the cooked assets, or fails its check. | Restore the `.wgsl` file or change the scene's shader ([effects](effects.md)). |
| T0618 | The game's sprite sheets need more than a scene's seven sheet slots. | Give sheets of the same kind one `unit` so they pack into one slot ([sprites](sprites.md)). |

### Matches: T08

| Code | Meaning | Remedy |
|---|---|---|
| T0801 | The match is full. | Join another match or wait for a seat ([multiplayer](multiplayer.md)). |
| T0802 | The match runs another build of the rules. | Join with the same build as the host. |
| T0803 | The match speaks another protocol. | Update the tool and SDK together. |
| T0804 | The match service refused a request; the lobby shows its line. | Press the lobby's button to ask again ([invites](invites.md)). |

### Traces: T09

| Code | Meaning | Remedy |
|---|---|---|
| T0901 | The traced tick is outside the recording, or `--tick` is missing. | Choose a committed tick ([agent](agent.md)). |
| T0902 | The recording belongs to other rules, or a trace named neither a recording nor `--live`. | Trace with the matching build and one source. |
| T0903 | A trace argument is malformed. | Correct the argument the message names. |

## When the tool refuses a command

A command line the tool cannot read prints `thrum: ` and the reason, such as
`thrum: unexpected argument --planted`. `thrum help` lists every command and
flag. `thrum docs <chapter>` refuses an unknown chapter with the list of
chapters. Export refuses a game whose manifest turns on the SDK's `dev`
feature ([ship](ship.md)), and `thrum check` refuses `pinned-metal` without its
patches ([manifest](manifest.md)).

[Back to the contents](README.md)
