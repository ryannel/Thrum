# The engine, ready to use

Part 1 is the book page as it will read when this is built. It replaces parts of `docs/sdk/install.md` and
`docs/sdk/manifest.md`, which already hold what is true today. Part 2 is for the builder. The names, the licence and the
home are [settled](#what-the-owner-decided). Nothing leaves this Mac before the owner gives the word for it.

**Slices 1 to 4 are built.** A game names one crate, the engine is compiled once for every game on the Mac, and an editor
knows it. A release can be made on this Mac and installed from an empty account, and then the engine arrives compiled
([how to try it](../../../CONTRIBUTING.md#a-release-on-this-mac)). Slices 5 to 7 are not begun: versions side by side,
the parts for Chrome and the iPhone, and the command that makes a release to send out.

# Part 1. Install Thrum

You need a Mac with Apple silicon, Xcode's command line tools (`xcode-select --install`) and Rust from
[rustup](https://rustup.rs). You do not need a copy of the engine.

```sh
cargo install thrum-cli
thrum new starboard
cd starboard && thrum run
```

The first line takes seconds. The second makes a game, downloads the engine already compiled, compiles the game and
draws its first picture to `starboard/target/first.png`. No part of the engine is compiled on your Mac. The download is
about 175 MB, and 100 MB more if you do not have Rust 1.100.0, the one this engine was compiled with. The engine for
release builds, 195 MB, follows while you play. The next game takes seconds and needs no network.

## One line names the engine

```toml
[dependencies]
thrum-engine = "=0.2.0"
```

Your code calls it `thrum`, as in `use thrum::prelude::*`.

To move to another version, change the number and run any `thrum` command. The tool fetches that version if need be, and
says what changed. To go back, change the number back. Two games can use two versions on one Mac: `thrum` starts the
tool of the version its game names, so the commands, the book in `thrum docs` and the engine always agree.

| Between | You can count on |
|---|---|
| `0.2.0` and `0.2.1` | Your code compiles, your saves load and your cooked art is still good |
| `0.2` and `0.3` | The changelog names what changed, what to write instead, and any save that no longer loads |
| Any two versions | Recordings and online matches need the same version on every side |

## Use Cargo and your editor as you always do

In a game you have just cloned, run `thrum get` first. `rust-toolchain.toml` in the game names the Rust that your engine
version needs. `thrum` keeps it right when you change the version, and a new Rust release changes nothing for a game you
have.

rust-analyzer completes, explains and opens Thrum's source as it does for any crate. `thrum` writes a
`rust-project.json`, which rust-analyzer finds by itself, and every save keeps it right.

## Chrome and the iPhone

`thrum run --web` and `thrum run --ios` fetch what they need the first time, about 80 and 180 MB. What an export needs
follows behind: 150 and 490 MB in all. To have it before you travel, run `thrum get web ios`.

## Without a network

Everything you have used once works offline, new games too. `thrum get` lists the versions you have, their sizes and
what is missing. A version takes 1.7 GB on the disk, and `thrum get --remove 0.2.0` deletes one. They live in
`~/.thrum`, or in the folder `THRUM_HOME` names.

## On a build machine

On a Mac with Rust and nothing else, the commands and the downloads are the same:

```yaml
- run: cargo install thrum-cli
- run: thrum check && cargo test
- run: thrum export --web
```

Keep `~/.thrum` and `~/.cargo/registry` between runs, by the hash of `Cargo.lock`, and the downloads happen once.
Nothing arrives compiled for Linux yet. With `THRUM_BUILD=source` set, the first two lines work there and compile the
tool and the engine, once for each version if you keep those folders. Do the rest on a Mac.

## Another compiler

The compiled engine fits one compiler exactly, and unwinds on a panic. With another compiler, or `panic = "abort"`,
Cargo stops and says so. Put `THRUM_BUILD=source` in front of the same command once, as in
`THRUM_BUILD=source cargo build`. This compiles the engine from the source that came with the crate. It takes a few
minutes, during which Cargo says only `Compiling thrum`, and downloads the 22 MB of other people's crates that the
engine uses. `thrum get source` fetches those ahead of time. Your game changes in nothing, and from then on every game
finds that engine by itself.

The source is in `~/.thrum/0.2.0/source`, to read as well.

## When it refuses

| It says | Do this |
|---|---|
| `the download is not what 0.2.0 was released with` | Run it again. If it repeats, something on the way changes files |
| `0.2.0 needs Rust 1.100.0 and there is no rustup` | Install rustup, or use `THRUM_BUILD=source` with your own Rust |
| `the engine for 0.2.0 is not here` | Run `thrum get` |
| `no compiled engine for this Rust 1.99.1` | Use `thrum`, which brings the right Rust, or `THRUM_BUILD=source` once |

*Changes to other pages.* `new.md`: `thrum new` ends with a picture. `ship.md`: each export holds `licences.txt`,
which has to go with the game. `manifest.md`: the paragraph about `wasm-bindgen` goes.

# Part 2. Build notes

## The idea

**The engine is delivered the way Rust delivers its own standard library:** compiled, for one compiler, with its own
private copies of what it uses, and with its source beside it. The game's Cargo sees one small package:
`pub use thrum_engine::*`, and a build script that tells the compiler where the engine's compiled crates are. This is
stable Cargo and rustc, and Cargo hands those folders on to the game's own compile, tests and link.

[`crates/sdk/build.rs`](../../../crates/sdk/build.rs) is that script, and [`engine.rs`](../../../crates/sdk/engine.rs)
beside it finds or compiles a set. Of a release it looks among those compiled here (`~/.thrum/0.2.0/built`), then among
those that arrived (`~/.thrum/0.2.0/parts`). Finding none, it stops and says what to run, or compiles the source when
`THRUM_BUILD=source` asks for that. [`release.rs`](../../../crates/sdk/release.rs) says what a computer has of a version.

**The tool answers Cargo in the script's place.** It holds the same `engine.rs` and finds the set before it runs Cargo.
The crate has `links = "thrum"`, so `--config target.<triple>.thrum.rustc-link-search=[...]` stands for the
script's output, and Cargo then neither compiles nor runs the script. On a Mac that is one program fewer for macOS to
scan in every new game. A plain `cargo build` runs the script and gets the same folders.

## What the probes showed

On this Mac, on the night of 23 December 2026. First the engine at commit `121507770`, compiled in the checkout and used
with `HOME` and `CARGO_HOME` empty, from a loopback registry and download folder:

| Claim | Result |
|---|---|
| Parts from one folder serve another account's game | Yes: two crates compiled, 6 to 14 s, load 27 to 61 |
| `cargo install`, then the first picture | 1.1 s, then 40 s at a load of 53, 28 s at 25, 138 s at 29 to 38 |
| A second new game; the version line forward and back | 7 to 9 s, load 44 to 57; back with the server stopped |
| Homebrew's Rust 1.99.1 | Compiles the engine once, 6 minutes at a load of 34 to 99, then 6.5 s a game |

The right Rust was there each time, and the launcher did not check the rules. The pictures compared were the same byte
for byte. **The slow runs waited for macOS**, which scans each program and library when it is first loaded, one at a
time: 0.16 s each with nothing waiting, far longer while other builds queue theirs. The engine brings 15 macro
libraries, so 2.4 s at best, and 41 s once here. A scan is for one file for good: a rename and a hard link keep it, and a
copy is scanned again. So these libraries are a download of their own that comes first, the tool loads each once into
itself while the rest and a missing Rust are on their way, and then they are linked into the set.

Then a small engine of the same shape, to find what breaks. Each of these did, and each cure was run:

- **A game with the engine's exact `serde`** fails: `colliding StableCrateId values`. So the engine is compiled with a
  salt. Given in `RUSTFLAGS` it cures the Mac and neither Chrome nor the iPhone, because Cargo keeps those flags from
  macro libraries once it has a `--target`. [A wrapper](#3-compiled-sets-and-what-fits-what) reaches them all.
- **With sccache on, a changed set in the same folder** fails with `E0460`, since sccache does not look into `-L`
  folders. `cfg(thrum_set)` tells it.
- **The engine only in `front`** fails with `E0463`: to the game it is an indirect dependency. It goes in `deps` too.
- **`lto = true`** fails with `failed to get bitcode from object file`. So release sets carry bitcode.
- **`panic = "abort"` in the game's profile** fails with twelve lines like `the crate dispatch2 requires panic strategy
  unwind`. Cargo tells a build script `CARGO_CFG_PANIC=unwind` all the same, since that is only what the compiler does by
  itself. [The script reads the profile](#3-compiled-sets-and-what-fits-what) instead.
- **Guessing where Cargo puts its libraries.** Cargo 1.100 makes no `deps` folder, and names the engine's own `.rlib`
  without the hash its `.rmeta` has. Read both from `--message-format=json`, and give both the name with the hash.

Then slices 1 and 2 on the whole engine, on 24 December at loads of 25 to 82, each build with sccache off and again with
it on:

- **From another account, by a Git revision,** a game with `serde` and its derive at the engine's version, `glam`,
  `rand`, `ring`, `image` and `wgpu` ran on the Mac in a development, a release and an `lto` build. It compiled for the
  iPhone and its simulator, and without wgpu for Chrome. A second game then compiled no engine in any of the six sets.
- **A set takes 2 to 6 minutes.** An edit in the engine's own crate then shows in a game after 8 to 10 s, one in
  `thrum-core` after 11 to 14 s, and either in the next game after 1 s.
- **A tick** in a game being made takes 23 µs in the top-down template, where it took 87, 42 in the platformer (145),
  49 in the 3D one (219) and 116 in the multiplayer one (230).
- **What got dearer.** The compile of a saved rule runs 5.6 billion instructions in the top-down template, where it ran
  4.8, and the check of the rules beside it takes about 0.14 s, where it took 0.06. The two run side by side, so the
  save still shows in 0.45 s. A playtest runs 12% more instructions in the platformer and 14% more in the 3D template
  than with the engine at level 2, which trials had before. For the next change here, count instructions with
  `/usr/bin/time -l`: a busy Mac changes the seconds and not the count.

Then slices 3 and 4, on the evening of 24 December, with [the two scripts](../../../CONTRIBUTING.md#a-release-on-this-mac):

| From an empty account | Result |
|---|---|
| The first picture, with the right Rust there | 17, 19 and 25 s after the last byte, loads 39, 45 and 50 to 62 |
| The first picture, with only Rust 1.99.1 | 26, 38, 43 and 63 s after the last byte, loads 43 to 61 |
| `thrum check`, `cargo test`, `cargo build --release` after it | 1.3 s, 5.9 s and 4.3 s, load 39 |
| A second game, in 3D, without a network | 25 s, load 39 |
| Another Rust compiles the source, asked by `THRUM_BUILD=source` | 4 min 49 s, load 36 to 48; the next commands find it |
| A damaged download, a stopped one, a killed command, a full disk | Nothing half installed, and one line says why |
| rust-analyzer in all seven templates | No mistake in any, in 4 to 11 s at a load of 40, 8 to 23 s at 60 |
| A saved rule in `thrum run`, and `thrum export --mac` | Reloads from memory; 11 s, load 70 |
| `Sprite` in an editor; a mistake that is saved | Explained, and opened in `~/.thrum`; shown after 0.8 to 1.2 s |
| `cargo add` of `serde` and `rand` | Known 23 and 45 s after the next save, with their macros, loads 40 and 55 |

`rust-analyzer scip`, which was to show the explanation, writes none for crates outside the game. So the script asks as an
editor does, over the language server protocol.

**The goal was 30 seconds on a quiet Mac,** which this one was not. With the right Rust the picture beat it each time, and
with only another one time in four. In the slowest of those the scans of the 15 macro libraries took 37 s of the 63,
because other builds had their programs in the same queue, and 3 s where they had not. Installing Rust takes 8 to 18 s, and
the scan of its compiler 4 to 5 more. The check of the new game's rules takes another 8 to 11 s. To leave that out was
tried, and the engine refuses to start a program whose rules were not checked. A release that checks its templates could
bring their digests.

## Decisions

### 1. Two small crates in a registry, and a folder of downloads

`thrum-engine` is what a game names, and its library is `thrum`: the re-export, the build script, `release.txt` and the
engine's source. `thrum-cli` is
what `cargo install` builds in a second. It fetches the version a game names and starts its tool.

- **Not 25 crates**, which is what a game with matches and the tool need today. Each would be a name, a page and a
  promise for ever. With one, the crates inside can be split, merged and renamed in any release.
- **Not a Git repository.** Cargo copies all its history, and a revision does not say which is newer or what still fits.
- **The source goes in the crate**, so a version still builds if the downloads are gone. The registry refuses files
  over 10 MB. With the tool, the book, water, clouds and people it comes to 7.8 MB, and the release stops at 9. Past
  that the source becomes one more download with its hash in the crate. Cargo leaves out any folder with a
  `Cargo.toml`, so the inner manifests are packed as `Cargo.toml.in`. docs.rs cannot build it; `thrum docs` has it all.
- **`thrum-cli` knows three things** ([its source](../../../tools/thrum-start/src/main.rs)): where the lock file names the
  version, the lines of `release.txt`, and how to start a tool. So an old one starts any new engine. Where no tool was
  compiled, as on Linux, it compiles the one in the crate's source. `thrum new` takes the registry's newest version, or
  without a network the newest on the disk.
- **`=` in the version line,** or Cargo keeps a 0.2.1 that is in the lock file, and changing the line back does nothing.

### 2. wgpu keeps its name, and our patches stay ours

The engine is compiled from a workspace of its own, so its `[patch.crates-io]` works there exactly as it does in this
repository. No crate is renamed, no game holds the patch table, and an upstream release comes in as now: a new folder in
`vendor/`, our patches on top, and `repo_check.py` proving the two agree. Renaming would mean publishing five of wgpu's
crates again at each of its releases.

A game that uses wgpu itself gets the released one. The two cannot share a device, and the SDK never offered one. Two
windows were not tried. A program's Objective-C classes share one set of names, and both brought `RawWindowMetalLayer`:
`ld` joined the two with a warning, and `lto` failed on them. So the engine's copy of `raw-window-metal` gives its class
another name, which is one more small patch in `vendor/`.

**What works through a global has two copies too,** `log` first of all: a game's `env_logger` no longer hears wgpu's 282
log calls. So the engine has a small logger of its own, behind the launch option `--thrum-log`, which `thrum run --log`
passes on. Without it the engine stays silent.

### 3. Compiled sets, and what fits what

| Set | Raw | Compressed | Fetched by |
|---|---|---|---|
| The tool | 24 MB | 5 MB | the first command |
| Mac, development | 694 MB | 171 MB, of which 6 for the macro libraries | `thrum new` |
| Mac, release | 714 MB with its bitcode | 193 MB, the same 6 among them | `thrum new`, behind the first picture |
| Chrome, development | 237 MB | 55 MB | the first `--web` |
| Chrome, release | 224 MB and its bitcode | 53 MB without, taken as 75 with | behind it |
| iPhone, release | 417 MB and its bitcode | 98 MB without, taken as 140 with | behind the simulator's |
| Simulator, development and release | not measured | taken as 150 and 140 MB | the first `--ios` |

Compressed is `zstd -19`, which unpacks the largest in 3.4 s at a load of 60, where `xz` saves 8% and takes 17.7 s.
macOS's `tar` reads `xz` and not `zstd`. So `thrum-cli` fetches the tool, as `xz`, with the system's `curl` and `tar`,
and the tool fetches the rest. A set has no `.rmeta` files, because each library holds the same inside: that is a third
less, and a game's build runs as many instructions. The Chrome download also holds `wasm-bindgen` and the sound mix, a
module of its own: 0.43 MB and three scripts.

- **A set is found by** engine version, target, `dev` or `ship` by Cargo's profile, how that profile ends a panic, and
  the whole text of `rustc -vV`. The number is not enough: Homebrew's 1.99.1 refuses what rustup's 1.99.1 made.
- **How a profile ends a panic** no script is told. Ours finds the game above its own `OUT_DIR`, or above the folder a
  shell started Cargo in, and reads the manifest and Cargo's configuration as the tool does. The compiler knows for
  certain, so `lib.rs` compares, and stops the build with what to write where the script missed it. Cargo's tests always
  unwind. A game that aborts in development therefore gets both sets, and the ending one a second name, since `lib.rs`
  chooses between them by `cfg(panic)`. In release it gets the one, because the other is minutes more for
  `cargo test --release` alone. What the tool compiles in development always unwinds: it loads the game into programs of
  its own.
- **The wrapper.** The build script names itself as `RUSTC_WRAPPER` for the engine's own build and adds
  `-C metadata=thrum-<version>` to every call that has `--crate-name`. If the maker has a wrapper, such as sccache, it
  runs inside ours. The release compiles its sets with the same program.
- **`thrum_set` is the set's mark:** a hash of the engine's own `.rmeta`, which holds the hashes of all crates beneath
  it, and of the names and sizes of all files. It names the set's folder too, so a set never changes under a running
  build, and the check of a game's rules is good for one mark.
- **One set of features, with everything on.** The top-down game for Chrome is 3.25 MB with matches in it and 3.14 MB
  without, both after brotli. The 2D game for the Mac is 29.5 MB, and was 24.4 before, because any game can host a
  match. So the features leave the manifest, and `outdoors` in [the world's design](world.md) should be reached through
  the calls a game makes, for the linker to drop. The check of a game's rules uses the development set as well. A set of
  its own for the rules would compile the engine twice before a first picture.
- **The development set is compiled for size.** At level 2 a crate does not hand on the generic code it compiled. The
  top-down game then compiled 8,080 functions at each save, where 3,409 do now, and a saved rule showed 0.2 s later.
- **Bitcode in every release set.** Cargo does not tell a build script about `lto`, so a game that asks for it could
  only fail in rustc, unexplained. Whole-program `lto` makes the Mac game 23% smaller and takes two minutes.
- **The engine's own crate is `thrum_engine`.** While two crates were called `thrum`, the compiler blamed "multiple
  different versions of crate `thrum`". Renamed, its errors read `thrum::Num`. A type's name is part of what a save, a
  recording and a digest hold, and it begins with the crate's name, so `crates/thrum/src/names.rs` gives the engine's
  items the name a game knows them by. Saves and digests from before the change stay good.
- **The tool compiles what a saved rule links against once for each set:** the engine's shared library and the program
  that loads a game's library. A game gets a link to that program in its own `target` folder.
- **Chrome and the browser's own crates.** A game that adds `js-sys`, `wasm-bindgen` or `wgpu`, often through another
  crate, cannot link: the symbols are doubled, and `wasm-bindgen` refuses two copies. The tool refuses such a game and
  names that crate, before anything is compiled. In slice 6 it builds the page in one graph instead, with the engine's
  source as a path dependency on a copy of the game's manifest. That compiled and bound in 2.5 minutes at a load of 27,
  once.

**Why Cargo cannot simply be given the parts.** It hashes the full path of each source file, which begins with the
person's home, so for another account it compiles everything again: `Dirty syn: the path to the source changed`.

**From source, only when asked.** Cargo [hides a registry crate's
warnings](https://doc.rust-lang.org/cargo/reference/build-scripts.html) unless its build fails, so a script that
compiled for five minutes unasked would look hung. It stops instead, and Cargo shows its error, which names what does
not fit and the command. `THRUM_BUILD=source` is that same command again, so the script knows the compiler, target and
profile exactly. A checkout and a Git revision, which are what there is today, compile without being asked. The script
then runs a second Cargo on the engine's workspace, cut in a release to what the engine needs, with a lock file made for
that cut, and with `--target` always. A file lock makes two games compile it once.

- **It uses the network once,** for 217 crates from others on the Mac, or not at all after `thrum get source`. A script
  cannot see `--offline` on Cargo's command line. `CARGO_NET_OFFLINE` it passes on.
- **It clears what Cargo sets for a build script and nothing else:** `CARGO`, `CARGO_MANIFEST_*`, `CARGO_PKG_*`,
  `CARGO_CFG_*`, `CARGO_FEATURE_*`, `CARGO_PROFILE_*`, `CARGO_MAKEFLAGS`, every `RUSTFLAGS`, `RUSTC` and its wrappers.
  The maker's Cargo home, proxy, mirror and number of jobs stay.

### 4. One compiler for each engine version

`release.txt` names it. The tool runs Cargo with that toolchain and installs it through rustup when it is missing,
while the parts download. Most makers will need that, since Rust moves every six weeks and an engine version does not:
94 MB with Clippy, 6 for Rust's source, which an editor needs, 23 for Chrome, 59 for the iPhone and its simulator. The
tool keeps `rust-toolchain.toml` in the game so that a plain `cargo` and an editor agree. A minor engine version takes
the newest stable Rust, and a patch version keeps the compiler.

A range was turned down. Compiled crates fit no second compiler, so it would mean a set for each, and new sets for old
engines every six weeks. It would also break matches, whose build identity includes the compiler.

### 5. The registry is the only thing to trust

The registry never changes a released crate and gives Cargo its checksum, and the game's `Cargo.lock` keeps that. The
crate holds `release.txt`, with the SHA-256 of every download. The tool checks each file against it in a folder of its
own, and moves the folder into place only when it is whole.

There is no signing key to keep or lose, and the downloads can come from any server, a mirror or a USB stick
(`THRUM_DOWNLOADS`). What is left to guard is the registry account. Files that `curl` fetches carry no quarantine
mark, so the tool needs no Apple certificate. A maker's own game still does, to be sent on.

### 6. A release is `./dev release 0.2.0`, and it stops

1. **Refuse** unless `main` is clean and checked, the changelog has the section, and the number is the next one. A
   patch version is refused if the public surface lost anything since the last release, which
   [`sdk_surface.py`](../../../scripts/sdk_surface.py) learns to compare, or if one of its saves does not load.
2. **Freeze** the source: copy a list of allowed folders to `/private/tmp/thrum-release` and record each file's hash.
   Nothing after this reads the repository.
3. **Compile** each set from that copy, with a Cargo home beside it, so that no file can name a person's folder.
   Remapping by flags misses C: the probe's Mac set still held this Mac's home folder 103 times.
4. **Pack once.** Write `release.txt` from the sets, then make the two crates. Unpacked as on a maker's Mac, the source
   must equal the frozen list, with `release.txt` the only addition.
5. **Inspect.** No home folder in any file, no file outside the list, a notice for each package, sizes beside the last
   release's, and no known advisory in the lock file, since a game's own audit no longer sees what the engine uses.
6. **Try those very files** from an empty account and [a loopback registry](../../../scripts/sdk_publish_registry.py):
   install, every template, a shot, a saved rule, tests, offline, the last release's game moved here and back, Chrome,
   the simulator, another compiler, a damaged download.
7. **Stop.** `release/0.2.0/` holds the files, a page of what was tried, and what the owner runs: which registry token
   it takes, then the tag `v0.2.0` with the downloads beside it, then `thrum-engine` and `thrum-cli`, so a crate never
   names a file that is not out.

**A release is a tag in the repository where the work is done.** There is one repository, with every commit in it, so a
person who reads a version's source sees how it came about, and a fault in it is mended where it was found. A second one
with a commit for each release was turned down: it would hold issues and changes that belong to the first.

A bad version is yanked, which hides it from new games and leaves old ones working, and the next patch version follows.
Until 1.0 the middle number is the one that may break a game.

### 7. What stays out

- **The hand-made cloud volumes.** They are the 50 files in `examples/v1-game/assets/clouds/`. The owner releases them
  under the engine's own licence, so the repository may hold them. No engine crate does: `plume-profiles.bin` in
  `thrum-cloud-model` is Thrum's own. Without a library `thrum-clouds` draws its own field, and `PlacedLibrary` waits
  for shapes a game brings.
- **Games, examples, tests, evidence and captures.** The allowed list is `crates/` that the SDK and the tool reach,
  `vendor/wgpu-*`, `tools/thrum-cli`, `docs/sdk` and the lock file. `thrum-audio` compiles four sounds out of its own
  `tests/` folder into every game (`src/diagnostics.rs`). Move that behind a test feature.
- **Notices.** The sets use 204 packages from others, and the tool adds its own. All allow this use, none is under the
  GPL, and almost all ask that their text go with the program. 26 ship no licence file, so the release takes those texts
  from a checked-in table. With them go the texts of wgpu, Roboto, QOA and the display code already in the tree. One
  `licences.txt` is in each download, and `thrum export` puts it in each game, which today carries none.

### 8. An editor reads the source through `rust-project.json`

rust-analyzer reads source, so through Cargo it would see an empty package. It also takes
[this file](https://rust-analyzer.github.io/book/non_cargo_based_projects.html), made for builds that are not Cargo's,
and looks for it before `Cargo.toml`. The tool writes it ([`editor.rs`](../../../tools/thrum-cli/src/editor.rs)), with:

- the game's crates and what they use, from `cargo metadata`, with the macro libraries and build script settings that
  Cargo's JSON messages name;
- the engine's crates where their source is, with `thrum` pointing at `thrum_engine`, and `thrum_derive` as the compiled
  library in the set. A set says this of itself in its `set.txt`, so nothing is asked of Cargo about the engine. What the
  engine uses from others is left out, since no public item names it;
- Rust's own source, and a `flycheck` command, without which nothing is checked on save. That command is `thrum editor`.
  It writes the file anew if Cargo chose other crates, then runs Cargo's check and passes on what that says. Cargo checks
  the whole workspace, with the engine of the crate that was saved or, if that one uses none, of one that does.
  rust-analyzer reads the project again when the file changes, and stops the check that runs. So where a crate was added,
  a second check goes on behind it and brings the macro libraries, which only a build can name;
- what a build said of each crate, under a key that rust-analyzer passes over, so that a file stays the same while nothing
  changes. The file holds paths of one Mac, so `thrum new` has Git ignore it.

**Not the source under `cfg(rust_analyzer)`,** which would leave Cargo in charge: rust-analyzer sets that for packages
given by a path and never for one from a registry. Nor a list of signatures in the crate: the 13 derives a game puts on
its own types would be errors, since only this file can name a compiled macro library.

## What becomes of what exists

| Today | Then |
|---|---|
| `web_tool.rs`: looks for a matching `wasm-bindgen` | Goes with slice 6. It is in the Chrome download |
| `sdk_publish_ready.py`, `sdk_release_name.py`, the SDK's Cargo features | Go with slice 7 |

`sdk_publish_registry.py` serves the two crates and the downloads. The workspace's own examples go on using
`thrum-engine` directly.

## Slices

1. **A game sees one crate.** Built.
2. **The tool works on it.** Built.
3. **An editor knows the engine.** Built.
4. **It arrives compiled.** Built for the Mac. Left of its proof: [the time on a quiet Mac](#still-open) with only another
   Rust there, and `thrum check` and `cargo test` from source in the Linux container of `thrum export --server`. That the
   starter and the build script compile for Linux is all that is known.
5. **Versions.** Two side by side, the toolchain file, `thrum get`, and `--offline` tried before the network, because
   Cargo asks the registry about every new game. *Proof:* a game goes forward and back by its one line, the way back
   with no network, and keeps its save. A newer default Rust changes nothing.
6. **Chrome and the iPhone.** Their sets, `wasm-bindgen` and the sound mix in the download, the one-graph build.
   *Proof:* a template given a piece of music and the engine's own `serde` runs and sounds in both from an empty
   account, with no engine crate compiled, and one that uses `js-sys` runs in Chrome.
7. **One command makes a release.** *Proof:* it ends in a folder and three commands, and stops at each of these
   planted faults: a cloud volume, a home folder in a library, a package with no notice, a public function gone from a
   patch version, a source file changed after the freeze.

The four outside games and River Gun move after slice 3, with a path or a Git revision in their one line until the first
release, which waits for the owner after slice 7. A revision of the archive goes on working there.

## Considered and dropped

All the crates in a registry, for each game to compile, is how Rust libraries go out, and it is the 3 to 4 minutes.
sccache, or Cargo's coming cache shared between projects, only helps the second time. A shared library in place of the
compiled crates saves a third of the download, and every program would need the paths of Rust's own library and ours,
which a plain `cargo test` cannot give it. `curl ... | sh` adds a server and a script to trust.

<a id="what-the-owner-decides"></a>

## What the owner decided

On 25 December 2026.

1. **The names.** On crates.io `thrum` is somebody else's mail program. A game names the package `thrum-engine`, whose
   library is `thrum`, and a person installs `thrum-cli`, whose command is `thrum`. The engine's own crate inside, which has
   the name `thrum-engine` today, becomes `thrum-game`.
2. **The licence.** MIT or Apache-2.0, as the user chooses, which is what Rust, wgpu and most crates use. It adds a patent
   grant to today's MIT. What is released under it stays so for ever.
3. **The home.** crates.io, and a new repository `thrum` in the organisation
   [thrum-engine](https://github.com/thrum-engine). It begins with one commit of the engine as it stands that day, and all work
   goes on there, with its releases and its issues. Today's repository, 893 MB with its history, stays where it is as an
   archive. An organisation, because GitHub does not tell `thrum` from `Thrum`: in the owner's own account the new
   repository would take the old one's address, GitHub would stop sending old links on, and the games that name the old one by
   a Git revision would stop building.

Two things are left to say. **When** the new repository and the first release go out. And **who holds the keys**:
recommended are the owner's own accounts with a second factor, and one more person who owns both crates. The first release
takes [a token](https://rust-lang.github.io/rfcs/2947-crates-io-token-scopes.html) with `publish-new`, limited to the two
names and revoked that day. Later ones take `publish-update`, for a few days.

## Still open

- **The first picture on a quiet Mac, with only another Rust there.** `scripts/sdk_arrival.py <release> start --other` says
  it. If it misses 30 seconds, bring the digests of the templates' rules, then remove macro libraries: `tokio`,
  `tracing` and `thiserror` bring theirs by features.
- **Paths.** An engine error says `crates/thrum/src/...`. The tool should print the place in `~/.thrum/0.2.0/source`.
- **The same set twice.** If two folders give the same files, anybody can check a release against its source. Try it.
- **Linux** needs sets compiled there, for Chrome too, because macro libraries belong to the computer that compiles.
  Measure what they would weigh and save before promising them.
