# Make a game with Thrum

You need Rust and the Thrum tool. You do not need a checkout of the engine.
Read the chapters in order the first time; each one ends where the next begins.
The installed tool prints this book as it stood when the tool was built:
`thrum docs` lists the chapters, `thrum docs <name>` answers about a chapter, an
SDK item, a template, an error code or a command, and `thrum docs --full` prints every
chapter with the SDK reference.

- [Install Thrum](install.md): Install the `thrum` command with Cargo and read this book from it.
- [Make a game from a template](new.md): Make a game folder in 2D or 3D from one of eight templates and learn its layout.
- [Pin the SDK in your game](manifest.md): The one line that names the engine, where the compiled engine is kept, and how a game uses Cargo, an editor, other crates and a changed engine.
- [Add your first sprite](sprites.md): Cook a sprite sheet and draw sprites in a scene.
- [Write your first rule](rules.md): Components, resources, scenes, phases and the rules that change the world each tick.
- [Read the player's controls](input.md): Actions bound to keys, the pointer, game pads and touch, and how rules read them.
- [Make things from prefabs](prefabs.md): Prefabs, variants, families of parts, spawning, attaching and despawning.
- [Levels and character moves in 2D](levels.md): Tile levels, colliders and moving characters through a level.
- [Rigid bodies](bodies.md): Bodies that fall, collide, rest and push, the step among a scene's rules, and contacts.
- [Make a 3D scene](scenes3d.md): Shapes, materials, cameras and the Sun's light in a 3D game.
- [Make things without an artist](shapes.md): Cups, lanterns, pipes, rags and arches in a line each, and walls of brick, paper, tiles or boards in a word.
- [Show models from files](models.md): glTF models with their materials and clips, by checked names.
- [Look at a model before a game has it](view.md): `thrum view`: one file in pictures and words, with what is wrong with it, or in a window that follows its saves.
- [Get art and sound](art.md): Where models, textures, people, motion, fonts and sound are to be had for nothing, and how to make your own.
- [Levels and character moves in 3D](levels3d.md): Solid ground, terrain, colliders and characters that walk, climb and jump.
- [Make a level in Blender](levelfiles.md): One glTF file brings the houses, streets, lamps, cameras and the places where people stand, and a save of it shows in the running game.
- [Hills with soils](worlds.md): Ground shaped by a function or a painted map, with grass, rock, mud and snow where you say.
- [Make a person walk](figures.md): A model with legs that walks, runs, turns and stops as a rule moves it.
- [Have people wave, carry, aim and fall](acting.md): Clips over the walk, stances, things in a hand, looks, blows, falls and steps that are heard.
- [Give somebody a cloak](cloth.md): A mesh named Cloak that swings, hangs and stays outside the body.
- [Put a 3D game together](first3d.md): A small whole 3D game: a level, a walk, a camera, light and a test.
- [Doors, chains and cranes](joints.md): Hinges, slides, balls, welds and tethers between 3D bodies, and when they break.
- [Drive a car](cars.md): Four wheels under a body, a road to drive them on, a camera that chases them and a test that drives.
- [Characters with a mind of their own](minds.md): People who go where a rule sends them, round walls and one another, by the hundred, and guards who look, listen and remember.
- [A door](doors.md): Doors that swing, slide or lift, which walkers and players open and which hide and muffle.
- [Run on the Mac, in Chrome and on the simulator](run.md): Run a game, pick a scene, record a run and replay it.
- [Test a game with no window](testing.md): Step a game in a Cargo test, press its controls and read its world, and play it over a thousand seeds to compare two settings.
- [Show a game's interface](interface.md): Status, pictures, a hotbar, names over heads, a map in the corner, movement and the look of it all.
- [Make menus and pages](menus.md): The options menu, an inventory, a shop that scrolls, a name to write, a choice of cards, and title and result pages.
- [Add effects](effects.md): Bursts, screen effects and shaders that show what happened.
- [Light a 2D scene at night](lights.md): A dark 2D scene, lamps a rule lights, a light the player carries, flickers, flashes and glows.
- [Light a 3D scene](light3d.md): The sky by day and at night, how a picture is exposed, lamps, and the parts of a 3D game's look.
- [Weather, lakes and rivers](outdoors.md): Clouds, wind and storms that rules set, and water to wade into and drift on.
- [Make a 3D game feel good](feel.md): Camera kicks, recoil, a hit stop, a lens, things held in first person, smoke, flashes, tracers and bullet holes.
- [Save progress and replays](saves.md): Save slots, what a save keeps, player progress and recordings.
- [Tune a running game](tools.md): The tools page: settings, timings and finding a wrong value.
- [Look into a running game with an agent](agent.md): `thrum mcp`: start, step, play, read and change a running game.
- [Compare two versions of a game](compare.md): What a save changed, the same turn again, turns kept as motion, and two versions side by side.
- [Find out why it did that](why.md): Trace a tick through the controls, the rules and the screen, and read what a frame or a pixel is made of.
- [Play the same game alone or together](multiplayer.md): Make a game multiplayer: seats, players, a lobby and the portable rules.
- [Play together at one screen](together.md): Several people at one Mac or page: who holds which pad, the picture they share and a lobby of your own.
- [Invite friends to a match](invites.md): A match service, invite codes and links, and what the lobby says when it refuses.
- [Give a game sound](sound.md): Sounds, echoes, music that follows play, stand-ins for recordings, and hearing what a player hears.
- [Ship a game and host its matches](ship.md): Export for the Mac, the web and the iPhone, and host matches for players.
- [Numbers, time and space](numbers.md): The portable numbers rules use, vectors, angles, time and spatial queries.
- [How do I](howto.md): Short answers by task, each pointing at the chapter that teaches it.
- [What is not built](not-built.md): What Thrum lacks, under the names other engines have for it, and what there is instead.
- [When something goes wrong](errors.md): What each refusal and error code means and what to do.
