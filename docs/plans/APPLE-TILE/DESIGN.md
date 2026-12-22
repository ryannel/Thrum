# Apple tile recipe and backend dataflow (G3t)

9 November 2026. Planned, unbuilt except the carried creation-counter and traffic-probe work.
[Brief](BRIEF.md) · [Plan](PLAN.md) · [Done when](DONE.json) ·
[Boundary](../../design/decisions/G3T-METAL-BOUNDARY.md) · [G4 consumer](../APPLE-PRESENTATION/DESIGN.md).
C04/C06/C07/C08/C12 in [CONTRACTS](../../design/CONTRACTS.md) govern.
The lead commissioned this scoped re-plan on 9 November after the [second design review](../../../.orchestrate/evidence/APPLE-TILE/design-review-2.md)
returned seven findings at `224b58a1`. The findings are answered in [the disposition table](../../../.orchestrate/evidence/APPLE-TILE/replan-handoff-2026-11-11.md#disposition-of-second-review-findings). Independent design
approval is owed to the loop; WP0 remains parked and no implementation, qualification or unpark is claimed.
This reconciles current sources rather than claiming a blind design.

[T2 capture](../T2-CAPTURE/DESIGN.md) WP0 (Mac) and WP1 (Chrome) are done. Consume that renderer-owned submitted-output tap;
add scene-linear comparison stages there, never a second recorder. T2 WP2's simulator engine capture remains blocked
on [COOKED-DRAW WP1](../COOKED-DRAW/PLAN.md). It is not on the Mac WP3 or G4 native-boundary critical path.

## Purpose, range and cues

Use Apple's tile/unified-memory hardware through the existing renderer, with portable as the reference and prepared
fallback. The player sees the same cooked valley and diagnostic field, with intact Sun, stars, local lights,
shadows, mirrored props and interpolation. No new game types or second world, visibility, queue or history authority.

| Cue | Required range and observation | Convincing wrong substitute rejected |
| --- | --- | --- |
| Same scene | Fixed cooked root; moving valley near/far, Sun-facing, local-light/synthetic-mirror (overlay slot 5060) and cut checkpoints; noon and night; native portable vs Apple, Chrome portable | Dropping a pass, darkening overflowing lights or hiding mirrors to improve time |
| Stable motion | Normal-speed frame sequences, cut/reset, changing rows, two slots, dropped views and generation replacement | Matching a still while reusing stale transforms, normals or history |
| Prepared execution | Day/night/capture variants and fallback already prepared; no pipeline creation in play | Moving compilation into the first use of a rare variant |
| Honest hardware use | Actual storage modes, upload calls, eligible bytes, full passes and fallback counts | Calling a recipe Apple tile while always executing portable or equating logical bytes with DRAM bytes |

The quality bar is the same intact, temporally stable scene expected of a shipped high-end game; portable supplies
matched image semantics, not an assertion that the valley's artistic polish is finished. G3s sunset diagnosis stays
parked. Mac WP2 owns current-path cadence and Mac WP3 its post-G3t-M3 requalification; offscreen motion proves neither.
Physical iPhone timing/loss is owed; ios-sim is function only.

Commissioned now: registry recipes, graph-derived transient/memoryless attachments, one split scene/output graph,
a replaceable pre-tone linear input for G4, pass-name timing, prepared native segments and paired proof. G4 owns
TAAU/MetalFX/EDR/governor, live scale transitions, any new display arithmetic and pipeline archives.

Scope removed from this commission: fused tone/present and removal of the SDR intermediate; M4/M5 pointer uploads
and slot duplication; M6 scratch sharing; M7 compact rows; M8 expanded GPU light assignment; M9 range/classifier
consolidation. Existing queue-ordered uploads, 192-byte admitted rows, CPU overflow selection and V2 raster/order
semantics stay in use. These are named later performance candidates, with no completion or gain claimed here.
The complete Metal recorder, Metal 4 queue, tile shaders, Android recipe and quantization also remain later work.
Retain work package IDs WP0–WP3/WP10–WP12 so consumer references stay stable; M4–M9 definitions are removed, not accepted.

## Research and selection

Inspected on 9 November 2026; these are API/architecture evidence, not measurements of Thrum:

- [wgpu 30.0.1 TextureUsages](https://docs.rs/wgpu/30.0.1/wgpu/struct.TextureUsages.html#associatedconstant.TRANSIENT_ATTACHMENT),
  `TRANSIENT_ATTACHMENT`: attachment-only usage, clear/dont-care load and discard store. This permits the selected
  public-API path only when the compiled variant has no later reader. More recent API changes do not change our lockfile.
- [Apple WWDC20 10603](https://developer.apple.com/videos/play/wwdc2020/10603/), transcript's memory-bandwidth discussion:
  store only future pass inputs; compression and caches separate logical traffic from device-memory traffic. The
  [Thrum probe](../../../.orchestrate/evidence/render/G3T-TRAFFIC-PROBE-2026-11-08.md) supplies the actual per-encoder counter method.
- [wgpu 30.0.1 CommandEncoder](https://docs.rs/wgpu/30.0.1/wgpu/struct.CommandEncoder.html#method.as_hal_mut),
  raw access safety, rechecked for this re-plan: do not destroy/end the command buffer or overlap recording.
  The locked core's Raw/Wgpu distinction requires a dedicated whole raw encoder.
- Locked `wgpu-hal-30.0.1/src/metal/device.rs:272–278` leaves Metal's fast-math default enabled; compare
  [Apple's compile option](https://developer.apple.com/documentation/metal/mtlcompileoptions/fastmathenabled).
  WGSL operation order cannot establish CPU IEEE f32 bit parity or parity after shader fusion. The re-plan keeps
  the existing shader modules, entry points, constants, arithmetic, source-coordinate dither and Rgba8Unorm
  quantization boundary. It introduces neither a CPU math oracle nor a fused replacement shader.

Alternatives: retain public wgpu wherever expressive, isolate only the native feature segment required by G4.
Reject mixed raw/wgpu encoders, raw drawable writes and a rival queue. Keeping the tone intermediate costs traffic,
but delivers G4's pre-tone insertion without assuming cross-shader equivalence. Shared-pointer uploads and compact
rows are independent optimizations, not prerequisites of MetalFX, EDR or Mac cadence. Recommission them only with
separate feasibility evidence and reviewed semantics. No global math-mode change or relaxed image tolerance is
selected by this plan.

## Owners and dependency boundary

| State | Single owner | G3t action / consumers |
| --- | --- | --- |
| Device, surface, lifecycle lease | Platform (`thrum-app`, iOS shell, browser host) | Read generation facts; retain Mac/iOS/background/loss rules |
| Hardware recipe | `thrum-render::capabilities` | Capture once per adapter generation; passes never probe |
| Passes, hazards, storage, phase partition | `thrum-render::graph` | Extend one compiled graph; atmosphere and contributions keep declaring accesses |
| Slots, submit, completion, retirement | `FrameHost` | Add resource handoffs without another queue or completion authority |
| World and publication | Core/W1 | Read committed pages; never change simulation for graphics quality |
| Meshes, membership, facing and visibility | V2 in `thrum-render` | Preserve existing membership, determinant/raster policy and order; no classifier refactor |
| Light and material meaning | V3 existing ABI/cluster oracle | Preserve admission and overflow ranking |
| Accepted sample/history | Existing C07 history owners; G4 reconstruction | Commit only submitted images, reset on invalidity |
| Native providers | Isolated renderer `apple_tile` backend | Generation-owned resources; executor supplies recording/completion |
| Route/content | V1 game/G7 | Reuse fixed route and cooked inputs; add G3t proof fixtures without changing G7 baseline |

Current main supplies runtime, sky, content and visibility. WP0 needs accepted `T2-CAPTURE:WP0`; WP1 needs accepted
`T2-CAPTURE:WP1` for exact Chrome submitted images and elapsed-time motion. Both are delivered. WP2 also names the
already-done `PLATFORM-RUNTIME-MAC:WP1` loss boundary. Simulator rows before WP12 use the diagnostic scene and
`simctl` endpoint/function observations only, never submitted temporal output or elapsed-time engine motion.
WP12 alone needs `COOKED-DRAW:WP1` for cooked simulator function. No row requires `T2-CAPTURE:WP2`.

Mac WP2 qualifies the current surface path after T2 WP0, independently of this module. Mac WP3 waits for Mac WP2
(module order) and `APPLE-TILE:WP3`: T2 WP0/WP1 → G3t WP0–WP3, including the attended real-window row D2.5 and
simulator diagnostic lifecycle checks. Chrome capture is delivered; simulator cooked draw/capture is absent from
this chain. Mac WP3 reruns its complete runtime-motion/capture-OFF panel-cadence and windowed-tap/tooling protocols
on the changed build; earlier results qualify only their recorded build. There is no reverse Mac dependency.

G4 receives WP0 proof tools, WP1 eligibility, WP3's replaceable pre-tone colour/exposure seam and WP11 native
providers through [WP13's interface](#the-native-segment-and-its-providers-wp13). WP11 uses bounded provider extent fixtures and WP12 two fixed extents/current readers; neither waits on G4.
G4 later requalifies real reconstruction readers, display math and live scale transitions. G5 owns cooked draws:
COOKED-DRAW may add downlevel facts to the same capability registry and change `thrum-asset-gpu/src/draw.rs`.
G3t must extend that registry in place and preserve the selected cooked direct/indirect path. No draw.rs refactor is
commissioned here. Any mechanical graph/diagnostic creation-site adjustment must preserve G5's changes, path-independent
history and cost; integrate sequentially and rerun its affected parity witnesses. G4 seam 3 owns later target changes
in that shared file. Never restore an older copy to resolve a conflict.

## Mechanisms

**Registry and preparation.** Extend `DeviceCapabilities` with resolved `Portable`/`AppleTile`, stable digest and
feature facts. Apple eligibility requires Metal, unified memory and the supported transient path; unavailable native
facts select portable. Capture native feature facts once at platform creation, including feature availability for G4;
per-display refresh/headroom remains platform state. `THRUM_RECIPE=portable|apple-tile` is a diagnostic override:
reject unknown or unsupported forced selections, never silently mislabel them. Chrome always resolves portable.
Apple tile is opt-in during construction; the normal default remains portable until integrated paired evidence
justifies promotion. Eligibility alone is not a measured win. All selected and fallback pipelines/bind groups/variant
allocations are prepared before readiness. Capture-only variants belong to an explicitly capture-enabled generation;
capture OFF retains no observer-only target/readback/worker allocation or copy work. Enabling capture when its
resources are absent requires preparation and generation publication, not a lazy live toggle. The resident fallback
set within the admitted configuration is explicit:

- Common scene assets, stored HDR/motion/history, uploads and compatible bind groups are shared, counted once.
- Every selected day/star/capture variant's unique attachment descriptor is resident before readiness; a stored
  star/capture depth and a memoryless day depth may therefore both be resident. Count both, never claim their
  per-pass traffic saving as an equal resident-memory saving.
- A stored portable twin of a memoryless-only attachment is not kept solely for a force override. Unsupported
  storage is resolved during preparation; changing the whole recipe uses generation replacement, with the new
  complete allocation set ready before publication and old/new overlap reserved through completion.
- Optional native provider rejection uses its resident portable twin and required outputs/history/bind groups;
  count every unique twin resource. No lazy allocation or compilation is allowed on rejection.

D1.2/D1.3 report unique resident bytes by selected variant, fallback-only resources and retained generations for
both recipes. A complete resident total can show no memory win even when logical attachment traffic falls.
Diagnostics stay opt-in, following the existing `creation-counters` feature and generation-owned `DeviceSite`.

**Graph storage.** Derive eligibility independently for every prepared day/star/capture variant from compiled live
uses. Only transient render-only attachments with clear/dont-care and discard, no explicit store and no later reader
are eligible; history, persistent, imported, sampled, copied or native-written resources are not. Use the locked
wgpu descriptor restrictions. Allocate eligible Apple textures with `TRANSIENT_ATTACHMENT`; stored textures keep their
required usages. Inspect actual Metal storage modes. Day depth can be eligible; stars, occlusion or G4 readers make
it stored. Motion's explicit store remains ineligible until its producer contract changes. Capture must not widen
normal-path usages. Report reasons per resource/variant and prepare all variants before play.

**One graph, late surface.** Compile scene and output together per generation/variant, with an execute-time surface
binding. The pre-acquire partition contains scene work and the current SDR tone pass; the post-acquire partition
contains the surface consumer and dependent timing/readback epilogue. Reject scene work behind acquisition without
a surface dependency. WP2 keeps the current graph resources and shaders while changing scheduling only.

WP3 makes the existing tone stage consume one explicitly bound scene-linear colour plus its matching exposure and
extent/sample identity. Default input is the current forward composition. G4 can substitute a prepared reconstructed
linear texture, with declared graph edges, before tone; resources/bind groups for admitted choices exist before
readiness. WP3 identity substitution uses the same texture, shader and sample coordinates and must change no bytes.
Keep `synthetic_display.wgsl` → Rgba8Unorm intermediate → `present.wgsl`, including implicit quantization, both surface
format branches and nearest-source letterbox mapping. WP3 does not move tone arithmetic into a new shader or claim
16.59 MB/frame saved. G4 implements a separate qualified EDR branch when required; retaining this SDR branch does
not authorize applying tone twice. Capture reads the same prepared submitted output and linear checkpoint branches,
never a raw drawable. Pass-name timing replaces positional slots; update native/iOS/browser/capture consumers together.

Healthy acquisition refusal still drops scene views, flushes pending uploads through the existing token path, and
does not commit image history. Observed device loss abandons without any old-queue call. A background iOS lease
refuses submission and resets affected histories. Resize/replacement uses platform generation admission, retains old
resources until completion and rejects stale callbacks. WP2 must retain these distinctions under the merged graph.

**Retained transport, lights and visibility.** Both recipes retain the existing single queue-ordered upload buffers,
dirty reconciliation and refusal flush rules. Queue writes precede the next submission's uses; no pointer import,
per-slot duplicate or new scratch alias is built. Keep the 192-byte `InstanceRecord`/pack and every shader consumer,
supplied normals, translation interpolation and separate submitted history. Light-list selection keeps the existing
GPU capacity and CPU overflow oracle, including strongest-32 ranking, ties and sorted IDs; record selected GPU/CPU
path counts. Neither Mac nor Chrome is claimed to gain GPU overflow qualification. Existing V2 membership, legacy
scene-wide two-sided policy for mirrors/degenerates, physical-slot draw order and off-camera shadow casters remain
unchanged. Private bucket consolidation belongs to V2/G3c on a later commission. Synthetic slot 5060 still supplies
a runtime mirror witness; cooked negative winding is baked and is not a runtime-classifier test.

**Forward shading, held open for a prepass (18 November 2026; nothing to build).** The ordinary forward pass stays the one
place a scene's surfaces are lit, on both recipes, and keeps its three colour targets: scene colour, motion and
reactive. Two things are held open so that dynamic global illumination and virtual shadow maps can later be added
as a thin prepass and reads inside the forward pass, with no G-buffer and no change to a forward contributor's
pipelines ([the decision](../../design/decisions/POST-V1-FOUNDATIONS.md), C07, C08).

- **Two steps in the shader.** `shade` in `synthetic.wgsl` first fetches the surface (the material record, the
  base, ORM and emissive textures, the shading normal) and then evaluates light on it (`direct_brdf`,
  `local_radiance`, `indirect_radiance`, emission, aerial). Later edits keep these as two steps, with only the
  surface's values, the world position, the view direction and the pixel position passing from the first to the
  second. A new light term takes those as arguments and reads no material texture and no `VertexOutput`. A new
  surface effect, wet ground for one, changes the surface before any light is evaluated and reads no light.
  `sun_visibility` takes `VertexOutput` today; the work package that first needs the light step alone gives it the
  receiver's values instead, under [the exact-baseline rules](../ARCHITECTURE.md#exact-baselines).
- **Guide buffers as an optional graph output.** Normals and roughness, when a scene's preparation selects them,
  are written by a depth prepass declared in the one graph, at render extent. Its storage follows its readers, as
  graph storage derives it, and it is resident before readiness like every selected variant's attachments. Its
  fragment entries run the surface step alone and write the all-ones coverage output every opaque entry writes.
  A contribution with opaque geometry joins through one optional method on the contribution seam whose default
  draws nothing, as `draw_shadow` is. A scene that selects none compiles today's graph and draws today's bytes.

Neither is built by this module or on the road to the exit. The first module that needs one builds it under
[a ruling in the module list](../ARCHITECTURE.md#held-open-for-after-v1).

**Native feature handoff.** C06 and the boundary decision define the planned whole-encoder segment; independent
review is required before its implementation. Close the producing wgpu encoder, record only raw commands in a
separate wgpu-owned encoder, then resume a fresh wgpu encoder. Submit the ordered list once on the coordinator's
queue. Providers never submit, end/commit command buffers or touch the surface. Graph declares all reads/writes.
Tracked same-queue resources provide producer→native→consumer ordering; qualify that assumption on locked wgpu/Metal
with the exact stateful copy/select witness below before integrating MetalFX.

Initialize native-written textures once through wgpu; never alias/discard them. The generation retains every native
resource until slot completion. Provider construction declares formats, extents, usages, scale range and portable
twin before readiness. Provider-internal history resets after any encoded-but-discarded frame, failed submission,
cut or incompatible generation. Keep the ordinary presentation-drop contract for native frames too: discard and
reset instead of adding submit-without-present. Loss still forbids even a flush; iOS background still forbids submit.
Raw command-buffer errors join the normal device-loss path via generation-tagged completion. Report native GPU
start/end times separately from wgpu query times. A rejected optional provider uses its prepared twin. WP10's
stand-in is composition proof only; WP11 covers provider replacement extents without waiting for G4's live transitions.

The diagnostic native witness uses finite, nonnegative RGBA16F texels and exact load/select/store, with integer phase
and a reserved fixture tile holding binary-exact 0/1 state. It copies current scene colour to output/history; on
alternate submissions a declared crop selects the previously submitted history instead. The tile toggles from the
previous state, making stale history/reset observable. Previous and next history textures are distinct, preinitialized
and never aliased; successful submit advances the selection, and discard/cut/replacement forces reset before reuse.
Copy scene/history regions with bit-preserving native blits and portable wgpu texture copies; only the reserved
0/1 tile needs a native storage-write kernel and a WGSL twin. The tile kernel uses integer selection, without
blend, division, pow or CPU floating-point ranking. No-op native work, stale input, hidden WGSL production and failure
to reset must each fail exact output/history readbacks. A small same-submit fixture is the first WP10 implementation
step, before route integration; if exact copying or ordering fails, stop for a boundary re-plan, not a wider bound.
Ordinary scene runs disable this labelled diagnostic. Its crop/state changes never redefine the ordinary baseline.

**Pipeline preparation boundary (formerly G3t seam 5).** G4 M9 records launch-to-ready stages; G4 WP10 owns offline
metallibs/passthrough reflection, parallel pre-warm and a pinned Metal pipeline-cache/archive patch. Preserve
per-pipeline cook/compatibility keys, matching runtime MSL demand and strict archive-miss qualification on each shipped
device. A rejected cache rebuilds before readiness. Upstream contribution is later and does not gate V1; the owner's
per-post authorization remains required. G3t's creation authority/registry and generation retirement are shared
inputs; this plan does not pre-approve a dependency patch, public post or library change.

## The native segment and its providers (WP13)

Planned 25 November 2026, when `APPLE-PRESENTATION` WP8 stopped for want of it.

WP10 and WP11 built the native segment's lifecycle and proved it, but only as part of the copy/select witness.
`apple_tile.rs` records the witness's own blits and kernel. `synthetic/native_witness.rs` holds the candidate,
the reset decision, the native-or-twin choice, the encoder split, the completion and the counters in the same
types as the witness's textures and its WGSL twin. The frame host and the scene graph call the witness by name.
So nothing else can run in the segment without copying that lifecycle, and a copy would be a second authority
for what C06 gives one. WP13 separates the two, changing no behaviour that D10.1–D11.3 proved.

**The segment** is this module's. It holds, once and for every provider, all that
[C06](../../design/CONTRACTS.md) and [the boundary decision](../../design/decisions/G3T-METAL-BOUNDARY.md) say
about a frame that carries native work:

- *The candidate.* A provider has at most one candidate frame at a time. A candidate that is dropped without a
  successful submission counts a discard. Whether the drop invalidates the provider's history depends on which
  side was recorded and on what dropped the frame:

  | Recorded | What dropped the frame | History afterwards |
  | --- | --- | --- |
  | Native commands | Anything | Invalid. Recording may already have advanced state the provider keeps to itself, as encoding advances MetalFX's scaler, so C06 resets it before reuse |
  | The twin | A healthy acquisition refusal: the frame is cancelled before any submission, with the device healthy and the lease in the foreground | Kept at the last submitted sample, which the next candidate takes as its predecessor. Commands that were never submitted wrote nothing, and C07 commits a history sample only at a successful submission |
  | The twin | A failed submission, a lost device or a background cancellation on iOS | Invalid, as C07 says of every history |

  So with TAAU as the twin, submitting A, dropping B on a refused acquisition and submitting C leaves C reading
  A's history. A provider declares at construction whether its twin instead follows the native side through
  a drop, and then a dropped twin candidate invalidates as a dropped native one does. The witness declares it,
  because its twin equals its native side to the byte through every discard: that is how WP10 built it and what
  D13.1's tests hold it to. A reconstructor does not. The two kinds of discard are counted apart.
- *The reset decision.* A candidate is a reset when it is the provider's first, on a cut, after a discard that
  invalidated history, a failed submission, a completion error or a rejection, on a change of side, and on a
  new generation. The segment decides this and hands it to whichever side records, as one flag. It does not know
  how a provider resets. Where a twin's history already has an owner under C07, as TAAU's has, the twin rows
  above are that owner's own rules. The flag and the owner then agree on every frame, and the owner stays the
  one authority for that history.
- *Native or twin.* The twin records when the recipe is portable, when the provider's preparation refused, and
  after the provider is rejected. The choice is made for a whole candidate before any command is recorded, and
  a change of side is a reset. Both sides are prepared before the provider is ready, so a rejection during play
  creates nothing.
- *The encoder split.* For native work the segment closes the wgpu encoder being recorded, opens a dedicated
  wgpu-owned encoder, gives the provider that encoder's raw Metal command buffer to record into, and resumes a
  fresh wgpu encoder. All three go on the coordinator's ordered list for its one submission. A provider is given
  no queue and no surface. The raw command buffer is Metal's own object, which MetalFX's encode call needs in
  hand, and Metal lets its holder commit it. So no type stops a provider, and the recording contract does: a
  provider creates and ends only its own encoders on that buffer, and never commits, enqueues or waits on it.
  The coordinator alone submits (C06). Each provider's review reads its recording for this, as the witness's
  did.
- *Submission and completion.* Only a successful submission advances a provider's history. Completion is
  delivered to a mailbox that carries the device generation and the submission order. It reads the raw command
  buffer's status and GPU start and end times after the queue completes. An error there invalidates the
  provider and takes the platform's loss path. Times are reported under the provider's own pass identity, in
  Metal's clock, and missing times are reported as missing. None is gathered while the frame host's
  timing-demand switch is off.
- *Retention.* The provider and every native handle it recorded with stay alive until that completion is
  delivered, across a generation replacement.
- *Counters.* Encoded, submitted, discarded, reset and completed candidates, and the side that ran with the
  reason for a twin, are counted for each provider in one report shape. Of the discards, those that kept
  history are also counted on their own.

**A provider** is the feature that runs in the segment. It implements `NativeProvider`, which the segment
defines, and supplies only what is particular to it:

- its pass identity, and the graph resources it reads and writes with their formats, extents and usages;
- preparation for one generation, run where generations are built, which creates every native object it will
  use and may refuse, which selects the twin and is not an error;
- the native commands for one candidate, recorded into the raw command buffer from the frame's bound inputs,
  the reset flag and the provider's own values for that frame;
- its twin: portable passes that write the same declared outputs. They may be passes the scene already owns.
  MetalFX's twin is TAAU. A twin need not match its native side to the byte, and the segment compares nothing:
  the witness promises exact bytes, and a reconstructor does not. The provider also declares whether its twin
  follows the native side through a dropped candidate, which the candidate rule above reads.

The copy/select witness becomes the first provider. Its blits, kernel, textures, WGSL twin and omission controls
stay its own, and its output, history, counters and timing rows are as WP10 and WP11 left them.

**Range.** These are what `APPLE-PRESENTATION` WP8 needs, and the witness alone exercises none of the first
four:

- inputs and outputs of any number, each with its own format and extent, so an output may be larger than the
  inputs it is made from;
- values that change from frame to frame inside one generation, such as the rectangle of an input that holds
  content;
- history a provider keeps inside itself, which the graph does not declare and only the reset flag reaches;
- a twin whose history advances at submission and so survives a healthy acquisition refusal, where the
  witness's twin follows its native side;
- the native side on Metal under the Apple recipe, and the twin on every backend. The interface and the twin
  compile on every target the renderer builds for, and only raw recording is Apple-only;
- one provider in a view at a time: the witness in a diagnostic run, a reconstructor otherwise. Two providers in
  one view are not required.

A scene with no provider compiles the graph it compiles today and draws the same bytes, under
[the exact baselines](../ARCHITECTURE.md#exact-baselines).

**Consumer.** `APPLE-PRESENTATION` WP8 writes MetalFX as a provider. Under
[the ruling for seam 8](../ARCHITECTURE.md#interfaces) its builder may change the interface in this module's
files where MetalFX needs something this section did not foresee, keeping WP13's tests passing and the
segment's seven duties above where they are.

## Cooked base colour on an entity row

CONTENT-LOOP WP9 may extend the shared forward material binding and host preparation under the
[row base-colour ruling](../ARCHITECTURE.md#row-base-colour). Apple Metal and Portable Metal consume
the same committed row binding as Chrome. The surface step uses the existing UV sample, material factor,
lighting and coverage rules. An unbound row uses the current default textures. Selection happens in the
existing bucket draw and the host commits it with residency on submission.

## Worked execution and creator cases

1. Cook the unchanged valley, capture its root and prepare device/recipe/variants. Attach the cooked contribution
   through the existing scene seam; no authoring dependency enters the runtime. A live asset replacement updates the
   contribution generation and invalidates only matching derived state under C05/C07.
2. Admit a committed sample. Reconcile pending dirty data through existing queue-ordered writes. Encode atmosphere,
   contribution, Sun shadows, air shadows, light lists, existing visibility/prepass, forward/sky/stars and accepted
   transform capture in graph order. Later G4 inserts reconstruction before tone.
3. Tone the selected linear input with its matching exposure into the retained SDR intermediate, acquire late,
   bind the actual surface and present, then submit once. Only successful
   submitted work advances image history; completion retires slot/generation resources.
4. If acquire fails after native encoding, drop the view, perform only the healthy upload flush and mark the provider
   reset before reuse. If the twin was recorded instead, its history stays at the last submitted sample, as
   [the segment's discard rule](#the-native-segment-and-its-providers-wp13) says. If loss was observed, abandon
   without queue calls instead. If iOS suspended, refuse submission
   under its lease. Retained world/input/cooked source continues under its existing owner.
5. During generation replacement, prepare registry/resources/providers and fallback off the rendering critical path,
   publish at the existing safe boundary, reset incompatible histories and retire old resources after completion.

## Cost account and proof

At 1920×1080, nominal uncompressed attachment sizes are depth D32 8.29 MB, HDR RGBA16F 16.59 MB, motion RG16F
8.29 MB and Rgba8 intermediate 8.29 MB.
Memoryless depth avoids a logical store only without later readers; physical savings depend on compression/caches.
The SDR intermediate remains 8.29 MB, with its 16.59 MB/frame nominal logical write/read retained. Upload and
instance footprints remain the current baseline (10k × 192 B = 1.92 MB per instance allocation); there is no new
per-slot copy, scratch-sharing gain or compact-row saving. Dirty work remains proportional to existing changed
ranges, bounded by full reconciliation. Record unchanged-path upload bytes/calls and working set as regressions.

Keep the 9,216-cluster grid, current GPU capacity and CPU overflow cost. At L=64, the current overflow path's
589,824 cell/source candidate tests and ranking/admission costs must remain visible, not be called GPU acceleration.
Record existing list/storage allocations rather than multiplying them by frame slots. Native segments add encoder
owners, output/history and prepared-twin resources; complete timing includes their work. At 1080p the diagnostic
requires 33.18 MB for two RGBA16F histories plus 16.59 MB if its output is unique; report actual twin deduplication
and old/new-generation overlap rather than hiding these allocations in the scene baseline. Report every unique
resident variant/fallback allocation and peak old/new-generation overlap. A memoryless attachment's logical traffic
reduction is not equal to a resident-memory or physical bandwidth saving.

WP0 supplies matched baseline identity, same-target repeats, prepared linear-image checkpoints and full-resolution
motion sequences. Existing G7's coarse-grid comparator stays unchanged and is only a route/content smoke test.
G3t retains a full-resolution pre-change native portable baseline at WP0 and a Chrome portable baseline after
`T2-CAPTURE:WP1`, before WP1 changes its rendering, with build/shader/content,
route/sample, format, exposure and H=1 identity. Later work packages compare against that baseline as well as paired
same-build recipes; shared regressions cannot disappear by comparing two changed paths. Chrome is compared to its
own recorded WebGPU baseline, not expected to be bit-identical to a different backend. Baseline artifacts and the
comparator are retained under the storage rules; a new baseline cannot silently replace an earlier one.

The comparison contract requires exact same-target scene-linear and submitted SDR bytes for WP1/WP2/WP3 and ordinary
WP10/WP11/WP12 runs, against recipe pairs and the retained pre-change portable baseline. Membership/IDs and draw order
are exact. This compares unchanged shader arithmetic and quantization on the same backend/compiler/profile; it makes
no CPU-vs-GPU f32 or cross-backend promise. T2 `still`/`fixed` checkpoints use matched sample, exposure, format, extent,
headroom H=1 and history/reset identity. T2 `realtime` records prove elapsed-time continuity, not byte equality across
different scheduling. Compare recorded exact sample identities where available; use matched deterministic fixed
routes for checkpoint equality, never equate movie frame indices with world samples. The WP10/WP11 diagnostic is
exact against its own copy/select twin and declared state history; compare ordinary pre-provider inputs separately.
There is no 1-ULP or global perceptual allowance in this scope.

WP0 rejects phase mismatch, missing contribution, a dropped weak light with nonzero pixels in a saturated cluster,
an omitted mirrored cube at slot 5060 and the removed night star layer. Keep native-size difference maps/crops and
prove all controls fail exact comparison. WP0 also retains a full-frame current two-pass SDR/sRGB/letterbox control,
including non-1:1 source/destination extents: later identity-input rebinding must reproduce it exactly. These are
existing-path controls, not an unrun fused-shader feasibility claim. If retained same-target exactness fails, stop
for causal diagnosis and independent design re-review; never widen the tolerance, alter math mode or silently
refresh a baseline. Future fusion/GPU ranking requires a separate reviewed contract and feasibility evidence first.
Independent visual review checks full frames/crops and normal-speed motion in addition to exact bytes.

Capture modes are explicit in every visual item: Mac T2 `still`/`fixed` for exact submitted checkpoints, T2 `realtime`
for host-time engine motion. Chrome WP1's implemented adapter uses `fixed` checkpoints and `realtime` sequences
(no `still` switch); Mac WP0 implements all three modes. Scene-linear readbacks extend that same tap. Existing endpoint smoke
remains endpoint/no-history, not temporal proof. Simulator `simctl` images/video prove function/UI/lifecycle within
recorded coverage only; simulator submitted/runtime-motion proof stays with T2 WP2. GPU runs hold the `gpu` lock.

D2.5, D10.5 (WP3's window proof, which the owner moved to WP10 on 14 November 2026 as it stood) and the final
window proof use OS capture of the actual game window (PID/window ID), requiring **attended
setup**: unlocked active Mac session plus Screen Recording permission for the capturing process. Do not request or
change grants by automation. Record capture tool/version, clock and inclusion limits. Compare settled OS window
frames against T2 `still`/`fixed` reference images at the same paused-world controls, camera, content, recipe and
scene extent, inspecting content and post-resize letterbox geometry in content-pixel coordinates. Record stable
settled-state identity; these are matched-state references, not images of the same submission. Dynamic window
observation uses host-time OS video with ordinary controls; it proves functional response only, not exact same-frame
correspondence or panel cadence. Mac WP2.3 retains ownership of real-window tap integration and submission
correspondence; this functional observer does not require or qualify that unbuilt adapter. No engine image/log alone
proves a composited window. Unavailable grants keep these items open while unattended work proceeds. Mac WP3 owns
capture-OFF panel swaps and Instruments setup separately; this module never treats engine PTS as photons.

Record source/build/shader/route/cooked hashes, registry digest, device/backend, viewport, mode, warmup, run order and
load. Use paired A/A controls and alternating recipe runs; report p50/p95 CPU upload/encode, full GPU and passes,
allocations, resident fallback/variant bytes and outstanding work. Record validation/admission CPU work separately
from bounds, upload and encode, and record CPU overflow work/counts and existing upload costs. C12 promotion
requires a sustained paired run: after warmup, repeat each matched route for at least ten minutes (a reproducible
measurement window, not a performance budget), recording actual duration, thermal state at start/throughout/end,
power/load and observed throttling. Repeat if the thermal/load comparison is confounded; unavailable thermal data
leaves performance qualification/promotion open. D12.2 needs it for integrated promotion; functional completion may
record a safe candidate as unpromoted. WP12 also exercises the representative 10,000-entity field with 1,000–2,000 movers,
full/partial visibility and supported direct/culling paths, so a small valley route cannot stand in for scaling.
Separate display callbacks, submit, GPU completion and physical swaps. Read physical
per-encoder bytes only by the retained Xcode replay method; without a screen/tool slot mark them unmeasured, and do not
block the offscreen functional work packages. No numeric performance/allocation gate; visible hitches, about 25%
comparable regression and unexpected scaling trigger investigation. Accelerated-path promotion requires a measured
win with preserved quality; inconclusive candidates remain unpromoted with prepared fallback.

## Risks and bounded unknowns

- Late readers defeat memoryless: per-variant reasons and later-reader mutation tests expose it.
- Scheduling or input rebinding changes output/history: exact fixed checkpoints, cut/skip/replacement and retained
  supplied-normal/light/mirror witnesses reject missing work; deferred optimizations cannot enter through these steps.
- Native initialization/lifetimes differ from wgpu assumptions: same-submit stateful twin, discard/reset, held slot,
  extent replacement and generation loss witnesses precede MetalFX.
- Quiet timings, physical traffic and real display cadence may be unavailable. Keep their evidence limits explicit;
  none is supplied by docs checks. Functional real-window runs (D2.5, D10.5) cannot be replaced by offscreen output;
  without an unlocked active-display slot those items stay open. WP12 records cadence/physical-device rows still owed,
  and Mac WP3 must qualify the post-G3t-M3 surface path rather than inherit old results.

## Sequence and dependencies

Moved from the module plan on 11 November 2026, when the plans took the orchestrate 1.7.0 shape.

Retained sequence: **WP0 → WP1 → WP2 → WP3 → WP10 → WP11 → WP12 → WP13**. IDs are kept for consumers. WP13 was
added on 25 November 2026 and gives G4's WP8 [the provider interface](#the-native-segment-and-its-providers-wp13). Removed M4–M9
are deferred work, not completed work packages. One builder integrates sequentially; this task launches no agents.
WP0 consumes accepted `T2-CAPTURE:WP0`; WP1 consumes accepted `T2-CAPTURE:WP1`. G3t adds scene-linear checkpoints
through the shared tap. WP2 also names delivered `PLATFORM-RUNTIME-MAC:WP1`. Before WP1 changes rendering, retain
Mac and Chrome same-target portable baselines using their qualified target taps and pinned source/cooked inputs.

Mac WP2 qualifies the current path after T2 WP0 independently. Mac WP3 needs Mac WP2 by module order and
`APPLE-TILE:WP3`: T2 WP0/WP1, then G3t WP0–WP3, including attended D2.5 and simulator diagnostic
function checks. WP3's attended window proof is D10.5 since 14 November 2026, in WP10, and Mac WP3 does not
wait for it. **Neither COOKED-DRAW WP1 nor T2 simulator WP2 is on that chain.** Mac WP3 reruns its complete
runtime-motion and capture-OFF built-in-panel cadence protocols plus real-window tap/tooling preflight on the changed
build. G3t never waits back on Mac WP2/WP3; old results qualify only their recorded builds.

G4 receives WP0 proof tools, WP1 eligibility, WP3 pre-tone linear input/exposure binding and WP11 native
provider lifetime/reset/timing, which WP13 offers to any provider. The native handoff is to G4 WP8, which
depends on WP11 and WP13 and writes MetalFX as a provider. G4 WP11 is the paired proof, not the handoff, and
depends on WP12. WP13 follows WP12 in this module's order only because it was added after WP12 was Done: what
the interface needs is WP10 and WP11, and nothing of WP12's. Where D12.3 and D12.5, both Done, say D3.5 or call
G4 WP11 the native handoff, read D10.5 and G4 WP8; their words are left as judged. G4 reconstruction inserts before the retained SDR tone stage; G4 owns the later EDR
branch and its display semantics. WP11 bounded extent fixtures and WP12 fixed extents/current readers do not wait for
G4; G4 later reruns actual reconstruction-reader/scale-transition proofs. Full G4 JSON migration remains its own commission.

WP12 alone needs `COOKED-DRAW:WP1` for cooked simulator endpoint/function evidence. Earlier simulator rows use the
existing diagnostic scene and `simctl` interim observations, with no submitted/runtime-motion claim. This preserves
T2 rollout rather than waiting on or implementing its WP2. G5 owns cooked residency/draw and COOKED-DRAW's
changes to `DeviceCapabilities`, `SceneSurface` and `thrum-asset-gpu/src/draw.rs`. Extend the same registry, preserve
selected direct/indirect paths and path-independent history. No draw.rs classifier/layout/target refactor is
commissioned here; keep any mechanical execution/creation-site adaptation narrow, merge sequentially and rerun
G5's affected parity/history witnesses. G4 seam 3 handles later forward target changes in that file.

## Fixed comparisons and realtime motion (WP14)

The registered native baseline uses the release Metal renderer on the cooked route. A fixed run advances by
route tick, sample and submission completion. Still captures use their authored Sun and night parameters.
A slow completed sample has the same identity and bytes. Preserve the native-size references and all repeated
runs. A smaller world can exercise the selection logic but cannot produce these registered images.

Expose two selections through the existing M1 and M2 runners. Each selection runs its arms from the combined
default in their original order and shares their implementation. M1 first runs all six fixed routes, then runs
the Sun and night stills followed by variants and route motion for Portable, then for Apple tile. M2 runs both
letterbox formats followed by render-stall and route motion for Portable, then repeats that sequence for Apple
tile. The default stops at the first fault in that order. If Portable render-stall declares an incomplete capture
and Apple tile BGRA8 would differ, M2 reports the Portable capture as unjudged (exit 75). If that capture
completes and the intervening arms pass, M2 reports the Apple tile comparison failure (exit 1).

| Matrix | Fixed comparison selection | Realtime selection, under both Portable and Apple tile |
|---|---|---|
| M1 | Complete route in SDR and scene-linear under Portable, Apple tile and the Portable repeat, with each sample/exposure identity. Both recipes at Sun and night in SDR and scene-linear. | Variants and route |
| M2 | Both recipes at mirror-light, with the retained 1000×800 letterbox bytes and identity for BGRA8 and BGRA8-sRGB. | Render-stall and route |

Use completion or observable forward progress for fixed capture supervision. The native child has a 120-second
budget. The T2 wrapper allows 180 seconds and its capture child allows 90. Each counts total elapsed time,
even while the child makes progress. Bound a wedged operation and report its last completed step. Keep the capture service's production
faults visible. Only the realtime selection measures elapsed host time. It keeps the original extents,
`wait` admission, scenarios, complete intervals, submitted-image joins, lossless verification and viewing
outputs. WP14 makes selection available under [the tier ruling](../ARCHITECTURE.md#ruling-on-exact-images-and-realtime-motion).
BASELINE-GUARD WP4 chooses it for the scheduled runs.

## Cancellation of a ready fixed capture (WP15)

The CPU fixture exercises the real process groups. The worker announces both descendant PIDs once it
can be cancelled and stays there until cancellation. The parent waits for that announcement or a
startup failure, then signals the driver group and observes driver exit and descendant termination.
Use a readiness channel that also closes on failure, or an equivalent event protocol. A broken fixture
must surface an early exit with its diagnostic and release its processes. The outer job watchdog bounds
a genuine hang. The fixed supervisor keeps its production stall detection.

## Proof and builder handoff

Moved from the module plan on 11 November 2026, when the plans took the orchestrate 1.7.0 shape.

Use [the capture runbook](../../CAPTURE.md) and implemented T2 target adapters. Mac selects `still` or `fixed`
for exact submitted checkpoints; Chrome selects `fixed` (its adapter has no `still` switch). Both select `realtime`
for host-time elapsed engine motion. Add the linear comparison stage
through the same tap. Retain native/Chrome pre-change sources, compiler/shader/content/route/sample/exposure/format
identities and exact full-resolution images. Never silently refresh a baseline. Compare deterministic matching samples;
realtime scheduling alone does not supply byte-matched frame identities. Existing
`python3 scripts/run_v1_showcase.py moving` remains endpoint/no-history route smoke only.

Simulator uses `simctl` endpoint/function capture with recorded coverage and timing limits. No row in this plan
claims simulator exact submitted output or elapsed-time engine motion; those stay with T2 WP2. WP12's cooked scene
must wait on its owner COOKED-DRAW, never build a substitute. New commands are documented only when implemented.
Run GPU work under `gpu` exclusivity; no GPU or screen automation is part of this planning turn.

D2.5/D10.5/D12.3 declare **attended setup** in JSON: unlocked active Mac session and Screen Recording permission for
the chosen OS capture process. Record actual window/PID/tool and compare settled OS
window evidence to T2 `still`/`fixed` reference images at matching paused-world controls/content/extent. Inspect content
and letterbox in content-pixel coordinates; these are matched states, not the same submission. Mac WP2.3 owns separate
windowed-tap integration/correspondence, which this observer does not require or qualify. Dynamic OS video with controls
proves response only. Agent runs/reviews after setup; do not automate grant changes. Missing setup leaves these rows open
while unblocked work proceeds. Mac WP3 separately owns attended Instruments/panel qualification with capture OFF.

Use `tmp/g3t-<work-package>/` for scratch and selected `.orchestrate/evidence/render/` records under the storage rules. Retain
lossless sources, provenance, exact diffs and 1x views; inspect full frames and native-size crops for Sun, stars,
local lights, shadows, mirrors, cut/skip/history and replacement. Exact bytes do not replace visual review.
Performance baselines use capture OFF, paired capture ON observer-cost arms, A/A and alternating recipes. Any
promotion needs a measured complete-frame win with full fallback/validation/resident costs and comparable sustained
thermal records (at least ten minutes per recipe after warmup, a measurement method rather than an invented budget).
Physical replay counters may remain unmeasured, and physical iPhone/cadence qualifications remain separate.

<a id="m0-proof-route-counters-and-capture-probe-pending"></a>

## Render-worker command encoding (WP16)

On the governed exit the worker was still encoding at an ordinary missed deadline after 4.350 ms in the
encoder. Its lighter detailed p95 was 5.193 ms. Stock thread stacks include wgpu pass finalization and
indirect validation in `CommandEncoder::finish`, then deferred Metal work in submit. Measure scheduled worker
CPU and elapsed time for preparation, recording, each finish, join and queue submit. Include helper CPU, driver
waits and any added GPU commands. Compare per-submission counts, bytes and pass order with the shipping redraw
path on the same host policy. [Worker stacks and intervals](../../../.orchestrate/evidence/V1-FRAME-COST/WP7/README.md#render-worker-diagnosis)

Prepare static draw descriptions, bindings and compatible command sequences once per generation, layout and
resource identity. Update only the dynamic ranges that changed. Keep view, pose, history, per-slot resources,
indirect arguments and their validation current on every submission that consumes them. Move immutable
preparation off the render worker. For graph segments with independent inputs, evaluate recording on bounded
workers with distinct encoders against serial recording of the same commands. Preserve graph order, resource
lifetimes, attachment load/store and the native MetalFX boundary when the frame host assembles command buffers
on its existing queue. Never share a mutable encoder between threads. Charge synchronization, validation,
extra command buffers and traffic to the candidate. Retain parallel recording where the measured critical
path improves. If dependencies force serial execution, identify the boundary and reduce preparation or finish
work there. The portable serial path and prepared fallback remain executable. Commit history only for the
frame actually submitted, including after a refusal, camera cut or replaced generation.

Scope the edits to the renderer's command preparation, scene execution, native segment and submission. The
Mac policy/admission code and frame-timing drain belong to APPLE-PRESENTATION WP20. ATMOSPHERE WP16 owns chart
decisions and shaders. Use the same request and submission identifiers in all receipts.

## Reviewing the exit Sun references (WP17)

The native `sun-linear` reference contains 121 adjacent pixels at RGB 65,504. Removing that plateau
necessarily moves a registered image. WP17 is the exact-reference owner’s decision on the completed
candidate. Run the two ATMOSPHERE selections on matched registered samples, independently inspect
the raw disk and the shaded, twilight and night controls, and attribute the deltas. Use storage-only
and shadow-only comparisons where the two corrections overlap. Check the original scene-linear words
and decoded radiance. A new storage scale alone can move stored bytes even where the scene looks the
same.
[Registered disk audit](../../../.orchestrate/evidence/SHOWCASE/WP8/fixed-integrated/registered-sun-plateau.json)

For the refresh, pair native samples by route, matrix arm and named checkpoint. Match every checkpoint
identity field outside `exposure_gpu_words`, including submission ID, source tick and epoch, timeline,
alpha bits, history epoch, device and presenter generations, capture source and headroom. Pair each of
the 481 Chrome records per set by route and ordinal. Match session, submission ID, tick, source tick
and epoch, timeline, alpha, history epoch, device and presenter generations, surface-presented state,
pixel source and extent.

In each retained exposure record, match words 1–7 exactly. Where WP19 changes word 0, verify it
against the storage-only selection for that submission and replace the expected scale along with any
affected image bytes or digest. This applies to native route and letterbox checkpoint identity files
and to Chrome manifests that record the scale, including both scene-linear sets. The existing full
verifier must reproduce the approved image bytes across both native matrices and all four Chrome
sets, with exact equality on all eight words in the native identity files it compares and the Chrome
scene-linear records.

Activate the accepted paths for ordinary metered storage and surface shadows, retire the temporary
candidate switches and align the metered storage range in the render specification. Land the default,
references and registry together using the [exit Sun ruling](../ARCHITECTURE.md#ruling-on-the-exit-sun)
and the [refresh procedure](../../../CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard).
Give APPLE-PRESENTATION and SHOWCASE the landed revision and the matched controls.

## Promoting the integrated exit repairs (WP18)

Apply the [WP8 retake ruling](../ARCHITECTURE.md#ruling-on-the-wp8-retake) after APPLE-PRESENTATION WP24, WP25
and WP26 and ATMOSPHERE WP21 and WP22. Use the resolve that passed the opaque crossing, with its
held-dusk inspection and capture-off cost pair. Compare the current registered default, each producer selection
and the combined selection where they differ. Use WP17's sample identities. In particular an SDR-only
change must reproduce the input colour and exposure exactly, and a lighting change must explain its
scene-linear difference before any downstream display difference is accepted. Verify retained exposure
values against the applicable single-producer arm. Use the integrated WP8 checkpoint to review the exit
and the registered valley for exact verification. These scenes have different roots.

Inspect the shipping combination at the two west stops, night and the two full-rate transitions, and
the held Chrome fleck positions. Then promote the reviewed defaults, retire temporary selections, and
align the render specification with the display operator that ships. Return the landing revision,
the per-set disposition and the matched controls to SHOWCASE.

## Following the shared receiver light (WP19)

Commit `33d0b7320` moved the end of the opaque forward fragment into `opaque_radiance`, a function that
scene materials and the hull and shore contributions share. The WGSL is unchanged in meaning, and Metal
compiles the new shape to slightly different arithmetic, which moved `apple-tile-native`
([diagnosis](../../../.orchestrate/evidence/APPLE-TILE/main-regression-2026-12-20/README.md)). Under
[the ruling on the shared receiver light](../ARCHITECTURE.md#ruling-on-the-shared-receiver-light) the commit
stays and WP19 refreshes the references, as the owner's planned refresh.

**What is known.** On both recipes' SDR routes, 43 pixels of the approach checkpoint and one or two pixels
of each other checkpoint differ. In scene-linear storage most are single pixels one binary16 step apart,
and 50 pixels on dune crests of the approach checkpoint change by up to 13%. Sample and exposure identities
are equal.

The later commit `2a54df887` skips unreachable blocker radii on the last Sun cascade. With the old forward
fragment it moved 14 approach SDR pixels on each recipe. With the shared receiver light the approach SDR
frame still matched `3155ad0f2` byte for byte on `a12c7e7d6`. Matching pixel counts elsewhere cannot prove
byte equality, and the four Chrome sets were unmeasured on that revision.
[Builder's comparisons](../../../.orchestrate/evidence/APPLE-TILE/WP19/README.md)

**What WP19 absorbs.** Only the effect of `33d0b7320`'s changes under `crates/thrum-render/src`. Hold the
Sun optimization out of both sides of that comparison, then check its effect with shared receiver light
in place. Use two scratch builds from the same claimed revision. Neither reversal lands.

| Build | Only changes from the claimed revision | Required result on both native matrices and all four Chrome sets |
|---|---|---|
| Reversed build | Reverse all of `2a54df887` and all of `33d0b7320` under `crates/thrum-render/src` | Full verifier passes against the pre-WP19 references |
| Control | Reverse only `2a54df887` in full | Every sample matches the claimed revision byte for byte under the existing comparisons |

The reversed build takes back the contact-light return, the open-contact early return and the submerged
Sun path along with the move into `opaque_radiance`. The control keeps all four. This isolates the one
change the ruling allows. Record both comparisons before replacing anything. If either comparison differs,
log the set, sample and commit range and end `BLOCKED` without replacing any references.

**The refresh.** Pair samples by [WP17's identity rules](#reviewing-the-exit-sun-references-wp17). No
identity field and none of the eight exposure words may change in a replaced file. Regenerate only the sets
that moved, with the owner's tools, from the claimed revision. Keep exact equality, the sampling and every
comparison file. Follow the
[refresh procedure](../../../CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard): each replaced
set takes its computed `pin` and a `refresh` naming `ruling-on-the-shared-receiver-light`, `APPLE-TILE` and
`WP19`, and the references and the registry land together. Record the cause and each replaced set's old
and new hash in this module's log and in `ATMOSPHERE`'s, taking the old pin from the registry at the claimed
revision rather than from an earlier log table.

**What WP19 leaves alone.** The forward shader, and every water, air, weather and display file. The owner's
crossing session holds them.

## Winning depth and identity (WP20)

For [T2-CAPTURE WP6](../T2-CAPTURE/DESIGN.md#submitted-depth-and-identity-wp6), the near surface owns
the code and depth where it covers the rear one. Both belong to the rear surface through a cutout.
The [track 15 agreement](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages) covers Apple Tile
and Portable, including WebGPU. WP20 supplies the graph and draw interface in `thrum-render`. A caller
lends it a bounded copy destination for the selected main view before encoding. The result names the
admitted layers, layouts and grid or the reason for refusal. WP6 supplies the live reservation and
receives the bytes. A test can lend the same destination without a running capture session.

**Depth.** Prepare the requested variant before use. Declare the copies as graph reads after the last
opaque draw and before later effects, reconstruction or a native handoff. The source is the forward
view's single-sample reversed `Depth32Float`, clear zero, never the occlusion prepass. A copy needs a
stored, copyable texture even on a day when the ordinary Apple path discards transient depth. Select
that texture consistently for the attachment and its readers. Keep their sampling usages and extend
lifetime through the last reader. Copy the full depth subresource with the depth aspect and padded
rows. Report the active rectangle separately. Depth alone needs no identity target or change to draws.

**Identity.** Keep `SceneSurface::color_formats` and `SceneContribution::draw` as they are. At preparation,
offer a separate optional surface and draw hook for contributors that can write codes. An opaque
contributor defaults to unsupported. Lists, including nested lists, must carry the agreement and
the original order through to their members. A member declaring no opaque draws needs no variant.
If any opaque member lacks one, keep the ordinary draw for the whole list and report identity
unavailable. Depth remains independently requestable. This prevents a legacy winner exposing a
code from behind it. [COOKED-DRAW WP10](../COOKED-DRAW/DESIGN.md#submitted-placements-wp10)
owns adoption. WP20 needs only a generated participant.

For the selected view each participant reports the number of codes it needs and associates its
local indices with opaque primitive keys from that draw. The caller grants disjoint ranges and
holds the rows until submit or discard. The participant receives its base code before recording.
The list forwards each grant only to its owner. WP20 tests this with a caller supplying fixed
ranges. WP6 supplies the bounded allocator and freezes the resulting table.

On an admitted request, sky and built-in camera geometry draw as usual. Store their three colours
and depth. Resume forward drawing with those four attachments loaded, the same viewport, scissor,
bindings and depth rule, and a cleared, unblended `R32Uint` at colour location 3. Draw each participating
contribution here once in place of its ordinary draw. The same fragment writes colour and a nonzero
code after its normal deformation and discard, with [WP3 coverage](../ARCHITECTURE.md#ruling-on-culling-m3).
Depth-writing surfaces without a code must mask any earlier code with zero. Draws that leave depth
alone leave identity alone. Zero with clear depth means sky, zero with occupied depth means unavailable.
Identity therefore includes depth. Neither a depth-equal replay nor a storage write from a fragment
that may still fail depth testing can identify the winner reliably.

**Admission and cost.** With the locked wgpu rules the colour formats in order are `Rgba16Float`,
`Rg16Float`, `R8Unorm`, `R32Uint`. Their costs are 8, 4, 1 and 4 bytes, with the last aligned to 4,
so check four targets and 20 colour bytes per sample against the requested device's enabled limits,
plus format usages and the pipeline layout, before allocation. Refuse the affected observation on
failure and keep the frame renderable. No device feature upgrade. The split costs a store and reload
of the three colours and depth per selected view and one four-byte identity texel per attachment pixel.
It preserves the sky and built-in pipelines and adds no geometry work. Count unique storage including
overlapping generations. Use the existing submission, retirement and loss paths. An ordinary or
colour-only generation pays none of this. An unselected frame in an armed generation uses the
ordinary graph. WP6 measures the complete cost on both targets.

## Closing the Sun leak (WP21)

The owner's visual battery Codex session builds the [rule 1 refresh](../ARCHITECTURE.md#ruling-on-the-filtered-sun-shadow).
Its repair to [ATMOSPHERE's Sun visibility](../ARCHITECTURE.md#seam-ruling-for-atmosphere-wp13) comes first.
Keep the doorway, jamb, contact and open-ground controls with the repair. WP21 changes no shader or
proving-ground content.

**What the diagnosis establishes.** At `moving-v1` tick 196 the guarded trial darkened 1,363 pre-cut SDR
pixels by at most 8/255. All were terrain. At the plane through the mirror sphere's centre, the cone to
the entire solar disc fitted inside a ball enclosed by the mesh with at least 13 cm to spare.
[Bound](../../../.orchestrate/evidence/CLOUDS/player-battery/sphere-bound.json) ·
[Reference on the left](../../../.orchestrate/evidence/CLOUDS/player-battery/sphere-pair.png) ·
[Changed pixels](../../../.orchestrate/evidence/CLOUDS/player-battery/sphere-where.png).
Those numbers describe one trial. They set neither an allowance nor a mask for the repair.

**Isolate the repair before replacing anything.** Start with the final repair commit and the retained
references it inherits. Make one clean scratch control from it. Undo the repair's Sun filter changes,
then only `914071927`'s changes to `crates/thrum-render/src/synthetic.wgsl` and
`crates/thrum-render/src/synthetic/forward/wide_mapped_sun.wgsl`. Preserve all intervening work.
Record the exact diff, revisions, clean-diff and binary hashes, instantiated Wasm, compiler and cooked
root. Use the same pinned tools, content and ordinary selections in both builds.

Compare both builds across the complete registered matrix with [WP17's sample identities](#reviewing-the-exit-sun-references-wp17).
Keep all eight exposure words wherever recorded, including Chrome SDR. On Metal cover both recipes,
the Portable repeat, fixed SDR and scene-linear route, Sun and night stills and both letterbox formats.
In hardware Chrome WebGPU cover all 481 fixed ordinals in each day/night × SDR/scene-linear set.
The control must reproduce every old reference exactly. Chrome retains digests, so recover old pixels
from the control's decoded frames after matching each SHA-256 to its retained record. Compare the
repair's decoded frames with those pixels. Record equal sets too. A first failure or equal counts
cannot establish what happened to the remaining samples.

**Account for each difference.** Keep the per-sample difference masks, counts, signed channel extrema
and reproducible geometry calculation in the WP21 evidence. For each region identify the visible
receiver from the submitted view and the blocking geometry along the submitted Sun direction. Show
that the whole disc is blocked for every changed receiver, by ray coverage or a conservative bound
covering the region. A possible blocker or a blocked centre ray is insufficient. Trace the old excess
and its reduction to filtered direct Sun, through scene-linear colour to the affected output where
applicable. Only darkening is allowed. Check the complement byte for byte, including the open ground
and the sunlit face at tick 206, pixel (707,354) in [the failed trial](../../../.orchestrate/evidence/CLOUDS/player-battery/solar-cone.json).
Count even a one-step change. It qualifies only as the stored result of the same proved reduction.
There is no allowance for incidental rounding as in [WP19](#following-the-shared-receiver-light-wp19).

If the control misses, or any change remains unexplained or outside the ruling, replace nothing.
Log the set, sample, region and commit range and end `BLOCKED`. As WP19 found, another edit can
interact with the old shader alone. Any wider reversal needs a new ruling and a paired control showing
that removing the extra edit alone leaves the repaired output exact across all five sets.

**Land once.** If the final repair passes the full verifier against the old references, the lead drops
WP21. For proved differences use the owner's tools on that repair alone. Replace only changed native
images and Chrome manifests with at least one changed frame digest. Keep fresh capture provenance in
each regenerated manifest. Every unaffected ordinal retains its original digest. Leave all other files,
baseline definitions, sampling and comparison rules intact.
Follow the [refresh procedure](../../../CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard).
Commit the references, run `python3 scripts/exact_baselines.py verify --full` under the `gpu` lock on
the clean candidate and keep its passing record. For each moved set alone commit the guard's computed
`pin` and a `refresh` naming `ruling-on-the-filtered-sun-shadow`, `APPLE-TILE`, `WP21`. Record the cause
and old and new pins from the registry in this log and the Sun producer's `ATMOSPHERE` log. Merge with
the repair as the ruling directs. Never refresh from the broad filter or a scratch build.
