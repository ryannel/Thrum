# Light baking: lightmaps made outside the game

Light that never changes can be worked out ahead of time and read back cheaply. `crates/thrum-lightbake` does that part: it
takes a scene, runs a slow path tracer in another process, and writes **lightmaps**, textures that hold the light arriving at
each point of a surface.

**Nothing uses it yet.** No renderer code reads a lightmap, no command starts a bake and no crate depends on this one. Live
light is Thrum's default ([LIGHTING](../LIGHTING/DESIGN.md)). A bake is an optional saving for a scene that has been measured.

**A bake may never slow anybody down.** Editing, running, cooking, capturing and playing must not wait for one. Most of the
design follows from that. Paths are inside `crates/thrum-lightbake/src/`.

## The shape

| Part | What it does | Where |
|---|---|---|
| `BakeService` | Requests, reads, cancels and activates bakes. No call waits for a bake | `job.rs` |
| The worker | A separate program, `thrum-lightbake-worker`, that a small supervisor process starts and watches | `worker.rs`, `process.rs` |
| The snapshot | A copy by content hash of everything the bake reads | `snapshot.rs` |
| `CoverageRecord` | Says which light on which surface the bake holds, and why the rest was left out | `eligibility.rs`, `coverage.rs` |
| The path tracer | Finds direct and bounced light at a point | `geometry.rs`, `transport.rs` |
| `LightmapProduct` | The finished texture with its smaller versions, in the `THRLMP01` format | `lightmap.rs` |

A bake runs like this:

1. `request` copies the inputs and names the copy by its hash, the **lighting revision**. It starts the supervisor and returns
   a `JobRef`.
2. The worker checks the copy, builds its ray structures once, and traces a bounded number of texels at a time.
3. Between pieces of work it stops if the job was cancelled or replaced, and waits while any foreground signal is raised.
4. It removes noise, builds the smaller versions, and publishes the result with one atomic rename.
5. `activate` hands over the result only if its revision is the scene's current one.

Everything lives in files in a **bake store** of its own. The service, supervisor and worker share no lock and no pipe.
`thrum-cook` owns the layout of lightmap coordinates (`crates/thrum-cook/src/lightmap.rs`), which a bake takes as input.

## Decisions that bind

**The baker is another process.** On a thread in the tool or the game it would share their locks, memory and faults. It runs
at the lowest priority the system has.

**Status is read once and never waited for.** Even a short timeout in a save or a reload would be felt. A caller that exits
leaves the worker running.

**The bake store is never inside the cook store.** `BakeConfig` refuses a folder that holds a cook store's files, so a bake can
never hold the cook's lock.

**One bake runs for a scene and one waits.** A newer request replaces the one that waits, and stops the one that runs. Otherwise
a burst of saves would queue work nobody wants. A stale result is refused when it is published and again when it is activated.

**Only what a scene declares fixed may be baked.** Something that stood still for a frame is not fixed, and a closed door can
open. An unknown counts as changing. A lamp, a surface or anything the light passes on its way can each rule a term out, and the
record gives the reason. Highlights and reflections are never baked, because they depend on the viewer.

There are three modes, and the default covers nothing. `Hybrid` holds bounced light only. `Baked` holds direct light too, if the
scene says that is safe. **A renderer that reads a bake must follow the record:** read a covered term from the bake and leave it
out of the live light, or the same light counts twice.

**A lightmap keeps direction.** Each texel holds four numbers a colour channel (first-order spherical harmonics), so a normal
map still shades. A plain colour would look flat.

**Light is counted only by aiming at sources.** A bounced ray that happens to hit a glowing panel adds nothing. Counting both
ways would add the panel twice.

**Charts never read each other.** Noise removal, padding and the smaller versions all stay inside one chart, or light bleeds
between surfaces that only sit side by side in the texture. Noise removal fits a plane to nearby texels. A plain average
leaned inwards at each chart's edge and left a seam where two charts meet. Texels near an edge get extra rays, because the fit
leans on them.

## Rules

- No crate may depend on `thrum-lightbake`. `.config/architecture.toml` names it in no package's list.
- `cancel` asks the worker to stop. The supervisor kills it if it does not (`CANCEL_ESCALATION_GRACE` in `worker.rs`).
- A job has a limit on its scratch space and fails when it reaches it. The next request removes old scratch.
- Missing geometry fails the bake. A dark patch would look like a real shadow.
- `tests/fixtures/light-baking/reference-room.json` holds the light of each lamp at fixed points in a small room. `tests/room.rs`
  works it out again and compares. Use it to check any renderer that mixes live and baked light.
- **Only the owner may let bakes start by themselves.** Saving, cooking, testing and exporting start none.

## Known limits

- There are no baked probes, so a moving thing could not take light from a bake.
- Every bake is a whole bake. Nothing works out which parts an edit can reach.
- `request` reads, hashes and copies every input on the caller's thread before it returns. Call it off the frame and save paths.
- The foreground signals are files that somebody has to raise and clear. No tool raises them yet.
- `WorkerMode` mixes the real bake with modes that crash or stall on purpose for the tests.
