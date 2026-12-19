# Install Thrum

Install stable Rust with Cargo and Clippy. For a release available in your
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
thrum docs --full
```

`thrum docs` prints the contents in the llms.txt form: a summary, then one line
for each chapter. `thrum docs <chapter>` prints one chapter by its file name
without `.md`, and refuses a name it does not know with the list of chapters.
`thrum docs --full` prints every chapter in order and then the reference: each
public item of the SDK with its signature, documentation and example. An agent
can read the contents first and fetch only the chapters a task needs.

`thrum help`, or `thrum --help`, prints every command and its flags.

[Make a game from a template](new.md)
