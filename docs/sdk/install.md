# Install Thrum

Install Rust with [rustup](https://rustup.rs). For a release available in your
registry, install the same version your game uses.

```sh
cargo install thrum-cli --version 0.1.0
```

The registry release has not been published yet. To use the checkout workflow,
choose a full commit ID from the Thrum repository in place of `REVISION`. If you
already have a Git-based game, use the revision in its manifest.

```sh
cargo install --locked --git https://github.com/ryannel/Thrum.git --rev REVISION thrum-cli
thrum --version
```

Cargo installs the command as `thrum`. Its version display identifies the engine
revision the tool is built for. No Python or engine checkout is needed.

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
