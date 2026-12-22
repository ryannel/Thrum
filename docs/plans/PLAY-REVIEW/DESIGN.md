# PLAY-REVIEW: turns that are kept, markers that point into them, and comparisons a designer plays

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#play-review-and-sharing), whose labels R1 to R6,
P9 and I12 the work packages carry. C02, C07, C10 and C12 in [CONTRACTS](../../design/CONTRACTS.md) bind it.

## The request

The owner, in chat on 20 December 2026: "We want to push hard on making this AI first and AI native. Trying
to get that workflow working as FAST as possible so designers can work with their agents and iterate at
incredible speed around concepts and ideas." And: "I think this process is most effective when we give the
AI agent and the human the same thing to look at when they are building." The owner wants "screen shots,
recorded video and a visual portal where a human can go to explore" and says "we're not going to build a UI
level designer for example." On feedback: "I think this can be as simple as a copy and paste reference to a
point in the simulation." [Decision 10](../VISION.md#decisions) keeps "the existing game SDK, dev link and
game rules authoritative".

## Purpose and scope

An agent changes a game and gives the designer something to play, with stills and motion of the same turn
before and after. The designer pauses at the moment that is wrong, copies one line of text and pastes it
beside their own words in whatever chat they use. A fresh agent with the project resolves that line
through the tool to the exact frame, tick and view, reproduces it, fixes it and shows the comparison again.

**Consumers.** Designers and agents. `PLAYTEST`, which opens a seed in a playable build through a marker
(its WP3). `BENCHMARKS`, which times the loop. `LIGHTING`, for comparing lighting modes (WP7 here).

**What exists**, all `GAME-SDK`'s and all kept: [the experiment](../../sdk/agent.md#repeat-a-turn-from-the-same-tick),
which repeats a turn from the same tick and pairs pictures, with pins that last one connection; saves and
recordings (WP13, WP104); input traces with pixel differences (WP91, WP92); the camera in a trace (WP117);
code reload that keeps the world (WP30, WP90); the tools page and panel (WP29); `thrum mcp` (WP32); the
export (WP27). `T2-CAPTURE` gives submitted images with their session, submission and time records.
`CONTENT-LOOP` WP6 gives the identity of the content a frame drew.

**Commissioned.** A new crate, `thrum-review`, with no GPU dependency, and this module's folder in the
tool.

**Not built:**

- **No chat, comments, upload or account.** A marker is text the designer carries. Nothing is stored about
  what they said.
- **No integration with any agent harness.** The tool and MCP are the interface.
- **No editor.** No level designer and no timeline editor.
- **No second recording format.** A take points at the SDK's recording, save and trace, and adds only what
  ties them to pictures.
- **No development control in a shipped game.** A release cannot open the dev link, read a take or run an
  authoring command.
- **No hosting.** A shareable build is a local folder and a local link. Publishing is a separate act of
  the owner's.

## Mechanisms

### 1. A take (WP1)

A **take** is the durable record of one turn. It holds the build, rule-set identity, content identity,
settings, start state, seed, timed actions, events, requested readings and capture references. Events and
readings match what the experiment supplied, including empty collections. Each project has a stable, opaque
identifier safe to share. The manifest includes it, lists each part with its hash and gives each captured
frame a unique index within the take. The take's identity is the hash of the manifest, so an altered part
or an edited manifest is refused by name.

The indexed frame record keeps the capture session and submission, tick pair and fraction, drawn
publication, view and extent separately from the picture. A missing picture leaves the record intact
and the take opens with that reference marked unavailable.

Takes live in a project folder Git ignores. The budget counts stored bytes, counting a shared part once.
When an addition needs space, expire unpinned takes in creation order until it fits. Pinned takes never
expire. If the existing pins and a proposed pinned turn together exceed the limit, the store refuses
the new pin and reports the budget as the reason.

The experiment's pin becomes a pinned take. The experiment still rewinds to the turn's start and never
rewrites a file. Replay runs the SDK from the retained start with the recorded rules and inputs, producing
fresh tick digests and capture records for comparison with the originals.

### 2. A marker (WP2)

A **marker** names one retained frame in a single line of at most 160 printable ASCII characters. It
encodes a version, the originating project identifier, take identity, frame index, tick and fraction,
and optionally a point as a share of the frame. It contains no path, host name, credential or user name.

The tool and MCP compare the project identifiers offline before looking up the take. A mismatch names
both projects even when the local store has no files from the origin. For a local marker the resolver
verifies the take belongs to that project and reports a missing take as unavailable by identity.
Neither case returns a substitute frame.

The index selects the exact frame record even when two submissions share a paused tick and fraction.
The resolver checks the marker's time against that record and returns the record with any point in
both relative coordinates and pixels of the recorded extent. A point over the sky resolves with no
object. Naming the object under the point is optional enrichment that WP8 adds for 3D and
`GAME-SDK` WP79 and WP80 add for 2D. The marker's text does not change when it arrives.

### 3. Seeing it (WP3)

Under [ruling 4 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15), the loopback tools page
(`tools/thrum-cli/src/tools_page.rs` and `tools/thrum-cli/support/tools.{html,js,css}`) gains an
additive **Review** tab backed by the project's take store on the same loopback origin, leaving
`Entities`, `Profile`, `Settings`, `Network` and existing `/poll` and dev-link messages unchanged.
Because takes live on disk in the project's store, the Review tab lists, plays, pauses, scrubs,
compares, downloads and copies markers across browser refreshes, refused saves, and game disconnects or
reconnects. An empty store shows an explicit empty state, and a frame whose picture blob was removed
shows its retained metadata as unavailable with no substitute frame while keeping marker copy active.

A take records how its frames were captured so three kinds stay apart and labelled in the store, tool
and MCP outputs, sequence downloads and the browser UI:

- **[Sampled stills](../GLOSSARY.md#sampled-still)** (`sampled`): paused committed-tick checkpoints
  (`older_tick == newer_tick`, `fraction == 1.0`) at selected offsets such as `experiment`'s `[0]` or
  `[0, 3, 6, 12]`, never shown as continuous motion.
- **[Fixed playback](../GLOSSARY.md#fixed-playback)** (`fixed`): a deterministic paused-step
  `T2-CAPTURE` submitted sequence of one frame per committed tick over a contiguous span
  (`T_start..=T_end` with `T_start >= 1`, turn offsets `0..=ticks`, `older_tick == newer_tick == T`,
  `fraction == 1.0`, zero omitted ticks), captured by stepping a paused development session one tick
  per `picture` (`costs: true`, `gpu: false`) so every frame carries its `T2-CAPTURE` session,
  submission and camera descriptor. Unlike `T2-CAPTURE`'s unpaused `--capture-fixed` proof-harness
  flag, `fixed` playback never runs an interpolating clock and never claims committed tick `0` (a fresh
  paused session begins at committed tick `1` with [game's tick](../GLOSSARY.md#games-tick) `0`);
  playback advances one frame per tick at the game's simulated tick rate with no runtime pacing claim,
  and a sequence with `T_start == 0`, a missing interior tick, `older_tick != newer_tick` or a
  non-unit fraction is refused as `fixed` playback.
- **[Realtime capture](../GLOSSARY.md#realtime-capture)** (`realtime`): an elapsed-time `T2-CAPTURE`
  submitted sequence (`offscreen` on `mac-metal` or `chrome-webgpu`) driven by monotonic host or
  browser elapsed time while the world runs on its clock. Each frame record keeps its monotonic elapsed
  timestamp from the sequence start beside `older_tick`, `newer_tick` and interpolation `fraction` in
  `[0, 1]`, and the sequence records its total elapsed span, submitted frame count and omitted
  opportunities. Playback and scrubbing follow those elapsed timestamps — holding the active frame
  across any real gap rather than re-timing frames to uniform spacing — and the label states elapsed
  submission pacing without claiming physical display swaps or panel refresh.

An agent records, compares and restores motion takes through `PLAY-REVIEW`'s entries in
`tools/thrum-cli/src/review/` (`thrum takes` on the command line and `takes` in `thrum mcp`, documented
in `docs/sdk/agent.md`):

- **Record** (`thrum takes --record` / `takes` with `operation: "record"`): captures and retains a
  motion take in the project's take store on `offscreen` (`mac-metal`, no display lease) or
  `chrome-webgpu` in either `fixed` (`1..=120` stepped ticks, recording `ticks + 1` contiguous frames
  at turn offsets `0..=ticks` over `T_start..=T_start + ticks` with `T_start >= 1`) or `realtime`
  (`1..=600` submitted frames or up to `10_000 ms` of monotonic host or browser elapsed time), with
  optional setting overrides, timed control actions (up to 32 actions), requested world readings, label
  and pin (`fixed` in `thrum mcp` may also record from an attached paused session).
- **Compare** (`thrum takes --compare` / `takes` with `operation: "compare"`): compares two retained
  takes at a requested turn offset and fraction.
- **Restore** (`thrum takes --restore` / `takes` with `operation: "restore"`): given a retained take
  selector or a plain-text WP2 marker, resolves it offline, verifies that the game's current `rule_set`
  matches the take's `rule_set` before stepping (refusing any mismatch with both rule-set identities
  named), and replays from the retained start state, seed, settings and recording to the frame's
  committed `newer_tick` paused on `offscreen` (`mac-metal`) or `chrome-webgpu`, returning the verified
  committed tick, game tick, world digest, requested world readings and submitted `picture`. Because a
  paused replay submits `fraction == 1.0`, restoring a marker from an interpolated `realtime` frame
  (`fraction != 1.0`, `older_tick != newer_tick`) pauses at `newer_tick` and reports
  `exact_fraction: false` alongside the marker's recorded `(older_tick, newer_tick, fraction)` so the
  paused checkpoint is never mistaken for the marked mid-tick fraction, while offline marker resolution
  returns the exact retained `FrameRecord` and picture.

Alongside its view slot name and pixel `extent`, a frame record carries an optional comparable
**[camera descriptor](../GLOSSARY.md#camera-descriptor)** for the submitted view (in 2D, the camera's
world `centre` and `pixels_per_unit`; in 3D, the view's camera pose and projection once 3D scenes
enter). Comparing two takes at a turn offset and fraction aligns their frames by turn tick offset from
each take's `start_tick` (`older_tick - start_tick` and `newer_tick - start_tick`) and `fraction`, so
two takes of the same turn align at step `k` even when a paused setting edit shifted `start_tick`: they
are **[Paired](../GLOSSARY.md#paired-comparison)** and shown side by side at equal scale only when both
takes supply that offset and fraction with known, matching camera descriptors (view slot, pose/centre,
projection/scale and `extent`). When camera descriptors differ, when either frame lacks camera
parameters, or when one take lacks that offset and fraction, the comparison marks them visibly
**Unpaired** with the reason named and never pairs them as matched before-and-after stills.

From the Review tab the designer copies the WP2 single-line marker for the frame on screen (whole-frame
by default, or with relative point coordinates after clicking a spot on the frame) and downloads the
take's recorded sequence as a self-contained archive (such as a stored `.zip`) holding the available
lossless PNG frames in frame-index order and a JSON sequence manifest with the take identity, capture
mode, frame records, camera descriptors, extents, picture hashes or unavailability, and `realtime`
elapsed timestamps, span and omissions.

### 4. Variants (WP4)

A **variant** is a named set of source changes with the takes made under it. History is replayed only
under its original rules. The same input plan is run again from a compatible start under changed rules as
a separate run, which keeps its own digest and the first tick where it diverged. Switching the playable
variant never overwrites source: the tool builds a variant beside the working tree. A broken save is
refused and the last playable variant keeps running.

### 5. Sharing (WP5)

A portable local playtest is the web export with the take beside it, served from a local link, and a
second clean export with no development part in it. Both start without a checkout, and assets and notices
travel with the export.

## Range and proof

The first range is [the vision's](../VISION.md#creative-development-after-v1): the six-tick steering turn
of the 2D starter, then step 12 (turn offset `12`, [game's tick](../GLOSSARY.md#games-tick) `12`,
`CourseState.tick == 12`, committed tick `T_start + 12`) of [`PLAYTEST`'s course](../PLAYTEST/DESIGN.md#the-course),
recovered after a reconnect and after a failed edit. Store, marker, sequence-mode, camera-pairing,
timeline-scrub, mid-tick restore metadata and sequence-archive behaviour is proved by CPU tests in
`thrum-review`. What crosses the tool is proved by a session that ends and another that starts: WP3
proves recording `fixed` playback and `realtime` capture takes through `thrum takes` and `thrum mcp`,
paired versus unpaired camera comparison at turn offset `12` across baseline `helm.steering = 1.0`, a
lower candidate setting (`0.8`) and a changed camera, and cross-session recovery of the step-12 course
overshoot (matching `examples/helm-course`'s 12-step headless trial on `seed = 0`), world digest and
submitted `picture` from a copied whole-frame marker alone (with no screenshot or object pick, and
across a refused save, an interpolated-marker check and a rule-set mismatch check) on both `mac-metal`
(`offscreen`) and `chrome-webgpu` using isolated scratch copies of `examples/helm-course`. The browser
Review tab is a user journey a reviewer walks in Chrome across empty store, missing picture, refused
save, narrow (`760 px`) resize, play/pause/scrub, `Fixed playback` versus `Realtime capture`, `Paired`
versus `Unpaired` stills, sequence download and marker copy. 3D diagnosis (WP8) waits for the
observations `GAME-SDK` WP94 to WP96 need.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Takes, sequences, comparisons and restore** | `PLAYTEST`, `BENCHMARKS`, `LIGHTING`, designers, agents | Mechanisms 1 and 3: retained takes, agent-facing `fixed` and `realtime` recording, paired/unpaired still comparisons, sequence downloads, cross-session tick restore, and the browser Review tab |
| **Markers** | Designers, agents, `PLAYTEST`, `BENCHMARKS` | Mechanism 2: the text, offline resolution, and marker-driven restore |
| **Variants** | Agents, `PLAYTEST`, `BENCHMARKS` | Mechanism 4 |

**Used.** `GAME-SDK`'s recording, save, trace, experiment, reload, tools page, MCP, export and command
table. `T2-CAPTURE`'s session, submission and time records. `CONTENT-LOOP`'s drawn publication. This
module's files in the tool are its folder `tools/thrum-cli/src/review/` and, from WP1, the experiment's
files under `src/mcp/`, by [ruling 4 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15). No
contract's text changes.

## Risks

- **A take pins an old build.** A marker still resolves, and replay says the build differs and offers the
  variant that made it.
- **Captures are large.** The budget and expiry bound them, and a marker survives its picture.
- **The experiment's files have two owners for a time.** `GAME-SDK`'s open work that touches `src/mcp/`
  (WP109, WP115) is additive and lands by rebase.

## Proof and builder handoff

Register the crate in `.config/architecture.toml`. Add commands and MCP tools only in this module's folder,
through [the command table](../GAME-SDK/DESIGN.md#the-tools-command-table-wp119). Change no recording,
save or trace format. Write each landing's ledger line by
[the five rules](../../design/MATURITY.md#what-a-landing-writes).

## Open questions

None for the owner.
