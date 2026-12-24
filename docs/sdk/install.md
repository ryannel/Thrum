# Install Thrum

You need a Mac with Apple silicon, Xcode's command line tools
(`xcode-select --install`), and [rustup](https://rustup.rs). You do not need a
copy of the engine. A new game names the Rust it was tested with, and rustup
fetches that.

Thrum has no release in a registry yet, so you install the tool from its
repository. Choose a full commit ID in place of `REVISION`. If you already have a
game, use the revision its `Cargo.toml` names.

```sh
cargo install --locked --git https://github.com/ryannel/Thrum.git --rev REVISION thrum-cli
thrum --version
```

Cargo installs the command as `thrum`. Its version display identifies the engine
revision the tool is built for. The first game you build compiles the engine,
which takes a few minutes. Every game after it uses
[that same engine](manifest.md#the-engine-is-compiled-once).

## Read this book from the tool

The tool carries this book as it stood at the revision it was built from, so
what you read matches the SDK your game pins. It needs no network.

```sh
thrum docs
thrum docs rules
thrum docs Query
thrum docs T0305
thrum docs --search save slots
thrum docs --full
```

`thrum docs` prints the contents in the llms.txt form: a summary, then one line
for each chapter. `thrum docs <name>` prints a short answer about a chapter, an
item of the SDK, an error code, a command or a tool. A long chapter answers with
its opening and the names of its sections: `thrum docs rules#draw-random-numbers`
prints one, and `thrum docs rules --full` the whole chapter. A name it does not
know is refused with the nearest ones, and `--search` ranks everything the book
names against a few words. `thrum docs --full` prints every chapter in order and then the reference: each
public item of the SDK with its signature, documentation and example. An agent
can read the contents first and fetch only the chapters a task needs.

`thrum help`, or `thrum --help`, prints every command, and `thrum check --help`
describes one with its flags. `thrum describe` lists what this Thrum offers:
its capabilities and whether a game can use each, and every command, tool,
error code and setting.

[Make a game from a template](new.md)
