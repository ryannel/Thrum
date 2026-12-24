# Make a game with Thrum

You need Rust and the Thrum tool. You do not need a checkout of the engine.
Read the chapters in order the first time; each one ends where the next begins.
The installed tool prints this book as it stood when the tool was built:
`thrum docs` lists the chapters, `thrum docs <name>` answers about a chapter, an
SDK item, an error code or a command, and `thrum docs --full` prints every
chapter with the SDK reference.

1. [Install Thrum](install.md): Install the `thrum` command with Cargo and read this book from it.
2. [Make a game from a template](new.md): Make a game folder from one of six templates and learn its layout.
3. [Pin the SDK in your game](manifest.md): The one line that names the engine, where the compiled engine is kept, and how a game uses Cargo, other crates and a changed engine.
4. [Add your first sprite](sprites.md): Cook a sprite sheet and draw sprites in a scene.
5. [Write your first rule](rules.md): Components, resources, scenes, phases and the rules that change the world each tick.
6. [Read the player's controls](input.md): Actions bound to keys, the pointer, game pads and touch, and how rules read them.
7. [Make things from prefabs](prefabs.md): Prefabs, variants, families of parts, spawning, attaching and despawning.
8. [Levels and character moves in 2D](levels.md): Tile levels, colliders and moving characters through a level.
9. [Rigid bodies](bodies.md): Bodies that fall, collide, rest and push, the step among a scene's rules, and contacts.
10. [Make a 3D scene](scenes3d.md): Shapes, materials, cameras and the Sun's light in a 3D game.
11. [Show models from files](models.md): glTF models with their materials and clips, by checked names.
12. [Levels and character moves in 3D](levels3d.md): Solid ground, terrain, colliders and characters that walk, climb and jump.
13. [Make a person walk](figures.md): A model with legs that walks, runs, turns and stops as a rule moves it.
14. [Give somebody a cloak](cloth.md): A mesh named Cloak that swings, hangs and stays outside the body.
15. [Put a 3D game together](first3d.md): A small whole 3D game: a level, a walk, a camera, light and a test.
16. [Doors, chains and cranes](joints.md): Hinges, slides, balls, welds and tethers between 3D bodies, and when they break.
17. [Characters who find their own way](minds.md): People who go where a rule sends them, round walls and one another, by the hundred.
18. [Run on the Mac, in Chrome and on the simulator](run.md): Run a game, pick a scene, record a run and replay it.
19. [Test a game with no window](testing.md): Step a game in a Cargo test, press its controls and read its world, and play it over a thousand seeds to compare two settings.
20. [Show a game's interface](interface.md): A status display, a pause menu, a choice of cards, and title and result pages.
21. [Add effects](effects.md): Bursts, screen effects and shaders that show what happened.
22. [Light a scene at night](lights.md): A dark scene, lamps a rule lights, a light the player carries, flickers, flashes and glows.
23. [Light a 3D scene](light3d.md): The sky, how a picture is exposed, lamps, and the parts of a 3D game's look.
24. [Set the weather outdoors](outdoors.md): Clouds, wind and storms that rules set, ask about and turn over a time.
25. [Make a 3D game feel good](feel.md): Kicks of the camera, a recoil, and things the player holds in first person.
26. [Save progress and replays](saves.md): Save slots, what a save keeps, player progress and recordings.
27. [Tune a running game](tools.md): The tools page: settings, timings and finding a wrong value.
28. [Look into a running game with an agent](agent.md): `thrum mcp`: start, step, read, edit, experiment and trace a running game.
29. [Play the same game alone or together](multiplayer.md): Make a game multiplayer: seats, players, a lobby and the portable rules.
30. [Invite friends to a match](invites.md): A match service, invite codes and links, and what the lobby says when it refuses.
31. [Give a game sound](sound.md): Sounds, music that follows play, volume and hearing sound in a test.
32. [Ship a game and host its matches](ship.md): Export for the Mac, the web and the iPhone, and host matches for players.
33. [Numbers, time and space](numbers.md): The portable numbers rules use, vectors, angles, time and spatial queries.
34. [How do I](howto.md): Short answers by task, each pointing at the chapter that teaches it.
35. [When something goes wrong](errors.md): What each refusal and error code means and what to do.
