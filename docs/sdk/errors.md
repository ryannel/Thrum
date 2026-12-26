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

Look any code up from the tool: `thrum docs T0201` prints its meaning and remedy.

`thrum check --message-format json` prints one JSON document. When the rules are
refused, `findings` has a row for each fault, with a `code`, a `message`, a
`suggestion` when there is one, and a `span` naming the file and line. When a
file under `assets/` is refused, the document has its `file`, `line`, `column`
and `suggested_fix` instead. When the check passes, `notes` lists what the game
describes and [nothing in it reads](rules.md#see-what-nothing-reads). [Every refusal](#when-the-tool-refuses-a-command)
has the same first fields.

## When a rule fails, hangs or crashes

A failure in your own code names the rule or the frame function, its tick, your file and line, and the
entity in hand. The terminal, an agent, the tools page, a test and a playtest all say it in the same words
([an example](rules.md#when-a-rule-fails)). `error.code()` is `T0307` for a panic, and the refusal's own
code otherwise.

What happens next depends on what runs the game:

| | A panic or a refusal | A rule that never comes back | A stack that is full |
|---|---|---|---|
| `thrum run` and `thrum mcp` on the Mac | The game waits at the tick before. | Every caller hears which rule after a second. After ten, the program ends and another goes on at the tick before, where it waits. A save does that at once. | The program ends, and another goes on at the last tick and waits. |
| The same in Chrome | The page waits at the tick before. | Every caller hears it after a second. After five, the rule is stopped, and the page waits. | The page waits at the tick before. |
| A test | `step` returns the error. | The test's program names the rule after a second and a half, and ends after a minute. | The program ends, and its last line names the rule. |
| `thrum playtest` | That play broke, and the report says how. | The play is stopped after `--stuck-after`. | That play broke. |

Saving a correction takes a waiting game on from its tick, with the world as it was. In a game that already
runs, a tick that made the world, or the first two after it, may take a minute before it counts as one that
hangs.

`game()` itself can fail and hang as a rule does, and is named in the same way. `thrum check` and every start
run it and the first tick once by themselves. A check whose rule takes ten seconds ends there and says which
one. An agent is answered after a second and a half, because it hears nothing before that. If the rule only
has much to do, asking again without a change gives it 20 seconds.

A program that keeps ending by itself is started again four times within a minute, and then the session
ends and says so. A save, or a tick that somebody asked for, begins that count anew.

In Chrome a loop is noticed by its rounds, which `thrum` counts in your game's own code. One that never
ends inside the engine or another package is not, and the page then hangs as a page does.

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
command that built the game. One of them is worth knowing: `conflicting
implementations of trait PartialEq` means that a Thrum derive brings the trait
already. `Component`, `Resource`, `Event`, `Scene`, `Phase`, `Command`, `Save`
and `Data` each bring `Clone`, `PartialEq` and `Debug`, and `Component` brings
`Copy` too.

## Codes

### Describing the game: T01 and T02

| Code | Meaning | Remedy |
|---|---|---|
| T0101 | A component, resource, event or setting holds a type the world cannot carry, such as `f32` or a union. | Use a fixed-width integer, `Num` or a type that derives `Data` ([numbers](numbers.md)). |
| T0102 | A rule or a frame function takes something that is not a parameter of it, or `Params` is derived on the wrong shape. The message names the parameter. | Take `Ui` and other screen parameters in a `scene.each_frame` function. Give a `Params` struct one lifetime, and every borrow in it that lifetime ([rules](rules.md#bundle-parameters-a-rule-needs)). |
| T0103 | The first scene has no default value. | Derive `Default` on it, or register a scene that has one first. |
| T0110 | A prefab spawn lacks components the prefab requires. | Supply them with `Prefab::with` or `.with` before spawning ([prefabs](prefabs.md)). |
| T0200 | The tick rate is zero or too high. | Use a positive rate of at most a billion ticks a second. |
| T0201 | A rule or a frame function reads a resource the world does not have. | Register it with `Game::resource` or `scene.resource` ([rules](rules.md)). |
| T0202 | A rule takes the same component twice and one access writes. | Drop the duplicate access. |
| T0203 | Two parameters of one rule reach the same data and one writes. | Drop one, or use one parameter for both. |
| T0204 | A closure takes `Random`. | Write a named function: only a named function has a portable identity. |
| T0205 | `scene.phases(..)` is called twice. | Declare the starting phase once ([rules](rules.md)). |
| T0206 | Two functions taking `Random` share a name. | Rename one of them. |
| T0207 | A rule, deal or control is registered as a closure or function pointer. | Write a named function in the rules module and register it by name. |
| T0208 | A registered function is defined outside the rules module. | Move it into `src/rules.rs` ([rules](rules.md)). |
| T0209 | A recording is asked of a game with no checkable rules module. | Add `.add(rules_module!(crate::rules))` and run `thrum check`. |
| T0210 | A prefab in a `prefabs!` block is declared wrongly. | Correct the declaration the message names. |
| T0211 | Two prefabs share a name, or a program runs rules that no passing check covers. | Give each prefab a unique name, or run `thrum check` and start the game again. |
| T0212 | A prefab's base or child refers back to itself. | Remove the cycle. |
| T0213 | A prefab default holds a non-finite number. | Use finite values. |
| T0214 | A scene's camera says `.inside_level()` and the scene has no level. | Give the scene a level with `scene.tiles(..)`, or name the rectangle with `.inside(rect)`. |
| T0215 | The game has a scene with a `Camera2d` and a scene with a `Camera3d`, a sky or ground. | Give every scene that shows a world the same kind of camera, with `scene.camera`. A menu with only an interface needs none ([3D scenes](scenes3d.md)). |
| T0216 | A code change turned the running game from 2D to 3D, or back. | Stop the game and start it again. |
| T0217 | `Game::max_entities` and the scenes' `level_shapes` ask for more models than this device can hold at once. | Lower the one that is large. A browser holds fewer than a Mac ([3D scenes](scenes3d.md)). |
| T0218 | A frame function takes a screen value that nothing in the game shows or hears: `Screen<Acoustics>` in a scene that does not say its acoustics, `Screen<Lens>` in one with no lens, or the camera or sky of the other kind of scene. | Add what the message names, such as `scene.acoustics(Acoustics::open())` ([sound](sound.md)) or `scene.lens(Lens::clean())` ([feel](feel.md#look-through-a-lens)), or take the value of this kind of scene. |
| T0219 | A rule, a frame function or a move names a phase that its scene never declares, or the scene names a phase and no first one. | Name the first phase with `scene.phases(..)`, and declare a phase with fields with `scene.phase(..)` ([rules](rules.md#split-a-scene-into-phases)). |
| T0220 | A phase says `.then(..)` or `.then_run(..)` and never how long it lasts. | Say its length first, with `.lasts(seconds(3))`, or leave the phase from a rule with `go_to`. |
| T0221 | A game says something that its scenes never use: a background, 2D light, sprite shader or `Draw2d` in a 3D game, a `Look`, `Draw3d` or `Shown<Model>` in a 2D one, a camera's `.first_look(..)` with no `.look(..)`, or physics settings that no step, rule or frame function reads. | Use what the message names for this kind of scene ([3D scenes](scenes3d.md)), or add the step ([bodies](bodies.md)). |
| T0222 | A camera follows my character, or a control line steers one, and the scene gives no player a character. | Add `scene.players().spawn(..)` ([input](input.md)), or hand an entity over from a rule with `PlayersMut`. |
| T0223 | The game seats people at one machine in a way its scenes don't bear out: more than four or none, with no scene that says what a player is, or a scene that shares its picture while the game seats one. | Correct the number in `LocalPlayers::up_to(..)`, add `scene.players()`, or add `.local_players(..)` to the game ([play together](together.md)). |
| T0224 | A game with `.halves_of_the_keyboard()` has an action that somebody at one half can't do: it has no key there, or it is a look. The message names the action and the half. | Bind a key in each half, or leave the halves out ([two on one keyboard](together.md#two-on-one-keyboard)). |
| T0230 | A rule reads an action map that does not derive `Actions`. | Derive `Actions` for shared input. Read a `LocalActions` map only in a frame function ([input](input.md)). |
| T0231 | An action map field has no input source or the map is not a plain struct, or a command is larger than the command size limit. | Add `#[bind(..)]` or `#[sent]` to each named field, or send less in one command ([input](input.md)). |
| T0232 | A rule writes a component only the SDK may write, such as `Player`. | Store the player's identity in a component of the game's own. |
| T0233 | The action maps need more input than one input frame holds. | Use fewer or smaller actions. |
| T0234 | A control function's character lacks a component it reads. | Spawn or possess a character that has it ([multiplayer](multiplayer.md)). |
| T0235 | A parameter that needs a player's character is on an ordinary rule. | Use it on a `scene.players()` control or spawn line. |
| T0236 | Two parameters reach the same character component and one writes. | Drop one access. |
| T0237 | A query reaches its own character's component and one access writes. | Change the query or the character parameter. |
| T0238 | A scene registers two `players().spawn(..)` lines. | Keep one character spawn line. |
| T0239 | Two control lines can run in the same phase, or `during` or `unpredicted` stands before the control line it is for. | Make one function of them, or move one to `scene.rules` and read its `Inputs` there ([input](input.md)). Control lines for different phases take `during`, after `control`. |
| T0240 | A spawn function or condition takes a parameter that writes. | Only read the world there, and move the write to an ordinary rule. |
| T0242 | An `Aim` field has a wrong `#[aim(..)]` range or a source that cannot turn it, or `#[aim]` is on another kind of field. | Write `#[aim(pitch = -80.0..=80.0)]` on an `Aim` bound to `Mouse::look()`, `Touch::look()` or a stick ([input](input.md#look-up-down-and-around)). |
| T0243 | Two looks in one action map turn with the same device, and one is an `Aim`. | Keep one look on each device, or move one to a map with its own context. |
| T0244 | A `#[bind(..)]` names an input source that doesn't exist, or one that fills another kind of action, such as `Keys::WASD` on a `Button`. | Use the name the error suggests, or one from [the table](input.md) that fills the field's type. |
| T0250 | A scene's rules name `physics::step` or `physics3d::step` twice. | Name the step once ([bodies](bodies.md)). |
| T0251 | A body cannot be made: it has no collider, its collider has an offset, its polygon has more than eight points or is not convex, or a polygon has no body. In 3D: its collider has no parts, more than eight or one without a size, or its `Transform3d` has a scale of 0. In both: its density or mass is not above zero. | Correct the prefab or the spawn the message names ([bodies](bodies.md)). |
| T0252 | The step cannot move a body: it is outside the world, or its place, velocity or a push on it is not a finite number, or a rule set its scale to 0. The message names the entity. Or the scene's gravity is not a finite number, or its report threshold is below zero. Or, in 3D, a joint has no body to hold, holds a body to itself, or has an axis, a stop, a length or a strength that cannot be. Or a car has no dynamic body, or a setting that cannot be. | Correct what the message names: the rule that moved the body last, the scene's physics, [the joint](joints.md#see-what-holds-what) or [the car](cars.md#when-it-does-not-drive-well). Despawn what falls out of the level ([bodies](bodies.md#when-a-step-is-refused)). |

### While rules run: T03 and T04

| Code | Meaning | Remedy |
|---|---|---|
| T0301 | An entity has one of the SDK's own components that nothing in the game uses, or a prefab or a `game.run` names one that the game does not know. | Add what the message names: the camera that shows it, or the step that moves it. For a component of your own, read it in a rule or a frame function. |
| T0302 | A spawn would exceed the world's entity capacity. | Raise `Game::max_entities` or despawn first. |
| T0303 | Two queries of one rule reach the same component and one writes. | Make the queries match disjoint entities. |
| T0304 | `Single` matched no entity or several. | Make exactly one match, or use `Query`. |
| T0305 | The first scene, or a requested scene, was never registered. | Add it with `Game::scene`. |
| T0307 | A rule or a frame function panicked, or ended the program. | Correct the line that the message names. The tick is refused and the world kept. |
| T0308 | A world value holds a non-finite `Num`. | Supply a finite value. |
| T0309 | A part was asked of an entity whose prefab has no such part. | Declare it with `PrefabDef::part` ([prefabs](prefabs.md)). |
| T0310 | Collision geometry is invalid. | Use finite positions and sizes that are not negative ([2D](levels.md), [3D](levels3d.md)). |
| T0311 | Attaching while keeping the world pose would need an extreme parent scale. | Keep parent scales between 1/10,000 and 10,000. |
| T0312 | Attaching while keeping the world pose cannot keep it exactly enough, or a code change was sent to a game in a match. | Attach without keeping the world pose, or change the parent. For a match, leave it or start the host and players again. |
| T0313 | An attachment, or a question for a place in the world, names an entity that is gone. | Use a live entity, or ask `alive` first. |
| T0314 | A save slot holds something this game can't read, so play goes on without it. | Find the old contents under the name the message gives ([saves](saves.md#a-slot-the-game-cant-read)). |
| T0315 | The player's kept settings or controls can't be read, so the game uses its defaults. | Correct the kept file the message names, or leave it. |
| T0316 | Settings or controls can't be written, or the browser keeps nothing for the page. | Free some disk space, or allow the page to store data. |
| T0317 | A level shows more tiles than the scene can draw. | Show fewer tiles at once or raise `Game::max_entities`. |
| T0318 | A rule, a frame function or `game()` does not come back. | Find the loop in it whose end never comes, and [save the correction](#when-a-rule-fails-hangs-or-crashes). |
| T0401 | A rule returned `Error::invalid` for one of its values, or a recording is played in a world that begins otherwise than the recorded one did. | Correct the value the message names. For a recording, bring back the level file, the models and the settings that it was made with, or record it again. |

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
| T0609 | A level's collision shapes are invalid. | Use finite shapes with a size, inside the level. |
| T0610 | A rule reads `Placed` but is not a glyph spawn. | Register it as a tile set spawn. |
| T0611 | A sheet, sound, music file, soil or map under `assets/` says something it cannot mean, at the line it names. | Correct the value it names ([sprites](sprites.md), [sound](sound.md)), or do what it says of the picture ([soils](worlds.md)). |
| T0612 | `src/art.rs` is older than the assets. | Run `thrum check --cook`, or give an agent's `check` tool `cook`. Neither opens a window. |
| T0613 | The game has no cooked assets yet. | Run `thrum check --cook`, which opens no window, or `thrum run`. |
| T0614 | A sprite or model names an asset the cooked store lacks, or a model plays a clip of another. | Add the art under `assets/` and run the game, or play a clip from the model's own module ([sprites](sprites.md), [models](models.md)). |
| T0615 | Music layers in the code and the cooked store differ. | Cook and rebuild together with `thrum run` ([sound](sound.md)). |
| T0616 | A sheet or music file names an image or recording that is not beside it. | Use the nearest name it offers, or add the file. |
| T0617 | The scene's shader is missing from the cooked assets, or fails its check. | Restore the `.wgsl` file or change the scene's shader ([effects](effects.md)). |
| T0618 | The game's sprite sheets need more than a scene's seven sheet slots. | Give sheets of the same kind one `unit` so they pack into one slot ([sprites](sprites.md)). |
| T0619 | A model under `assets/` cannot be read, or two files share one name. | Do what the message says: most often, export it again as a `.glb` with triangles, PNG or JPEG images and no mesh compression, or rename one ([models](models.md)). |
| T0620 | A lake has no hollow to fill, would run over, or lies on another lake. | Use the highest `.height` the message gives, or dig a hollow with `.dug(radius, depth)`, deeper than 0.3 m ([lakes](outdoors.md#pour-a-lake)). |
| T0621 | A river is less than four terrain cells wide, falls more than 1 m in 8, must cut more than 6 m into a hill, or goes on past other water that it meets. | The message names the place. Move that point, widen the river, use smaller cells or pour a second river from there ([rivers](outdoors.md#run-a-river)). |
| T0622 | A level has water or plants and no `Terrain` for them, a rule loads the level after it poured or planted, water lies on a terrain of over 1,024 cells a side or on flat ground across it, or a planting has more than 20,000 plants. | Do what the message says: `scene.ground(Terrain::flat(128).on(GROUND))` is a terrain, the load comes first, and for too many plants it gives the least `.apart` that fits ([a wood](worlds.md#plant-a-wood)). |
| T0623 | A 3D scene has weather, water or plants, and the program compiles the engine's own crate without the part that draws them. | Depend on the one crate `thrum`, which has every part ([the manifest](manifest.md)), or turn on the `outdoors` feature of `thrum-engine`. |
| T0624 | An entity has a `Figure` and a model that cannot walk. The model stands still. | Give it a rigged glTF with legs, a clip named `Idle` and one named `Walk` or `Run` ([figures](figures.md)). |
| T0625 | A `.figure.ron` says something that cannot be followed: a field it does not have, a clip that no file has, a file of motion for another skeleton, or the model's own file as one of motion. | Correct the line it names. `thrum figure` lists the clips, and [borrowed motion](figures.md#borrow-motion-from-another-file) needs the same bones in the same pose. |
| T0626 | A `Figure` is told to play, hold or stand by something of another model, a `Socket` or a `Ragdoll` is of another model than the figure it is on, or a `Ragdoll` has no `Figure` beside it. The figure does without. | Use the constants in its own model's module of `src/art.rs` ([people who act](acting.md)). |
| T0627 | A scene has a `Walker3d` or a `Senses3d` and its rules do not name the walkers' step. | Add `walkers3d::step` after the rules that give orders ([characters with a mind](minds.md)). |
| T0628 | A `Walker3d` has no upright capsule to say how big it is, or a body that only forces move, or it or a `Senses3d` names more than four layers. | Give it `Collider3d::capsule(radius, height).standing()`, and a body that is `Body3d::kinematic()` or none. |
| T0629 | A scene has a fifth sort of walker. | Give walkers one of four sizes and sets of layers. Sizes within a tenth of each other are one, and a size asked of `Walkable3d` counts too. |
| T0630 | An order to `walk_round` names a mark that the level does not have. | Set it with `level.set_mark` in an `on_enter` rule, once for each place, or spell it as it is there ([characters with a mind](minds.md)). |
| T0631 | A `Terrain::shaped` has a size it cannot have. | Make it the size the message names, or change the size of its cells ([worlds](worlds.md)). |
| T0632 | The height function of a `Terrain` gave two heights at one point. | Use its arguments and constants alone: no counter, clock or other value that changes ([worlds](worlds.md)). |
| T0633 | A scene has a `Door3d` and its rules do not name the doors' step. | Add `doors3d::step` after the rules that open doors and before `walkers3d::step` ([a door](doors.md)). |
| T0634 | A `Door3d` has no collider, which says how large the leaf is. | Give it a box as large as its model: `Collider3d::cuboid(0.9, 2.1, 0.05).standing()`. |
| T0636 | A scene's level file is not in `src/art.world`, or an object in it cannot be spawned: it names a prefab there is none of, or has a property that the component cannot take or the prefab has no component for, or its prefab has a `Body3d` and neither has a shape. Or a solid object reaches further than 32,768 m from the origin. | The message names the object as Blender does. Correct the object or its custom property and export again, or change what the scene says of it ([level files](levelfiles.md#people-and-chests)). |

### Matches: T08

| Code | Meaning | Remedy |
|---|---|---|
| T0801 | The match is full. | Join another match or wait for a seat ([multiplayer](multiplayer.md)). |
| T0802 | The match runs another build of the rules. | Join with the same build as the host. |
| T0803 | The match speaks another protocol. | Update the tool and SDK together. |
| T0804 | The match service refused a request; the lobby shows its line. | Press the lobby's button to ask again ([invites](invites.md)). |
| T0805 | The match has ended. | Host a new match, or join another. |

### Traces: T09

| Code | Meaning | Remedy |
|---|---|---|
| T0901 | The traced tick is outside the recording, or `--tick` is missing or no tick. | Choose a committed tick ([why](why.md)). |
| T0902 | The recording belongs to other rules, or a trace named neither a recording nor `--live`. | Trace with the matching build and one source. |
| T0903 | A trace argument is malformed. | Correct the argument the message names. |
| T0904 | A recording's last tick was cut off, so it plays up to the one before. | Nothing: every whole tick is kept ([saves](saves.md)). |
| T0905 | A recording's file can't take another tick, so it ends there and play goes on. | Free some disk space and record again. |

## When the tool refuses a command

A refusal prints `thrum: ` and the reason, such as
`thrum: unexpected argument --planted`, to standard error. `thrum help` lists
every command, and `thrum check --help` or `thrum help check` describes one with
its flags.

Every command that finishes also takes `--message-format json`: `new`, `check`,
`shot`, `export`, `trace`, `takes`, `tools`, `docs`, `describe`, `help` and
`inspect`. It then prints one JSON document to standard output. When the command
is refused, whatever the reason, that document has `success` of false, `error`
with the reason and `error_code`. The tools of `thrum mcp` refuse in
[the same shape](agent.md#when-a-call-is-refused).

| Exit code | Meaning |
|---|---|
| 0 | The command did what it was asked. |
| 1 | The game, one of its files or its build was refused. |
| 2 | The command line was not understood, so nothing ran. |
| 3 | This folder holds no game that this tool can use, or no game is running here. |
| 4 | A program, SDK target or device that the command needs is not installed. |

A code says the same thing from every command, and settles the exit code. The one
exception is `trace`, which exits 2 with a T09 code when its own command line
cannot be asked of any recording.

An `error_code` is a T code from this chapter, a compiler or lint code such as
`E0425`, or one of the tool's own:

| Code | Meaning |
|---|---|
| `refused` | The message says what was refused. It fits no other code. |
| `invalid-command` | The command line names an unknown command, flag or value. |
| `invalid-arguments` | An MCP tool's arguments do not fit its schema. `field` names the argument. |
| `unknown-tool` | There is no MCP tool by that name. `nearest` lists the closest. |
| `invalid-request` | The game could not read a dev link request. |
| `unknown-request` | The tools server passes on no request by that name. |
| `unknown-name` | `docs`, `describe` or `catalog` has nothing by that name, or the model plays no such clip. `nearest` lists the closest, and `left_out` the clips that the file has and Thrum does not play. |
| `no-game` | This folder holds no Thrum game, or its SDK does not match this tool. |
| `no-running-game` | No game is running here. Start one with `thrum run` or the `start` tool. |
| `already-running` | Stop the current game before starting another. |
| `not-in-a-scene` | An engine scene has no entities, rules, players or past, so it cannot answer this. The message says what to use. |
| `not-attached` | The game has not connected to its tools server, or has too many requests waiting. |
| `no-answer` | The game did not answer in time, exited or closed its link. |
| `missing-tool` | Install the program, target or device that the message names. |
| `second-browser-binding` | A crate of the game brings its own copy of what ties a page to the browser. The message names it. |
| `reload-unavailable` | Only a solo game that this server started can reload. |
| `reload-refused` | The saved edit was refused, and the game keeps what it had. |
| `experiment-refused` | The experiment stopped, and the game went back to where it began. |
| `rewind-failed` | The game could not return to the marked tick. Check `status` before continuing. |
| `changed-since` | Somebody changed, undid or kept that value since you listed it. List the changes again. |
| `keep-again` | Writing the value would change more than it, or the source was edited meanwhile. The message says which. Keep it again to mean it. |
| `cannot-keep` | No one number of the source gives that value. The message names the line that does, to edit yourself. |
| `no-subscription` | No subscription of yours has that ID. |
| `watch-unavailable` | The watcher's receipt expired, or this game has no watcher. |
| `unsupported-format` | The cooker does not read that kind of file, or a pose was asked of one that is no model. The reply lists the kinds that fit. |
| `missing-inputs` | The file names others that are not there. `missing_inputs` lists them. |
| `invalid-source` | The file is damaged or incomplete. `reason` says how. |
| `io-error` | A file could not be read or written. |
| `tool-fault` | An MCP tool failed on a fault in thrum itself. The session and its game go on. |
| `internal-error` | The tool could not write its own reply. |

`thrum check` refuses a game that names another revision of Thrum than the tool's own, and prints how to
install the tool that fits ([manifest](manifest.md)).

[Back to the contents](README.md)
