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

A **take** is the durable record of one turn. It holds, by content hash: the build, the rule-set identity,
the content identity, the settings, the start state, the seed, the timed actions, the events, the readings
the turn asked for, and references to its captures. Its manifest lists each part with its hash, and the
take's identity is the hash of the manifest, so an altered part or an edited manifest is refused by name.

Takes live in the project, in a folder Git ignores, and a project's identity is part of each one. A
storage budget in bytes bounds the folder: unpinned takes expire oldest first, a pinned take never expires,
and a pin that would not fit is refused with the reason. A take whose capture has gone still opens, and
says which reference is unavailable.

The experiment's pin becomes a pinned take. Nothing else about the experiment changes: it still rewinds to
the turn's start and never rewrites a file.

### 2. A marker (WP2)

A **marker** is one short line of plain text that names a moment in a take, with an optional point in the
frame. It is safe to paste anywhere: it holds a take's identity, a tick and fraction and a point, and no
path, host name, credential or user name.

Resolving it, through the tool or MCP, in any session with the project, returns what the take holds for
that moment: the capture session and submission, the pair of ticks and the interpolation between them, the
drawn publication, the view, the image's extent, and the point in both pixels and a share of the extent.
What it cannot do, it says: a take that is gone is reported as unavailable and no newer frame is offered in
its place, a marker from another project is refused with both identities, and a point over the sky resolves
with no object. Naming the object under the point is optional enrichment that WP8 adds for 3D and
`GAME-SDK` WP79 and WP80 add for 2D. The marker's text does not change when it arrives.

### 3. Seeing it (WP3)

The tools page, in the browser, plays a take, pauses, scrubs, shows matched stills side by side and offers
a recorded sequence to download, and copies the marker for the frame on screen. It keeps two kinds of
motion apart and labelled: fixed playback, where each tick is a frame, and a realtime capture, which shows
pacing. Two pictures whose cameras differ are shown as unpaired.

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
of the 2D starter, then tick 12 of [`PLAYTEST`'s course](../PLAYTEST/DESIGN.md#the-course), recovered
after a reconnect and after a failed edit. Store and marker behaviour is proved by CPU tests in the crate.
What crosses the tool is proved by a session that ends and another that starts. The browser page is a user
journey a reviewer walks. 3D diagnosis (WP8) waits for the observations `GAME-SDK` WP94 to WP96 need.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Takes** | `PLAYTEST`, `BENCHMARKS`, `LIGHTING`, agents | Mechanism 1, through the crate and the tool |
| **Markers** | Designers, agents, `PLAYTEST` | Mechanism 2: the text, and what resolving returns |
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
