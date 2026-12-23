# Content loop: edited meshes, textures and volumes appear in the running game without a stall

13 November 2026. [done-when file](DONE.json) · [module list](../ARCHITECTURE.md) ·
[the brief](../VISION.md). C05, C06, C07 and C12 in [CONTRACTS](../../design/CONTRACTS.md),
[the G5 decision](../../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md),
[the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md) and
[the port decision](../../design/decisions/SEA-AND-CLOUD-PORT.md) govern.

## The request

The owner's words weren't passed on; this design answers the lead's planning task of 13 November 2026, word for
word:

> Plan the CONTENT-LOOP module (row 12 in docs/plans/ARCHITECTURE.md: edited meshes, textures and volumes appear
> in the running game without a stall; needs APPLE-PRESENTATION WP2). Write its design, work packages and done-when
> file so WP1 is buildable as soon as APPLE-PRESENTATION WP2 passes review. SEA, CLOUDS and RENDER-2D depend on it;
> account for what they will need from it.

What the module is for comes from [the brief](../VISION.md):

- Decision 1, the V1 exit, asks for "cooked meshes/textures" and "hot reload".
- Gate G5 reads: "Stat cache, BLAKE3 CAS, aligned mmap products, glTF meshlets, KTX2 ASTC and BC7, atomic
  manifest, watcher and dev server. Keep only the runtime validation the game needs; shipping never links
  authoring. Prove visible asset edits without GPU stalls."
- Decision 3: numeric performance figures are baselines, not gates.
- Decision 6: sea and clouds are finished as Thrum modules and are not part of the exit.

[The port decision](../../design/decisions/SEA-AND-CLOUD-PORT.md) adds the track 2 condition: G5 cooks baked 3D
volumes as content-addressed products, and "placement, product identity and history invalidation are explicit
inputs". The module list's interface rules add two more: cooked meshes reach entities as mesh rows, and `SEA`,
`CLOUDS` and later `RENDER-2D` take cooked products from this module.

WP4 answers the lead's task of 16 November 2026, about `thrum-cook`'s
`the_watcher_publishes_an_edited_source`, which was failing the full check on a busy machine:

> Find whether it is a real defect in the cooker's watcher or a timing-dependent test, and get it fixed fast: a
> fix that lands as its own small commit on main, whether you make it yourself (if it is test-only and small) or
> as the first item of the owning module. A test that only passes on an idle machine is a defect here, because
> the fleet keeps the machine busy. Do not weaken what the test proves.

It is a defect in the watcher ([diagnosis](../../../.orchestrate/evidence/CONTENT-LOOP/WP4-diagnosis.md)), so it is this
module's next work package, and the test stays as it is.

This design reconciles the code on main; it is not a blind study. Read for it: `thrum-asset`, `thrum-cook`,
`thrum-asset-gpu` (`lib.rs`, `load.rs`, `staging.rs`), `thrum-render`'s `contribution.rs`, `synthetic.rs` and
`synthetic/{mesh_arena,mesh_route,camera_culling}.rs`, `runtime.rs`, `examples/v1-game/src/cooked.rs`, the G5
decision and [its evidence](../../../.orchestrate/evidence/integration/G5-CONTENT-ADDRESSED-LOOP-2026-11-06.md), the designs of
`CULLING`, `EFFECT-GRAPH` and `APPLE-PRESENTATION`, the `SEA` and `CLOUDS` briefs, and the Broadsides cloud
asset contract (`notes/clouds/ASSET-CONTRACT.md` at `b4d8250e6`, read only).

## Purpose and scope

A creator saves a source file and the running game shows the new product, and no frame is late because of it.
Shipping builds map the same products and never link the cooker.

**What exists.** The loop is built and runs in the V1 game on the Mac and in Chrome. The
[G5 decision](../../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md) stays the reference for the mechanisms it
describes; where it and this design disagree, this design wins, and WP3 brings its status lines up to date.

- `thrum-asset` (shipping): the store layout, `HEAD`, the manifest, mapped mesh and KTX2 views, validation, and
  the dev-server client for targets that cannot map a store.
- `thrum-cook` (authoring only): stat cache, action cache, mesh, texture and volume cookers, atomic publication,
  watcher, dev server.
- `thrum-asset-gpu` (shipping): **residency**. One loader follows `HEAD`, plans a publication as bounded copies,
  fills a ring of at most four staging chunks off the render thread, and the render thread records at most one
  budget of copies per frame inside the scene's own graph. A set becomes drawable in the submitted frame that
  records its last copy. It draws **placements**: cooked meshes culled per meshlet (or one full-range draw where
  the device lacks indirect execution) with the scene's own lighting, and one diagnostic volume.

**Commissioned.**

1. **Leases** (WP1): another engine module is lent resident cooked textures and volumes to sample in its own
   passes, with identity and a change signal. The staging failure path gets its missing test.
2. **Cooked mesh rows** (WP2): the instance field's entities draw meshes read from cooked products, and an edit
   replaces a row's geometry while the game runs.
3. **The close of G5** (WP3): the edits proved in the running valley on the Mac and in Chrome under
   reconstruction, the gate's clauses checked one at a time, current maturity rows, and the closing review.
4. **The drawn publication's identity** (WP6, added 26 November 2026 for `SHOWCASE` WP7): residency reports
   the manifest hash of the publication it is drawing beside the generation, so a game can say which content
   its frames showed.
5. **Base colour on a cooked mesh row** (WP9): the row can name one opaque base-colour product. The
   renderer samples it through the row's UVs in the frame that publishes its geometry.

**Not built.** CAS garbage collection and reader leases; layered EAC volumes; any iPhone volume encoding (owed,
see [open questions](#open-questions)); parameter files as a product kind; sprite-sheet and font products (track
3 adds them when it starts); further texture channels on entity rows; a
mesh-shader meshlet path; source admission, and with it a boundary for an external save and build provenance in
the manifest (both wait for T1; see [what a publication promises](#what-a-publication-promises-wp3)); a browser
client that verifies and stages off the page's thread. None of these is needed by the exit or by the first sea or cloud
frame.

**Consumers.** The V1 game and `SHOWCASE` (placements and mesh rows), `CREATOR`'s sky kit (placements), `SEA` (a
foam texture), `CLOUDS` (density volumes), `RENDER-2D` and `GAME-UI` after V1 (sheet pages and fonts).

## What a creator and a consumer must get

| Cue | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **C1 An edit appears.** Saving a source changes the running game | glTF meshes with separate buffers, PNG and JPEG textures, `TVOL` volumes; drawn as a placement, as an entity's mesh row, or through a lease; a mapped store on the Mac and a fetched one in Chrome | A reload that restarts the scene or re-uploads everything. Rejected by uploaded bytes that equal the changed products, unchanged textures kept by identity, and no pipeline or graph creation |
| **C2 Nothing stalls.** No frame is late because of a first load or an edit | On the Mac, any product the device admits (a 149 MiB 512³ volume is on record), several consumers loading at once, frames in flight. In Chrome, products of the size the exit scene and the cloud library use | An offscreen proof that hides a stall in the game. Rejected by per-frame copy bytes asserted in the game, staging held to its bound, and the game's own frame records across edit windows |
| **C3 It appears whole.** One frame shows the old content and the next the new, through every reader at once | Every product kind; a product read through one path or through several (a mesh that is placed and is an entity's row, a texture on a placement and in a lease); a discarded frame at the switch; reconstruction on | A half-uploaded texture, a mesh drawn with new indices over old vertices, a mesh new where it is placed and old on the entities, or a ghost of the old content under TAAU. Rejected by frames compared with all-old and all-new references, and by an inspected sequence |
| **C4 A bad save is harmless.** The last good content stays on screen and the reason is named | Every save the cooker or the runtime can tell is bad: a source that does not parse, a truncated file, a glTF whose buffer is missing or too short, a file changed while it cooks, a product the device cannot hold, a failed upload, a name the manifest lacks. An incomplete save that still validates is outside this range and is shown | An error that blanks the scene or repeats forever. Rejected by tests that inject each failure |
| **C5 It survives the lifecycle.** Resize, capture frames and a replaced device | With an upload in flight | A view from the old device. Rejected by generation checks and equal output after restaging |
| **C6 Other modules use products.** A sea or cloud pass samples a cooked texture or volume | Twelve 128³ volumes and a texture at once; an edit to one | A consumer with its own loader, or one that sees a product before its upload is committed. Rejected by the commit rule's test and a question on the code |
| **C7 Shipping excludes authoring.** | Every shipping package | A clean dependency graph over a dirty binary. Rejected by the symbol scan with its positive control |

The bar for C1 to C3 is live reimport in Unreal Engine or Unity, without their hitch, at the smoothness of
streaming in a shipped open-world game such as Marvel's Spider-Man 2. It is judged in words, in the running game.

## Research and selection

- **Amortised uploads are current practice, counted in items or bytes.** Unreal caps texture streaming per frame
  (`r.Streaming.MaxNumTexturesToStreamPerFrame`, `r.Streaming.AmortizeCPUToGPUCopy`) and virtual-texture page
  uploads per frame (`r.VT.MaxUploadsPerFrame`); reports of hitches there are about uploads that escape those
  caps ([Epic forum, 2025](https://forums.unrealengine.com/t/how-to-setup-asynchronous-streaming-and-buffer-pool-to-avoid-frame-drop/2724861)).
  Thrum's belt is the same idea with a byte budget and a bounded staging ring, so it stays.
- **Persistent resources are owned outside a pass and lent to it.** Unreal's
  [RDG](https://dev.epicgames.com/documentation/en-us/unreal-engine/render-dependency-graph-in-unreal-engine)
  registers external textures for exactly this. A lease is that shape: residency owns the texture, the consumer
  binds a view.
- **Meshes packed into shared buffers are replaced in place, and only what changed is rebuilt.** Bevy's mesh
  allocator packs meshes into slabs, defers a new mesh's copy until its final place is known, and tells
  dependants which meshes moved when a slab grows
  ([`allocator.rs`](https://docs.rs/crate/bevy_render/0.17.3/source/src/mesh/allocator.rs)). Thrum's arena is one
  such slab, so row replacement follows it and adds the tentative-frame rule Bevy does not need.
- **A changed asset is swapped for all its users at one point, after it is prepared.** Unreal's reimport tears
  down and recreates the render state of every component that uses a mesh under one scope
  ([`FStaticMeshComponentRecreateRenderStateContext`](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/FStaticMeshComponentRecreateRend-)),
  and pays a hitch for it. Bevy moves changed assets to the renderer at one extraction point per frame and holds
  back what exceeds a byte budget until a later frame
  ([`render_asset`](https://docs.rs/bevy_render/0.18.1/bevy_render/render_asset/index.html)). Thrum prepares
  under its budgets first and then switches every reader in one frame, which is C05's rule for a preview.
- **Compressed 3D textures are available in Chrome.** BC and ASTC sliced-3D features shipped in Chrome 139
  ([release notes](https://developer.chrome.com/blog/new-in-webgpu-139)), with the fallback order ASTC, BC,
  uncompressed. Residency already selects by the capability record, so Chrome draws BC4 volumes where the record
  allows and R8 otherwise.
- **A watcher that must not miss a change scans as well as listens.** Operating systems deliver change
  notices for speed, not as a ledger: macOS, Linux and Windows can each drop them under load, and on this Mac
  the loss came with no notice of it. Tools that must converge pair the notices with a scan of their own:
  [Mutagen](https://mutagen.io/documentation/synchronization/watching/) polls beside its native watches, and
  [Meteor's safe watcher](https://codeclimate.com/github/meteor/meteor/tools/fs/safe-watcher.ts/source) keeps a
  polling safety net under them. kqueue would avoid `fseventsd` but holds a descriptor open for every watched
  file and directory. WP4 keeps the notices as the fast path and adds the scan.
- **What would change the selection.** If a consumer's cost account needs many volumes in one pass and the
  portable limit of 16 sampled textures per stage binds, the answer is a cook-time atlas (one volume product), not
  a different lease. If Chrome loses frames on products of showcase size, the dev-server client moves its
  verification and staging off the page's thread, designed here first.

## Mechanisms

### Leases (WP1)

A **lease** is a named request, by an engine module, for a set of cooked 2D textures and volumes. The scene's
residency makes them resident and lends them as read-only texture views. Its names are fixed when residency is
configured, as placements are.

1. **One residency uploads.** Leases and placements share the loader, the staging ring and the per-frame byte
   budget. A consumer never opens the store, starts a loader or records an upload.
2. **Commit before lend.** A lease's set is offered only after the frame that recorded its last copy was
   submitted. Consumers bind it from the next frame. So no order is needed between contributions inside a frame,
   and a discarded frame cannot expose a half-uploaded product. The cost is one frame of latency, which
   placements share when a scene has a lease.
3. **Whole sets, with every other reader.** A lease's products switch together, in the frame the scene's
   placements and rows switch, under [one publication, one switch](#one-publication-one-switch-wp1-wp2). That
   section also says what supersedes a publication and what refuses one.
4. **Identity.** Each lent product carries its manifest name, content hash, profile, format, dimension, extent
   and mip count. A product whose hash did not change keeps its texture and view across generations and is not
   uploaded again.
5. **The change signal is a comparison, not an event.** Each lent product carries a serial that moves when its
   view does. The consumer records the serials a frame used when that frame is submitted and advances history
   (`submitted(true)`); a product whose offered serial differs from the recorded one has changed. So a change
   cannot be lost: when the first frame that used the new view is discarded, or is a capture that does not advance
   history, the next frame still sees the difference. The consumer treats the change as pending in every frame it
   records until one that used the new view is submitted and advances history, and not after. This is the
   contribution seam's commit rule applied to the consumer, and residency keeps no state per consumer. What the
   change means is the consumer's: it applies the history invalidation it declared (none, its own history, or
   the view's reconstruction history) and writes reactive coverage under
   [the temporal contribution](../APPLE-PRESENTATION/DESIGN.md#seams-for-thrum-core-proposals).
6. **A stable binding shape.** For one kind, every profile samples as filterable float with the same view
   dimension (R8 and BC4 volumes; RGBA8, BC7 and ASTC textures). A swap or a different profile needs a new bind
   group and never a new pipeline or layout.
7. **Lifetime.** Views belong to a device generation. On a new generation the lease is empty until the same
   generation of content is staged again; the consumer drops its old views in `rebuild`. An old texture lives
   until its last holder lets go, so the overlap is old plus new for the changed products only.
8. **Absent is a state.** Before the first set is resident and after device loss the lease says so, and the
   consumer draws without it.
9. **Placement is not in the product.** A product is texels or voxels. Transform, physical extent, extinction
   scale and every other meaning are the consumer's inputs, from the game.
10. **CPU readers** read the portable product through `thrum-asset`. It is always cooked, and its level bytes
    are the decoded data. A CPU reader takes the product the lease names, by its content hash, and never
    whatever `HEAD` names, so it changes in the frame the lease does.

### Cooked mesh rows (WP2)

[The entity-visibility interface](../ARCHITECTURE.md#interfaces) says an entity draws a whole mesh row from the
scene's mesh selection. Today those rows are authored in code and "changing a slot's mesh means preparing again".

- **Rows from products.** Residency converts a cooked mesh product to the route's vertex format off the render
  thread and gives the game the geometry for the scene's selection. Positions, UVs and indices are copied
  exactly; normals are the product's decoded normals. The conversion applies the arena's own admission (finite
  data, indices in range, the coordinate limit, capacity), so a product the arena would refuse never reaches it.
- **The same rows either way.** Preparation takes rows from the store's current generation; later publications
  replace them live. A live-edited scene draws exactly what a scene prepared fresh from the edited store draws.
  That equality, byte for byte in Direct, Frustum and Occlusion, is the oracle.
- **A row keeps its identity.** The row's number, each slot's choice and bucket membership stay fixed across edits to geometry or base colour.
  A geometry edit updates the row's vertices, index range, base vertex and bounds.
- **Write, then switch.** The new geometry is written into arena space no drawn row uses, at most a fixed number
  of bytes per frame. The write is the row's part of preparing a publication, and the route reports it done once
  the frame carrying its last bytes is submitted. The row does not switch then. It switches in the publication's
  switch frame, with every other row, the placements and the leases
  ([one publication, one switch](#one-publication-one-switch-wp1-wp2)). That frame records the switch of every
  reader of the row: the forward draw ranges, the compaction's mesh table (range and bounds), the depth prepass,
  and the Sun casters' draws and fits. No frame mixes old and new.
- **The switch is tentative, like every recording.** It commits when its frame is submitted. A discarded switch
  frame commits nothing, and the next frame records the switch again. A buffer write queued by a discarded frame
  still reaches the device with the next submission, so a table written for a switch that did not commit must
  never be drawn with the old ranges; the frame after a discarded switch frame is the test of that.
- **No switch overtakes a recorded frame.** The arena write, the switch and the retirement all go through the
  frame host, and the host's encoded-frame token borrows it exclusively until the frame is submitted or dropped
  ([`runtime/tokens.rs`](../../../crates/thrum-render/src/runtime/tokens.rs),
  [EFFECT-GRAPH](../EFFECT-GRAPH/DESIGN.md)'s rule that recording is tentative). When a switch is recorded, every
  earlier frame has been submitted or dropped. A frame encoded before a switch and submitted after it cannot
  occur, so nothing fences it and no test builds it. Allowing it would be a change to the host contract, made in
  `EFFECT-GRAPH`'s design first.
- **Retired space.** The old geometry's arena space is retired when the switch frame is submitted and reused only
  after that. Frames submitted earlier are safe by queue order. A replacement whose publication is superseded or
  refused gives back its own space, never the space the drawn row still reads.
- **History.** The first frame that advances history, at the switch or after it, carries the frame's
  history-reset flag; a capture frame that commits the switch does not use it up. The instance path keys history
  by slot, with no per-mesh marker, and an edit is an authoring event, so one reset of reconstruction is accepted.
- **Refusal.** A replacement the arena refuses, or a broken source, leaves the old row drawing with the reason
  recorded. An arena refusal refuses its whole publication, for every reader.
- **The retained scene follows.** Resize and device replacement prepare from the newest committed rows.
- **Nothing is compiled.** An edit may create buffers and bind groups, as placements do today. It never creates a
  pipeline or compiles a graph.

The arena, its rows and the route belong to `CULLING`. By
[the seam ruling](../ARCHITECTURE.md#interfaces), this module's builder adds row replacement to them after
`CULLING:WP3` is Done, and the route's bounded write is its own, beside residency's belt. The route allows 64
buckets, three per selected mesh, so a scene selects at most 21 distinct meshes; `SHOWCASE` sizes its entity
meshes inside that.

### Base colour on a cooked mesh row (WP9)

The game can associate a cooked mesh row with one named opaque, mipmapped 2D base-colour product.
The association applies to every slot drawing that row. The slot still selects its tint from the scene's
material table. Residency resolves the name from the mesh's manifest using the device's existing texture
profile selection and portable fallback. Both the mapped store and the fetched generation use this seam.

In both the main forward draw and the secondary opaque draw, each (mesh row, pipeline class) bucket
selects its prepared material bind group from the publication chosen for that frame.
For a bound row its base view is the cooked sRGB texture seen as a one-layer array. The existing surface
shader samples layer zero at the mesh UV with linear filtering within and between mips, as on a cooked
placement. It applies the scene's existing mip bias and combines decoded linear
colour with the slot's base factor. The other channels use their typed defaults. An unbound bucket selects
the ordinary default group, including when it follows a textured bucket. Scenes without bindings retain
their ordinary draws and exact output. This fits the existing sampled-texture limit and layer-zero admission.
The graph accounts for the bound resource. There is one prepared binding per distinct view and material
table it uses, shared across slots. No extra pass, draw, per-slot upload or steady-frame allocation is needed.

A row's texture joins its geometry in the [publication](#one-publication-one-switch-wp1-wp2). Residency
stages changed texels under the existing copy budget, reuses unchanged products and retains the old view
through its last submitted use. Geometry, view and drawn manifest hash/generation switch on the same
submission, including a texture-only edit. During initial load the game may show its loading scene until
the complete publication is ready. A discarded switch retries. A missing or inadmissible requested texture
refuses the whole candidate. A changed binding uses the existing row history reset.
This is a render-side reader of residency's decision. The game wires
the reader without introducing an asset or cooker dependency into the renderer.

Device preparation snapshots the route's committed geometry together with the row's base-colour name
and residency's drawn manifest hash and generation. Residency resolves the named product from that
manifest for the replacement device's texture profile and stages its texels under the existing budget.
The row reader prepares the binding on that device. Before installing the candidate,
the frame host checks its snapshot identity against the active committed publication along with the
existing reader and geometry checks. A texture-only commit between snapshot and takeover makes the candidate
stale. Refusal leaves the active host drawing the committed pattern. A fresh candidate may show the
loading scene while staging. Its first submitted frame showing the row uses the restored binding and
reports the publication it drew.

The [shared-files ruling](../ARCHITECTURE.md#row-base-colour) assigns this change. Prove it with a small
row with varying UVs beside an unbound row. With the geometry fixed, switch between two distinguishable
patterns. Compare the bound surface in the main and secondary opaque targets at matching camera, extent
and lighting before the edit and on its submitted switch frame, using the secondary view's stored-step
allowance. Check each against the expected pattern. Prepare a replacement on the first pattern, commit
the second, and attempt takeover. Read the bound pixels and drawn hash and generation on the active host
after refusal and on the first submitted frame showing the row after a fresh takeover. Both must match
the second pattern and publication. Through a coupled mesh and texture edit, compare submitted frames
with fresh all-old and all-new draws and their drawn identities, including the retry after a discarded
switch. A refused texture preserves the last committed pair. SHOWCASE supplies the production art and
the three-target route proofs.

### Placement detail normals (WP11)

A game may associate a cooked mesh **placement** with a named detail normal texture. Resolve it alongside the mesh and base colour in the placement set's publication. The existing linear-image cooker produces mipmapped 2D textures for the device profile and portable fallback. The source encodes tangent-space directions in linear RGB, positive green along the chart's positive V and positive Z out of the surface. The builder can bake a licensed height or scan source to that representation at authoring time. Record the source, physical scale and resolved content hashes with the witness.

Use the placement material's existing normal texture slot and expose whether detail was requested to COOKED-DRAW WP2. The slot on an unbound placement retains its existing default. Reuse resident textures by product hash across tiles and mesh levels. The mapped and fetched sources resolve, validate and stage detail under the placement set's existing budget. Placement detail requires every mip level from the base extent through 1×1. Refuse the whole candidate if the requested product is missing, has the wrong kind or transfer function, or has an incomplete chain. For example, if a save changes base colour and supplies an otherwise valid linear 8×8 detail texture with only its base level, the loader keeps drawing the previous publication, including its base colour. A valid detail-only edit follows the same submitted switch, retry on discard and resource lifetime as base colour. Count the distinct resident and staging bytes so the route can reconcile its cost. Entity rows and the racer's streaming policy have separate deliveries.

### One publication, one switch (WP1, WP2)

A **publication** is one generation of the store as residency resolves it for the scene: every product that
differs from what a reader shows, for every reader the scene has. There are three kinds of reader: the placement
set (the cooked meshes and the diagnostic volume residency draws, with their textures), each lease, and each
cooked mesh row, including its optional base colour under WP9. This is the "entire affected presentation closure" of C05's
qualified visual preview. The rules below are that clause as this module builds it: prepare the replacements, publish at extraction, change no
gameplay. WP1 builds them for placements and leases, and WP2 adds rows as a third reader.

1. **One owner.** Residency owns the publication: what it contains and whether it is preparing, ready or shown.
   The route's row writes are part of its preparation and report to it. No reader decides alone when to show new
   content. `thrum-render` gains no dependency on `thrum-asset-gpu`; the game connects the two, as it connects
   residency's other handles.
2. **Prepare without showing.** Each reader's replacement is made resident beside what is drawn, under the
   bounds it already has: residency's copies under the upload budget, a row's geometry under the route's bound.
   No frame reads prepared content.
3. **Ready is the slowest reader.** A placement set can be shown in the frame that records its last copy, because
   copies come before draws in a frame. A lease can be shown once that frame is submitted. A row can be switched
   once the frame carrying its last write is submitted. A publication is ready when every reader the scene has
   can show it. So in a scene with a lease or a cooked row it becomes ready at a submit, and the earlier readers
   wait for the slowest: placements one frame for a lease, and every reader as many frames as the longest row
   write takes. In a scene with only placements nothing changes from today.
4. **One switch frame.** In a scene with a lease or a cooked row, from the submit that makes a publication
   ready, every frame the host records shows it through every reader: placements draw the new set, leases offer
   it, and each changed row's readers switch. Which generation a frame shows is fixed before the frame is
   extracted, so every reader takes the same answer whatever the order of contributions in the frame.
5. **Tentative, like every recording.** The switch commits for every reader when its frame is submitted, a
   capture frame included, and the old content is retired then. A discarded switch frame commits nothing for any
   reader, and the next frame records the same switch.
6. **Newest wins until ready.** A publication superseded while it prepares is abandoned for every reader:
   nothing of it is shown, and its staging and arena space are given back. A ready publication is not superseded.
   It switches in the next submitted frame, and the newer one prepares after it. This is what lets rule 4 hold
   without an order between contributions. With only placements, residency keeps today's rule: the newest wins
   until the frame that draws the set is submitted.
7. **Refused whole.** When the running game cannot take one reader's part (a product the manifest lacks, an
   invalid one, one the device cannot hold, a failed upload, a row the arena refuses), the publication is refused
   for every reader. All of them keep the last good generation, and the record names the product, the reader and
   the reason. The store's manifest has still moved; what stays is residency's last good resident generation.
   [FAUNA WP1](../FAUNA/DESIGN.md#from-cooked-clip-to-draw) applies this rule when a replacement skin matches
   its skeleton binding but a vertex influence falls outside the joint palette.
   Each later publication is tried the same way, so once the cause is fixed everything saved since appears in one
   switch. A fault the cooker detects never gets this far: the manifest keeps that asset's previous product and
   the rest of the save publishes.
8. **First load, resize and a new device.** A reader with nothing resident shows nothing: no placements, an
   absent lease. That is loading, not two versions of a product. Rows are prepared with the scene, from one
   generation; when the first publication on a device is of another generation, it carries the row replacements
   and switches once. A resize or a device replacement that discards prepared content sends the publication back
   to preparing.

The cost is latency, never a frame's time: with a lease attached a texture edit shows one frame later than it
does today, and a mesh that entities draw holds its publication for the frames its row write takes. The switch
frame itself records no copy and no row write.

### Failure (WP1)

A staging chunk that cannot be filled frees its slot, records the error once, and the render thread drops the
pending set; the drawn and lent sets stay. wgpu cannot be made to fail a mapped range on demand, which is why
this path has no test. WP1 adds a fault probe, compiled only on request as `draw-probe` is, at the point where a
chunk is mapped or written, so the production branch is the code that runs.

### The sweep (WP4)

**The defect.** `watch` re-reads a source only when a change notice names it. On 16 November macOS left saves
unreported on this Mac, with no notice of loss, and those saves were never cooked: 12 of 240 runs of the test's
steps missed its ten seconds, and 8 of those 12 were still unreported after 60
([diagnosis](../../../.orchestrate/evidence/CONTENT-LOOP/WP4-diagnosis.md)). The watcher has to reach every save by itself.

**One loop, two ways to learn of a save.** The loop that `thrum-cook watch` runs starts a cook cycle for either
of two reasons.

1. **A notice**, as today. A batch closes after 8 ms of quiet, 250 ms at most, and the cycle re-reads only the
   paths the batch names, or the whole tree when a notice says events were dropped. On a healthy machine every
   edit arrives this way, as fast as before.
2. **A sweep**, which is new. On its own clock the watcher scans the whole source tree through the stat cache:
   it stats every file, hashes only those whose stamp changed, and drops those that are gone. Notices never
   postpone a sweep, so a stream of them for other files cannot starve it. What a sweep finds goes through the
   same cook cycle and the same publication as a batch of notices.

A save is therefore published within about two sweep intervals of its last write, plus the cook, whether or not
the machine ever reports it. Both ways end at the same store: once saves have settled, `HEAD` names what a fresh
cook of the sources publishes.

**A sweep waits for a save to settle.** A notice normally arrives when a writer closes its file; a sweep can
arrive in the middle of a write. So a sweep leaves a file whose modification time is less than 250 ms old, the
notice path's own batch limit, for the next sweep. A file whose stamp changes while it is hashed is already left
for the next scan, and a sweep is now that scan. A modification time ahead of the clock holds nothing back. A
one-shot `cook` and the watcher's first cook read every file at once, as they do today. A writer that pauses
longer than 250 ms inside one save is the case [a save has no boundary](#what-a-publication-promises-wp3) names.

**An idle sweep leaves no trace.** A sweep that finds no change writes nothing to the store (no `HEAD`, no
product, no stat-cache file) and does not call the cycle callback, which is where `thrum-cook watch` prints.
The lines the command prints for a cycle that did something keep their form: `scripts/check_v1_browser.mjs` and
`scripts/run_v1_showcase.py` read `serving http://…` and `generation N` from them.

**What a sweep costs.** A warm scan of 10,000 unchanged files took 27 ms on this Mac
([G5 evidence](../../../.orchestrate/evidence/integration/G5-CONTENT-ADDRESSED-LOOP-2026-11-06.md)), and the valley's source is
a few dozen files. The wait before the next sweep is the larger of a floor and a fixed multiple of the time the
last sweep took, so sweeping takes a set share of the time at most, however large the tree. The diagnosis ran a
500 ms floor and missed nothing in 240 runs while notices were being lost. The builder sets the two constants
and records the sweep's time at 1,000 and 10,000 files. They are baselines, not gates (brief decision 3).

**Proved without the machine's help.** WP4's new tests replace the notice source or switch the sweep off,
through one seam the builder chooses, and nothing else differs from the loop the command runs. With a notice
source that never reports, every save still publishes. With the sweep off, a notice still publishes at once.
The settle rule is tested with times the test supplies. None of these waits on macOS, so none depends on the
machine's load. `the_watcher_publishes_an_edited_source` stays word for word, on real notices and its
ten-second deadline, and with the sweep under it the test holds whether or not a notice arrives. It cannot show
the fix by itself, however often it runs: the loss comes in episodes, and 100 runs in a row of the loop on main
passed between two of them. WP4.1 is the proof.

**Set aside.** A longer deadline in the test: most missed saves were still unreported after 60 seconds, and the
store would stay wrong for a creator. Polling alone: it gives up the notice path's speed on a healthy machine.
Restarting `fseventsd`: it probably helps on this Mac, needs an administrator, and leaves the watcher wrong on
the next machine that drops a notice.

### What a publication promises (WP3)

G5 publications are **previews**: the watcher cooks working files, not an admitted source revision. Three
promises hold for every publication and one does not. The items claim only the first three.

**Held: presentation only.** Nothing in simulation, collision, navigation or region activation reads a G5 preview
product. Streamed gameplay uses a separately admitted immutable root. This is the reading of C05's "Filesystem watcher
events cannot activate a partly written external change set" that
[the G5 decision](../../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md#contract-questions-recorded-reversible-option-taken)
put in force, and it stays in force.

**Held: a bad save keeps the last good content.** Every case in C4's range leaves the last good content drawn
and lent, with the reason recorded. Where the cooker finds the fault, the asset's previous product stays in the
manifest. Where the running game finds it (a device refusal, a failed upload, a missing name, an arena refusal),
the manifest has moved and residency keeps its last good resident generation
([rule 7](#one-publication-one-switch-wp1-wp2)).

**Held: one switch for every reader.** A publication's products change through placements, leases and mesh rows
in the same submitted frame ([one publication, one switch](#one-publication-one-switch-wp1-wp2)). This is the
reader half of C05's qualified visual preview, met as the contract words it, and C05 is not changed. It concerns
cooked products only, so it holds whether or not their sources were admitted.

**Not held: a save has no boundary.** The watcher closes a batch after 8 ms of quiet, 250 ms at most, and neither
it nor the cooker knows where an external save ends. An incomplete save that still validates is cooked and shown:
a changed glTF over its old buffer when the accessors still fit, or a file an editor rewrites in place and pauses
on. The creator sees that intermediate content, whole in C3's sense, until the rest of the save lands. The next
cook then publishes exactly what a fresh cook of the finished sources publishes, because a product is keyed by
the bytes of every input. Refusing such a save needs source admission, which is cooking from T1's captured tree,
and that is not built here. WP4's sweep holds back a file modified in the last 250 ms, which keeps it from making
this worse and does not close it. Readers confined to presentation, an atomic manifest and whole resident sets do not
supply it, and no item claims it.

The limit is an assumption in the plan for the owner to overturn.

### Closing G5 (WP3)

The built evidence is offscreen with no present on the Mac and function-only in Chrome. WP3 runs three edits in
the running valley with reconstruction on, on the Mac and in Chrome, and proves C2 and C3 there: a mesh that is
both placed and an entity's mesh row, a texture that a placement samples and a lease lends, and a leased volume.
Two of the three change a product read through two paths, so the cross-reader switch is judged where the exit
shows it. The game's frame record names the generation each reader showed in that frame, and the edit windows
must never show two. "Without a stall" is judged three ways, none of them a
budget: deterministic bounds asserted in the game (copy bytes per frame, staging peak); the existing tripwires
against their load-class history; and the game's own frame records, edit windows beside steady windows of the
same run. Panel cadence stays with `PLATFORM-RUNTIME-MAC`.

Chrome's edit proof covers valley assets and a twelve-volume cloud library. Verification and staging
share the page thread. Record the first product size that costs a frame to determine whether the
client needs to move work off that thread.

### Check that it can work

- **Lease commit.** The contribution seam already commits a set only in `submitted`, and the encoded-frame token
  allows one unsubmitted frame at a time, so "the last committed set" has one meaning. Lending it adds a reader,
  not a new state.
- **Twelve volumes.** A 128³ R8 volume with mips is 2.3 MiB; twelve are 27 MiB, about four frames at the game's
  8 MiB budget, and 14 MiB as BC4. Staging stays at its 32 MiB bound whatever the set's size.
- **Binding shape.** `R8Unorm` and `Bc4RUnorm` are both filterable float formats, as are the three texture
  profiles, so one layout serves every profile.
- **Row replacement.** Every reader of a row reads data, never pipeline state: `BucketRoute`'s ranges, the mesh
  records, the arena buffers and the caster set are all buffers or CPU tables. Occlusion's proof needs only that
  a mesh lies inside its row's bounds, which admission recomputes. A grown mesh with stale bounds would lose
  pixels, which WP2.2's oracle shows.
- **Frames in flight.** A submitted frame executes before any later write, by queue order. An unsubmitted one
  holds the host, so no write or switch can be recorded behind it. That leaves three orderings to prove, and WP2.3
  proves them: a discarded switch frame, a newer edit that arrives behind a discarded switch frame, and a newer
  edit that supersedes a replacement still being written.
- **One switch.** Each reader's switch only changes which resident data a frame reads: a bind group for
  placements, a view for a lease, ranges and tables for a row. None needs a copy in the switch frame, so one
  frame can make all of them once everything is resident. Readiness changes only in `submitted`, which the host
  calls on every contribution after its own commit (`runtime.rs`), and the host holds one unsubmitted frame at a
  time, so "ready before this frame" has one meaning for every reader. A reader that could show sooner only
  waits; it holds prepared content, which the overlap account below already counts.
- **An incomplete save converges.** The action key hashes every input's bytes, so the cook after the last file
  lands cannot reuse a product of the intermediate state. WP3.7 checks it against a fresh cook.
- **Chrome.** A fetched feed has no loader thread: verification, conversion and staging run on the page's thread
  between frames. That is cheap at showcase sizes (the valley's whole first load is under 3 MiB) and grows with
  size, which is why C2's range in Chrome is narrower than on the Mac.

## The system as it runs

| State | Owner |
|---|---|
| Store, `HEAD`, manifest, product formats, the cooker, watcher and dev server | This module (`thrum-asset`, `thrum-cook`) |
| Resident textures, volumes and placement meshes; the loader, staging ring and upload budget; leases; conversion of mesh products to row geometry | This module (`thrum-asset-gpu`) |
| The publication: which generation each frame shows, through every reader, and whether the next is preparing, ready or refused | This module (`thrum-asset-gpu`) |
| The drawn publication's identity: the generation and manifest hash of the publication whose switch frame was last submitted | This module (`thrum-asset-gpu`), as an observation in `CookedStats`. The game copies it into its own reports and decides nothing from it |
| The mesh arena, rows, buckets and their culling; the bounded row write, its report of done, and the row's switch in the frame the publication names | `CULLING` (`thrum-render`), extended under the seam ruling |
| The contribution list and the tentative-frame protocol | `EFFECT-GRAPH` |
| The view record, motion, reactive target and history acceptance | `APPLE-PRESENTATION` |
| A lease's meaning: placement, extent, optics, the consumer's own history | The consumer (`SEA`, `CLOUDS`) and the game |

**An edit, in order.** The watcher learns of the save, from a notice or from its next
[sweep](#the-sweep-wp4), the stat cache rehashes only that file, the cooker cooks only
the changed asset for each profile, and `HEAD` moves. The loader's next poll maps the new manifest, resolves
every placement, lease and row by name, keeps each product whose hash is unchanged, and plans copies for the
rest. It fills staging chunks off the render thread. Each frame records at most a budget of copies, and a changed
row's geometry goes to the host, which writes it under its own bound. When a submitted frame has carried the
last copy and the last row write, the publication is ready. The next frame draws the new placements, offers the
new set to leases and switches the rows, and the switch commits for all of them when that frame is submitted
([one publication, one switch](#one-publication-one-switch-wp1-wp2)).

## What later modules will ask

| Module | Takes from WP1 to WP3 | Will ask for, not built now |
|---|---|---|
| `CLOUDS` | A lease of density volumes with mips, identity and the change signal; CPU reads of the portable product | A cook-time atlas if its cost account wants one texture; an iPhone encoding |
| `SEA` | A lease of a linear 2D texture for the foam pattern (a `.linear` source) | A single-channel 2D format, if four channels are wasteful |
| `RENDER-2D`, `GAME-UI` | Leases of 2D pages | Sprite-sheet and font product kinds (frames, pivots, glyphs) read through `thrum-asset`, array textures, and a profile preference that keeps pixel art uncompressed |
| `SHOWCASE` | Placements, and cooked mesh rows for its entities | The manifest hash of the publication drawn, beside its generation. Asked on 26 November 2026 and planned as [WP6](#the-drawn-publications-identity-wp6) |
| `CREATOR` | Unchanged placements | The sky kit passes a lease through, when a sea or cloud demo scene needs one |

Each ask becomes a work package here, planned with the module that needs it.

**Held open for cluster level of detail (18 November 2026; nothing to build).** Nanite-class geometry is left
until after V1 ([the decision](../../design/decisions/POST-V1-FOUNDATIONS.md),
[C05](../../design/CONTRACTS.md#c05-assets-streaming-and-retirement--f4-with-w2-v1-and-p7)). Three things this
module already does are promises from now on, so that it can be added later by a cooker change and a new draw
path, with no change to the store, the manifest, residency or publication.

- **Every mesh product carries its meshlets.** The `MLET`, `MLVX`, `MLTR` and `MLBD` sections are written for
  every mesh and every profile, whichever path draws it. No profile, product kind or loader strips them.
- **A row is its product's geometry in its product's order.** The row conversion copies vertices one for one and
  the index list unchanged, as [cooked mesh rows](#cooked-mesh-rows-wp2) says, and a row is held with its product's
  content hash. The index list is in meshlet order, so meshlet `i` of the product is one contiguous index range
  of the row, and the product's meshlet table and bounds describe the row without a second cook. A conversion
  that reorders, welds or re-indexes breaks this and is not made. The row uploads none of those sections: nothing
  reads them there yet.
- **Cluster facts arrive by a cooker bump.** What a hierarchy needs for each meshlet (its own error, its parent
  group's bounds and error, a hierarchy over the groups) is added as a wider `MLBD` element or as new sections,
  under a new `CONTAINER_FORMAT` and `COOKER_VERSION`. The container already refuses a format it does not know
  and an element size it was not built for, and the cooker's version is in every action key, so an old product
  is never read as a new one: it is cooked again. `MeshletBounds` gets no version field and no fields reserved
  for this, and its `reserved` word stays zero until a format change gives it a meaning.

## Shared files and exact baselines

`thrum-asset-gpu` is also edited by `APPLE-PRESENTATION` WP2 (the reactive target in `draw.rs`), which is why WP1
waits for it. WP2 edits `CULLING`'s route files and waits for `CULLING:WP3`. `scripts/check_v1_browser.mjs` is
shared with every module that has a Chrome case; add cases, change none. `thrum-cook` is also edited by
`REVIEW-ENGINE` WP3 to WP5 and, for new product kinds, by `RENDER-2D` WP4 and `GAME-UI` WP2. WP4 keeps to the
watcher, the stat cache, the cook cycle's idle path and `main.rs`.

[The module list](../ARCHITECTURE.md#exact-baselines) says how a change to another module's exact images is
caught. This module must move none: a scene with no lease and no cooked rows compiles to the same passes and
draws the same bytes. WP1 to WP3 each carry the verifier as a claim-time check. WP4 draws nothing and carries none; main's
`exact-images` check covers it. `CULLING`'s relative
comparisons (each mode against its oracle) and `APPLE-PRESENTATION`'s temporal witness, which drives the cooked
volume, belong to those modules and are not loosened.

## Cost account

- **No lease, no cooked rows:** nothing is added to any frame.
- **A steady frame with a lease:** one comparison of a serial per lent product.
- **An upload frame:** at most one budget of GPU copies from residency (8 MiB in the game) and at most the
  route's bound of row bytes, written on the render thread. An earlier render-thread write of 16 MiB cost 1.4 to
  1.9 ms on this Mac, so the row bound is set from that and recorded.
- **Staging:** at most four chunks of one budget, whatever is loading.
- **A switch frame:** bind groups for the changed placements and the row's table writes; no copy.
- **A watching cooker with nothing to do (WP4):** one stat pass over the source tree per sweep, and no write.
  [The sweep](#the-sweep-wp4) says how its interval is set.
- **Latency:** an edit shows when its slowest reader is ready. Recorded per publication as frames from first
  copy to switch.
- **Memory:** live products, plus old and new for a publication's changed products from its first copy until its
  switch commits, plus retired arena space until it is reused. Reported from descriptors; physical residency is
  not measured.
- **The live arena:** two buffers reserved when the scene is prepared, sized from its content
  ([the live arena's reservation](#the-live-arenas-reservation-wp13)).

Recorded as tripwires, never gates: the two G5 benches against their load-class history, with a leased scenario
added; render-thread time on upload frames beside steady frames; and about 25% paired regression on the valley
route with nothing attached.

## Risks

1. **The lease is the wrong shape for a real consumer** (it wants a product before commit, or partial sets).
   Early sign: the `CLOUDS` or `SEA` cost account. The rules above reopen here before anyone builds around them.
2. **Row replacement breaks an exact culling equality.** Early sign: WP2.2 in any mode. The oracle is a fresh
   scene, so there is nothing to tune; stop and diagnose.
3. **Chrome loses frames on an edit.** Early sign: WP3's interval record. The fallback is named under research.
4. **The fault probe tests itself.** A probe that returns an error above the failure branch proves nothing; the
   item asks a reviewer where it sits.
5. **Tripwires on a shared machine flap.** They are judged per load class and catch doublings; a failure is
   investigated, never re-recorded to pass.
6. **A cooked-draw change moves a retained image.** The proof gate refuses it at every landing.
7. **Saves arrive faster than a publication prepares, so each is superseded and nothing shows.** Residency has
   this rule for placements today, and a row write lengthens the window. Early sign: superseded publications
   counted in the game's record during WP3's edits. The answer is to finish the one being prepared before taking
   the next, decided here first.
8. **A creator takes an intermediate preview for the result.** It lasts until the save finishes and is replaced
   without a restart. WP3.9's documentation says so; source admission removes it.
9. **A sweep reads a save that is still being written.** The 250 ms rule covers a writer that keeps writing.
   Early sign: `failed` lines from `thrum-cook watch` for a file that cooks cleanly a moment later.

## Proof and builder handoff

- **Targets.** `mac-metal`, and `chrome-webgpu` through `scripts/check_v1_browser.mjs`, which needs a browser
  launch the Codex sandbox grants per run. `ios-sim` is not a target here: the simulator's cooked function was
  accepted in `COOKED-DRAW` WP1 and nothing in this plan changes its draw path.
- **Capture.** Inspected items use T2 engine capture in `realtime` mode and judge consecutive frames at 1x.
  Frame records for C2 are taken with capture off; the proof records whether a drawable was presented and does
  not depend on it.
- **Fixtures.** Tests cook their own products with `thrum-cook`, as the in-game G5 tests do. The twelve-volume
  fixture is generated. Nothing is lifted from Broadsides: its cloud library waits on the owner's licence.
- **GPU.** Every GPU check holds the `gpu` lock. Scratch goes in `tmp/content-loop-<work-package>/`; selected
  evidence in `.orchestrate/evidence/CONTENT-LOOP/`.
- **WP4.** Proved on the CPU: no GPU lock, no browser launch and no capture. Its checks name tests by words in
  their names, which the plan's note lists.
- **Maturity.** The ledger's G5 row is brought up to date in WP3, with implementation, correctness, visuals and
  device results kept apart.

## Open questions

| Question | Settled by |
|---|---|
| Which encoding serves volumes on iPhone: R8 as today, ASTC sliced 3D where the record allows, or the parked layered EAC draft with its recorded defect? | Owed. Recorded in the ledger at WP3; built when a physical device or `CLOUDS` asks |
| Does `CLOUDS` want separate volumes or one atlas? | Its cost account; an atlas is a cook-time ask here |
| At what product size does Chrome first lose a frame on an edit? | WP3 records it |
| How large may the route's per-frame row write be? | WP2 measures render-thread time and records the bound |

## Builder rules

- A scene with no lease and no cooked rows must compile to the same passes and draw the same bytes. If it does not, stop and fix that first.
- If your change fails an exact test, a baseline or a witness another module owns (`APPLE-TILE`'s baselines, `CULLING`'s equalities, `APPLE-PRESENTATION`'s temporal witness), do not edit it. Write the proposal in the log and end `BLOCKED`.
- In WP2, if a live-edited scene differs from a fresh one in any pixel, stop and diagnose. Never widen the comparison or change the oracle.
- In WP2, never test a row switch by changing the arena or the route around the host's encoded-frame token. If a proof seems to need a frame encoded before a switch and submitted after it, write the proposal in the log.
- A consumer never gets its own loader, store access or upload path. If a lease cannot serve a consumer, write the proposal in the log.
- No reader switches alone. If one switch for every reader cannot be kept, write the proposal in the log and end `BLOCKED`; C05 changes only through the module list.
- Follow the [shared exact-baseline proof on main](../ARCHITECTURE.md#proofs-run-once-on-main).
- A tripwire that fails is investigated. Never re-record history to make it pass, and record only runs of accepted code.
- Lift nothing from Broadsides. Fixtures are generated here.
- If Chrome refuses to launch, record the refusal and leave the Chrome item open.

## Cooked publication regressions (WP5)

Keep the cooked-row and upload regressions in the fast tier. Shrink the publications and staging limits
together so the superseded upload still spans polls. The row test must still cross discard, protected
switch and retired-space reuse. Exercise state and ordering on the CPU where possible. Keep the minimal
GPU submission or upload needed to expose ownership of a resident row or a real in-flight staging
operation.

## The drawn publication's identity (WP6)

Added 26 November 2026. `SHOWCASE` WP7 stopped on it
(its log, 26 November, and
[its handoff](../../../.orchestrate/evidence/SHOWCASE/WP7-handoff.md)): each exit row must report the cooked
root it drew, and nothing the game can read today says that.

**What is missing.** `CookedStats::drawn` gives the generation of the publication being drawn. A generation
is a count within one store: every freshly cooked store publishes generation 1, so two stores with different
content report the same number. What tells them apart is the manifest hash in `HEAD`, which the route decision
and the route files call the cooked root. The loader validates that `Head` and resolves the resident set from
it, on the store source and on the remote feed alike, but residency exposes only the generation. A game that
wants the root has to take it from somewhere else, and every other place can name a publication no frame
showed: the store path it was given, the `HEAD` file it reads itself, a head the browser client fetched, or
the route file's pin. A newer publication can be fetched, preparing, ready but not yet submitted, superseded
or [refused](#one-publication-one-switch-wp1-wp2) while the last good one is still on screen.

**The mechanism.** Residency reports the identity of the publication it is drawing as one observation: its
generation and its manifest hash, both from the one `Head` the drawn set was resolved from.

- **Carried with the set.** The hash travels with the prepared set from the loader, as its generation does. It
  is never read again from the store, the feed or the configuration at the moment of reporting.
- **Written at the switch's commit, with the generation.** Both change in the one place the drawn generation
  changes today: when the frame that shows the set is submitted, a capture frame included. A discarded switch
  frame changes neither. Wherever the drawn generation is cleared, as on a replaced device before content is
  staged again, the hash is cleared with it.
- **Read together.** Both sit in `CookedStats` under its one lock, so a reader that locks once gets a
  generation and a hash of the same publication.
- **Both sources.** The store a loader thread follows, and the remote feed the browser client fills.
- **An observation, not an authority.** Residency still owns which publication is shown. Nothing in the engine
  reads the hash to decide anything, no reader of a product changes, and no module gains a dependency. The cost
  is one 32-byte copy at a switch.

**Not built here.** The game's reports and the page's cooked status that carry the hash to the launcher are
`SHOWCASE` WP7's. The store's epoch is not part of the observation: the hash already names the content, which
is what a run has to prove.

**Proof.** One guard in `thrum-asset-gpu`'s test binary, on the smallest stores that show it: two stores of
different content, each at generation 1, and a second publication in one of them. It needs a device because
the claim is about the submit: a test of the loader alone would observe the head that was fetched, which is
the observation this work package exists to replace. It draws to the test kit's small target for as few frames as
the switch takes, and stays within the merge tier's ten seconds.

## Discarding a frame during a cooked upload (WP7)

The mapped-store loader reports `CookedStats::staged` after preparing the destinations and copy plan.
It then posts that plan to the mailbox and fills the staging chunks. The render thread tries the mailbox
and filled-chunk queue without waiting. Until it has the next chunk it can submit zero copy bytes.
The per-frame limit counts bytes. The loader's wall-clock deadline lets it poll for newer publications.
Two hosts can therefore see the same staged generation and still copy different amounts on the same
frame. Even a zero-byte submission with a pending upload counts toward its `upload_frames`.

For the discard comparison, use a mapped volume edit that fits in the bounded staging ring and still
takes multiple submitted frames to copy. Before driving either host through the edit, wait in the
fixture for **both** loaders to have posted the edit based on the drawn generation and queued all
its filled chunks. Use a generation-specific completion signal on the test path, after the last
chunk is available to the recorder. Allocated staging bytes can include free or partly filled chunks.
Pump device callbacks as needed and bound the wait so a stalled loader fails with its generation and
progress. This leaves the production recorder free to take whatever is ready on each frame.

With the same edit ready on both hosts, drive their clocks and submissions together. Establish positive
committed bytes on both while the old generation is still drawn. Then one host repeatedly encodes and
discards while the other advances without rendering. Use `recorded_last_copy` to witness a discarded
final copy of this edit before retrying it. Compare the drawn generation on each paired submission.
For each host, sum `CookedStats::last_frame_copy_bytes` once after each submission, from the first
compared submission through the one that switches to the edit, inclusive. Discards and clock advances
without rendering contribute no sample. Compare those totals, the swap's `upload_frames` and the final
pixels on both indexed paths. A retry that submits a copy twice adds bytes to the discard host's total
even when the planned size in `SwapRecord::uploaded_bytes` and the final pixels agree.

## Test folders left behind (WP8)

Four folders are cooked into under the system temporary folder by this module's GPU cases: the
overlapping-edits, leased-texels and coupled-switch folders in `examples/v1-game/tests/lent_products_gpu.rs`
(13 cases), and the staging-fault folder in `crates/thrum-asset-gpu/tests/cooked_fault_gpu.rs` (one case).
Each case names its folder by hand, with the process ID in the name, and removes it in its last statement.
A case that panics never reaches that statement and leaves about 145 MB behind, under a name no later run
reuses.

WP8 gives each root to the test kit's existing `thrum_test_support::Scratch` guard. The guard outlives
the hosts, loaders and devices that read the root and removes the tree on return or panic unwind.
Both packages already depend on the kit.

A runner timeout can kill the process before the guard drops. [TEST-SUPPORT WP8](../TEST-SUPPORT/DESIGN.md#cooked-scratch-after-a-timeout-wp8)
owns cleanup on that exit for the same four roots. It builds on these conversions.

## Terrain and scenery along a fast route (WP10)

The first consumer walks across a 20 m authoring boundary, doubles back, looks out across the
valley and returns. Looking away leaves a solid in the way. After leaving far enough to evict the
region, the walker finds an edited landmark and its collision where they left it. The same mechanism
supports two racers travelling apart. This revision starts from the existing racer plan, the valley's
13 December V09 and V10 follow-up and [C05](../../design/CONTRACTS.md#c05-assets-streaming-and-retirement--f4-with-w2-v1-and-p7).
Use small engine-owned worlds in the proving ground, preserving the frozen exit content.

### World index and demand (WP14 and WP15)

A course index alone fails on a sideways approach or a distant view. At cook time index bounds in
world space, with region size chosen for locality and working set. Map each source cell to the regions
it intersects and each region to its contributing patches and persistent instance IDs. Retain one
canonical record per ID with references across overlaps. Half-open ownership resolves exact edges.
Include the full extent of straddling solids in lookup. For example, with 32 m regions from zero,
[20,40) contributes to two regions and [0,32) draws from two cells. Test both directions across
20 and 32 m and a corner. Repartitioning leaves identity independent of coordinates, order and LOD.
Bind shared edges, halo dependencies, coarse cover, detail and fixed collision to the admitted
manifest and source correspondence under C05. Validate before replacing the index.

The game supplies speed limits, CPU and GPU caps, in-flight and upload budgets, current and approaching
views and mover sweeps. It may add a replaceable distant view (pose and extent) for optional prefetch
and withdraw it on return. A cut replaces actual view demand immediately and starts with coarse cover
where detail is unavailable. Neither operation moves the body. A respawn changes mover demand too,
holding the old safe state until the destination admits entry.

The engine queries the index per changed view and mover, unions demand by product and retains reasons
for each lease. Required support takes priority over optional detail and speculative hints. Lead covers
maximum speed times measured fetch, preparation and upload delay plus stopping or controlled entry
distance. At 200 m/s each extra 50 ms costs 10 m of lead. If latency outruns the estimate, close entry.
Recompute on turns and reversals. The engine drops queued work on the last withdrawal, cancels running
work where possible and drains unavoidable completions against their original reservations. Check root,
request epoch and edit revision before publishing even on a return to the same location.

Reuse candidate and queue storage. Per tick visit intersecting ranges and changed leases, per frame
transfer changed bytes only. Charge the index and sparse edits, resident products once per allocation,
in-flight staging, overlapping replacements and retiring allocations until released. Reserve before
dispatch. Reclaim unpinned optional detail first, in least recent use order. Defer optional demand or
report blocked loading for required demand that still cannot fit. Bound outstanding jobs as well as
bytes. Measure candidates visited, queue high water and bytes copied as distant content grows.

### Entry, edits and retirement (WP16 and WP17)

F4 supplies validated bytes and leases. CONTENT-LOOP delivers W2 activation over those leases. Stage
the base plus latest game save overlay and required representations off-world. Check generation, hashes,
boundary compatibility and capacity together. Commit before movement, opening entry last. Missing
ground **or** a missing obstacle keeps the crossing closed. Hold at the last supported position and
report the reason without waiting on I/O in the tick. Close new entry first on retirement. Preserve
support through contacts, sweeps, joints and any committed traversal until each releases its pin.
Record region pieces, edit and collision generations, admissions and closures as ticked world state.
Rewind restores them. Replay stages matching products and applies the recorded decisions before
movement even when bytes arrive early. If late, wait outside simulation before advancing that tick.

The game owns persistent IDs and durable changes. Keep a sparse overlay scoped to the admitted world
and keyed by ID outside evictable products. Index edits by affected bounds including old and new
coverage. A transform change invalidates both placements and fixed pieces. Prepare replacements from
one version, suppress the base at the old location, switch affected regions together and publish the
same version to presentation. Never expose a partial edit. On reload resolve only affected IDs against
the base, including edits received while absent. Test a move across a region edge with identical mesh
siblings and a delayed stale build. The engine fixture supplies only the initial base and changed ID,
transform and revision. No game-specific save format enters the loader.

### Submitted scenery (WP18)

Use the existing staged upload ring and scene publication barrier for mapped and fetched products.
Retain usable detail or coarse coverage until its replacement is complete. A discard leaves selection
unchanged. Switch on submission and hold old resources until GPU completion. Keep this visual switch
independent of traversal. Extend an existing small Metal submission proof for discard, retry and pixels.
Exercise accounting on CPU and keep production progress independent of GPU readback.

### Walk and fast route records (WP19 and WP10)

Run the same input timeline twice per target, once with an empty product cache and again retaining
verified product bytes but resetting scene residency, starting edits and simulation. Record actual
misses and hits. Use a world larger than the cap. Require observed eviction and re-fetch or reuse on
return. Keep the resident reference separate from measured runs. Replay the recorded admissions for
state comparison, and measure live cold and warm waits separately so replay does not mask stalls.

WP19 supplies scripts/check_world_stream.py. The CPU item check exercises the verifier with valid and
corrupted records for the named route and target. For inspection replace --test-verifier with
--run-and-verify under the target lock. This drives the real device and verifies its fresh records. WP10 extends it at 60 ticks/s with
100 m/s cruise and repeated 200 m/s boost, one off-camera rival and overlapping then separated
observers. Use independent view samples under simultaneous demand. SPLIT-SCREEN owns final composition.
For each route run a separate forced delay and compare the first eligible crossing to the on-time run.

On Mac Metal and hardware Chrome WebGPU save the target, recipe, root, inputs, speeds, caps and cache
state with T2 checkpoints and realtime sequences. Record per tick or submitted frame as applicable:

- pending counts and bytes by stage, completions, cancellations, cache hits and misses, fetch latency,
  evicted IDs and bytes, and the reason and duration in ticks for each blocked crossing
- CPU and GPU resident and peak bytes including staging and retirement, committed upload bytes per frame,
  visible IDs and old/new detail overlap counts, bytes and duration
- frame intervals, p95, p99 and worst frame, with stalls over the target refresh interval located on
  the request timeline. Distinguish frame stalls from held movement. Mark unavailable GPU timings.

Reconcile the records against request, allocation, submission and release events. Fail missing samples,
wrong target or cache state, cap overruns, stale publication, unaccounted work after drain, unsupported
crossings or a missing forced wait. Include a witnessed transition and eviction. Timing tails are
observations under decision 3. Preserve the captures and records in module evidence.

### Follow-up for the owning planners

- GAME-SDK owns public persistent IDs, sparse versioned edits, budget settings, view hints, cuts and
  reporting. Try a walk/edit/reload client and a two-mover client before fixing the public spelling.
- VEGETATION must preserve one tree's ID, form, wind phase, shadow and ground contact across near/far
  changes and return after eviction. Check both directions in motion. The generic landmark proves
  residency only.
- SIM-3D owns fixed representations and their replacement from changed instances, including support
  through closure. Use existing fixed queries and character motion here. NAVIGATION WP5 follows
  admission, changed pieces and closing ticks, invalidates affected tiles and stale paths and never
  drives loading. Keep its existing WP10 dependency.

## A failed cook fails, and a cached product is keyed by what made it (WP12)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), findings AS3-2 and AS3-1.

**The exit code.** `thrum-cook cook` prints `failed <asset>: <reason>` for an asset that did not cook and exits
0. At least seven proof scripts run it and rely on its status, so a proof can be recorded from a store that
is missing a product, or that still serves the product of the last cook that worked. From WP12 the command
exits nonzero when any asset failed, after printing every failure as now. An asset refused only because the
profile does not take it is not a failure. There is no flag to allow failures: the watch and serve loops,
which must go on, do not use this command. This is an assumption in the plan.

**Automation.** For a completed cycle, `thrum-cook cook <source> <store> --json` writes one JSON
object to stdout, with diagnostics on stderr. Document schema version 1. Derive `status` and exit
from the same CookReport. No failed assets means `success` even on a cache hit or profile refusal.
With failures, a new publication means `partial`, otherwise `failed`. Both exit nonzero. Include
`failed` (asset and reason), `refused` (asset, profile and reason) and `published` (new generation
and manifest hash, or null). An existing HEAD may contain last-good bytes. Never infer this cycle's
outcome from its presence. A command error without a report exits nonzero and callers must treat
a missing result as failure. Preserve default text output.

**The action key.** A cached action is reused when its key matches, and a hit is never checked again. The key
holds a hand-bumped cooker version, a hand-typed string of five encoder versions copied from the manifest,
and three constants added case by case. A cooker change that nobody remembers to version keeps serving old
bytes; the mesh change of `dde826a1a` was versioned later the same day, and the locomotion cooker was rewritten
three times with no change to the key. From WP12 the key holds a cooker identity made of three parts:

- the resolved version of each library that shapes product bytes, read from the lockfile when the cooker is
  built: the five the string names today (`astcenc-rs`, `intel_tex_2`, `meshopt`, `image`, `gltf`), the font
  stack (`harfrust`, `skrifa`, `zeno`, `unicode-normalization`), `ron`, `serde_json`, `glam` and the audio
  codecs;
- `thrum-asset`'s container format;
- a version for the product's kind, the kind version, with the meshlet limits and the other constants the key holds
  today folded into the kinds they belong to.

One golden test for each product kind cooks a small fixture and compares the product's content hash with a
pinned value. A change to what the cooker writes for a kind then fails until that kind's version and
its pin move in the same landing, which is the deliberate bump the old constant relied on memory for. A store
written before WP12 has keys of the old form, so everything in it is cooked again once.

The earlier line of this design that "the cooker's version is in every action key, so an old product is never
read as a new one" was true only while someone bumped the version; from WP12 it holds by construction for
what the three parts cover. A change in a library the list leaves out, or in the compiler, is not covered.

## Saved engine shaders

A saved shader file of the engine shows in a running Mac program, in a window and in the offscreen hosts that agents use. It
is for programs that run from a checkout. `./dev scene`, `./dev starter` and a game's development build select the
`live-shaders` feature of `thrum-app`; an ordinary build, a shipped build, a browser and a phone hold none of it, and their
pipelines are wgpu's own types.

**The save is carried into the joined text.** The engine's shaders are joined and rewritten by Rust from hundreds of files,
so reading the files again would mean running that Rust again. Instead `DeviceSite::create_shader_module` keeps the joined
text of each shader, and a save exchanges the changed lines in every text that was joined from the file. Unrelated shaders
share many lines, so a text counts as joined from a file only when it holds at least half of the lines that no other shader
file has. Lines that the Rust code rewrites while it joins can't be found again. Such a save is refused by name and needs a
build, as do preludes generated from Rust constants, a new file, and a change to the bindings that Rust declares.

**A save counts from launch.** The program reads the files first, before it prepares the scene, and takes them for what it was
built from. Watching starts later and compares with what was read, so a save made in between is shown too. A save between the
end of the build and that first read is named on the terminal, because only a new build can show it. One made while the build
was still running isn't noticed.

**Only the pipelines change.** `DeviceSite::{render, compute, mesh}` return `RenderPipeline` and `ComputePipeline`, which in
these builds follow their shaders. The file watch that reloads parameters and the material hook compiles the new shaders
and pipelines on its own thread, and the next frame installs all of them at once and resets the picture's history. No
texture, buffer or world state is made again. A refused shader or pipeline installs nothing, and its message is led back
from the joined text to the file, line and column.

**Two cases need a new device.** Cloud noise, for example, is made once, while the scene is prepared. And bind groups made
for a pipeline whose layout comes from its shaders, such as the sprite pass, fit no other pipeline. When a save changes
either, the graphics device is replaced by the path that already recovers a lost one, which makes everything again from
the saved text while the world carries on. To make such a pass reload in place, give its pipeline an explicit layout.

**Trials use the same place.** `live_shaders::try_edits` applies find-and-replace edits to every joined text from launch.
[Paired timing](../../PAIRED-TIMING.md) uses it to time several edits against the shaders as they are.

## Browser texture selection (WP24)

A game choosing files before its first download needs the ordered profiles its live loader can
sample. A manifest can supply a different winner for each logical name. This extends the existing
DeviceRecipe and C05 paths examined for this change. It leaves the portable renderer, limits,
baseline captures and native requests intact.

- **Request.** Keep portable devices uncompressed by default. Allow an explicit option on the
  portable request for supported 2D ASTC and BC only. Apply DeviceRestriction after intersecting
  with the offer. Leave sliced 3D, volumes, timing and unrelated features under their existing
  rules. An empty intersection opens normally. If optional compression alone prevents opening,
  allow one clean portable attempt under the same restrictions, reporting the original failure
  if opening still fails. Never advertise an attempted request as enabled.
- **Choose once per device generation.** Use enabled device features with
  `thrum_asset_gpu::texture_profiles` and the loader's preference filter in one place. With
  default preferences take AppleAstc, DesktopBc, Portable in that order, omitting disabled
  formats. Respect explicit supported order, remove duplicates and retain Portable as fallback.
  Give the caller an owned generation and ordered list before it needs a feed. Feed that same
  order to DevClient and residency. Fetch the first available variant per name, reuse verified
  hashes and keep explicit portable companions for readers checking opacity. A regular compressed
  placement needs no second copy. No device probe per frame or GPU readback.
- **Replace.** Recompute on each successful device publication even when the list compares
  equal. A prepared, abandoned or lost candidate cannot publish. Invalidate old download work by
  device generation. Re-resolve the current manifest even at unchanged HEAD (a fresh initial
  poll suffices), fetching newly needed bytes before staging. An old completion cannot install
  into the replacement. Preserve complete publication and upload limits. A failed edit leaves
  the last good set on a live device. After loss the lease stays empty until complete restaging.
- **Explain refusal.** Replace generic resolution misses in placements, detail maps, row
  bindings and leases with a typed error carrying logical name and actual ordered attempts.
  Preserve these through loader reporting and display, including a Portable-only mesh or
  required opacity companion. Keep wrong kind, bad bytes and transport errors distinct. An
  unused manifest entry without a matching variant need not fail the whole feed.

### Follow-up for the owning planners

WP24 proves the recipe and loader directly. The following integration work can use it without
making CONTENT-LOOP wait on a public API.

- GAME-SDK should try two small public Rust clients first, one unchanged and one choosing a
  download. Expose a pre-open opt-in, a ready point with the current generation and ordered
  profiles before fetching or attaching content, replacement notification with the new snapshot
  even for equal lists, and the named error. Keep backend handles private. Prove both clients
  through the shell, including a late old response and downgrade at unchanged HEAD.
- PLATFORM-RUNTIME-WEB should carry the choice through initial open and detached recovery in
  `thrum_app::web`, expose readiness without waiting for assets, withdraw it on loss and notify
  once after successful publication. Exercise forced feature removal, failed preparation and
  successful retry in hardware Chrome. Surface fetch and residency failures to the client.

## Resident surface layers

WP23 extends WP11 for the optional surface.
One versioned C05 placement reference resolves the authored key, extent, fine slope, broad
colour, coverage, wetness, default and local keys, repeat scales, linear means and texture
references in the submitted publication. Validate counts, extents, formats, ranges, keys,
mip lengths and references before allocation or promotion. Old roots resolve absence.
Apply WP12 to independently keyed field and periodic products, including encoding, filter,
source and recipe. Changing a repeat changes the descriptor alone. Preserve solid and rule keys.

Cook [TERRAIN's filters](../TERRAIN/DESIGN.md#blend-on-one-terrain-extent) once per source.
Share complete field chains across placements and periodic chains by content across surfaces,
cells and levels. A 512² RGBA8 chain costs about 1.33 MiB, so four triples alone could cost
16 MiB uncompressed. Select supported compressed or fallback formats through the registry.
Sum actual mip blocks, array padding and live copies by allocation, including unrelated
textures, pending uploads to destination and old generations until retirement. Report staging
separately. Preflight overflow and budget before reserving. Spread uploads over frames within
8 MiB Mac or 4 MiB Chrome. Submit the complete set atomically under the existing publication
rules, retaining the previous one on refusal, discard or supersession. With no previous
set report unavailable. Reuse this unit for WP18 admission and eviction, retaining shared
products until the last submitted user retires. No frame scan or reupload on an unchanged set.

WP23's CPU replay drives the extended WP11 placement path's production admission and
retirement accounting with simulated events. Compute expected totals independently.
For example, with 47 MiB live in Chrome including the old chain, a distinct 512² RGBA8
replacement needs another 1,398,100 bytes. Admission must refuse it before reservation
and leave the submitted set and charges intact, even though the final set alone would fit.

## The live arena's reservation (WP13)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), finding R3-1, read again on main at `a24cb27b9`, where it stands unchanged.

**What is wrong.** A scene with live rows creates its two arena buffers once, at the arena's limits, so that an
edit never has to move a buffer every reader is bound to. The limits come from the device's storage-binding
limit, and nothing narrows them: `CookedRows` hands the same device limit back as the scene's capacity. On the
Mac's default device profile that limit is about 4 GiB, so the exit scene's handful of rocks reserves about
4 GiB of vertices and 4 GiB of indices. The portable profile, which Chrome and the tests use, reserves 256 MiB
for the same rocks. Whether Metal commits those pages was not measured, and the fix does not wait on it: a
reservation is a claim on memory the content never asked for. The row report already carries the figure, and
no test reads it.

**The rule.** The buffers are still created once, when the scene is prepared, and never moved while it runs.
Their size now follows the content:

- **By default**, each buffer is twice the bytes the scene's selection occupies at preparation, plus 16 MiB.
  Twice, because a publication's old and new geometry are both held until its switch commits, so every row can
  be replaced at once at its present size. The 16 MiB is room for meshes to grow under editing: about 349,000
  more vertices and 4 million more indices.
- **A game that expects larger edits declares its capacity** before the scene is prepared, with the call that
  narrows the limit today, and each buffer is that size.
- **Either is bounded by the device's storage-binding limit**, which still decides what one product may be
  admitted at. The device's limit by itself is never the size.
- **The same rule sizes every preparation**: the first, and the ones after a resize or a device replacement,
  which start from the newest committed geometry.
- **The report tells the truth.** The row report's reserved bytes are the sizes of the buffers created.

A scene with no live rows keeps its allocation, which grows with its content.

**What an edit can no longer do.** Until now an edit could grow a mesh to anything the device could bind. From
WP13 an edit that needs more room than the reservation is refused for capacity, as [cooked mesh rows](#cooked-mesh-rows-wp2)
already says of any arena refusal: its whole publication is refused, the old rows keep drawing and the reason
is named. Restarting the game, which sizes the arena from the larger mesh, or declaring a capacity, takes the
edit. This is an assumption in the plan.

**Ruled out: growing the arena while the game runs.** New buffers at a publication's switch would keep every
edit possible, and the forward draw, the depth prepass, the compaction's mesh table, the Sun casters, the ray
structures and every retained or detached scene candidate would each have to move to them in that one frame.
That is a second switch mechanism through every reader, to serve an edit that grows a mesh by hundreds of
thousands of vertices in one save, which a restart or a declared capacity already serves.

**Proof.** The rule is held on a device opened with the Mac's default profile, where the finding was, and on the
portable profile; and through the proving-ground game's own path with no capacity declared, with the existing
row tests, the pixel equality of an edited and a fresh scene among them, passing unchanged. No budget is set on
frame time. The builder records the reserved bytes the exit scene reports before and after.

## Custom attributes and texture names (WP20)

A creator can cook the supplied mesh before deciding which attributes a material needs.
Use the same validating glTF parser for external buffer discovery and mesh import. The locked
glTF 1.4.1 parser gates underscore semantics behind its extras feature. Enable that support and
ignore unselected application attributes after structural validation. Keep rejection of malformed
standard semantics and invalid references. No wind-specific rewrite of source JSON is needed.

The cooker currently strips both texture tags before grouping sources. Resolve texture roles
within each relative stem before the duplicate check. When cutout and linear coexist, retain
both tags in their logical names (`sword.cutout`, `sword.linear`). A plain sibling keeps the bare
stem. Preserve the old bare name for a lone tagged texture so existing stores and bindings work.
Adding or removing the other role can therefore rename a product. Document the transition and
publish withdrawals and additions in one manifest. Recompute the group from the source set on
edits, independent of discovery order or store history. Reject duplicate final names including
two encodings of the same role. Keep recipe selection independent of the resolved name. Include
cutout coverage and linear encoding in action identity even for identical source bytes. This
costs one grouping pass at cook time and no additional runtime lookup.

## Optional mesh attributes for V07 (WP21 and WP22)

Follow [VEGETATION's provider request](../VEGETATION/DESIGN.md#deliveries-requested-from-other-owners)
and reconcile the WP6 trial before committing to a layout. Offer additive, independent per-mesh
cook selections for wind and signed tangents. Keep old constructors, defaults and products usable.
Validate every participating triangle primitive on each supplied detail mesh before publication.
Refuse missing or malformed requested data with source, primitive and attribute. Keep the last
good product. Include selections, source and buffer hashes and method version in WP12's action key.

Carry selected values in the weld key and apply the geometry remap to them through vertex fetch
optimization, portable indices and meshlet reorder. Otherwise two coincident corners can silently
inherit each other's motion or lighting. Store once per mesh with its geometry under the same
content address. Budget 8 bytes per vertex for wind and 16 for tangents before packing, zero
stream bytes when absent. Check lengths against vertex count, types, finiteness and decoded
ranges on write and on mapped and fetched open before exposing immutable views. No per-instance
copy or frame work. Use small generated meshes and in-memory fetched bytes in CPU regression tests.

- WP21 reads `_WIND` FLOAT VEC2 as bend and tip in [0,1]. Preserve both scalars through node
  flattening, independent of colour, UV and transform. VEGETATION owns roots, attachment continuity,
  mask selection and motion.
- WP22 reads signed MikkTSpace FLOAT VEC4 `TANGENT` baked against final triangles, NORMAL and
  TEXCOORD_0. Preserve chart splits and reject singular transforms, collapsed UV triangles,
  nonfinite, zero or parallel frames and signs outside {−1,+1}. For node linear part A, normalize
  inverse-transpose N, project A T.xyz off that normal and normalize. Multiply T.w by sign(det A)
  once alongside winding repair. With B = sign × cross(N,T), mirroring U reverses T and sign
  together and preserves B. Deliver separate linear RGB mipmapped normal textures through the
  existing profile recipes and leases, with red along T, green toward increasing V and blue outward.
  Leave material evaluation and deformation to the consumers. Preserve projected rock detail.

## Breakable models (WP25)

20 December 2026, from [decision 11](../VISION.md#decisions) and the brief's H23. A structure that can break
is cooked ahead of time into a **breakable**: pieces, each with an identity taken from its name, a collision
shape of [`SIM-3D`'s kinds](../SIM-3D/DESIGN.md#2-shapes-and-the-pair-tests) in the piece's frame, a mass
from its volume and a density and a centre of mass; and **bonds**, each joining two pieces with the area
they share and a strength. Unreal's Geometry Collection and NVIDIA's Blast cook the same thing. The source
is a model with one node for each piece and a file beside it that lists the bonds.

This module owns the product and its checks: the pieces' mass and centre of mass add up to the intact
model's, identities and bytes do not depend on the order of the source, and a bond that names an unknown
piece, joins a piece to itself, repeats, or joins pieces that do not touch is refused by name.
[`DYNAMICS-3D`](../DYNAMICS-3D/DESIGN.md#7-destruction-wp12) owns what breaking does. The first fixtures are
fractured by hand in the repository, and no fracturing tool is built. A store with no breakable cooks to the
bytes it cooked to before.

## Lightmap layout (WP26)

20 December 2026, from [decision 12](../VISION.md#decisions) and the brief's I3: "Starting, editing,
reloading, testing, capturing and playing a game must never wait for lighting to bake."

A bake needs a second set of coordinates on each static surface, in which no two surfaces share a texel.
Only an explicit layout or bake request makes the **lightmap layout**, a product of its own. Each instance
gets a separate region. Its charts receive texels in proportion to world surface area at the scene's
density and fit, padding included, in atlases within the device limit.

Under [WP12's rule](#a-failed-cook-fails-and-a-cached-product-is-keyed-by-what-made-it-wp12), the layout
key includes the scene's mapping from each participating instance to its mesh content hash and world
transform, plus the layout settings including density and atlas limit. Doubling both edges of one square
quadruples its area even when the mesh is unchanged. With the old layout cached, the next request must
give the current instances separate regions at the same density required of a fresh layout.

Filter each chart separately into successively smaller mip levels and extend its own edge values into
the padding at each level. Stop before charts would mix. Small charts can have a shorter chain.
An 8 × 8 square of chart texels must support at least one reduction. A checkerboard tests the blend
inside the chart and a constant fill beside a contrasting chart tests isolation through the usable levels.

What the ordinary cook does is unchanged, and that is the first thing proved: the same product bytes and
cache keys whether the step has never run, has run, or has had its product deleted, and no layout input
among the inputs the cook scans. A mesh's material coordinates are never rewritten.
[`LIGHT-BAKING`](../LIGHT-BAKING/DESIGN.md#3-lightmaps-and-probes-wp3-and-wp4) reads the layout. Streaming of
baked products by region is WP30, a heading.
