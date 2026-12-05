# Split-screen plan

Every package depends on SHOWCASE WP8 and the forest delivery in SHOWCASE WP17. The game is developed separately against the public SDK.

## Open for the user

- Assumption: the engine fixture uses 100 m/s cruise and 200 m/s boost at 60 ticks/s. The game sets its speeds in its own design.
- Assumption: on a shared output, the screen selected as listener supplies the shown volume and pitch for every entity sound.

## WP1 Two cameras show independent views of the same world in one frame

## WP2 Two Xbox controllers steer separate local players

## WP3 Two players hear continuous engines and distinct impacts through one output

## WP4 An outside SDK client drives two guided movers through a streamed 3D scene

## WP5 Boost and impact effects stay within the camera that requested them

## WP6 Two Xbox players run the full-screen SDK fixture at display refresh
