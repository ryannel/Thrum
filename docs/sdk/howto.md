# How do I

Short answers by task. Each names what to use and the chapter that teaches it.

## Start and run

| I want to | Do this | Chapter |
|---|---|---|
| Read this book offline for my SDK version | `thrum docs`, `thrum docs rules --full`, `thrum docs --full` | [Install Thrum](install.md) |
| Look up a type, an error code or a command | `thrum docs Query`, `thrum docs T0305`, `thrum docs trace` | [Install Thrum](install.md) |
| Find where the book explains something | `thrum docs --search save slots` | [Install Thrum](install.md) |
| See whether Thrum can do something at all | `thrum describe capabilities` | [Look into a running game with an agent](agent.md) |
| Read a command's flags, or its result in a script | `thrum check --help`, `thrum check --message-format json` | [When something goes wrong](errors.md) |
| Start a game | `thrum new arena --template 2d`, then `thrum check` and `thrum run` | [Make a game from a template](new.md) |
| Start from a platformer, a crowd or a match | `--template platformer`, `--template top-down` or `--template multiplayer` | [Make a game from a template](new.md) |
| Start a 3D game | `--template 3d`, seen from behind, or `--template first-person` | [Make a game from a template](new.md) |
| Choose which parts of the SDK a build carries | The SDK's Cargo features: `play`, `ui`, `sound`, `multiplayer` | [Pin the SDK in your game](manifest.md) |
| Run in Chrome or on the iPhone simulator | `thrum run --web` or `thrum run --ios` | [Run on the Mac, in Chrome and on the simulator](run.md) |
| Run without a window and still see pictures | `thrum run --offscreen`, or `thrum shot target/shot.png` for one picture | [Run on the Mac, in Chrome and on the simulator](run.md) |
| Check the game without opening a window | `thrum check`, then `cargo test` | [Write your first rule](rules.md), [Test a game with no window](testing.md) |

## Make the game

| I want to | Do this | Chapter |
|---|---|---|
| Draw a sprite | Put a sheet under `assets/`, run the game to cook it, spawn a `Sprite` | [Add your first sprite](sprites.md) |
| Change the world every tick | Write a rule in `src/rules.rs` and add it to the scene | [Write your first rule](rules.md) |
| Keep game-wide state | A `Resource`, read with `Res` and changed with `ResMut` | [Write your first rule](rules.md) |
| Run rules only in one part of a round | Declare phases with the `Phase` derive | [Write your first rule](rules.md) |
| Roll dice the same way on every machine | Take `Random` in a named rule | [Write your first rule](rules.md) |
| Read keys, the mouse, a pad or touch | An action map with `#[derive(Actions)]` and `#[bind(..)]` | [Read the player's controls](input.md) |
| Let the player remap a key | `Bindings` | [Read the player's controls](input.md) |
| Send a choice from a menu to the rules | `#[derive(Command)]`, `Outbox` on the screen and `Commands` in a rule | [Read the player's controls](input.md) |
| Make many things of one kind | A `Prefab`, spawned with `Spawn` | [Make things from prefabs](prefabs.md) |
| Attach a thing to another | `Attach` and `Detach`; read the hierarchy with `Family` | [Make things from prefabs](prefabs.md) |
| Build a level from a text map | A `Tilemap` in a content record | [Levels and character moves in 2D](levels.md) |
| Move a character without passing through walls | `Move2d` and its `Moved2d` result | [Levels and character moves in 2D](levels.md) |
| Make a small whole 3D game | A level, a walk, a camera, a Sun and a test | [Put a 3D game together](first3d.md) |
| Draw ground, walls and steps that are solid too | `LevelMut3d::add` with a `Model` | [Levels and character moves in 3D](levels3d.md) |
| Make hills with grass, rock and snow | `Terrain::shaped` and `Soil` in `scene.ground` | [Hills with soils](worlds.md) |
| Know what a foot or a wheel stands on | `level.soil_at(point)` | [Hills with soils](worlds.md) |
| Walk the way the player looks | `Aim::walk` with the stick | [Make a 3D scene](scenes3d.md) |
| Walk, jump and climb stairs in 3D | `Move3d` and its `Moved3d` result | [Levels and character moves in 3D](levels3d.md) |
| Find what is near a point or hit by a shot | `Near`, `Found` and `Swept` | [Levels and character moves in 2D](levels.md) |
| Use numbers that agree on every machine | `Num`, `Vec2` and `Angle` | [Numbers, time and space](numbers.md) |
| Wait a number of seconds in a rule | `Timer`, `Cooldown` and `Seconds` | [Numbers, time and space](numbers.md) |

## Show and hear

| I want to | Do this | Chapter |
|---|---|---|
| Show health or a score | A frame function with `Ui` | [Show a game's interface](interface.md) |
| Pause with a menu | A local action and a modal | [Show a game's interface](interface.md) |
| Offer the player a choice of cards | An offer | [Show a game's interface](interface.md) |
| Show a burst or a flash where something happened | `Draw2d` and `EffectAsset` | [Add effects](effects.md) |
| Put lamps in a 3D scene | `Light3d` on an entity, and `Shown<Light3d>` for a flicker | [Light a 3D scene](light3d.md) |
| Set the time of day or the haze in 3D | `scene.sky` with `Sky::dusk()`, `Sky::night()` or `.haze(0.4)` | [Light a 3D scene](light3d.md) |
| Kick the camera for a shot or a landing in 3D | `camera.kick(Kick::up(1.5))` on `Screen<Camera3d>` | [Make a 3D game feel good](feel.md) |
| Show a gun or a torch in first person | `Shown<Model>` and `hold_at` | [Make a 3D game feel good](feel.md) |
| Move a number of the screen smoothly | A `Spring` in a `Screen` value | [Make a 3D game feel good](feel.md) |
| Turn part of a 3D game's look off or up | `Game::look` with a `Look` | [Light a 3D scene](light3d.md) |
| Play a sound when something happens | `PlaySound` from a frame function | [Give a game sound](sound.md) |
| Make the music follow play | Music layers | [Give a game sound](sound.md) |

## Keep, test and inspect

| I want to | Do this | Chapter |
|---|---|---|
| Save progress | `#[derive(Save)]` and a `Slot` | [Save progress and replays](saves.md) |
| Record a run and play it back | `thrum run --record run.thrum-rec`, then `thrum run --replay run.thrum-rec` | [Save progress and replays](saves.md) |
| Step a game in a test and press its keys | `game().test()`, `TestGame` and `TestPlayer` | [Test a game with no window](testing.md) |
| Find out whether a setting makes the game easier, or how often a play breaks | `.playtest(..)`, `Playtest` and `thrum playtest` | [Play it a thousand times](testing.md#play-it-a-thousand-times) |
| Change a value while the game runs | `thrum tools` | [Tune a running game](tools.md) |
| Let an agent see and drive the game | `thrum mcp` | [Look into a running game with an agent](agent.md) |
| Find the names a running game uses | `catalog` in `thrum mcp` | [Look into a running game with an agent](agent.md) |
| Find out why a rule did nothing | `thrum trace --live --tick 42`, and read what its queries matched | [Look into a running game with an agent](agent.md) |
| Find out why a key press did nothing | `thrum trace --live --tick 42 --input key:Space` | [Look into a running game with an agent](agent.md) |

## Play together and ship

| I want to | Do this | Chapter |
|---|---|---|
| Let several players play one match | `Multiplayer::players(1..=4)` on the game | [Play the same game alone or together](multiplayer.md) |
| Host a match on my Mac | `thrum run --host`, then join with `thrum run --join <ticket>` | [Play the same game alone or together](multiplayer.md) |
| Invite a friend with a code | A match service and its invite codes | [Invite friends to a match](invites.md) |
| Run a match host with no window | `thrum serve --port 47000` | [Ship a game and host its matches](ship.md) |
| Make an app or a web folder | `thrum export --mac`, `thrum export --web` or `thrum export --ios` | [Ship a game and host its matches](ship.md) |
| Understand a refusal | Find its code | [When something goes wrong](errors.md) |

[When something goes wrong](errors.md)
