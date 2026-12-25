# Pin the SDK in your game

One line in `Cargo.toml` names the engine. Every new game has it:

```toml
[dependencies]
thrum = { git = "https://github.com/ryannel/Thrum.git", rev = "REVISION" }
```

That is all a game says about Thrum. There are no features to choose: sound,
matches, the interface and 3D are always there, and a release build leaves out
most of what the game does not use. Commit the game's `Cargo.lock`. It holds this one
crate and the ones you add, and none of the crates the engine uses itself.

To move to another version, change the revision and install the
[tool](install.md) of that revision. The tool refuses a game that names another
one, and prints the command that installs the right tool.

## The engine is compiled once

The first game you build on a Mac compiles the engine, which takes a few minutes.
`thrum` shows how far it is. A plain `cargo build` says only `Compiling thrum`
meanwhile. Every other game on this Mac that names the same revision uses that
engine and compiles only its own code. While you make a game the engine is
optimised and your code is not, so a build is quick and the game still runs well.

The engine is compiled again for Chrome, for the iPhone, for a release build and
for a game that [ends on a panic](#end-on-a-panic), each the first time you ask for
it, and when Rust itself changes.

It all lives in `~/.thrum`, or in the folder that `THRUM_HOME` names. You can
delete it when nothing is building. Thrum itself removes engines that no game has
used for two weeks, and says so. When the disk has less than 20 GiB free, those that
no game has used for a day go too, the oldest first. If you use a compiler cache such as `sccache`, through `RUSTC_WRAPPER` or
Cargo's configuration, the engine is compiled through it as well.

## Use Cargo as you always do

`cargo test`, `cargo clippy` and `cargo build` work in the game's folder and use
the same compiled engine. Only `cargo doc` needs telling where it is: put the two
`-L` options that `cargo build -v` shows for your game into `RUSTDOCFLAGS`.

Add any crate you like. If it needs something the engine also uses, your game gets
its own copy, and nothing in the engine is compiled again. The two copies never
meet, because Thrum's functions take only Thrum's types and Rust's own. So a
logger your game installs hears your own crates and not the engine. This prints
what the engine logs:

```sh
thrum run --log warn
thrum run --log wgpu=info,error
```

Name a level, or a part of the engine and its level: `error`, `warn`, `info`,
`debug` or `trace`.

There is one exception. A page has room for one copy of `wasm-bindgen`, which ties
a program to its browser, and the engine brings it. `thrum run --web` refuses a
game with a crate that brings another, such as `js-sys`, and names that crate.

## Your editor knows the engine

Open the game's folder in an editor with [rust-analyzer](https://rust-analyzer.github.io),
or the workspace's if your game has several crates. It completes, explains and
opens Thrum's items as it does those of any crate, and shows the compiler's
findings at each save, in a crate of yours that does not use Thrum too. A button
beside a test runs it.

rust-analyzer reads the engine from `rust-project.json`, which `thrum` writes in
that folder. Every `thrum check` and `thrum run`, and every save in the
editor, keeps the file right, also after `cargo add`. A game you have just cloned
has none: run `thrum get` there once. The file names folders on your Mac, so keep
it out of Git. A new game's `.gitignore` lists it.

A game made before this needs two things: `/rust-project.json` in its
`.gitignore`, and `"rust-src"` among the `components` of its
`rust-toolchain.toml`, which gives the editor the source of Rust's own library.

## End on a panic

A game can end on a panic instead of unwinding:

```toml
[profile.release]
panic = "abort"
```

`cargo build --release` and an export then use an engine compiled to match, which
takes a few minutes the first time. `thrum run`, `check` and `playtest`
always unwind, so that they can say why a game stopped.

Cargo does not pass this setting on, so Thrum reads it in the game's `Cargo.toml`,
in Cargo's configuration files and in `CARGO_PROFILE_RELEASE_PANIC`. A build that
sets it anywhere else stops and says what to write.

Cargo's tests unwind whatever a profile says. With the setting under
`[profile.dev]`, Thrum compiles both engines and `cargo test` works as usual. For
`cargo test --release` in a game with the setting above, tell Cargo to unwind:

```sh
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --release
```

## Try a change to the engine

Point the game at a checkout of the engine's repository:

```toml
[dependencies]
thrum = { path = "../thrum/crates/sdk" }
```

An edit there shows in the next build of every game that names it, by `thrum` or
by Cargo. Use the tool of the same checkout, which `cargo install --locked --path
../thrum/tools/thrum-cli` installs. The games it makes name the checkout by
themselves.

[Add your first sprite](sprites.md)
