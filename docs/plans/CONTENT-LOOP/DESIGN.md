# Content loop: cooking assets and showing a save in the running game

CONTENT-LOOP turns the files an artist saves into products a GPU can read at once, and swaps them into a running game.
Save a model, an image, a sound or an engine shader, and the picture changes while the world, the camera and the
controls carry on. A bad save says what is wrong and leaves the last good picture on screen. A shipped game reads the
same products and links none of the tools that made them.

General terms are in [the glossary](../GLOSSARY.md).
[C05](../../design/CONTRACTS.md#c05-assets-streaming-and-retirement--f4-with-w2-v1-and-p7) holds the rules other crates
rely on. [COOKED-DRAW](../COOKED-DRAW/DESIGN.md) draws the meshes. Code paths below are inside `crates/`. `cook/`,
`asset/` and `gpu/` stand for `thrum-cook/src/`, `thrum-asset/src/` and `thrum-asset-gpu/src/`.

## The shape

**`thrum-cook` makes products.** `Cooker` scans a source folder, cooks what changed and publishes. `watch.rs` calls it
again when files change, and `server.rs` offers the store over HTTP to a browser. It is an authoring tool and never part
of a shipped game.

**`thrum-asset` reads them.** `AssetStore` maps a store, `HeadWatcher` notices a new publication, and `DevClient`
fetches one over HTTP. `Manifest`, `MeshProduct`, `Ktx2`, `SheetProduct` and `FontProduct` are checked views over the
bytes.

**`thrum-asset-gpu` puts them on the GPU.** `CookedAssets` is one scene contribution. It loads, uploads, switches and
draws the placed models. It lends textures to other passes and hands new geometry to entities.

**`thrum-render` reloads its own shaders** (`thrum-render/src/live_shaders.rs`). This is a separate loop with no store
and no cooking.

A **store** is a folder. `cas/` holds products, each named by the BLAKE3 hash of its bytes. A **manifest** is itself a
product and lists each logical name, kind and profile with its hash. `HEAD` is 64 bytes that name the current manifest
and its generation. A logical name is the source path without its extension, such as `meshes/crate`. A **profile** is
one encoding: `AppleAstc`, `DesktopBc` or `Portable` (uncompressed).

### From a save to the screen

1. The watcher groups the saved files and calls `Cooker::cycle` (`cook/watch.rs`, `cook/cooker.rs`).
2. The cooker hashes files whose size, times or inode changed. It forms an **action key** for each product: the recipe
   and every input's hash. A known key is a cache hit.
3. Each missing source is decoded once and encoded for every profile, in parallel. The runtime's own reader checks each
   product before it is stored.
4. If the manifest changed, the cooker stores it and then replaces `HEAD`. Steps 2 to 4 are one turn. Every tool that
   is open in a game's folder watches it, and the first to have its turn cooks a save. The others find it done.
5. A loader thread sees the new `HEAD` (it looks every 20 ms), opens the products it lacks and plans the copies. In a
   browser `DevClient` fetches them and the page thread does this work (`gpu/load.rs`).
6. Each frame records at most one upload budget of copies. The old set keeps drawing (`gpu/staging.rs`).
7. One frame switches the whole set. A scene of placements alone switches in the frame that records the last copy. A
   scene with leases or cooked rows waits until that frame is submitted and every row is written, so borrowers and
   entities change in the same frame (`encode_upload` and `submitted` in `gpu/lib.rs`).

### Who owns each kind of state

| State | Owner |
|---|---|
| Products, manifests, `HEAD`, action cache, stat cache | the `Cooker` whose turn it is, of all that have the store open |
| Which publication is drawn | `CookedAssets`; `CookedStats` reports `drawn` with `drawn_manifest_hash` |
| Textures, buffers and staging memory of cooked content | `CookedAssets`, for one device generation |
| Geometry of cooked entities | the renderer's mesh arena (`thrum-render/src/synthetic/mesh_rows.rs`) |
| A borrower's bind groups, history and meaning of the texels | the borrowing pass |
| What rules read, such as navigation or collision | the game, pinned to a hash; never the live publication |

### What it cooks

`supported_sources` in `cook/cooker.rs` is the list. glTF becomes a mesh and a texture for each of its material maps.
PNG and JPEG become textures, `.tvol` volumes, `sheet.json` and `*.sheet.ron` sprite sheets, `font.json` fonts, WAV and
Ogg sounds, and `*.music.json` or `*.music.ron` layered music. `*.thanim`, `*.thloco`, `*.thragdoll` and `*.face.gltf`
become skeletons, skins, clips and rigs. `x.linear.png` holds data instead of colour. `x.cutout.png` keeps its alpha
coverage in smaller mips. SDK sheets with the same sampling and scale are packed together under `__sdk_sheets/`.

Three products come only from an explicit call. Navigation tiles join the manifest and later cooks carry them forward
(`cook/nav.rs`). Fractured models (`cook/breakable.rs`) and unwrapped layouts for baked light (`cook/lightmap.rs`) are
stored by hash and never enter the manifest, so the caller must keep the hash.

**To add a kind of product**, start at `ProductKind` in `asset/profile.rs` and let the compiler lead. It will not catch
`ProductKind::from_code`; `classify` and `supported_sources`, which decide that a file is a source; the list in `plan`
of kinds cooked only as Portable, without which yours is cooked for every profile; or a golden input in
`cook/cooker/identity/tests.rs`.

### What the rules know of the files

Rules never read the store. What they need of a game's models and [level files](../../sdk/levelfiles.md) is one small file
beside its code, `src/art.world` (`thrum-scenery`), which `thrum` writes with `src/art.rs` and the program carries. It
holds each model's solid shapes and each level's objects, both in numbers that every device reads alike, and it is part
of what two players compare before they play together.

- **A model that stands is solid by a surface** (`thrum-cook/src/solid.rs`): the shapes that its file marks, or its own
  triangles, or fewer (`solid/fewer.rs`). A surface with fewer is measured against the first and is kept only if no
  corner of either lies further from the other than a centimetre, or up to 25 for one of over 8,000 triangles.
  This is apart from the coarser versions of a model that a picture draws from far off: those may lose what a foot
  would stand on, and a step must not depend on where a camera is.
- **One that moves is solid by up to eight hulls** of up to 32 corners (`solid/hull.rs`). The model is cut where a hull
  fills the deepest hollow, until eight are used or no hollow is worth another, and hulls that lose little together are
  joined again.
- **A level is a list of objects** (`thrum-cook/src/level.rs`), and each mesh in it is a product of its own, named after
  the file and the mesh, such as `village#House`. Meshes with the same geometry and materials that are solid alike are one,
  because an exporter that applies modifiers writes the mesh of every copy again. So copies share one mesh and an edit
  cooks one house anew. Such a mesh goes the way of every other, so whatever is made of a mesh for a picture is made of
  these too.
- **What did not change is not worked out again.** Each model's shapes carry the hash of what they were made from.
- **The world holds what it took from a level** (`crates/thrum/src/level3d/file/bring.rs`): a number for each object's
  place and one for the rest. In the first tick after a file changed, one rule compares, and changes what differs. A
  rewind and a guest meet the same rule.
- **What hangs under a spawned object is part of its entity** (`file/held.rs`), drawn as its children and solid in the one
  shape that a body has.
- **What a scene says is held to the file before it is entered** (`file/check.rs`): each object that would be refused
  while the world runs is refused by its name there, and a running game keeps the file it had.

Each crate's README and rustdoc hold the commands and the API. For a scene built on the engine crates, start with
[engine scenes](../../ENGINE-SCENES.md#draw-cooked-assets).

## Decisions that bind

### A product is named by its bytes
Two sources with the same result share one file, and a reader never sees a file change under it. A browser can check
what it downloaded. The loser was output files rewritten in place, where a half-written or stale file looks like a good
one.

### A recipe's version is the hash of what it makes
The action key holds a digest of each kind's golden products, the locked versions of the encoder libraries, the profile
and the quality (`cook/cooker/identity.rs`). Tests cook the golden inputs again and fail until the digest is updated.
The loser was a version number raised by hand. The digest sees only what the golden inputs exercise. If your change
alters other output and no golden product, stores keep serving the old bytes, so add a golden input that shows it.

### A bad source keeps its last good product
A failed asset is reported and its previous products are published again. Animation files of one family and all
encodings of one sheet succeed or stay behind together. A profile that cannot represent a source is **refused**, which
is not a failure: the asset is published without that profile (`cook/cooker.rs`).

### A sweep finds the save, and notices only make it quicker
macOS sometimes drops file notices without saying so. On the Apple M3 Max on 16 November 2026, 12 of 240 runs had missed
a save after 10 s, and 8 still had after 60 s. So the watcher also compares the folder with its stat cache on a timer,
whose gap grows with the time a sweep takes. An idle sweep writes nothing. Polling alone lost because it gives up the
speed of a notice, and kqueue because it needs an open file for every source (`cook/watch.rs`).

### One publication switches in one frame
A new model never appears with the old texture. While a set uploads, a newer publication replaces it. Once it is ready
it cannot be replaced: a borrower may already have prepared for it, so the newer one waits. If a frame is thrown away,
the switch happens again in the next. If any product is missing or refused by the device, the whole set is refused, the
old one stays and `CookedStats::errors` names the cause. The loser was switching each product as it arrived.

### The render thread copies and never waits
Four staging chunks of one frame's budget each are filled away from the frame. The render thread records full chunks and
skips a chunk that is not ready. `Queue::write_texture` lost because it lands everything written since the last
submission in one frame, however much that is (`gpu/staging.rs`).

### Nothing counts until the frame is submitted
Copies, switches, history and statistics are recorded as tentative and committed in `submitted`. A discarded frame
leaves no trace. A capture may commit a switch, and motion history still restarts at the next real frame.

### A borrowed texture is a lease
A pass that needs a cooked texture or volume names it in `CookedConfig::leased` and reads `ProductLease::offered` while
it prepares a frame (`gpu/lease.rs`; `examples/v1-game/src/lent.rs` is a complete borrower). The rules:

- Rebuild bindings when `(device_generation, serial)` changes. The layout stays filterable float for every profile, so
  no pipeline is made again.
- Remember what was used only in `submitted(true)`. After `submitted(false)`, a capture, the change is still pending for
  your history.
- Drop everything in `rebuild`. A view from another device generation is invalid.
- Code on the CPU maps `portable_hash` and never follows `HEAD`. Otherwise a save would change a running world.

The loser was a loader in every pass, which could show two publications in one frame.

### Entity geometry lives in an arena that never moves
`CookedRows` gives entities cooked meshes. A changed row is written into free space of the arena at up to 1 MiB a frame,
and the switch changes only draw ranges (`ROW_WRITE_BYTES` in `mesh_rows.rs`). Its two buffers are made once. Each has
room for twice the starting geometry plus 16 MiB, or the size set with `MeshRows::with_binding_limit`. Growing the
buffers live lost because every reader would have to bind again in the same frame. An edit that does not fit refuses the
whole publication for capacity, so restart the game or declare more room. A browser scene made before its first fetch
has only the 16 MiB (`mesh_arena.rs`, `mesh_rows/live.rs`).

A row keeps its product's vertices and indices in their cooked order, which is meshlet order (`gpu/rows.rs`), and every
mesh product carries its meshlets, whichever path draws it. Do not weld, reorder or strip either. Cluster levels of
detail can then be added by a new recipe and draw path alone.

A replacement device takes a copy of the rows. If a row changes after that copy, the new device is refused and its
preparation starts again.

### One choice of profile for a device
`profile_choice` in `asset/profile.rs` picks texture profiles from the device's enabled features: ASTC, then BC, then
Portable. The native loader and `DevClient` share it. A browser that fetched for one choice and drew with another would
hold the wrong bytes, so a fetch for an older device or another choice is refused. Meshes are always Portable. A
compressed volume needs BC with sliced 3D; otherwise it is R8.

### The development server trusts no web page
It serves `/head`, a waiting `/head?after=N` and `/cas/<hash>`. It refuses an unknown `Host`, and an `Origin` that is
neither loopback nor listed with `--allow-origin`. The client checks length and hash before it reads any product
(`cook/server.rs`, `asset/remote.rs`).

## Saved engine shaders

A Mac program built with `live-shaders` and run from its checkout follows the engine's `.wgsl` files under `crates/` and
`examples/`. `./dev scene` and a game's `dev` feature select it. In an ordinary build the module is not there and a
pipeline is wgpu's own type.

The engine joins each shader from many files, so a saved file is not a shader. `joined_text.rs` finds the changed lines
inside every text that was joined from that file: one that holds at least half of the lines no other shader file has.
Those texts compile on up to six threads beside the frames. The next frame installs every new pipeline together and
restarts the picture's history. A refused shader installs nothing, and its error names the file and line that was saved.

A save counts from launch. The program reads the files before it prepares the scene, and the watch compares with what was
read. A save made after the build ended but before that is named on the terminal, because only a new build can show it.

Some changes need more than a pipeline:

- **A pass that ran once at preparation** would never run again. The graphics device is replaced, everything is made
  again from the saved text, and the world carries on (`thrum-app/src/engine_shaders.rs`).
- **A pipeline whose layout comes from its shader** no longer fits its bind groups, so it takes the same slow path. Give
  a pipeline an explicit layout and it reloads in place.
- **An edit that cannot be found in the joined text**, because Rust rewrites that part, needs a new build. So does a new
  file, or a changed binding that Rust declares.

The loser was restarting the program, which loses the moment being judged. A game's own material hook is a different
loop: [COOKED-DRAW](../COOKED-DRAW/DESIGN.md#a-material-hook-is-a-function) owns it. `try_edits` uses the same machinery
for [paired timing](../../PAIRED-TIMING.md).

## Numbers that must hold

| Rule | Where it is held |
|---|---|
| A recipe digest matches its golden products | `cook/cooker/identity/tests.rs` |
| Meshlets of at most 64 vertices and 124 triangles, cone weight 0.25 | `cook/mesh.rs`, in the action key |
| Product sections on 64-byte boundaries, little-endian; an unknown format is refused | `asset/layout.rs`, `asset/container.rs` |
| A file changed within 1 s of being hashed is hashed again | `RACY_WINDOW_NS`, `cook/stat_cache.rs` |
| Notices settle for 8 ms and batch for at most 250 ms; sweeps are at least 500 ms and ten sweep times apart, and leave a file written in the last 250 ms | `cook/watch.rs` |
| `thrum-cook watch` prints `serving http://…` and `generation N`, which a script reads | `scripts/check_v1_browser.mjs` |
| One writer at a time in each store. A cooker takes its turn for one cycle, and goes on from what the others published | `Cas::turn` in `cook/cas.rs`, `catch_up` in `cook/cooker.rs` |
| Staging of four chunks, each one frame's budget (8 MiB by default), in copies of at most 1 MiB | `gpu/staging.rs` |
| A shipped program links no cooking library | `scripts/repo_check.py`, in every check |
| Time from edit to picture, and the hitch of a swap | `./dev slow tripwires` |

## What was tried and failed

- **Trusting file notices**, and then giving the test a longer deadline. Most lost saves were still lost a minute later.
- **A version number in the action key, raised by hand.** Somebody has to remember it, so the golden digests replaced
  it.
- **An arena as large as the device allows.** A handful of rocks reserved about 4 GiB for vertices and 4 GiB for
  indices.
- **A large row write in one frame.** 16 MiB took 1.4 to 1.9 ms of the render thread on the same Mac (November 2026).

## Known limits

- **A save has no edges.** A glTF saved before its buffer can publish the pair half changed. The next cook corrects it.
  So a watched store is a preview for pictures and never an input to rules.
- **`x.png` and `x.linear.png` in one folder clash.** The tag is dropped from the name, and both fail as one name. Give
  them different stems.
- **A broken `*.sheet.ron` is not kept.** Its group is packed again without it, so its sprites disappear until the file
  is right. This breaks the rule above that a bad source keeps its last good product (`plan` in `cook/cooker.rs`).
- **A refused publication cancels a good one that is still uploading.** The good edit appears only with the next
  publication that can be drawn (`Mailbox::refuse` in `gpu/load.rs`).
- **A wiped store starts again at generation one.** `HEAD` carries an epoch for this, and `CookedStats` reports the
  manifest's hash beside the generation. Compare those, not the generation alone.
- **The store only grows.** Nothing removes old products. Delete the store folder to reclaim the space.
- **Not everything is in the action key.** A new compiler or an unlisted image decoder can change output without a new
  key.
- **A material hook compiles on the page thread in a browser** and stalls it. Cooked products are prepared there too.
- **An iPhone uses uncompressed volumes.** No encoding for it is built.
- **Engine shaders reload only on a Mac.** Browsers and phones cannot reach the checkout's files, and `thrum-app`
  watches them on no other system (`thrum-app/build.rs`).
- **Nothing streams.** Every product the scene names stays on the GPU for as long as the scene does.
