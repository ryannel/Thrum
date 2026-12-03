# 2. Make a game from a template

Start in a directory where you keep your projects. The tool writes a new
directory. It refuses to overwrite an existing one.

```sh
thrum new starboard --template 2d
```

The `2d` template is a ship you can steer. The `platformer` template has two
levels, jumping, and checkpoints. Enter the new project directory. Game
description and scene setup are in `src/lib.rs`, the rules are in `src/rules.rs`,
and `assets/` holds the editable art and content. The tests in `tests/` use the
same game without opening a window.

[Pin the SDK in your game](manifest.md)

Use `thrum new crowd --template top-down` to start with a hero, a crowd and a status display.
See [Show a game's interface](interface.md) to add a menu or an upgrade choice.
