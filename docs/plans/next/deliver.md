# The engine, ready to use

Part 1 is the book page as it will read when this is built. It replaces `docs/sdk/install.md` and
`docs/sdk/manifest.md`. Part 2 is for the builder. The names `thrum` and `thrum-cli`, the licence and the download
address are [the owner's to settle](#what-the-owner-decides), and nothing leaves this Mac before that.

# Part 1. Install Thrum

You need a Mac with Apple silicon, Xcode's command line tools (`xcode-select --install`) and Rust from
[rustup](https://rustup.rs). You do not need a copy of the engine.

```sh
cargo install thrum-cli
thrum new starboard
```

The first line takes seconds. The second makes a game, downloads the engine already compiled, about 170 MB, compiles
the game and draws its first picture to `starboard/target/first.png`. No part of the engine is compiled on your Mac.
The next game takes seconds and needs no network.

```sh
cd starboard
thrum run
```

## One line names the engine

```toml
[dependencies]
thrum = "=0.2.0"
```

That is all a game says about Thrum. There are no features to choose: sound, matches, the interface and 3D are always
there, and a release build leaves out what the game does not use.

To move to another version, change the number and run any `thrum` command. The tool fetches that version if you do not
have it, and says what changed. To go back, change the number back. Two games can use two versions on one Mac: `thrum`
reads the game it is run in and starts the tool of that version, so the commands, the book in `thrum docs` and the
engine always agree.

| Between | You can count on |
|---|---|
| `0.2.0` and `0.2.1` | Your code compiles, your saves load and your cooked art is still good |
| `0.2` and `0.3` | The changelog names what changed, what to write instead, and any save that no longer loads |
| Any two versions | Recordings and online matches need the same version on every side |

## Use Cargo as you always do

`cargo test`, `cargo clippy` and `cargo build` work in the game's folder and use the same compiled engine. Add any
crate you like. If it needs something the engine also uses, your game gets its own copy, and nothing in the engine is
compiled again. The types do not mix, which does not matter, because Thrum's functions take only Thrum's types and
Rust's own.

`rust-toolchain.toml` in the game names the Rust that your engine version was compiled with. `thrum` writes that file
and keeps it right when you change the version. A new Rust release changes nothing for a game you already have.

## Chrome and the iPhone

`thrum run --web` and `thrum run --ios` fetch what they need the first time, about 110 and 350 MB. To have it before
you travel, run `thrum get web ios`.

## Without a network

Everything you have used once works offline, new games too. `thrum get` lists the versions you have, their sizes and
what is missing. `thrum get --remove 0.2.0` deletes one. They live in `~/.thrum`, or in the folder `THRUM_HOME` names.

## On a build machine

```yaml
- run: cargo install thrum-cli
- run: thrum check && cargo test
- run: thrum export --web
```

Keep `~/.thrum` and `~/.cargo/registry` between runs, by the hash of `Cargo.lock`, and the downloads happen once.

## Another compiler, another computer

The compiled engine fits one compiler exactly. With any other, or on a computer that has no compiled engine, the first
build compiles it from the source that came with the crate. Your game changes in nothing. It takes a few minutes, once
for each compiler, and every game on that computer then shares it. To ask for that yourself:

```sh
THRUM_BUILD=source cargo build
```

The source is in `~/.thrum/0.2.0/source`, to read as well. To try a change to the engine, point the game at a
checkout:

```toml
thrum = { path = "../thrum/crates/sdk" }
```

## When it refuses

| It says | Do this |
|---|---|
| `the download is not what 0.2.0 was released with` | Run it again. If it repeats, something on the way changes files |
| `0.2.0 needs Rust 1.100.0 and there is no rustup` | Install rustup, or set `THRUM_BUILD=source` to use your own Rust |
| `compiling the engine once from source, for Rust 1.99.1` | Wait, or use `thrum`, which brings the right Rust |
| `compiling the engine once from source, for lto` | Wait, or take `lto` out of `[profile.release]` |

*Changes to other pages.* `new.md`: `thrum new` ends with a picture. `ship.md`: each export holds `licences.txt`,
which has to go with the game. `howto.md`: the row about features goes. `errors.md`: the wgpu patches go.

# Part 2. Build notes

## The idea

**The engine is delivered the way Rust delivers its own standard library:** compiled, for one compiler, with its own
private copies of what it uses, and with its source beside it. The game's Cargo sees one package. That package is
small Rust: `pub use thrum_engine::*` and a build script that tells the compiler where the engine's compiled crates
are.

```rust
// crates/sdk/build.rs, in short
let parts = released(version, compiler, target, profile)   // ~/.thrum/0.2.0/parts/aarch64-apple-darwin-dev
    .unwrap_or_else(|| from_source());                      // ~/.thrum/0.2.0/built/<compiler, target, profile>
println!("cargo::rustc-link-search=crate={parts}/front");       // the engine, for this crate to name
println!("cargo::rustc-link-search=dependency={parts}/deps");   // the 224 crates beneath it
```

This is stable Cargo and rustc. Cargo hands those folders on to the game's own compile, tests and link.

`from_source` runs a second Cargo on the engine's own workspace, cut to what the engine needs, with `--locked` and a
lock file made for that cut. It clears the outer build's `CARGO_*` variables and `RUSTC_WORKSPACE_WRAPPER` first, and
holds a file lock, so two games building at once compile the engine once.

## What a probe showed

Everything below ran on the night of 23 December 2026 against this engine at commit `121507770`, with a loopback
registry and download folder, and `HOME` and `CARGO_HOME` empty. The parts were compiled in the checkout.

| Claim | Result |
|---|---|
| Parts from one folder serve another account's game | Yes: two crates compiled, 6 to 14 s, load 27 to 61 |
| `cargo install`, then the first picture | 1.1 s, then 40 s at a load of 53, 28 s at 25, 138 s at 29 to 38 |
| A second new game | 7 to 9 s, load 44 to 57 |
| The shared library, host and game library of a save | Linked from the parts in 1.4, 0.27 and 0.28 s, load 32 |
| The game adds `serde`, `glam`, `rand`, `ring`, `image`, `wgpu` | Builds and draws. `ld` warns of one doubled class |
| `cargo test`, `clippy`, doc tests | Pass. `cargo doc` needs the folders in `RUSTDOCFLAGS` |
| Homebrew's Rust 1.99.1 | Compiles the engine once, 6 minutes at a load of 34 to 99, then 6.5 s a game |
| `=0.2.0` to `=0.3.0` and back, the same engine twice | One line each way, the way back with the server stopped |
| A cut-off download | Refused, nothing installed |
| Chrome, and the iPhone's release set | The game compiled in 5 s and bound; compiled in 4 s. Neither was run |

The pictures compared were the same byte for byte: development, release, Homebrew's and the game with six crates. The
probe's launcher did not check the rules, which the tool does.

**The slow runs waited for macOS.** Unpacking `xz` took 8 to 13 s of each, and scans most of the rest. macOS scans
each program and library the first time it is loaded, one at a time: 0.16 s each with nothing waiting, and far longer
while other builds queue theirs. The engine's crates bring 15 macro libraries, so 2.4 s at best, and 41 s once here.
Fetch them first and load each once while the rest downloads.

**A game gets faster while it is made.** Its engine is now compiled for speed. The top-down template takes 19 to 25 µs
a tick where a development build of today takes 100 µs, at a load of 27.

## Decisions

### 1. Two small crates in a registry, and a folder of downloads

| Crate | What it is |
|---|---|
| `thrum` | What a game names: the re-export, the build script, `release.txt` and the engine's source. 5.6 MB |
| `thrum-cli` | What `cargo install` builds in a second. It fetches the version a game names and starts its tool |

- **Not 25 crates**, which is what a game with matches and the tool need today, wgpu's two among them. Each would be a
  name, a page and a promise for ever, and a maker could depend on one. With one, the crates inside can be split,
  merged and renamed in any release.
- **Not a Git repository.** Cargo copies all its history, and a revision says nothing about which is newer or what
  still fits.
- **The source goes in the crate**, so a version still builds if the downloads are gone. The registry refuses files
  over 10 MB. With the tool, the book, water, clouds and people it comes to 7.8 MB, and the release stops at 9. Past
  that the source becomes one more download with its hash in the crate. Cargo leaves out any folder with a
  `Cargo.toml`, so the inner manifests are packed as `Cargo.toml.in`.
- **docs.rs will be empty**, because it has no network and another compiler. The reference is in `thrum docs`.
- **`thrum-cli` knows three things:** where the lock file names the version, the lines of `release.txt`, and how to
  start a tool. So an old one starts any new engine. `thrum new` takes the registry's newest version, or without a
  network the newest on the disk.
- **`=` in the version line.** With `"0.2.0"` Cargo keeps 0.2.1 once it is in the lock file, so changing the line back
  would do nothing.

### 2. wgpu keeps its name, and our patches stay ours

A package cannot patch what a game resolves. The engine's source is a workspace of its own, though, so its
`[patch.crates-io]` works there exactly as it does in this repository. No crate is renamed, the `pinned-metal` feature
and the patch table leave every game, and an upstream release comes in as now: a new folder in `vendor/`, our patches
on top, and `repo_check.py` proving the two agree. Renaming would have meant publishing five crates of wgpu's again at
each of its releases, since `wgpu-core-deps-apple` and its Windows and Linux twin also name `wgpu-hal`.

A game that uses wgpu itself gets the released one. The two cannot share a device, and the SDK never offered one. Both
bring the class `RawWindowMetalLayer`, which `ld` joins with a warning. A window from each was not tried.

### 3. Compiled sets, and what fits what

| Set | Raw | Compressed | Fetched by |
|---|---|---|---|
| The tool | 21 MB | about 6 MB; a development build is 8 | the first command |
| Rules alone, from today's cache | 37 MB | 7 MB | `thrum new` |
| Mac, development | 781 MB | 153 MB | `thrum new` |
| Mac, release | 455 MB | 105 MB | `thrum new`, behind the first picture |
| Chrome, development and release | 237 and 224 MB | 55 and 53 MB | the first `--web` |
| iPhone, release | 417 MB | 98 MB | the first `--ios` |
| The simulator, development and release | not measured | taken as 150 and 98 MB | the first `--ios` |

Compressed is `zstd -19`, which unpacks the largest in 3.4 s at a load of 60, where `xz` saves 8% and takes 17.7 s.
macOS's `tar` reads `xz` and not `zstd`. So `thrum-cli` fetches only the tool, as `xz`, with the system's `curl` and
`tar`, and the tool fetches the rest. Metadata is 85 MB of the 153 and cannot be left out. Line tables for other
people's crates are 118 MB of the 781 and can.

- **A set is found by** engine version, target, `dev` or `ship` by Cargo's profile, and the whole text of `rustc -vV`.
  The number is not enough: Homebrew's 1.99.1 refuses what rustup's 1.99.1 made. `CARGO_CFG_PANIC` counts too, because
  objc2 needs `unwind`: a game with `panic = "abort"` gets the engine from source.
- **One set of features, with everything on.** The top-down game for Chrome is 3.25 MB with matches in it and 3.14 MB
  without, both after brotli. So the features leave the manifest, and `outdoors` in [the world's design](world.md)
  should be reached through the calls a game makes, for the linker to drop. Measure it there. The `rules` set stays
  apart, as a rule must not see the picture.
- **Every compile of the engine adds `-C metadata=thrum-<version>`.** Without it a game that uses the same crate with
  the same features fails: `found crates (serde_json and serde_json) with colliding StableCrateId values`. With it, it
  builds.
- **The engine's own crate becomes `thrum_engine`.** While two crates are called `thrum`, the compiler ends its errors
  with "there are multiple different versions of crate `thrum`" and sends the maker to `cargo tree`. Renamed, they
  read `thrum::Num`.
- **`lto`** needs bitcode in the parts, 43 MB more for the Mac. Whole-program `lto` makes the game 23% smaller and
  takes two minutes. The tool sees it in the manifest and compiles the engine from source for it. [Open](#still-open):
  whether Chrome should have it always.
- **Chrome and the browser's own crates.** A game that adds `js-sys` or `wasm-bindgen`, often through another crate,
  cannot link: the symbols are doubled, and `wasm-bindgen` refuses two copies even when the linker is told to allow
  them. For such a game the tool builds the page in one graph, with the engine's source as a path dependency on a copy
  of the game's manifest. That compiled and bound in 2.5 minutes at a load of 27, is needed once, and is what every
  game does today. It names the crate that asked for it.

**Why Cargo cannot simply be given the parts.** Today's cache does that on one Mac. For another account Cargo compiles
everything again: `Dirty syn: the path to the source changed`. It hashes the full path of each source file, which
begins with the person's home.

**What a plain `cargo build` does.** The same as the tool: it finds the parts through the build script, and compiles
from source, with a warning, if there are none. It never opens the network itself, because a build script that
downloads is a surprise in a sandbox. The tool downloads.

### 4. One compiler for each engine version

`release.txt` names it. The tool runs Cargo with that toolchain, installs it through rustup when it is missing (94 MB
with Clippy; 23 MB more for Chrome and 59 for the iPhone and its simulator), and keeps `rust-toolchain.toml` in the
game so that a plain `cargo` and an editor agree. A minor engine version takes the newest stable Rust. A patch version
keeps the compiler.

A range was turned down. Compiled crates do not fit a second compiler, so a range would mean a set for each, and new
sets for old engines every six weeks. It would also break matches, whose build identity includes the compiler.

### 5. The registry is the only thing to trust

1. The registry never changes a released crate, and gives Cargo its checksum.
2. The game's `Cargo.lock` keeps that checksum, so a clone of the game gets the same crate or an error.
3. The crate holds `release.txt`: the SHA-256 of every download, written before the crate is packed.
4. The tool checks each file against it in a folder of its own, and moves the folder into place only when it is whole.

There is no signing key to keep or lose, and the downloads can come from any server, a mirror or a USB stick
(`THRUM_DOWNLOADS`). What is left to guard is the registry account. Files that `curl` fetches carry no quarantine
mark, as the probe's did not, so the tool needs no Apple certificate. A maker's own game still does, to be sent to
others.

### 6. A release is `./dev release 0.2.0`, and it stops

1. **Refuse** unless `main` is clean and checked, the changelog has the section, and the number is the next one. A
   patch version is refused if the public surface lost anything since the last release, which
   [`sdk_surface.py`](../../../scripts/sdk_surface.py) learns to compare, or if a save of the last release does not
   load.
2. **Pack** the `thrum` crate from a list of allowed folders, and from then on build only what was packed.
3. **Compile** each set in `/private/tmp/thrum-release`, with a Cargo home there. `--remap-path-prefix` alone is not
   enough. It does not reach C, and with `--target` Cargo keeps it from macro libraries too: the probe's Mac set still
   held this Mac's home folder 103 times, mostly from `ring`, and the one for Chrome 721 times.
4. **Inspect.** No home folder in any file, no file outside the list, a notice for each package, sizes beside the last
   release's, and no known advisory in the lock file. A game's own audit no longer sees what the engine uses, so the
   engine answers for it.
5. **Try it** from an empty account against [the loopback registry](../../../scripts/sdk_publish_registry.py):
   install, every template, a shot, a saved rule, tests, offline, the last release's game moved here and back, Chrome,
   the simulator, another compiler, and a damaged download.
6. **Stop.** `release/0.2.0/` holds the files, a page of what was tried, and the commands the owner runs: the
   downloads first, then `thrum`, then `thrum-cli`. A crate that is out never names a file that is not.

A version that is out cannot be changed. A bad one is yanked, which hides it from new games and leaves old ones
working, and is followed by the next patch version. Until 1.0 the middle number is the one that may break a game.

### 7. What stays out

- **The owner-only cloud volumes.** They are the 50 files in `examples/v1-game/assets/clouds/`: 12 shapes, 11 growth
  keys, the library, its footprints and `LICENSE.txt`, under `LicenseRef-Broadsides-Original`. Nothing under `crates/`
  holds or reads them. `crates/thrum-cloud-model/src/field/plume-profiles.bin` is Thrum's own, made by
  `tools/bake_plumes.py`. Without a library `thrum-clouds` draws its own field, and `PlacedLibrary` waits for shapes a
  game brings. They stay in this repository's history, so opening the repository would publish them. Publishing the
  crates does not.
- **Games, examples, tests, evidence and captures.** The allowed list is `crates/` that the SDK and the tool reach,
  `vendor/wgpu-*`, `tools/thrum-cli`, `docs/sdk` and the lock file. `thrum-audio` compiles four sounds out of its own
  `tests/` folder into every game (`src/diagnostics.rs`). Move that behind a test feature.
- **Notices.** The Mac, Chrome and iPhone sets use 204 packages from others, and the tool adds its own. All allow this
  use, none is under the GPL, and almost all ask that their text go with the program. 26 ship no licence file, most of
  them objc2's, so the release takes those texts from a checked-in table. With them go the texts of wgpu, Roboto, QOA
  and the display code already in the tree. One `licences.txt` is in each download, and `thrum export` puts it in each
  game, which today carries none.

## What becomes of what exists

| Today | Then |
|---|---|
| `tools/thrum-cli/src/engine.rs`, the shared cache, 884 lines | Goes. The build script and `~/.thrum` do it |
| `source.rs`: revisions, patches, wgpu; `metadata.rs`: the backend | Go. The lock file and `release.txt` say it |
| `launch/profile.rs`: options for five packages | Goes. The engine is compiled for speed |
| `compiler-wrapper.sh`: a shared library beside the engine | Keeps only the game's command |
| `web_tool.rs`: looks for a matching `wasm-bindgen` | Goes. It is in the Chrome download |
| `direct.rs`, `mac_reload.rs`: a saved rule goes to the compiler | Stay, and link the library from the parts |
| `sdk_publish_registry.py` | Serves the two crates and the downloads |
| `sdk_publish_ready.py`, `sdk_release_name.py`, the SDK's Cargo features | Go with slice 6 |

The workspace's own examples go on using `thrum-engine` directly.

## Slices

1. **A game sees one crate.** `crates/sdk`, the name `thrum_engine`, no features, the salt, the build from source, and
   a checkout as the source. Write what the script reads as `rerun-if-changed` only if it exists: Cargo runs a script
   again at every build for a file that is missing. *Proof:* a game with the probe's six crates builds, tests and
   draws. A second game compiles nothing of the engine. An edited engine file shows in both.
2. **The tool works on it.** Reload, rules, shots, Chrome and the templates use the parts, and the first four rows of
   the table above are done. *Proof:* [`iteration_bench.py`](../../../scripts/iteration_bench.py) is no slower than on
   the roadmap in paired runs, and a template's tick is at least three times faster.
3. **It arrives compiled.** The sets for the Mac, `release.txt`, `thrum-cli`, `~/.thrum`, macro libraries first, the
   picture. *Proof:* on a quiet Mac, an empty account and the loopback server give the first picture within 30 seconds
   of the download's last byte. Cargo names two crates. A damaged file, a full disk and a stopped download each leave
   nothing half installed.
4. **Versions.** Two side by side, the toolchain file, `thrum get`, and `--offline` tried before the network, because
   Cargo asks the registry about every new game. *Proof:* a game goes forward and back by its one line, the way back
   with no network, and keeps its save. A newer default Rust changes nothing.
5. **Chrome and the iPhone.** Their sets, `wasm-bindgen` in the download, the one-graph build. *Proof:* a template
   runs in both from an empty account with no engine crate compiled, and one that uses `js-sys` runs in Chrome.
6. **One command makes a release.** *Proof:* it ends in a folder and three commands, and stops at each of these
   planted faults: a cloud volume, a home folder in a library, a package with no notice, a public function gone from a
   patch version.
7. **An editor knows the engine**, as [below](#still-open). *Proof:* in a new game rust-analyzer shows the
   documentation of `Sprite` and goes to its source, with nothing compiled.

The four outside games and River Gun move after slice 2, by their one line: a path or a Git revision until the first
release, and with no patches. The first release waits for the owner after slice 6.

## Considered and dropped

- **All the crates in a registry, each game compiling them.** It is how Rust libraries go out, and it is the 3 to 4
  minutes.
- **A compiler wrapper that hands out compiled crates**, as sccache does. The game still resolves, downloads and
  unpacks 290 packages and runs their build scripts. One feature turned on by a game's own crate compiles everything
  above it again.
- **Cargo's coming cache shared between projects.** It is on nightly, leaves out build scripts and macros, and
  compiles the first time. If it comes, it changes nothing here.
- **A shared library in place of the compiled crates.** It saves a third of the download. Every program would then
  need the paths of Rust's own library and ours, which a plain `cargo test` cannot give it.
- **`curl ... | sh` to install.** It adds a server and a script to trust. `cargo install` has both already.
- **A `source` feature on one published crate.** It would list the engine's crates as dependencies, and so publish
  them.

## What the owner decides

1. **The names.** Recommended: `thrum` and `thrum-cli`, if they are free. Outside this repository, `cargo info
   --registry crates-io thrum` and the same for `thrum-cli` say so with `could not find`. A name cannot be given back,
   and changing it later is an edit in every game.
2. **The licence.** Recommended: MIT or Apache-2.0, as the user chooses, which is what Rust, wgpu and most crates use.
   It adds a patent grant to today's MIT. What is released under it stays so for ever.
3. **The home.** Recommended: crates.io, and GitHub Releases in a new public repository that holds only releases and
   their issues. Both are free. This repository can stay as it is, and should not be opened while the volumes are in
   its history. The engine's source is public all the same, inside the crate.
4. **The keys.** Recommended: the owner's own accounts with a second factor, a registry token that can only update
   these two crates and runs out after a release, and one more person as owner of both crates. The owner runs the last
   commands.

## Still open

- **The 30 seconds on a quiet Mac.** This one had a load of 25 or more throughout. By parts: unpacking `zstd` 3 s,
  scans 2.4 s, compiling and drawing 7 s. If it misses, remove macro libraries first: `tokio`, `tracing` and
  `thiserror` bring theirs by features.
- **rust-analyzer** sees an empty package, because it reads source and not compiled crates. Try first: `thrum new`
  writes a `rust-project.json` that lists the crates of `~/.thrum/0.2.0/source` and the compiled macro libraries.
  Then: under `cfg(rust_analyzer)` the package includes the SDK's own source. `rust-analyzer diagnostics` judges both
  without an editor.
- **`lto` for Chrome.** Build the Chrome release set with bitcode once. If a template's page gets 10% smaller, carry
  it.
- **Paths in errors.** The compiler prints `crates/thrum/src/frame/look.rs` for the engine's code. The tool should
  print the place in `~/.thrum/0.2.0/source`, and a backtrace the same.
- **The same set twice.** Compile one in two folders and compare the hashes. If they match, anybody can check a
  release against its source, and the page of a release should say how.
- **Linux.** The match host is compiled from source in its container. A `rules` and matches set for it would save
  minutes.

## Sources

- [Cargo's coming shared cache](https://rust-lang.github.io/rust-project-goals/2026/cargo-cross-workspace-cache.html)
- [The registry's 10 MB, and why a version stays](https://doc.rust-lang.org/cargo/reference/publishing.html)
- [GitHub's 2 GiB a file](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases)
