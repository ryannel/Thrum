# thrum-cli

The `thrum` command, for making games with the Thrum engine.

```sh
cargo install thrum-cli
thrum new starboard
cd starboard && thrum run
```

It fetches the engine version that a game names, already compiled, and starts that version's own tool. So one
installed command serves games on different versions. `thrum help` lists what the tool can do, and `thrum docs` is
the book.
