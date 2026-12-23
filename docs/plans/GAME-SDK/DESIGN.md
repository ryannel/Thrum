# Game SDK: one crate a game is written against

27 November 2026. Revised that day so its core shape can be locked: the core is stated once, with its
invariants, [the reference](#the-reference) gives every public type its methods in one place, and
[an extension map](#the-extension-map) says how each feature it does not build would be added. It replaces the
design of 26 November, and was revised again that day from [a third round of games](#what-round-3-found).
**The owner approved it that day** ([O7](#decisions)) and answered
[the scope questions](#scope-questions-for-the-owner) (O8), and [a fourth round of games](#what-round-4-found)
added to the core without reshaping it. On 28 November, after three failed reviews of WP1,
[a rule's identity](#3-rules-and-the-tick) and [what a resumed phase restores](#4-scenes-phases-time-and-pause)
were settled, as the log records, and a design review that day closed seven places
in the two, which the log lists. [done-when file](DONE.json) ·
log · [module list](../ARCHITECTURE.md#track-7-the-game-sdk) · [glossary](../GLOSSARY.md) ·
the creator guide, whose ambition this module builds ·
[the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design) ·
[the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md)

**The owner approved this design on 27 November 2026** (O7), so builders start, with WP1. The shape that is
locked is [the game at a glance](#the-game-at-a-glance) (one page), [the core](#the-core) and
[the extension map](#the-extension-map). [The worked examples](#worked-examples) are the evidence that the
core reads as a game, and [the scope answers](#scope-questions-for-the-owner) say what the first release
builds.

**On 2 December 2026 the first outside game's nine requirements were planned**
([what it asked for](#what-the-first-outside-game-asked-for)), under O9 to O11. They add the tool, a crate
made ready to publish, the book, hosted play, the dev link and its tools, and they reorder the work packages
so that game is served first. The core, the reference and the worked examples are unchanged.
**Later that day the owner put a game for one player first** (O12): one level, on the Mac and in Chrome, with
no hosting and no co-op. [The work packages](#the-work-packages) were reordered again, so the tool, the
interface and the tools for tuning a crowd come before the match. No item's bar changed, and one work
package, WP31, was added for the dev link's side of a match, which cannot be proved before a match exists.
A design review then moved `thrum mcp` out of WP28 into a work package of its own, WP32, after the tools
page, so that nothing only an agent's connection needs can hold up the inspector the game is waiting for.

## The request

The owner, 25 November 2026: "What I would like you to plan is a high end, intuitive, expressive, readable, SDK
that game developers can use to build new games. this should be what V1 uses ideally and what we will use to
build the swarm game. It's VITAL that we get this right as it's the entire interface that developers and coding
agents will use to build a variety of games. It's the front of the product we're building. So it needs to be as
intuitive, well documented and easy to use as possible." And: "V1 first, Rust only, I'll approve the design."

The owner, 26 November 2026: "We're looking for something that's readable, expressive, intuitive and powerful.
Don't optimise at all for reducing the amount of re-work needed. Let's just find the best possible design."

The owner, 27 November 2026, after four more agents each wrote a whole game against the design: "Let's just be
clear on the dog fooding. It seems like it's complaining about missing features, that's fine. But what we
should be very confident in is our approach and shape of our core SDK design. If we're missing features, that's
fine, as long as we know how we would add them in a delightful way. So let's flesh the plan out enough so
that's clear. And let's bring multiplayer back into scope. Out goal is to lock in the shape of the SDK, not
design every feature."

The owner, 2 December 2026, as the swarm game's session relayed it: "when we miss something we'd expect a
mature trend leading game engine to provide then we give that as a requirement to thrum to support. We're
going to build out and harden thrum through this work. It's a dog fooding exercise." And: "We want thrum to
have an amazing developer experience for people building games. how should thrum be packaged for them in 2026
if we look towards trend modern leading game engines as examples." And, of co-op: "let's get this hosted".

The owner, later on 2 December 2026, as the swarm game's session relayed it: "Let's just do local only for
now. Make your best swarm survival game. Send any SDK work to thrum delivery lead and ask it to priorise it as
you're working on the next milestone which is a working game."

The owner, 10 December 2026, as the lead gave it: "the game-AI plan must become a modern, intuitive and
expressive SDK for 2026", and "make the SDK feel small: the GAME-SDK design is 7,200 lines; the AI surface a game
maker meets should read as a handful of concepts with one clear example per game shape. Do not plan every
feature; settle the base shape and the named expansion points."
[What the owner's four gaps changed](#what-the-owners-four-gaps-changed) is the answer.

The owner, 10 December 2026, after a third round of six games written against the game AI designs, as the lead
gave it: "fold this round in, then approve the game AI base and unpark its work."
[What the third game AI round found](#what-the-third-game-ai-round-found) is what it changed.

The owner, 15 December 2026, on two changes learned from another engine built for AI agents (Talos):
"1. An agent's change-and-see loop. Today a builder waits minutes to hours on compiles and checks before it sees
what a change did. Outcome: an agent changes game code, shaders, scenes or assets and sees the result in the
running game, or in a run without a window, in seconds with a warm cache, on the Mac and in Chrome. This covers
game code too, not only the assets Content loop already reloads. Decide which modules own this (Game SDK,
Content loop, Gate time, Creator or a new one), how far it can go for Rust code, and what it costs. Keep public
semantics and determinism intact. 2. Tracing one input through the game. Outcome: an agent can ask where a key
press or touch went: which handler or UI element consumed it, what the game's rules did with it, and what
changed on screen, at a chosen tick of a replay. It builds on Game SDK's input-only replay (D1) and its
inspector and `thrum mcp` work, without duplicating them."
[An agent's change-and-see loop](#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93) and
[tracing one input through a replay](#tracing-one-input-through-a-replay-wp91-and-wp92) are the answer.

The outcome: a developer or agent who has never seen Thrum builds a small 3D game, a small 2D game and a
networked game from the SDK's documentation alone, and the code reads as plainly as the game it describes. One
structure and one vocabulary across 2D, 3D, single-player and multiplayer; good-looking defaults; mistakes that
explain themselves; every public item documented with an example. And a reader can judge the SDK's shape with
confidence, because the design says how every feature it does not build would be added without bending it.

## Decisions

Each is the owner's. A builder builds what it says and nothing it rules out.

**25 November 2026.**

- **O1 V1 first.** The V1 exit does not wait for the SDK. V1 lands on today's API, SDK work packages then move
  the showcase onto the SDK, and the external swarm-survival game consumes its public API. No work package on the road to the exit waits on this module.
- **O2 Rust only.** Games are written in Rust. There is no scripting layer.
- **O3 The owner approves the design** before any build. Met on 27 November 2026 (O7).
- **O4 First-release scope** ("Planner's default"): 2D queries and sprite animation are in; rigid bodies,
  skeletal animation and audio are out. The owner changed it on 27 November 2026 (O8): audio is in, in its
  small form, and so are 3D collision queries with a kinematic move. The owner changed it again on
  20 December 2026 (O14): rigid bodies in 2D are in. And once more that day (O15): rigid bodies in 3D are
  in, with joints, ragdolls, vehicles, deformables and destruction. Skeletal animation is `ANIMATION`'s,
  planned since 9 December.

**26 November 2026.** The owner answered "Yes I agree" to all four decisions and all ten recommendations of
[the review](../../../.orchestrate/evidence/GAME-SDK/owner-review-2026-11-26.md).

- **D1 Input-only replay, on every device.** A Thrum game's shared rules give the same result from the same
  admitted input on every device, a game played alone included. Each player's presentation uses ordinary
  floats. A state-replicated mode, for private information or an outside simulation, is not built.
- **D2 Authored objects are Rust.** A prefab with editable defaults, typed assets and optional children, and
  one model vocabulary whether a thing is placed or moves. No visual editor.
- **D3 The first character is a player's.** The first steerable thing in a first game belongs to a player,
  stays responsive in a match against fixed scenery, and enters a standard solo, host and join lobby with its
  movement function unchanged. Dynamic interactions use confirmed state.
- **D4 Typed content IDs from day one.** Gameplay content is typed, validated and named by stable IDs from the
  first release. Versioned saves that a later build loads, and data packs a game ships without recompiling,
  are year-one commitments, advertised when they hold.
- **R1** The first playable thing is a character you control. **R2** Written order tells the truth: a rule's
  finished edits, structural ones included, are what the next rule sees. **R3** A game defines a reusable
  thing, changes one detail and attaches another thing. **R4** Portable numbers only where the game's result
  depends on them. **R5** Phases, timers and resources have an owner and a lifetime. **R6** Static and moving
  objects share one visual vocabulary. **R7** Player input, local bindings and prediction eligibility are
  separate. **R8** A co-op choice and a lobby are ordinary things to author. **R9** It is easy to prove the
  game the author meant. **R10** Authored data and saved progress have stable identities.

**27 November 2026.** The owner's words are in [the request](#the-request).

- **O5 The shape is what is locked, not the feature list.** The core is settled and stated in one place. A
  feature may be missing from the first release; how it would be added may not be. Every feature a dogfood
  game missed, or the first release leaves out, has an entry in [the extension map](#the-extension-map) that
  adds names and changes none.
- **O6 Multiplayer is in the first release for 3D games as well as 2D.** Scope question 6 is answered yes.
  Predicted projectiles and contact, and hits judged as the shooter saw them, are answered in O8.
- **O7 The design is approved.** After [round 4](#what-round-4-found), in which the authors of all four games
  would lock the core in (confidence 7, 7, 8 and 8 out of 10), the lead asked: "Approve the core and take the
  recommended scope answers?" The owner, 27 November 2026: "I approve the sdk plan." So the core is locked,
  O3 is met, and builders start with WP1.
- **O8 What the first release builds**, which is the planner's recommendation on each of
  [the scope questions](#scope-questions-for-the-owner), as the owner approved them in O7:
  1. 3D collision queries and a kinematic character move are in, with no rigid bodies. Rigid bodies in 2D
     came in on 20 December 2026 (O14), and rigid bodies in 3D later that day (O15). The queries and the
     kinematic move stay as they are.
  2. Gamepads are in.
  3. Audio is in, in its small form.
  4. Predicted projectiles and predicted contact are not. They come first in the release after.
  5. Hits judged as the shooter saw them are not. They follow 4.
  6. Multiplayer for 3D games is in (O6).
  7. A host with no window is in.
  8. Skeletal animation stays out, and is the first engine module planned after the release.
  9. A text field and scrolling lists are not.
  10. Levels from an editor's file come after the first release.
  11. A profile for every player, kept on each player's own machine, is in.

**2 December 2026.** The owner's words, relayed by the swarm game's session, are in
[the request](#the-request).

- **O9 What a leading engine provides, Thrum provides.** Where the first outside game misses something a
  mature, leading game engine gives its users, it is a requirement on Thrum and the game does not build it
  for itself. Each requirement goes to the module that owns it
  ([what the first outside game asked for](#what-the-first-outside-game-asked-for)).
- **O10 The developer's experience is held to how leading engines are packaged in 2026.** The game's session
  named the comparison: Bevy, for one crate with features and a command-line tool; Godot, for one download,
  templates and export to the web, iOS and the desktop from one place; Unity and Unreal, for templates and a
  build for every platform. That comparison is the session's and the planner's, not the owner's words.
- **O11 Co-op is hosted, so friends play over the internet.** What an agent builds stops at what runs on this
  Mac. Renting a machine, a name, and publishing anything are the owner's steps.
- **O12 A game for one player comes first.** Later on 2 December the owner made the swarm game's next
  milestone a working game played alone: one player, one level, on the Mac and in Chrome, with no hosting
  and no co-op. After WP3 the SDK serves that milestone in this order, which is the game session's reading
  of the owner's words. First the tool for a game in its own repository (R2), with every command the SDK's
  messages name being one a maker has. Then the status display, the level-up choice and the start and result
  pages through `thrum` (R1). Then a guide that stands on its own for each of those (R3). Then the profiler
  and the inspector, for tuning 2,000 enemies (R5). Co-op, hosting and the rest follow. Sound from rules is
  welcome and does not block the milestone. Each work package keeps its bar.

**15 December 2026.** The owner's words are in [the request](#the-request).

- **O13 Fast agent feedback and causal input tracing belong to the SDK.** `GAME-SDK` owns the inner
  change-and-see loop across Rust game code, WGSL [shader hooks](../GLOSSARY.md#shader-hook), `.ron` scenes and
  content, and `CONTENT-LOOP`'s cooked assets in both windowed and windowless (`thrum mcp`) runs on the Mac and
  in Chrome (WP30, WP90 and WP93), and owns causal [input tracing](../GLOSSARY.md#input-trace) over D1
  recordings through `thrum trace` and `thrum mcp`'s `trace_input` (WP91 and WP92). `CONTENT-LOOP` keeps cooked
  assets, watcher and `DevServer` as built; `CREATOR` keeps `thrum-controls`; `COOKED-DRAW` keeps 3D
  `MaterialReload`; `GATE-TIME` keeps merge and main test tiers rather than the inner edit loop; and
  [rulings 18 and 19 of track 8](../ARCHITECTURE.md#seam-rulings-for-track-8) cover the narrow hooks in
  `thrum-render`, `thrum-app` and `thrum-ui`. Public Rust semantics (O2) and D1 determinism stay intact.

**20 December 2026.**

- **O14 Rigid bodies in 2D are in the first release.** The systems demo game asked for them on 19 December
  ([W1](#engine-or-game)), and they were planned and parked under O4. Asked in chat whether to bring 2D
  rigid bodies into scope now, the owner answered: "Yes, build them".
  [`SIM-2D`](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13) builds them in its WP10 to WP13, and a game
  reaches them through `thrum`. The answer was about 2D. It changes O4 and nothing else in the core: a body
  is an addition, as [its entry in the extension map](#the-extension-map) shows.
- **O15 Rigid bodies in 3D are in, now.** The owner, in chat on 20 December 2026, correcting a proposal to
  defer them: "3D rigid-body dynamics - no let's get this in. we need to build for 3d as a first class
  citizen and do it now. Same for rag dolls and all the rest." It is
  [decision 11](../VISION.md#decisions) of the vision and scope document, which asks for "dynamic bodies,
  contacts, joints and the systems they drive" as "part of the public SDK, with the same authoritative
  simulation in headless tests, play and replay", and keeps "existing queries and kinematic movement
  available". [`DYNAMICS-3D`](../DYNAMICS-3D/DESIGN.md) builds them and adds their names to `thrum`, as
  `SIM-2D` WP13 added the 2D ones ([the entry](#rigid-bodies-in-3d-and-what-they-drive)). It supersedes
  "no rigid bodies in 3D" in O4 and O8, wherever this design still says it of the first release.
- **O16 Designers and agents iterate on the same game.** [Decision 10](../VISION.md#decisions): "Keep the
  existing game SDK, dev link and game rules authoritative. Offer first-party creation through the same
  developer interface with public primitives for custom work." Kept turns, markers, seeded trials and
  timings are built by `PLAY-REVIEW`, `PLAYTEST` and `BENCHMARKS` on this module's experiment, recordings
  and tool, through [the tool's command table](#the-tools-command-table-wp119).

**What seven games found.** On 26 November three agents each wrote a whole game against the design as the
review amended it, and the design was rewritten from their reports. On 27 November four more wrote a 2D
platformer, a 3D exploration game, an online 2D swarm survivor and an online 3D arena game against that
rewrite, with scope questions 1 to 3 taken as yes (reports and source in the main checkout under
`tmp/sdk-dogfood-2/`). The swarm survivor's author would choose the SDK (7 out of 10). The other three would
not yet: the platformer (7), the exploration game (5) and the arena game (2), which the first release could
not then put online at all. All seven praised the same core: rules in written order, the typed wall between
rules and the screen, phases, and tests with no window. Round 2 added a controlled character that is
predicted with no code, bots as players and content with validators. Most of what round 2 asked for is a
missing feature, and is in the extension map. Where a report showed the core itself fighting a genre, the
core is changed:

| What fought the game | The core now says | Where |
|---|---|---|
| A talk box that pauses the world could never close, a pause menu could not save, and a pause meant one thing alone and another in a match | A pause is one thing everywhere: the game's clock stands while ticks still commit, so commands, answers and requests are admitted, a save is captured, and a rule marked `.even_when_paused()` runs | [4](#4-scenes-phases-time-and-pause) |
| A save resumed into the scene's first phase, ran the saved phase's enter functions again and restarted its clock | A scene's enter function resumes a phase with its clock, and no phase is entered | [4](#4-scenes-phases-time-and-pause) |
| A ray saw through a hill, and a bolt needed every pier twice, because the level and the colliders were asked separately | Rays, sweeps and moves asked of a space meet the level too. The level alone is what a match runs ahead. One hit type, with normals and a sweep that starts in contact defined | [7](#7-space-and-the-level) |
| A shape written once for the collider and again for the move, with its dimensions guessed | One `move_shape`, in 2D and 3D, given the character's own collider | [7](#7-space-and-the-level) |
| A shot kept its pilot's seat, so whoever sat there next earned its point | A `Player` names one stay in a seat, as an `Entity` names one life of a slot | [5](#5-players-actions-and-control) |
| A spawned thing could not be attached, stored or parented by the rule that spawned it | `spawn` returns its `Entity` at once, and a spawn may say `.under(parent)` | [2](#2-the-world-entities-components-resources-and-prefabs) |
| A cooldown ring, a fade timed to a respawn and a clock on the status display each needed a rule that copied time into a resource | A frame function takes `Tick` and the level, read-only | [9](#9-frame-functions-looks-and-the-interface) |
| Nine parameters on every weapon rule, and ten arguments on the helper they shared | `#[derive(Params)]`: a struct of parameters is a parameter | [3](#3-rules-and-the-tick) |
| Cards chosen mid-fight stole the walk stick, and three level-ups in a second had to be queued by hand | Outside a modal the interface takes no direction input, and a player's open offers queue | [6](#6-commands-offers-and-requests), [9](#9-frame-functions-looks-and-the-interface) |
| Enemies meant to appear off screen appeared on a wide one, because rules cannot read a camera | `Camera2d::exactly(w, h)` shows that rectangle and no more, so a rule may assume it | [9](#9-frame-functions-looks-and-the-interface) |
| A 3D game could not be played online | Nothing in a match knows 2D from 3D, and the first release proves it (O6) | [11](#11-multiplayer-an-opt-in-over-input-only-networking) |

### What round 3 found

On 27 November four more agents each wrote a whole game and judged the core and the extension map apart: an
online 2D swarm survivor, a 2D platformer, an online 3D arena game and a 3D exploration game (reports and
source in the main checkout under `tmp/sdk-dogfood-3/`). Three would lock the core in, with confidence 7, 8
and 7 out of 10. The swarm survivor's author would not (7), because no save was a guest's to keep.

**They read the design of 26 November, not the rewrite above.** The main checkout they worked in had not
been brought up to it. So each friction they ranked was checked against the rewrite. Part was answered there
already, such as a frame function that takes `Tick`, a struct of parameters and a pause that still commits
ticks. The rest is changed here. And they guessed 10 to 55 names each, many of which the design gave in a
section they did not look in, so [the reference](#the-reference) now holds every type once, with its methods.

| What fought the game | The core now says | Where |
|---|---|---|
| A guest earned an unlock and no save was theirs to write | Every save has an owner. `saved` and `save` are the match's, on the host's machine. A **profile** is each player's, on their own machine, written from the result the rules confirm for that player | [10](#10-content-assets-saves-and-settings) |
| A ring could not fill between ticks, and a cooldown could not say how far along it was | A frame function reads the tick's clock two ways: `Tick`, exactly as a rule read it, and `Frame`, the same clock at the picture's own moment. `Timer` and `Cooldown` have `left` and `fraction` | [9](#9-frame-functions-looks-and-the-interface) |
| What a tile map placed had no values, so a prefab held a zero that a second function filled in | `.spawns(glyph, ..)` takes a spawn function given `Placed`, as a player's spawn is given `Joined`. An editor's object brings its fields the same way, and a level may be several maps | [7](#7-space-and-the-level) |
| A predicted shot had one line of syntax and no contract | The function that moves a launched thing has the control function's contract: the same table, its place on the control line, and how the thing ends | [The entry](#predicted-projectiles-and-contact) |
| A pause menu alone had to end the pause to save | A capture is read-only and needs no tick: it reads the world as last committed, and the menu stays open | [10](#10-content-assets-saves-and-settings) |
| One hero's death stopped every hero, because the platformer example used the scene's phase | A phase is for what happens to everyone. Example D keeps dying on the hero, so a second player changes no rule | [4](#4-scenes-phases-time-and-pause), [D](#d-a-precision-platformer) |
| A phase with a length could end only in another phase | `.then_run(rule)`: a rule run once when the time is up, which may ask for a scene | [4](#4-scenes-phases-time-and-pause) |
| A disabled thing could not be found by the rule that brings it back | The `Disabled` filter, and `disable` and `enable` return whether this call made the change | [2](#2-the-world-entities-components-resources-and-prefabs) |
| A ram needed two passes over one query | `Query::pair_mut(a, b)` | [R3](#r3-what-a-rule-may-take) |
| The lobby could not list content, and the host's setup was gone after the first scene | The host's panel and `starts_with` take read-only parameters, and the setup stays a game resource | [11](#11-multiplayer-an-opt-in-over-input-only-networking) |
| A respawn could not face the arena, because a heading is the player's machine's | `PlayersMut::face` | [5](#5-players-actions-and-control) |
| Nobody owned the captured pointer when a menu opened | The pointer follows the input context | [5](#5-players-actions-and-control) |
| An earned level-up ended with its phase | An offer with no expiry stays open until it is answered | [6](#6-commands-offers-and-requests) |
| The camera had no answer for a player with no character | A following rig holds its view, and what a frame function adds plays on top of it | [9](#9-frame-functions-looks-and-the-interface) |

### What round 4 found

On 27 November four more agents each wrote a whole game against this design and judged the core and the
extension map apart: a 3D exploration game, an online 2D swarm survivor, an online 3D arena game and a 2D
platformer, with scope questions 1 to 3 taken as yes (reports and source in the main checkout under
`tmp/sdk-dogfood-4/`). **All four would lock the core in**, with confidence 7, 7, 8 and 8 out of 10, and
they guessed 6 to 35 names each, where round 3's authors guessed 10 to 55. Each named the one change that
would raise its confidence most. **Each is an addition: it adds names, and changes no name and no invariant
of the core** (O5).

| What fought the game | The core now says | Where |
|---|---|---|
| A save was a hand-written mirror of the world: each kept thing was written as its component, again as a field of the save and again as the lines that respawn it, and a capture that left out the disabled wardens compiled and lost them (the exploration game) | A save keeps entities for the game. A field of the save, `Kept<N>`, holds the entities of the prefabs the capture names, each by its prefab's stable name with the components listed, and one call respawns them. The save is still the game's own versioned type | [10](#10-content-assets-saves-and-settings) |
| What a character owns was a hand-written walk of the tree in four places, and a keeper needed a flag and a second rule to be given its first weapon (the swarm survivor) | Ownership reads both ways. A spawn brings children chosen where it is made, so a spawn function returns a character whole; `CharacterSpawned` is the moment a character appears; and `query.under(parent)` reads a parent's children | [2](#2-the-world-entities-components-resources-and-prefabs), [5](#5-players-actions-and-control) |
| A rule that read `PlayerLeft` could no longer read the leaver's score, so each game kept its own table beside `PerPlayer` (the arena game, the swarm survivor) | `PerPlayer::departed(player)`: for the rest of the tick a player leaves in, what their seat held as they left | [5](#5-players-actions-and-control) |
| A stomp was easy to detect and hard to resolve: a sweep gave the point touched and a fraction, so the hero's place was worked out by hand and the rebound began a tick late (the platformer). A bolt's centre at a pier was worked out the same way (the arena game) | A hit says where the mover itself stood at first contact, and what motion it had left | [7](#7-space-and-the-level) |

**Smaller additions of the same kind**, each from a report's ranked friction or its list of guesses:

| What fought the game | The core now says | Where |
|---|---|---|
| A portcullis dropped and could never rise, because a level's recipe only grew (exploration) | What a rule adds to the level it can take away: an addition returns a `LevelPiece`, and `remove(piece)` takes it out | [7](#7-space-and-the-level) |
| Three hands of cards were drawn against one build, because an offer's choices were fixed when it was opened (swarm) | `.choices_with(f)`: a read-only named function, which the scene lists in `deals`, asked when the offer reaches the front of its player's queue | [6](#6-commands-offers-and-requests) |
| A rule could not reach disabled and enabled things together, a query had no optional part, and a sleeper took a second function to put to sleep (swarm, exploration) | The `WithDisabled` filter, a tuple of filters, `Option<&T>` in a query, and `.disabled()` on a spawn | [2](#2-the-world-entities-components-resources-and-prefabs), [R3](#r3-what-a-rule-may-take) |
| Rules two phases share sat under a condition written by hand (swarm, exploration) | `.during(phases)` on a rule or a group, with one phase or several | [3](#3-rules-and-the-tick) |
| A validator could not check a level against the enemies it names (swarm, exploration) | A validator may take `Content<U>` after its record | [10](#10-content-assets-saves-and-settings) |
| A scoreboard handed to the next scene was flattened to an array, and a wall's side was kept as a number (swarm, platformer) | A scene's fields hold a `List`, and a `Side` is world state as any name is | [2](#2-the-world-entities-components-resources-and-prefabs) |
| Whether two hands dealt in two paused ticks are the same hand was not said, and a game that forgot `.even_when_paused()` hung on its first level-up with no message (swarm) | What keys a draw is stated, and a waiting answer under a modal's pause is reported once | [3](#3-rules-and-the-tick), [12](#12-mistakes-that-explain-themselves) |
| What a sweep sees across a respawn was not said (platformer) | A `teleport` starts a new path | [7](#7-space-and-the-level) |
| A host could not continue a saved journey with a friend through the standard lobby (exploration) | `Lobby::standard().continues::<T>(slot)` | [11](#11-multiplayer-an-opt-in-over-input-only-networking) |
| A match in a test took no fixtures, a peer could name its craft and not its pilot, a test could not read content or name a fixture's ID, and a picture could not be let run (all four) | `start_match()`, `my_player()`, `content`, `test_id`, edits a whole table takes, and `advance` | [R6](#r6-tests-and-errors) |
| Names guessed that the reference should have given (all four) | A phase is `Data`; the data derives give `Clone`, `PartialEq` and `Debug`; `insert` replaces; a struct of frame parameters is a frame parameter; a lookup may be asked inside `par_each`; a part given `()` is a socket; `turn_toward`; how a test sets a `Heading` | [R1](#r1-describing-a-game) to [R6](#r6-tests-and-errors) |

**Asked for and not taken into the core**, because each would change its shape or its cost, with where it
went instead:

- **A `List` in a component** (swarm). A component stays `Copy` plain data of a fixed small size. What a
  character owns is its children, read with `under`.
- **A character's own children read by its control function and still run ahead** (exploration). It widens
  what a match runs ahead, so it is [an entry of the map](#smaller-entries), beside depth 2.
- **An event sent from inside `par_each`** (swarm), and **a lobby that takes the game's own rules and frame
  functions** (swarm). Each is [an entry of the map](#smaller-entries).
- **A second way into a phase that is entered again** (arena). Its author would keep the lifecycle as it is.
- **A scene added to the game from a test's own code** (swarm). A checked game keeps every
  function that changes the world in its declared module, so a practice scene is part of the game. A test
  that wants rules of its own builds a sketch.

The entries of the map that round 4 found thin are sharpened where they stand:
[3D space](#3d-space-and-a-kinematic-character) (one terrain that is drawn and stood on, what is placed and
not solid, what a contact's surface is), [gamepads](#gamepads) (a trigger, and which axis is inverted),
[audio](#audio) (its asset kinds, volume and pitch, the listener), [navigation](#navigation-and-path-queries)
(where a path's ends are put, and a path's length),
[predicted projectiles](#predicted-projectiles-and-contact) (a flight ended at a contact) and
[lobby choices for every player](#smaller-entries) (the panel's signature).

### What the game AI round found

On 9 December six agents each wrote a whole game against this design and the three game AI designs,
[NAVIGATION](../NAVIGATION/DESIGN.md), [NPC](../NPC/DESIGN.md) and [ANIMATION](../ANIMATION/DESIGN.md), none of
which is built: a wildlife photography game, an online co-op stealth game, a 2D colony game with raids, an online
racer with AI rivals, an online co-op horde game and a town-life game (reports and source in the main checkout
under `tmp/sdk-dogfood-ai/`). The owner's words for the round: "we don't need to plan every feature, but we need
to have the right base design and know how to expand it cleanly to fill in the features we know we will need
later." **All six found the boundary between engine and game right**, with confidence 7, 7, 7, 6, 6 and 7 out of
10, and each named the one change that would raise it most. Every game guessed its own names for the same
dozen things, which is what this round was for: the names are now chosen, in the three entries
[navigation](#navigation-and-path-queries), [non-player characters](#non-player-characters) and
[skeletal animation](#skeletal-animation), and GAME-SDK WP35 no longer chooses them.

A finding is written as the game and the number of the friction in its report's section 3: W wildlife,
S stealth, C colony, R racer, H horde, T town. The three engine designs each carry the same kind of table for
their own mechanisms.

| What a game could not write, or wrote two hundred lines for | What settles it | Where | Findings |
|---|---|---|---|
| Path following: hold a path, read its corner, ask again when stale, ration searches, step over a link | `Route`, a component the game sets and reads, with `Next`. The engine holds the path | [Navigation](#navigation-and-path-queries) | W1, S2, C3, H3, T3.8, R9 |
| A door needed three pieces, a climber a second mesh, and a flower bed could not cost more | `NavFilter`, `NavArea`, `level.add_gate` | [Navigation](#navigation-and-path-queries) | S1, C6, H2, T3.8 |
| `Slot` meant a save slot and a place to sit | A smart object has spots: `Spot`, `SpotTag`, `Spots` | [Non-player characters](#non-player-characters) | W4, S10, C9, R9, H11, T3.3 |
| Every rule that read a place had to remember the dormant, and a game could not make a character dormant itself | The `Dormant` filter, as `Disabled`; `Asleep` and `KeepAwake`; `Itinerary`; `npcs.wake` and `dormant_within` | [Non-player characters](#non-player-characters) | W6, S6, C7, H4, T3.2 |
| Where the engine's passes run in the tick, and whether the checked routes admit them | They are rules of the SDK's own that a scene places in its written order | [Non-player characters](#non-player-characters) | T3.1, C8, W9, R9 |
| An option could not be scored for each target, held by the game or called done, and "think now" died with the tick | `options.score(o).about(e)`, `Choice::hold`, `Choice::done`, an event's `#[about]` field | [Non-player characters](#non-player-characters) | S3, T3.4, W7, C5, R9, H11 |
| A claim answered a tick late, and a spot was not offered to its own holder | `spots.claim` answers at once in a rule | [Non-player characters](#non-player-characters) | C4, T3.3, S3, R9 |
| Scent, a grudge and a shouted position needed a second memory; a bark and a twig were one noise | `PerceptsMut::note`, `NoiseKind`, `Visibility`, `percept.in_view` | [Non-player characters](#non-player-characters) | W5, S4, S5, T3.6, R9 |
| A flow field restarted on every change and walls only blocked | `FlowField::over(AGENT).through(LAYER, cost)`, and a field that keeps answering while it settles | [Non-player characters](#non-player-characters) | C2, H1 |
| Three markers for "where the players are" | One `Interest` component and one `scene.interest(..)` line, with the radii checked | [Non-player characters](#non-player-characters) | W2, H8, S, C7 |
| Why a character did something was for tools only | `Why<O>`, a frame parameter and a test call | [Non-player characters](#non-player-characters) | C5, R, H, T3.10, W |
| The skeletal entry still played a clip with a speed and a blend by hand, and an activity had no home | `Model::rig(..).locomotion(..).activity(..)`, and `Activity`, `Stance` and `LookAt` written by rules | [Skeletal animation](#skeletal-animation) | W8, S7, T3.5, H5, R9 |
| A wall was a level piece and an entity, kept in step by hand | A collider that is `.solid()` | [Solid entities](#solid-entities) | C1, H's barricades, S1 |
| Twelve craft and four seats; a control function moves one character, and craft must be resolved together | `Driven<A>`, `.also_drives`, `.moved_together(..)` | [Driven characters](#driven-characters-and-moves-resolved-together) | R1, R2, R5 |
| A restored save held entity references that pointed at nothing, and none of the engine's AI state | `respawn` remaps kept `Entity` values, and `AiState` is a thing a `Kept` lists | [Smaller entries](#smaller-entries) | W3, S, C, T3.9 |
| One guard's glance depended on the guards before it in the loop | `Random::for_entity` in any rule | [Smaller entries](#smaller-entries) | S10, T, C |
| The nav agent and the kinematic move were written twice | `Move3d::as_agent(AGENT)` | [Navigation](#navigation-and-path-queries) | H6 |

**Not game AI, and left to this module's own planning.** The racer's remote craft drawn a round trip late (R3),
a rule's write declared predictable (R8) and a scene resource made from the scene's value (R7); the horde's
[hits judged as the shooter saw them](#hits-judged-as-the-shooter-saw-them), already an entry; the colony's game
speed (C12); and the content, test and 3D-box gaps each report lists under its smaller points.

### What the second game AI round found

On 10 December six agents again each wrote a whole game against this design and the three game AI designs, with
no sight of the first round: the same six kinds of game (reports and source in the main checkout under
`tmp/sdk-dogfood-ai-2/`). **All six found the boundary right again**, and all six named routines, the scored
choice, spots, `Why`, advice and determinism among what they would fight to keep. Confidence was 7 for five
games and 6 for the horde game, and each named the change that would raise it most. The owner's instruction for
folding them in, as the lead gave it: "Take what makes the base right and small; reject or defer the rest, with
a sentence why. Settle the base-type decisions now, because they are cheap now and breaking later. Keep the
common case small: a default character should still be one line."

[The module list](../ARCHITECTURE.md#the-second-dogfood-round) has the whole round on one page: what was taken,
what was left and why. This table is the SDK's words for what was taken. A finding is the game's letter and the
number of the friction in that report's section 3, and "V" is its verdict.

| What a game could not write, or wrote by hand | What settles it | Where | Findings |
|---|---|---|---|
| A game's step leaked its `Steer` or its look when it was interrupted, and every step named the same `.on_end` | A step sets its wants through `StepRun`: `step.steer(..)`, `step.look(..)`, `step.act(..)`, `step.stance(..)`, `step.gesture(..)`, `step.reach(..)`. Every ending gives them back | [Non-player characters](#non-player-characters) | W1, R3, S6 |
| A bedded deer snapped upright when startled | `.exit_with(GET_UP, seconds(1.4))` on a step, played on every ending before the next thing begins | [Characters at a glance](#characters-at-a-glance) | W1, WV |
| Five things moved a body beside `npc::walk`, each by an invented flag | One rule for who moves a body. `Steer::by_game()`, or a step that takes its character's transform, hands the body to the game and back | [Non-player characters](#non-player-characters) | HV, H3, H8, W8, S2 |
| A ladder or a door in the middle of a routine was a state machine beside it | `scene.crossing(LADDER, routine)` and `scene.at_gate(BOARDED, routine)`, each with a default that needs no line | [Navigation](#navigation-and-path-queries) | S2, H3, T9 |
| A guard chased a thief through a wall, because a target was an entity's true place | `options.score(o).about(percept)` makes a known target, and a step that reaches it unseen fails as `Lost` | [Non-player characters](#non-player-characters) | S1, SV |
| Calling for help took three hops; a bell could not name a place; a bottle's shards had to outlive it | `Noise::..telling(percept)`, `Percept::at(p)`, a percept that outlives its entity as a place | [Non-player characters](#non-player-characters) | S4, W9 |
| Sixty lines of attach and detach for every haul, and a detach before each death | `Step::pick_up(..)` and `Step::put_down()`: the routine holds the carried thing and puts it down however it ends | [Non-player characters](#non-player-characters) | C1, CV |
| A roost was lost when the routine that found it ended; a shopper browsed at a shut counter; the spot scored was not the spot claimed | `.kept()` on `use_spot`; a lost spot fails the routine; `.about(spot)` and `Step::use_spot(Target::chosen())`; `spots.evict(spot)` | [Non-player characters](#non-player-characters) | H6, T4, C5, T6, W7 |
| A glance or a wave was an option that churned every workplace, or a rule that fought the routine for `LookAt` | An overlay: `.overlay(notices)` beside `.think(day)`. `LookAt`, `Gesture` and `ReachFor` have one writer and three levels | [Characters at a glance](#characters-at-a-glance) | T2, TV, W5 |
| No step picked a pace or a filter; brutes queued behind shamblers; one rule between two passes meant listing every pass | `Pace` on a step and a `Steer`; the nav agent and filter on `Steering`, `.with(filter)` on a step; `Steering::..priority(n)`; `npc::standard().after(Pass::Senses, rule)` | [Characters at a glance](#characters-at-a-glance), [non-player characters](#non-player-characters) | W2, W4, H7, H5, S5, W3 |
| The course kernel decided the pass and took no input | The game writes a course want, `Steer::pass(e, Side::Left)`, and reads a `CourseAnswer`. The view along the course is ready before the think function | [Driven characters](#driven-characters-and-moves-resolved-together) | R1, R2, R4, RV |
| `routines.start` took a name nothing declared; a rule could not hear how a routine ended; a step's event could not name what it found | `scene.routine(NAME, ..)` for a `RoutineName`; `Events<RoutineEnded>`; `Step::emit_with(f)` and `step.send(event)` | [Non-player characters](#non-player-characters) | C8, C10, H4, S6, S7, T7 |
| A stealth meter needed four think passes a second and sixty lines | `Senses::..every(d)`, `Sight::..follows_look()`, a defined `strength`, `percept.in_view_since()` | [Non-player characters](#non-player-characters) | S3, W11 |
| A grudge and a glance had one lifetime; a scream could not wake a nest | `.remember(n, d).kind(FEUD, d)`, `PerceptsMut::forget`, `Hearing::of(K).wakes()`, `Events<Dozed>` | [Non-player characters](#non-player-characters) | R12, T10, H9, C7, T3 |
| A director's ask had to be about some character, and the brief was gone when the answer came | `asks.ask_world(brief)`, and `advised.read()` gives the brief with the answer | [Advice](#advice-from-outside-the-tick) | C9, H, R |
| What became of a rival's mind when a person took its craft was unsaid | A person in the seat holds the choice and ends the routine; `Away::Driven` leaves a dropped person's character to its own mind | [Driven characters](#driven-characters-and-moves-resolved-together) | R5 |
| Tests asserted on substrings of `Why`, and an overlay needed a `Why<O>` for each enum | `Why` gives named values as well as lines, and `Whys` gives the lines of any character | [Non-player characters](#non-player-characters) | S9, R10, C10, T, W10 |
| The 2D forms of the calls, a flyer's words and a prefab's first choice were guesses | Written down: the 2D line of each reference block, `Group::air`, `Steering::flyer`, `Choice::starting(o)` | [Non-player characters](#non-player-characters) | C6, W6, H, R14 |
| "This rival misjudges this bend" shimmered, because a keyed draw changed every tick | `random.for_entity(e).keyed(key)`, which holds for as long as the key does | [Smaller entries](#smaller-entries) | R11, S |

**Not game AI, and left to this module's own planning**, as in the first round: the predicted hero that a crowd
cannot hold (H1), which is [depth 2](#predicted-projectiles-and-contact)'s; a rule's local value, a formatted
`Text`, game speed between pause and the tick rate, a resource made from settings and a seeded `Random` (T, C,
W); a box room for a test with no model (S); and a word for streaming regions (W). **Not this module's at all:**
four seats and the three axes of a frame, which are SESSION's and owner decision 64 (R6), and a guided move that
stops a craft for the rest of the tick on contact (R7), which is SIM-3D WP6's and is named to the lead.

### What the third game AI round found

On 10 December six agents wrote the same six kinds of game a third time, with no sight of the earlier rounds
(reports and source in the main checkout under `tmp/sdk-dogfood-ai-3/`). **All six gave the base 7 out of 10,
found the boundary right and would lock the base.** What they praised most was what the second round added:
course wants, known targets, the overlay and exit activities. What was left was mostly contracts nobody had
written at the edges, so each game guessed them. The owner's instruction, as the lead gave it: "Judge each
finding on its merits for the best system in 2026. Take what makes the base right and small; reject or defer
the rest, with a sentence why. Keep the common case small: a default character should still be one line."

**The common case is unchanged**: `npc::standard().think(choose)` and `Steering::walker(1.6)`, and the five
words of [characters at a glance](#characters-at-a-glance). [The module
list](../ARCHITECTURE.md#the-third-dogfood-round) has the whole round on one page: what was taken, what was
left and why. This table is the SDK's words for what was taken. A finding is the game's letter and the number
of the friction in that report's section 3, and "V" is its verdict.

| What a game could not write, or guessed | What settles it | Where | Findings |
|---|---|---|---|
| Every function a step calls was handed something different in each game | `StepView`, the one read-only view they all take: `me()`, `about()`, `place()`, `spot()`, `held()`, `link()`, `gate()`, `began()`, `elapsed()`, `value::<T>()` | [Non-player characters](#non-player-characters) | T9, H9, S9, W9 |
| What `RoutineEnded` carries and the shapes of `.on_end(f)` and `emit_with(f)` were guesses, and a pinning creature that was shot never let go | `RoutineEnded { who, routine, ended, step, about, place, spot, held }`; `.on_end(fn(Ended, &StepView, ..))`; `emit_with(fn(&StepView, ..) -> Option<E>)`; a despawn ends the routine as `Interrupted`; `routines.start(..)` answers `Started` or why not | [Non-player characters](#non-player-characters) | S2 and SV, H1, H5, W9, T14 |
| A guard walked back to the bottle he had just looked at | `Step::forget_target()`: the routine says the thing is dealt with | [Non-player characters](#non-player-characters) | S2 and SV |
| "The lamp I chose" was asked for three times, and a count lived in a component, an event and an `.on_end` | A routine value: `Routine::new().with::<T>()`, read as `step.value::<T>()` | [Characters at a glance](#characters-at-a-glance) | R9, T6, C4 |
| A wait, a pace, a filter or a field could not differ from one character to the next | Any argument of a step may be `::from(f)`, asked as the step begins: `Wait::from(f)`, `Pace::from(f)`, `NavFilter::from(f)`, `Field::from(f)` | [Non-player characters](#non-player-characters) | R10, T9, C4 |
| A rule and a step both wrote `Steer`, and an umbrella rule fought the overlay's wave | A rule's write stands under a step's, for every component a step sets, and a rule reads back what shows | [Non-player characters](#non-player-characters) | H6, T5, C7 |
| A startled deer rose as slowly as a rested one | `.exit_with(GET_UP, seconds(1.4)).hurried(SCRAMBLE, seconds(0.5))` | [Characters at a glance](#characters-at-a-glance) | W5 |
| A job that fetches before it works could not keep its bench, and two settlers walked to one meal | `Step::claim_spot(..)`, then `Step::use_spot(Place::spot())` when the fetch is done; `pick_up` claims before it walks | [Characters at a glance](#characters-at-a-glance) | C1 and CV, C3 |
| A bot could not carry `Steer`, so it followed a route by hand with no avoidance | `SteerAnswer`: what the engine works out for a character a control function moves | [Non-player characters](#non-player-characters) | H1 and HV |
| A pin, a march to the cells and a rider were flags the held body's own code had to obey | `Step::hold(e)`, `.carried()` or `.led(Steer)`, `Step::let_go()`; `Holds` in a rule; `Held` on the body. Every ending gives the body back | [Non-player characters](#non-player-characters) | H1 and HV, S7, W3 |
| Reviving a friend was a hand-written enum of timers and claims on the player's character | A rule starts a routine on a player's character: `routines.start(survivor, REVIVE)` | [Non-player characters](#non-player-characters) | H1, T3 |
| A door was two or three things kept in step, named by a `NavGateId` a save could not keep | `Collider3d::cuboid(..).on(WALLS).solid().gate(Gate::of(DOOR))`: one entity, with `Gate` as its state | [Solid entities](#solid-entities) | S1, C6, H3, T11 |
| A gate's lock was fixed when it was added, its state could not be read, and one name served as its kind and its key | `GateKind` and `NavKey`; `gate.lock(key)`, `gate.unlock()`, `gate.is_open()`; `Events<GateOpened>` and `Events<GateShut>` name the gate and who | [Navigation](#navigation-and-path-queries) | H3, S9, T11 |
| A colony had no 1x, 2x and 3x | `Game::speeds([1, 2, 3])` and `request.speed(n)`: more ticks, never a longer one | [Game speed and a day clock](#game-speed-and-a-day-clock) | C2 |
| `game_minutes()` on every other line, tests stepped in seconds to reach nine o'clock, and a day's length could not be a setting | `scene.day(DayClock::lasting(..))`; `hours(2)` wherever a length goes; `.until_hour(hour(15))`; `game.step_until_hour(..)` | [Game speed and a day clock](#game-speed-and-a-day-clock) | T2, C2, W4 |
| Scent was a rule that looped every deer against every walker, outside the sense pass | `Senses::..sense(Sense::of(SCENT).within(90.0).sees(WALKERS).test(downwind))`; `note` answers the `PerceptId` | [Non-player characters](#non-player-characters) | W1 and WV |
| Catch-up was applied after the safe answer, the racing line had no source, and five rivals drove as a train | `Group::course(G).line(racing_line)`; `CourseTrim { pace, bias }` on a craft; `neighbour.room`; an answer that brakes for the bend ahead | [Driven characters](#driven-characters-and-moves-resolved-together) | R2, R3, R7, R8 and RV |
| A person who left took their craft off the grid, and the guided move's places had no names | `.when_leaving(Leave::Driven)`; `CoursePlace`, `Events<Impact>`, `course.put(e, along, offset)`, `place.crossed_seam()` | [Driven characters](#driven-characters-and-moves-resolved-together) | R4, R5 |
| A husk woken far from the players fell asleep on the next tick, and a bell before the rising hour had no stated outcome | `Hearing::of(K).wakes().for_at_least(d)`, `KeepAwake::until(tick)`; `asleep_until` ends when the character wakes, and waking makes it think | [Non-player characters](#non-player-characters) | H8, T4 |
| A town wrote its day three times: for the scorer, for the Dormant tier and for a ledger | `Tiers` with no dormant radius: the people stay Far and their own routines carry the day | [Characters at a glance](#characters-at-a-glance) | T1 in part |
| `Lapsed` named nobody, and a model could name an entity that was never offered | `Events<Lapsed<B>>` gives who and the brief; an `Entity` in an answer must be one its brief named | [Advice](#advice-from-outside-the-tick) | T12, H, C7 |
| An event sent in the act pass and read by no later rule vanished without a word, and a `Choice<O>` no think function scored sat still | Two startup warnings, each naming the rule or the prefab | [Non-player characters](#non-player-characters) | C7, W10 |
| Six small types had no name, a shop could not close its counters alone, and a rule could not make a guard think | `ActivityKind`, `StanceKind`, `GestureKind`, `Limb`, `Pace::new`; `spots.close_tagged(owner, TAG)`; `npcs.think_now(e)`; a read-only `Routines` | [Non-player characters](#non-player-characters) | S9, T8, S5, T3 |
| People in a save pointed at houses the level rebuilt | `respawn` remaps an `Entity` that names a level-built entity by its place in the level's recipe | [Smaller entries](#smaller-entries) | T13 |

**Not game AI, and left to this module's own planning**, as in the earlier rounds: the predicted hero that a
crowd cannot hold (H2), which is [depth 2](#predicted-projectiles-and-contact)'s; other players' craft shown a
round trip late (R6); light that a rule can read (S3), which would make a rule depend on the renderer; ground
dressing a rule can read (W8); a second control function for a second kind of character (W3); events from
`par_each` (H10, C7), already [an entry](#smaller-entries); a sprite's rig in 2D (C5), which is RENDER-2D's;
and the content, level and test words each report lists under its smaller points. **Not this module's at
all:** eight seats (R1), which is owner decision 64 and out of this round's scope; a guided move that stops a
craft on a glancing touch (R5), SIM-3D WP6's; and SIM-2D's cap of 256 shapes in a level (C11).

## Purpose and scope

Thrum's engine modules are built and proved, and each has its own public API: a frame host, a world lane, a
registered simulation, sprite rows, cooked rows, an interface tree, a session, a link. A game written against
them today is mostly plumbing. This module is the front door: one crate, `thrum`, that a game depends on and
nothing else. A game maker writes what the game *is* (its things, its rules, what the player sees) and the SDK
turns that into the engine's registrations, schedules, extraction and hosting. It adds no second engine
underneath: every kind of state keeps the owner it has ([owners](#state-and-owners)).

**Who it is for.** A developer who knows Rust and has never seen Thrum, and a coding agent in the same position.
Agents cannot watch a window, so testing a game without one, replaying a recorded run and getting a picture
from a command are part of the product.

**First release.** What is commissioned here:

1. The game structure: game, scenes with typed arguments, phases, entities, components, resources, prefabs,
   rules and frame functions.
2. Players, typed action maps with input contexts, bound to keys, the pointer, touch and gamepads (O8), a
   controlled character, bots, commands, offers and the standard lobby.
3. 2D space: colliders, queries on the world as it stands, a level's fixed collision loaded from content, tile
   maps, and a character move that reports its contacts. Rigid bodies in 2D (O14), which fall, collide,
   stack and rest and report how hard they met, built in
   [`SIM-2D`](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13).
4. 3D space (O8): the same colliders, queries, fixed collision and character move with a 3 on them, over a
   terrain and solid models, with a camera that pitches and a boom that avoids the level. Rigid bodies in
   3D (O15) are built in [`DYNAMICS-3D`](../DYNAMICS-3D/DESIGN.md).
5. 2D and 3D looks under one vocabulary: sprites and clips cooked from source images, shapes and tile layers;
   cooked models with materials and textures whether placed or moving, sky, Sun, ground and lights.
6. Typed content with stable IDs, a typed asset catalog, saves into and out of a running game, and a profile
   for every player (O8).
7. Audio in its small form (O8): a sound that happens, a sound a thing makes, and music.
8. Settings on the tuning panel; the profiler; the interface.
9. Multiplayer as an opt-in that changes no rule, for 2D and 3D games (O6), with a host that needs no window
   (O8).
10. Tests with no window, recorded runs, pictures from a command, and errors with stable codes.
11. Reference documentation with an example on every public item, guides, templates and a new-game command.
12. The showcase moved onto the SDK, after the V1 exit.
13. One tool, `thrum`, that makes a new game from a template, runs it on the three targets with assets and
    code reloaded, checks it, exports it and hosts it (O9, O10).
14. `thrum` made ready to publish: one dependency line with a version and features, built from its packaged
    crates with nothing patched. Publishing it is the owner's.
15. One book a game maker reads, which stands on its own, with the reference as docs.rs builds it, the kit
    games playable in its pages, and `llms.txt`.
16. Hosted play (O11): a match found by an invite code through a match service, joined from the Mac, Chrome
    and the simulator together, and a seat kept through a drop.
17. A way into a running game for a person and for an agent: an entity inspector, the tick's and the frame's
    profile, settings, network conditions, and an MCP server.
18. Music in layers, and a saved sound heard in the running game.

**Not in the first release**, by the owner's scope (O4, O8) and the engine as built. Each has an entry in
[the extension map](#the-extension-map).

- Skeletal animation as the scope stood on 27 November (O4, O8). Rigid bodies in 3D stood beside it
  here until 20 December 2026 (O15).
- Navigation, and a 3D ground's dressing and scatter.
- Text fields, scrolling lists and sliders (O8), which `GAME-UI` does not build.
- Predicted projectiles and contact, and hits judged as the shooter saw them, which come in the release after
  (O8); host migration.
- A visual editor (D2), levels from an editor's file (O8), a tile with a collision shape smaller than its cell,
  and code patched into a running process. [Code reloads](#code-that-reloads) by a restart that keeps the
  world.
- Water, clouds and weather. `WATERS` and `CLOUDS` are still building.
- The act of publishing. [WP24 makes `thrum` ready](#one-crate-with-versions-and-features), and publishing
  it, its licence and its package's name are the owner's. Until then a game names `thrum` by the repository
  and a revision. A game beside an engine checkout may still reach it by a path, as
  [GAME-SPLIT](../GAME-SPLIT/DESIGN.md) settled.
- Typing an invite code, accounts, matching strangers and host migration
  ([hosted play](#hosted-play-and-invite-codes)). Signing a Mac app and shipping to a phone, which need the
  maker's own Apple identity ([export](#export)).

### Scope questions for the owner

**All answered.** The owner took the planner's recommendation on each, on 27 November 2026 (O7, O8). A "yes"
added work packages, and for two of them an engine module, and changed no shape, which is what each entry of
the extension map shows. [The work packages](#the-work-packages) say where each is built.

1. **3D collision queries and the 3D character move in the first release?** Without them the 3D SDK serves
   showcases and not games, and a 3D match has nothing to run into. **Answered: yes, as queries and a
   kinematic move only, with no rigid bodies** ([entry](#3d-space-and-a-kinematic-character)). It needs a
   deterministic 3D index and fixed collision from meshes and a heightfield, as an engine module of its own:
   `SIM-3D`. Built in WP16 and WP17, with [camera pitch](#camera-pitch-and-rigs), which its entry gives to
   this question.
2. **Gamepads in the first release?** A platformer and a third-person game are played on one. **Answered:
   yes** ([entry](#gamepads)). It needs pad input in the shells, and focus by pad through `GAME-UI`'s
   bindings as built. Built in WP15.
3. **Audio in the first release?** Every dogfood game named it as the gap between a prototype and a game.
   **Answered: yes, the small form** ([entry](#audio)), behind an engine module: `AUDIO`. No agent can hear
   it, so how it sounds waits for the owner's ear, in WP19. Built in WP18.
4. **Predicted projectiles and predicted contact between players in the first release?** A fast
   player-against-player game feels a round trip late without them. The swarm game, a co-op crowd, needs
   neither. **Answered: no, first in the release after** ([entry](#predicted-projectiles-and-contact)):
   it is a declaration on a control line that changes no rule, and only a person playing such a game can
   judge it.
5. **Hits judged as the shooter saw them in the first release?** Only a competitive shooter needs it.
   **Answered: no, after question 4** ([entry](#hits-judged-as-the-shooter-saw-them)). Until then the
   design says plainly that a hit is decided at the shared tick.
6. **Multiplayer for 3D games in the first release? Answered: yes** (the owner, 27 November 2026, O6).
7. **A host with no window?** `SESSION` already hosts headless. **Answered: yes**, as one command in the
   online work package, WP5 ([entry](#smaller-entries)).
8. **Skeletal animation** stays out (O4). Both third-person games read as prototypes without it.
   **Answered: it stays out of the first release**, and is planned first among the engine modules that
   follow ([entry](#skeletal-animation)).
9. **A text field and scrolling lists?** A player's name comes from the system account until there is a field.
   **Answered: no for the first release** ([entry](#text-fields-lists-and-more-controls)).
10. **Levels from an editor's file (LDtk, Tiled, glTF placements)?** Hand-typed tile rows and placement tables
    do not scale past a demo, and D2 rules out an editor of Thrum's own, not reading someone else's.
    **Answered: after the first release, with data packs** ([entry](#levels-from-an-editors-file)).
11. **A profile for every player, kept on each player's own machine?**
    [The core](#10-content-assets-saves-and-settings) gives every save an owner, and a profile is the
    player's. Without it a match's saves are the host's and a guest keeps nothing. The swarm game's long game
    depends on it. **Answered: yes**, in WP13 for a game played alone and in WP5 for a guest, with
    [the entry](#saved-progress-for-every-player) that carries a guest's into a match.

### Physics, animation and audio

Decided by the owner on 25 November 2026 ("Planner's default"), and changed by the owner on 27 November 2026
(O8) and on 20 December 2026 (O14, "Yes, build them").

| | The first release |
|---|---|
| **Physics** | **2D and 3D queries in, rigid bodies in for 2D, and in for 3D from 20 December 2026 (O15), built by [`DYNAMICS-3D`](../DYNAMICS-3D/DESIGN.md).** Within queries: rectangles and capsules beside the engine's circles, and in 3D spheres, capsules and cuboids; a level's fixed collision; and a character move that slides and reports its contacts. Among these nothing pushes anything. A rigid body in 2D is what the engine moves and what pushes: it falls, meets other bodies and the level, bounces, slides, spins, rests and reports each contact with how hard it was ([`SIM-2D`](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13) WP10 to WP13) |
| **Animation** | **Sprite animation in**: a clip a screen plays (`Shown<Sprite>`) and a clip that loops in step for everyone (`Sprite::looping`). **Skeletal animation out**, and first among the engine modules planned after the release |
| **Audio** | **In, in its small form** ([entry](#audio)): a sound that happens, a sound a thing makes, music and three volumes. No effects, no mixing graph |

### What the owner's four gaps changed

On 10 December 2026 the lead named four gaps in the plan the six games had tested, and asked that the surface
feel small. Each change is recorded against its gap. The engine's side is in
[NPC](../NPC/DESIGN.md#what-the-owners-four-gaps-changed) and
[ANIMATION](../ANIMATION/DESIGN.md#what-the-owners-four-gaps-changed). **These names went through the second dogfood round** on the same day, which kept all of them:
[what it found](#what-the-second-game-ai-round-found) is folded into the entries below.

| Gap | What settles it | Where |
|---|---|---|
| 1. Multi-step behaviour is hand-rolled: a choice is one flat enum and a match, and a drink or a search sweep is timers and sub-states | `Routine` and `Step`: what a character does about its choice, as steps with a lifetime and four endings, given to an option by `scene.routine(..)`. The cursor is world state and `Why` shows it | [Characters at a glance](#characters-at-a-glance), [non-player characters](#non-player-characters) |
| 2. Too much plumbing shows: a scene lists seven engine passes in order by hand and a wrong order fails quietly | `npc::standard()` is every pass in the standard order, in one line, with defaults for cadence, commitment, rays, tiers and the group. `npc::minds()` and `npc::bodies()` are its two halves, and the nine passes stay as names. A list written by hand that breaks the order is refused at startup with what would go wrong | [Characters at a glance](#characters-at-a-glance), [mistakes](#12-mistakes-that-explain-themselves) |
| 3. Animation is a generation behind | A rig's motion source is a locomotion set or a motion database, one line of content apart, with a free library for two-legged characters; `Gesture` and `ReachFor` join `Activity`, `Stance` and `LookAt` | [Skeletal animation](#skeletal-animation) |
| 4. Language-model characters are absent | `Advice`: what a slow source outside the tick says, asked by a rule, answered on one machine, admitted as input at a tick and read once by a rule. The engine ships no model | [Advice from outside the tick](#advice-from-outside-the-tick) |
| The surface should read as a handful of concepts | Five words carry a character and four more are met when needed, with one example for each of the six game shapes. The three entries below it are the reference a game maker looks things up in | [Characters at a glance](#characters-at-a-glance) |

**On the size of this document.** It is the contract builders build from, so it holds every invariant and
every refusal. A game maker never reads it: they read the book, whose chapter on characters opens with
[characters at a glance](#characters-at-a-glance) as it stands, and [the game at a glance](#the-game-at-a-glance)
does the same for the whole SDK.

## What a game maker must see

| Cue | Where it must hold | Bar |
|---|---|---|
| K1 A first game is one file and one command, and its first page ends with a character you steer | The 2D and the 3D starter, on the Mac and in Chrome | Godot's "Your first 2D game" and macroquad's first window: nothing to configure before something moves |
| K2 The code reads as the game | Every worked example and template: a scene function reads top to bottom as a description of play, and no line names a device, a frame host, a page, a permit or a schema number | Bevy's `breakout` example, with less ceremony |
| K3 One structure | 2D, 3D, alone and online: the same `Game`, scenes, rules and frame functions. Turning multiplayer on changes no rule | Unreal's gameplay framework, where one set of rules serves a listen server and a client |
| K4 Defaults look finished | A 3D scene that asks for `Sky::clear()` and nothing else gets the physical sky and Sun, shadows, exposure, tone mapping, reconstruction, EDR where the display has it and the governor. A 2D scene gets crisp sprites, drawn in order | The showcase's own look, with no setting touched |
| K5 Mistakes explain themselves | At compile time, at startup and while running, across [the listed mistakes](#12-mistakes-that-explain-themselves), each with a stable code | Rust's own compiler messages: the object, the cause, the next step |
| K6 Every public item is documented with an example that compiles | All of `thrum` | The Rust standard library's reference |
| K7 The docs are enough | A fresh agent builds a small 2D game, a small 3D game and a networked game from the guides alone, then makes a change the guides did not show | The first hour with Godot's or Bevy's getting-started guides |
| K8 The speed is kept | The reference crowd's behaviours at 10,000 bodies, written as SDK rules, beside the hand-written reference; a game links, compiles and prepares nothing it does not use | The engine's own figures, as tripwires |
| K9 A game is proved without a window | Rules stepped, input scripted, entities found and state read in an ordinary `#[test]`; a recorded run replayed in a test; one command writes a picture | An agent can prove a rule, keep a level beatable and look at a frame |
| K10 Nothing is guessed | Every public type a game touches has its methods in [the reference](#the-reference), one place, and every call a worked example makes is there | The dogfood reports' lists of guesses, each closed |
| K11 Nothing bends the shape | Every entry of [the extension map](#the-extension-map) adds names at a named extension point and changes no name or invariant of the core | A feature added a year on reads as if it had always been there |
| K12 From nothing to a game on screen in two commands, in a folder of the maker's own | A Mac with Rust and no engine checkout: the tool installed, then `thrum new` and `thrum run`, on the Mac and in Chrome | Bevy's CLI and Godot's one download: nothing to clone, register or configure |
| K13 A running game can be seen into, by a person and by an agent | Any game run by `thrum run`, on the three targets | Godot's and Unity's debuggers beside a running game, and their MCP servers of 2026 |

## The game at a glance

Fifteen words carry the whole SDK. Each means the same thing in a 2D game, a 3D game, alone and online.

| Word | What it is | In code |
|---|---|---|
| **Game** | The program: its scenes and what holds for all of them | `Game::new("Rockfall").add(rules_module!(crate::rules)).scene(play).run()` |
| **Scene** | One part of the game with its own setup, rules and look: a level, a menu, a match. One runs at a time. A scene is a type, and its fields are what it is entered with | `scenes.go_to(GameOver { dodged: 12 })` |
| **Phase** | One stage of a scene, with its own rules: a countdown, a wave, an intermission | `scene.phase(Stage::Wave).rules((..))` |
| **Entity** | One thing in the world | `entities.spawn(ROCK.at(x, 10.0))` |
| **Component** | A plain piece of data on an entity | `#[derive(Component)] struct Health(i32);` |
| **Resource** | A plain piece of data the world has one of | `#[derive(Resource)] struct Score { dodged: u32 }` |
| **Prefab** | A named, reusable thing to spawn, with its defaults, its variants and its children | `prefabs! { pub const BAT: Prefab = "bat"; }` |
| **Rule** | A function that moves the world on by one tick. Rules are the only code that changes the world | `fn fall(mut rocks: Query<(&Rock, &mut Transform2d)>, tick: Tick)` |
| **Frame function** | A function that runs once for each picture: it reads the world as shown and sets what only this screen shows | `fn status(mut ui: Ui, run: Res<Run>)` |
| **Action** | A named thing a player can do, a field of an action map, bound to keys, pointer, touch and a gamepad | `#[bind(Key::Space)] jump: Button` |
| **Command** | A message a player sends once, such as a menu choice | `outbox.send(PickArena(arena))` |
| **Player** | Who an input came from: a person at a device, or a bot. A game played alone has one | `inputs.of(player).jump.pressed` |
| **Look** | A component the engine draws: `Sprite`, `Shape2d`, `Model`, `Light` | `Sprite::new(art::BAT)` |
| **Content** | A typed record the game's rules read, loaded from a file and named by a stable ID | `waves.get(run.wave)` |
| **Setting** | A named value on the tuning panel | `#[slider(4.0..=14.0, default = 9.0)] run_speed: Num` |

Four sentences hold the model together, and the guides open with them:

1. **Rules change the world, at the tick.** The world is its entities and resources, and nothing else.
2. **Frame functions show the world, at the frame.** They cannot change it. They set what this screen shows,
   and they send input.
3. **Everything that changes the world comes in as input at a tick**: a held action, a command, a player
   joining, a pause, a save restored. That is why a game can be replayed, tested and played online without
   being rewritten.
4. **Everything happens in the order it is written.** A scene function reads top to bottom as one tick, and
   what a line did is what the next line sees.

A feature the SDK gains later arrives as more names at one of [eight extension points](#the-extension-map): a
parameter a rule may take, a parameter a frame function may take, a look, an action kind, a line of a game or
a scene, a kind of input, a kind of asset or content, a command of the tool. None of the four sentences
changes.

## The core

This is what the owner locks. Each section gives **what always holds** and points at the **names** a game
touches, which [the reference](#the-reference) lists once, with signatures. A name that is in neither the
reference nor a worked example is not in the first release.
Each invariant here is a mechanism a builder builds as written
([what a builder may change](#what-a-builder-may-change)).

### 1. A game: one crate, one package, one value

- A game is one Cargo package that depends on `thrum` and names no other engine crate.
  `use thrum::prelude::*` brings the fifteen words and the maths.
- **No type of an engine crate reaches a game through `thrum`.** Each type in a public signature of `thrum`
  is one of three kinds. It is defined in `thrum` or its derive crate, so its methods and its documentation
  are the SDK's. Or it is Rust's own, from `core`, `alloc` or `std`: an `Option`, a reference, a tuple, an
  iterator. Or it is the game's own, standing behind a generic parameter, as the `&T` that `Content<T>::get`
  returns. A type defined in any other crate, such as `wgpu`, `winit`, `thrum-core` or anything else `thrum`
  is built from, is refused wherever it stands: as a return type, an argument, a field, a bound, an
  associated type, a re-export or an alias, and as a type argument of another type. So `Option<Entity>`
  passes and an `Option` of a backend handle does not. The surface guard judges each type as it resolves,
  not as the item spells it.
- **Everything a game writes compiles with no window.** Scenes, rules, frame functions, the interface, cameras
  and looks are plain data and functions. That is `thrum` with its default features off, and what a test, a
  headless host and the rules check use. The default features add `run()`. The `multiplayer` feature, off by
  default, is the only way the network crates enter a game's closure.
  [The features](#one-crate-with-versions-and-features) are listed once.
- **`pub fn game() -> Game` is the one value `main` runs and a test steps.** The templates keep it in
  `src/lib.rs`, so tests under `tests/` reach it as well as tests beside the code.
- **A checked game declares its rules module at the game entry point**, where it constructs the `Game`.
  Add `.add(rules_module!(crate::rules))` to the `Game::new(..)` chain. The macro resolves the Rust path
  at compile time, and the game carries the module's identity into startup. For a separate rules package,
  use its crate path as seen by the game. The declaration resolves that Cargo dependency to its package
  ID and library target in Cargo's resolved graph. The function's defining path identifies that library
  only if its Rust crate name is unique among the targets linked into the game, including the game target
  itself. For separate-package rules, the source checker and the compiler expanding the declaration each
  verify uniqueness against the resolved targets for that build. If two targets share the rules library's
  crate name, the source check records no pass and the declaration gives a build error, including for a
  plain Cargo test. The diagnostic names both packages and targets and asks for a distinct target
  name. For example, the game library can set `name = "arena_game"` in its manifest's `[lib]` table
  and keep its dependency alias.
  With a unique target, the declaration carries its Rust crate name into startup for comparison with
  each registered function's defining path, and keeps the game's spelling for diagnostics.
  The rules check can pass only after checking the declared module's sources against the profile. If a
  marked dependency and the declaration select different sources, the checker must check the declared
  sources or report the disagreement before recording a pass.
  With the declaration, `test()` checks each world-changing function against that module before the first
  tick, even if every registered function comes from elsewhere. Without it, the game is a sketch.
  Function paths establish where a registered function belongs. Only the declaration chooses the module,
  so startup works with the game sources removed.
- **The rules check is judged by what it finds, never by how long it takes.** The 2D profile guard and
  `scripts/test_game_rules.py` run it in every merge's check and in `workspace-tests` on main, beside up to ten
  builders and their checks, so a time limit on a step it starts fails it for the load on the Mac and says
  nothing about the game. The declaration probe's ten-second limit did that from 29 November 2026 and held
  main failing (`rules-entry` timed out after 10 seconds). So no process the check starts, the Cargo builds,
  the probe it links or the probe's run, has a time limit of its own. A game whose `game()` never returns is
  ended by the limit of the command that called the check, as a test that never ends is. The check and its
  suite also build on what an earlier run built: a warm run rebuilds the game being checked, the suite's
  scratch games and the probe, never `thrum` and its dependencies, so the suite costs a merge its cases and not
  a cold build of the engine each run. How the build products are kept, and how concurrent checks from other
  checkouts share them, is the builder's choice within [the storage rules](../../ASSET-LIFECYCLE.md).
- **A game's rules are its `rules` module**: `src/rules.rs`, or `src/rules/` and everything under it, or, in
  a game that is one file, a `mod rules { .. }` block in that file. It holds the game's components, scene
  types, action maps, prefab names and rules. [The check](#8-numbers) builds it on its own, a block lifted
  out of its file as it stands, beside the generated asset catalog and against `thrum` alone, and holds it
  to the portable profile. So a rule cannot call a helper elsewhere in the game.
- **Every function a game registers that runs in a tick, or whose answer enters the world, is defined in that
  module**, checked at startup from each function's path, in `test()`, `run()` and `cargo play --check`
  alike, a sketch in a test apart (below). The check makes a path of the module the module's alone
  (below). Those are the functions registered by these routes and no others: a rule in `scene.rules` or a phase's `rules`; a control function; a spawn function given to
  `scene.players().spawn(..)` or to a tileset's `.spawns(..)`; an enter or exit function of a scene or a
  phase; a condition in `.when(..)`; the function a phase's `.lasts(..)` is given and the rule its
  `.then_run(..)` is given; a save's capture, its condition and its `validate`; each function a scene's `.deals(..)` lists, which are the
  ones an offer's `.choices_with(..)` may be given;
  and the functions a lobby is given in `.starts_with(..)` and `.continues_with(..)`. A registration a
  later feature adds joins this list when it is added
  ([extension point 5](#the-extension-map)).
- **A checked game registers each function as itself, because the check reads the function's
  own type.** A named function's type is its path, and a closure's is the path of the function it is
  written in, so each says its module, the name `rules` being the module's alone (below). A function
  pointer's type says only what the function takes:
  `fn(ResMut<Score>)` is the type of a pointer to `rules::score` and of one to `screens::score` alike. So
  a pointer cannot be checked, and a checked game refuses one at startup on every route of
  the list above, wherever the function it points to is defined, with the route, the pointer's type and
  the step: list the function by its name. A rule chosen while the game runs is each candidate listed
  under its own `when`. **A pointer is a rule in two places, which check no module:**
  [a sketch](#13-tests-without-a-window-recordings-and-pictures), which only `test()` steps, and a test's
  `game.run`, which registers nothing. In both it runs as a closure written there does, and
  [may not take `Random`](#3-rules-and-the-tick).
- **At the root of a game's crate the name `rules` is the module's alone, so a path that reads as the
  module's is the module's.** Rust names a module and a function apart, so a crate may hold `mod rules`
  and, beside it at its root, `fn rules()`. A function `score` declared inside that function's body has
  the path `game::rules::score`, letter for letter the path of a `score` in the module, and it is outside
  the sources the check builds. No program can tell the two apart by path, and one that registers only
  the outside function has no second type to set it beside. So the restriction is on the name, and
  [the check](#8-numbers) holds it: it refuses a game whose crate root declares a function, a constant or
  a static named `rules`, each of which has a body that can hold a function. It asks the compiler, of
  the crate as built, so an item a macro of the game's writes is refused as one written out is. It
  refuses the game whatever the game registers: with the outside function listed beside the module's
  own, alone, or not at all. The message has the item, its line and the step: give it another name. **So a pass says two things**: the module's sources met the profile, and every path that reads as
  the module's names a function in those sources. Both hold of every program `cargo play` builds, a
  browser build, a simulator build and a program that leaves the machine included, because it checks and
  builds the same sources in one go. **`test()` and a program Cargo built alone read the path and do not
  ask the compiler.** A test is not play. A program Cargo built alone rests on its rule sources' last
  pass, as below, and this name is the one thing outside those sources that a pass speaks for: an item
  of that name added to the root since the pass is refused when the check next runs. A module in a
  package of its own is the whole of its crate, so it has no such name to hold.
- **A `Save` type is defined there too, with the older types of its chain.** Every machine carries an old
  save forward when a restore lands, so the conversions are rules' code: the derive calls each one, and the
  module built on its own does not compile without them.
- A value the description gives the world directly (a resource's starting value, a prefab's definition, a
  shared setting's default) is part of
  [the rule-set identity](#11-multiplayer-an-opt-in-over-input-only-networking).
- **Every game that runs has a `rules` module, so every game played has checked rules behind it** (D1). The
  one-file starters keep theirs as a block in the one file, and the templates have `src/rules.rs` from the
  first line. So the first game a newcomer plays records, replays on another device and goes online as it
  stands, and there is no unchecked way to play.
- **`run()` plays only rules the check has passed as they were built.** The check works out **the rule
  sources' digest**: one value over every file of the `rules` module, or the block of a one-file game, and
  the profile they were held to. A pass is recorded against that digest in the game's build folder. The built
  program carries the digest of the rule sources it was compiled from, fixed when it is compiled, with no
  line of the game's code. `run()` refuses before the first tick unless a pass is recorded for that digest.
  `cargo play` checks and then builds, and builds the record into the program, which is how a browser build,
  a simulator build and a program that leaves the machine are made. A program Cargo built alone looks in the
  build folder as it starts. So `cargo run` plays the rules `cargo play --check` last passed. After any edit
  to them, a file read inside a correctly named `mod rules` included, the digest has no pass, and `run()`
  refuses and names the step: `cargo play`, or `cargo play --check`, whose refusal names the line. The same
  digest is the rules' part of [the rule-set identity](#11-multiplayer-an-opt-in-over-input-only-networking).
  `test()` asks for no record: a test is not play, and it steps a sketch too.
- **No build setting chooses a game's rules, so a pass holds for every way Cargo builds those sources.** The
  check refuses conditional compilation anywhere in the `rules` module: `#[cfg(..)]`, `#[cfg_attr(..)]` and
  `cfg!(..)`, whatever they test (a feature, a target, a profile, `test`), in a macro's body too. It refuses
  them from the sources as written, before it builds anything, so a line behind a feature that is off when
  the check runs is refused all the same. The module reaches nothing but `thrum` and Rust's own library, and
  everything it can name in `thrum` is there with `thrum`'s features off and means the same with them on.
  So the same rule sources compile to the same rules under every feature, target and profile, and the
  digest, which is over the sources, says which rules a program plays. **A pass still applies after any
  change of a build feature**, with no new check. What differs between two builds goes where a build may
  choose it: a value `game()` gives the world, such as a resource's starting value or a shared setting's
  default.
  `game()` and the scene functions are outside the module, so a feature may still choose what they
  describe. Every function they can register is in the checked module, and what they describe is in the
  rule-set identity as the program built it, so two peers built with different choices do not start a
  match. A test of the rules is written outside the module, beside `game()` or under `tests/`.
- **A sketch needs only its existing `Game::new(..)` and scene.** Its rules can stay at the top of the
  file and `test()` steps it. `run()` and every `cargo play` command refuse a sketch at startup, and
  `Game::multiplayer` and `play_recording` refuse it in a test. The error names the functions that change
  the world and shows the declaration to add to the `Game::new(..)` chain. For rules in the game's local
  module, it shows `.add(rules_module!(crate::rules))`. For rules in a marked dependency, it uses that
  dependency's Rust crate path as the game sees it. For example, a game that names the `arena-rules`
  dependency `combat` and registers `combat::score` gets `.add(rules_module!(combat))`. Startup recognizes
  the function's defining path `arena_rules::score` once the build has established the target's name is
  unique. Adding the displayed line is the whole repair when the rules are already in place and their
  target is unambiguous. For rules at the top level of the game, the error also shows how
  to move them into `mod rules { .. }` and gives the local declaration.
- A game that outgrows one package may move the module to a package of its own, whose manifest says
  `[package.metadata.thrum] rules = true`. The portable profile and startup registration checks apply to
  the whole rules crate. That package declares no feature.
- **The repository's guard** holds every package in a games repository, under the engine's `templates/` and
  under its `examples/` to `thrum` alone, from WP8
  ([ruling 5](../ARCHITECTURE.md#seam-rulings-for-game-sdk)), with the packages written on the engine's own
  API listed in the registry, each with its reason.

**Names:** `Game` and its lines, in [R1](#r1-describing-a-game).

### 2. The world: entities, components, resources and prefabs

- **The world is `thrum-core`'s registered simulation, and the SDK adds no storage.** The world is its
  entities and resources. Everything the SDK itself must remember about a run (the scene and phase, seats,
  open offers, the pause, the level's recipe) is a resource it registers there, so it is digested, rewound
  and sent to a late joiner with the rest.
- **A component is `Copy` plain data.** `#[derive(Component)]` writes its registration, its stable schema
  identity (from its name and fields, never from a Rust type ID, as C01 requires), its encoding and its
  finiteness check. A resource, an event, a command and a scene's fields hold the same kinds, and each
  such type is `Data` too, so a component sits inside another struct or a save with the one derive:

  | Kind | Types |
  |---|---|
  | Numbers | `bool`, the fixed-width integers, `Num`, `Vec2`, `Vec3`, `Angle`, `Rot3`, `Seconds` |
  | Time | `TickNumber`, `Timer`, `Cooldown`, `PhaseClock` |
  | Names | `Entity`, `Player`, `Id<T>`, `Prefab<N>`, `Layer`, `Mark`, `Part`, `OfferId`, `LevelPiece`, `Side` |
  | Text | `Text<N>`: up to `N` bytes of UTF-8, such as a player's name |
  | Shapes | `Option<T>`, a fixed array `[T; N]` and a tuple of these; a struct or an enum that derives `Data` |
  | In a resource only | `List<T, N>`, a list of at most `N`, which a scene's fields may hold too; `PerPlayer<T>`, one `T` for each seat |

  A `Vec`, a `String`, a reference, a raw float and `usize` are each a compile error that names what to use. A
  `List` is an ordinary value besides, so a rule may keep one as a local between two passes. Long text and
  tables belong in [content](#10-content-assets-saves-and-settings), which rules read and cannot change.
- **A resource has one of two lifetimes, said where it is registered.** `scene.resource(value)` is set to that
  value each time the scene is entered. `Game::resource(value)` keeps its value across scenes. The running
  scene's own value, such as `Level { def }`, is read as `Res<Level>` and cannot be written.
- **An entity is a handle, valid until the entity is despawned.** Entities belong to the scene they were
  spawned in and leave with it. The world holds a fixed number, `Game::max_entities(n)`, because the engine
  reserves its storage once, and a spawn past it is refused with a message.
- **A world gives each name it counts out once.** Four of the names above are made by counting: an
  `Entity`, a `LevelPiece`, an `OfferId`, and a `Player`, which is
  [one stay in a seat](#5-players-actions-and-control). Each count goes up through a run and is never set
  back, at a scene's exit least of all, so a name kept after its thing is gone names nothing from then on.
  A scene's value may hold one from the scene before it, such as the enemy that was beaten, the gate that
  was raised or the bot that was sent off: that thing is gone, so the name finds nothing for as long as
  the new scene runs, whatever the scene spawns, adds to its level or seats. A world started in that
  scene's place [keeps it so](#the-tool).
- **`spawn` returns the entity's handle at once.** The entity itself appears when the rule finishes
  ([section 3](#3-rules-and-the-tick)), so until then the handle can be stored in a component, attached under
  a parent and given to a later spawn as its parent, and nothing else.
- **What the world holds is fixed before the first tick**, from what the game's description shows at startup:
  the signatures of every function the scenes list; every prefab's bundle and every spawn function's return
  type; the SDK's own components; and `Game::component::<T>()` for the rare one none of those shows. Spawning
  a component the list lacks is refused, naming the rule, the component and the line to add.
- **A prefab is a named thing to spawn** (D2, R3). Its name is a typed constant made in a `prefabs!` block and
  nowhere else, and the game gives each name one definition before the first tick: a bundle, or `.variant()`
  of another prefab with changes. A variant follows its base and is resolved at startup.
- **`Prefab<N>` says in its type what a spawn must bring.** `SHOT.at(..)` without its `Shot` and `Velocity` is
  a compile error, so no prefab holds a made-up owner or a zero that means "not set". `.with(c)` means one
  thing everywhere: this spawn, or this variant, has `c`. It brings what the prefab needs, replaces a
  default, or adds.
- **The world remembers which prefab an entity was spawned from**, by the prefab's stable name, and whether a
  definition made it as a child or a part. That is the SDK's own component, so it is digested and rewound
  with the rest. `entities.part` reads it, and [a save keeps entities by it](#10-content-assets-saves-and-settings).
  An entity spawned from a bare tuple has none.
- **No name an author wrote waits for its use to be checked.** Every `prefabs!` block the game's code refers
  to registers itself with the built program at link time (the technique of Rust's `inventory` crate), so the
  SDK knows every declared name before play on every target, with no line of the game listing the blocks. At
  startup each name must have a definition, and each definition's components, assets, children and parts are
  checked, with [the access check](#3-rules-and-the-tick) against every rule. A prefab a content record
  names is checked with the content.
- A bare tuple is still a bundle, and a function that returns a bundle or a spawn is still a good way to
  compute one. A prefab is for what is spawned by name, varied or checked early. A look that needs a
  transform brings one at the origin when the bundle has none.
- **Children.** A child stores a local transform, is drawn and queried at its parent's world transform, and
  is despawned with its parent. A **part** is a child with a name, declared in the prefab: a warden's eye, a
  place on a back. A part with no look is a socket. Entities with no parent pay for no hierarchy. A cycle is
  refused. A reference that is not ownership, such as a target, stays an ordinary `Entity` field.
- **Ownership is written in one line and read in one line.** A definition's children are the same for every
  spawn. A spawn adds its own with `.child(spawn)`, chosen where the spawn is made, from content or from who
  it is for: `calling.prefab.with(hero).at_point(p).child(wand.prefab.with(Weapon::new(id)))`. They land with
  the entity, under it, after the definition's own. So a spawn function returns a character whole, and no flag
  and no second rule arms it. **`query.under(parent)` reads a parent's children**: those the query matches,
  in the order attached, read and written as the query reads and writes, so "this keeper's weapons" is
  `for mut weapon in weapons.under(hero)`. It reads the children the tree holds for that parent, and
  searches nothing else. A part is a child, so `under` finds it.
- **Attaching says where the child ends up.** `keep_local(pose)` cannot fail. `keep_world()` stores the local
  transform that recomposes nearest to where the child stood and **promises a bound, not exactness**
  ([C01](../../design/CONTRACTS.md)): one part in 2^17, exact only where every number on the way composes
  exactly. It is refused, with the tick and with nothing changed, under a parent whose scale through its
  parents is zero or outside 1/10,000 to 10,000, where the result would need shear, or past the bound, which
  is tested on every call. `detach` is held to the same rule.
- **A disabled entity** keeps its components and its place and is skipped by queries, space queries and
  drawing, with its children, until it is enabled. The rule that brings it back finds it with the `Disabled`
  filter, which gives the disabled entities and no others, so a pick-up's restock `Timer` lives on the
  pick-up. `disable` and `enable` return whether this call made the change, as `despawn` does, so two heroes
  on one pick-up take it once. A spawn may say `.disabled()`, so a sleeper is made asleep. The `WithDisabled`
  filter gives the entities a query matches whether they are disabled or not, for the rule that must reach
  both, such as a card answered while its keeper is down.

**Names:** the derives, `prefabs!` and the typed constants in [R1](#r1-describing-a-game); `Prefab`, `PrefabDef`, the transforms, `List`
and `PerPlayer` in [R2](#r2-what-world-state-holds); `Query` with `under` and its filters, `Entities` and `Family` in
[R3](#r3-what-a-rule-may-take).

### 3. Rules, and the tick

- **A rule is a function, and its parameters say what it reads and writes.** A rule is a function of its
  parameters (D1): the same world, input and tick give the same result on every machine and in every replay.
  Nothing a rule can be handed leads to a clock, a file, the network, the window or one player's screen, and
  [the check](#8-numbers) refuses the ordinary ways of reaching round that.
- **Written order (R2).** A scene function is one list. Each tick the SDK walks it top to bottom and runs each
  entry once: a `scene.rules(..)` block's rules in turn, a `scene.players()..control(f)` line for each
  player's character in seat order, and a `scene.phase(p)` block's rules when `p` is the scene's phase.
  `rules` may be called any number of times and tuples nest, so no list is too long to write.
- **While a rule runs, the world stands still around it.** Its own writes to components and resources are in
  place at once. Its spawns, despawns, inserted and removed components, attachments, disabling and changes to
  the level are held until it finishes, so nothing appears or vanishes under a loop.
- **When a rule finishes, everything it did has happened.** The next rule's queries visit an entity the last
  one spawned and not one it despawned, and space queries answer from where things are now. The engine
  resolves structural edits when a tick ends today. The SDK asks core for a barrier after each registered
  system, inside the tick's one transaction
  ([ruling 2](../ARCHITECTURE.md#seam-rulings-for-game-sdk)), and WP1's first item proves it before anything
  is built on it.
- `entities.despawn(e)` returns whether this call is the one that despawns it, so two heroes on one gem count
  it once.
- An event a rule sends is read by later rules of the tick, by frame functions, and by no rule of the next
  tick.
- **The whole tick commits or rolls back as one.** A rule returns nothing or a `thrum::Result`. A returned
  error refuses the tick on every target: the world is as it was before the tick, the game stops with the
  rule's name, the tick and the error, and in a test `step()` returns it and the game can be stepped again.
  A panic is a bug in the game. On the Mac and the simulator it is caught and reported the same way. On the
  browser target, which cannot unwind, the program stops after the SDK's hook has put the rule, the tick and
  the message on the page.
- **What a rule may touch comes from its signature alone.** A signature names components in accesses: each
  `&T` and `&mut T` in a `Query` or a `Single`, and each a control function takes for its character. It names
  resources in `Res<T>` and `ResMut<T>`. **Two accesses of one function conflict when they name the same
  component, at least one writes it, and one entity is reached by both.**
  - **A resource has no entity to tell two accesses apart**, so two accesses to one resource conflict
    whenever one of them writes it. `ResMut<Ledger>` beside `Res<Ledger>`, or twice, in one function, written
    there or inside a `Params` struct it takes, is refused at startup, before any rule is handed either, with
    the function, both parameters and the resource. The SDK's other writing parameters (`Entities`, `Emit<T>`,
    `Scenes`, `PhaseMut<P>`, `PlayersMut`, `LevelMut2d`, `Offers<T>`, `BotInputs<A>`, `Saving`) are each taken
    once by a function, by the same check.
  - Inside one parameter both always reach the same entity, so `Query<(&mut Health, &Health)>` is refused at
    startup whatever entities exist. A writer reads too.
  - Between two parameters the SDK decides from **the sets of components that exist**, not from filters: every
    prefab's set at startup, and each new set when the rule that made it finishes, by a bare spawn, an
    `insert` or a `remove`. A set two parameters of some rule conflict over refuses that tick and names the
    rule, the parameters, the component and the entity. So parameters that match nothing in common need no
    `Without`, and no rule ever starts with an entity two of its parameters could both reach.
  - A control function's own accesses reach one entity, the character its player has, and its queries are
    tested against that entity: at startup, when a rule changes the character's components, and when
    `possess` gives the player another.
  - What a rule looks things up through (`Space2d`, `Level2d`, `Family`, the tree on `Entities`) reads the
    world as the rule found it, so it never reads a value the rule is writing.
- **A struct of parameters is a parameter.** `#[derive(Params)]` on a struct whose fields are rule parameters
  makes one a rule may take, with methods of the game's own, so rules that share work share one line. The
  access check and the read-only bound see through it to its fields.
- **A read-only parameter** cannot change the world: a `Query` or a `Single` with no `&mut`, `Res<T>`,
  `Family`, `Inputs<A>`, `Players`, `Events<T>`, `Tick`, `Random`, `Space2d`, `Level2d`, `Phase<P>`,
  `Content<T>`, `Restored<T>` and `Keep`. A spawn function, a condition and a capture take read-only parameters and
  nothing else, by a bound on the type: what a function may do is fixed by the type it asks for and never by
  how it binds the value.
- **Parallel work is inside a rule.** `query.par_each(..)` runs the closure over the engine's chunks. It
  writes only the entity it is given, and the result is the serial loop's by construction. What a rule looks
  things up through, such as `Space2d` and `Level2d`, may be asked inside it.
- **Cadence and conditions.** `rule.every(seconds(1))` runs a rule once each interval, first at the end of the
  first interval. A rule written in a phase's block counts its interval on
  [that phase's clock](#4-scenes-phases-time-and-pause): from when the phase was entered, and in a resumed
  phase from where the clock had got to. Every other rule, one under `during` included, counts from when
  the scene was entered. `rules.when(condition)` runs a rule or a
  group only in ticks where a read-only function returns true. `rules.during(phase)`, with one phase or a
  tuple of them, runs a rule or a group only while the scene is in one of those phases, where it is written:
  it is for rules that two phases share. A phase block is still where a phase's enter and exit functions and
  its length are said. A cadence that belongs to one thing is a `Cooldown` on that thing.
- **A rule's identity is its function's name**: the path Rust gives a named function, as
  `swarm::rules::spawn_enemies`, which is the path [section 1's check](#1-a-game-one-crate-one-package-one-value)
  reads and the name an error gives the rule. It belongs to the function, not to where or how the function
  is listed. So it is the same in a scene's `rules`, alone or inside a tuple, in a phase's block, under
  `every`, `when` and `during`, as a condition, as an enter or an exit function, as the function a `lasts` is
  given, as a `then_run` rule, and in a test's `game.run`. **None of it is state.** No part of a draw's key
  comes from a table that fills as functions are registered or called, an address, a Rust type ID, the
  order of registration or a hasher of Rust's library, because none of those is the same in every build.
  A rewind, a replay and a game built again have nothing of it to restore.
- **The name, and so every draw, is the same in every build of the same sources by one version of the
  compiler**: a debug build and a release build, every feature set, every target. That is the whole
  promise. Another version of the compiler may spell a path differently, so its program is another build
  ([risk 20](#risks)). Two games made in one program cannot show this, because one program has one build's
  answers. WP1 shows it with draws held as literal numbers in a test that passes in a debug build and in a
  release build, and WP2 with its digests on the three targets.
- **A draw from `Random` is keyed by the game's seed, the game's tick, the name of the function that asks
  and how many times that function has already run inside a tick at that game's tick**, and by nothing
  else. So a function draws the same wherever it is listed, two functions draw apart, a function listed
  twice in a scene draws apart in its two runs of a tick, and a rule added to a scene changes no other
  rule's draws. Across ticks the count is more than nothing only for
  [a rule that runs through a pause](#4-scenes-phases-time-and-pause). So two hands dealt in two paused ticks
  are two hands, and no draw depends on how many empty paused ticks a driver committed. A control function,
  which runs once for each player, is keyed by its player in place of the count, so a match runs it ahead
  for one player alone.
- **Only a run inside a tick is counted.** The count is world state, and only a tick writes it, with the
  entry of a scene that starts a game or that a test's `go_to` makes, which counts as a tick's landing
  does. A function is also run outside any tick, on the world as last committed, in three ways: a save's
  capture and its condition, when a frame function asks through `saves.save` or `saves.can_save`; the
  same capture after the tick of a rule that asked with `Saving`; and what a test runs with `game.run` or
  `TestGame::save`.
  Each such run draws as that function's first run at that world's game's tick, and counts nothing. So
  every read of one committed world draws the same and answers the same, on whichever machine and however
  often. A pause menu that asks `can_save` twice in one picture changes no digest and no later draw, and
  the host whose menu asked stays equal to a peer whose menu never opened. A test's calls, rewound or
  not, leave every later draw as it was.
- **Two functions that take `Random` never share a name.** Rust gives one path to two functions declared
  under one name in two blocks of one function's body, so the key above could not tell their draws apart.
  One program can tell them apart: two registrations are one function exactly when they have one Rust
  type. The SDK asks that question, same or different, which every build answers alike, and nothing of
  the type enters a key. At startup, in `test()`, `run()` and the check alike, it sets beside each other
  all the functions the game's description registers that take `Random`, by whichever route and in
  whichever scene. Two of one name that are not one function refuse the start, before either runs, with
  the path, where each is listed and the step: give one of them another name. A test's `game.run` holds
  the function it is given to the same test before running it, against the game's functions and against
  those that test game has already run: the second of a pair is refused as the error `game.run` returns,
  and the world is unchanged. What a test game has run is the harness's own note, in no digest, and no
  draw reads it. So in one game no two functions ever draw under one name. Two functions of one name
  where either takes no `Random` are left alone, because only one of them draws under it.
- **Only a named function may take `Random`.** A closure has the name of the function it is written in,
  which every closure written there shares, and a function pointer has no name: its type says only what
  it takes, and two functions with one body are one address in an optimised build. Either is a rule like
  any other, [where it is a rule at all](#1-a-game-one-crate-one-package-one-value), until it asks for
  `Random`. Then it is refused, at startup where a scene lists it and as the error `game.run` returns,
  with the callable and the step: write a named function.
- **The tick** is 60 Hz unless `Game::tick_rate` says otherwise. Speeds are written per second and multiplied
  by `tick.dt()`.

**Names:** every parameter a rule may take, with its methods, in [R3](#r3-what-a-rule-may-take); `every`, `when` and `Params` in [R1](#r1-describing-a-game).

### 4. Scenes, phases, time and pause

**Scenes.**

- **A scene is a type and a function.** The type derives `Scene`, and its fields are what the scene is entered
  with. The function describes it: `fn level(scene: &mut Scene<Level>)`. `Scene` alone is `Scene<()>`, for a
  game with one scene. `Game::scene` takes one function or a tuple of functions that describe the same scene,
  which is how a game keeps a scene's rules in `rules.rs` and its screen in `screens.rs`.
- The game starts in the first scene listed, entered with its `Default` value. A first scene with no default
  is a compile error. `game.test_in(scene)` and `cargo play --scene <name>` start elsewhere.
- **Which scene is running, and its value, are world state.** A match's players are always in the same scene,
  and a late joiner is sent it.
- **A tick makes one transition at most**: a change of scene or a change of phase, never both. The tick's
  requests are taken in this order, and the first stands: one an enter or exit function made while the last
  tick's transition was landing; a `request.scene` admitted at this tick; the rules' own, in written order,
  `scenes.go_to`, `scenes.restart` and `PhaseMut::go_to` alike; a phase's `lasts`, which counts as asked after
  every rule. A later request returns `false` and changes nothing, and its caller may ask again in a later
  tick. The rest of the tick's rules still run, in the scene and phase the tick began in, and the transition
  lands when the tick ends. So the rule written first decides, whichever kinds the two requests are.
- **`go_to` returns whether its request stands**, so a rule does once what must happen with the change:
  `if scenes.go_to(Cleared { .. }) { records.keep(&run) }`. `go_to` with the running scene's type and a new
  value leaves the scene and enters it again, which is how one round follows another.
- **A request made while a transition is landing waits a tick.** A `go_to` made by an enter or exit function
  is held, and is the next tick's first request. A held request for a phase lives no longer than its scene:
  asked by an exit function of a scene that is being left, it is refused and nothing is held.
- **Leaving:** the phase's exit functions, then the scene's, then every entity of the scene is despawned.
  **Entering:** scene resources are set, then the scene's `on_enter` functions and its `players()` lines run
  in the order written, then the first phase's clock is set and its enter functions run. All of it happens
  in the tick that asked, so
  the next tick's first rule finds the scene whole.
- A scene's kind (2D or 3D) follows from its camera. A scene needs no camera: without one it shows its
  background and its interface, which is what a menu and a result page are.
- **A frame function asks for a scene with `request.scene(..)`**, honoured only where the running scene says
  `scene.accepts::<Target>()`. In a match the host's request is the one admitted, unless the scene says
  `.accepts_from_anyone::<Target>()`. Anything more particular is a command and a rule.

**Phases.**

- A phase is a value of an enum that derives `Phase`. `scene.phases(first)` gives the scene phases and names
  the one it starts in. A `scene.phase(p)` block is a place in the scene's written order.
- A change of phase is one of the tick's requests and lands when the tick ends: the old phase's exit
  functions, then the new one's enter functions. Going to the phase the scene is in leaves and enters it.
- Rules outside any phase block can run in every phase, subject to their `during`, `every` and `when`
  filters. A frame function and a control function read `Phase<P>`.
  Only a rule takes `PhaseMut<P>`.
- `lasts` takes a time, or a read-only function that returns one, asked once, when the phase is entered, so
  a night's length can come from its content file or the host's choice. Its answer is world state, so the
  function is one of [the checked routes](#1-a-game-one-crate-one-package-one-value). A `lasts` is never
  less than one tick.
- **A phase's clock is world state: two counts of whole ticks.** The first is how many ticks the phase has
  run. The second, kept while the phase has a length still to act on, is how many ticks are left until its
  time is up. Everything that counts from the phase's entry reads the first: `phase.time()`,
  `Tick::in_phase()`, and the interval of each `every` rule in the phase's block. `left()` reads the second.
- **The clock is set as the phase is entered, before the phase's first enter function runs**: no ticks run,
  and the whole length left. A function given to `lasts` is asked at that point. It runs after the exit
  functions of what is being left and, where a scene is being entered, after the scene's own enter
  functions, so it reads what they wrote. It runs before the phase's enter functions, so nothing they
  write changes the length. So an enter function that reads `phase.clock()` gets `time()` of nothing and
  `left()` of the whole length, which is the clock a test reads before the next tick, whether the length
  was written as a time or came from a function. Nothing asks for the length again, so a setting that
  changes while a phase runs changes the next phase entered and not this one.
- **Each tick the phase runs moves the clock once, before the tick's first rule**: one more tick run and,
  where any are left, one fewer left. **The time is up in the first tick whose clock reads none left.** In
  a phase entered with a length of `n` ticks that is the `n`-th tick after the entry, and its rules read
  `left()` as zero.
- **When the time is up, what follows the length happens once, after every other rule of that tick**: the
  phase goes on to `.then(phase)`, or runs `.then_run(rule)`, an ordinary rule which may ask for a scene
  made from the run, such as the next round or a result page. Its request is the `lasts` request, last in
  the tick's order. **From then the clock has no length**: where the rule asks for nothing the phase goes
  on, `left()` is `None`, and the rule does not run again. So `left()` says which of three things is true.
  A time above zero is a length still running. Zero is a time that is up with what follows still to
  come: a rule reads it inside that one tick, and a world
  [resumed with such a clock](#4-scenes-phases-time-and-pause) holds it until its first tick. `None` is no
  length, or one already acted on.
- **A scene has one phase machine**, and a second `scene.phases(..)` is refused at startup. So the tick's one
  transition and `Tick::in_phase()` each mean one thing. A mode that runs beside the phase, such as walking
  and fallen, is a resource, or a component where each character has its own, with its own `Timer` and rules
  under `.when(..)`.
- **A phase is the scene's, so it is for what happens to everyone**: a countdown, a wave, an intermission.
  What happens to one character, such as dying, is that character's own, as
  [example D](#d-a-precision-platformer) keeps it. So a game written for one player gains a second with no
  rule changed (K3).
- **A scene entered from a save resumes its phase with the clock it was saved with, and enters none.**
  `Phase::clock()` gives the phase's clock as one value, a `PhaseClock`, which holds the clock's counts of
  ticks and which a save keeps beside the phase.
  An `on_enter` function of the scene may call `PhaseMut::resume(phase, clock)`: the scene then starts in
  that phase with the clock's two counts in place of a clock set fresh, and the clock moves from there as
  any clock does. So **the phase carries on tick for tick as the phase the clock was taken from would
  have**. The first tick after the scene is entered is the tick that would have come next where the clock
  was taken: the phase's first tick where one of its enter functions took it, the tick after the one a
  rule took it in, or the tick after the last committed where a test or a save's capture took it between
  ticks. In that tick and in each one after, `phase.time()`, `Tick::in_phase()` and the time left read
  what they would have read, an `every` rule of the phase's block runs if it would have run, and the
  phase's time is up if it would have been. So a rule that runs every five seconds, in a phase saved four
  seconds in, next runs one second after the restore, and no reading is a tick late, because none is the
  sum of two rounded times.
  **What follows the length is neither lost nor repeated, and the clock's time left says which.** A clock
  taken with time left, by an enter function included, has it happen in the tick it would have. A clock
  taken by a rule in the tick the time was up holds a time left of zero, because what follows had not yet
  happened when the rule read it. Resumed, its first tick after the entry is a tick whose time is up:
  that tick's rules read `left()` as zero again, and after them what follows happens, once. A clock taken
  after that, between ticks or in any later tick, has no time left, and nothing follows a second time.
  **A scene resumed with a time left of zero stands committed with it until its first tick.** The entry
  lands when its tick ends and what follows waits for the next tick, so between the two the committed
  world holds the phase with no time left and what follows still to come. Whatever reads that world
  reads `left()` as zero: the harness, a frame function, and a save's capture, which reads the world as
  committed and needs no tick. A save taken there keeps that clock as it keeps any other, and a scene
  restored from it has what follows happen once, in its own first tick. So such a clock may be saved and
  resumed any number of times before a tick runs, and what follows happens once, in the first tick that
  does. Only a resume leaves a committed world with a zero: a phase that runs to its time has what
  follows happen in that same tick, before it commits.
  No function is asked again: no phase's enter function, because nothing was entered, and not
  the function `lasts` was given, because the length was fixed on entry. So a phase entered with ten
  seconds and saved four seconds in ends six seconds after the restore, though the setting its length
  came from says twenty by then.
  **`resume` restores the phase's clock and nothing else.** What counts from the scene's entry, which is
  `Tick::in_scene()` and the interval of an `every` rule outside the phase's block, counts from this
  entry, and a `Timer` and a `Cooldown` are the game's own values, which its save brings back.
  Called anywhere else `resume` returns `false` and changes nothing.

**Time belongs to the thing being timed** (R5). All of it is counted in ticks and is world state, so it
rewinds, replays and saves. Coyote time, a jump buffer and a dash are `Timer` windows. A weapon's rate is a
`Cooldown` on the hero that holds it. A phase with a length uses `lasts`. Each says how long it has left and
how far along it is, to a rule and to [a frame function](#9-frame-functions-looks-and-the-interface) alike.
**A time is a whole number of ticks wherever the SDK counts one, and there is one rule each way.** A count
of ticks reads as the nearest time a `Seconds` holds. A length of time `d` (a `lasts`, an `every`, a
`Timer`'s or a `Cooldown`'s wait, `tick.after(d)`, a time a `PhaseClock` is made from by hand) is the
fewest ticks whose time reads at least `d`, and an `every` and a `lasts` are never less than one tick. So
a wait never ends early, a time read from a count gives that count back, and `phase.time() >= d` first
holds in the tick a `lasts(d)` runs out, at 60 Hz as at any rate, whether the phase ran straight through
or was resumed on the way.
**A clock made by hand has no tick rate until a game takes it.** `PhaseClock::at(time).ending_in(left)`
can be written before any game exists. It holds the two times it was given, and `time()` and `left()`
give them back as given. `resume` turns each into ticks at its game's rate, by the rule for a length:
a tenth of a second is one tick at 5 Hz and six at 60 Hz. A clock `phase.clock()` gave holds its game's
counts, so the times it reads give those counts back. A clock made with a time left of zero is one whose
time is up with what follows still to come.
**A save keeps both.** A `Timer` or a `Cooldown` in a save is written as its whole wait and the time it has
left, and comes back with both, so `left` and `fraction` read after a restore what they read at the capture.
A wait of four seconds saved two seconds in comes back half done, and one of eight saved six seconds in
comes back three quarters done, each with two seconds left. One that is idle, ready or finished comes back
so.

**Pause.** A pause is one thing, alone and in a match.

- **Whether the game is paused, and by whom, is world state**, and asking for a pause and ending one are input
  admitted at a tick. Alone the one player may always pause. In a match it is the game's choice:
  `Multiplayer::players(..).pause(Pausing::Nobody)`, the default, `Host` or `Anyone`.
- **The world keeps who holds the pause, and the game is paused while anyone does**
  ([pause holds](#a-match-stays-paused-while-any-screen-holds-it-wp114), planned 20 December 2026). A
  pausing modal is its own player's hold, which only its closing lets go. `Pause::on()` and `off()` work
  one switch that any player who may pause may turn off.
- **While paused, ticks still commit and the game's clock stands.** Two counts are kept apart. **The
  committed tick** is the engine's: it counts every tick the world commits, paused or not, a match is
  numbered by it, and the world's digest covers it. **The game's tick** is what `Tick` gives a rule: world
  state that moves on by one in each tick that is not paused. So through a pause `Tick` gives the same
  number, and every timer, cadence, phase clock and tick-timed animation waits. No held action is read and
  no control function runs. There is nothing to catch up afterwards.
- **A paused tick changes the world only by the input it admits**: a command, an answer, a request, a change
  to the roster, a shared setting's edit, a piece of a save, or the pause's end. One that admits none of them
  runs no rule, marked or not, and leaves every entity, component and resource bit for bit as it was. Only
  the committed tick moves on. So nothing a rule or a frame function reads can tell how many such ticks
  were committed, and the number is the driver's: a match's host commits one each tick, because the match's
  clock is the committed tick, and a game alone commits none and steps a paused tick when input arrives.
- **Two runs are compared at the same committed tick.** The digest covers the committed tick, so it differs
  between a run that committed ten empty paused ticks and one that committed none, while every value in the
  two worlds is equal. [A recording](#13-tests-without-a-window-recordings-and-pictures) holds each input at
  the committed tick that admitted it, which keeps both how many paused ticks its run committed and which
  inputs were admitted together. A replay commits the same ticks, whichever driver made the recording and
  whichever replays it, and its digest equals the run's at every committed tick.
- **What a paused tick does with what it admits:**
  - The roster changes at once. A join's event and character come at the first tick after the pause.
  - **Commands, answers, scene requests and a shared setting's edits are admitted.** A rule marked
    `.even_when_paused()` runs once in its written place if the paused tick admits input and its phase,
    cadence and conditions allow it to run. Such a reader sees two commands admitted together in one
    run, and two admitted in successive ticks in two runs at the same game's tick.
    A command no such rule takes waits for the first tick after the pause and is
    read once then. A waiting answer [holds its player's part in the offer open](#6-commands-offers-and-requests)
    through that tick. The first eligible rule that calls `accept` for its type there reads it once.
    If none does, an expired hand closes with a loss diagnostic and a still-open hand keeps the answer.
  - A scene request lands, and ends the pause.
- **A save is no input, so a pause never stands in its way.**
  [Its capture](#10-content-assets-saves-and-settings) reads the world as last committed, and no tick is
  stepped for it.
- Frame functions run in every picture, so a menu works, and anything that should move while the world waits
  is theirs.
- So what a menu does under its own pause works: quit to the title, save here, restart the level, or end the
  talk whose box holds the pause.
- **A press made while the presser's own screen shows the pause is never read as play**, and one made in play
  is read once ([section 5](#5-players-actions-and-control)).
- `ui.modal(..).pausing()` holds the pause for its player while the modal is open, where this player may
  pause, and is an ordinary modal where they may not. Two players' modals are two holds, and the game runs
  again when the last closes. `scene.unpausable()` is for a scene where a pause makes no sense.

**Names:** a scene's and a phase's lines in [R1](#r1-describing-a-game); `Timer`, `Cooldown` and `PhaseClock` in [R2](#r2-what-world-state-holds); `Scenes`, `Phase` and `PhaseMut`
in [R3](#r3-what-a-rule-may-take); `Pause` and `Request` in [R4](#r4-what-a-frame-function-may-take).

### 5. Players, actions and control

**Actions.**

- **An action map is a struct whose fields are the things a player can do** (R7), and a rule reads it as plain
  fields. `#[derive(Actions)]` also writes a name for each field, `Controls::JUMP`, for the places that name
  an action and do not read it: a test, a key prompt, a camera rig, a remap screen.
- **The bindings on the map are the defaults.** Each player can change theirs, and a player's bindings and
  local settings are kept on their own machine. A field with no `#[bind]` and no `#[sent]` is a compile error.
- **The action maps a game's rules read are its action set**, known from their signatures. It is the same on
  every peer, fixes the layout of the input frame, and is part of the rule-set identity. It must fit
  `SESSION`'s frame: three 16-bit axes, into which the SDK packs every button, `Axis` and `Stick`, and up to
  eight actions of 256 bytes. Every `Heading` and `#[sent]` value of the set travel together, in one action
  that carries the latest of each, which a late or repeated frame leaves standing. So a sampled frame fills
  one of its eight actions at most, and the host, which admits a frame's own actions first, always has
  seven left for that player's commands. Startup refuses a set that does not fit, with the counts and the
  limit.
- **A press is read once: never twice, and never lost while no more presses fall between two admitted frames
  than the count holds**, which is at least three and which the reference states. A button travels as whether
  it is held and a small running count of presses, beside a bit that says the frame was sampled, and the
  world keeps the last count it read. So a frame the session repeats presses nothing; the neutral frame for
  an absent player releases everything and keeps the count; a press on a late frame is read from the next
  that arrives; and a joiner starts its counts from the world's.
- **A pause and play are kept apart where the press is made.** While a player's screen shows the pause, their
  machine counts no press, and a key that goes down then is ignored until it is let go. A key held since
  before stays held. A press made while their screen still showed play is read once, in the first tick after.
- **A `Heading` belongs to the player's machine.** Bound to the mouse, it turns at the frame rate with the
  pointer captured, so a camera that reads it has no delay, and its latest value travels with each tick's
  input, so "forward" in a rule is the way the player was looking. `#[sent]` is for a value a frame function
  works out, such as the direction from a craft to the pointer.
- **A rule may turn a player to face a way, and their machine follows.** `players.face(p, Walk::LOOK, angle)`
  is how a respawn faces the arena. The world keeps a turn for each player's `Heading`, added to what their
  machine sends, and `face` sets it so that the heading reads as `angle` from that rule on. Their own screen
  adds the same turn from the picture that shows that tick, as a cut. So the camera and the rules agree, and
  a frame sampled before the turn moves the heading only by what the mouse did since.
- **The pointer follows the input context.** It is captured while this screen's context has a `Heading`
  bound to the mouse, and free otherwise. A modal turns the context off, so it frees the pointer for its
  buttons and gives it back when it closes, in a match where the world keeps running too. Cards outside a
  modal are worked by local actions while the pointer stays captured. Where a browser asks for a gesture,
  the click that captures is not read as play.
- **Local actions never leave the machine.** `#[derive(LocalActions)]` is for keys only the screen cares
  about: pause, a scoreboard, a card's hotkey. A frame function reads them with `MyInput<Menu>`. A rule cannot
  take them, they are in no input frame, digest or replay, and they are still read while a modal is open.
- **An input context** says which action maps this screen's keys, pointer and touches drive now, so one key
  can jump in play and buy in a shop while the world keeps ticking. A screen has one at a time,
  `Screen<InputContext>`. A shared map with no `#[context(NAME)]` is in `InputContext::PLAY`, and a local map
  with none is always on. A map whose context is off is sampled as idle, and a shared map stays in every input
  frame with the same layout, so a context never changes what a match agrees on. A key that went down while a
  context was off is ignored by it until the key is let go.

**Players.**

- **A player is who an input came from, and who is in the game is world state.** `Players` only looks, and is
  what a frame function, a spawn function and a condition are given. `PlayersMut` changes the roster and is a
  rule's alone.
- **A `Player` names one stay in a seat.** It is a seat and a count of the joins that seat has seen, as an
  `Entity` is a slot and a generation. A value kept after its player left, such as a shot's `pilot`, never
  names whoever sits there next: `players.status(p)` is `Gone`, `PerPlayer::get(p)` is `None` and
  `Query::of_player(p)` finds nothing. `player.index()` is the seat, for a place in a line or a colour.
  A seat's count of joins is the world's and only goes up, in
  [a world started in a scene's place](#the-tool) too.
- `PlayerJoined` is sent once for a player, at the tick they enter the game, to whichever scene is running. A
  later scene finds who is here with `Players`. `PlayerLeft` carries the player and their name, so a rule can
  keep what should outlive them. `PlayerAway` and `PlayerBack` come at the tick of each.
- **`CharacterSpawned { player, character }` is the moment a character appears.** It is sent each time a
  scene's spawn makes a character: for every player here as the scene is entered, for a player who arrives
  later, and for a `respawn`, a bot's as a person's. So what happens once for each character that appears,
  such as opening its line on a scoreboard or granting the levels a late joiner missed, hangs on one event in
  whichever scene the character appears, where `PlayerJoined` comes once for a player. It is read from when
  the character lands to the end of that tick, and one sent as a scene is entered is read through that
  scene's first tick. `possess` sends none: it makes no character.
- `PerPlayer<T>` keeps one value for each seat, such as a score that outlives a character. It returns to its
  default when the seat's player leaves.
- **A rule that reads `PlayerLeft` still finds what the leaver had.** `PerPlayer::departed(player)` gives, for
  the rest of the tick a player leaves in, the value their seat held as they left, read-only. `get(player)` is
  `None` from the moment they go and the seat is at its default for whoever sits there next, so the two never
  mix: a bot's score is filed in the very tick a person takes its seat. From the next tick `departed` gives
  `None`. The world holds the value for that one tick, so every machine and a replay read the same.
- **Seats.** A world has four seats, `SESSION`'s four slots, and `Multiplayer::players` says how many a match
  uses. Which are taken, by a person or a bot, is world state, and `SESSION`'s slot numbers never reach a
  game. A person takes the lowest free seat and a bot the highest. **A person is never turned away for a
  bot**: where bots hold every free seat the person takes the lowest a bot holds, and in that tick the bot
  leaves as any player does. Bots occupy SDK seats without reserving SESSION slots. When constructing a
  listen or windowless host, the SDK passes the upper end of `Multiplayer::players` to SESSION. SESSION
  refuses a newcomer as full at Hello when all eligible slots are taken, including those kept through grace.
  The returning guest’s token reclaims their slot and the SDK continues the same stay on the back event.

**A controlled character** (D3, R1). One line of a scene gives every player a character and says how it moves.

- **A player has one character at a time, and which entity it is, is world state**: the one the scene's
  `spawn` made for them, until `possess` gives them another. `Players::character(p)`, `Me::character()`,
  `Query::of_player(p)`, a camera `following_my_character`, `respawn(p)` and what a match runs ahead all mean
  that one entity. Anything else a player owns, such as a drone, a turret or a shot, is an ordinary entity
  that holds their `Player` in a component of the game's own and is moved by a rule that reads
  `inputs.of(player)`.
- **An entity is one player's character at most, and the `Player` component says whose.** The SDK alone
  gives and takes that component: a character holds its player's for as long as it is their character, and
  a game reads it and cannot spawn, insert, change or remove it. So the component on an entity and the
  answer of `character(p)` never disagree.
- **`possess(p, entity)` moves both or neither**, and returns whether this call made the entity `p`'s
  character, as `despawn` does. Where the entity is alive and is nobody's character, it is `p`'s from the
  next rule on: the SDK takes the `Player` component off the one they had, which stays in the world as an
  ordinary entity, and puts it on this one. Where the entity is another player's character, is `p`'s
  already or is gone, it returns `false` and nothing changes. So when two players reach for one turret in
  a tick the first asked has it, and when one reaches for the other's craft both keep the character, the
  component, the camera and the control they had. An entity that lacks a component the control function
  takes is a mistake in the game, and refuses the tick.
- **`spawn`** takes a prefab or a function. The function may take `Joined` (who it is for) and any read-only
  parameter, so it can place the character at a level's start or in a line. It runs for each player already
  here when the scene is entered, in seat order, each finding the characters spawned before it, and for each
  who arrives later. The character is given that `Player` as a
  component. It makes world state, so it is defined in the `rules` module. A scene has one.
- **`control`** takes a function whose `&T` and `&mut T` parameters are components of that one character, with
  `&A` for that player's action map. It is the character's whole movement: it writes the pose itself. It runs
  where its line is written, once for each player's character.
- A character is despawned when its player leaves. While a player is away their character stays under idle
  input, unless `when_away` says otherwise. `players.respawn(player)` runs the scene's spawn for them again:
  it brings back a character a rule despawned, and takes the place of one that still lives.
- **A scene may have further `players().control(..)` lines, each `.during` another phase**, for a character
  that moves one way on foot and another at the helm. One control function moves a character in any phase:
  two lines that could run in the same phase are refused at startup.
- **A control function may take any parameter a rule may, and a table says which of them a match runs
  ahead.** In a match the local player's own character answers at once when everything its function reads is
  in the first three rows:

  | Parameter | In a match, for the local player's character |
  |---|---|
  | Its own components other than a `Body2d` or `Body3d`, `&A`, `Tick`, `Entity`, `Random`, `Content<T>` | Run ahead exactly. Content and the seed never change, and everything `Tick` gives counts from entries the step's state carries |
  | `Res<T>`, `Phase<P>`, `Level2d`, `Level3d` | Run ahead with the value at the last confirmed tick. A change arrives a moment later, as a correction. Free for settings, the phase, the level and anything that changes rarely |
  | `Emit<E>` | The event reaches this screen's frame functions when it is predicted, once, so a jump's dust is not late. Rules read it at the confirmed tick |
  | `Query`, `Single`, `Space2d`, `Space3d`, `Inputs`, `Players`, `Family`, `Events<E>`, `Commands<T>`, `Restored<T>`, `Keep` | **Not run ahead.** They read what other machines move or send |
  | `&Body2d`, `&mut Body2d`, `&Body3d` and `&mut Body3d`, the character's own [2D](#rigid-bodies-in-2d) or [3D](#rigid-bodies-in-3d-and-what-they-drive) rigid body | **Not run ahead.** `physics::step` and `physics3d::step` move a body among every other body, and other machines move those (`T0241` without `.unpredicted()`). A character that must answer at once moves by `Level2d::move_shape` or `Level3d::move_shape` and takes no body parameter |
  | `ResMut`, `Entities`, `PhaseMut`, `Scenes`, `Offers`, `LevelMut2d`, `LevelMut3d`, `PlayersMut`, `BotInputs`, `Saving` | **Not run ahead.** They change more than the character |

  A function that takes anything from the last three rows still works everywhere, with its character shown as
  the host confirms it, a round trip late. So that nobody pays that by accident, a game with multiplayer on
  refuses to start until that line says `.unpredicted()`, and the message names the parameter that costs
  prediction. Alone, nothing is asked. A new rule parameter joins one row of this table when it is added, and
  [predicting more than the character](#predicted-projectiles-and-contact) moves named things up a row.
- **A bot is a player whose input a rule writes.** `PlayersMut::add_bot` takes a seat and is announced as any
  player is. A rule written before the control line sets the bot's map with `BotInputs<A>`: a button is set
  as held or not, and the world derives `pressed` and `released` from one tick to the next as it does for a
  person. From there nothing tells a bot from a person: the same spawn, control function, score table and
  offers, which a rule answers for it.

**Names:** an action map and the players' line in [R1](#r1-describing-a-game); `Button`, `Axis`, `Stick`, `Heading`, `Player` and
`PerPlayer` in [R2](#r2-what-world-state-holds); `Inputs`, `BotInputs`, `Players` and `PlayersMut` in [R3](#r3-what-a-rule-may-take); `MyInput`, `Pointer`, `Bindings`
and `Me` in [R4](#r4-what-a-frame-function-may-take).

### 6. Commands, offers and requests

- **A command is a message a player sends once**, a value of a type that derives `Command`, sent from a frame
  function with `Outbox`. The SDK keeps commands that cannot go yet and sends them in order, so a menu never
  handles a full queue.
- **An admitted command is read once**, by `Commands<T>`, with who sent it, after the same player's earlier
  commands, on every machine: in the tick it is admitted, or, where a pause holds that tick and no rule that
  runs through the pause takes it, in the first tick after the pause.
- If the link drops while a command is on its way, the game cannot know whether it was admitted, and the
  player comes back to a fresh copy of the world. So an interface is drawn from what the world says, and a
  repeated command is made harmless. An offer does both for a choice.
- A rule that refuses a command says so with an event, which the sender's frame functions read. Startup
  checks that each command type's encoding fits one action of an input frame.
- **An offer is a question the rules put to players, answered once** (R8). Open offers are world state: a late
  joiner and a reconnecting player are shown theirs, and the cards stay until the answer has landed.
- `accept` gives the admitted answers it has not yet given: one for each player and offer, from a player it
  was put to, for a choice it held, while it was open. Anything else is dropped when it arrives.
- **An answer is judged once, in the tick that admits it.** It is due that tick if the game is running.
  During [a pause](#4-scenes-phases-time-and-pause), an eligible rule marked `.even_when_paused()` can
  read it. An answer still waiting on resume is due in the first unpaused tick. The first eligible rule
  that calls `accept` for its type in the due tick receives it once.
  For example, `scene.rules(take_upgrades)` calls `accept` in every unpaused tick. With
  `scene.rules(take_upgrades.during(Stage::Intermission))`, the same reader skips Wave.
  A phase block, `during`, `every` and `when` still govern a rule marked `.even_when_paused()`.
- **Until the tick it is due in has ended, a waiting answer holds its player's part in the offer open.**
  The part stays as it was, cards and all: `Offers::pending` and that player's `MyOffer::open` give the
  same offer with the same cards, and `status()` reads Sending. An `.expires(..)` deadline or an
  `.until_phase_ends()` boundary that falls in that time closes this part when the answer is read, and
  otherwise when the tick the answer is due in ends.
  - **The hold is per player.** Every unanswered part of the offer closes when the deadline or the
    boundary falls, as it would have. From then a player who had not answered has no such offer, on
    their screen or from `pending`, and a reply that first arrives at or after the deadline, or after
    the boundary, is dropped as before.
  - **An `.until_phase_ends()` boundary falls when the transition lands, after that tick's rules.**
    The phase clock stands under a pause, but a marked rule can request Wave during a paused tick
    that admits input. Intermission's enter function can also open the offer and request Wave on entry.
    If the next tick admits the pause and reply together, that held request lands at its end, even
    with no marked rule. In both cases the hold applies to the player whose reply was admitted before
    Intermission ended. On resume the scheduler tests readers against Wave.
  - **If no reader took the answer, the hold ends with the due tick.** A hand whose deadline or phase
    boundary has passed closes then. A still-open hand keeps the answer for the next `accept` of its
    type. With the default duration, a reader confined to Intermission can read the original choice
    once when Intermission returns, without another reply. Whenever a deadline or phase boundary
    closes a hand with an unread answer, the screen [reports the loss once](#12-mistakes-that-explain-themselves).
  - A rule's `close`, the scene's end and the player's leaving end the offer at once, and an answer still
    waiting on it goes with it.
- **An offer stays open until it is answered**, unless it says `.expires(..)` or `.until_phase_ends()`. It
  ends with its scene, and a player's part in it when they leave. So a level-up earned in one wave is still
  there in the next, and an answer in flight across a change of phase lands.
- **A player's open offers of one type queue.** Their screen is shown the oldest, and the next when its
  answer has landed, so three level-ups in a second are three questions in turn with nothing to keep by hand.
- **An offer's choices may be drawn when it is shown.** `.choices(..)` fixes them when the offer is opened.
  `.choices_with(f)` takes a read-only function that is asked once, in the tick the offer becomes its
  player's oldest open one, and what it returns is the offer's choices from then, as world state. So each of
  three hands is dealt against the build the last answer left: a weapon at its top level is not offered
  again. The function is given `Asked`, which says for whom and for which offer, and it makes world state,
  so it is one of [the checked routes](#1-a-game-one-crate-one-package-one-value). It is for an offer put to
  a player or to each player. A vote's choices are the same for everyone and are given when it opens.
- **A scene lists the functions that deal its offers, and an offer waits for one by name.**
  `scene.deals(hand_for)`, with one function or a tuple of them, is a line of the scene's description, and
  `.choices_with(f)` takes only a function the running scene lists there. So a program's startup holds, for
  each scene and before any rule has run, every function an offer of that scene can wait for, each
  callable, and checks each there as section 1 checks any registered function. While an offer can still
  deal a hand it holds which function deals it, as world state, by
  [the function's name](#3-rules-and-the-tick). A machine that was sent the world and
  [a game rebuilt round it](#code-that-reloads) ask the function of that name in the scene's list, though
  the rule that opened the offer has never run in that program.
  - **The name is held for as long as the offer can ask.** An offer put to one player holds it until that
    player's hand is drawn. An offer put to each player holds it until the offer ends, because a player
    who joins while it is open is dealt a hand of their own, by that function asked for them, in the tick
    the offer becomes their oldest open one. The cards another player was dealt are that player's and
    are never given to the one who joins.
  - **One name is one function.** Only a named function deals. A closure has the name of the function it
    is written in, which every closure written there shares, and a function pointer has none, so `deals`
    refuses either at startup, in a sketch as in a checked game, with the callable and the step: write a
    named function. Rust also gives one path to two functions declared under one name in two blocks of
    one function's body. So startup sets beside each other every function the game's scenes list in
    `deals`, whether or not it takes `Random`, as it does
    [the functions that take `Random`](#3-rules-and-the-tick): two of one name that are not one function
    refuse the start, before either runs, with the path, where each is listed and the step: give one of
    them another name. So a name an offer holds finds one function and no other. Two offers of one type
    of choice, one dealt weapons and one shields, wait for two named functions under two names, and each
    is dealt by its own.
  - **A function the scene does not list is never held.** `.choices_with(f)` asks whether `f` is one of
    the functions the running scene lists, by the question startup asks, same Rust type or not, which
    every build answers alike. Where it is none of them, which is a function left out of `deals` or a
    closure written in the rule, the tick is refused with the world unchanged, as
    [a mistake found in a tick](#12-mistakes-that-explain-themselves) is, with the rule, the callable
    and the step: list the function in the scene's `deals`, and for a closure write a named function
    first. So no world, and no image of one, holds a name its scene's list does not have.
- A player who joins while `to_each_player` or `to_all` is open is asked. A player's part in an offer ends
  when they leave. A person answers from their screen and a bot through a rule, both are taken by `accept` in
  seat order, and nothing downstream can tell them apart. An `OfferId` holds the scene's entry and a count,
  so a second run cannot answer the first run's offer.

**Names:** `Commands`, `Offers`, `Offer`, `Pending` and `Tally` in [R3](#r3-what-a-rule-may-take); `Outbox`, `Request` and `MyOffer` in [R4](#r4-what-a-frame-function-may-take).

### 7. Space and the level

- **Colliders detect and never push.** That holds for a collider on an entity with no rigid body. A rigid
  body in 2D (O14) is [`SIM-2D`'s](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13), by the names
  [its entry](#rigid-bodies-in-2d) gives, and there are none
  in 3D. A collider is on one layer. Its sizes
  are full widths and heights, a capsule's length includes its caps, and it is centred on its entity's
  position unless `.offset(..)` says otherwise. In a 3D scene a `Collider2d` lies on the ground plane, x and
  z, so triggers, pick-ups and catch radii work in a 3D game with the first release's queries.
- **`Space2d` answers from where things are now** (R2): after every rule before this one, the last rule's
  spawns and despawns included. `at_tick_start()` is for a rule that wants the older view on purpose.
- **One index for each layer.** `.on(LAYER)`, with one layer or a tuple, searches those layers and nothing
  else, so an enemy that asks for the nearest of four heroes looks at four colliders with 10,000 enemies
  around it. A layer's index is rebuilt only when a rule has changed that layer since it was last built.
- **Two orders, by what was asked.** An overlap (`touching`, `within`, `in_rect`, `nearest`) answers nearest
  first. A ray or a sweep answers earliest contact first, by `fraction` along the path. Ties go to the
  earlier spawned.
- **`motion_of(entity).sweep()`** sweeps the entity's own collider along the path it took this tick, from
  where it stood at the tick's start or was spawned, against the paths the others took. It is how a fast shot
  hits and how a stomp knows it came from above. **A `teleport` starts a new path**: an entity teleported
  this tick is swept from where the teleport put it, so a respawn across a patrol touches nothing between
  the two places.
- **A written position is a straight path, and a move that bent or stopped short says so.** Where a function
  writes a position, the entity's path this tick is the straight line from where its path began to where it
  now stands, over the whole tick. That is right for a shot and for a walker that met nothing. It is wrong
  for a body that slid: a courier whose step of (3, 3) from (0, 0) met a wall at (1, 1) and slid up it to
  (1, 3) passed through a watch at (1, 2) that the line between its two ends misses by 0.316. It is wrong
  too for a body that was stopped: a hero whose step of (4, 0) from (0, 0) is stopped by a wall when its
  centre reaches (1, 0) was at (0.5, 0) one eighth of the way through the tick and at rest from one quarter
  of it, where the line between its two ends has it at (0.5, 0) half-way through.
  So **a transform follows a move**. `at.follow(&moved)` puts the entity where the move ended and makes the
  move's own path the entity's path for this tick: each leg in order, from where the move began, with the
  share of the tick the move spent on it.
  - **A leg takes the share of the tick that it took of the step.** The move spends its step as it goes: a
    leg that ends at a contact met a fraction of the way through the step that was left takes that fraction
    of the tick that was left, and a shape stopped before its step was spent rests where it stopped for the
    rest of the tick. So the courier's first leg took a third of the tick and its second two thirds, and the
    stopped hero's one leg took a quarter of the tick and it rested for three quarters. A path keeps when
    each leg began and ended, a rest included.
  - **`motion_of(entity)` is then those legs, by time.** Its sweep meets the courier's watch on the second
    leg, against where the watch itself stood at that moment of the tick. `fraction` is the time along the
    whole tick, `mover_position` is on the leg the contact was found on, or where the body rests, and
    `remaining_motion` is from there to where the path ended, which for a body at rest is nothing. A small
    thing that crosses the stopped hero's line at (0.5, 0) half-way through the tick is not met, and one that
    comes against the hero at (1, 0) in the tick's last quarter is.
  - **A followed path lasts while the entity stands where the move ended.** A position written after it
    makes the path a straight line again, from the same beginning to the new place.
  - **A move followed from where the entity stands adds to the path the entity already has this tick, and
    the two run together.** Both took the same tick, so at each moment the entity is where the earlier path
    had it, moved on by as far as the new move had gone by that moment. The earlier path is whatever the
    entity has: a followed move's legs, the line a written position gave, or standing still, for which the
    sum is the new move's own legs. So a rider whose ferry carried it by (2, 0) and whose own move then took
    it up by (0, 1) crossed the straight line from where it began to (2, 1), and was at (1, 0.5) half-way
    through the tick. A rider carried through a coin, who then stands still, meets the coin at the moment
    the ferry brought it there: its own move, of nothing, adds nothing, and takes nothing away.
    `fraction` is the time along the tick, as on any path. This sum is what the entity passed, for a
    pick-up, a trigger and a stomp. What stopped it is in each move's own `contacts()`.

    ```rust
    let carried = tiles.move_shape(at.position, body, space.motion_of(ferry).delta()).on(TERRAIN);
    at.follow(&carried);    // the ferry's step this tick, stopped by the level if a ceiling is in the way
    let moved = space.move_shape(at.position, body, hero.velocity * tick.dt()).except(me).on((TERRAIN, PLATFORMS));
    at.follow(&moved);      // from where the hero now stands: added to the carry, both over the one tick
    ```
  - **A move followed from any other place begins a new path where that move began**, as a `teleport`'s
    begins where it put the entity. What moved the entity earlier in the tick is then not swept, so a jump
    between two places that should touch nothing between them is a `teleport` or a move begun at the new
    place.
  - **It is the tick's working memory**, as the place each entity stood at the tick's start is. It is made
    again when a tick is stepped again, and is gone when the tick ends, so it is in no digest. **A path that
    is one straight leg taking the whole tick, from where the entity stood as the tick began, is what a
    written position gives, so an entity whose followed moves come to that keeps nothing more**: a move that
    met nothing, a walker's step along the floor it stands on, a rider's carry and its own step across open
    ground. A path that bent, that came to rest before the tick was over or that began somewhere else keeps
    its legs and their times.
  - A control function and a rule follow a move the same way, and `Level2d::move_shape` and
    `Space2d::move_shape` both give one. Every guide and example moves a body with `follow`.
- **The level is a scene's fixed collision** (R7). It does not move, so it is not made of entities. What the
  world holds is **the level's recipe**: each tile map loaded, by that map's identity in the game's content,
  its origin and the tile sheet it is drawn with where its load named one, and each fixed shape a rule has
  added since, in order. The recipe is digested, rewound and sent in a baseline, and the collision and the
  tile layer are built from it, the same on every machine. The SDK keeps the built collision of every recipe
  still inside the rewind and prediction span, by the identity of what is solid in it, so two recipes that
  differ only in a sheet share one, and a joiner, a rewind and a step run ahead each get the level of their
  own tick.
- **Solid tiles on one layer present the exterior of their union.** Build that boundary from the solid
  recipe, including where maps abut. Keep spans with solid on just one side, split partly covered
  faces where exposure changes, and join collinear exposed spans. Keep occupancy and cell identities
  for inside and tile-overlap queries. Holes, steps and exposed corners survive. A point ray, swept circle and character
  move query the same exterior through the fixed index. A box or circle in initial penetration needs the
  nearest exit for its whole shape. The indexed rounded-box union can serve that calculation. Rows can
  still bound a search. A contact's time, normal and approach speed come from the exposed feature.
  Preparing or indexing the boundary is work per distinct solid recipe, shared across rules and rewind.

  WP12 checks the solid boundary with one fixed-seed, windowless comparison. Use 32 small generated
  paths for each of a point ray, a unit box move and a radius-0.5 circle move. Vary filled rectangles
  two to four cells on a side, translated by small integer offsets. Query the same occupancy as a single
  map, two maps cut at an interior row or column, and one separately added rectangle. Include paths that
  reach a flat face at a join perpendicularly and obliquely, start on the face, slide along it, start
  embedded with a unique nearest exit, or miss the wall. For each applicable
  query compare hit presence, first fraction, outward normal, depth and approach speed. For moves also
  compare the endpoint and slid velocity. Use section 7's contact tolerance for positions, and the
  analytic flat-face time and projected velocity for the unique hits. Choose paths away from outer-corner
  ties and optional grazes. Keep the seed and print the map and path on failure. A separate three-tile L
  leaves its fourth cell open to a point ray. Keep the directed probes for a box climbing a wall, a
  circle embedded at its face, and perpendicular and diagonal rays at a row join alongside the generated
  paths. WP12.7 retains the concave penetration and correction check.
- **A one-way tile contributes a directed top face.** A mover rising through it from below passes.
  Classify a stationary or descending mover against that face using section 7's initial contact tolerance,
  including *both* world coordinates and the shape sizes. A landing ends supported. Its endpoint must
  still qualify as touching for the resting query and the next downward move. Those queries start fresh
  from that endpoint. The travel allowance for an arriving hit applies only to that hit.
- **A change to the level is a rule's act.** It lands when the rule finishes and is undone with a refused
  tick. The recipe holds a fixed number of added maps and shapes, 256 unless `scene.level_shapes(n)` says otherwise.
  Its maps draw a fixed number of cells at most, 16,384 unless `scene.level_tiles(n)` says otherwise
  ([WP56](#a-level-draws-every-tile-it-has-within-a-limit-the-scene-sets-wp56)).
- **What a rule adds, it can take away.** `add_rect`, `add_segment` and `add_tiles` each return a
  `LevelPiece`: a name for that piece of the recipe, plain data a resource or a component keeps.
  `remove(piece)` takes the piece out and returns whether this call did, as `despawn` does. A piece's name
  is given once in a run, as [an entity's handle](#2-the-world-entities-components-resources-and-prefabs)
  is. Pieces leave with their scene, so a `LevelPiece` kept from an earlier scene removes nothing in a
  later one, whatever that scene adds. The recipe is the
  pieces that stand, in the order they were added, and the number it holds is of those. Everything built from
  the recipe follows, after a rewind and for a late joiner too: the collision, the tile layer, and paths
  where [navigation](#navigation-and-path-queries) is built. So a gate that drops and rises is one piece
  added and removed, and nothing is cleared and built again.
- **A `Tilemap` is content**: rows of glyphs in a record's file. Each has an identity of its own, its record
  and the path of fields to it, so a record may hold several. A tile is one unit square unless
  `Tileset::tile_size` says otherwise, and a glyph's spawn and its mark stand at the centre of its cell. The
  tiles are drawn as one tile layer, not an entity each. A validator and a test read a map's cells, and a
  test makes one from rows. A glyph the tileset does not name is refused when the content is checked, a
  space apart, which is nothing.
- **What a level places is spawned by a spawn function, as a player's character is.** `.spawns(glyph, ..)`
  takes a prefab, or a read-only function that returns what to spawn. The function is given `Placed`, which
  says where, in which cell and by which glyph, and any read-only parameter. So a moth keeps the tile it
  sways about, a spitter times its first shot from where it stands, a `Prefab<N>` is given its `N`, and no
  prefab holds a zero for a second function to fill in. It runs once for each such cell when the load
  lands, in row order. It makes world state, so it is defined in the `rules` module. An object in
  [an editor's file](#levels-from-an-editors-file) brings its fields through the same function. A load
  places everything its map names every time, in a scene entered from a save too: there
  [`entities.respawn(save)`](#10-content-assets-saves-and-settings), called after the load, puts what the
  save kept in place of what the load placed from the same prefabs.
- **A level may be several maps.** `load` replaces the level, and `add_tiles(&map, origin)` adds a map
  beside what is loaded, so a level of three screens is three small maps in a record that lists them.
  Either may say `.drawn_with(sheet)`, for a record that names its own tile sheet: what a glyph means is the
  scene's, and how it is drawn may be the record's. **The sheet a load named stays in the recipe with its
  map**, by the asset's stable name. So a rule that chose between two sheets and kept no note of its choice
  is drawn the same after a rewind and on the screen of a player who joined later, who never saw the load.
- **A scene's description is fixed at startup and cannot see the scene's value.** What depends on the value
  or on content is done by an enter function, which reads `Res<Level>` and `Content<T>` and builds the
  level, and by `scene.on_show(f)` for what this screen shows, such as a backdrop.
- **Rays, sweeps and moves asked of a space meet everything on the layers asked: entities' colliders and the
  level's fixed collision.** One `Hit` says which: its `entity` is `None` for the level. So one ray tells
  whether a guard sees past a hill, and one sweep whether a bolt reached the pier or the hull first. Overlaps
  find entities. **`Level2d` asks the fixed collision alone, and that is the part a match can run ahead.**
- **A hit's normal points out of what was struck, toward the mover**, and is never zero.
- **A hit says where the mover was, and what motion it had left.** `mover_position` is where the moving shape
  itself stood at first contact: its own position, and not the point touched. `remaining_motion` is the way
  from there to where its path ended, so the two together end where the path ended, always. For
  `motion_of(entity).sweep()` `mover_position` lies on the path the entity took this tick. A stomp sets the
  hero at the contact and spends the rest of the tick going up, and a bolt stops with its centre clear of
  the pier, each with no second query. For a ray the mover is the ray's own point.
- **Touching is said at the profile's precision: within the contact tolerance.** The profile's numbers
  cannot hold most places of exact contact. Two circles of radius 1, one at (0, 0) and one on the diagonal,
  touch with the second at (√2, √2), and the two numbers nearest √2 put the centres 3.99999976 and
  4.00000048 apart when squared, either side of the 4 that contact asks for. So wherever this design says a
  mover's shape *touches* a thing, or *touches it and does not overlap it*, it means this: **the gap between
  the two shapes, or the depth of one inside the other, is no more than the contact tolerance.**
  - **In 2D initial contact uses only the starting geometry.** The tolerance is `thrum-sim2d`'s
    public factor 2⁻²⁰ times the largest of one unit, either shape's size (radius for a circle) and
    the absolute world coordinates of both shapes. Use their starting positions to classify touching
    and penetration. When a rule applies the initial `normal * depth`, check separation with the same
    formula at the corrected mover position and the struck shape's starting position.
  - **For a hit met on the way, the allowed separation error is `2⁻²⁰ × S + D`.** Measure the gap or
    penetration at the reported `mover_position` against the struck shape interpolated at the same
    binary32 tick fraction. `S` is the largest of one unit, both sizes, the absolute coordinates there and the
    absolute coordinates at the start of each interpolated leg, since interpolation can cancel a large
    starting coordinate. `D` allows for rounding the time of first contact. From the reported fraction
    to its preceding binary32 neighbour in [0, 1], sum the distances the two shapes travel along their
    specified paths over that interval, using the leg endpoints and times. Do the same toward the
    following neighbour and take the larger sum (a missing side contributes zero). A stationary shape
    contributes zero. On straight whole-tick paths each distance is the path length times the fraction
    interval. This allowance concerns the reported position at first contact.
  - In 3D the tolerance is
    [`SIM-3D`](../SIM-3D/DESIGN.md#2-shapes-and-the-pair-tests)'s contact tolerance, a public constant, which
    its own sweeps already keep: the place one reports is clear of what was struck and within the tolerance
    of it.
  - **Every answer that speaks of contact uses it the same way**: the `mover_position` of a sweep's and of a
    move's hit; `depth`, which is exactly zero for a contact within the tolerance and more than the
    tolerance otherwise; which of the three ways below a path meets a thing; and a move that begins touching
    a wall. A path that begins within the tolerance of a thing begins touching
    it. One that only grazes a thing, passing within the tolerance of it and no nearer, may be reported or
    not, the same on every machine.
  - **The overlaps keep their exact test.** `touching`, `within`, `in_rect` and `Level2d::touching` answer
    by the profile's own arithmetic, so a pair that stands within the tolerance may be found or not, the
    same on every machine. A rule that needs a shape clear of what it struck moves it on, as a stomp does,
    or sets it out by more than the tolerance.
- **A hit says how deep, so a contact that was there from the start means one thing.** `depth` is how far the
  mover's shape stood inside what it struck at first contact, measured along the normal, which is then the
  shallowest way out. A path meets a thing in one of three ways:

  | The path | `fraction` | `mover_position` | `depth` | `remaining_motion` |
  |---|---|---|---|---|
  | Meets it on the way | Where the two first touch | Touching it | Zero | The rest of the path |
  | Begins touching it | Zero | Where the path began, which touches it | Zero | The whole path |
  | Begins inside it, deeper than the tolerance | Zero | Where the path began, which overlaps it: where the mover in truth stood | More than the tolerance | The whole path |

  In all three a shape set at `mover_position + normal * depth`, worked out in a rule's own numbers as
  written, touches what it struck: it stands within the contact tolerance of it. Where the numbers can hold
  the place, it is exact: two circles of radius 1 whose centres begin one apart along an axis report
  fraction zero, the place the mover began and a depth of exactly 1 along the line between the centres, and
  the mover set one further out stands exactly two from the other. Where they cannot, it is within the
  tolerance: with the struck circle at (0, 0) and the mover beginning at (1, 1), the depth is 2 − √2 as
  nearly as the numbers hold it, the mover set out by it stands within the tolerance of (√2, √2), and a
  sweep that begins there reports the same circle at fraction zero with a depth of zero, as a path that
  begins touching. A contact there from the start is reported whichever way the path leads, in, along or
  away. Where no way out is the shallowest, as for a shape met with itself, the normal is a fixed direction
  the reference states.
- **A hit says how fast the two were closing.** `approach_speed` is the speed, in units a second, at which
  the mover and what it struck were coming together along the normal at first contact: what the struck
  thing's motion gave along the normal, less what the mover's gave. Each motion is taken from the leg of its
  own path that the thing was on at that moment, and is nothing for the level, for a thing that did not
  move and for a body at rest after a move that stopped. It is above zero where the two were closing, zero
  where neither gained on the other, and below zero where they were parting. A contact met on the way was
  closing. For a contact there from the start it is what tells a second stomp from the tick after the
  first: a hero that begins a tick touching the top of a watch, and rises one unit in it while the watch
  rises two, has an `approach_speed` above zero, because the watch is gaining on it. With the watch still
  it is below zero. `remaining_motion.dot(hit.normal)` is above zero in both, and says only which way the
  mover itself went, which answers the question where what was struck stood still. For a `ray` and a
  `sweep_circle`, which are asked of things where they stand, the asked path is taken as crossed in one
  tick.
- **Moving a character is one call that slides along what it meets and reports it**: both axes in one step,
  so no game moves an axis at a time or compares positions to learn what happened. It is given the
  character's own collider, which a control function takes as a component, so a shape is written once.
  `Level2d::move_shape` meets the level and can be run ahead. `Space2d::move_shape` also meets the colliders
  on the layers it is given, such as a moving platform, reports the entity it stands on, and is
  `.unpredicted()` in a match. One-way tiles stop a shape that comes from above.
- **A move is told who is moving.** A shape does not say whose it is, so a move asked on its mover's own
  layer says `.except(me)`, with the `Entity` a control function may take, as an overlap and a sweep do.
  Without it the first thing such a move meets is its own collider, at fraction zero and at its whole depth.
- **A move that begins inside something is not pushed out of it and goes no deeper.** Colliders never push,
  and a move does not either. The contact is the first of `contacts()`, at fraction zero with its `depth`.
  The part of the step that leads further in is taken out, as a wall takes it, and the rest is travelled,
  so a shape leaves what it began inside by its own step or by the game's line,
  `at.position += hit.normal * hit.depth`. A shape that begins touching a wall slides along it as any does.
- **A move reports what the shape rests against when it ends, moved into or not**, within a skin the
  reference states. A hero falling beside a wall with the stick at rest still has `wall()`, so a wall kick
  needs no second probe.

**Names:** `Tileset` in [R1](#r1-describing-a-game); `Collider2d` and `Layers` in [R2](#r2-what-world-state-holds); `Space2d`, `Level2d`, `LevelMut2d`, `Tilemap`, a `Hit`
and a move in [R3](#r3-what-a-rule-may-take).

In 3D the same names carry a 3, and the first release builds them (O8):
[the entry](#3d-space-and-a-kinematic-character) says what differs.

### 8. Numbers

Two kinds of number, and one question tells them apart: **can this value affect play?** (D1, R4)

- If it can, it is world state. Rules compute it, with `Num`, `Vec2`, `Vec3`, `Angle`, `Rot3` and `Seconds`:
  [the deterministic rules profile](../SIM-2D/DESIGN.md#mechanisms)'s numbers, where each operation is rounded
  once, so one input trace gives one result on the Mac, in Chrome and on the iPhone simulator.
- If it cannot, it is presentation. Frame functions compute it, with `f32`, `Vec2f`, `Vec3f` and `Rot3f`, and
  any maths library.

**In a rule.**

| You write | Is it allowed | Why |
|---|---|---|
| `speed * 0.9`, `x + 1.5`, `x / 2.0` | Yes | A float literal beside a `Num`, a vector or an `Angle` is a `Num` |
| `x > 0.0`, `x == 0.0`, `x.max(0.0)`, `x.clamp(-12.0, 12.0)` | Yes | The same, for comparisons and methods |
| `x * 2`, `count as i32 * 3`, `Num::from(count)` | Yes | An integer of size up to 16,777,216 converts exactly. A larger one is rounded once, as the profile rounds every operation: 16,777,217 becomes 16,777,216 |
| `vec2(1.5, 0.0)`, `vec2(x, 0.0)`, `vec3(wish.x, fall, wish.z)` | Yes | Each argument is a `Num`, a literal or an integer |
| `seconds(0.4)`, `Angle::degrees(35.0)`, `Angle::turns(0.1)` | Yes | Constructors take a literal |
| `Rock { fall_speed: 6.5 }`, `const GRAVITY: Num = -30.0;` | **No** | A literal alone, where a `Num` is expected, is an `f32` to Rust. Write `num(6.5)` and `num(-30.0)` |
| `const GRAVITY: Num = num(-30.0);`, `Vec2::lit(0.8, 1.4)`, `Seconds::lit(0.4)` | Yes | `num` and the `lit` constructors are `const`, for constants and tables |
| `let k = 0.5_f32.sqrt();`, `a_float * another_float`, `x.to_f32().sin()` | **No**, refused by the check | A float computed by the platform can differ between devices |
| `use std::collections::HashMap`, a file, a clock, a thread, an outside crate | **No**, refused by the check | Each reaches outside the tick |

**Names:** [R2](#r2-what-world-state-holds). `Angle`'s functions are built from exactly rounded operations with no platform maths
library, with conformance vectors on the three targets
([ruling 1](../ARCHITECTURE.md#seam-rulings-for-game-sdk)). `normalized_or_zero` of a zero vector is zero, so a
bat on top of its target does not make a tick fail. An `Axis` is used as a `Num` and a `Stick` as a `Vec2`.
`tick.dt()` is a `Num`, a tick's length in seconds, and a `Seconds` becomes one with `.num()`. An integer indexes
a table with `as usize`.

**In a frame function.**

- A pose is read as `Pose2d` or `Pose3d`: the transform as this picture shows it, between ticks and predicted,
  in floats. `Query<&Pose2d>` is the screen's way to ask where something is. A frame function that asks for
  `&Transform2d` is told to ask for `&Pose2d`.
- Every other component is read as it is stored. A `Num` in one becomes a float with `.f32()`, a vector with
  `.f32()` and an `Angle` with `.radians()`. Anything that takes a place to draw at accepts either kind, so
  `draw.burst(art::POP, death.at)` needs no conversion.
- Floats go back into the world only as input: an `Axis`, a `Stick` or a `Heading` a frame function sets is
  put on the wire's grid, and a command's fields are plain data.

**Directions.** In 2D, x is right, y is up, and an angle of zero points along x and grows anticlockwise. In
3D, x is right, y is up and −z is forward. `direction_xz()` of a zero heading is forward and it grows to the
left. A `Stick` pushed up is forward: `stick.y` is along the heading and `stick.x` is to its right.

**The check.** `cargo play` runs it before it builds, and `cargo play --check` runs it alone. It builds the
game's [`rules` module](#1-a-game-one-crate-one-package-one-value) on its own and holds it to the profile, as the profile holds
a rule package today: no raw-float arithmetic or methods, no unordered containers, clocks, threads,
environment, files, sockets, processes or standard input, and no outside crate. Before it builds, it reads
the module's sources and refuses [conditional compilation](#1-a-game-one-crate-one-package-one-value) in
them, which is the game check's own refusal: the profile's lints and the check of the engine's registered
rule packages are as they were. It also holds
[the name `rules` at the crate's root](#1-a-game-one-crate-one-package-one-value) to the module alone,
asking the compiler of the game's crate as built. Each refusal names the line,
the reason and what to write. A pass is recorded against the digest of the sources it built, and
[`run()` asks for that record](#1-a-game-one-crate-one-package-one-value), so a game built by Cargo alone
is held to the check too, with whatever features Cargo was given. It is a guard against mistakes, not a sandbox: `unsafe` code can still reach out,
and what gets past is caught, where it shows, by the digests a match compares.

### 9. Frame functions, looks and the interface

**The frame.**

- **A frame function runs once for each picture the engine encodes**, on the pair of adjacent published ticks
  the engine chose for that picture and the fraction between them
  ([C02](../../design/CONTRACTS.md#c02-time-and-committed-state--f1-coordinator-w1-world)), and the draw that
  follows uses the same. That is **the world as shown**: a pose is where the picture has it, between the two
  ticks; everything else is as of the newer tick; and in a match the local player's own character is at its
  predicted pose, in a query and in the draw alike.
- **A frame function writes only what belongs to this screen**, and reaches the world only by sending input.
  A struct of frame parameters is a frame parameter, by the derive that makes
  [a struct of rule parameters](#3-rules-and-the-tick) one.
- **A frame function reads the tick's clock, two ways, and never needs it copied.** `Tick` is the newer
  tick of the pair, exactly as a rule read it, and every component is read as of that tick. So
  `boost.ready(tick)`, `shield.left(tick)`, `tick.in_scene()` and `phase.time()` say on a status display what
  they said in the rule. `Frame` gives the same clock at the picture's own moment between the two ticks, in
  floats, for what must move smoothly: `frame.fraction(&boost)` fills a ring, and `frame.in_scene()` times a
  ghost beside a hero drawn between ticks. Both stand through a pause.
- **`Screen<T>` is one value for this screen, whichever frame function asks.** The SDK's own (`Camera2d`,
  `Camera3d`, `Sky`) are set from the scene's description each time the scene is entered. A local setting is
  the panel's value. A game's own type starts as its `Default` and lasts for the whole game, unless a scene
  says `scene.screen(value)`. `scene.on_show(f)` runs a frame function once, when this screen first shows the
  scene.
- **`Shown<L>` is how one screen dresses a look** (R6). The look on the entity is world state: which sprite or
  model it is. Which clip plays, a flash, a decorative turn and hiding it on this screen are not.
- **What a frame function sets or draws lasts for that picture, unless the call names a clip or a time.** A
  tint, an offset, a drawn line and the interface are described again by the next run. A clip asked for with
  `play` goes on until another is asked for, and asking again for the one playing does not restart it. A
  `flash(0.3)`, a `burst` and anything drawn `.lasting(seconds)` are kept by the SDK as this screen's state and
  played out, so one started in a picture that is never shown appears in the next. On a moving sprite
  the SDK supplies the flash colour and amount on each picture until the duration expires on the screen's
  clock. A white flash lights even opaque black texels inside the sprite's outline. A picture's scale
  acts about the sprite pivot and its offset moves that pivot relative to the GPU-interpolated position.
  At extraction the SDK marks rows reachable through `Shown<Sprite>` as eligible for picture transforms.
  Where the function chooses its entity at runtime, every sprite it could address gets the mark before
  ordering. For each picture the SDK supplies the chosen row's overrides through the same renderer
  callback that selects its frame, tint, flip and visibility.
  [Sprite-row contract](../RENDER-2D/DESIGN.md#3-sprite-rows) · [Ordering bound](../RENDER-2D/DESIGN.md#4-order)
- A clip chosen with `Shown` is timed by the frame. A look every player must see at the same moment, such as
  a coin that spins in step, is `Sprite::new(..).looping(clip)` on the entity, timed from the tick. A rule
  that depends on a moment of an animation owns that moment as a `Timer`.
- **A cut.** Every pose is drawn between its last two ticks, so a move that is not a movement must say so.
  `at.teleport(point)` sets the position and marks the tick: the entity is drawn at the new place at once, a
  camera following it cuts with it, and a predicted character is not eased toward it. `pose.cut` says so to
  a camera of the game's own.
- **Cameras.** The scene describes its camera, and a rig keeps it there with no frame function. The rig is
  this screen's state: a frame function changes its numbers through `Screen<Camera2d>` or `Screen<Camera3d>`
  (a boom's length, who it follows, the field of view) and the rig goes on working. The camera, sky and
  background belong to the screen, so two players of one match can look at different places. A rule cannot
  read a camera. What rules may assume of a view is a constant the game gives both: `Camera2d::exactly(w, h)`
  shows that rectangle and no more on every window. A rig that follows a character holds its last view
  while that player has none, and goes to the next one at a cut. A frame function points it elsewhere
  meanwhile with `camera.rig().follow(entity)`. A shake, and anything else a frame function adds, plays out
  on top of the rig and does not replace it.
- **Events reach the frame through a bounded cursor.** Each `Events<T>` of a frame function is given the
  events of every tick since it last ran, each once, in tick order, from a ring of at least a second of
  ticks. `missed()` counts any a hitch dropped: events are for show, and nothing that must happen hangs on
  one. An event the local player's own control function sends while it is run ahead is shown then, and once:
  an emission is named by the player whose character sent it, the tick, the type and its ordinal in that
  player's step. So when two players jump in one tick, this screen shows its own player's dust when it is
  predicted and the other's when it is confirmed, each once and each at its own place. A confirmed tick that
  sends one more for this player than prediction did shows only that one, and one that sends fewer takes
  nothing back.
- **Everything a frame function does happens once, in the run where it does it**, whether or not the display
  takes that picture: an event is delivered to one run, a click is handed to one run, and a command sent
  takes effect when it is sent.
- Interpolation between ticks is the engine's, on the GPU, for every look. A game writes none. A component is
  published to frame functions only if one names it.

**Looks.**

- **A look is a component, and an entity with a look and a transform is drawn. A thing has the same look
  whether it is placed or moves** (D2, R6). `Model::new(mesh).material(..)` is one vocabulary on an entity
  and on a placement.
- `scene.place(model)` stands a model in the scene with no entity, for what has no gameplay identity. It is
  the cheaper path, the engine's cooked placement. Giving the same model to an entity is how it comes to
  move.
- An entity's `Model` is drawn as an entity row of the 3D scene, with its placement at two ticks, culled on
  the GPU and interpolated: position and scale linearly, the turn by the shorter way, its lit faces and its
  shadow together ([ruling 8](../ARCHITECTURE.md#seam-rulings-for-game-sdk)).
- Draw order in 2D is layer, then lower on the screen in front, then spawn order.
- Extraction is the SDK's, written once, over the rows that changed. The engine chooses the recipe for the
  device, as [the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md) says, and a game
  never names one.

**The interface.**

- **A frame function describes the interface each frame with `Ui`.** A control gets its identity from
  its place in the description. Within a loop, its parent's identity and its `.key(..)` identify it
  across sibling insertions and reordering. The adapter keeps the [GAME-UI](../GAME-UI/DESIGN.md)
  tree for a repeated description and uses its setters for changes such as score text or an enabled
  button. A repeated description with the same drawing inputs reuses layout and paint.
- When the child list changes, the adapter builds a replacement with `Tree::new` in the new order,
  reusing the node IDs of surviving keys and their scope. The router and open scope live across the
  rebuild. On submission the adapter gives the router the input layout that was drawn and uses that
  picture's node-to-key mapping for activations. A discarded picture leaves the last submitted layout
  and mapping active. Thus B, focused in [A, B], keeps focus in [A, C, B], and Enter chooses B.
- **A modal is an exclusive scope.** While it is open this screen's
  [input context](#5-players-actions-and-control) is off, by the rule for any change of context, and
  direction keys move its focus. Local actions with no context are still read, so the key that opened a pause
  menu closes it. `.pausing()` asks for [the pause](#4-scenes-phases-time-and-pause).
- **Outside a modal the interface takes no direction input.** A status display, a row of cards dealt
  mid-fight and a prompt are worked by the pointer, by touch, and by the game's own keys:
  `card.pressed_by(Cards::FIRST)` presses it with a local action. So the stick that walks a hero is never the
  stick that picks a card.
- Focus, touch sizes, safe areas and density are `GAME-UI`'s. The SDK's default font and sizes ship with it,
  so a first game needs no font.

**Names:** every parameter a frame function may take in [R4](#r4-what-a-frame-function-may-take); a screen's lines in [R1](#r1-describing-a-game); looks, cameras, `Ui`
and the asset catalog in [R5](#r5-looks-cameras-the-interface-and-assets).

### 10. Content, assets, saves and settings

Three kinds of data, each with a stable identity (D4, R10), and the tuning panel.

**Assets are what a screen shows and plays**: what is drawn, and [what is heard](#audio).

- A game keeps them under `assets/`, and `cargo play` cooks them, watches them and writes **the asset
  catalog**, `src/art.rs`: one typed constant for each asset, in a module for each folder. The kind is in the
  type, so `Sprite::new(art::meshes::ROCK)` does not compile, and an editor completes `art::` to what exists.
  The catalog is committed with the game, and `cargo play --check` fails when it is stale.
- A saved asset is redrawn in the running game without a stall, as [CONTENT-LOOP](../CONTENT-LOOP/DESIGN.md)
  built.
- **A shape the rules stand on is fixed for a run.** In a game with
  [3D space](#3d-space-and-a-kinematic-character) a mesh and a terrain are each cooked into a pair, what is
  drawn and what is stood on, and the collision half is in the rule-set identity. A running game keeps the
  pair it started with, both halves, so the surface drawn is always the surface stood on.
  - **An edit that changes the collision waits for the next start.** `cargo play` cooks the new pair, names
    the asset that is waiting on its console and on the panel, and gives the running game neither half.
    The game takes the new pair when it is next started. So a rock made taller under a character is not
    redrawn over the old surface, and no machine of a match changes what a move meets at a tick of its own.
  - **An edit that leaves the collision as it was is redrawn at once**: a material, a texture, a normal. The
    cooked collision is compared, so a mesh saved again with its triangles where they were waits for
    nothing.
  - **Every run uses the pair it started with.** A test and a replay take the pair cooked when they start.
    Every machine of a match started with the pair its rule-set identity names, and a machine whose own
    differs does not join, as with any other difference of content. A late joiner steps the same pair as
    the host from its first tick.
  - A game with no 3D space cooks no collision from a mesh, so every edit to one is redrawn at once. In 2D
    what is solid is the scene's `Tileset` and a content record's map, and a sheet only draws.
- `Sprite::named("enemies/bat")` and its like take a name found at run time. A name that matches nothing draws
  a visible placeholder and is reported once, with the nearest names that exist.
- How a sheet, a clip and a tile get from a source image into the catalog is
  [an entry of the extension map](#sprites-clips-and-tiles-from-source-images) that the first release builds.

**Content is what the rules read**: waves, levels, enemies' numbers.

- A record's **ID is its file's name**. `Id<T>` is `Copy` plain data: it goes in a component, a resource, a
  scene's fields, a command and a save, and it means the same record in a later build.
- **An ID written in Rust is declared in an `ids!` block**, which registers itself with the built program as
  [a `prefabs!` block does](#2-the-world-entities-components-resources-and-prefabs). So startup knows every
  one, wherever a rule uses it, and refuses one that names no file, with the nearest name that exists. There
  is no other way to write one: a name found at run time goes through `Content::find`, which returns an
  `Option`.
- Files are RON. A decimal in a file becomes a `Num` when the content is cooked, rounded once, the same on
  every host.
- **A record holds what world state may hold**, except `Entity` and `Player`; and, because rules cannot change
  it, `String`, `Vec<T>`, a `Tilemap`, a typed asset name, a `Prefab<N>` checked against its declaration, and
  another struct or enum that derives `Content`. **A record holds no raw float**, whoever reads it.
- WP12 proves the field families exercised by the four content reviews in one public rule. Alongside the
  array, tuple, names, bounded text and rotation, cover the **whole Time row**. A file can supply a tick,
  the elapsed and remaining durations of an authored phase clock, an idle timer and a ready cooldown.
  Read those values alongside their SDK-constructed fixture equivalents. Document the RON spellings with
  the other content values. The file and fixture share the record type and the rule's read path.
- **Everything is checked before play**, in `test()`, `run()` and `cargo play --check`, in this order: each
  file against its type; each `Id` and `Prefab` it names, and each `Id` an `ids!` block declares; each
  asset's kind; then the game's own validators, the function each `#[content(validate = ..)]` names and
  nothing else. A validator is given its record, and any `Content<U>` it asks for after it, so a level's
  file is checked against the enemies it names and a broken level is found at startup and not by a test.
  Every file has passed its type and its names before any validator runs. A mistake names the file, the
  field and the nearest name that exists.
- The game's content, with its prefabs, is part of the rule-set identity, so a match agrees on it before it
  starts. A test reads the game's real content, and `with_content(name, value)` adds a record with no file.
- **Data packs** are the year-one commitment (D4), and [an entry of the map](#smaller-entries). The IDs, the
  checks and the identity above are what a pack needs, and they are in the first release.

**Saves are what a player keeps.** A save is a type the game owns, never an image of the world, so it can
outlive the build that wrote it.

- **A saved resource** is the short way: `Game::saved::<Records>(slot)` makes `Records` a game resource that
  is read before the first tick and written whenever a tick commits a change to it. Rules never touch a file.
  **The value it starts with is part of how a run starts**, with the seed and the first scene: a recording
  holds it, and a replay starts from it on any device and writes no slot.
- **A run saved and resumed** is the long way. `Game::save::<T>(capture)` registers the one capture for `T`,
  a read-only function that returns the save. Every request names its type, and a slot's file records the
  type and version it holds.
- **Out: a capture needs no tick.** It is read-only. Asked for by a frame function, it reads the world as
  last committed, at once: no tick is stepped, nothing is admitted, and the digest and both tick counts
  stand. So a pause menu saves a jump in mid-air, stays open and shows `saves.status(slot)` go from `Writing`
  to `Written`, alone and in a match alike. Asked for by a rule, with `Saving`, it reads the tick that rule
  ran in, once it commits. The file is written away from the tick. `save_if(capture, condition)` gives the
  one place that says when a save is allowed, and both routes and `saves.can_save::<T>()` follow it.
  **A capture and its condition are runs outside a tick, so they count nothing.** Either may take `Random`,
  and [draws as its function's first run](#3-rules-and-the-tick) at the game's tick of the world it reads.
  So `can_save` asked twice of one committed world answers the same twice, and a host whose menu asks it
  draws afterwards what a peer whose menu never opened draws.
- **In: a save enters the world as admitted input, in pieces.** `request.scene(..).restoring::<T>(slot)` reads
  the file on the machine that asks and sends its bytes ahead of the request, each piece one action of an
  input frame, budgeted after that tick's commands against the frame `SESSION` encodes whole (about 850
  bytes a tick). The world gathers them as world state, under a limit of 64 KiB unless `#[save(max_kib = n)]`
  says otherwise, and at the tick the last is admitted every machine checks it, decodes it, carries an older
  version forward through its chain and enters the scene with it. The scene's enter functions take `Restored<T>`, and
  [resume the phase](#4-scenes-phases-time-and-pause) the save names. A recording holds the pieces.
- **A restore lands whole or not at all, and its failure never leaves the SDK's step.** When the gathered save
  fails its check, is of a newer version, or an enter function that takes it returns an error, the world is
  left as it was and the tick is stepped again without the restore, inside the one world step the driver
  asked for. A match is not ended by a save that will not load.
- **A save keeps entities for the game, so it is not a second copy of the world.** A field of type
  `Kept<N>` holds the prefab names it was filled from, and entities: for each, the stable name of the prefab
  it was spawned from, whether it is disabled, and the components `N` lists. The capture fills it with
  `Keep`, a read-only parameter: `keep.all(WARDEN)`, or `keep.all((BAT, ELITE_BAT))`, takes every entity a
  rule or a spawn function spawned from those names, the disabled ones too, in the order they were spawned.
  One call brings a save's kept entities back, `entities.respawn(save)`: each is spawned from its prefab,
  with the kept components in place of the prefab's defaults, disabled where it was disabled, in the order
  kept, field after field. So no component is written again as a field of the save and again as the lines
  that respawn it, and a capture cannot quietly leave out what a query skips.
  - **What a spawn must bring, a save must keep.** A [`Prefab<N>`](#2-the-world-entities-components-resources-and-prefabs)
    says in its type what every spawn of it brings, and the definition has no value for those. So
    `keep.all` of a prefab compiles only into a `Kept` that lists all of them, for each prefab named:
    `keep.all(ROCK)` of `ROCK: Prefab<Rock>` into a `Kept<Transform2d>` is a compile error that names
    `Rock`, as a spawn without it is. Into a `Kept<(Rock, Transform2d)>` two rocks spawned with different
    fall speeds come back each with its own. What a file holds of an entity is always enough to spawn it.
  - **After `respawn`, the things of the prefabs a save names are the save's and no others.** `respawn`
    first takes out every entity that `keep.all` of each field's names would take now: those in the world,
    and those the function that calls it has itself spawned or loaded before the call. Then it spawns the
    kept ones. So a scene entered from a save builds its level as it always does and calls `respawn`
    after: the floor, the marks and the things no field names are the load's, and what a field names is the
    save's. Of two coins a map places, with one collected before the save, the restored level has the map's
    floor and exactly the surviving coin. A field filled from a name and holding none of it, because every
    coin was collected, leaves no coin. What is spawned from those prefabs after the call, by a rule or by
    a later map's load, is an ordinary spawn. A game mirrors no list of what it placed.
  - **The tree comes back with them.** A kept entity that hung under another entity the same save keeps
    comes back under it, at its local place, whichever field each is in: a parent is spawned before what
    hangs under it. One whose parent the save does not
    keep, such as a relic on the back of a player's character, comes back with no parent, where it stood in
    the world, and hanging it again is the game's line. What a definition made as a child or a part comes
    back with its parent's prefab and is not kept twice.
  - **A player's character is the scene's to spawn**, by its players' line, and never a save's: what a save
    keeps of it is the game's own fields.
  - **A mistake is found at the capture or at the load, never as a thing missing later.** An entity of a
    named prefab that lacks a listed component fails the capture, with the prefab, the entity and the
    component, and nothing is written. A kept name the game no longer declares makes the file
    `Loaded::Failed`, with the field and the name, unless the save's chain carries it forward: a conversion
    renames a prefab with `kept.renamed("husk", HUSK)` and changes what is kept with `kept.map(..)`. A
    rename is held to what the new prefab's spawn must bring, as `keep.all` is. A file that names a prefab
    whose spawn must bring a component its field does not hold is `Loaded::Failed` too, with the field, the
    name and the component, so no entity is ever spawned short. A conversion from a version that had no
    such field starts it as `Kept::none()`, which names no prefab and so takes nothing out.
  - A `Kept` is in a save and nowhere else. It is not world state, so the save's size limit is its only
    bound.
- **What a save may hold** is what a resource may hold, except `Entity` and `Player`, which name nothing in
  another run, and beside that a `Kept<N>`. A `Timer` and a `Cooldown` are written as the whole wait and the time left, and a phase's
  clock is kept as a `PhaseClock`, so [each comes back as it stood](#4-scenes-phases-time-and-pause), a
  clock whose time is up with what follows still to come included. An
  `Id` whose record a later build removed makes the file `Loaded::Failed`, with the field named.
- Storage is each target's own: a folder on the Mac, the browser's storage in Chrome, the app's folder on the
  simulator. Chrome's is asynchronous, which is why reading is `Loaded` and not a `Result`. A host a match
  service started has its own process's memory and no file
  ([hosted play](#hosted-play-and-invite-codes)).
- **Every save has an owner, said where it is registered**, as a resource's lifetime is (R5).
  - **The match's**: `Game::saved::<T>(slot)` and `Game::save::<T>(capture)`. One value for the game, kept on
    the machine that runs it. In a match that is the host's: only the host's machine reads and writes a
    slot, and only the host's own screen may ask for a save or a restore. A guest's `saves.can_save` is
    false. [A host with no window](#11-multiplayer-an-opt-in-over-input-only-networking) has no screen:
    its process reads the slot its lobby continues from before the first tick, and a rule's `Saving` still
    writes there. That is a host run by hand. A host a match service started reads no slot and writes no
    file: [a hosted match's saves are its own](#hosted-play-and-invite-codes).
  - **A player's: a profile.** `Game::profile::<T>(slot)` gives every player a `T` of their own, kept on that
    player's own machine beside whatever the match saves: a best haul, an unlock, a logbook. In the world it
    is one game resource, `PerPlayer<T>`. A rule writes `books[player].best = haul` in the tick that decides
    the result, for the player it names, who is never whoever sits in that seat next. Any rule may read it,
    and a frame function reads its own player's with `Me`.
- **A profile comes in before its player.** A player's value is in the world before their `PlayerJoined`:
  alone it is read before the first tick, as a saved resource is, and a guest's is carried in from the
  guest's machine by [the entry that builds it](#saved-progress-for-every-player). It is a game resource, so
  it stands across scenes and a rematch.
- **Each machine keeps its own slot equal to what the world confirms for its own player.** Whenever its
  confirmed world changes, a machine compares its own player's value there with what its slot last held, and
  writes where they differ, and no other seat's. The confirmed world changes by a tick the machine commits,
  and by a baseline it installs: on joining, on returning within the grace, and in a repair. So a best the
  host committed while a guest's link was down is on the guest's disk when the baseline that holds it is
  installed, though no tick the guest stepped changed it. A step run ahead writes nothing, a replay writes
  no slot, and a bot has the default and no file.
- **"Its own player" is a stay, not a seat.** A machine keeps the `Player` its value landed for, seat and
  count of joins together, and writes for that `Player` alone. A return within the grace is the same
  `Player`, so what the baseline holds for it is reconciled. When the grace has run out the stay is over:
  whoever a later baseline shows in that seat is another `Player`, whose value this machine never writes,
  and the returning person joins as a new stay, whose value comes in from their slot again. What the world
  confirmed for a stay after its machine last heard of it is lost with the stay. Before a stay's value has
  landed, and after the stay is over, its machine writes nothing, so neither a seat still at its default
  nor a seat's return to the default as its player leaves is ever written.
- **A profile is its player's word.** `#[save(validate = f)]` runs on every machine as the value lands, and
  one that fails it, or its check, lands as the default and the player joins. A write that fails leaves the
  slot behind the world, so the next comparison writes it again, and it shows in `saves.status(slot)` on
  that machine. The first release builds it (O8).
- **Versions.** A save's version and its chain of older types are declared from the first release, in
  [the `rules` module](#1-a-game-one-crate-one-package-one-value) because every machine runs the conversion,
  and a test restores an old file. The promise that a released save loads in a later build is year one's (D4).

**Settings.** `#[derive(Settings)]` on a struct makes each field a control on the panel, with its default
beside its range. They are `thrum-controls`' typed controls ([CREATOR](../CREATOR/DESIGN.md)), so the Mac
panel, the Chrome page and parameter files work as they do today, and the profiler is in every game's panel.

| | A shared setting: `Game::settings::<T>()` | A local setting: `Game::local_settings::<T>()` |
|---|---|---|
| Owner | The world. `T` is a game resource | This screen, kept on this machine |
| Read by | Rules, control functions and frame functions, as `Res<T>` | Frame functions, as `Screen<T>`. A rule cannot take it |
| Fields | What a resource may hold. A raw float is a compile error | Those, and `f32` |
| A panel edit | Enters as a command and changes the world at a tick. A replay holds it | Changes this screen at once |
| A frame function's edit | None: it sends a command, and a rule writes the setting | Through `Screen<T>`: it changes this screen at once and is kept on this machine, as a panel edit is. So an options menu is a frame function |
| In a match | The host's edits are the ones admitted | Each player has their own |

**Names:** the `Content`, `Save` and `Settings` derives, `ids!` and `Slot` in [R1](#r1-describing-a-game); `Kept` in
[R2](#r2-what-world-state-holds); `Content`, `Saving`, `Keep` and `Restored` in [R3](#r3-what-a-rule-may-take); `Saves` in
[R4](#r4-what-a-frame-function-may-take); the catalog in [R5](#r5-looks-cameras-the-interface-and-assets).

### 11. Multiplayer, an opt-in over input-only networking

- **Multiplayer is one line and changes no rule** (K3, D3): `Game::multiplayer(Multiplayer::players(1..=4))`
  with the `multiplayer` feature. A game played alone is the same game with one player.
- **Only input travels** (D1). Every machine steps the same rules from the same admitted input: held actions,
  commands, answers, the roster's changes, a pause, a scene request, the pieces of a save. Nothing of the
  world is replicated while a match runs, so 700 enemies cost the link what none do. A joiner is sent the
  world once, as a baseline, and then steps it. Digests are compared, and a difference is repaired.
- **The SDK implements `SESSION`'s world for the game**, and a game writes none of the steps of
  [the session guide](../../SESSION.md): the rule-set identity, from the game's rules, content and build and
  what its description registers as the program built it, which is each scene's entries in their order and
  every starting value; the world image and digest, from the registered state; the
  action wire, from the action maps and commands; the roster, as [seats](#5-players-actions-and-control); and
  the driven world. Who does what is `SESSION`'s and unchanged: a native process hosts, browsers and the
  simulator join, the world is shown at the confirmed tick, and a match ends with its host.
- **Nothing in a match knows 2D from 3D** (O6). What travels is input, what is compared is a digest of
  registered state, and what runs ahead is a control function. `Transform3d`, `Vec3`, `Rot3` and `Angle` are
  the profile's numbers, with conformance vectors on the three targets, so a 3D world digests, rewinds and
  joins as a 2D one does. A 3D control function runs ahead on the same rows of
  [the table](#5-players-actions-and-control): its components, its action map with its `Heading`, the tick,
  and the level's fixed collision, which is `Level3d` where the scene has 3D space and `Level2d` on the
  ground plane where it has not. The local player's character is shown at its predicted `Pose3d`, and a camera rig that
  follows it or reads its `Heading` has no delay. The first release proves it twice: a rehearsed 3D match
  with no window in WP5, and the 3D starter hosted on the Mac and joined from Chrome in WP14.
- **What a player's own machine runs ahead has three depths.** Each is a declaration, and the first release
  builds the first. Depth 1 changes no rule. Depth 2 predicts what the control function itself launches, so
  firing written as a rule of its own moves into that function, and no rule that judges a hit changes.
  Depth 3 is asked for by the rule that judges the hit, in the one line that names the space, and changes
  no other rule:

  | Depth | What answers at once | How a game says it | First release |
  |---|---|---|---|
  | 1 | The player's own character, against fixed collision | A control function that reads only what can be run ahead | Yes |
  | 2 | What that character launches, and the other players it runs into | `.predicts(..)` and `.against(..)` on the control line, with the launch made by the control function ([entry](#predicted-projectiles-and-contact)) | No: first in the release after (O8) |
  | 3 | A hit judged against what the shooter's screen showed | `space.as_seen_by(player)` in the rule that judges it, and `#[seen]` on a button whose press decides a shot ([entry](#hits-judged-as-the-shooter-saw-them)) | No: after depth 2 (O8) |

  Until depth 2 is built a player's shots and the players they touch are shown at the confirmed tick, and
  until depth 3 a hit is decided at the shared tick. The guides say both plainly.
- **How depth 1 runs.** The SDK gives the control function to `SESSION`'s predicted controller as its step.
  The controller's state is everything the next step depends on: the character's entity and the components
  the function names; the clock it can read, which is the game's tick and the ticks at which the running
  scene and its phase were entered; this player's input state; whether the match is paused; and what the
  function reads of the confirmed world, which is the resources it names, the phase and the level's identity.
  Content and the seed are the rule set's constants.
  In WP5 the live guest and `TestMatch` give the same registered control function to the prediction-enabled
  SESSION client. Its step runs on the isolated local character. Each endpoint owns the captured values,
  with immutable sharing for resources and fixed collision. The SDK compares borrowed snapshots field
  by field using exact encoding equality (`Data::same_encoding` for registered values).
  SESSION owns the 64-tick history, comparison at the confirmed tick and replay. Both clients use
  its adjacent endpoints and corrections for the shown pose. Speculative emissions belong to the
  local screen. It matches them on confirmation by tick, emitting player, invocation, type and ordinal.
- **The whole state is compared with the host's, bit for bit**, so a change to anything the step reads
  corrects it even where the character has not moved. **A step run ahead equals the host's step of that tick
  when the host admitted the frame this machine stepped with and nothing the step reads had changed on the
  host that this machine had not yet been sent.** Where either fails, the tick is corrected when its
  confirmation arrives: the controller returns to the confirmed state and replays its unconfirmed input, and
  the SDK eases the shown pose to the corrected one over a few pictures, except across a `teleport`.
- **Under a bad link.** A player whose input is late keeps their last axes for a moment and then idles, and
  their `PlayerStatus` says so. Nobody else waits for them. A player whose link drops is `Away` for
  `Multiplayer::grace(seconds(30))`, keeps their seat, score and character, and has left after it.
- **The lobby is an ordinary scene on the match's clock** (R8), of type `Lobby`, and the first scene of a game
  that has one. When a player chooses *Host*, the SDK starts `SESSION`'s host and its ticks at once with the
  lobby running, and a peer who joins is sent it as it stands. So a ready mark, a host's panel choice and
  *Start* are input at a tick and world state. *Play alone* is the same lobby with no session.
  `scenes.go_to(Lobby)` returns everyone to it. The host's panel is a frame function of the lobby, so it
  reads content to list what there is to pick. What the host chose stays a game resource, so every later
  round and a rematch read the same plan with nothing copied from scene to scene. A game gives the lobby's
  screen a backdrop, title art and music by [describing `Scene<Lobby>`](#a-game-dresses-the-standard-lobby-wp116)
  (planned 20 December 2026).
- **The standard lobby continues a saved run.** `Lobby::standard().continues::<T>(slot)` shows the host
  *Continue*, beside *Start*, where that slot on the host's machine holds a save of the match's. *Start*
  enters a scene afresh. *Continue* enters one with
  [the save restored](#10-content-assets-saves-and-settings), as `request.scene(..).restoring` does. So a
  host and a friend take up a journey through the standard lobby.
- **The save says which scene it continues in, where a game needs it to.** `continues` enters the scene
  `starts` names, which is right for a game whose every run begins in one place. `.continues_with(slot, f)`
  takes a read-only function of the save that returns the scene to enter,
  `fn fell_from(journey: &Journey) -> Fell`, as `starts_with` takes one of the setup. Every machine asks it
  at the tick the save lands, once the save has passed its check and been carried forward through its
  chain, so it is defined in the `rules` module. So a journey saved in region B is continued in region B
  from a lobby whose *Start* begins in region A, and a scene that checks its save against its own value
  passes. *Start* is not changed by it.
- **A host needs no window** (O8). `cargo play --host` runs the game with `thrum`'s default features off and
  prints the ticket to join by ([entry](#smaller-entries)). No line of the game changes. What the host's
  screen would do in the lobby falls to the lowest seat's player: the panel, *Start* and *Continue*.
- **A host with no window brings its save in before the first tick.** It has no screen to find a file from,
  and `SESSION`'s host with no window has no slot of its own to send one from. So nothing of the save
  travels as input:
  - **The host's process reads the slot**, once, before the first tick, as it reads a saved resource: the
    slot its lobby's `continues` or `continues_with` line names. Where that holds a save of the line's
    type that passes its check and is of no newer version, **the world the host seeds holds the save's
    bytes**, in the state a restore's pieces gather into. The host prints which it found: a save held, an
    empty slot, or a file it could not take, with the reason.
  - **Whether there is a run to continue is read from the world**, the same on every machine. The lobby
    shows *Continue* to the lowest seat's player where the world holds a save, whatever that player's own
    storage holds, and shows *Start* alone where it holds none.
  - **Their press carries no bytes.** It is a request admitted at a tick, as *Start* is. At that tick every
    machine decodes the save the world holds, asks the `continues_with` function and enters the scene, as
    for a restore whose last piece had just landed, and one that fails leaves the world as it was. A peer
    who joined the lobby was sent the bytes in its baseline, and a recording holds them with the rest of
    how the run started. No player's machine reads or sends the host's file.
  - **The world lets the bytes go when the lobby is left**, by *Start* or by *Continue*, so no tick of
    play digests them. The file is read once: a run a rule saves later in that match is on the host's
    disk for the next time it hosts, and a lobby the same match returns to offers *Start* alone.
  - **What only a host's own screen can ask stays with a host that has one**: a save asked for by a frame
    function, and a game's own `request.scene(..).restoring`. On a host with no window `saves.can_save` is
    false on every screen, a `restoring` request is refused with a message that names the lobby's
    `continues`, and a rule's `Saving` writes the host's slot as it always does.
  - **All of this is a host run by hand**, on a machine whose disk is that host's alone. A host a match
    service started shares its folder with every other match's host, so it brings no save in and writes
    none to disk: [a hosted match's saves are its own](#hosted-play-and-invite-codes).
- **`Session`**, in a frame function, is for a game with its own screens, and for a screen that asks whether
  it is alone.
- **Not offered in the first release**: depths 2 and 3 above, and
  [host migration](#smaller-entries).

**Names:** `Multiplayer` and `Lobby` in [R1](#r1-describing-a-game); `Session` in [R4](#r4-what-a-frame-function-may-take); `TestMatch` in [R6](#r6-tests-and-errors).

### 12. Mistakes that explain themselves

- **Every message names the object, the cause and the next step, and has a stable code** (`T0412`) that the
  guide *When something goes wrong* explains with a failing example and its fix. `cargo play --check
  --message-format=json` gives each as a record with its code, source span and suggestion, for an agent.
- **A mistake is caught at the earliest moment that can know it**: by the compiler where a type can say it,
  on the SDK's own traits so the words are the SDK's; by the rules check; at startup, in `test()` and `run()`
  alike, as the error they return, before the first tick; and otherwise in the tick, which is refused with
  the world unchanged.
- A message says only what its check knows. `thrum::Error` is one enum with a variant for each kind of remedy,
  in [the adopted error shape](../../../.agents/skills/thrum-engineering/references/patterns.md).

| When | Mistake | The message says |
|---|---|---|
| Compile | A rule takes `Ui`, `Screen<T>`, `Shown<L>`, `Draw2d`, `Outbox`, `Me`, `Pause` or another frame parameter | That a rule must give the same result on every machine, and to move this to a frame function |
| Compile | A frame function takes `ResMut<T>`, `Entities`, `Emit<T>`, `PhaseMut<P>`, `PlayersMut` or a `&mut` query | That frame functions cannot change the world, and to send a command or write a rule |
| Compile | A spawn function, a condition or a capture takes a parameter that writes | That it may only read, and which parameter to change |
| Compile | A bare `Player` spawned, inserted or removed as a component, or a query that asks for `&mut Player` | That the SDK gives a character its `Player`, and to keep one in a component of the game's own |
| Compile | A frame function asks for `&Transform2d` or `&Transform3d` | To ask for `&Pose2d` or `&Pose3d` |
| Compile | World state holds a `Vec`, a `String`, a reference, a raw float or `usize`; a content record holds a raw float | What to use: `Num`, `Text<N>`, `List<T, N>`, content, or a local setting |
| Compile | A spawn of a `Prefab<N>` without its `N`; `keep.all` of a `Prefab<N>` into a `Kept` that does not list its `N`, or a `renamed` to such a prefab; `invert_y` on an action that is not an `Aim`; `Sprite::new` given a mesh; a field of an action map with no binding; a first scene with no default | Rust's own type error, with the SDK's note on what is missing |
| Startup | An engine pass listed before one it must follow, such as `npc::avoid` above `npc::steer`; a pass listed twice | Both passes, what would go wrong in one sentence, and the step: move it, write `npc::standard()`, or mark it `.placed_on_purpose()` |
| Startup | A scene declares a group, senses, a choice, a routine, a route or a group's avoidance and lists no pass that runs it | The thing, the pass it needs, and to add the pass or write `npc::standard()` |
| Startup | A prefab whose rig has `.motion(..)` and that has neither `Steer` nor `Intent`; a rule or a control function that writes the `Intent` of a prefab that has `Steer` | The prefab, that motion matching needs to know where the body is told to go, and the line to add; or the function, and that the engine writes that `Intent` |
| Startup | A routine nested more than four deep; an option given two routines; a routine for an option no think function of the scene scores | The routine, the option, and what to change |
| Startup | A step function that takes `&mut` of `Steer`, `LookAt`, `Activity`, `Stance`, `Gesture` or `ReachFor` | The function, that a write through the component is not given back when the step is interrupted, and the `StepRun` call to write |
| Startup | An overlay's routine that holds a step which moves, claims, carries, sets an activity or a stance, or holds the choice; a second overlay for one prefab | The routine and the step, and that an overlay looks, gestures, reaches and calls beside what the character chose |
| Startup | A rule tied by `.after` or `.before` to a pass the scene does not list; two crossings for one link kind; `routines.start` with a name no `scene.routine` gave | Both names, and the line to add or remove |
| Check | A path from the `rules` module to an adviser, or a control function that takes `Advised<T>` | That a model's answer differs between machines, and to ask with `Asks` and read with `Advised` in a rule |
| Check | Raw-float arithmetic, an unordered container, a file, a clock or an outside crate in the `rules` module; a path from it to the rest of the game | The line, why it can differ between machines, and what to write |
| Check | `#[cfg(..)]`, `#[cfg_attr(..)]` or `cfg!(..)` in the `rules` module | The line; that a build setting would choose the rules, so a pass could not say which rules are played; and to give the value from `game()` or a shared setting, or for a test to move it out of the module |
| Check | A function, a constant or a static named `rules` at the root of a game's crate, beside the module | The item and its line; that a function declared in its body would have the path of one in the module, which only the module's sources are checked for; and to give it another name |
| Startup | One parameter names a component twice and writes it; two parameters of one rule, or a control function's query and its character, conflict over a prefab | The function, the parameters, the component and the prefab, and what to drop |
| Startup | Two accesses of one function reach one resource and one of them writes it, through a `Params` struct included; a writing parameter of the SDK's taken twice | The function, both parameters and the resource, and which to drop |
| Startup | A scene calls `phases` twice, has two `players().spawn(..)` lines, or has two control lines that could run in one phase | The scene and the lines, and what to write instead |
| Startup | A rule reads a resource nothing provides | The rule, the resource, and `scene.resource(..)` or `Game::resource(..)` |
| Startup, and from `game.run` | A closure or a function pointer takes `Random` | The callable; that draws are keyed by a function's name, which a closure and a pointer do not have; and to write a named function |
| Startup, and from `game.run` | Two functions that take `Random` have one name and are not one function | The path they share; where each is listed, or that a test ran the first; that a draw is keyed by its function's name; and to give one of them another name |
| Startup | A scene's `deals` lists a closure or a function pointer | The scene and the callable; that an open offer holds its function by name, which a closure and a pointer do not have; and to write a named function |
| Startup | Two functions listed in `deals` have one name and are not one function | The path they share and where each is listed; that an open offer holds its function by name; and to give one of them another name |
| Startup | A checked game registers a world-changing function defined outside its declared module | The function, the declared module and the instruction to define the function there |
| Startup | A checked game registers a function pointer | The route and the pointer's type; that a pointer's type does not say where its function is defined; and to list the function by its name |
| Startup | The action maps do not fit an input frame; a command type is too large | The counts or the size, and the limit |
| Startup | A declared prefab name has no definition; a definition names an asset that does not exist; an `ids!` block names a record that does not exist; a content file fails its type, names a record that does not exist or fails the game's validator | The prefab, the constant or the file, the field, and the nearest name |
| Startup, in `run()`, with multiplayer on or given a recording | The game is a sketch | [How to turn the sketch into a checked game](#1-a-game-one-crate-one-package-one-value) |
| Startup, in `run()` | The check has recorded no pass for the rule sources the program was built from: they changed since it last passed, or were never checked | That the rules are not the ones the check passed, and `cargo play` or `cargo play --check` |
| Startup | With multiplayer on: a control function reads what cannot be run ahead | The parameter and `.unpredicted()` |
| Startup | A prefab has a `Body2d` and no `Collider2d`, or a collider with an offset; a `Collider2d::polygon` has fewer than three points or more than eight, or is not convex, or is on a prefab with no `Body2d`; a body's density or mass is not above zero; a scene's rules name `physics::step` twice | The prefab or the scene, what is wrong and what to write |
| Running | A rule spawns or inserts a `Body2d` on an entity with no `Collider2d`, or removes the collider of an entity that has a body | The rule and the entity. The tick is refused |
| Check, with multiplayer on | A component a control function writes is also written by a rule, such as a `Diver` that holds both a kick and a cargo | A note, not a refusal: the control line, the component and the rules that write it; that each such write reaches the player as a correction; and to split the component |
| Startup, in `run()` | No asset store, a stale asset catalog, or a missing prerequisite | What is missing and the command that provides it |
| Running | A spawn of a component the world does not know; a spawn past the world's size; more fixed shapes than the level's recipe holds | The rule, what ran out or is unknown, and the line to add |
| Running | `.choices_with` is given a function the running scene's `deals` does not list, a closure written in the rule included | The rule, the callable and the scene; to list the function in `scene.deals(..)`; and for a closure to write a named function first. The tick is refused |
| Running | `Single` finds none or two; `entities.part` on a prefab with no such part; `level.mark` finds none or two | The rule and what was found |
| Running | An entity, or a player's character, comes to be reached by two parameters of one function over a component one of them writes | The rule, the parameters, the component and the entity, and for a character its player |
| Running | `keep_world` where it is refused | The child, the parent and the cause, with the residual and the bound; the child is where it was |
| At a capture | An entity of a prefab `keep.all` names lacks a component the `Kept` lists | The prefab, the entity and the component, and to list what every such entity has. No file is written, and `saves.status(slot)` says so |
| Running, on screen | An answer or a command is admitted while a modal holds the pause, and no rule marked `.even_when_paused()` takes it | Its type and one notice that it waits. To take it under the pause, the reader must be eligible on the admitting tick and marked `.even_when_paused()` |
| Running, on screen | An offer's deadline or phase boundary closes a player's part with an admitted answer still unread | One loss diagnostic naming the choice type. Explain that the choice was lost unread and how to receive it in time. Call `accept` from an unfiltered scene rule on resume, or from an eligible rule marked `.even_when_paused()` on admission. Phase blocks, `during`, `every` and `when` still apply to a marked rule |
| Running | `go_to` a scene the game was not given; a `request.scene` the running scene does not accept; `possess` of an entity that lacks a component the control function takes | The scene, or the entity and the component, and what to add |
| Running | A rule returns an error, or panics | The rule, the tick and the error, [as each target allows](#3-rules-and-the-tick) |
| Running, on screen | An entity with a look in a scene with no camera, or a 3D look under a 2D camera; a named asset that matches nothing | Once: the scene and the look, or the name and the nearest names |
| Running, on screen | A session is refused or closed | `SESSION`'s reason, including a full match, in words a player can read |
| Running, on screen | In a match, a save or a restore asked for by a screen that is not the host's own, a host with no window's lowest seat included | Once: that the match's saves are on the host's machine; for a guest, that the host asks; for a host with no window, the lobby's `continues` line and a rule's `Saving` |

### 13. Tests without a window, recordings and pictures

- **`game().test()` is the game with no window, device or clock, on the same rules and the same engine path
  as `run()`** (R9). A game played alone has its one player from the start, with their character.
- **Starting is fallible, and fixtures go in before it.** `test()` is `test_setup().start()`, which in order
  installs the fixtures; checks the content; runs every startup check; gives each saved resource its fixture
  or its `Default`, since a test reads and writes no real storage; and enters the first scene. The first
  failure is the error it returns. No tick has been stepped when it returns. A match takes the same
  fixture calls through `TestMatch::setup(game)` ([R6](#r6-tests-and-errors)).
- **A test can tell "not there" from "not yet".** Lookups return a `thrum::Result` whose error says which: a
  join still waiting for its tick, a player with no character, an entity that is gone.
- **What a test changes, it changes between ticks**, and it has landed when the call returns. `game.run(rule)`
  runs any rule function once the same way, so a game's own helpers that take `Entities` or a `Query` set a
  test up. **A change a test makes starts the history that `rewind` reaches from that tick.** So a rewind
  reaches back past a call that changed nothing, as a read-only function given to `game.run` changes
  nothing, and is refused past one that changed the world. A named function run this way keeps [its name](#3-rules-and-the-tick), so it draws from `Random`
  what a scene's first run of it draws at that tick, however often the test calls it, and the call is not
  counted. The test game notes which function it has run under each name, so that a second function of
  that name which takes `Random` is refused before it runs. The note is the harness's own and is in no
  digest. `game.run` registers nothing, so [it takes a function pointer](#1-a-game-one-crate-one-package-one-value)
  in a test of any game.
- **`TestScreen`** runs the scene's frame functions for one player against the world as it stands, with no
  renderer, so a test can open a pause menu, pick an upgrade card and see `offer.status()` change.
- **A question is one picture, and a click or a choice is two, as on a display.** `has_text` and the other
  questions run the frame functions once and answer from that picture. `click(label)` and `choose(key)`
  first run the picture a question runs, which is the one the player is looking at, and find their control
  among the controls it shows. Then they run one more, in which that control's `clicked()` or `chosen()` is
  true: a display hands a press to the picture after the one it landed on, and
  [the live adapter](#9-frame-functions-looks-and-the-interface) does the same. Neither picture moves the
  screen's clock. An input a test gave that no picture has yet seen is seen by the first of the two, as a
  key pressed before the click would be.
  - **The control is found in a whole picture, never in one still being described.** It is chosen once
    the first picture is complete, among the controls that picture shows. While the picture
    holds a modal, only the modal's controls can be found, and a control behind it fails the call. A label
    or a key that no control in reach has, that two have, or whose control is disabled fails the call too.
    Each failure names the target and which of these it was, and runs no second picture.
  - **The second picture gives the press to the control that was found and to no other.** It is that
    control where it has the found control's [identity](#9-frame-functions-looks-and-the-interface) and
    still has the label or the key asked for. The control takes the press as the second picture describes
    it, which is where every control takes a press: its `clicked()` or `chosen()` is true there, once.
    Where the second picture describes no such control, because
    the first picture's own frame functions turned the page, nothing is pressed and the call fails with
    the target.
  - **So `Ok` means the named control was pressed, once, and an error means the named press reached no
    control.** After an error the press the call named has run no handler, and no command, answer, request
    or `Screen` value has changed by it.
    A button whose handler opens a modal is pressed like any other: the call succeeds and the next question
    sees the modal.
  - **What a pending input does is that input's own, whichever way the call ends.** A key the test gave
    before the call acts in the first picture the call runs, as it would in the picture of a question
    asked in the call's place, and what it did stands. With a modal's Confirm button focused, Enter and
    then `click("Missing")` press Confirm once, by the key, and the call fails naming Missing, with
    nothing pressed by name.
  - After a picture the test explicitly discarded, the screen still shows the last one submitted.
    Questions answer from it, and a click or a choice is found in it with no new first picture.
- **`TestScreen` carries a modal's few routing rules, and no layout.** A game built with the default
  features off [links no interface crate](#one-crate-with-versions-and-features), so `TestScreen` cannot
  use `GAME-UI`'s router. For the column an SDK modal is, it holds these of
  [`GAME-UI`'s rules](../GAME-UI/DESIGN.md#7-focus), and a test may rely on these and no others:
  - A modal that opens gives focus to its first enabled control.
  - Up and Down move focus by one enabled control and stay at the ends. Left and Right have no candidate.
    Tab walks on and wraps. Enter and Space press the focused control.
  - While a modal is open nothing outside it is focused or pressed. With no modal open the interface takes
    no key.
  - Hover, hit boxes, a press that slides off its control, touch and the focused style need a layout. They
    are `GAME-UI`'s, and are proved through the window on each target.
- **`TestMatch::new(game)`** takes the game's ordinary `fn() -> Game`. The harness calls it once to build
  the host and again for each new peer world created by `join(link)`. Each call registers fresh rule and
  frame callbacks, so the mutable state a callback captures when registered belongs to that world.
  The worlds step in simulated time over SESSION's rehearsal. A late join installs the host's confirmed
  baseline in the new peer. Baseline repair on an existing machine uses its compiled program and preserves
  its local screen and slots.
- **A recording** is the input a run admitted, with the game's seed, the scene it started in and the value
  each saved resource started with. A profile read before the first tick, which is a lone player's and a
  host's, is such a value and is held the same way, so a run replays alike on a device with another unlock
  history. A guest's is in the input, as the pieces it was admitted in. The scene is held with the value
  it was entered with, in the portable encoding of its fields, so a run started in a scene
  [a restart returned to](#the-tool) replays whatever kinds that value holds. A recording begun at
  [a code reload](#code-that-reloads) that installed the world image starts from that image, which it
  holds in place of the seed, the scene and those values. One begun at a reload that refused the image is
  a recording from the start, of the scene the rebuilt game entered. **A recording from the start also
  holds the counts its world started from**: entity handles given, scenes entered, level pieces given and
  the joins each seat has seen. They are nothing in a game started by hand and are
  [the counts a restart handed over](#the-tool) in one a restart started. A replay starts its world from
  them and seats its player as that run did, so every name the run gave is the name the replay gives.
  Every game that runs has checked rules
  ([section 1](#1-a-game-one-crate-one-package-one-value)), so every recording has them behind it, the
  one-file starter's included, and a recording made on one device replays on another (D1).
- **A recording holds each input at the committed tick that admitted it**
  ([the two counts](#4-scenes-phases-time-and-pause)). That keeps which inputs were admitted together, and
  how many paused ticks the run committed, as a gap in the numbers and never as a wait. A replay commits
  the same ticks, the empty ones without waiting on a clock. With the original rules it reproduces the
  digest at every committed tick through the end. When a rule edit keeps the recorded inputs compatible,
  `play_recording` applies them at those ticks under the new rules. The maker can then ask whether the
  recorded jumps still clear the level.
- **A picture.** `cargo play --shot <file>` runs a game offscreen for a number of ticks, under a recording if
  one is given, and writes the frame the engine submitted, through [T2 capture](../T2-CAPTURE/DESIGN.md). It
  needs no screen and no permission.

**Names:** the harness, with what each call returns, in [R6](#r6-tests-and-errors).

### 14. Running a game, documentation and templates

One command for each target, the same for every game, from the game's folder. The template ships them as
Cargo aliases onto the engine's tool. The game's `main` is the same file on every target.

| Command | What it does |
|---|---|
| `cargo play` | Cooks and watches `assets/`, writes the asset catalog, checks the rules, builds, opens the Mac window with its panel |
| `cargo play --web` | The same for Chrome: builds for wasm32, serves the page and the store on loopback, prints the URL |
| `cargo play --ios` | Builds and starts the game on the iPhone simulator, through [GAME-UI](../GAME-UI/DESIGN.md)'s one shell |
| `cargo play --check` | The rules check and every startup check, with no window. A pass is recorded, so a build Cargo makes of the same rule sources runs. `--message-format=json` for an agent |
| `cargo play --record <file>`, `--replay <file>` | Records a run while a person plays, and shows one. The one-file starter records as it stands |
| `cargo play --shot <file>` | Writes a picture |
| `cargo play --scene <name>` | Starts in another scene, with its default value, or with the value given in RON where it has none: `--scene 'Level(def: "cellar")'` |
| `cargo play --host [--port <n>]` | Hosts a match with no window, and prints the ticket to join by and what it found in the slot its lobby continues from (O8) |

Each command refuses a sketch with the repair from [section 1](#1-a-game-one-crate-one-package-one-value). A game started any other way, such as `cargo run`
or an editor's run button, goes through the same `run()`, which plays only rules the check has passed as
they were built.

**From WP23 these are the commands of one installed tool, `thrum`** ([the tool](#the-tool)), which a game in
its own repository can run: `cargo play` is `thrum run`, `--check` is `thrum check`, `--shot` is `thrum shot`
and `--host` is `thrum serve`. `cargo play` stays in the engine's checkout as an alias for the same code,
with the flags above, until WP10.

- **Reference.** Every public item of `thrum` has a doc comment with an example, and every example is a doc
  test. `./dev check` fails a public item without one.
- **Guides**, in `docs/sdk/`: *Start here* (the four sentences and the fifteen words); *Your first 2D game*,
  whose first page ends with a ship you steer; *Your first 3D game*; *Make it multiplayer*; *Numbers*; *How do
  I…* (short answers by task); *When something goes wrong* (by code). A guide teaches only what is built, and
  each code block in a guide is compiled by the docs check. They are chapters of [the book](#the-book), and
  each is written by the work package that builds what it teaches.
- **One file for agents.** `docs/sdk/REFERENCE.md` is generated from the reference and the guides, and the
  docs check fails when it is stale.
- **Templates**: `2d`, `platformer`, `top-down`, `multiplayer` and `3d`, each from the work package
  [the tool](#the-tool) names. `thrum new <folder> --template <name>` writes a game that
  builds, runs, records and passes its check as written, with `src/lib.rs` holding `game()`, `src/rules.rs`,
  a test, and an `AGENTS.md` that points an agent at the one file. A game made this way lives outside the engine
  checkout and names `thrum` by the source and version its tool was built from.
- **Judged by a change the guides did not show**, as well as by a clean start: a second enemy variant, a
  reconnect during a choice.

## The reference

Every name a game touches in the first release, once, with its methods, so that a reader finds a name and
does not guess one (K10). [The core](#the-core) says what each means and what always holds. An entry of
[the extension map](#the-extension-map) lists its own names, and the entries the first release builds
([3D space](#3d-space-and-a-kinematic-character), [rigid bodies in 2D](#rigid-bodies-in-2d),
[camera pitch](#camera-pitch-and-rigs), [gamepads](#gamepads) and [audio](#audio)) are part of this
reference. A spelling here is
[a builder's to change](#what-a-builder-may-change), in a line of the log.

**Index.** The group that holds each type:

`Actions` R1 · `Angle` R2 · `Answer` R3 · `Asked` R3 · `Away` R1 · `Axis` R2 · `Backdrop` R5 · `Backdrops` R5 · `Bindings` R4 ·
`BotInputs` R3 · `Bundle` R3 · `Button` R2 · `Camera2d` R5 · `Camera3d` R5 · `Collider2d` R2 · `Color` R5 · `Commands` R3 ·
`Content` R3 · `Cooldown` R2 · `Delivery` R4 · `Disabled` R3 · `Draw2d` R4 · `Draw3d` R4 · `Emit` R3 ·
`Entities` R3 · `Entity` R2 · `Error` R6 · `Events` R3 · `Family` R3 · `Found` R3 · `FoundTiles` R3 ·
`Frame` R4 · `Game` R1 · `Ground` R5 · `Heading` R2 · `Hit` R3 · `Id` R2 · `InputContext` R1 · `Inputs` R3 ·
`Joined` R3 · `Keep` R3 · `Kept` R2 · `Key` R1 · `Keys` R1 · `Layer` R2 · `Layers` R2 · `Level2d` R3 · `LevelMut2d` R3 ·
`LevelPiece` R2 · `Light` R5 · `Light2d` R5 · `Lighting2d` R5 · `Link` R6 · `List` R2 ·
`Loaded` R4 · `Lobby` R1 · `LocalActions` R1 · `Mark` R1 · `Material` R5 · `Me` R4 · `Model` R5 · `Mouse` R1 · `Move2d` R3 ·
`Moved2d` R3 · `Multiplayer` R1 · `MyInput` R4 · `MyOffer` R4 · `Near` R3 · `Num` R2 · `Offer` R3 ·
`OfferId` R2 · `Offers` R3 · `Outbox` R4 · `Params` R1 · `Part` R1 · `Pause` R4 · `Pausing` R1 · `Peer` R6 ·
`Pending` R3 · `PerPlayer` R2 · `Phase` R3 · `PhaseClock` R2 · `PhaseMut` R3 · `Placed` R3 · `Player` R2 · `Players` R3 ·
`PlayersMut` R3 · `PlayerStatus` R3 · `Pointer` R4 · `Pose2d` R4 · `Pose3d` R4 · `Prefab` R2 · `PrefabDef` R2 ·
`Query` R3 · `Random` R3 · `Rect` R2 · `Request` R4 · `Res` R3 · `ResMut` R3 · `Restored` R3 · `Result` R6 ·
`Rot3` R2 · `Save` R1 · `Saves` R4 · `SaveStatus` R4 · `Saving` R3 · `Scene` R1 · `Scenes` R3 · `Screen` R4 ·
`Seconds` R2 · `Session` R4 · `Settings` R1 · `ShaderInputs` R5 · `Shape2d` R5 · `Shown` R4 · `Side` R2 · `Single` R3 · `Sky` R5 ·
`Slot` R1 · `Space2d` R3 · `Spawn` R3 · `Sprite` R5 · `Stick` R2 · `SunAngle` R5 · `Swept` R3 · `Tally` R3 · `TestGame` R6 · `TestMatch` R6 ·
`TestMatchSetup` R6 · `TestScreen` R6 · `TestSetup` R6 · `Text` R2 · `Tick` R3 · `TickNumber` R2 · `Tile` R3 · `Tilemap` R3 ·
`Tileset` R1 · `Timer` R2 · `Touch` R1 · `Transform2d` R2 · `Transform3d` R2 · `Ui` R5 · `Vec2` R2 · `Vec3` R2 · `With` R3 ·
`WithDisabled` R3 · `Without` R3

`Body2d`, `Physics2d`, `Contact2d` and `ContactKind` are in [rigid bodies in 2D](#rigid-bodies-in-2d).

### R1. Describing a game

```rust
Game::new("Skylark")
    .add(rules_module!(crate::rules))            // rules_module! takes the local module or the rules crate path
    .scene(f) | .scene((rules::level, screens::level))   // one function, or several that describe one scene
    .add(rules::prefabs)                        // fn(Game) -> Game, to keep a part of the description elsewhere
    .resource(value)  .component::<T>()  .prefab(NAME, definition)
    .settings::<T>()  .local_settings::<T>()  .content::<T>("folder")
    .saved::<T>(slot)  .save::<T>(capture)  .save_if::<T>(capture, condition)    // the match's saves
    .profile::<T>(slot)                         // each player's own, on their own machine
    .multiplayer(Multiplayer::players(1..=4))  .lobby(Lobby::standard().starts(Arena))
    .max_entities(n)  .tick_rate(hz)
    .run() -> thrum::Result
    .test() | .test_in(scene) | .test_setup()      // R6

// A scene function: fn level(scene: &mut Scene<Level>). Each line is a place in the written order.
scene.resource(value)  .on_enter(f)  .on_exit(f)  .rules((..))  .add(part)
scene.players()
    .spawn(hero_at_start)       // a prefab, or a read-only function that returns what to spawn
    .control(run_and_jump)      // runs here in the written order, once for each player's character
    .during(Stage::Playing)     // optional: only in this phase
    .when_away(Away::Idle)      // optional: Idle (the default); Remove; Bot: the seat counts as a bot while away,
                                // so `BotInputs::is_bot` is true of it and a rule writes its input
    .unpredicted();             // required in a match when `control` reads what cannot be run ahead
scene.phases(Stage::Playing)
scene.phase(Stage::Wave)
    .on_enter(next_wave)  .rules((steer, fire, hit))  .on_exit(clear_enemies)
    .lasts(seconds(60)) | .lasts(round_length)             // a time, or a read-only function asked once, on entry
    .then(Stage::Intermission) | .then_run(next_round)     // a phase, or a rule run once when the time is up
scene.accepts::<Level>()  .accepts_from_anyone::<Level>()  .unpausable()
scene.deals(hand_for) | .deals((weapon_hand, shield_hand))   // the named functions `.choices_with` may be given here
scene.space2d(Space2d::cells(4.0))  .level_shapes(n)       // part of the rules, so the same for every player
scene.physics2d(Physics2d::gravity(vec2(0, -9.81)))        // rigid bodies in 2D: what `physics::step` steps with
scene.tiles(Tileset::new(art::TILES)                       // how this scene reads a tile map
    .solid('#', TERRAIN)  .one_way('=', TERRAIN)  .marks('@', START)
    .spawns('o', COIN)  .spawns('m', moth_at)              // a prefab, or a read-only function given `Placed`
    .draws(':', art::tiles::VINE)                          // drawn and not solid; a space is nothing
    .tile_size(1.0))
// The lines that describe a screen:
scene.camera(..)  .background(colour)  .backdrop(Backdrop::new(art::SKYLINE).parallax(0.3))   // once a layer
scene.lighting(Lighting2d::ambient(Color::NIGHT))          // a lit 2D scene; .sharp()  .lights(n)
scene.sky(Sky::clear())  .ground(Ground::flat())  .place(model).at(x, y, z).turned(angle).scaled(s)
scene.each_frame((animate_hero, status, pause_menu))  .on_show(f)  .screen(value)  .input_context(NAME)

// On a rule or a group, where a scene lists it:
scene.rules((steer, fire.every(seconds(0.4)), (hit, die).when(wave_is_on), end_talk.even_when_paused()));
scene.rules((foes_think, foes_move).during((Stage::Dark, Stage::Reckoning)));   // one phase, or a tuple of them

fn hero_at_start(joined: Joined, tiles: Level2d) -> impl Spawn      // joined.player; any read-only parameter
fn moth_at(placed: Placed) -> impl Spawn                            // placed.at .cell .glyph; any read-only parameter
// A spawn function returns `impl Spawn`: a prefab at a place, `HERO.at_point(start)`, or a tuple of components,
// `(Shape2d::triangle(1.0), Transform2d::at(x, -7))`, as `entities.spawn` takes either (R3)
fn run_and_jump(hero: &mut Hero, at: &mut Transform2d, body: &Collider2d, controls: &Controls, tick: Tick)

Multiplayer:  Multiplayer::players(1..=4)  .pause(Pausing::Nobody | Host | Anyone)  .grace(seconds(30))
              .service(url)  .page(url)   // hosted play: where matches are found, and where the web build is served
Lobby:        Lobby::standard()      // alone, host or join by a link, a paste or a launch argument; who is here; why a match closed
              .title("Emberline")    // the heading in place of "Lobby"; "" shows none (WP116)
              .ready_up()            // a ready mark each player sets for themselves
              .host_panel(pick_arena)                       // each change is sent as the host's command
              .starts(Arena) | .starts_with(arena_from)     // asked at the tick *Start* is admitted
              .continues::<Journey>(Slot::AUTO)             // *Continue* for the host, where the slot holds a save:
                | .continues_with(Slot::AUTO, fell_from)    // into the scene `starts` names, or the one the save says
// fn pick_arena(ui: &mut Ui, setup: &mut Setup, arenas: Content<ArenaDef>): any read-only frame parameter after the two
// fn arena_from(setup: &Setup, arenas: Content<ArenaDef>) -> Arena: any read-only parameter after the first
// fn fell_from(journey: &Journey) -> Fell: the scene a save continues in; any read-only parameter after the first
// `Setup` is the game's own `Data` type. An `Id` has no default, so the game writes one that names a declared record:
//   impl Default for Setup { fn default() -> Self { Setup { arena: HARBOUR } } }
// The lobby keeps it in the world as a game resource: every screen shows the host's choice, a late joiner is sent
// it, and every later scene reads it as `Res<Setup>`.

prefabs! {                                              // a game's names, declared together
    pub const BAT: Prefab = "bat";
    pub const SHOT: Prefab<(Shot, Velocity)> = "shot";  // needs these from whoever spawns it
}
ids! { pub const FIRST_WAVE: Id<WaveDef> = "first"; }   // an ID the code names; checked at startup
Layer::new("enemies")  Mark::new("start")  Part::new("back")  InputContext::new("shopping")   // typed constants
Slot::new("records")   Slot::AUTO                       // InputContext::PLAY is the default context
```

| Derive | Its attributes | What it gives |
|---|---|---|
| `Component`, `Resource`, `Event`, `Command`, `Data` | — | Plain data of [the kinds world state holds](#2-the-world-entities-components-resources-and-prefabs). Each is `Data` too, so one derive lets a type nest in another and in a save. Each also gives `Clone`, `PartialEq` and `Debug`, as `Save` does, so a test compares two values |
| `Scene`, `Phase` | — | `SceneType` on a struct whose fields the scene is entered with; `PhaseType` on an enum, which is `Data` too, so a save keeps a phase. Bounds are written on those traits, and a game writes the derive and never the trait |
| `Actions`, `LocalActions` | `#[bind(..)]` or `#[sent]` on each field, `#[context(NAME)]` on the struct | A map of `Button`, `Axis`, `Stick` and `Heading` fields; a name for each field, `Controls::JUMP`; and `Controls::idle()`, nothing held and every value at zero |
| `Content` | `#[content(validate = f)]`, with `fn(&T) -> thrum::Result`, which may take `Content<U>` parameters after the record | `ContentType`. A record may also hold `String`, `Vec<T>`, a `Tilemap`, a typed asset name and a `Prefab<N>` |
| `Save` | `#[save(version = 2, from = RecordsV1)]`, `max_kib = n`, `validate = f` | A versioned save, which may hold `Kept<N>` fields. `impl From<RecordsV1> for Records` carries an old file forward |
| `Settings` | `#[slider(4.0..=14.0, default = 9.0, label = "Run speed")]`, which also takes `step = 0.5` and `unit = "°"`; `#[toggle]`; `#[readout]` | A control on the panel for each field |
| `Params` | — | A struct of rule parameters, or of frame parameters, that is itself a parameter, with methods of the game's own |

```rust
#[derive(Actions)]
pub struct Controls {
    #[bind(Keys::A_D, Keys::LEFT_RIGHT, Touch::stick_x())]                  pub run: Axis,
    #[bind(Keys::WASD, Keys::ARROWS, Touch::stick())]                       pub walk: Stick,
    #[bind(Key::Space, Mouse::LEFT, Touch::button("Jump"), Touch::tap())]   pub jump: Button,
    #[bind(Mouse::look_x(), Touch::look_x())]                               pub look: Heading,
    #[sent]                              pub aim: Heading,   // no device: a frame function sets it through `MyInput`
}
#[derive(LocalActions)] #[context(SHOPPING)] pub struct ShopKeys { /* the same kinds of field */ }
// What `#[bind(..)]` takes, by the kind of field it fills:
//   Button:   Key::Space, Key::Escape, Key::E and every other key by its name;  Mouse::LEFT, RIGHT, MIDDLE;
//             Touch::button("Jump"), a button drawn on a touch screen;  Touch::tap(), a tap anywhere else
//   Axis:     Keys::A_D, Keys::LEFT_RIGHT, Keys::W_S, Keys::UP_DOWN, a pair of keys;  Touch::stick_x(), one
//             axis of the drawn stick;  Touch::drag_x(), a finger dragged left and right anywhere on the screen
//   Stick:    Keys::WASD, Keys::ARROWS;  Touch::stick(), a stick drawn on a touch screen
//   Heading:  Mouse::look_x();  Touch::look_x(), a drag on the half of the screen with no stick
//   A pad:    for each kind, the names the entry "Gamepads" lists: Pad::SOUTH, Pad::LEFT_STICK_X, Pad::LEFT_STICK

#[derive(Content)] #[content(validate = WaveDef::validate)]            // thrum::Error::invalid(field, why)
pub struct WaveDef { pub enemy: Prefab, pub count: u32, pub speed: Num, pub next: Option<Id<WaveDef>>, pub taunts: Vec<String> }
// In a RON file a `Num` and a `Seconds` are decimals, a vector is `(1.5, 0.0)` and an `Angle` is `Degrees(35)`.

#[derive(Save)] #[save(version = 2, from = RecordsV1)]
pub struct Records { pub best: List<(Id<LevelDef>, Seconds), 64>, pub coins: u32 }

#[derive(Params)]                           // 't is the tick the rule runs in
pub struct Strikes<'t> { shades: Query<'t, &'t mut Health, With<Shade>>, ledger: ResMut<'t, Ledger>, struck: Emit<'t, Struck> }
impl Strikes<'_> { pub fn strike(&mut self, shade: Entity, damage: i32, by: Player) { /* .. */ } }
fn pulse_halos(halos: Query<(&Halo, &Transform2d)>, space: Space2d, mut strikes: Strikes) { /* .. */ }
```

### R2. What world state holds

```rust
// Numbers (section 8). In a frame function a Num or a vector becomes a float with .f32(), an Angle with .radians().
Num:          num(6.5), a const;  Num::from(integer);  sqrt abs floor ceil round min max clamp lerp sign;  to_i32()
Vec2, Vec3:   vec2(x, y), vec3(x, y, z);  Vec2::lit(0.8, 1.4), a const;  ZERO;  fields x, y and z;
              length  length_squared  normalized_or_zero  clamp_length  clamp_to(rect)  distance  dot  lerp;  in 3D, right()
Angle:        Angle::degrees(35.0), ::turns(0.1), ::of(vector) (the way a vector points), ::between(a, b);
              sin  cos  direction  direction_xz  toward(target, at_most) (a turn limited to a rate)
Rot3:         Rot3::IDENTITY, ::about_y(angle), ::facing(direction);  forward() -> Vec3,  heading() -> Angle
Seconds:      seconds(0.4);  Seconds::lit(0.4), a const;  ZERO;  adds, subtracts and scales by a Num;
              one divided by another is a Num;  num() -> Num, to multiply a speed by
Rect:         Rect::new(min, max), ::centered(point, w, h);  min, max;  center()  contains(point)

// Time, counted in the game's ticks (section 4).
TickNumber:   a tick to keep or compare: what `tick.number()` and `tick.after(d)` give
Timer:        a deadline that may not be set.  Timer::IDLE,  Timer::after(tick, wait),  start(tick, wait),  clear();
              running(tick): set and not yet reached, a window;  finished(tick): set and reached;
              left(tick) -> Seconds;  fraction(tick) -> Num, from 0 when it was started to 1 when it is reached
Cooldown:     something that may happen again after a wait.  Cooldown::READY,  Cooldown::ready_after(tick, wait);
              ready(tick);  take(tick, every) -> bool: if ready, starts the wait and returns true;
              left(tick) -> Seconds;  fraction(tick) -> Num, 1 when it is ready
              In a save a Timer and a Cooldown keep the whole wait and the time left, so `left` and `fraction`
              read after a restore what they read at the capture
PhaseClock:   a phase's whole clock, in ticks, to keep in a save: what `phase.clock()` gives and `resume` takes.
              time() -> Seconds, how long the phase has run;  left() -> Option<Seconds>: a time above zero
              while its length runs, zero while the time is up and what follows is still to come (inside
              the tick the time is up, and from a resume with such a clock until the first tick after it,
              where a save's capture reads it too), None where it has no length or what follows has
              happened.  A clock an enter function of the phase takes reads time() of nothing and left()
              of the whole length.
              PhaseClock::at(time), with no length, and .ending_in(left): one made by hand, for a test and
              for a save's conversion from a version that kept only the time.  It holds the times given,
              and `resume` turns each into ticks at its game's rate as every length is turned (section 4),
              so a clock made from the `time()` and `left()` another gave resumes as that one does

// Names. Each is Copy and compared.
Entity:       one life of a slot.  `spawn` returns it, a query names it, and a component may keep it
Player:       one stay in a seat.  index() -> u32, the seat, for a place in a line or a colour;  Player::FIRST
Id<T>:        a content record's stable name, declared in `ids!` or found with `Content::find`
Prefab<N>:    a spawn is a prefab at a place, with this spawn's own differences:
              BAT.at(3.0, 0.0)  .at(x, y, z)  .at_point(p)  .at_local(x, y)  .turned(angle)  .scaled(s)
              .with(component)  .tweak(|c: &mut C| ..)  .under(parent);   BAT.variant() -> PrefabDef
              .child(spawn): a child of this spawn's own, beside the definition's;  .disabled(): it lands disabled
PrefabDef:    PrefabDef::new(bundle), or BAT.variant(), a definition that starts as another prefab's;
              .with(Health(8))  .tweak(|sprite: &mut Sprite| ..)  .child(AURA.at_local(0.0, 0.2))  .part(EYE, spawn)
              .part(BACK, ()): a part with nothing on it, a socket
Layer, Layers:  `.on(..)` takes a Layer, a tuple of them, or a Layers, a set chosen first:
              Layers::of((TERRAIN, LEDGES)),  .with(LAYER),  .without(LEDGES)
Mark, Part, Slot, InputContext:  typed constants (R1)
OfferId:      one open offer, to keep in a resource
LevelPiece:   one thing a rule added to the level: what `add_rect`, `add_segment` and `add_tiles` return and
              `remove` takes

// Text and containers.
Text<N>:      up to N bytes of UTF-8, such as a player's name.  Text::from(".."), cut at N;  as_str()  len()  is_empty()
List<T, N>:   at most N values, in order.  In a resource, a scene's fields, a save or a `Data` struct kept in one,
              and as a rule's local.
              List::new(), List::from(array);  push(v) -> bool (false when full),  pop(),  insert(i, v) -> bool,
              remove(i) -> T,  clear(),  retain(|v| ..);  len()  is_empty()  is_full()  get(i) -> Option<&T>  list[i]
              first()  last()  contains(&v)  iter()  iter_mut()
PerPlayer<T>: one T for each seat, the default again when the seat's player leaves.  In a resource or a save.
              per[player], which refuses the tick for a player who has gone;  get(player) -> Option<&T>,
              get_mut(player);  iter() -> (Player, &T) and iter_mut(), for the players here, in seat order;
              departed(player) -> Option<&T>: what a leaver's seat held, for the rest of the tick they leave in
Kept<N>:      entities a save keeps, with the prefab names it was filled from (section 10).  In a save only.
              What `keep.all(..)` returns and `entities.respawn(save)` brings back.  N lists at least what each
              named prefab's spawn must bring.  len()  is_empty()  iter() -> (&str, &N), each entity's prefab
              name and what was kept of it;  in a save's conversion, renamed(old_name, PREFAB),  map(|old| new)
              and Kept::none(), which names no prefab

// Places.
Transform2d:  Transform2d::at(x, y) .turned(angle) .scaled(s);  fields position, turn, scale;  teleport(point);
              follow(&moved): stands where the move ended.  The move's legs, with the time each took, are this
              tick's path, added to the path the entity has where the move began where it stands (section 7)
Transform3d:  Transform3d::at(x, y, z) .turned_y(angle) .facing(direction) .scaled(s);  fields position, rotation,
              scale;  teleport(point)  follow(&moved)  face(direction)  turn_y(angle)  forward() -> Vec3
              heading() -> Angle;  turn_toward(direction, at_most): a turn about y toward that way, limited to a rate
Collider2d:   Collider2d::circle(r), ::rect(w, h), ::capsule(r, length)   .offset(x, y)  .on(LAYER)
              ::polygon(&points): a convex polygon of three to eight points, the shape of a rigid body
Side:         Left | Right.  Kept in a component as any name is

// Action kinds: the fields of an action map (section 5).
Button:       .held .pressed .released: bool;  .presses: how many since the last tick;  Button::held(bool), for a bot
Axis:         a Num from -1 to 1, used as one;  Axis::of(n)
Stick:        a Vec2 no longer than 1, used as one;  Stick::toward(v);  Stick::ZERO, RIGHT, LEFT, UP, DOWN
Heading:      an Angle the player's own machine keeps.  angle()  direction()  direction_xz();
              Heading::of(angle), Heading::toward(direction), for a bot and for a `#[sent]` field
```

### R3. What a rule may take

A control function, a spawn function, a condition and a capture take the read-only ones among these
([section 3](#3-rules-and-the-tick)), and [the table of section 5](#5-players-actions-and-control) says which a
match runs ahead.

```rust
Query<D, F>:  the entities that have D, in the order they were spawned.  In D, &T reads, &mut T writes and Entity names;
              Option<&T> and Option<&mut T> are Some where the entity has T, and the query visits it either way.
              F filters: With<T>, Without<T>;  Disabled, which gives the disabled entities and no others;
              WithDisabled, which gives the disabled with the rest;  and a tuple of filters, which gives what
              every one of them gives.
              iter(), or `for item in &query`;  get(e),  get_mut(e): each takes an Entity or an Option<Entity>;
              under(parent): the children of `parent` that the query matches, in the order attached;
              pair_mut(a, b) -> Option<(item, item)>: two different entities at once, None when one is missing;
              of_player(p): that player's character, where the query matches it;  count() -> u32,  is_empty(),
              par_each(|item| ..)
Single<D, F>: the one entity that matches, used as its item;  into_inner() to take a tuple apart.  None or two
              refuses the tick and says which.  Option<Single<..>> is none or one
Res<T>, ResMut<T>:  a resource, used as its value.  `Res<Level>` of the running scene's type is the scene's value
Entities:     spawn(spawn_or_tuple) -> Entity;  despawn(e) -> bool, true for the call that despawns it;
              insert(e, component), which replaces one of that type already there,  remove::<C>(e);
              respawn(save): every entity the save's `Kept` fields hold, each from its prefab, in place of
              whatever stands of the prefabs those fields name (section 10);
              attach(child).to(parent).keep_world() | .keep_local(pose);
              detach(child).keep_world() | .keep_local() | .at(pose);
              disable(e) -> bool,  enable(e) -> bool, each true for the call that changes it;
              and everything Family has.  Every edit lands when the rule finishes
Family:       the tree, read as the rule found it, for a function that changes nothing.  alive(e) -> bool,
              parent(child) -> Option<Entity>,  children(parent), in the order attached,
              part(parent, PART) -> Entity, which refuses the tick if its prefab has no such part,
              world2d(e) -> Transform2d,  world3d(e) -> Transform3d: its place in the world, through its parents
Events<T>:    read(): this tick's events, in the order sent.  The game's own, and PlayerJoined { player },
              PlayerLeft { player, name },  PlayerAway { player },  PlayerBack { player },
              CharacterSpawned { player, character }
Emit<T>:      send(event)
Tick:         number() -> TickNumber;  dt() -> Num, a tick's length in seconds, to multiply a speed by;
              seconds(),  in_scene(),  in_phase() -> Seconds;  every(d) -> bool,  after(d) -> TickNumber,
              reached(t) -> bool;  Tick::test(number), for a unit test of a pure function
Random:       draws keyed by the game's seed, the game's tick, the name of the function that asks and how many
              times it has run inside a tick at that tick (section 3).  A run outside a tick, which is a
              save's capture, its condition and a test's `game.run`, draws as the first run and is not
              counted.  A named function takes it;  a closure or a function pointer that does is refused,
              and so are two functions of one name that both do.  between(a, b),  below(n),  chance(p),
              angle(),  direction(),  pick(items) -> Option<&T>,  and for_entity(e) inside par_each
Scenes:       go_to(scene) -> bool,  restart() -> bool: false when the tick's one transition is taken.
              `go_to` of the running scene's type leaves it and enters it with the new value
Phase<P>:     get() -> P,  is(p) -> bool,  time() -> Seconds, how long it has run;  clock() -> PhaseClock
PhaseMut<P>:  everything Phase<P> has, and go_to(p) -> bool;  resume(p, clock) -> bool, in a scene's enter
              function: the phase carries on with that clock tick for tick, its `every` rules with it.  No
              enter function and no `lasts` function is asked.  What follows the length (`then`, `then_run`)
              happens once: when the time left runs out, in the first tick where the clock's left() was
              zero, and never where it was None

Inputs<A>:    of(player) -> &A,  iter() -> (Player, &A),  any(|a| ..)
BotInputs<A>: set(player, A),  is_bot(player) -> bool
Players:      iter(): each Player here, by value and in seat order, so the loop may change the roster;
              count(),  host() -> Player,  name(p) -> Text<24>,  character(p) -> Option<Entity>,
              status(p) -> PlayerStatus: Here | Away { since } | Bot | Gone
PlayersMut:   everything Players has, and add_bot() -> Option<Player>, None when every seat is taken;  remove_bot(bot);
              respawn(p): the scene's spawn, in place of the character they have;
              possess(p, entity) -> bool: theirs from the next rule on, false for another player's character;
              face(p, Walk::LOOK, angle): that heading reads as `angle` from this rule on, and their screen cuts to it
Joined, Placed:  what a spawn function is given.  joined.player;  placed.at: Vec2, placed.cell, placed.glyph
Spawn, Bundle:   a Bundle is a tuple of components, and what `PrefabDef::new` takes.  A Spawn is what
              `entities.spawn` takes and a spawn function returns: a prefab at a place, or a Bundle.  A game
              writes `-> impl Spawn` and never implements either

Commands<T>:  read() -> (Player, &T): each admitted command with who sent it, a player's own in the order sent
Offers<T>:    open(offer) -> OfferId;  accept() -> each admitted Answer { player, choice, offer } not yet given;
              tally(offer) -> Tally<T>;  close(offer);  pending(player) -> Option<Pending<T>>, their oldest unanswered;
              answer_for(bot, offer, choice) -> bool, through the same check as a person's
Offer<T>:     Offer::to(player), ::to_each_player() (each for themselves), ::to_all() (a vote);
              .choices(array_or_iterator), or for a player's own offer .choices_with(hand_for), a named function
              the scene lists in `deals`, asked when the offer reaches the front of that player's queue, and
              for a player who joins an offer to each player;  then nothing, which leaves it open until it is
              answered, or .expires(tick.after(seconds(15))), or .until_phase_ends()
Asked:        what a `choices_with` function is given: asked.player, asked.offer.  It returns the choices, and
              takes any read-only parameter:  fn hand_for(asked: Asked, heroes: Query<&Hero>, random: Random) -> List<Card, 3>
Pending<T>:   an owned copy of an open offer: .offer: OfferId,  .choices() -> &[T]
Tally<T>:     count(choice) -> u32;  leading() -> Option<T>, the choice opened first on a tie;  answered() -> u32;
              waiting(): each Player still to answer;  everyone_answered() -> bool

Space2d:      touching(entity), within(point, radius), in_rect(rect), nearest(point) -> Found;
              ray(from, to), sweep_circle(from, to, radius), motion_of(entity).sweep() -> Swept;
              motion_of(entity).delta() -> Vec2;  move_shape(from, &shape, step) -> Move2d;  at_tick_start() -> Space2d
              Initial contact: 2⁻²⁰ × max(1 unit, both sizes, absolute starting coordinates). Circle size is radius.
              After applying initial normal × depth, use the corrected mover coordinates in the same formula.
              Later hit: 2⁻²⁰ × S + D (section 7). S = max(1 unit, both sizes, absolute coordinates of both shapes
              at fraction and at their respective leg starts).
              D is the larger combined path distance travelled to either adjacent binary32 tick fraction in [0, 1].
              Coincident circles use positive y for the contact normal.
Found:        .on(layers) .except(entity) .within(r), then first(), any(), count() or iterate: each Near
Near:         entity,  position,  distance
Swept:        .on(layers) .except(entity), then first_hit() -> Option<Hit>, or hits() in order, for a shot that pierces
Hit:          entity: Option<Entity>, None for the level;  layer;  point;  normal: out of what was struck, toward
              the mover, never zero;  fraction: Num, how far along the path, by time;  mover_position: where
              the mover itself stood at first contact;  remaining_motion: from there to where its path ended;
              depth: Num, how far the mover stood inside what it struck, zero unless the path began inside it
              by more than the contact tolerance;  approach_speed: Num, units a second, how fast the two were
              closing along the normal at first contact: above zero closing, below zero parting (section 7)
Move2d:       [.up(direction)] [.except(entity)] .on(layers) -> Moved2d
Moved2d:      what `Transform2d::follow` takes, with the path the move took.
              position: Vec2;  on_floor(),  on_ceiling(),  wall() -> Option<Side>,  blocked(): what the shape rests
              against when the move ends, moved into or not;  contacts() -> &[Hit], everything it met, in order;
              floor() -> Option<Hit>, what it stands on;  slide(velocity) -> Vec2, with what was stopped taken out
Level2d:      the level's fixed collision alone.  move_shape(from, &shape, step) -> Move2d;  ray(from, to) -> Swept;
              touching(at, &shape) -> FoundTiles;  solid_at(point) -> Option<Layer>;  mark(MARK) -> Vec2, the one
              place;  marks(MARK);  bounds() -> Rect
FoundTiles:   .on(layers), then any(), or each Tile { cell, layer }
LevelMut2d:   load(&tilemap): replaces the level, with its solids, spawns, marks and tiles;
              add_tiles(&tilemap, origin): one more map beside what is loaded, such as the next screen;
              either takes .drawn_with(sheet), for a record that names its own tile sheet;
              add_rect(rect, LAYER),  add_segment(from, to, LAYER);  each add returns a LevelPiece;
              remove(piece) -> bool, true for the call that takes it out;  clear().  In an enter function, or any rule
Tilemap:      content, read by a validator and a test too.  Tilemap::from_rows(["# #", "###"]);  size(),  rows(),
              glyph_at(cell) -> char,  cells() -> (cell, glyph),  cells_with(glyph): the centre of each such cell

Content<T>:   get(id) -> &T;  find(name) -> Option<Id<T>>;  iter() -> (Id<T>, &T), in name order
Saving:       request::<T>(slot): "save now", such as at a shrine
Keep:         in a capture.  all(PREFAB) or all((BAT, ELITE_BAT)) -> Kept<N>: every entity a rule or a spawn
              function spawned from those names, disabled or not, with the components N lists.  It compiles
              only where N lists what each of those prefabs' spawns must bring
Restored<T>:  get() -> Option<&T>: the save a scene was entered with.  Some in the functions run as the scene is
              entered from that save, its enter functions and the spawn functions run then, and None from then on
```

### R4. What a frame function may take

It may also take, read-only and as [R3](#r3-what-a-rule-may-take) gives them, `Query` and `Single` (a pose as
`&Pose2d` or `&Pose3d`), `Res<T>`, `Phase<P>`, `Content<T>`, `Family`, `Players`, `Level2d` and `Tick`: the
world as shown, with `Tick` the newer tick of the pair.

```rust
Pose2d, Pose3d:  the transform as this picture shows it, between ticks and predicted, in floats.  position,
              turn or rotation, scale;  cut: bool, true in the first picture after a `teleport`;
              on a Pose3d, forward() and heading()
Events<T>:    read(): the events of every tick since this function last ran, each once, in order;  missed() -> u32
Frame:        dt() and seconds(): this screen's own clock, in f32.  And the tick's clock at the picture's own
              moment, between its two ticks, in f32 and standing through a pause:  in_scene(),  in_phase(),
              left(&timer),  fraction(&timer), each for a Timer or a Cooldown;  seconds_until(tick_number)
Screen<T>:    one value for this screen, used as its value: Camera2d, Camera3d, Sky, Backdrops, Lighting2d,
              ShaderInputs, InputContext, a local setting, the game's own menu state
Shown<L>:     how this screen dresses a look.  shown.of(entity)  .play(clip)  .play_once(clip), whose
              .finished() says it has ended;  .flip_x(bool)  .tint(colour)  .flash(seconds)  .scale(s)
              .turn_y(angle)  .offset(vec3f(0.0, bob, 0.0))  .hide()
Ui:           the interface for this frame (R5)
Draw2d, Draw3d:  things drawn among the world's.  sprite(asset, at) .tint(c) .scale(s) .unlit() .glow(a);
              light(Light2d, at), on a Draw2d;  shape(shape, at);
              line(a, b) .width(w) .color(c);  marker(at);  text(at, text) .style(s);  burst(effect, at);
              each takes .lasting(seconds) and a place of either kind of number.
              On a Draw2d also:  rect(rect),  polyline(points),  circle(at, r),  ring(at, r), each with
              .color(c) .layer(n) .unlit() .glow(a), and .width(w) and .dashed(on, off) where it has a line;
              emit(effect, at) .key(k) .rate(scale), asked again in each picture it should go on
MyInput<A>:   this player's map as sampled this frame, read as its fields;  `&mut` to set a #[sent] field.
              An Actions or a LocalActions map
Pointer:      position() -> Vec2f,  captured() -> bool,  ray(&camera);
              camera.world_point(&pointer),  camera.ground_point(&pointer)
Bindings:     rebind(Controls::JUMP, input),  reset(),  prompt(Controls::JUMP)
Outbox:       send(command) -> Delivery, which is #[must_use]: Queued, it will be admitted unless the link drops;
              Closed, the match has ended
Request:      scene(Level { def }), which takes .restoring::<T>(slot);  quit()
MyOffer<T>:   open() -> Option<Pending<T>>, an owned copy, so `choose` may be called while its choices are walked;
              choose(value);  status() -> Waiting | Sending | Taken
Pause:        on(),  off(),  toggle(),  is_on() -> bool,  by() -> Option<Player>
              // on, off and toggle work the switch; is_on() is true while the switch is on or a pausing modal is
              // open on any screen; by() is who switched it on, or else whose modal has held it longest (WP114)
Saves:        save::<T>(slot),  can_save::<T>() -> bool,  peek::<T>(slot) -> Loaded<&T>,
              status(slot) -> SaveStatus,  delete(slot),  slots()
Loaded<T>:    Loading | Missing | Ready(T) | Newer { version } | Failed(reason)
SaveStatus:   Idle | Writing | Written { at } | Failed(reason)
Me:           player() -> Player,  character() -> Option<Entity>: which player this screen is
Params:       a #[derive(Params)] struct of frame parameters is one parameter; a function takes six
Session:      state() -> Alone | Hosting { ticket, players } | Joining { progress } | Playing | Closed { reason };
              host(),  join(ticket),  leave(),  can_host(),  dropped_ticket()
```

### R5. Looks, cameras, the interface and assets

```rust
// Looks, each a component:
Sprite:       Sprite::new(art::enemies::BAT), ::named("enemies/bat")  .layer(1) .tint(colour) .glow(0.5) .looping(clip)
              .unlit(): drawn at its own colours in a lit scene.  .glow(a): adds its colour, for a halo
Light2d:      Light2d::point(colour, radius), ::cone(colour, radius, angle)  .strength(s) .inner(radius);
              at its entity's transform, a cone along its turn.  Shown<Light2d>: .strength(s) .radius(r) .hide()
Lighting2d:   Lighting2d::ambient(colour)  .sharp()  .lights(n).  Through Screen<Lighting2d>: `lighting.ambient = ..`
Shape2d:      Shape2d::circle(r), ::rect(w, h), ::triangle(size), ::line(a, b)   .color(colour)
Model:        Model::new(art::meshes::ROCK), ::cube(), ::sphere()   .material(m) .origin_at_base()
Material:     Material::rough(colour), ::metal(colour), ::textured(art::materials::GRANITE)   .glowing(colour, strength)
Light:        Light::point(colour, strength), ::spot(colour, strength, angle)
Sky, Ground, Backdrop:  Sky::clear();  Ground::flat();  Backdrop::new(art::SKYLINE).parallax(0.3)
              Backdrop: .parallax_xy(x, y) .at(point) .repeat_x() .repeat_y() .scale(s) .tint(c) .unlit().
              Through Screen<Backdrops>: backdrops.layer(i) .tint(c) .offset(v) .hide()
ShaderInputs: through Screen<ShaderInputs>: inputs.set(art::dusk::PULSE, 0.4), a field of the shader's `Inputs`
SunAngle:     where the Sun stands, for this screen, in f32.  SunAngle::degrees(elevation, azimuth).  Through
              Screen<Sky> a frame function sets it: `sky.sun = SunAngle::degrees(25.0, 150.0)`
Color:        Color::rgb(r, g, b), in linear values;  Color::srgb(r, g, b) and Color::hex(0xefe6d2), as an art
              tool shows them;  named ones such as Color::GOLD, GREY, RED, NIGHT
Style:        Style::new() .font(art::fonts::SERIF) .size(64) .color(c) .alpha(a) .align(Align::Center)
              .tabular() .panel(Panel::None).  On a text or a title: ui.text(line).style(s)

Camera2d:     Camera2d::fit(24.0, 18.0): at least this rectangle is in view, whatever the window;
              ::exactly(40.0, 22.5): this rectangle and no more, with bars filling the rest;
              ::fit_height(14.0): this height, and as much width as the window gives;
              .centered_on(point) | .following_my_character() | .following(entity)
              .damping(seconds(0.15))  .inside_level() | .inside(rect)
              .dead_zone(width, height)  .look_ahead(seconds(0.3))  .zoom(2.0)  .offset(0.0, 3.0)
Camera3d:     Camera3d::looking_at(eye, target).fov(35.0);
              ::following_my_character().offset(0.0, 1.5, 4.0).damping(seconds(0.2));
              ::orbiting_my_character().yaw(Walk::LOOK).distance(6.5).height(1.5)
// Through Screen<Camera2d> or Screen<Camera3d>:
camera.rig()                // the rig's numbers, to change: distance, height, offset, damping, fov, follow(entity);
                            // on a Camera2d also bounds, dead_zone, look_ahead, shake_time, zoom, offset
camera.ease_to(other, seconds(1.2))   // asked again for the same view it carries on, and does not start again
camera.cut();  camera.shake(amount);  // a shake plays out on top of the rig, inside its bounds
camera.view() -> Rectf;  camera.screen_point(world) -> Option<Vec2f>      // None behind the camera
camera.world_point(&pointer)        // on a Camera2d: the world place under the pointer in this picture

// src/art.rs, the asset catalog: written by `cargo play`, never by hand. The kind is in the type.
pub mod enemies { pub const BAT: SpriteAsset = SpriteAsset::new("enemies/bat"); }
pub mod hero    { pub const RUN: ClipAsset = ClipAsset::new("hero/run"); }
pub mod meshes  { pub const ROCK: MeshAsset = MeshAsset::new("meshes/rock"); }
// The kinds: SpriteAsset, ClipAsset, TilesAsset (a tile sheet), TileAsset, ImageAsset, EffectAsset, FontAsset,
// MeshAsset, MaterialAsset. How an image becomes the first four: the entry "Sprites, clips and tiles from source images".
```

| `Ui` | |
|---|---|
| Places | `top_left`, `top_center`, `top_right`, `left`, `center`, `right`, `bottom_left`, `bottom_center`, `bottom_right`; `ui.modal(title, ..)`, which takes `.pausing()`; `ui.at_world(point, ..)`, a place that follows a point in the world, and `.pinned_to_edge()` keeps it on screen when the point is not |
| Layout | `ui.row(..)`, `ui.column(..)`, `ui.grid(columns, ..)`, `ui.space(..)` |
| Showing | `text` (wrapped to its place), `title`, `bar(fraction)`, which takes `.mine(bool)` to mark this player's own, `ring(fraction)`, `image`, `time(seconds)`, `status(..)`, `prompt(Controls::JUMP)` (the key or button a player has bound), `toast(text, seconds(2))`, `fade(colour, amount)` over the whole screen and under the controls, which takes `.over_interface()` |
| Doing | `button(label).clicked()`, `card(title, text).chosen()`, `toggle`, `stepper(label, value, range)`, `copyable(text)`; `.enabled(false)`, `.locked()`, `.key(k)` and `.pressed_by(action)` on any of them |

### R6. Tests, and errors

```rust
game().test() | .test_in(scene) -> thrum::Result<TestGame>
game().test_setup() .in_scene(s) .with_content(name, record) .with_saved(value) .with_save(slot, save)
      .with_profile(value) .seed(n) .start() -> thrum::Result<TestGame>
TestMatch::new(game: fn() -> Game) -> thrum::Result<TestMatch>      // TestMatch::setup(game).start_match()
TestMatch::setup(game: fn() -> Game) -> TestMatchSetup
      // same fixture calls as test_setup(), then start_match() or start_match_with_no_window()
      // either start returns thrum::Result<TestMatch>
test_id::<T>("yard"):  the Id of a record a test adds with `with_content`, for a test and nowhere else;
      starting fails where no fixture and no file has that name.  `with_save` and `with_profile` take any
      type of the save's chain, so a test restores an old version
thrum::Result<T>, thrum::Error:  one error enum, each variant with a stable code;  Error::invalid(field, why)
```

| `TestGame` | |
|---|---|
| Time | `step()`, `step_ticks(n)`, `step_for(seconds)`, `step_until(limit, \|game\| ..)`, which fails with the last tick it reached and never waits on a clock; `rewind(ticks)`; `digest()`; `pause()` and `unpause()` |
| Players | `join()`, `leave(p)`, `away(p)`, `back(p)`, `add_bot()`; every input call is for the first player unless `.player(p)` says otherwise |
| Input | `hold(Controls::JUMP)`, `release(..)`, `press(..)` (down for one tick), `steer(Controls::RUN, 1.0)`, which takes a number for an `Axis`, a vector for a `Stick` and an angle for a `Heading`, `send(command)`, `choose(value)` for an open offer; `stall_input(ticks)`, which loses the player's frames as a bad link does |
| Finding | `character(player)`, `single::<F>()`, `find::<F>()`, `nearest::<F>(point)`, `children(e)`, `part(e, name)`; the `Disabled` filter finds the disabled |
| Reading | `get::<T>(e)`, `resource::<T>()`, `phase::<P>()`, `scene::<S>()`, `in_scene::<S>()`, `count::<F>()`, `alive(e)`, `disabled(e)`, `world2d(e)`, `world3d(e)`, `level2d()`, `content::<T>(id)`, the record a rule would read, `events::<E>()` since the last call, `offer::<T>(player)`, `missing_assets()` |
| Changing | `spawn(..)`, `despawn(e)`, `set(e, component)`, `set_resource(value)`, `go_to(scene)`, `go_to_phase(p)`, `run(rule)`, which takes a rule function or a closure with a rule's parameters, so a test hands it a value, and returns what it returns |
| Saves | `save::<T>()`, which runs the capture and returns the save; `restore(scene, save)`; `saved::<T>()`; `slot::<T>(slot)`, what a slot holds; `profile::<T>(player)` |
| The screen | `screen()`, or `screen_of(player)`: a `TestScreen`. Each call on it runs the scene's frame functions once, as one picture, and then acts or answers: `press(Menu::PAUSE)`; `move_pointer(dx, dy)`; `has_text(..)`; `find(key)`; `camera2d()`; `camera3d()`; `bursts()`. `click("Resume")` and `choose(key)` find their control in that picture and run a second that presses it, [as section 13 says](#13-tests-without-a-window-recordings-and-pictures): each fails, its own press reaching no control, on a control that is disabled, not there, behind a modal, or one of two that match. `advance(seconds)` runs pictures for that long on the screen's own clock, with no tick stepped, so an eased camera arrives |
| Recordings | `play_recording(file)`, which leaves the game where the run ended |

| Call | Returns | Notes |
|---|---|---|
| `join()` | `thrum::Result<Player>` | The seat is known at once. The player enters the game at the next `step()`. The error is that the game is full, with nothing changed |
| `character(player)` | `thrum::Result<Entity>` | Three errors: the join is still waiting for its tick; the player is here with no character; no such player |
| `offer::<T>(player)` | `Option<Pending<T>>` | Their oldest open offer of that type, as `Offers::pending` gives it |
| `single::<F>()` | `thrum::Result<Entity>` | An error for none and for two, with the count |
| `find::<F>()`, `children(e)` | `Vec<Entity>` | In spawn order, and in the order attached |
| `get`, `resource`, `scene`, `phase` | `thrum::Result` of a copy | An error when the entity is gone or has no `T`, nothing provides the resource, or another scene is running |
| `spawn`, `despawn`, `set`, `set_resource`, `go_to`, `go_to_phase`, `run` | `thrum::Result` | They act between ticks. `go_to` enters the scene at once, as `start` does |
| `step()` and the other time calls | `thrum::Result<()>` | The error of a refused tick, after which the game can be stepped again. A step while paused is a paused tick |
| `TestMatch::join(link)` | `thrum::Result<Peer>` | A full refusal from SESSION at Hello returns the match-full error. An admitted join returns its peer |
| `peer(p).my_character()` | `thrum::Result<Entity>` | `character`'s errors, or the peer is still loading the world |
| `peer(p).my_player()` | `thrum::Result<Player>` | Returns an error while the peer is still loading the world. Once loaded, it returns that screen's player, even between wreck and relaunch |

Both starts give the `TestMatch` the factory to use for later joins. Content fixtures are
available to every world. The host starts with the configured scene, seed and saved resources. Its
`with_save` and `with_profile` fixtures belong to its own slots. A guest brings its own profile on its
link and receives shared world state through SESSION's baseline.

`TestMatch` has `host()` and `peer(p)`, each with a `TestGame`'s calls and `shown::<Pose2d>(e)` or
`shown::<Pose3d>(e)`, the pose that machine's screen shows; `join(Link::delayed(millis(120)))`,
`disconnect(p)`, `reconnect(p)`, `step_for(..)`, `digests_agree()`; and for the lobby `host().set_setup(value)`,
which sends the host's panel choice as its command, `host().start()`, which presses *Start*, so the scene
entered is the one `starts` names or `starts_with` returns, and `host().continue_saved()`, which presses
*Continue*. `start_match_with_no_window()` starts a match whose host has no seat and no screen, where
`peer(p)` of the lowest seat makes those two presses. `set_resource`, `spawn`, `set` and `run` called on
the table itself make the same change on every machine between ticks, where the same call on `host()` or a
peer changes that one world. `Link::delayed(millis(120)).with_profile(value)` gives the machine that joins
by that link a profile to bring.

## The extension map

What the core does not hold, and how each is added (O5). **The owner has said which entries the first release
builds** (O8), and each of those says so under its heading, with the work package that builds it. Nothing
else here is built, and no guide teaches it, until the owner says so. Each entry says when it comes, where it
plugs in, the names it adds, what must hold, and a few lines of the game code it allows.

**Eight extension points.** Every entry adds names at one or more of these, and changes no name or invariant
of [the core](#the-core). A game that does not use an entry compiles and pays nothing for it.

| | Extension point | What may be added there | The rule it must keep |
|---|---|---|---|
| 1 | A rule parameter | A new thing rules ask of the world or change in it | Deterministic, in the profile's numbers, digested. It joins one row of [the control table](#5-players-actions-and-control) |
| 2 | A frame parameter, or a word of one such as `Ui` | A new thing one screen does | It cannot change the world except by sending input |
| 3 | A look, with its `Shown<L>` | A new component the engine presents | Which one it is, is world state. How a screen dresses it is not |
| 4 | An action kind or a binding source | A new shape of input, or a new device | It fits the input frame and reads as a plain field |
| 5 | A line of a game, a scene or a control line | A new thing a description declares | It is part of the rule-set identity when rules can see its effect, and a function it registers that runs in a tick is one of [the checked routes](#1-a-game-one-crate-one-package-one-value) |
| 6 | A kind of admitted input | A new thing that enters the world at a tick | A recording holds it, and every machine admits the same |
| 7 | A kind of asset or content | A new file the cooker reads into the catalog or a record | Typed, checked before play, named by a stable identity |
| 8 | A command of the tool or a call of the test harness | A new way to run or prove a game | The game's code does not change |

### 3D space and a kinematic character

***In the first release** (O8, question 1), as queries and a kinematic move with no rigid bodies. Rigid
bodies in 3D came in on 20 December 2026 (O15) as [an entry of their own](#rigid-bodies-in-3d-and-what-they-drive),
and this entry's queries and move are unchanged by them. Built in
WP16 with no window and in WP17 on screen. Extension points 1 and 5. Needs the engine module
[`SIM-3D`](../ARCHITECTURE.md#track-7-the-game-sdk): a deterministic 3D index, fixed collision from meshes and
a heightfield, and the move.*

Everything [section 7](#7-space-and-the-level) says holds with a 3 on it: colliders detect and never push, a
space meets the level, one `move_shape` takes the character's own collider, a transform follows a move by
the path it took, a climbed step's legs among them, a hit's normal points out of what was struck, a hit says
where the mover stood, how deep and how fast the two were closing, touching is said within the contact
tolerance, and what a rule adds to the level it can take away. **Every
name of R3's space and level groups exists with a 3 for its 2**, with `Vec3` for `Vec2` and the same
methods: `Collider3d`, `Space3d`, `Level3d`, `LevelMut3d`, `Move3d`, `Moved3d`. What differs is said here.

- **A 3D level is the same recipe**: which terrain is loaded, by its identity in content, with the layer its
  load gave it, and the pieces a rule added, in order. Its collision is cooked beside each mesh, from its
  triangles, and from the terrain's heights. It is content, so it is in the rule-set identity and a test
  builds it with no renderer, and
  [a running game keeps the pair it started with](#10-content-assets-saves-and-settings), what is drawn
  and what is stood on together. `Level3d` is on the control table's second row, so a 3D character runs
  ahead against the ground it stands on.
- **One terrain is one thing, drawn and stood on.** A `Terrain` is content: a field of a record, cooked from
  a [generated grid](#external-terrain-and-capture) or a height image with size and material metadata.
  `LevelMut3d::load(&terrain, LAYER)` makes it the level's ground: its collision, and the ground this scene
  draws, from the one source, as a 2D load draws the tiles it makes solid. So a region chosen at run time
  cannot stand on one terrain and show another. A test makes one with `Terrain::from_heights(rows, cell)`.
- **Every solid thing in a level is on the layer the rule that put it there named.** A terrain has no layer
  of its own, in its file or in a test: the load names it, as `add` names a model's and `add_box` a box's,
  and the recipe keeps it. A level holds one terrain, so its ground is on one layer. Every query asks
  layers, and meets the level's fixed collision on those layers and no others. So with the hills loaded on
  `TERRAIN` and the rocks added on `SOLID`, a ray on `TERRAIN` meets a hill and passes a rock, a ray on
  `SOLID` meets the rock and passes through the hill, and a line of sight that a hill and a boulder should
  both block asks `(TERRAIN, SOLID)`. A game that wants one layer for both gives both the same one.
- **What a level adds is said once.** `add(model, pose, LAYER)` is drawn as a placement and is solid on its
  layer, from the model's own triangles, and `add_box` is solid and not drawn. `place(model, pose)` is drawn
  and not solid, as a tile map's `.draws` glyph is, for the bushes a region's file lists: it is in the
  recipe, so every screen and a late joiner show it, and it costs no collision. Each returns a `LevelPiece`.
  An enter function builds a level chosen at run time from the scene's value and its content, as
  [a 2D one does](#7-space-and-the-level).
- **A contact is a floor, a wall or a ceiling**, by its normal against the move's `max_slope`, and
  `hit.surface` says which. `Moved3d` has `on_floor()`, `on_ceiling()` and `floor()` as in 2D, and `wall()`
  gives the wall's `Hit` where 2D gives a `Side`. `snap_down` holds a walking shape to a slope it walks down,
  and never pulls down one that is moving up, so a jump is the same chain.
- **`ground_height(x, z, layers)`** is the top of the fixed collision under that point on the layers asked:
  on `TERRAIN` the terrain's own height, and on `(TERRAIN, SOLID)` the top of a solid model that stands on
  it. `None` where those layers hold nothing there.
- **Marks are set by a rule**, from content: `level.set_mark(SHRINE, point)`, and `Level3d::mark` and `marks`
  read them as in 2D.
- **One `Collider3d` and one `Level3d` serve queries, kinematic moves and `physics3d::step` (C03).**
  WP16 reuses `Collider3d` and `ShapePart3d` pre-registered by
  [`DYNAMICS-3D` WP6](../DYNAMICS-3D/DESIGN.md#through-the-sdk-wp2-wp6-and-wp9) (`sphere`, `capsule`,
  `cuboid` and `compound(&[ShapePart3d])` up to eight inline parts, with `.offset(x, y, z)`,
  `.turned(Rot3)`, `.on(LAYER)` and `.sensor()`). Under C03, `Space3d` indexes every entity's
  `Collider3d` by its exact placed part shapes (`thrum_sim3d::CompoundIndex` combining world `Transform3d`
  with local `.offset` and `.turned(Rot3)`), deduplicating multi-part hits per owning `Entity` (nearest
  distance or earliest hit fraction across its parts). Overlap, proximity, ray and sphere-sweep queries
  match colliders on the selected layers `.sensor()` included, whereas `Space3d::move_shape` skips
  `.sensor()` target colliders as solid obstacles (while solid `.turned(Rot3)` and `::compound` targets
  block `move_shape` by their exact placed parts). `Space3d::touching` and `Level3d::touching` accept
  single or `::compound` query shapes (with `.offset` and `.turned`), while `Level3d::move_shape` and
  `Space3d::move_shape` accept single `sphere`, `capsule` or `cuboid` character movers (with `.offset`
  and `.turned`) and refuse a `::compound` or `.sensor()` mover with `T0310` leaving world state
  unchanged. When a scene also runs `physics3d::step`, WP16 passes `Level3d`'s `FixedLevel` and parallel
  stable `LevelPiece` (`u64`) identities across all solid entries (`load`, `add`, `add_box`; never
  decorative `place`) into `crates/thrum/src/physics3d.rs`'s `LevelInput`, so `Body3d` dynamic bodies
  collide with `Level3d` terrain, solid models and level boxes (`Contact3d { b: None }` per `LevelPiece`),
  and removing or replacing a supporting piece through `LevelMut3d` (`remove`, `clear`, `load`) wakes
  only sleeping `Body3d` islands resting on that `LevelPiece` and emits `ContactKind::Ended` with
  `b == None`.

```rust
Collider3d::sphere(r) | ::capsule(r, height) | ::cuboid(x, y, z) | ::compound(&parts)
          .offset(x, y, z)  .turned(rot)  .on(LAYER)  .sensor()
// Space3d:    touching, within, nearest, motion_of, at_tick_start, ray, sweep_sphere, move_shape
// Level3d:    move_shape, ray, sweep_sphere, touching, solid_at, ground_height(x, z, layers), mark, marks, bounds
// LevelMut3d: load(&terrain, LAYER), add(model, pose, LAYER), add_box(center, size, LAYER), place(model, pose),
//             set_mark(MARK, point), remove(piece), clear()
// Move3d:     [.up(direction)] [.except(entity)] .max_slope(angle) .step_up(height) .snap_down(height)
//             .on(layers) -> Moved3d
// Moved3d:    position, on_floor(), on_ceiling(), wall() -> Option<Hit>, blocked(), contacts(), floor(), slide(v)
// A Hit in 3D has what a 2D one has, in Vec3, and surface: Floor | Wall | Ceiling
// In a test:  game.level3d(), and Terrain::from_heights(rows, cell)

fn walk(at: &mut Transform3d, body: &mut Body, shape: &Collider3d, ground: Level3d, tick: Tick) {
    let moved = ground.move_shape(at.position, shape, body.velocity * tick.dt())
        .max_slope(Angle::degrees(40.0)).step_up(0.3).snap_down(0.35).on((TERRAIN, SOLID));
    at.follow(&moved);
    body.velocity = moved.slide(body.velocity);
}
// The valley was loaded with `level.load(&vale.terrain, TERRAIN)` and its boulders added on SOLID.
let in_sight = space.ray(eye, chest).on((TERRAIN, SOLID)).first_hit().is_none();   // a hill hides as a boulder does
```

### Rigid bodies in 2D

***In the first release** (O14). Built as [`SIM-2D` WP13](../SIM-2D/DESIGN.md#through-the-sdk-wp13) in this
crate, under [seam ruling 5](../ARCHITECTURE.md#the-second-batch-from-all-three-games). Extension points 1
and 5. Needs `SIM-2D`'s step, bodies and contacts, which its WP11 and WP12 built.*

[`SIM-2D`'s design](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13) owns how a body behaves. This entry
owns what a game writes. The calls of 27 November were tried in two small games by `SIM-2D` WP10, and the
names below are what that trial settled on 20 December 2026.

- **A body is one component beside the entity's collider.** `Body2d` says how the thing moves, and the
  `Collider2d` on the same entity is its shape, as Unity's `Rigidbody2D` takes a `Collider2D`. One entity,
  one body, one shape. `Collider2d` gains `::polygon(&points)`, a convex polygon of three to eight points,
  which is a body's shape only. A body's collider is centred on its entity. A body with no collider, a
  collider with an offset under a body, and a polygon with no body are refused, by prefab name at startup
  and by rule when a rule makes one.
- **Three kinds.** `Body2d::dynamic()` is moved by the step. `Body2d::kinematic()` is moved by a rule, and
  pushes without being pushed. `Body2d::fixed()` is a static body, which never moves: `static` is a Rust
  keyword, so the call says `fixed`.
- **Mass comes from the shape.** A dynamic body's mass and inertia are worked out from its collider and
  `.density(d)`, which is 1 unless said, or from `.mass(m)`, which sets the density that gives that mass.
  `mass_now()` reads it, and it is right from the spawn, before any step.
- **`.upright()` is a dynamic body that never turns**, for a character: contacts and forces move it and do
  not tip it.
- **The step is a rule the game names**, `physics::step`, in the scene's written order, once. Forces a rule
  applies before it act in the same tick, and a rule after it reads that tick's contacts. A scene that does
  not name it does no body work. It is a rule of the SDK's own, so the checked routes admit it by name.
- **One line sets what the step steps with**: `scene.physics2d(Physics2d::gravity(vec2(0, -9.81)))`, beside
  `scene.space2d(..)`. A scene that names the step and has no such line gets gravity of 9.81 units a second
  a second downward, four sub-steps and no pressed contacts. `Physics2d` is one resource: a rule reads it
  with `Res` and changes its gravity and its report threshold with `ResMut`. The sub-steps are part of the
  rule-set identity, so the scene sets them and no rule does. The step's index is its own: its cell size is
  the engine's, and `scene.space2d(..)` does not reach it.
- **A rule moves a body by calling it**: `set_velocity`, `set_spin`, `push` and `push_at` (a force),
  `impulse` and `impulse_at`, and `accelerate`, which changes velocity whatever the mass, as gravity does,
  so a well that pulls reads no mass. Each of these wakes the body's island, and so does `wake()`. A
  mutable borrow that calls none of them wakes nothing, so a rule may visit every body every tick and a
  settled pile still sleeps.
- **A body moves its entity.** After the step the entity's `Transform2d` holds the body's place and turn.
  A rule's write to the `Transform2d` of a dynamic body is a teleport: the body stands there with the
  velocity it had, and its island wakes. A write to a kinematic body's is a move the step carries out
  across the tick, so the body pushes what is in its way and ends the tick exactly where the rule put it.
  A write to a fixed body's moves it and wakes what rests on it.
- **Contacts are one event type**, `Contact2d`, with a `ContactKind` of `Began`, `Pressed` or `Ended`, read
  with `Events<Contact2d>` in a rule after the step. `a` is the entity with the lower identity and `b` the
  other, or `None` where `a` met the level. Each carries a point, the normal from `a`, the speed of approach
  and the normal impulse of the tick, so `impulse` is how hard the two met on any of them. `Pressed` comes
  each tick a pair's impulse is above the scene's `report_above`, and never while none is set.
- **Every body meets every other body and the level's solid pieces, whatever their layers.** A collider's
  layer is for `Space2d`, which finds a body as it finds any collider: a circle exactly, a rect and a
  capsule where the entity stands and not turned, as today, and a polygon by the circle that bounds it.
- **In a match bodies are confirmed state**, as a crowd is, and no dynamic body is run ahead. A control
  function that takes its character's `Body2d` is on [the control table](#5-players-actions-and-control)'s
  rows that are not run ahead, so with multiplayer on its line says `.unpredicted()` and the character
  answers at the confirmed tick. A character that must answer at once is a kinematic body moved by
  `Level2d::move_shape` and `follow`: its function takes no `Body2d`, it runs ahead as now, and on every
  machine the step carries its body to the confirmed place, where it pushes dynamic bodies and is not pushed.
- **Not built, and said in the chapter:** joints; a body of several shapes; which bodies meet which, by
  layer; a body's own report threshold; passing up through a one-way piece, which is a thin solid shelf to
  a body; `Space2d` meeting a turned rect or capsule, or a polygon, exactly; and stopping two small fast
  bodies from passing through each other.
- **Spelling as built** (`SIM-2D` WP13, 20 December 2026): `spin()` and `set_spin(..)` take a `Num` in turns a
  second, not an `Angle`, since an `Angle` is a place on the circle and a spin can pass a whole turn; `Physics2d`'s
  readers are `gravity_now()`, `report_above_now()` and `substeps_now()`, because `gravity(..)`,
  `report_above(..)` and `substeps(..)` already name its builder; and `Body2d` adds `is_dynamic()` and
  `is_kinematic()`.

```rust
Body2d:       Body2d::dynamic() | ::kinematic() | ::fixed()
              .density(d) | .mass(m)   .bounce(b)  .friction(f)  .damping(linear, angular)
              .gravity_scale(share)  .upright()  .moving(velocity)  .spinning(spin)
              read:   velocity()  spin() (turns a second)  mass_now()  asleep()  is_dynamic()  is_kinematic()
              change: set_velocity(v)  set_spin(spin)  push(force)  push_at(force, point)
                      impulse(i)  impulse_at(i, point)  accelerate(a)  wake()
Collider2d:   ::polygon(&points), beside ::circle, ::rect and ::capsule (R2)
Physics2d:    Physics2d::gravity(v)  .report_above(impulse)  .substeps(n)       // scene.physics2d(..)
              in a rule: gravity_now()  set_gravity(v)  report_above_now() -> Option<Num>  set_report_above(impulse)
              substeps_now()
ContactKind:  Began | Pressed | Ended
Contact2d:    fields kind, a: Entity, b: Option<Entity>, point, normal, speed, impulse
              entities(): the one or two entities;  involves(e);  other(e) -> Option<Entity>
physics::step: a rule, named once in a scene's rules

fn rock(at: Vec2, radius: Num) -> impl Spawn {
    (Transform2d::at(at.x, at.y), Body2d::dynamic().density(2).bounce(0.4), Collider2d::circle(radius).on(ROCKS))
}
fn field(scene: &mut Scene<Field>) {
    scene.physics2d(Physics2d::gravity(vec2(0, -2)).report_above(SHATTER));
    scene.rules((pull_to_wells, physics::step, shatter));     // forces, then the step, then its contacts
}
fn pull_to_wells(wells: Query<(&Transform2d, &Well)>, mut rocks: Query<(&mut Body2d, &Transform2d), With<Rock>>) {
    for (body, at) in &mut rocks {
        for (well_at, well) in &wells {
            let to = well_at.position - at.position;
            body.accelerate(to.normalized_or_zero() * (well.pull / to.length_squared().max(num(1.0))));
        }
    }
}
fn shatter(contacts: Events<Contact2d>, rocks: Query<&Rock>, mut entities: Entities) {
    for contact in contacts.read().filter(|c| c.kind == ContactKind::Pressed) {
        for rock in contact.entities() {
            if rocks.get(rock).is_some_and(|r| r.tier > 1) { entities.despawn(rock); /* and spawn its parts */ }
        }
    }
}
// A character among bodies, alone or `.unpredicted()` in a match: a dynamic body that stays upright.
fn worker() -> impl Spawn { (Body2d::dynamic().mass(70).friction(0.9).upright(), Collider2d::capsule(0.4, 1.0)) }
fn walk(body: &mut Body2d, input: &Walk) { body.set_velocity(vec2(input.walk.x * num(4.0), body.velocity().y)); }
```

### Gamepads

***In the first release** (O8, question 2). Built in WP15. Extension points 4 and 2. Pad input and rumble come
from the Mac's and the browser's shells ([ruling 3](../ARCHITECTURE.md#seam-rulings-for-game-sdk)), and
focus by pad goes through `GAME-UI`'s bindings as built.*

A pad fills the same `Axis`, `Stick` and `Button` a key does, so no rule changes. In a modal the pad moves
focus: the D-pad and the left stick are directions, south activates and east cancels, through the binding
table `GAME-UI` already takes. `ui.prompt` shows the glyph of the device the player last used. A trigger
fills a `Button` once it is past half its travel, and an `Axis` by its travel. In WP15 each player's machine reads
its own first pad. After V1 [SPLIT-SCREEN WP2](../SPLIT-SCREEN/DESIGN.md#local-input-and-sound-wp2-and-wp3)
allows an explicit assignment of two local pads to two Players. Each viewport keeps its player's context and focus.
A pad is one more thing `Bindings::rebind` takes, and `Rumble` is a frame parameter: a
pulse is felt on this screen's pad and is nothing where there is none. The phone's shell is touch alone in
the first release.

**Sensitivity and inversion are each player's own**, kept with their bindings, and they change what a look
action reads from a mouse, a stick or a drag before it travels. `sensitivity` scales how far it turns.
`invert_x` turns a `Heading`, or the yaw of an [`Aim`](#camera-pitch-and-rigs), the other way.
**`invert_y` is the pitch's, so it takes an `Aim` and nothing else**: a `Heading` is one angle with no pitch,
and `invert_y` given one does not compile. WP15 builds and proves `sensitivity` and `invert_x`, on a
`Heading`, and WP17 builds `invert_y` with the `Aim` it turns.

```rust
// Pad::LEFT_STICK RIGHT_STICK (and _X _Y of each) DPAD DPAD_X DPAD_Y SOUTH EAST WEST NORTH
//      LEFT_SHOULDER RIGHT_SHOULDER LEFT_TRIGGER RIGHT_TRIGGER START SELECT
#[bind(Keys::A_D, Pad::LEFT_STICK_X, Pad::DPAD_X, Touch::stick_x())]
pub run: Axis,

fn feel_the_landing(landed: Events<Landed>, mut rumble: Rumble) {
    for hit in landed.read() { rumble.pulse(hit.speed.f32() / 20.0, 0.15); }
}
if let Some(input) = bindings.listen() { bindings.rebind(Controls::JUMP, input); }   // a remap screen
bindings.sensitivity(Walk::LOOK, 1.4);   bindings.invert_x(Walk::LOOK, true);   // a Heading, or an Aim's yaw
bindings.invert_y(Walk::LOOK, true);     // compiles where `look` is an Aim: its pitch, push up to look down
my_input.device()   // Keys, Pad or Touch: what this player last used
// In a test: `game.hold(..)`, `press(..)` and `steer(..)` set the action whatever fills it, and a TestScreen's
// `pad(Pad::SOUTH)` and `pad_stick(Pad::LEFT_STICK, x, y)` work a modal by pad.
```

### Audio

***In the first release, in this small form** (O8, question 3). Built in WP18. Extension points 2, 3 and 7.
Needs the engine module [`AUDIO`](../ARCHITECTURE.md#track-7-the-game-sdk). No agent can hear it, so an agent
proves what was played and that it reaches the mix, and how it sounds is the owner's to judge, in WP19.*

In two-player local play, [SPLIT-SCREEN WP3](../SPLIT-SCREEN/DESIGN.md#local-input-and-sound-wp2-and-wp3)
adds live pitch to `Shown<Sound>`. The shared output has one emitter per sounding entity.
The screen whose camera the game selects as the C11 listener supplies the volume and pitch for **both**
players' engines, including loops routed as unpositioned local feedback. Each frame, the entity's `Sound`
supplies the defaults and only that screen's `Shown<Sound>` overrides apply. For example, if that screen
turns up a boosting craft and the other screen turns it down, the emitter uses the louder setting in either
viewport order. Positioned sounds also take their pan and distance falloff from the selected listener.

Sound is presentation. A rule cannot take `Audio`, and nothing heard changes the world. There are three forms,
and each has an owner, so nothing leaks:

- **A sound that happens** is played by a frame function on an event, as a burst is drawn. For each distinct
  play authored for an event, the shared output receives one play request, including when two screens
  observe the event or a predicted event is later confirmed.
- **`.limit(n)` bounds how many voices of one sound play at once, and never how many start.** A play asked
  for while `n` voices of that sound are sounding is dropped, and one asked for once a voice has ended
  plays. So forty hits spread through a second with a sound a second long are four voices and thirty-six
  dropped, and the same forty with a click 10 ms long are all heard, one voice at a time.
- **A sound a thing makes** is a look, `Sound`, on the entity. It starts and stops with the entity as a
  `Light` does, and `Shown<Sound>` is how one screen turns it up, down or off, said each frame as a tint is, so a hum follows
  speed and a scrape plays only while its hero slides.
- **Music is this screen's state**, `Screen<Music>`: a frame function says what should be playing, a change
  cross-fades, and saying the same track again does nothing. `scene.music(track)` sets it on entry. Volumes
  are a local setting, `Mix`, with `master`, `music` and `effects`, which the SDK registers for every game
  with sound: an options menu sets it through `Screen<Mix>`, and it is on the panel. `Mix` is the first
  local setting the SDK registers itself. What a local setting needs
  ([section 10](#10-content-assets-saves-and-settings)) is built before it, in WP28 with
  [the rest of settings](#the-dev-link): the declaration, `Screen<T>` for one, its value kept on this
  machine across a restart, and the panel's control.
- **Sounds are assets.** A `.wav` or an `.ogg` under `assets/` is cooked into the catalog as a `SoundAsset`,
  `assets/sounds/kick.wav` as `art::sounds::KICK`. One whose small file beside it says `Music(..)`, with
  where it loops from, is a `MusicAsset`, which is streamed. A missing or misnamed one fails
  `cargo play --check`, as any asset does.
- **The listener is the screen's camera in single-screen play and the selected camera on a shared output.**
  A sound played `.at(place)` and a positioned entity sound fall off with distance from the listener and
  pan by where they are in its view. A sound with no place is heard as it is.
- **A pause holds what the world makes and leaves what the screen makes.** A thing's `Sound` waits with the
  world. A menu's click and the music play on.
- **A test asks what was played**, with no device: `screen.sounds()` gives each sound a `TestScreen`'s
  pictures started, with its place and volume, as `bursts()` does for effects, and `screen.music()` the track.

```rust
.prefab(WARDEN, (Warden, model, Sound::looping(art::sounds::HUM).radius(14.0)))   // heard while it exists

fn sounds(hits: Events<Struck>, mut audio: Audio) {
    // Also .volume(x) and .pitch(x). Each call starts one voice, unless four of this sound are sounding now.
    for hit in hits.read() { audio.play(art::sounds::HIT).at(hit.at).pitch_between(0.9, 1.1).limit(4); }
}
fn score(mut music: Screen<Music>, hunt: Res<Hunt>) {
    music.track = if hunt.chasing { art::music::HUNT } else { art::music::DUSK };
}
```

### Predicted projectiles and contact

*Not in the first release (O8, question 4): first in the release after. Extension points 5 and 1. Uses
`SESSION` as built.*

This is depth 2 of [what a machine runs ahead](#11-multiplayer-an-opt-in-over-input-only-networking). Depth 1
predicts one entity, the character. Depth 2 lets a control line declare more:

- **`.predicts(PREFAB.moved_by(f).at_most(n))`**: what this player's control function launches through its
  `Launch` parameter joins that player's predicted set, up to `n` at a time. A launched thing is named by
  its launcher, the tick and its ordinal, as a predicted event is, so the bolt this screen predicted and the
  bolt the host confirms are one thing, shown once. Who launched it is the game's to keep, in a component
  of its own, as any shot's pilot is: the `Player` component stays the character's alone.
- **`f` has the control function's contract, one entity further out.** It is a function of one launched
  thing: that thing's own components by `&T` and `&mut T`, `&A` for its launcher's action map, and any
  parameter a rule may take, under
  [the same table](#5-players-actions-and-control), row for row. What it reads from the first three rows is
  run ahead. Anything from the last two keeps that player's launched things confirmed and asks for
  `.unpredicted()`, as on any control line. An event it sends is shown when it is predicted, once, so a
  bolt's spark on a wall is not a round trip late.
- **Who spawns it and how it ends.** The control function spawns it, through `Launch`, and it appears when
  that function finishes, as any spawn does. A launched thing ends in one of two ways. Its own function
  ends it, which is predicted: with `Launched::end()` for a fuse that ran out, and with
  `Launched::end_at(hit)` for a wall of the level. Or a rule despawns it at the confirmed tick, for what it
  did to the world, and the predicted one goes when that tick confirms.
- **A flight ended at a contact is judged to the moment of the contact, and no further.** `end()` takes the
  thing out as its function finishes, so no later rule sweeps it. `end_at(hit)` takes the hit of a sweep of
  the thing's own shape along this tick's step, from where it stands to where the step would have taken it:
  for a bolt with a sphere for a collider, `sweep_sphere` with the collider's radius. A ray's hit is the
  wrong one to give it. A ray's `mover_position` is the point on the pier's face, so a bolt of radius 0.25
  set there stands a quarter of a unit inside a pier whose face is at x = 5, where its swept sphere stops
  with its centre at x = 4.75. `end_at` sets the thing at the hit's `mover_position` and ends it when the
  tick does. Its last path is the one leg from where it stood to there, taken in the hit's `fraction` of
  the tick, **and the path ends at that moment**: the thing does not rest there as a stopped body does. So
  for the rules written after the control line `motion_of(bolt).sweep()` reports what the bolt met up to
  the moment it struck and nothing later: it still finds a hull the bolt passed before the pier in that
  step, finds none that stands behind the pier, and finds none that crosses the bolt's last place later in
  the tick.
- **Where it runs: in its seat's turn on the control line, whether or not its launcher is steered.** Each
  seat has a turn on the line, in seat order: the control function for that seat's character, where the
  player has one, and then `f` once for each thing launched from that seat that is still in flight, in the
  order launched. The second half never waits on the first. A thing in flight is stepped in every tick that
  is not paused: when its launcher's character has been despawned, when its launcher is away or has left,
  and in a phase the line is not `.during`. So a bolt half-way to a wall when its shooter falls goes on to
  the wall, and its fuse still runs out.
- **The `&A` it is given is its launcher's input, and no other player's.** A launched thing belongs to the
  `Player` that launched it, which is [one stay in a seat](#5-players-actions-and-control), for its whole
  flight. While that player is here, `f` reads the action map the control function reads that tick, with
  or without a character. While they are away, it reads what their character is given: idle input, or what
  `when_away` says. **Once that stay has ended**, because the player left or a person took a bot's seat,
  **`f` is given the map's idle value, `A::idle()`, in every tick**: no button held, pressed or released,
  every `Axis` and `Stick` at zero, and every `Heading` and `#[sent]` value at zero. The seat's turn
  still steps the thing, after the newcomer's control function, and the newcomer's input reaches their own
  character and what they launch, never what an earlier stay launched. The idle value is the rule set's
  constant, so the host, every peer and a replay step the thing alike. A guided shot that should hold its
  last course when its pilot goes keeps the course in a component of its own.
- **The host and the predicting machine step the same things by the same rule.** A machine goes on running
  its own player's launched things ahead while that player has no character, and a thing leaves its
  predicted set only as it ends. What a player who has left launched is stepped by every machine as
  confirmed state, because no machine is left to predict it.
- **What is predicted is what the control function launches, and nothing else.** A firing rule kept apart
  from movement, as [example E](#e-the-swarm-games-core-loop)'s `fire_at_nearest` is, stays confirmed, and
  adding `.predicts` to its game predicts no shot. To predict such a shot its few lines move into the control
  function, which takes `Launch<P>` where the rule took `Entities`. That is the whole change, and it is a
  change to the game. A rule that aims at what cannot be run ahead, as the swarm's does at the nearest of a
  crowd, is right to stay confirmed.
- **`.against(LAYERS)`** names every layer of colliders the control function's space may ask. Queries on
  those move from the table's "not run ahead" row to "run ahead with the value at the last confirmed tick".
  The level's fixed collision needs no naming, because it is run ahead already, so cover is met either way.
  A platformer's ferry is the same line: `.against(PLATFORMS)` lets a hero ride what a rule moves and keep
  its prediction.
  A query on a layer of colliders the line did not name refuses the tick on the host, so the host and the
  predicting machine never ask different questions.
- **The function leaves its own collider out with `.except(me)`**, as
  [a move does everywhere](#7-space-and-the-level), on the host and on the predicting machine alike. The
  other craft stand where the host last confirmed them, and a difference arrives as a correction, as a
  changed setting does. So a craft moves alone, and rams another, through the same line.
- **What a launched thing does to the world stays an ordinary rule at the confirmed tick**: damage, a score,
  a despawn. So no rule is written twice, and a prediction the host does not confirm is eased away and plays
  no second sound.
- It fits `SESSION`'s predicted controller as built: its state grows from one character to a declared,
  bounded set, compared whole, bit for bit. A test counts what a peer's screen shows with
  `peer(p).shown_find::<With<Bolt>>()`.

```rust
scene.players().spawn(CRAFT).control(drive)
    .predicts(BOLT.moved_by(fly_bolt).at_most(8))     // my bolts leave my muzzle at once
    .against(HULLS);                                  // and my craft meets the others where I see them

fn drive(me: Entity, pilot: &Player, at: &mut Transform3d, craft: &mut Craft, shape: &Collider3d, input: &Fly,
         mut bolts: Launch<Bolt>, space: Space3d, tick: Tick) {
    // SOLID is the level's fixed cover. HULLS is the one layer of colliders, named by `.against`.
    let moved = space.move_shape(at.position, shape, craft.velocity * tick.dt()).except(me).on((SOLID, HULLS));
    at.follow(&moved);
    if input.fire.held && craft.gun.take(tick, seconds(0.2)) {
        // The bolt starts at the craft's centre, so it keeps who fired it, to leave that hull out of its sweep.
        bolts.spawn(BOLT.with(Bolt { from: me, pilot: *pilot, velocity: at.forward() * 90.0 }).at_point(at.position));
    }
}
const BOLT_RADIUS: Num = num(0.25);                   // the BOLT prefab's collider is Collider3d::sphere(BOLT_RADIUS)

/// One bolt's whole flight, under the control function's table: its own components, the level and the tick.
fn fly_bolt(at: &mut Transform3d, bolt: &Bolt, mut me: Launched, level: Level3d, tick: Tick) {
    if me.age() > seconds(2) {
        return me.end();                              // its fuse ran out: gone now, with nothing left to judge
    }
    let next = at.position + bolt.velocity * tick.dt();
    // The bolt's own sphere, swept along this tick's step, and not a ray: the hit's `mover_position` is the
    // bolt's centre with its surface on the pier, a radius short of the face, and its `fraction` is when.
    match level.sweep_sphere(at.position, next, BOLT_RADIUS).on(SOLID).first_hit() {
        // The pier. The bolt stops at the contact on my screen at once, and its path up to that moment stays
        // for this tick's rules: a hull it passed before the pier is still hit, and one behind the pier, or
        // one that crosses where the bolt stopped later in the tick, is not.
        Some(pier) => me.end_at(pier),
        None => at.position = next,
    }
}
```

### Hits judged as the shooter saw them

*Not in the first release (O8, question 5): after predicted projectiles and contact. Extension points 6, 5,
4 and 1. Uses `SESSION` as built.*

This is depth 3. Other players are shown at the confirmed tick, a moment behind, so a shooter who aims at what
they see misses what the world holds. The fix is the field's lag compensation, as input-only networking allows
it:

- **Each player's input carries the view their screen was showing** when it was sampled: the newer tick of
  the pair it drew and how far between the two, on the wire's grid. A tick alone would not say which
  picture, because a screen draws other players part-way between two ticks. It travels with the set's other
  latest values, [in their one action](#5-players-actions-and-control), and is admitted input, so a
  recording holds it.
- **The world keeps each seat's view as how far it stands behind the present tick**, as world state. A frame
  that carries a view replaces it. A held or missing frame leaves it, so the view moves on a tick with the
  world. A player who has left has none, and what they launched is judged against the present.
- **A press carries the moment it was made.** A button marked `#[seen]` on the action map sends, with the
  set's other latest values, four things as they stood when the button went down for its newest press:
  - the view the screen was showing, which is its picture of everyone else;
  - the tick the press was sampled for;
  - **its own character as the screen was drawing it**: which entity this machine was moving as the
    player's character, and where between two ticks the screen had it, as the newer tick of the pair and
    how far between the two, on the wire's grid. This is a second pair, apart from the view. A screen
    draws its own character between the last two steps it ran ahead, as `SESSION`'s local presentation
    gives them, and draws everyone else a moment behind;
  - the set's `Heading` and `#[sent]` values, which are the player's aim.

  They stand in every later frame until the next press, as the button's count does. So a
  press whose own frame was late or lost, and which the world reads from the count on the next frame that
  arrives, as [every press is](#5-players-actions-and-control), comes with the picture, the character, the
  place and the aim the player pressed with, and not the ones their screen shows by then. A player who
  fires straight ahead and turns right before the next frame is sampled has fired straight ahead. The world
  holds all four for the tick that reads the press. Presses read in one tick share the newest one's.
- **A space remembers a layer for a stated time**, as world state, so every machine and every replay judges
  the same hit, and a late joiner is sent the memory with the world. **It remembers each cut too**: the
  tick at which a `teleport` moved a collider is marked in the memory, as it is for the picture. **And it
  remembers whose character a collider was**: with each place, the `Player` whose character the entity was
  at that tick, where it was one.
- **`space.as_seen_by(player)`** is the same space with that layer as that player's screen drew it. A
  collider stands between its places at the two remembered ticks of the view, as far along as the view
  says, in the profile's numbers, so every machine places it alike. **One whose newer tick is a cut stands
  at its new place whatever the fraction**, as [the picture showed it](#9-frame-functions-looks-and-the-interface),
  and never part-way: a hull that teleports from x = 0 to x = 10 is hit at 10 and at no place between. A
  view older than the memory is held at its edge, so a bad link cannot reach far into the past. A rule asks
  each tick, so for a bolt in flight the view moves on by itself, through a held frame and after its pilot
  has gone.
- **`space.at_press(player, Fly::RAIL)`** gives a rule what belongs to the press of that button this tick
  reads, and `None` in a tick that reads none. It is for a shot decided in the tick it is fired, and it
  answers the three questions such a shot asks:
  - **What was there to hit:** `press.seen()` is the space with its remembered layers as that press's
    picture drew them, as `as_seen_by` gives them for the present view.
  - **Who fired:** `press.character()` is the entity the press was made with, the character that player's
    machine was moving. The world takes the press's word for which entity only where its own memory has
    that entity as that player's character at a tick it remembers. Otherwise it is `None`, so a press
    cannot name another player's craft, or one from before the memory. It goes on naming that entity when
    the player has been given another character since, by `respawn` or `possess`, and when the entity has
    been despawned. So a rule can tell a press made with the craft a pilot flies now from one made with a
    craft they have lost, and which of those fires is the game's to say.
  - **Where the shot left from:** `press.place()` is where that character stood on the pressing screen,
    rebuilt by the world from its own memory, and `None` where `character()` is, or where the character is
    on no remembered layer. It is between the places the world had for the character at the two ticks of
    the press's own pair, as far along as the press says, in the profile's numbers, so every machine
    places it alike. A craft that moved from x = 0 to x = 1 and fired when its screen showed it half-way
    fires from x = 0.5, and hits a narrow target straight ahead of that. The limits are `as_seen_by`'s:
    where the newer tick is a cut the character stands at its new place, and a tick older than the memory
    is held at its edge. Where the world despawned the character before the newer tick, it stands at the
    last place the memory has for it. Where the newer tick is the tick being stepped, its place is the
    character's as the rule finds it, so a rule that judges a press is written after the control line, and
    a pair that claims a later tick is held at that one.
    **The places are the world's and never the pressing machine's.** Where that machine ran its character
    ahead rightly, they are the two places its screen drew between. Where the world corrected it, because
    a frame was held or something it read had changed, the shot leaves from where the world had the craft,
    and the difference from the screen is the correction that screen was eased through.
  - **Which way it went:** `press.aim()` is the player's action map with each `Heading` and `#[sent]` value
    as it stood at the press. The direction comes from it, and never from a transform the control function
    has turned since.

  All four are admitted input or world state, so every machine and every replay fires the same ray.

```rust
#[derive(Actions)]
pub struct Fly {
    /* .. */
    #[bind(Mouse::look_x())] pub look: Heading,
    #[bind(Mouse::LEFT)] #[seen] pub rail: Button,       // a press carries its picture, its craft, its place and its aim
}

scene.space3d(Space3d::cells(4.0).remembers(HULLS, seconds(0.25)));

/// A bolt in flight: each tick it is swept against the hulls where its pilot's screen has them now.
fn bolts_hit(bolts: Query<(Entity, &Bolt)>, space: Space3d, mut hulls: Query<&mut Hull>) {
    for (bolt, shot) in &bolts {
        let seen = space.as_seen_by(shot.pilot);
        let Some(hit) = seen.motion_of(bolt).sweep().except(shot.from).on((HULLS, SOLID)).first_hit() else { continue };
        if let Some(mut hull) = hulls.get_mut(hit.entity) { hull.hurt(36); }
    }
}

/// A shot decided at the press. It leaves from where the pilot's screen showed their craft, between two ticks,
/// and goes the way they aimed when they pressed, and is judged in the picture they pressed in, however late
/// its frame came and whichever way the craft has moved or turned since. Written after the control line.
fn rails_hit(crafts: Query<(Entity, &Player), With<Craft>>, space: Space3d, mut hulls: Query<&mut Hull>) {
    for (me, pilot) in &crafts {
        let Some(press) = space.at_press(*pilot, Fly::RAIL) else { continue };    // no press read this tick
        if press.character() != Some(me) { continue }      // pressed with a craft this pilot has since lost: no shot
        let Some(from) = press.place() else { continue };
        let reach = from + press.aim().look.direction_xz() * 60.0;
        let Some(hit) = press.seen().ray(from, reach).except(me).on((HULLS, SOLID)).first_hit() else { continue };
        if let Some(mut hull) = hulls.get_mut(hit.entity) { hull.hurt(60); }
    }
}
```

### Skeletal animation

*After the first release (O4, O8, question 8), when the owner approves
[track 10](../ARCHITECTURE.md#track-10-game-ai). Built in WP35 and WP36 on
[ANIMATION](../ANIMATION/DESIGN.md). Extension points 3, 7 and 1.*

A pose is presentation, and it follows the motion the world committed. `Model` gains a rig, and the rig is given
its locomotion sets and its activities as content. After that a game gives no speed, clip or blend by hand: the
gait follows the distance the body achieved, feet meet the ground, and a far character is posed by the GPU. What
a character is doing is world state a rule writes, `Activity`, `Stance` and `LookAt`, so every screen shows the
same thing and a rule or a test reads it back. No rule reads a bone: a rule that depends on a moment of an
animation owns that moment as a `Timer`, as today. A part may ride a bone, which changes where it is drawn and
not where rules find it. A frame function reads the marks a clip passed, each once.

- **A rig's motion source is a locomotion set or a motion database**, one line of content apart:
  `.locomotion(art::gaits::DEER)` for a body with a few loops, `.motion(art::motion::WALKER)` for a body with
  dense captured motion, played by motion matching. `thrum new` gives a two-legged character the walker
  library, which is free to ship ([ANIMATION](../ANIMATION/DESIGN.md#10-the-motion-library-and-what-it-may-hold)).
- **Motion matching reads where the body is told to go, which is `Intent`.** It picks a stop before the body
  stops, so it needs the wanted velocity and facing, and ANIMATION builds the path ahead from them
  ([how](../ANIMATION/DESIGN.md#the-wanted-motion-and-the-wanted-path)). No game writes a path.
  - A character with `Steer` needs nothing more: the engine already writes its `Intent`, and `npc::avoid`
    ends by adding the stop ahead, the place of its `arrive` or the last corner of its route.
  - A player's own character has `Intent` on its prefab, and its control function writes it in one line from
    this tick's input, before the game's own acceleration. Nothing is run for the future. Where the same
    character also has `Steer`, as a bot does, the engine's answer goes to `SteerAnswer` and never to `Intent`.
  - Any other character's rule writes `Intent` the same way, with `.stopping_at(p)` where it knows the stop.
  - A prefab with `.motion(..)` and neither `Steer` nor `Intent` is refused at startup, because it would
    stop a search late. A locomotion set ignores `Intent`, so that is all that differs between the two.
- **A rule also writes `Gesture` and `ReachFor`**: a clip over the gait on some joints, such as a wave while
  walking, and a hand or a muzzle brought to a point. Both are world state, as `Activity` is. A gesture is
  not an action, which is a player's input.
- **What a body shows has one writer on any tick.** A rule writes `Activity`, `Stance`, `LookAt`, `Gesture`,
  `ReachFor` and `Support` for a character with no routine, as in `deer_drink` below. For a character on a
  routine `npc::act` writes each from the step that set it, and puts back what stood before when the step
  ends: `Step::act`, `Step::stance`, `Step::look_at`, `Step::gesture`, `Step::reach`, or the same words on a
  game's `StepRun`. With an [overlay](#non-player-characters) the look, the gesture and the reach go to the
  overlay's step first. What a rule or a test reads back from the component is what the body is showing.

```rust
.prefab(HIND, (Hind, Activity::none(), LookAt::nothing(),
    Model::new(art::meshes::HIND).rig(art::rigs::DEER)
        .locomotion(art::gaits::DEER)                         // the default stance
        .stance(ALERT, art::gaits::DEER_ALERT)                // another locomotion set over the same speeds
        .activity(DRINK, art::deer::DRINK.looped())           // what an Activity plays, as content
        .activity(STARTLE, art::deer::STARTLE.once())
        .reach(MUZZLE, art::deer::NECK_CHAIN)))                // what can reach, as content
.prefab(BAKER, (Baker, Steer::stop(), Activity::none(), Gesture::none(), ReachFor::nothing(),   // steered, so the engine writes its Intent
    Model::new(art::meshes::BAKER).rig(art::rigs::WALKER)
        .motion(art::motion::WALKER)                           // a motion database in place of a locomotion set
        .stance(STOOPED, art::motion::WALKER_STOOPED)
        .gesture(WAVE, art::walker::WAVE.once().on(art::walker::ARMS))
        .reach(RIGHT_HAND, art::walker::RIGHT_ARM)))
// a rule:   *gesture = Gesture::make(WAVE);    *reach = ReachFor::point(RIGHT_HAND, handle);

fn walk(hero: &mut Hero, intent: &mut Intent, at: &mut Transform3d, controls: &Controls, tick: Tick) {  // a control function
    let wanted = controls.walk.along_ground() * hero.pace;     // what the stick asks for this tick
    *intent = Intent::moving(wanted).facing(controls.walk.heading());   // the one line motion matching needs
    hero.velocity = hero.velocity.approach(wanted, hero.grip * tick.dt());                // the game's own acceleration
    // .. the move, as in any control function
}

fn deer_drink(mut deer: Query<(&Choice<Doing>, &mut Activity, &mut LookAt, &Percepts), With<Hind>>) {   // a rule
    for (choice, mut activity, mut look, percepts) in &mut deer {
        *activity = if choice.is(Doing::Drink) { Activity::doing(DRINK) } else { Activity::none() };
        *look = LookAt::point(percepts.strongest().map(|p| p.at));
    }
}
fn footfalls(deer: Query<Entity, With<Hind>>, shown: Shown<Model>, mut audio: Audio) {                  // a frame function
    for hind in &deer {
        for step in shown.of(hind).marks(art::deer::FOOTFALL) { audio.play(art::sounds::HOOF).at(step.at); }
    }
}
// Support::held(), written by a rule, for a body that neither stands nor flies: a bird on a perch, a climber on a ladder
```

### Text fields, lists and more controls

*Not in the first release (O8, question 9). Extension point 2. Needs `GAME-UI`.*

Each is a word of `Ui`. What is being typed is this screen's state, and it reaches the world as a command.

```rust
fn name_entry(mut ui: Ui, mut draft: Screen<Draft>, mut outbox: Outbox) {
    ui.center(|ui| {
        ui.text_field("Name", &mut draft.name);
        ui.slider("Music", &mut draft.music, 0.0..=1.0);
        ui.picker("Difficulty", &mut draft.difficulty, Difficulty::ALL);
        ui.scroll(|ui| for line in &draft.log { ui.text(line).style(Style::small().color(Color::GREY)); });
        if ui.button("Done").clicked() { let _ = outbox.send(SetName(Text::from(&draft.name))); }
    });
}
```

### Levels from an editor's file

*After the first release (O8, question 10), with data packs. Extension point 7.*

A `Tilemap`, and in 3D a list of placements, is cooked from an editor's file where a record names one. The
scene maps the editor's names to layers, prefabs and marks as it maps glyphs today. An object's fields
reach [its spawn function](#7-space-and-the-level) through `Placed`, each checked against the file when it
is cooked. `load`, the recipe, a map's identity and a validator's read of its cells are unchanged.

```rust
// assets/content/levels/rooftops.ron:  LevelDef(name: "Rooftops", par: 42.5, tiles: File("rooftops.ldtk#Rooftops"))
scene.tiles(Tileset::new(art::ROOFS).solid("Brick", TERRAIN).spawns("Coin", COIN).spawns("Moth", moth_at).marks("Start", START));
fn moth_at(placed: Placed) -> impl Spawn { MOTH.with(Sway { home: placed.at, reach: placed.field::<Num>("reach") }).at_point(placed.at) }
// In 3D, the nodes of a glTF scene: a node named for a prefab is spawned, and the rest are placed.
level.load(&vale.placements);     // Placements, with .named("lamp", LAMP) and .solid("wall", SOLID) on the scene
```

### Saved progress for every player

***In the first release** (O8, question 11). Built in WP13 for a game played alone and in WP5 for a guest.
Extension points 5 and 6.*

[A profile](#10-content-assets-saves-and-settings) is each player's own, and the core says whose it is, when
it is written and what a replay does with it. Alone it is read before the first tick. This entry is how a
guest's reaches a match:

- **It comes in as that player's ordered commands.** Their machine reads its slot before they join and sends
  it in numbered pieces as commands, which `SESSION` admits in sequence with no tick to miss. A guest's timed
  input on a late frame is lost, so the pieces do not travel as
  [a host's restore](#10-content-assets-saves-and-settings) does. The world gathers them, and `PlayerJoined`
  is sent once the value has landed, so a rule that meets a player finds their progress.
- **A seat that is still loading leaves its frames to the pieces.** The host admits a frame's own actions
  first and that player's commands into the slots left, eight to a tick in all. In play a sampled frame
  fills one slot at most ([section 5](#5-players-actions-and-control)), so a command always has room.
  Until its value has landed, the player's machine samples no action map and sends idle frames that carry
  no action, because nothing reads the input of a seat with no character. So every slot of every tick takes
  a piece, whatever the game's action set holds, and on a live link the value always finishes landing.
- **A transfer that stalls ends by the seat's own rules.** Until the value lands the player holds their seat
  with no `PlayerJoined` and no character, as a player still loading the world does. If their link drops they
  are away for the grace, as anyone is. On their return their machine reads from the world how many pieces
  landed and sends the rest. When the grace runs out the seat is freed and the pieces are dropped.
- **It goes out with nothing sent.** Every machine holds the same world, so each keeps its own slot equal
  to what the world confirms for its own player,
  [after a baseline as after a tick](#10-content-assets-saves-and-settings). A guest who drops and returns
  within the grace is the same `Player`, so an unlock the host committed meanwhile is written when their
  baseline is installed. A bot's is the default.
- **A guest's file is the guest's word.** `#[save(validate = f)]` runs on every machine as the value lands,
  so `f` is in the `rules` module, and a value that fails it or its check lands as the default and the player
  joins. A recording holds the pieces.

```rust
Game::new("Lampwake").profile::<Progress>(Slot::new("progress"))

fn bank_light(mut progress: ResMut<PerPlayer<Progress>>, tally: Res<Tally>, players: Players) {
    for player in players.iter() { progress[player].light += tally.light_of(player); }
}
```

### Sprites, clips and tiles from source images

***In the first release, built in WP3**, because sprites and sprite animation are (O4). Extension point 7.*

A sheet is an image and a file beside it that names its frames, its clips and its tiles. `cargo play` cooks it
and writes a constant for each name into the catalog. A misspelled frame fails `cargo play --check` with the
file and the nearest name, and a saved sheet is redrawn in the running game. No run-time name changes.
`unit` is how many pixels make one world unit, and `origin` is where on a frame the entity's position falls:
`Center`, the default, `BottomCenter` or `TopLeft`.
A sheet says how a tile is drawn and never what is solid: a tile with a collision shape smaller than its
cell, such as a spike, is [a smaller entry](#smaller-entries) on the scene's `Tileset` line.

```ron
// assets/courier/courier.sheet.ron, beside courier.png
Sheet(grid: (32, 48), unit: 32, origin: BottomCenter, frames: ["idle", "stride", "pass", "reach", "jump"],
      clips: { "run": Clip(frames: ["stride", "pass", "reach", "pass"], fps: 11) })
// assets/roofs/roofs.sheet.ron: a tile that names its edges is drawn by its neighbours
Sheet(grid: (16, 16), tiles: { "brick": Tile(fill: 0, top: 1), "wire": Tile(fill: 2) })
```

```rust
shown.of(courier).play(art::courier::RUN);                    // a ClipAsset the catalog now has
Tileset::new(art::ROOFS)
    .solid('#', STREET).draws('#', art::roofs::BRICK)         // two surfaces on one layer, each with its own tile
    .one_way('=', STREET).draws('=', art::roofs::WIRE)
```

### Camera pitch and rigs

***In the first release, with 3D space** (O8, question 1): a third-person game needs both. Built in WP17.
Extension points 4 and 2.*

`Aim` is an action kind beside `Heading`: a yaw and a pitch the player's own machine keeps, with limits on the
pitch, travelling as a `Heading` does. A rig takes it.
[A rig's numbers](#9-frame-functions-looks-and-the-interface) are already a frame function's to change, and
a boom avoids the level's fixed collision on the layers it is given. A test sets one with
`game.steer(Walk::LOOK, (yaw, pitch))`, and a bot with `Aim::of(yaw, pitch)`.
[`bindings.invert_y`](#gamepads) is built here, with the pitch it turns: with it on, the same push of a
stick or a mouse pitches the `Aim` the other way, within the same limits, and its yaw is as it was.

```rust
#[bind(Mouse::look(), Pad::RIGHT_STICK)]
#[aim(pitch = -35.0..=65.0)]
pub look: Aim,                               // .yaw .pitch: Angle; .direction(): Vec3; .direction_xz()

scene.camera(Camera3d::orbiting_my_character().look(Walk::LOOK).distance(6.5).avoiding((TERRAIN, SOLID)));
fn sprint_pulls_back(mut camera: Screen<Camera3d>, me: Me, gaits: Query<&Gait>) {
    let Some(gait) = gaits.get(me.character()) else { return };            // this screen's own character
    camera.rig().distance = if gait.sprinting() { 8.0 } else { 6.5 };      // the boom still avoids walls
}
```

### Characters at a glance

*After the first release, when the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). This is the
front door to the four entries that follow, and the opening of the book's chapter on characters.*

A character is an entity with a few components, and the engine runs it from one line of a scene. Five words
carry it. Each means the same thing for a deer, a guard, a colonist and a rival, in 2D and 3D, alone and
online.

| Word | The question it answers | In code |
|---|---|---|
| **Choice** | What does it want? The game's own enum, with each option scored from the world | `options.score(Doing::Drink).by("thirst", thirst, Curve::rising(0.3, 1.0))` |
| **Routine** | What does it do about it? Steps over time, each of which ends: succeeded, failed, timed out or interrupted | `Routine::new().then(Step::use_spot(DRINK)).then(Step::act(DRINKING).lasting(seconds(10)))` |
| **Senses** | What does it know? Sight, hearing and nearness go in, and `Percepts`, its memory, come out | `Senses::new().sight(Sight::cone(60.0, Angle::degrees(110.0)))` |
| **Steering** | How does it move among others? Its speeds and weights. The engine finds the way and keeps bodies apart | `Steering::walker(1.6).run(9.0)` |
| **Rig** | How does its body show it? Gaits or captured motion, and what it is doing: an activity, a gesture, a look, a reach | `Model::new(mesh).rig(art::rigs::DEER).locomotion(art::gaits::DEER)` |

Five more are met only by the game that needs them:

| Word | When | In code |
|---|---|---|
| **Spot** | Characters take turns at something: a seat, a bench, a drinking place | `SmartObject::new().spot(Spot::at(0.0, 0.0, 1.2).tag(DRINK))` |
| **Group** | A herd, a flock or a crowd has neighbours of its own | `scene.group(Group::ground(HERD).neighbours(8, 6.0))` |
| **Interest** | The level is large and effort should go where the players are | `scene.interest(Interest::tiers(Tiers::new().full(40.0).reduced(90.0).far(200.0)))` |
| **Overlay** | A character glances, waves or calls out while it carries on with what it chose | `npc::standard().think(day).overlay(notices)` |
| **Advice** | Something slow outside the tick, such as a language model, has a say | `for (who, brief, said) in advised.read() { .. }` |

**One line runs them.**

```rust
scene.rules((thirst_grows, npc::standard().think(choose)));
```

- **`npc::standard()` is every engine pass in the standard order**: tiers, neighbours, senses, think, act,
  routes, steer, avoid, walk. A pass with nothing to do costs nothing: a scene with no `Senses` casts no ray.
- **Defaults.** A think function runs every half second with a commitment of 0.15 for two seconds. Senses get
  64 rays a tick. With no `scene.interest(..)` every character is Full. A character with `Steering` and no
  `Member` is in the scene's default group: ground characters, eight neighbours, reciprocal avoidance, and
  the navigation mesh's edges where the scene has one. It walks as the scene's nav agent under the default
  filter, crosses a nav link in a straight line and opens a gate its filter allows. Each default is changed by
  the line that names it.
- **Three depths, and a game writes the shallowest that serves.**

  | Depth | A scene writes | For |
  |---|---|---|
  | One line | `npc::standard().think(choose)` | Most games |
  | Two halves | `npc::minds().think(choose)`, the game's rules, `npc::bodies()` | A rule that must read this tick's choice before anything moves |
  | Each pass | `npc::tiers, npc::neighbours, npc::sense, npc::think(choose), npc::act, nav::routes, npc::steer, npc::avoid, npc::walk` with the game's rules between | A game with a movement rule or an order of its own |

  `npc::minds()` is tiers, neighbours, senses, think and act, and `npc::bodies()` is routes, steer, avoid and
  walk. `npc::neighbours` gathers each group's neighbour lists, which the proximity sense, steering and
  avoidance all read, so it stands after the tiers and before the senses and any scene with a group needs it. At
  every depth the scene still reads top to bottom as one tick. `.think(f)` may be written once for each
  choice enum, and the words after it (`.every(..)`, `.commit(..)`, `.now_on::<E>()`) belong to it.
  `npc::bodies().intent_only()` leaves the walk to a movement rule of the game's.
- **A rule of the game's beside a pass needs no deeper level.**
  `npc::standard().think(choose).after(Pass::Senses, wariness).after(Pass::Think, pack_plans)` ties each rule
  directly after the pass named, and `.before(pass, rules)` directly before. An awareness meter and a pack's
  plan are the common case, and neither lists a pass. The startup check knows the tie, so a later edit cannot
  move a meter above the senses it reads.
- **A wrong order is an error that explains itself.** Passes listed by hand are checked at startup against
  the standard order, which is [NPC](../NPC/DESIGN.md#the-standard-order-of-the-passes)'s data. `npc::avoid`
  above `npc::steer` is refused with both names, the sentence "avoidance would correct last tick's wanted
  velocity, so every character lags its goal by a tick", and the step: move it, write `npc::standard()`, or
  mark it `.placed_on_purpose()`. So is a scene that declares a group, senses, a routine, a route or avoidance
  and lists no pass for it.

**A routine is what a character does about its choice.** `scene.routine(option, routine)` gives an option
its routine. When the option wins, the routine begins. When the routine ends, the option is done and the
character thinks again. When another option wins first, the running step is interrupted, and whatever it set
(a route, a steering want, an activity, a stance, a look, a gesture, a reach) is given back. A step may be the
engine's, which is data, or a function of the game's, which sets the same things through its `StepRun` and so
gives them back the same way. Two things outlive a step, and the routine holds them: a spot that `use_spot`
claimed and reached, until `leave_spot()`, and a thing `pick_up` took, until `put_down()`. Both are given back
whichever way the routine ends, an interruption included, and a routine whose spot is lost fails. A step may
name an exit activity, `.exit_with(GET_UP, seconds(1.4))`, which the body does on every ending before the next
thing begins, and `.hurried(SCRAMBLE, seconds(0.5))` after it gives a shorter one for an interruption. An option with no routine is still a rule gated on `Choice`, as before. What a routine may hold
and why its progress is plain world state is [NPC's mechanism 11](../NPC/DESIGN.md#11-routines).

**How a routine ends is written down.** A begun step ends once, and a despawn is an ending like any other:
the spot is freed, the load is put down, a body it held is let go, `.on_end(f)` runs and `Events<RoutineEnded>`
says who, which routine, how, about what and holding what. Every function a step calls, `.until(f)`,
`Place::from(f)`, `emit_with(f)` and `.on_end(f)`, takes the same read-only `StepView`. A routine whose steps
must share something declares one value, `Routine::new().with::<Errand>()`, which each of them reads as
`step.value::<Errand>()`.

**What a choice is about says what the character knows.** `.about(percept)` is a known target: its steps go
to where the character last sensed the thing and fail as `Lost` when it is not there. `.about(entity)` is the
true place, for a friend or an owner. `.about(spot)` is the very spot a step then claims.

**One example for each game shape.** Each is the whole of that game's character code but its think function
and its prefabs, and none keeps a timer or a sub-state.

```rust
// Wildlife: a herd that grazes, drinks in turn, beds down and bolts.
#[derive(Data)] pub enum Doing { Graze, Drink, Rest, Flee }
scene.rules((thirst_grows, npc::standard().think(choose).now_on::<Startled>()));
scene.routine(Doing::Graze, Routine::new().then(Step::wander(12.0).pace(AMBLE)));
scene.routine(Doing::Drink, Routine::new()
    .then(Step::use_spot(DRINK).within(120.0).give_up_after(seconds(40)))   // claim it, walk there, stand facing the water
    .then(Step::act(DRINKING).lasting(seconds(10)))
    .then(Step::act(HEAD_UP).lasting(seconds(2)))
    .then(Step::leave_spot()));
scene.routine(Doing::Rest, Routine::new()
    .then(Step::act(LYING).until(rested).exit_with(GET_UP, seconds(1.4))));  // however it ends, she gets up first
scene.routine(Doing::Flee, Routine::new()
    .then(Step::flee(Target::chosen()).with(fleeing_ways()).until_beyond(60.0)));   // at a run, and through the ford

fn choose(needs: &Needs, percepts: &Percepts, at: &Transform3d, options: &mut Options<Doing>, since: Since) {
    options.score(Doing::Graze).by("hunger", needs.hunger_after(since), Curve::rising(0.2, 0.9));
    options.score(Doing::Drink).by("thirst", needs.thirst_after(since), Curve::rising(0.3, 1.0));
    for threat in percepts.on(WALKERS) {                                    // one candidate for each thing feared
        options.score(Doing::Flee).about(threat).by("close", threat.distance(at.position), Curve::falling(5.0, 60.0));
    }                                                                       // about the percept: what she knows, not where it is
}
```

```rust
// Stealth: a guard on a round who investigates a noise, searches where the thief was last seen, and gives up.
#[derive(Data)] pub enum Guard { Patrol, Investigate, Search, Chase }
scene.rules((npc::standard().think(guard_thinks).now_on::<Alarm>(), raise_alarm));
scene.routine(Guard::Patrol, Routine::new().then(Step::follow_itinerary()));
scene.routine(Guard::Investigate, Routine::new()
    .then(Step::go_to(Target::chosen()).alongside(Step::look_at(Target::chosen())).give_up_after(seconds(20)))
    .then(Step::run(look_about).lasting(seconds(4))));
scene.routine(Guard::Search, Routine::new()
    .then(Step::go_to(Target::chosen()))                                    // where the thief was last seen
    .then(Step::routine(Routine::new()
        .then(Step::go_to(Place::from(next_hiding_place)))                  // a read-only function, asked as the step begins
        .then(Step::run(look_about).lasting(seconds(2)))).repeat(4))
    .give_up_after(seconds(45)));                                           // Why then reads: Search timed out
scene.routine(Guard::Chase, Routine::new()                                  // scored .about(seen), so the target is what he knows
    .then(Step::noise(SHOUT).telling_target())                              // the watch hears where the thief was
    .then(Step::pursue(Target::chosen())));                                 // round the corner it fails as Lost, and Search wins

fn look_about(step: &mut StepRun<Sweep>, at: &Transform3d) -> Status {      // a step of the game's own
    step.state.turned += Angle::degrees(90.0) * step.since().seconds();
    step.look(LookAt::direction(at.facing().turned(step.state.turned)));    // set through the step, so any ending gives it back
    Status::Running                                                         // .lasting(..) ends it
}
```

```rust
// A 2D colony: colonists with needs who use beds and benches, and raiders who pour in along a flow field.
scene.navigation(Nav::agent_2d(SETTLER, 0.4).blocked_by(WALLS));
scene.flow_field(FlowField::new(TO_HEARTH).over(RAIDER).through(WALLS, 20.0).goals(hearths));
scene.rules((needs_drift, npc::standard().think(colonist_thinks).think(raider_thinks), raiders_break_walls));
scene.routine(Job::Sleep, Routine::new()
    .then(Step::use_spot(BED).owned_by(my_bed)).then(Step::act(SLEEPING).until(rested)).then(Step::leave_spot()));
scene.routine(Job::Craft, Routine::new()
    .then(Step::first_of((Step::use_spot(BENCH).within(30.0), Step::use_spot(BENCH))))    // a near bench, else any
    .then(Step::run(craft).give_up_after(seconds(60)))
    .then(Step::leave_spot()));
scene.routine(Job::Haul, Routine::new()
    .then(Step::pick_up(Target::chosen()))                                  // the stack this job is about
    .then(Step::use_spot(STOCKPILE))
    .then(Step::put_down().on_spot()));                                     // stopped on the way, she puts it down where she stands
scene.routine(Job::Build, Routine::new()
    .then(Step::claim_spot(Target::chosen()))                               // the site is hers from now, and she has not moved
    .then(Step::pick_up(Place::from(nearest_timber)))                       // claimed before she walks, so nobody else sets out for it
    .then(Step::use_spot(Place::spot()))                                    // back to the site she claimed
    .then(Step::run(hammer)).then(Step::leave_spot()));
scene.routine(Raid::Advance, Routine::new().then(Step::follow_field(TO_HEARTH)));
```

```rust
// A co-op horde: thousands that need no choice at all, and elites that flank.
.prefab(SHAMBLER, (Shambler, Steering::walker(2.2), Steer::follow_field(TO_PLAYERS)))
.prefab(BRUTE, (Brute, Steering::walker(3.0).priority(2).with(NavFilter::new().opens_gates(6.0).key(CROWBAR))))  // a NavKey; shamblers make way
scene.interest(Interest::tiers(Tiers::new().full(30.0).reduced(70.0).far(160.0)));        // effort near each player
scene.rules((npc::standard().think(elite_thinks), bites));
scene.crossing(PIPE, Routine::new().then(Step::run(climb)));                // climb takes the transform, so the game moves the body
scene.at_gate(BOARDED, Routine::new().then(Step::run(smash).give_up_after(seconds(8))));
scene.routine(Elite::Flank, Routine::new()
    .then(Step::go_to(Place::from(flank_point)).pace(Pace::RUN).give_up_after(seconds(15)))   // up the pipe on the way, by the crossing
    .then(Step::pursue(Target::chosen())));
scene.routine(Elite::Pin, Routine::new()
    .then(Step::hold(Target::chosen()))                                     // a survivor's body, a player's included
    .then(Step::act(MAULING).lasting(seconds(6))));                         // shot, shoved off or done: every ending lets go
```

```rust
// Town life: a hundred people with jobs and homes, who greet the player and sleep far away.
#[derive(Data)] pub enum Notice { Nothing, Glance, Greet }                                  // the overlay's own small choice
scene.day(DayClock::lasting(seconds(570)).starting_at(hour(6)));                           // a day in nine and a half minutes
scene.interest(Interest::tiers(Tiers::new().full(40.0).reduced(90.0)));                    // no dormant radius: far people stay Far
scene.rules(npc::standard().think(townsperson_thinks).overlay(notices));
scene.routine(Day::Work, Routine::new()
    .then(Step::use_spot(WORKPLACE).owned_by(my_job))
    .then(Step::act(Activity::from(my_trade)).until_hour(hour(17))).then(Step::leave_spot()));   // one option serves fifteen trades
scene.routine(Notice::Glance, Routine::new().then(Step::look_at(Target::chosen()).lasting(seconds(2))));
scene.routine(Notice::Greet, Routine::new()
    .then(Step::look_at(Target::chosen()).alongside(Step::gesture(WAVE))));                // the hands keep working
scene.routine(Day::Sleep, Routine::new()
    .then(Step::use_spot(BED).owned_by(my_home)).then(Step::asleep_until_hour(hour(6))));  // Dormant in bed, whatever the distance
// Out of sight a townsperson is Far: the same think function and routines at a long interval, so the day is written once.
// Dormant is for a character with nothing to decide: asleep here, and a husk in a drain in the horde game.
```

```rust
// A racer: rivals that hold a line and pass, driven by the players' own control function.
scene.players().spawn(grid_place).control(fly).also_drives::<Rival>().moved_together(Guided::on_course().against(CRAFT));
scene.group(Group::course(FIELD).ahead(400.0).behind(120.0).neighbours(6));               // neighbours along the course
scene.rules((npc::standard().think(rival_thinks), rivals_drive));                         // rivals_drive turns CourseAnswer into the stick
scene.routine(Tactic::Overtake, Routine::new()
    .then(Step::steer(Steer::tuck(Target::chosen())).until(close_enough).give_up_after(seconds(6)))
    .then(Step::steer(Steer::pass(Target::chosen(), side_with_room)).until(clear_ahead).holding_choice()));
// The game decides to pass and on which side. The engine makes the want safe, and any ending puts the craft back on its line.
```

**To see why**, in a frame function or a test: `why.of(e).lines()` gives the scores and, under them, the
routine: "Drink: at the spot, drinking, 3.2 s of 10 s", or "Search: timed out at the second sweep", or "Flee:
getting up, 0.6 s of 1.4 s". A test asserts on values, `why.of(e).chosen()` and `.ended()`, and not on wording.

**Named expansion points**, none planned: a routine made while the game runs, for a planner's output; a
routine that carries on where it was interrupted; a step that waits in a line for a spot; a meeting of several
characters at one thing. Each is in
[NPC's table](../NPC/DESIGN.md#what-the-second-round-changed) with the place it plugs in.

### Navigation and path queries

*After the first release, first among what follows 3D space, when the owner approves
[track 10](../ARCHITECTURE.md#track-10-game-ai). Built in WP35 on [NAVIGATION](../NAVIGATION/DESIGN.md).
Extension points 5 and 1.*

A scene says who must find a way, and the SDK builds the answer from the level's collision and keeps it in step
with the level. So it is the same on every machine, follows a piece a rule added or
[took away](#7-space-and-the-level), and is asked through the level, read-only, by a rule, a condition and a
test. Each end of a path is put on the nearest ground a nav agent can stand on, within the agent's own height,
so a hovering craft and a hero in mid-jump ask from where they are.

- **A nav agent is a typed constant**, as a `Layer` is, and every question names one. A scene may declare
  several, one for each body. `Move3d::as_agent(AGENT)` gives a kinematic move the agent's own slope and step,
  so the two are written once.
- **A character that walks somewhere has a `Route`.** A rule inserts `Route::to(goal).on(AGENT)` and reads
  `route.next()`. The engine holds the path, asks again when the goal moves or the path goes stale or runs out,
  and serves searches a few each tick in a fixed order. A component never holds a path. `nav::routes` is the
  rule of the SDK's own that does it, placed in the scene's written order like any rule.
- **A character has one `Route`, whoever set it.** A step of a routine that goes somewhere sets the same
  component, for the nav agent and filter its `Steering` names, or for the filter the step gives. So a rule of
  the game's reads `route.next()` of a character that is on a routine, and no prefab carries an idle route.
- **A link and a gate are crossed with no line of the game's, and by a routine where the game wants its own.**
  A character on a routine that meets a nav link crosses it in a straight line at walking pace, with
  `Support::held()`, moved by `npc::walk`. One that meets a shut gate its filter may open has it opened, and
  `Events<GateOpened>` tells the game to move the leaf. `scene.crossing(KIND, routine)` and
  `scene.at_gate(KIND, routine)` put a routine of the game's in place of either default for one kind: it runs
  inside the step that met the link or gate, holds the choice until it ends, and reads `step.link()` or
  `step.gate()`. A rule that follows a route by hand still reads `Next::Link` and `Next::Gate` itself.
- **`Next` says what to do now**: `Corner { at, last }`, `Link { kind, from, to }` for a jump, a drop or a
  ladder the game's own rule plays, `Gate { gate }` for a shut door ahead that this character may open,
  `Arrived`, `Searching`, and `NoWay { nearest }`. The corner is also what
  [steering](#non-player-characters) walks to, with no line of the game's.
- **Who may go where is a `NavFilter`**, plain data on a route or a question: a cost or a refusal for each
  `NavArea`, for each `LinkKind`, and the keys held for locked gates. A creeper that climbs, a guard who opens
  doors and a townsperson who keeps off the flower beds are three filters on one agent's mesh.
- **A level adds what navigation needs**, each a `LevelPiece` a rule can take away: a nav link, an area box,
  a gate, and a box that only navigation sees.
- **A gate has a kind and a lock, and they are two things.** A `GateKind` says what sort of gate it is, for
  `scene.at_gate(KIND, ..)`. A `NavKey` is what a filter must hold to plan through it shut. A rule opens, shuts,
  locks and unlocks a gate while the game runs and reads all of it back. A door that must also stop a body is
  not built from a gate and a leaf by hand: it is [one solid entity](#solid-entities) that is its own gate.

```rust
pub const WALKER: NavAgent = NavAgent::new("walker");     pub const LADDER: LinkKind = LinkKind::new("ladder");
pub const GARDEN: NavArea = NavArea::new("garden");

scene.navigation(Nav::agent(WALKER, 0.5, 1.8).max_slope(Angle::degrees(30.0)).step_up(0.3).on((TERRAIN, SOLID)));
//   .whole_level() is the default;  .around_interest(120.0) builds tiles round the scene's points of interest
// In 2D:  Nav::agent_2d(WALKER, 0.4).blocked_by(WALLS).area(ROAD_LAYER, ROAD);   routes, filters, areas, gates and links are the same,
//         with LevelMut2d's add_link, add_area(center, size, AREA), add_gate and add_nav_box taking 2D points and sizes

// LevelMut3d:  add_link(NavLink::between(a, b).kind(LADDER).both_ways().cost(c).for_agents((WALKER,))),  add_area(center, size, GARDEN),
//              add_gate(NavGate::across(center, size).kind(DOOR).locked(CELLAR_KEY)) -> NavGateId,  add_nav_box(center, size);
//              open_gate(gate),  shut_gate(gate),  lock_gate(gate, KEY),  unlock_gate(gate),  open_link(piece),  close_link(piece)
// Level3d:     gate(gate) -> GateState { kind, open, lock };   Events<GateOpened { gate, by }>,  Events<GateShut { gate, by }>
// Kinds:       GateKind::new("door"),  NavKey::new("cellar"),  LinkKind::new("ladder"),  NavArea::new("garden")
// Level3d:     nav(AGENT) -> Nav:  nearest_point(p) -> Option<NavPoint { at, area, gate }>,  path(a, b),  path_length(a, b),  reachable(a, b),
//              straight_walk(a, b),  random_point_near(p, r, &mut random),  links_near(p, r);  each takes .with(&filter)
// Route:       Route::to(goal).on(AGENT) [.with(filter)] [.arrive_within(d)];  next() -> Next,  goal(),  on_link()
// NavFilter:   NavFilter::new().cost(GARDEN, 12.0).refuse(MARSH).refuse_link(LADDER).opens_gates(2.0).key(CELLAR_KEY)

scene.crossing(LEAP, Routine::new().then(Step::run(leap)));                    // only for a move with a shape of its own
fn leap(step: &mut StepRun<Arc>, at: &mut Transform3d) -> Status {             // takes the transform: the game moves the body
    let (from, to) = step.link();
    step.state.along += step.since().seconds() / 0.6;
    at.position = from.lerp(to, step.state.along).raised(arc(step.state.along));
    if step.state.along >= 1.0 { Status::Succeeded } else { Status::Running }
}
fn doors_swing(mut opened: Events<GateOpened>, mut doors: Query<&mut Door>) { .. }   // the leaf is the game's

fn wardens_go(mut wardens: Query<(&Route, &mut Climb), With<Warden>>, mut level: LevelMut3d) {   // by hand, with no routine
    for (route, mut climb) in &mut wardens {
        match route.next() {
            Next::Link { kind: LADDER, from, to } => climb.start(from, to),    // the game's own move up the ladder
            Next::Gate { gate } => { level.open_gate(gate); }                  // and the door's leaf, the game's too
            _ => {}                                                            // corners are walked by steering
        }
    }
}
game.until_navigation_built();                                                 // a test waits for the tiles it asks about
assert!(game.level3d().nav(WALKER).path(trailhead, summit).is_complete());     // a test: the summit can be reached
// On a screen:  Screen<NavOverlay> { mesh, gates, route_of: Some(entity) }
```

### Non-player characters

*After the first release, when the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). Built in WP35
(groups, steering, avoidance) and WP36 (the rest) on [NPC](../NPC/DESIGN.md). Extension points 5, 1 and 2.*

The engine does what is the same in every game and costly in the hot loop: who is near whom, steering,
avoidance, who holds a spot, how often each character thinks, what it senses and remembers, and how much of all
that a character far from every player gets. The game writes who its characters are: their options and what
each is worth, their needs, and what they do in each state, as ordinary rules. **Every engine pass produces an
intent and none moves a body**: one movement rule of the game's, or the SDK's `npc::walk`, is the only writer of
a character's place, until the game takes the body for a move of its own, by the one way below.

- **The engine's passes are rules in the scene's written order**, as `physics::step` is, and
  `npc::standard()` writes them all in [the standard order](#characters-at-a-glance): `npc::tiers`,
  `npc::neighbours`, `npc::sense`, `npc::think(f)`, `npc::act`, `nav::routes`, `npc::steer`, `npc::avoid` and
  `npc::walk`. They are rules of the SDK's own, so the checked routes admit them by name, and what a line did
  is what the next line sees: a goal the game's rule set above `npc::bodies()` is steered to in the same tick. A game may
  list them by name, and a list that breaks the order is refused at startup.
- **A group is declared once and a character joins it by a component**, `Member::of(HERD)`. The group says who
  a member's neighbours are. A herd, a band or a squad that forms and breaks is an entity of the game's own that
  members name in a component of the game's.
- **A character says what it wants and reads what it should do.** `Steer` is the want: stop, seek, flee,
  arrive, wander, follow its route, follow a flow field. `Steering` holds the limits and weights. `Intent` is
  the answer, a wanted velocity and facing, which the engine alone writes for a character that has `Steer`
  and that `npc::walk` moves.
  `npc::walk` moves only such a character. A character with no `Steer` may carry an `Intent` its own control
  function or rule writes, which [motion matching](#skeletal-animation) reads and nothing moves it by.
- **A body has one mover.** `npc::walk` moves a character with `Steer`, and stands aside in two cases.
  - **The game moves it**: `Steer::by_game()`. No intent is written, avoidance gives it no share, and the
    game's own code writes its place. A step of the game's that takes its character's transform sets this for
    as long as it runs and gives the body back at its ending, and a crossing does the same. A leap, a pin, a
    charge and a ridden horse are each one of those, and none keeps a flag of its own.
  - **A control function moves it**: a player's character, a bot's, a driven character. `npc::walk` never
    moves one. If it has `Steer` the engine works out the same wanted velocity and facing and writes them to
    `SteerAnswer`, which the rule that writes its input reads, as a rival reads `CourseAnswer`. So a bot
    follows a `Route` and keeps apart from a crowd with `Steer::follow_route()` and three lines that turn the
    answer into a stick. `Intent` on such a character is its control function's alone, for motion matching, so
    each of the two has one writer.
  - **Another character holds it.** `Step::hold(e)` in a routine, or `Holds` in a rule, takes a body from
    whatever moved it, a player's character included: its control function is not run, its routine ends and
    its choice is held. Said alone the body stays where it is, as under a pin. `.carried()` attaches it to its
    holder, and `.led(Steer::follow(me))` walks it by `npc::walk`. `Step::let_go()`, the end of the holder's
    routine in any way and the holder's despawn each give the body back, with `Events<LetGo>`. The held body
    carries `Held`, which its screen and its control line read, and a machine never runs a held character
    ahead.
- **How fast, and on what ground, is part of how it moves.** `Steering` names the paces a character has,
  `Pace::WALK` and `Pace::RUN` and any of the game's, the nav agent it walks as and its usual `NavFilter`, and
  an avoidance priority. A `Steer` and a moving step say `.pace(p)`, and a moving step may say `.with(filter)`.
  With nothing said a character walks, flees and pursues at a run, is the scene's nav agent and yields as
  its neighbours do.
- **A smart object has spots.** `SmartObject` on an entity, or `level.add_spots(..)` for the thousands a level
  owns. A rule finds and claims through `Spots`, and a claim in a rule is answered at once. A claim a rule
  makes is the character's until a rule releases it. A claim a step makes is its routine's, unless the step
  says `.kept()`.
- **A character carries a thing.** `Step::pick_up(thing)` and `Step::put_down()`, or `Carries` in a rule. The
  thing is attached to its carrier, has one carrier, and is put down where the carrier stands when the
  routine ends in any way or the carrier despawns.
- **A choice is the game's own enum**, in `Choice<O>` on the character. A think function scores the options,
  with the shape of a control function: the character's own components, any read-only parameter, and
  `&mut Options<O>`, and it may read its own `&Choice<O>` and `Entity`. An option may be scored once for each
  target, and a target is `.about(percept)`, which is what the character knows, `.about(entity)`, which is
  where a thing truly is, `.about(spot)` or `.at(point)`. The game may hold a choice, and say it is done. A
  prefab starts with `Choice::starting(option)`. `Why<O>` shows the scores, in a frame function and in a test.
- **An overlay is a second, light choice beside the first**: `.overlay(f)` after `.think(f)`, with an enum
  and routines of its own. Its steps may look, gesture, reach, make a noise, send an event and wait, and a
  step that moves, claims, carries or sets an activity is refused when the scene is described. `LookAt`,
  `Gesture` and `ReachFor` then have one writer, `npc::act`, and three levels: the overlay's step, the main
  routine's step, and what a rule wrote, each showing again when the one above it ends. A character has one
  overlay at most.
- **A routine is what a character does about its choice**: `scene.routine(option, Routine::new().then(..))`.
  Its steps are the engine's (`Step::go_to`, `use_spot`, `act`, `wait`, and the rest below) or a function of
  the game's, `Step::run(f)`, with the shape of a think function and `&mut StepRun<S>` for its own state. A
  begun step ends once, and its ending gives back what it set, but for a spot `use_spot` reached and a thing
  `pick_up` took, which the routine holds until `leave_spot()`, `put_down()` or its own end.
  - **A game's step sets the engine's wants through `StepRun`**: `step.steer(..)`, `step.look(..)`,
    `step.act(..)`, `step.stance(..)`, `step.gesture(..)`, `step.reach(..)`. That is what gives them back. A
    step function that takes `&mut Steer`, `&mut LookAt`, `&mut Activity`, `&mut Stance`, `&mut Gesture` or
    `&mut ReachFor` is refused when the scene is described, with the call to write.
  - **A step writes only its own character**, and says the rest as an event: `step.send(event)`, or
    `Step::emit_with(f)` for an event that names what the step found.
  - **A rule starts a routine directly** with `routines.start(e, key)`, where the key is an option or a
    `RoutineName` the scene gave a routine with `scene.routine(NAME, ..)`, and `.about(target)` or `.at(p)`
    gives it a target and `.with(value)` its routine value. It holds the choice until it ends, and a character
    with no `Choice` may be given one. The call answers `Started`, or `Refused(why)` on a held body, on a
    character whose step holds the choice, as a crossing does, and for a step that moves the body of a
    player's character.
  - **A player's character runs a routine too**, when a rule starts one: a revive, a boarding, a bot's errand.
    Its steps claim, carry, hold, wait and act. A step that steers sets `Steer`, and the control function
    follows `SteerAnswer` or does not. The control function keeps moving the body throughout.
  - **Every function a step calls takes a `StepView`**, read-only, beside the character's own components and
    any read-only parameter: `.until(f)`, `Place::from(f)` and every other `::from(f)`, `emit_with(f)`, which
    answers `Option<E>`, and `.on_end(f)`, which is given the `Ended` first and may write its own character
    and send events. `StepRun<S>` has everything the view has. A `Random` inside one is keyed by the
    character.
  - **A routine may share one value among its steps**: `Routine::new().with::<Errand>()`, read with
    `step.value::<Errand>()` and written through `StepRun` or in `.on_end`. It lives as long as the routine.
  - **`Events<RoutineEnded>` tells a rule how each routine ended**, with fixed fields: `who`, `routine` (the
    option or the name), `ended`, `step` and its reason where it failed, `about` and `place` (what it was
    about and where that was), and `spot` and `held` (what it was holding). A character that is despawned in
    the middle of a routine ends it as `Interrupted` in that tick, with its `.on_end` called and this event
    sent, so whatever it held or pinned is free.
  - **A rule's write stands under a step's.** While a step holds `Steer`, `LookAt`, `Activity` or any other
    want, a rule's write to that component is kept under it and shows when the step ends, and the rule reads
    back what shows.
- **A sense of the game's own runs in the sense pass.** `Sense::of(SCENT).within(90.0).sees(WALKERS).test(f)`
  on `Senses` gives the engine a read-only function for one character and one thing, which answers a strength
  or `None`. The engine gathers who is in range, calls it at the senses' interval in every tier, on every core,
  and keeps the percepts. Scent on the wind is one function.
- **Senses are data, and percepts are the memory**: a `Senses` component, and `Percepts` the engine writes and
  a rule may add to and forget from. A noise may tell what its maker knows, a percept may be of a place with
  no entity, and a percept of an entity that despawns stays as a percept of its place. A character with
  `Senses` needs no `Choice`.
- **Where effort goes is one line.** `Interest` marks an entity as a point of interest, and
  `scene.interest(..)` gives the radii of the tiers. A Dormant character is left out of a `Query` as a disabled
  one is, unless the query asks with `Dormant` or `WithDormant`, so no rule of the game's branches on a tier.

```rust
pub const HERD: Group = Group::new("herd");    pub const DRINK: SpotTag = SpotTag::new("drink");
pub const BARK: NoiseKind = NoiseKind::new("bark");    pub const SCENT: SenseKind = SenseKind::new("scent");
#[derive(Data)] pub enum Doing { Graze, Drink, Flee }
#[derive(Event)] pub struct Startled { #[about] pub who: Entity }

scene.group(Group::ground(HERD).neighbours(8, 6.0).also_near(WALKERS).avoids(Avoid::reciprocal()).edges(Edges::of_nav()));
scene.interest(Interest::tiers(Tiers::new().full(40.0).reduced(90.0).far(200.0)).navigation(250.0));
scene.senses(Senses::rays_per_tick(64));
scene.rules((thirst_grows, npc::standard().think(choose).every(seconds(0.5)).commit(0.15, seconds(2.0)).now_on::<Startled>()));
// The same, pass by pass, for a game with rules of its own between them:
//   (thirst_grows, npc::tiers, npc::neighbours, npc::sense, npc::think(choose).., npc::act, nav::routes, npc::steer, npc::avoid, npc::walk)
scene.routine(Doing::Drink, Routine::new()
    .then(Step::use_spot(DRINK).within(120.0).give_up_after(seconds(40)))
    .then(Step::act(DRINKING).lasting(seconds(10))).then(Step::leave_spot()));

.prefab(HIND, (Hind, Member::of(HERD), Steering::walker(1.6).run(9.0).together(1.0).apart(1.5), Steer::stop(),
               Senses::new().sight(Sight::cone(60.0, Angle::degrees(110.0)).eye(1.2).sees(WALKERS).blocked_by((TERRAIN, SOLID)))
                            .hearing(Hearing::of(BARK).thinks_now()).proximity(4.0).remember(6, seconds(20))))

fn choose(needs: &Needs, percepts: &Percepts, at: &Transform3d, options: &mut Options<Doing>, spots: Spots, since: Since) {
    options.score(Doing::Graze).by("hunger", needs.hunger_after(since), Curve::rising(0.2, 0.9));
    if let Some(spot) = spots.find(at.position, DRINK).within(120.0).first() {
        options.score(Doing::Drink).at(spots.place(spot).position)
               .by("thirst", needs.thirst_after(since), Curve::rising(0.3, 1.0))
               .by("near", at.position.distance(spots.place(spot).position), Curve::falling(0.0, 120.0));
    }
    for threat in percepts.on(WALKERS) {                                   // one candidate for each thing feared
        options.score(Doing::Flee).about(threat.who()).by("close", threat.distance(at.position), Curve::falling(5.0, 60.0));
    }
}
fn deer_act(mut deer: Query<(&Choice<Doing>, &mut Steer, &Transform3d), With<Hind>>) {   // options with no routine: a rule, as before
    for (choice, mut steer, at) in &mut deer {
        match choice.get() {
            Doing::Flee => *steer = Steer::flee(choice.target_point()),
            Doing::Graze => *steer = Steer::wander(at.position, 12.0),
            Doing::Drink => {}                                                           // the routine above does it
        }
    }
}
// Passes:      npc::standard() = npc::minds() + npc::bodies();   .think(f) [.every(d)] [.commit(bonus, stay)] [.now_on::<E>()];
//              .overlay(f) with the same words;   .after(Pass::Senses, rules), .before(Pass::Steer, rules);
//              npc::bodies().intent_only();   any pass .placed_on_purpose()
// Pass:        Tiers | Neighbours | Senses | Think | Act | Routes | Steer | Avoid | Walk
// Routine:     Routine::new() .then(step) .repeat(n) .until_fails() .forever() .give_up_after(d) .holding_choice();
//              scene.routine(option | NAME, routine);   scene.crossing(LINK_KIND, routine);   scene.at_gate(GATE_KIND, routine);
//              Routine::new().with::<T>() for a routine value;
//              a rule: routines.start(e, option | NAME) [.about(target) | .at(p)] [.with(value)] -> Started | Refused(why),
//              routines.stop(e), routines.of(e) -> key(), step(), about(), value::<T>();   read-only: Routines
//              Events<RoutineEnded { who, routine, ended, step, about, place, spot, held }>
// Step:        go_to(place), use_spot(TAG | Target::chosen() | Place::spot()) [.within(r)] [.near(place)] [.beyond(d)] [.on(owner)] [.owned_by(f)]
//              [.filter(f)] [.kept()],  claim_spot(..) with the same words,  leave_spot(),
//              pick_up(thing), put_down() [.on_spot()], hold(body) [.carried() | .led(Steer)], let_go(), forget_target(),
//              wait(d), act(ACTIVITY | Activity::from(f)), stance(STANCE),
//              gesture(GESTURE), reach(PART, place), face(place), look_at(place), steer(Steer), flee(place), pursue(place), wander(r),
//              follow_field(FIELD), follow_itinerary(), asleep_until(tick_fn), asleep_until_hour(h), noise(n) [.telling_target()],
//              emit(event), emit_with(f), run(f), routine(r), first_of((a, b, ..));
//              each .lasting(d) | .until(f) | .until_hour(h) | .until_beyond(d) | .until_gone(), .give_up_after(d), .alongside(step),
//              .holding_choice(), .exit_with(ACTIVITY, d) [.hurried(ACTIVITY, d)], .on_end(f);   a moving step .pace(PACE) .with(filter)
//              any argument may be ::from(read_only_fn), asked as the step begins: Place, Activity, Wait, Pace, NavFilter, SpotTag, Field
// Place:       a point, an entity, Target::chosen(), Place::spot(), Place::from(f);  an entity, a spot and a known target are followed
// StepView:    me(), about() -> About::Entity | Percept | Spot | Point, place(), spot(), held(), link(), gate() with is_open(),
//              began(), elapsed(), value::<T>()
// StepRun<S>:  everything StepView has, and state: S, since(), value_mut::<T>();
//              steer(Steer), look(LookAt), act(ACTIVITY), stance(STANCE), gesture(GESTURE), reach(PART, place), hold_support(): given back at any ending;
//              send(event), note(percept);   Status::Running | Succeeded | Failed(reason)
// Ended:       Succeeded | Failed(reason) | TimedOut | Interrupted, given to .on_end(f), sent in RoutineEnded and shown in Why
// Reason:      NoWay | NoSpot | SpotLost | Gone | Lost | Taken | Held, or Reason::new("no room") of the game's
// Holds:       of(me) -> Option<Entity>, holder(body);   HoldsMut: hold(me, body) -> bool, carry(me, body), lead(body, Steer), let_go(me);
//              Held { by } on the body;   Events<LetGo>;   SteerAnswer { velocity, facing } on a character a control function moves
// Choice<O>:   Choice::starting(o);  get(), is(o), target() -> Option<Entity>, target_point(), since(), previous(), changed(),
//              hold(o), hold_about(o, target), release(), done(), failed() -> Option<Failure { step, reason }>
// Options<O>:  score(o) [.about(percept | entity | spot) | .at(p)] .by(name, value, curve) .weight(w);   only(o)
// Curve:       linear(), rising(a, b), falling(a, b), bell(mid, width), step(at), each .floor(x)
// Steering:    walker(walk) | flyer(speed) [.run(v)] [.pace(PACE, v)] [.on(AGENT)] [.with(filter)] [.priority(n)], and the flock weights
// Steer:       stop(), seek(p), flee(p), arrive(p).facing(a), pursue(e), evade(e), wander(around, within),
//              follow_route(), follow_field(FIELD), each .with(herd) for a leader or a herd entity to keep with, each .pace(PACE);
//              by_game();   on a course: line(), tuck(e), pass(e, side), cover(e, side), hold_offset(x), each .capped(speed)
// Intent:      velocity, facing: written by the engine for a character with Steer, read by the game's movement rule or by npc::walk;
//              with no Steer, or under a control function, written by that function or a rule for motion matching:
//              Intent::moving(v) .facing(a) .stopping_at(p);   a control function's character with Steer reads SteerAnswer
// Group:       Group::ground(G) | Group::air(G).band(low, high) | Group::course(G).ahead(m).behind(m), each .neighbours(n, r)
// SmartObject: SmartObject::new().spot(Spot::at(x, y, z).facing(a).tag(DRINK) [.holds()]);   level.add_spots(..) -> LevelPiece;   in 2D Spot::at(x, y)
// Spots:       find(at, TAG) [.within(r)] [.on(owner)] [.beyond(d)] [.filter(|owner| ..)] [.held()] -> first(), iter();
//              place(spot), holder(spot), held_by(e), owner(spot), tags(spot)
// SpotsMut:    everything Spots has, and claim(me, spot) -> bool, claim_nearest(me, at, TAG, r) -> Option<SpotRef>,
//              release(me), evict(spot), close(owner), open(owner), close_tagged(owner, TAG), open_tagged(owner, TAG);
//              request(me, spot) inside par_each;  Events<SpotLost>;   level-owned spots are given in the level's own coordinates
// Carries:     of(me) -> Option<Entity>, carrier(thing);   CarriesMut: pick_up(me, thing) -> bool, put_down(me)
// Senses:      Senses::new() .sight(Sight::cone(range, angle) [.follows_look()])
//              .hearing(Hearing::of(KIND) [.thinks_now()] [.wakes() [.for_at_least(d)]])
//              .sense(Sense::of(KIND).within(r).sees(layers).test(read_only_fn -> Option<Num>))
//              .proximity(r) .every(d) .remember(n, d) [.kind(KIND, d)]
// Percepts:    iter(), on(layers), of(e), strongest();  a Percept has about(), who() -> Option<Entity>, at, tick, sense, strength,
//              in_view, in_view_since(), id() -> PerceptId;   percepts.get(id)
// PerceptsMut: note(listener, Percept::of(e).by(SCENT).at(p).strength(s) [.thinks_now()]) -> PerceptId, note(listener, Percept::at(p).by(KIND)),
//              forget(listener, e), forget_kind(listener, KIND): each lands when the rule finishes, and an older note changes nothing
// Noises:      make(Noise::at(p).radius(r).kind(BARK) [.by(e)] [.telling(percept)]);    Visibility(Num) on what is seen
// Tier:        read-only.  KeepAwake(Tier::Reduced) [.until(tick)],  Asleep::until(tick) | Asleep::until_hour(h) | Asleep::until_woken(),
//              Itinerary::through(points).speed(v).wait_at(i, seconds(30)).wait_until(i, tick).wait_until_hour(i, h).looping();
//              Events<Woke>, Events<Dozed>;   Tiers with no .dormant(r) keeps far characters Far, minds and routines running
// Npcs:        wake(e) [.for_at_least(d)],  dormant_within(p, r),  think_now(e)
// Kinds:       typed constants, as a Layer is: ActivityKind, StanceKind, GestureKind, Limb, NoiseKind, SenseKind, SpotTag, Pace::new("amble")
// FlowFields:  scene.flow_field(FlowField::new(TO_HEARTH).over(RAIDER).through(WALLS, 20.0).gates(8.0).goals(hearths));
//              [.cells(1.0)] [.reach(300.0)];   goals: a read-only fn that pushes points;   in 2D a field needs no nav mesh
//              fields.read(TO_HEARTH, me) -> Option<FieldStep { direction, cost, ahead }>;
//              Ahead::Ground | Link { kind } | Obstacle { layer, entity: Option<Entity> } | Gate { gate }
// On a screen: fn overhead(why: Why<Doing>, ..) { why.of(e).lines() };   why.of(e).chosen(), .reason(), .candidates(), .step(), .ended();
//              Whys gives lines() for any character, whatever its enums, a routine with no choice included;
//              in a test: game.why::<Doing>(e), game.tier(e), game.routine(e), game.hold(e, option), game.release(e)
```

What must hold: every pass is deterministic, in the profile's numbers and digested, and runs ahead for no
player, as a crowd does. A think function is told the time since it last ran, in `Since`, and a need written as
a line in time (`needs.thirst_after(since)`) is the same in every tier: the guide teaches that pattern. An event
with an `#[about]` field marks that entity to think at its next pass, wherever in the written order the event
was sent. Variable-length AI data, a path, a list of percepts, an itinerary, is held by the engine and reached
through a component, so [R2](#r2-what-world-state-holds) keeps its rule that a component is plain data.
Every length of time in these words is committed ticks, or a span or an hour of
[the scene's day clock](#game-speed-and-a-day-clock) where the scene has one. Two mistakes are reported at
startup, each a warning that names its subject: an event a step or the act pass sends that no rule placed
after `npc::act` reads, which would vanish, and a prefab with a `Choice<O>` that no think function scores.
A person who takes control of a character with a `Choice` holds that choice and ends its routine, and
the character thinks again when the person lets go.

### Advice from outside the tick

*After the first release, when the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). Built in
WP40. Extension points 6, 1, 5 and 8. The engine ships no model, weights or service client, and a hosted model
is spending, which is the owner's.*

**The engine's position on language-model characters.** A language model is slow, costs something for every
answer, and gives a different answer on each machine and each run. A rule is none of those. So a model never
runs in a tick and never writes the world. What it says is **advice**: a typed message that enters the world
as input at a tick, exactly as a player's command does. The third sentence of
[the model](#the-game-at-a-glance) already covers it: everything that changes the world comes in as input at
a tick. The character's own scored choice stays in charge and is deterministic. It weighs the advice, so a
character with a slow, absent or foolish adviser still behaves, by its own scores. Shipped games split it the
same way: the model deliberates and a gameplay layer acts at once without waiting for it.

An **adviser** is anything slow outside the tick: a language model on this machine, a hosted one, a planner on
another thread, a person at a director's console. The same four steps serve them all.

1. **A rule asks.** `asks.ask(who, brief)` opens an ask about a character with a brief, a plain data type of
   the game's that says what the adviser needs to know. `asks.ask_world(brief)` opens one about no character,
   for a director or a storyteller. An open ask is world state: who, the brief, the tick
   and the tick it lapses at. A game sets how many may be open, and an ask past that is refused to the rule.
2. **One machine answers.** The game's adviser is given the brief outside the tick, on the host of a match
   and on this machine in a game played alone, and takes as long as it takes. No other machine calls it.
3. **The answer is admitted as input.** It is a value of the game's own advice type, bounded plain data. It
   enters at a tick as [a command](#6-commands-offers-and-requests) does, and every machine admits the same.
   A recording holds it, so a replay, a rewind and a test never call the adviser. An answer for an ask that
   has lapsed or closed is dropped at admission, on every machine alike.
4. **A rule reads it once**, with `Advised<B>` for the brief type `B`, and does what a rule could always do:
   writes a component a consideration reads, holds a choice, starts a routine, or keeps a line for a screen to
   show. The read gives the answer with who it was about, if anyone, and the brief that was asked, which the
   open ask held, so a rule need not keep its own copy of what it asked.

```rust
#[derive(Brief)] #[advice(Said)]                                                             // a brief names the advice it asks for
pub struct Gossip { name: Text<32>, mood: Mood, saw: List<Text<32>, 6> }                     // what the adviser is told
#[derive(Advice)] pub enum Said { Line(Text<160>), Lean(Day), Errand(Day, Entity) }          // what it may answer

Game::new("Mill Town").adviser(Adviser::of(town_model()).answers_within(seconds(8)).open_at_most(4))

fn townsfolk_ask(mut asks: Asks<Gossip>, folk: Query<(Entity, &Name, &Mood, &Percepts), With<Chatty>>, players: Players) { .. }
fn townsfolk_heed(mut advised: Advised<Gossip>, mut folk: Query<(&mut Leaning, &mut Speech)>, mut routines: Routines) {
    for (who, _brief, said) in advised.read() {                          // once, on every machine, in the tick it was admitted
        let Some(who) = who else { continue };                           // None for an ask about the world
        let Ok((mut leaning, mut speech)) = folk.get_mut(who) else { continue };
        match said {
            Said::Line(text) => speech.say(text),                        // a screen shows it
            Said::Lean(day) => leaning.toward(day, seconds(30)),         // a consideration reads it: the choice still decides
            Said::Errand(day, about) => { routines.start(who, day).about(about); }
        }
    }
}
// in the think function:   options.score(Day::Gossip).by("advised", leaning.weight(Day::Gossip), Curve::linear());
// outside the tick, on one machine:
impl Advise<Gossip, Said> for TownModel { async fn advise(&self, brief: Gossip) -> Option<Said> { .. } }
// Said::schema() gives the advice type as a JSON schema, so a model's structured output is held to it
// in a test:   game.advise(baker, Said::Lean(Day::Gossip));   game.advise_world(Raid::Heavy);   with no adviser the game still plays
```

What must hold:

- **No model in a tick.** `Advise` is implemented outside the `rules` module, and
  [the check](#8-numbers) already refuses a path from a rule to it. A control function cannot take
  `Advised<T>`, so nothing run ahead reads advice.
- **Agreement.** Advice is admitted input, so it is in the recording, in a joiner's baseline through the
  world state it changed, and the same on every machine. The host steps confirmed ticks only, so an ask it
  answers is never taken back by a correction.
- **A lapse is ordinary.** An ask closes at its lapse tick on every machine, and the rule that asked reads
  `Events<Lapsed<B>>`, which gives who the ask was about and its brief.
- **An answer names only what it was shown.** An `Entity` in advice must be one its brief held. An answer
  that names any other is dropped at admission, on every machine alike, so a model cannot send a character
  after something it invented. A `Text<N>` longer than `N` does not parse and is dropped outside the tick. The guide teaches the pattern: write the character so that it is whole without advice,
  then let advice lean it.
- **Bounded.** Advice and briefs are plain data with `Text<N>` and `List<T, N>`, as all world state is. What
  the model returned that does not parse as the advice type is dropped outside the tick and counted.
- **What the game owns.** The prompt, the model, where it runs, what it may say and what it costs. `thrum`
  gains a trait, two rule parameters, one line of a game and a kind of input.

**Named expansion points**, none planned: a kit example with a small model run on the player's machine, whose
weights' licence is checked when one is chosen; a hosted adviser, which is spending; streamed advice, such as
a line that arrives a word at a time, as several admitted pieces of one ask; advice shown on the dev link's
page beside `Why`; and a learned policy evaluated outside the tick, which is an adviser like any other.

### Driven characters and moves resolved together

*After the first release, for the racer, when the owner approves
[track 10](../ARCHITECTURE.md#track-10-game-ai). Built in WP38, which needs SIM-3D's guided move. Extension
points 5 and 1.*

A world keeps its four seats, and a seat is a person's or a stand-in's. An AI rival is not a seat. It is a
**driven character**: an entity that holds an action map in `Driven<A>`, which a rule writes, and that the
players' own control function moves at the same line, after the players' characters, in entity order. So a
rival can do only what a stick can, a grid has as many craft as the game spawns, and a rival costs the network
nothing, because every machine works out its input from the same world. It is confirmed state and no machine
runs it ahead.

- **A person takes over a driven character** with `possess`, which already gives a player an entity that is
  nobody's character. A scene's spawn function may answer with `Spawn::take(entity)`, so a friend who joins
  mid-race takes the craft in third place and not a fresh one on the grid.
- **A move resolved together.** Where characters must be moved as one resolution, as craft on a course are, the
  control line says `.moved_together(..)`. The control function then returns a request and writes no pose, and
  the line resolves every request, the players' and the driven characters', in one step. A machine running its
  own character ahead resolves it against the others where they were last confirmed.
- **A person in the seat, and out of it.** When a person takes a driven character that has a `Choice`, the
  choice is held, its routine ends as interrupted and gives back what it set, and `Driven<A>` is no longer
  read for it: the seat's input moves it. `Why` says a person holds it. When the person lets go, the hold
  ends and the character thinks at its next pass. `.when_away(Away::Driven)` uses that for a person who
  drops: their character stays and its own mind drives it, where `Away::Bot` would give the seat's input to a
  bot rule. So a rival's rules are written once.
- **A rival on a course writes what it wants and the engine makes it safe.** A scene declares
  `Group::course(G)`, whose members' neighbours are gathered along the course. Before the think function runs
  the engine writes each member's `CourseView`: who is ahead and behind with gap, offset, closing speed and
  side, and the room to the left and right. A step or a rule then sets a course want on `Steer`: `line()`,
  `tuck(e)`, `pass(e, side)`, `cover(e, side)` or `hold_offset(x)`, each `.capped(speed)`. With `npc::steer`
  the engine turns it into a `CourseAnswer { speed, offset }` that stays in the corridor, never crosses a
  nose and waits where there is no room, and the rule that writes `Driven<A>` turns the answer into stick and
  throttle. The engine never decides to pass. With a course group in the scene `npc::standard()` holds the two
  course passes, `Pass::CourseView` after the neighbours and `Pass::Course` with steer.
- **What the game gives the course goes in before the answer is made safe.** `Group::course(G).line(f)` names
  the racing line: a read-only function from the course's content to the offset and speed at each distance.
  `CourseTrim { pace, bias }` on a craft is a rule's to write: `pace` scales the line's speed, up for catch-up
  and down for a rookie, and `bias` moves the line sideways so rivals do not drive as a train. Both pass
  through the same safety as the want. Each neighbour in `CourseView` has its own `room`, left and right,
  which is what a pass is judged on, and the answer's speed already brakes for the bend ahead.
- **The guided move's places have names**: `CoursePlace { along, offset }` on every craft, `course.put(e,
  along, offset)` to set a wrecked craft back on the course, `place.crossed_seam()` for a lap, and
  `Events<Impact>` with what was struck and the normal in the course's frame.
- **A person who leaves may leave the craft behind.** `.when_leaving(Leave::Driven)` keeps a leaver's
  character in the world as a driven character with its own mind, choice and percepts, as `Away::Driven` does
  for one who is only away. The default still despawns it.

```rust
scene.players().spawn(grid_place).control(fly).also_drives::<Rival>()
     .moved_together(Guided::on_course().against(CRAFT));
scene.group(Group::course(FIELD).ahead(400.0).behind(120.0).neighbours(6).line(racing_line));
fn catch_up(mut rivals: Query<(&CoursePlace, &mut CourseTrim), With<Rival>>, leader: Res<Leader>) { .. }   // pace up behind, down in front
fn rival_thinks(view: &CourseView, energy: &Energy, options: &mut Options<Tactic>) {
    if let Some(ahead) = view.ahead() {                                    // one candidate for each craft worth passing
        options.score(Tactic::Overtake).about(ahead.who).by("closing", ahead.closing, Curve::rising(0.0, 12.0));
    }
}
fn rivals_drive(mut rivals: Query<(&CourseAnswer, &mut Driven<Fly>), With<Rival>>) { .. }   // the answer to stick and throttle
```

### Solid entities

*After the first release, when the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). Built in WP37.
Extension points 5 and 1.*

A wall a player builds, a door, a barricade and a tree that can be felled are each one thing with health, a
look and an owner, and each must also stop a body, a ray and a path. A collider that is `.solid()` joins the
level's fixed collision on its layer while its entity stands: the SDK adds the piece when the entity is spawned
or enabled and takes it away when it is despawned or disabled. The entity is the one authority and the piece
follows it.

```rust
.prefab(PALISADE, (Structure { health: 120 }, Collider2d::rect(1.0, 1.0).on(WALLS).solid(), Sprite::new(art::PALISADE)))
for hit in moved.contacts() { if let Some(wall) = hit.entity { .. } }       // a move that meets it says which entity
```

What must hold: colliders still detect and never push, because it is the level's piece that blocks. `Hit::entity`
is `Some` for a solid entity's piece. Navigation and a flow field follow it as they follow any change to the
level. A save that keeps the entity brings its piece back with it, so nothing is rebuilt by hand after a
restore. A solid entity that moves has its piece taken out and put back, so `.solid()` is for things that stand.

**A door is one solid entity that is also its nav gate.** `.solid().gate(Gate::of(KIND))` makes the collider
the leaf and puts a [nav gate](#navigation-and-path-queries) across its box. `Gate` is a component on the
entity, and it is the door's whole state: open or shut, and its lock.

```rust
.prefab(DOOR, (Door, Sprite::new(art::DOOR),                                // in 3D: Collider3d::cuboid(1.0, 2.1, 0.1)
    Collider2d::rect(1.0, 1.0).on(WALLS).solid().gate(Gate::of(HOUSE_DOOR).locked(HOUSE_KEY).shuts_after(seconds(2)))))
fn lock_up(mut doors: Query<&mut Gate, With<Shopfront>>) { for mut gate in &mut doors { gate.shut(); gate.lock(SHOP_KEY); } }
fn doors_swing(doors: Query<(&Gate, &mut Swing), Changed<Gate>>) { .. }     // how it looks as it opens is the game's
```

What must hold: while the gate is shut the piece is in the level's collision on its layer, so it stops a body,
a ray and a thrown bottle, and while it is open the piece is out. Navigation rebuilds no tile for either, and
a flow field counts the door once, as a gate. A route's `Next::Gate`, `Events<GateOpened>` and
`Events<GateShut>` name the entity. The default opening for a character on a routine sets `Gate` open, so a
door works with no rule of the game's, and `.shuts_after(d)` shuts it once nobody has stood in its doorway
for that long, so a house does not stand open after its owner's first walk through. A save that keeps the
entity keeps the door, its state and its lock, and there is no gate identity to remap.

### Game speed and a day clock

*After the first release, when the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). Built in
WP44. Extension points 5, 6 and 1. Three of the six games of the third round needed one or both, and neither
can be added from outside the SDK.*

**Game speed.** A colony, a town and a management game are played at 1x, 2x and 3x. A game cannot do that
itself: a longer `dt` changes every rule's arithmetic and every digest. Speed is how many ticks are committed
for each tick's length of real time, and nothing else.

- `Game::speeds([1, 2, 3])` names the speeds a game offers. The speed is world state, a change of it is input
  admitted at a tick, and a frame function asks with `request.speed(n)`, as it asks for a pause.
- **Every tick is an ordinary tick.** `Tick::dt()` never changes, so no rule, routine, timer or digest knows
  the speed. A recording replays at any speed, and a test steps ticks as it always did.
- A machine that cannot keep up commits the ticks it can, and `Frame::speed_achieved()` lets a screen say so.
  It never stretches a tick.
- **A match stays at 1.** The cadence of a match's ticks is SESSION's, and a speed every player shares is a
  named expansion that needs it.

**A day clock.** A game whose characters live by the hour gives its scene a time of day:
`scene.day(DayClock::lasting(seconds(570)).starting_at(hour(6)))`.

- **It is world state with a rate**: the day's number and the time within it, moved on in each tick that is
  not paused. A rule reads `Day`: `day.hour()`, `day.number()`, `day.is_between(hour(22), hour(6))`. A rule
  changes how long a day lasts with `DayMut::set_length(..)`, and a day's length may come from a setting.
- **`hours(2)` and `minutes(15)` are spans of the day**, taken wherever the character words take a length and
  turned into ticks at the day's rate when the step begins.
- **An hour is a moment**, compared with the clock each time it is read: `.until_hour(hour(15))` on a step,
  `Step::asleep_until_hour(..)`, `Asleep::until_hour(..)` and `Itinerary::..wait_until_hour(i, ..)`. So a
  change to the day's length moves every one of them and breaks none.
- A frame function reads `Day` at the presentation fraction, for the Sun. A test says
  `game.step_until_hour(hour(9))`.
- A scene with no `scene.day(..)` pays nothing, and every length is ticks, as before.

```rust
Game::new("Hearthwatch").speeds([1, 2, 3])
scene.day(DayClock::lasting(seconds(480)).starting_at(hour(6)));
fn speed_keys(input: MyInput<Menu>, mut request: Request) { if input.faster.pressed { request.speed(3); } }   // a frame function
fn horn_at_dusk(day: Day, mut noises: Noises, hearth: Query<&Transform2d, With<Hearth>>) { if day.reached(hour(20)) { .. } }
```

**Named expansion points**, none planned: a shared speed in a match; a skip ahead, which advances the clock
and every Dormant itinerary by a span at once; and a calendar of weeks and seasons over the day's number,
which is a game's own arithmetic until two games want the same one.

### 3D level building and texturing

*After the first release. Extension points 5 and 7. What is solid, and a terrain drawn from the source it is
stood on, are in the first release with [3D space](#3d-space-and-a-kinematic-character); this entry is the
dressing.*

More words on the lines a 3D scene already has. What is solid is in the level's recipe and belongs to the
rules. How the ground is dressed belongs to the screen, and scatter has no collision and no identity.

```rust
scene.ground(Ground::dressing()                       // over whatever terrain the level loaded
    .layer(art::materials::GRASS)
    .layer(art::materials::SCREE).steeper_than(Angle::degrees(35.0))
    .scatter(art::meshes::TUFT, 0.4));
scene.place(Model::new(art::meshes::CAIRN)).on_ground(40.0, -12.0).solid(SOLID);     // its triangles collide
scene.place(Model::cuboid(6.0, 3.0, 0.5).material(stone)).at(10.0, 1.5, 4.0).solid(SOLID);
```

### Smaller entries

Each plugs in at the extension point named, with the code it allows and what must hold.

| Entry | When | Point | The game code it allows | What must hold |
|---|---|---|---|---|
| **A host with no window** | **In the first release** (O8, question 7), built in WP5 | 8 | `cargo play --host --port 7777`, which prints the ticket to join by | No line of the game changes. It is `thrum` with its default features off. What a host's screen may do (a scene request, a shared setting, the lobby's panel, *Start* and *Continue*) falls to the lowest seat. [Its save is read by its own process before the first tick and held in the world](#11-multiplayer-an-opt-in-over-input-only-networking), so *Continue* needs no file on any player's machine |
| **Text in the world** | Planned on 20 December 2026 as [`GAME-UI` WP9](../GAME-UI/DESIGN.md#text-in-the-world-wp9) | 2 | `draw.text(hit.at, hit.damage).color(Color::GOLD).rising(1.5).lasting(seconds(0.6))` | Drawn as sprites in one batch, so sixty damage numbers are not sixty interface nodes. Played out by the SDK, as a burst is |
| **Two views of one component in one rule** | After the first release | 1 | `fn revive(mut wardens: Views<(Query<&Vitals>, Query<&mut Vitals>)>)`, then `wardens.first()` and `wardens.second()` | It lends one at a time, so the access check has nothing to refuse. `Query::pair_mut` gives two entities of one query already. Until then anything more is two passes over one query with a local `List` between them |
| **A tile with a shape smaller than its cell** | After the first release | 5 | `Tileset::new(art::TILES).solid('^', SPIKES).shaped(TileShape::rect(1.0, 0.4).at_bottom()).solid('/', TERRAIN).shaped(TileShape::slope(Side::Right))` | The shape is said on the glyph's own line of the scene's `Tileset`, after `.solid` or `.one_way`, beside its layer: it is what the glyph means, so it is part of the rule-set identity and never the sheet's, and `.drawn_with` changes no collision. It is built into the level's fixed collision from the recipe with every other tile. So `Level2d::move_shape`, `ray`, `touching` and `solid_at`, and a space's rays, sweeps and moves, meet the shape with no new call, and a match runs it ahead. A glyph with no `.shaped` fills its cell, as today |
| **A mode beside a scene's phase** | In the core already, with no new name | — | `scene.rules(get_up.when(fallen))`, with the mode an enum in a resource, or in a component where each character has its own, beside its `Timer` | A scene keeps one phase machine ([section 4](#4-scenes-phases-time-and-pause)), so the tick's one transition and `Tick::in_phase()` keep one meaning. A second machine in a scene is not offered: it would need a rule for which request stands that the core does not have |
| **Lobby choices for every player** | After the first release | 5 | `Lobby::standard().player_panel(pick_calling).starts_with(night_from)`, with `fn pick_calling(ui: &mut Ui, mine: &mut Calling, ..)`, taking any read-only frame parameter after the two as the host's panel does, and `fn night_from(&Setup, &PerPlayer<Calling>) -> Night` | A player's choice is world state, changed by their own command, and stays a game resource, `PerPlayer<Calling>`, as the host's setup does, so a later scene and a late joiner's spawn function read it. A test sets one with `peer(p).set_choice(value)` |
| **A lobby with the game's own rules and frame functions** | Its screen (frame functions, backdrop, camera) planned on 20 December 2026 as [WP116](#a-game-dresses-the-standard-lobby-wp116); its rules after the first release | 5 | `Game::scene(camp)`, with `fn camp(scene: &mut Scene<Lobby>)`, which adds `scene.rules(buy_boon)` and `scene.each_frame(shop)` | The lobby is an ordinary scene, so a function may describe it further. Its rules run after the lobby's own, in the order written. The standard screen keeps the centre, and the game's frame functions take the other places. Until then a game that wants a shop in its lobby builds its own with `Session` |
| **A character's own children in its control function** | After the first release, with depth 2 | 5, 1 | `scene.players().spawn(hero).control(roam).predicts_children()`, and in `roam` a `Query` asked `under(me)` | The character's children and parts join the set its player's machine runs ahead, bounded and compared whole as [depth 2](#predicted-projectiles-and-contact)'s is, and a query `under` the character moves up to the table's first row. Until then a control function that must know what its character carries reads a component a rule keeps on the character |
| **Events from inside `par_each`** | After the first release | 1 | `foes.par_each_emit(&mut tells, \|(foe, at), out\| if foe.winds_up() { out.send(WoundUp { at: at.position }) })` | Each worker keeps its own events and they are joined in the query's order, so the result is the serial loop's. Until then the loop writes a component and a later rule sends the event |
| **A timeline inside a phase** | After the first release | 5 | `scene.phase(Stage::Night).at(seconds(90), ring_of_shades).at(seconds(300), call_the_bell)` | Each runs once, in the block's place in the written order, and a phase resumed past one does not run it again. A timeline from a content file stays a rule with a cursor |
| **Space queries from a frame function** | After the first release | 2 | `fn prompt(me: Me, space: Space3d, mut ui: Ui)` | It answers from the newer published tick and costs each screen an index. Until then a rule writes what a screen needs, such as a `Focus` component |
| **Rigid bodies** | In 2D: in the first release by the owner's decision of 20 December 2026 (O14), built as [`SIM-2D` WP13](../SIM-2D/DESIGN.md#through-the-sdk-wp13). [Its entry](#rigid-bodies-in-2d) holds the names, settled on 20 December 2026 from what `SIM-2D` WP10's two trial games found. In 3D: in by the owner's decision of 20 December 2026 (O15), built by `DYNAMICS-3D`, whose WP2 tries the calls before [the entry](#rigid-bodies-in-3d-and-what-they-drive) fixes them | 1, 5 | `scene.rules((pull_to_wells, physics::step, shatter))`, `Body2d::dynamic().density(2)` and `Events<Contact2d>` | The step is a rule the game places in its written order. Colliders stay detect-only on an entity with no body. In a match bodies are confirmed state, as a crowd is |
| **Data packs** | The year-one commitment (D4) | 5, 7 | `Game::new("Swarm").packs("packs")`, and in a rule `entities.spawn(kind.base.with(Health(kind.health)).at_point(p))` | A pack adds records without a recompile, and declares no prefab name: every name is still made in a `prefabs!` block. A new kind of enemy is a record that names a declared prefab as its base with the values that differ, which the game's rule applies as it spawns. The IDs and prefabs a pack names are checked as it is loaded, and the packs are part of the rule-set identity. New mechanics stay Rust |
| **Water, clouds and weather** | When `WATERS` and `CLOUDS` are built | 5, 1 | `scene.water(Water::sea())`, and in a rule `level.water_height(x, z, tick)` | What one screen shows of it is `Screen<T>`. Where play depends on it, a rule asks the level |
| **Host migration** | After the first release. Needs `SESSION` | 5 | `Multiplayer::players(1..=4).host_migration(true)` | Every machine already holds the whole world and steps it from input, so another takes over as host at a tick. No rule changes |
| **A save that keeps who was chasing whom** | After the first release, with [track 10](../ARCHITECTURE.md#track-10-game-ai). Built in WP39 | 7, 1 | `Kept<(Hind, Transform3d, InHerd, AiState)>`, and nothing more at `entities.respawn(save)` | `respawn` gives every kept entity a new `Entity`. An `Entity` held in a kept component, a resource of the save or the engine's AI state is changed to the new one where the save keeps the entity it named, and to none where it does not. `AiState` is what the engine holds for a character: its choice, its routine's cursor with the spot and the carried thing the routine holds, its overlay, its percepts, claims, route goal, who moves it, tier, think number and place on its itinerary. So a restored deer is on the step it was on, with its routine value and any body it holds. A claim on a spot whose owner the save does not keep is dropped, so no restored guard holds a bell rope nobody can release. An `Entity` that names something the level built, a house or a shop, is changed to the one the level rebuilt, by its place in the level's recipe, so no game keeps a map of its own for that |
| **A random draw for one entity in any rule** | After the first release, with [track 10](../ARCHITECTURE.md#track-10-game-ai). Built in WP36 | 1 | `random.for_entity(guard).chance(0.2)`, and `random.for_entity(rival).keyed(bend).chance(0.1)` | Keyed by the entity as well as the function and the tick, as it already is inside `par_each`. So one guard's glance does not depend on the guards before it in the loop, and adding a townsperson changes nobody else's morning. `.keyed(key)` takes the place of the tick, so the draw is the same on every tick for as long as the key is: this rival misjudges this bend, and does not shimmer |
| **Shader hooks** | Built in WP90 (2D) and WP4 (3D) (O13) | 5, 7 | `pub const TINT: ShaderAsset = ShaderAsset::new("tint");` and `scene.shader(art::TINT)` | Optional game-authored WGSL function (`shade_sprite` in 2D under [ruling 19](../ARCHITECTURE.md#seam-rulings-for-track-8) in WP90; `cooked_surface` in 3D over `COOKED-DRAW`'s `MaterialReload` when 3D scenes land in WP4). Checked by `naga` in `thrum check`, replaced at a frame boundary over the dev link with zero Rust compile, and presentation-only: tick count and world digest never depend on it |
| **Tracing one input** | Built in WP91 and WP92, extended to 3D in WP4 and WP16 (O13) | 8 | `thrum trace run.thrum-rec --tick 42 [--input key:Space] [--pictures out/]` and `thrum mcp`'s `trace_input` | Replays any D1 recording uninstrumented to `T - 1` and instruments tick `T` alone, reporting UI routing, rules and `dev_read` world diffs, and semantic plus optional T2 pixel diffs with zero idle cost in normal play and bit-identical tick digests |

## What the first outside game asked for

2 December 2026. The swarm-survival game is being built in its own repository, by its own session, as an
outside user of this SDK (O1). It read the engine at `6231b5423` from the README, the user guides, the
examples and the crate's API alone, and sent back nine requirements, most important first, in its
`ENGINE-FEEDBACK.md` at its commit `78d7bf6`. O9 makes each a requirement on Thrum and O10 sets the bar. This
section is how each is met. Every part of it adds names at [an extension point](#the-extension-map), most of
them at point 8, a command of the tool, and changes no name or invariant of [the core](#the-core).

What the game needs, in its words:

| | The need | How much it blocks the game |
|---|---|---|
| R1 | "a game adds one dependency, `thrum`, from crates.io with semantic versions, and switches on what it needs with features (`play`, `net`, `ui`, `audio`, …). Multiplayer, menus and sound are reached through the `thrum` API … not by wiring lower-level crates together by hand" | High: co-op, the status display, menus and sound wait on it |
| R2 | "an installable tool (`cargo install thrum-cli`, or a `cargo thrum` subcommand)" that does `thrum new <name> --template` for a top-down game, a platformer and others, `thrum run` for the Mac, the web and iOS ("build, cook assets, launch, with asset and code hot reload"), `thrum export` ("an app bundle, a static website and an Xcode project"), `thrum serve` and `thrum check` | High for art: an outside game cannot cook a sheet, write its catalog or build for Chrome |
| R3 | "a getting-started book (install, new project, first sprite, first rule, run on each platform, add multiplayer, ship), API documentation on docs.rs, and examples playable in the browser" | Medium |
| R4 | "co-op for two to four players across the Mac, Chrome and the iOS simulator in one match, through real delay and loss, enabled from the SDK … join by invite code and rejoin after a drop" | High for co-op |
| R5 | "an entity inspector, a frame profiler … live tweaking of game settings and a network-conditions panel (delay, jitter, loss), available to any SDK game with a key press" | Medium |
| R6 | "`thrum serve` packages the game's headless host as a container or binary for a cloud service … with a small lobby that hands out invite codes and starts a host per match near the players, and certificate handling for Chrome's WebTransport; plus the static web export" | High for hosted co-op |
| R7 | "documentation written for agents (`llms.txt`), and a tool connection (MCP) that lets an agent inspect and drive a running game: read entities and state, step time, inject input, capture frames" | Low for the game, high for how it is built |
| R8 | "gamepad support and a touch stick as part of the SDK's input actions" | Low |
| R9 | "layered music (calm, hunt, horde, boss) that the game crossfades by intensity from its rules, and audio assets cooked and hot reloaded like sprite sheets" | Medium |

Where each is answered. A module that already owns a thing answers for it, and one module is new:

| | Answered by | In |
|---|---|---|
| R1 | [One crate, with versions and features](#one-crate-with-versions-and-features). Menus, multiplayer and sound through `thrum` are sections 6, 9 and 11 and [the audio entry](#audio), as approved | WP24; WP6, WP5 and WP18 |
| R2 | [The tool](#the-tool), [code that reloads](#code-that-reloads) and [export](#export) | WP23, WP30 and WP27; `thrum serve` in WP5 |
| R3 | [The book](#the-book) | Each work package's own chapter from WP23, then WP25 and WP8 |
| R4 | Section 11, as approved, and [hosted play and invite codes](#hosted-play-and-invite-codes) | WP5, WP7 and WP26 |
| R5 | [The dev link](#the-dev-link) and [the tools page](#the-tools-page) | WP28 and WP29 for a game played alone; WP31 in a match |
| R6 | [`MATCH-HOSTING`](../MATCH-HOSTING/DESIGN.md), a new module, with `thrum serve` and [`thrum export --server`](#export) here | `MATCH-HOSTING`; WP5 and WP27 |
| R7 | [An agent's connection](#an-agents-connection), and the book's `llms.txt` | WP32 and WP25 |
| R8 | [Gamepads](#gamepads), as approved, and [the touch bindings](#touch-on-a-screen) | WP15 and WP7 |
| R9 | [`AUDIO`'s music in layers](../AUDIO/DESIGN.md#13-music-in-layers), and [layers and saved sounds](#layers-and-saved-sounds) here | `AUDIO` WP5; WP18 |

**The order follows the game** (O12). Its next milestone is a working game for one player, on the Mac and
in Chrome, and it needs nothing of a match and nothing of 3D. The [work-package table](#the-work-packages)
gives the current build order and dependencies, including the foundations the racer will reuse. **Until WP24 a game names
`thrum` by the repository and a revision**, with the two patch lines its template writes, as the game does
today. **A guide that stands on its own arrives with each thing a maker works**: WP23, WP6 and WP29 each
write the chapter for what they build, as WP32 does after them, and [the book's](#the-book) rule against
links into the engine's
internals holds from the first chapter. **A game moves forward by pinning a later revision**: every work
package from WP23 that changes what a game can use says so in `thrum`'s changelog, under what a game can now
use and what it must change.

### One crate, with versions and features

*Built in WP24. Extension point 5, for the features. Publishing is the owner's step and is not planned.*

- **One line.** A game's manifest names one engine package and nothing else of the engine's. In code the
  crate is `thrum` whatever the package is called, so no line of a game changes when it is published.
- **The package's name on crates.io is not ours to assume.** `thrum` there is another project's crate, a
  terminal mail client. So the library is named `thrum` and the package's name is one setting in one manifest,
  `thrum-engine` until the owner says otherwise, with the tool as `thrum-cli`, which is free, and its binary
  as `thrum`. A game then writes `thrum-engine = "0.3"` and `use thrum::prelude::*`.
- **Features say what a game links, never what it may write.** Each arrives with the work package that
  builds what it guards, with its row of the closure guard:

  | Feature | In the default | Adds | Arrives with |
  |---|---|---|---|
  | `play` | Yes | `run()`: the window or the page, the renderer and local input | WP3, as built |
  | `ui` | Yes | The interface drawn and worked on a screen. `Ui` and `TestScreen` need no feature | WP6 |
  | `sound` | Yes | The mix and each target's sound output. `Audio`, `Sound`, `Music` and what a test reads need no feature | WP18 |
  | `multiplayer` | No | The match and the lobby. The only way a network crate enters a game | WP5 |
  | `dev` | No | [The dev link](#the-dev-link). The tool turns it on for a game that `thrum run` or `thrum mcp` starts, and nothing else does | WP28 |
  | `pinned-metal` | No | The Mac's cooked Metal libraries and pipeline archive, which need the pinned backend below | WP24 |

  With the default features off a game still builds everything it writes, as
  [section 1](#1-a-game-one-crate-one-package-one-value) says, and its closure holds no renderer, window,
  GPU, sound, interface, network or platform crate. A host with no window is that with `multiplayer`.
- **The engine's crates are published as parts, not as APIs.** Cargo needs every crate `thrum` is built from
  to be on the registry, so each is published with it, and each one's front page says it is a part of `thrum`
  with no promise of its own. They carry one version, and each names the others at exactly that version, so a
  game can never build a mix. Nothing else of the workspace is published: no test support, fixture, example
  or model crate that `thrum` and the tool do not link.
- **Versions.** `thrum` and the tool keep semantic versions, and before 1.0 the minor number is the breaking
  one. A change breaks when a game's code stops compiling, or a cooked store, a save, a recording or a match
  made by the version before is refused. The changelog, beside the crate, has an entry for every version and
  an unreleased part that each work package adds to. The workspace's version moves only at a release, because
  the root manifest selects every test in a merge's check.
- **An outside dependency of a published crate is a range**, with its floor at the version the engine's
  lockfile holds, so a game that also uses `serde` or `smallvec` resolves. The lockfile and the registry in
  `.config/architecture.toml` keep the exact versions the engine is built and tested with
  ([ruling 11](../ARCHITECTURE.md#seam-rulings-for-track-8)). The wgpu crates stay exact.
- **A game needs no `[patch]`.** The engine builds today against copies of two of wgpu's crates, with three
  patches between them, chosen by a `[patch]` in the workspace's manifest, and Cargo applies a patch only
  from the manifest being built, never from a dependency. So `thrum` builds and runs on the released wgpu crates: on the Mac it
  then translates its shaders when it starts, as the release does, and uses no cooked Metal library and no
  pipeline archive. That is the portable path
  [the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md) asks every accelerated path
  to have. The pinned backend is an opt-in a game carries in its own manifest: the feature `pinned-metal` and
  two `[patch]` lines that name the copies in Thrum's repository, which every template writes, so a game
  made by `thrum new` gets the Mac's native paths from its first run. **The pin is the Mac's alone, and
  no other target asks for it.** `thrum run --web` and the web export build the game with the one engine
  line and no `[patch]` on the released crates, and build the game as the template wrote it too, where
  the feature and the two lines are present and change nothing the browser runs. Neither command reads the
  feature or the patch as a thing it needs. `thrum check` says which backend a build resolved, and refuses the feature without the
  patch with the two lines to add. With the pin, nothing the engine draws changes
  ([ruling 10](../ARCHITECTURE.md#seam-rulings-for-track-8)). **What a build resolved is not what a game
  selected**, so the proof of the opt-in reads the running game: its capability record admits
  `metal-shader-passthrough` and `metal-pipeline-archive` with the pin, and neither without it.
- **The packaged crates are what is proved.** Each published crate is packaged, and a game is built and run
  from the packaged files through a registry on this Mac, with no patch, and with no path and no git
  source among the packages it depends on. The game is itself a folder on the disk, which Cargo's
  metadata gives as the graph's one local package with no source, so the rule is about everything
  beneath it. That
  finds a file read from outside its package, a path into the checkout and a manifest Cargo would refuse,
  before the owner publishes. **The tool that makes that game is installed from the same registry**, so the
  engine line its template writes is proved to resolve to the packaged release, and the two commands of a
  first run, `thrum new` and `thrum run`, are proved as a maker will type them. **Each target is proved
  both ways**: the Mac window and the Chrome page each run that game as the template wrote it and again
  with the manifest cut down to the one engine line, so the promise of one registry dependency is held
  on every target a first game runs on and not on the Mac alone.
- **docs.rs.** `thrum`'s reference builds as docs.rs builds it, for the Mac and for the browser, with every
  feature's items marked by the feature that brings them.

```toml
[dependencies]
thrum-engine = { version = "0.3", features = ["multiplayer"] }
```

### The tool

*Built in WP23, and each later command with its work package. Extension point 8.*

One program, `thrum`, is how a game is made, run, checked, shipped and hosted. It is what Bevy's CLI and
Flutter's are to their users: installed once with `cargo install`, and the same on every game.

| Command | What it does | From |
|---|---|---|
| `thrum new <folder> [--template <name>]` | Writes a game that builds, runs, tests and passes its check as written | WP23 |
| `thrum run`, with `--mac`, `--web` or `--ios` | Cooks and watches `assets/`, writes the asset catalog, checks the rules, builds, and opens the Mac window, the Chrome page or the simulator. With no target named it is `--mac`. A saved asset is redrawn in the running game, and a saved source file rebuilds and restarts it | WP23; `--ios` in WP7 |
| `thrum run --scene <name>`, `--record <file>`, `--replay <file>` | [Section 14](#14-running-a-game-documentation-and-templates)'s, unchanged | WP23; WP13 |
| `thrum check [--message-format=json]` | The rules check and every startup check, with no window | WP23 |
| `thrum shot <file>` | A picture, with no screen | WP23 |
| `thrum serve [--port <n>]` | Hosts a match with no window | WP5 |
| `thrum export`, with `--mac`, `--web`, `--ios` or `--server` | [Export](#export) | WP27 |
| `thrum tools`, `thrum mcp` | [The tools page](#the-tools-page) and [an agent's connection](#an-agents-connection) | WP29; WP32; `reload` in WP90; `trace_input` in WP92 |
| `thrum trace <recording> --tick <n> [--input <spec>] [--pictures <dir>] [--web]` | [Tracing one input through a replay](#tracing-one-input-through-a-replay-wp91-and-wp92) | WP92 |

- **It needs no engine checkout and no Python.** Today `cargo play` is an alias that runs a script inside an
  engine checkout, which a game in its own repository does not have. The tool is a crate of the workspace
  with one binary. It links the cooker, builds the game with the game's own Cargo, and finds the engine a
  game uses from Cargo's resolved graph.
- **One implementation.** `cargo play` in the engine's checkout runs the same code, from source, so every
  item written against `cargo play` holds and no second tool can drift. Its flags stay as
  [section 14](#14-running-a-game-documentation-and-templates) lists them until WP10 removes the alias with
  the other old routes. Guides, templates and the SDK's own messages name `thrum` from WP23.
- **Every command a message or a guide names is one a maker can run where they read it.** The game's report
  found a guide and two of the SDK's errors telling a user to run a command no program provided. What a
  maker has is the installed tool, in their game's folder. `cargo play` is not that: Cargo finds the alias
  only in the engine's checkout, though the tool's parser would take the same arguments. So a guard reads
  what the SDK's messages, the templates and the user guides tell a maker to run, and fails a `thrum` line
  the tool does not accept and any mention of `cargo play`. The checkout's own tests go on running the
  alias.
- **The tool and the crate agree, or the tool says how to make them.** A cooked store, a recorded pass and a
  catalog are read by the engine the game links, so a tool from another version would write what that engine
  misreads. Before it builds anything, the tool compares its own version with the `thrum` the game resolved.
  Before a release, where both come from the repository, it compares the revision too. On a difference it
  names both and gives the one command that installs the tool the game needs. The comparison is the first
  step of `run`, `check` and `shot` where the tool dispatches a command, so none of them reaches the cook,
  the catalog or the build without it, and it is proved there, on the commands and not on the comparison
  alone.
- **Templates are in the tool**, so `thrum new` needs no network and no checkout: `2d`, a ship you steer,
  and `platformer`, in Skylark's shape, from WP23; `top-down`, a hero among a crowd with a status display,
  with WP6; `multiplayer` with WP5; `3d` with WP4. Each has `src/lib.rs` with `game()`, `src/rules.rs`, a
  sheet, a test and an `AGENTS.md`, and names `thrum` by the source and version the tool itself was built
  from: a tool built from the repository writes a git source at its revision, and from WP24 a tool built
  from a packaged release writes the one line with that release's version. `./dev new` is not built.
- **What a restart keeps, until [code reloads](#code-that-reloads).** When a source file is saved, the tool
  runs the check and rebuilds. If either fails, the game that is running stays up and the failure is printed
  with its code. On a successful rebuild, the game starts again in the scene it was in with the value
  it was entered with, where the rebuilt game can still return to that scene. In WP23, `thrum run --mac`
  may reopen the native window and `thrum run --web` reloads the Chrome page. Keeping the original
  AppKit window across a rebuild belongs to [live code reload in WP30](#code-that-reloads), not WP23.
  From WP7 the simulator relaunches the app.
- **How the tool knows that scene.** A game the tool started tells it, each time a scene is entered, four
  things: the scene's name, the layout of its fields, the value it was entered with, and the counts
  [the world gives names from](#2-the-world-entities-components-resources-and-prefabs), as they stood at
  that entry: how many entity handles the run had given, how many pieces it had added to its levels, how
  many scenes it had entered, which is what [an `OfferId`](#6-commands-offers-and-requests) holds, and
  how many joins each seat had seen. **A type's
  layout is its declaration with the layout of every type its fields hold, to the bottom.** It is the
  schema identity every `Data` type already has
  ([section 2](#2-the-world-entities-components-resources-and-prefabs)), so a scene whose field holds an
  enum that gained a variant has another layout, though the scene's own lines did not change. The value is
  in the portable encoding every `Data` type has, which is what the world's digest covers of the running
  scene's value ([section 4](#4-scenes-phases-time-and-pause)) and what a save and a match's baseline
  carry it in. It is not written as `--scene` reads one. `--scene` reads RON, for a maker's hand, and
  only the fields a content file can write, while a rule may enter a scene with any value its fields
  hold, such as `Reward { chosen: Upgrade::Heal }` with a game's own `Data` enum. The tool keeps the
  latest of the four as bytes it does not read, and starts the rebuilt game with them. The rebuilt game
  reads the value with that scene's own `Data` reader. So a restart returns to the level being edited,
  with every field of the value that level was entered with, whatever kinds they are, and not to the
  scene the command launched. **The scene is entered as [section 4](#4-scenes-phases-time-and-pause)
  enters any scene**: its resources are set, its enter functions run with the value, and its phase and
  that phase's clock are whatever that entry leaves, which is the phase a `PhaseMut::resume` in an enter
  function names where one is called. Nothing else of the old run is kept. A game started any other way
  tells nobody.
- **A name the value carries for something gone stays dead.** The rebuilt game's world is new, and a new
  world counts from nothing. Left so, the first entity the returned scene spawned could be given the
  number a carried handle holds, and a result page's `beaten: Entity` would name a stranger. A platform
  the scene added could be given the number of a gate from the level before, and `remove(old_gate)`
  would take the platform out. A bot the scene added could be given the seat and the stay of a bot that
  had left, and `status` of the one that left would read `Bot`. So the rebuilt game starts its world's
  counts from the ones it was handed, whichever scene it then enters: that scene is entered with exactly
  as many entity handles given, level pieces given, scenes entered and joins seen by each seat as when
  the old run entered the scene it was in. Every `Entity` and `LevelPiece` the value can hold was given
  before that entry, and its entity or its piece
  [left before it](#2-the-world-entities-components-resources-and-prefabs), so in the rebuilt game it
  names nothing, and nothing spawned or added there is ever given its number. An `OfferId` the value
  holds is of an earlier entry in the same way, and no offer the rebuilt game opens is it.
- **A `Player` is the one such name whose player may still be here.** A game that starts with a player
  of its own, the person at this machine, seats them in the first seat, and they held that seat from the
  old run's first tick. Handed the counts, the rebuilt game seats them there as the stay the first
  seat's count already names, and not as a new one. So a `Player` the value holds for the person playing
  is `Here` in the rebuilt game, as it was. Nobody else is seated: every other seat starts empty with its
  count kept. A `Player` the value holds for a bot or a guest, one that had left or one the old run
  still seated, is `Gone` in the rebuilt game, and a bot or a guest that takes that seat there is a later
  stay under another `Player`. A game started with no counts handed to it starts them all from nothing
  and seats its player as the first seat's first stay, as it always has.
- **Where the rebuilt game cannot return to that scene, it starts in its starting scene and the tool says
  why.** An edit can rename or remove the scene play was in, change its fields or a type they hold, or
  take away a content record or a prefab its value names, and still build. The rebuilt game enters the
  scene it was handed only where three things hold, asked in this order. It has a scene of that name.
  That scene's fields have the layout that came with the value, and where they do not it reads nothing
  of the value. And the value reads whole, with every name in it still naming something: the scene's
  reader takes it to its last field, and every content ID it holds names a record the game has, which is
  what startup asks of [an ID written in Rust](#10-content-assets-saves-and-settings). A `Prefab<N>`
  names a prefab together with what a spawn of it must bring, so the reader stops at one the game no
  longer declares, and at one it declares under that name asking something else of its spawn. A record's
  ID and a prefab are the two names a value holds that an edit can take away: a `Mark`, a `Part` and a
  `Layer` are read as plain names and match
  nothing where nothing has them. Where one of the three does not hold, the game enters the scene it
  declares first, with its `Default` value, as a game started with no `--scene` does
  ([section 4](#4-scenes-phases-time-and-pause)), and the tool prints one line with a code: the scene it
  could not return to; which of the three stood in the way, the scene's name gone, its fields changed,
  or a record or a prefab gone, a prefab that asks something else counted with those, with the field
  that names it; and the scene it started in instead. A
  value the reader refuses is never an error the game stops on. So no edit that builds leaves the restart
  with a value it misreads or a scene it cannot enter. The old game is not kept running, because the
  build is good and the maker's edit is in it.
- **A missing prerequisite is named with the command that provides it**: the wasm target, the tool that
  binds wasm to the page, Xcode for the simulator. The tool installs nothing without being asked.

### Code that reloads

*Built in WP30. Extension point 8. Needs [the dev link](#the-dev-link) and the world image WP5 builds.*

On the Mac the rebuilt game plays on in the AppKit window the old game had, which a reload neither closes
nor opens again. The second point below says which process holds that window and how the rebuilt game draws
into it and is steered through it.

Leading engines keep a game running through a code change: Unreal's Live Coding, Bevy's hot patching, Godot's
scripts. They patch code into the running process, which cannot change a type's layout and, in Rust, works
on one target. Thrum's rules give it another way, on all three targets: **the world is plain registered
state, and a machine that joins a match is handed the whole of it**. So a reload is a rebuild and a restart
that hands the new program the old program's world. What restarts is the game, and not always its process:
the Chrome tab, and on the Mac the process that holds the window, both outlive it.

- On a saved source file `thrum run` checks and rebuilds as [the tool](#the-tool) does. Then it asks the
  running game for its world image over the dev link, starts the new program and gives it the image. How
  the new program is started is the one step that differs by target. In Chrome the page reloads in its
  tab, and the simulator relaunches the app. On the Mac the rebuilt game is loaded into the process that
  already holds the window, as the next point says.
- **On the Mac the window's process outlives the game, and the rebuilt game is loaded into it.** AppKit
  gives a window to the process that opened it and to no other, and a game that drew into another
  process's window would leave the presentation path an exported game has. So a reload does not end the
  process `thrum run --mac` started. From WP30 that process holds two things apart:
  - **The engine, loaded once.** The Mac shell with its event loop, the AppKit window, the window's
    surface, the device and the renderer. It is a shared library, loaded when the process starts and
    never again, so the old game and the rebuilt one run under one copy of it.
  - **The game, loaded at each reload.** The maker's own crates, with everything they bring that the
    engine is not built from, built as a library against that engine.

  A reload builds the game's library again and loads it into the same process beside the old one. The
  rebuilt game starts there as a program starts: its `game()` is called, its startup checks run, and it
  builds a world of its own from nothing. It is given the image and admits or refuses it as the points
  below say, and where it refuses, it enters its scene afresh in that same process. Between two ticks the
  SDK then lets the old game go and runs the rebuilt one in its place.
  - **It draws into the window by the path the old game drew by.** For the life of the process the shell
    hosts one game, the SDK's own, through the game contract, and the SDK changes the maker's game
    beneath it. So the rebuilt game's frame functions publish to the renderer that was running, which
    presents to the surface it had, in the window it had. No window, surface or device is made at a
    reload. The shell never sees the maker's game. What the frame host and the controls panel gain
    for a reload is in the points on the scene and on the panel below, and is built under
    [ruling 18](../ARCHITECTURE.md#seam-rulings-for-track-8).
  - **It is steered by that window's events.** The shell goes on handing the SDK the keys, the pointer
    and the window's changes as it did before, and they fill the rebuilt game's action map from its
    first tick.
  - **Each build's declarations are its own.** A `prefabs!` or an `ids!` block
    [registers itself](#2-the-world-entities-components-resources-and-prefabs) from a constructor that
    runs when its library is loaded, into a list the engine keeps, and the engine is loaded once. So
    the rebuilt library's blocks register beside the old library's, which stays loaded. Read as one
    list, that would have the rebuilt game's startup find its one enemy prefab declared twice and
    refuse it with T0211, hold a renamed record's old `ids!` line against the new content, and read an
    image's `Prefab<()>` as the old library's declaration of it. So the engine keeps what constructors
    register **by the library that registered it**. The loader opens a set before it loads a game's
    library, at the start and at each reload, and closes it when the load returns. macOS runs a
    library's constructors inside that load, on the thread that asked for it, so every declaration
    made between the two is that library's, and none made at another time is. Each of the three
    readers of the list then takes one set, that of the game it serves:
    - *Registration* adds a declaration to the set that is open while its library loads. A closed set
      takes nothing more, and the old library's constructors do not run again.
    - *Startup* is given the set of the library whose `game()` it runs. It compiles that game's prefab
      catalog and checks that game's content IDs from that set alone. So an enemy each build declares
      is one prefab in each, and an ID only the old build declares is never asked of the new build's
      content.
    - *Decoding.* A reader of an image, a recording, a save or a scene's value is made by the game that
      reads, and carries that game's set. A `Prefab<N>` is looked up there and nowhere else, so one the
      rebuilt game declares asking something else of its spawn is refused as the points below say,
      though the old library still declares it as it was.

    The old game keeps its own set until it is let go, so everything it reads and writes before the
    handoff, the image it hands over included, is as it would be alone. A game that is one program has
    one set, the program's, filled as it starts, as today. Prefabs and content IDs are the two kinds a
    game registers this way, and a later kind is kept the same way.
  - **The scene is prepared again for the rebuilt game, on the device and surface the process has.**
    The first preparation took from the game everything that sizes and fills a prepared scene: the
    world's capacity, which sizes the SDK's retained rows and the renderer's world slots for shapes,
    sprites and tiles, and the sheets, frames and tiles its assets bring. A rebuilt game may ask
    otherwise of each, and a slot the old scene never made drops what is written to it: with
    `max_entities(128)` made `256`, the shape of an entity in slot 128 or above would be missing from
    the picture while every read of the world was right. So at every handoff, whether the image is
    installed or the scene entered afresh, the SDK prepares a scene whole from the rebuilt game, as
    the first preparation does. Nothing of the old game's rows or slots is kept or resized. The frame
    host takes the new scene between two frames in place of the old one, by the path it takes a scene
    prepared for a replacement device today, here on the device it already has: the device, its
    queue, the surface with its configuration and the window are not made again. The old scene is
    drawn until the new one is taken, and the first frame after it draws each entity at the rebuilt
    game's first committed pose, with no earlier pose to stand between. That the host takes a scene
    prepared on the device it has is an addition to the frame runtime.
  - **The controls panel shows the rebuilt game's settings.** The shell builds the panel's controls
    once, from the declarations the first game gave, and after that brings only their values up to
    date. A rebuilt game may declare otherwise with its shape standing: a slider's label or range
    changed with its field and type as they were, or a control added or taken away. So at every
    handoff the SDK replaces the declarations of the controls model it lends the shell, whole, with
    the rebuilt game's, and declares the profiler's group again with its toggle as it stood. The
    model says its declarations changed, and the panel, where it already brings values up to date,
    builds its controls again from the model **inside the panel it has**: the same AppKit panel, at
    its place, shown or hidden as it was. So the maker drags the revised slider through its new range
    in the session they were in. A model whose declarations are replaced whole, and a panel that
    follows it, are additions to `thrum-controls`, which
    [CREATOR's design](../CREATOR/DESIGN.md#declarations-replaced-whole) defines. In Chrome the page
    reloads and on the simulator the app relaunches, so each builds its view from the new declarations
    as at any start. [The tools page](#the-tools-page) stays open and lists the controls the rebuilt
    game answers with.
  - **A control shows its owner's value after the handoff, and the handoff sets one value only.**
    [A shared setting's value](#10-content-assets-saves-and-settings) is the world's, so it is what
    the installed image holds, or what the scene entered afresh gives it. A local setting's is this
    machine's, as stored. The one value a handoff sets is a value that lies outside the range its
    control now declares, and it sets it in two steps that are kept apart:
    - *The new value is worked out by the handoff itself.* It is the end of the declared range nearer
      to the old value, exactly, whatever step the control declares. With `4.0..=14.0` and
      `step = 3.0` a value of 20 becomes 14, where a pointer dragged to that slider's far end gives 13.
      No view's pointer edit is asked for it, since that is where a step snaps.
    - *It enters by the path its owner's edits take.* A shared setting's is the command a panel edit
      sends, admitted at the rebuilt game's first tick. A local setting's is set at once and into this
      machine's storage. The controls model takes the value by its checked setter, which holds a value
      to the range and not to the step.

    **For a shared setting the command is the only thing that changes the world.** The image is
    installed as it was handed over, with the old value in it, and the handoff writes nothing into the
    installed world. The recording that starts at the reload therefore holds the image with the old
    value and, among its input at the rebuilt game's first tick, that command. Its replay installs the
    image, works out no value of its own, and reaches the new one by repeating the command, at the
    tick the run reached it and with that tick's digest. A handoff that wrote the new value into the
    world and recorded no command would replay to the old value and another digest.

    The tool's line names the setting, the value it had and the value it has. So from the rebuilt
    game's first committed tick the world, the panel and the tools page hold no value the control
    cannot declare.
  - **The maker sees one game window throughout.** It keeps its AppKit window number, its place, its
    size and its full-screen state, and is not brought to the front. Its picture stands still for the
    length of the handoff. The controls panel is a second window of the same process, as at any Mac
    launch, with a window number of its own, and it is kept as well. So the process has the same
    windows after a reload as before it, and one of them presents the game.
  - **No code is patched and none is unloaded.** The two games share the engine and the image and
    nothing else, so a type's layout may change as at any reload. The old library stays in the process
    until the game is closed, with nothing calling it: after the handoff the SDK holds no rule, function
    or value of the old game. A session holds one idle library for each reload.
  - **Two edits cannot keep the window**, because the library they give cannot run under the engine and
    the window the process has. One changes how the engine itself is built: the manifest's line for
    `thrum` or a feature of it, a patch, the lockfile's version of anything the engine is built from,
    the compiler, or the engine's own source where a game names it by a path. The other changes what the
    shell read from the game once, to open the window's surface: today, whether the game is drawn as 2D
    or 3D. Either is found before the rebuilt game is run. The tool's line says which and that the
    window is opened again, and the game starts in a new process and a new window as
    [a restart](#the-tool) does, by that restart's own checks, with no image and with a recording of
    the second kind below. That process's window is the one kept from then on.
  - **Only a Mac `dev` game started by `thrum run --mac` or by `thrum mcp` (`mac-metal` or `offscreen`) is built in two parts**, and the code that loads a game is
    `dev` code. WP30 builds the two-part host for `thrum run --mac` (with its attended foreground OS-window
    focus sitting split to WP93), and WP90 carries the same persistent engine host to `thrum mcp`'s
    windowless `offscreen` and windowed `mac-metal` sessions ([ruling 18](../ARCHITECTURE.md#seam-rulings-for-track-8))
    alongside warm-cache checks, dynamic `.ron` content and `.wgsl` shader hooks
    ([an agent's change-and-see loop](#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93)). Every other
    game is one program, as it was: in Chrome, on the simulator, exported, served or tested.
- **Where the registered state has the same shape**, which is every change to a rule's body, a frame
  function, a look, a setting or a rule's constant, the new program installs the image as a joining machine
  installs a baseline, and play goes on from the same tick with the new code. This screen's state, such as a
  camera's ease or an open menu, starts again. A match refuses a baseline from another rule-set identity. A
  reload cannot ask that, since the rules are what changed, so it compares the shape instead. **The shape is
  everything the image's contents mean, and everything its reader asks of the world it is read into**:
  the name and [the layout](#the-tool), to the bottom, of every
  registered component and resource, the layout of each scene's fields, every name the image holds
  only as a number the SDK gave it at startup, in the order the numbers were given: the scenes, each
  scene's phases, and the prefabs with their variants; and the world's capacity, the number
  [`Game::max_entities`](#2-the-world-entities-components-resources-and-prefabs) gives. The image carries
  its shape, and the new program compares it with its own.
- **A changed capacity is a changed shape.** An image is laid out to the number of entities its world
  reserved, and its reader takes one only into a world that reserved exactly that number: it compares the
  two before it reads an entity. So `Game::max_entities(128)` made `256` refuses the image, though every
  type, scene, phase, prefab, record and map is as it was, and so does a smaller number. The tool's line
  names the capacity, with the number the image was made at and the number the game now asks, and the
  game starts again as below. No image is grown or shrunk to fit.
- **The reader has the last word.** The comparison above is what lets the tool name what stood in the
  way. What installs an image is the new program's own reader taking it whole. Where that reader refuses
  an image the comparison let through, nothing is installed, the tool's line gives the reader's reason,
  and the game starts again as for a changed shape. So no image is installed in part, and none stops the
  game.
- **The image must also be one the new program can rebuild.** The shape covers what the image holds as
  numbers. The image holds four more kinds of name that an edit can take away while the shape stands.
  So before it installs anything, the new program reads the image whole with its own readers and builds
  from it what it would build in play, and each of the four must come through:
  - **A content record's ID**, in a component, a resource, the running scene's value or the SDK's own
    state. A level's file renamed, with the lines that name it, changes no registered type, scene, phase
    or prefab, and a rule that read the old ID from an installed resource would ask `Content` for a
    record that is not there. The new program visits every content ID the image holds, as startup
    visits [a game's starting data](#10-content-assets-saves-and-settings), and each must name a record
    it has.
  - **A map in the level's recipe.** The recipe names each map a rule loaded by
    [the map's own identity](#7-space-and-the-level): its record and the path of fields to it, its place
    in a list included. A level record that lists three maps and loses the last still exists, with every
    type as it was, and the recipe would name a map the new program's content does not hold. The new
    program builds the level from the image's recipe as a joining machine does, its collision, its tile
    layer and its paths where navigation is built, and every map the recipe names must be one its
    content has.
  - **A `Prefab<N>`**, in a component, a resource or the running scene's value. It names a prefab
    together with what a spawn of it must bring, which is `N`. A game may go on declaring the prefab
    under its name, in its place in the order, and come to ask its spawns for a component it had
    already registered. A resource of type `Option<Prefab<()>>` keeps its layout through that edit, and
    the value it held is no longer a `Prefab<()>` the game has. The new program reads every prefab the
    image holds with the reader of the type that holds it, and each must be a prefab it declares asking
    exactly that.
  - **The function an open offer waits for.** An offer opened with
    [`.choices_with(f)`](#6-commands-offers-and-requests) holds which function deals it, by
    [the function's name](#3-rules-and-the-tick), for as long as it can still deal a hand: put to one
    player, until that player's hand is drawn, and put to each player, until the offer ends, because a
    player who joins is dealt a hand of their own. A rule changed to give its offers fixed choices, with
    the function it used to name deleted or taken out of the scene's `deals`, changes no registered
    type, scene, phase or prefab, and an offer already open would wait for a function the new program
    does not have. So for each open offer that holds a name, whether or not a hand of it is undrawn
    now, the new program looks the name up among the functions the image's scene lists in its `deals`.
    Its own startup holds those, callable, before any rule runs, and
    [section 6](#6-commands-offers-and-requests) holds them to one function for each name. It must find
    one of that name that deals that offer's type of choice. The rule that opened the offer is not
    asked and need not run again: it may be the enter function of a phase long past. **Found, the offer
    is dealt as section 6 says and never at the handoff**: by the new program's function of that name,
    with whatever body it now has, asked once for each hand, in the tick the offer becomes that player's
    oldest open one. So after an installed image the next hand is still drawn only when the answer
    before it has landed, against what that answer awarded; two queued offers of one type that wait
    for two functions are each dealt by their own; and a player who joins an offer put to each player
    is dealt their own hand while the cards the others hold stay as drawn. A hand already drawn is
    world state and is kept as drawn. An offer put to one player whose hand is drawn holds no name and
    waits for no function.

  One that does not come through refuses the whole image, exactly as a changed shape does. The tool's
  line names what is gone, which is the record, the map by its record and field, the prefab with
  what it now asks, or the function with the type of the offer that waits for it, and names the
  component, resource, scene field, level recipe or open offer that held the name.
  Nothing is installed in part, and an image that comes through whole is installed. Admission asks that
  each name still finds a thing of its kind, and not that the thing is unchanged: a record or a map
  edited in place is read as the new program has it. No other name in an image can fail it.
  [The names a world counts out](#2-the-world-entities-components-resources-and-prefabs), an `Entity`, a
  `LevelPiece`, an `OfferId` and a `Player`, are the image's own, and the counts they came from are
  installed with it. A `Mark`, a `Part` and a `Layer` are plain names that match nothing where nothing
  has them, and an asset's name that matches nothing draws the placeholder and is reported once, as
  [section 10](#10-content-assets-saves-and-settings) says of any such name.
- **Where the shape changed, or the image names something the new program cannot rebuild**, the image
  cannot be installed. A component gained a field, a resource was removed, a phase was written in before
  another, so that the number the image holds for its phase would name a different one, the world's
  capacity was changed, a record was
  renamed, a map was taken out of its level's list, a prefab came to ask something else of its spawn, or
  the function an open offer waits for was taken away.
  The tool says which type, scene, phase, prefab, capacity, record, map or function stood in the way, and the game starts
  again [as a restart does](#the-tool), by that restart's own checks: in the scene it was in, entered
  with the
  value it was entered with and with the world's counts as they stood at that entry, or in its starting
  scene where it cannot return to that one, with that restart's line saying why. On the Mac the rebuilt
  game, already loaded, makes that entry in the window the old game had. **That entry is an
  ordinary scene entry, and [section 4](#4-scenes-phases-time-and-pause) alone says what it does.** The
  scene's resources are set and its enter functions run with the value. Where none of them resumes a
  phase, the scene starts in the phase it declares first, with that phase's clock set fresh and its enter
  functions run. Where one calls `PhaseMut::resume`, as a scene whose value carries a chapter and its
  saved clock does, the scene starts in the phase it named with the clock it gave, and no phase's enter
  function runs. The reload adds no rule of its own about the phase. So **what the handoff may do with a
  phase is one of two things**: go on in the phase the old program was in with its clock, where the image
  is installed, or report what stood in the way and enter the scene as any scene is entered, where it is
  not. It never resumes in a phase the number happens to reach. Play after the handoff is ordinary play,
  and may come in time to a phase the edit added. A rule's body changed inside the running phase leaves
  the shape as it was, and goes on in that phase with its clock.
- **The link stays up across the handoff, so the handoff can be read.** A client is attached to the tool
  and not to the program ([the dev link](#the-dev-link)), so the tools page stays open through a reload,
  and what a client was watching is answered by the new program from its first committed tick on. A
  phase's clock counts whole ticks, so two answers show which handoff was made, however many ticks the
  new program had committed by its first. After an installed image the game goes on in the phase the old
  program was in, and for as long as that phase lasts its clock's ticks run have moved on from the old
  program's answer by exactly as far as the game's tick moved between the two answers. After a scene
  entered afresh the game's tick counts from that entry, and the phase is the one that entry left. In a
  scene whose enter functions resume nothing, for as long as the phase the scene declares first lasts,
  the game stands in it with a clock that has run exactly that many ticks. In a scene whose enter
  function resumed a phase from its value, for as long as that phase lasts, the game stands in it with
  the clock the value carried, moved on by exactly that many ticks.
- **A reload is not play that can be replayed as one run.** A recording being made ends at the reload and
  says so, and replays under the rules it was made with. A new one starts at the reload, **from the state
  the rebuilt game actually entered**, which is one of two:
  - **The image was installed.** The new recording starts from the image: it holds the image whole, with
    its shape, in place of the seed, the opening scene and the saved resources' starting values that
    [a recording from the start](#13-tests-without-a-window-recordings-and-pictures) holds. Its replay
    installs that image as the reload did and then repeats the input from the image's tick, so it replays
    on its own under the rebuilt rules, through whatever was spawned and damaged before the reload. A
    program whose shape differs from the image's, or that cannot rebuild something the image names,
    refuses the recording with what stood in the way. **A replay admits the image by the same
    comparison and the same four names as the reload did**, the world's capacity and the function
    each open offer waits for among them. It deals each hand by its own listed function of that name,
    at the tick the recording's input brings that hand due: a queued hand when the answer before it
    lands, and a joining player's when the offer becomes their oldest.
  - **The image was refused**, because the shape changed, the world's capacity among it, or it names
    something the rebuilt game cannot rebuild, **or none was taken**, because the edit was one of the two
    that cannot keep the Mac's window. The rebuilt game
    kept nothing of the image, so the new recording holds none of it. It is a recording from the start:
    the rebuilt game's seed, the scene it entered with the value it was entered with, which is the
    starting scene where the edit took the old one away, each saved resource's starting value, and
    [the world's counts](#the-tool) the game was started with. It replays as any recording from the
    start does, under the rebuilt rules, from that scene's entry through every input after the restart.
    Its replay starts its world from those counts and seats its player as the rebuilt game did, so an
    `Entity`, a `LevelPiece` or a departed `Player` the scene's value carries names nothing in the
    replay as in the run, whatever the scene spawns, adds to its level or seats.

  No recording spans two sets of rules.
- **On all three targets.** The Mac's process, the Chrome page and the simulator's app each hand over and
  take the image through the dev link. The simulator is proved to function, as the rest of it is.
- **In a match a reload is refused**, with the reason: every machine must run the same rules. A game played
  alone, and a host with its players' machines restarted, are how multiplayer code is iterated.
- The time from a save to play going on is recorded for the 2D starter and for the crowd of 10,000, as a
  tripwire. It is the compiler's time and the image's, and no budget. On the Mac the crowd's tick and
  frame times under `thrum run --mac` are recorded beside it, built in two parts and built as one
  program, as a tripwire for what the shared engine costs a game in development.

### Export

*Built in WP27. Extension point 8.*

`thrum export` makes what a player or an operator is given. Every export is a release build with the `dev`
feature off, is refused where the check fails or the catalog is stale, carries its rules' recorded pass
inside it, and holds no path into the game's folder or an engine checkout, so it runs where it is copied to.

| Export | Gives | Bar |
|---|---|---|
| `--mac` | An app bundle with the game and its cooked store inside. It is not signed: signing and notarising need the maker's own Apple developer identity | Double-click and play, on this Mac |
| `--web` | A folder any static host serves: the page, the wasm, the cooked store and, from WP18, when the game has sound, the sound mix's module. Its addresses are relative, so it works under any path. A page needs HTTPS or `localhost` for WebGPU and for a match | Godot's web export: copy the folder to a host and send the link |
| `--ios` | An Xcode project around [GAME-UI](../GAME-UI/DESIGN.md)'s one shell, with the game and its store, which builds and runs on the simulator from `xcodebuild`. A device and the App Store are the maker's own, in Xcode | Opens in Xcode and runs with no edit |
| `--server` | The game's host with no window, built for Linux, as the `host/` folder of [`MATCH-HOSTING`'s operator's package](../MATCH-HOSTING/DESIGN.md#6-the-recipe-the-operators-package-and-a-host-on-linux): the program at `host/host` and beside it whatever it reads, with no path that leaves the folder. It keeps [the launch contract](../MATCH-HOSTING/DESIGN.md#2-the-launch-contract), so the match service starts it. The image and the file that makes it are the package's, not the export's | Put in the package, it runs under `MATCH-HOSTING`'s recipe with no edit and no setting |

The book's playable examples are the kit games' `--web` exports.

### The book

*Each chapter is written by the work package that builds what it teaches, from WP23, and stands on its own
from that work package. WP25 makes it a book that matches the SDK as it is and gives it to an agent through
the installed tool. WP97 builds its site. WP8 judges it whole, with fresh agents. Publishing its site is the
owner's step.*

The game's session read the user guides and was sent into internal designs for the rules a networked game
must obey, and was told to register its game in the engine's own workspace. So:

- **One book, in `docs/sdk/`, is what a game maker reads**, and it reads in the order a game is made:
  install; a new game; a first sprite; a first rule; run it on the Mac, in Chrome and on the simulator; a
  status display and a menu; looking into a running game, as an agent and from the tools page; make it
  multiplayer; host it; sound; ship it; numbers; how do I; when something goes wrong. [Section 14](#14-running-a-game-documentation-and-templates)'s guides are its chapters.
- **It stands on its own.** No page a game maker is sent to links into `docs/plans/` or `docs/design/`, and
  a guard fails one that does. WP23 builds the guard with the first chapters, so it holds every chapter
  from the day it is written. What a maker must know that only a design says today is written into the
  book: the portable rules profile and why, what a control function may read, what a match compares and
  repairs, what a ticket is. **The first outside game is its first reader** (O12): the chapters of WP23,
  WP6 and WP29 are what that game's session builds its next milestone from, and what it cannot find
  there comes back as a finding. A reader who has seen nothing judges the book in WP25 and WP8.
- **It is the chapters its contents page lists.** A page in `docs/sdk/` that teaches engine crates is the
  engine's reference and no chapter: `water.md` and `rain.md` today, which `WATERS`' open items name where
  they are. The contents, `llms.txt`, `llms-full.txt` and the site leave such a page out, the guard lists it
  as an engine page, and a page that is neither a chapter nor listed fails the docs check. No chapter names
  an engine crate beneath the SDK, only the SDK's and the tool's own packages, and no chapter links outside
  the book.
- **It matches the SDK as it is, and a guard keeps it so** (WP25; the owner, 19 December 2026). The docs
  check reads the SDK's surface from the code: every public name of `thrum` from its rustdoc output, as
  `scripts/sdk_surface.py` already reads it, every command and flag from the tool's own argument parser,
  every `thrum mcp` tool and argument from its schema, every template and every Cargo feature. It fails in
  both directions. *The book names what is gone*: a Rust block that no longer compiles, a command line the
  parser refuses, an MCP call the schema refuses. *The SDK has what the book does not name*: a public name,
  command, flag, tool, argument, template or feature that no chapter names. A name the reference alone
  should carry goes on a reference-only list in the book's folder, with a reason, and the guard refuses an
  entry that names nothing. The failure names the page or the name and what to do. The guard runs in
  `./dev check-docs`, and in `./dev check` when a change reaches the SDK crate, the tool or the book, so a
  work package that adds to the surface writes its chapter in the same merge. That holds for another
  module's builder who adds to the SDK under a seam ruling, as `RENDER-2D:WP9` will with its sprite calls
  under [ruling 4](../ARCHITECTURE.md#seam-rulings-for-render-2d): it names them in
  [the sprites chapter](../../sdk/sprites.md), a file that ruling lists. The chapters WP25 writes are
  the ones today's surface lacks: input from keys, the pointer, pads and touch; prefabs and families; saves,
  progress and replays; testing a game with no window; effects; invite codes; and the answers by task and
  by error code. It teaches no 3D until WP4 builds it.
- **The other modules' guides are the engine's own reference**: `docs/SESSION.md`, `docs/TRANSPORT.md`,
  `docs/GAME-INTERFACE.md`, `docs/SOUND.md`, `docs/SPRITE-SCENES.md`, `docs/SPRITE-SHEETS.md`,
  `docs/SIM2D-RULES.md` and `docs/SIM3D.md` describe what is beneath the SDK, for someone working on the
  engine. Each opens by saying so and sending a game maker to the book, and the README's path for a game
  maker goes to the book alone ([ruling 15](../ARCHITECTURE.md#seam-rulings-for-track-8)). A guide's
  opening line arrives with the chapter that takes its place for a game maker: the two sprite guides' with
  WP23, the interface guide's with WP6 and the rest with WP25. The README sends a game maker to the book
  from WP23, and to the book alone from WP25.
- **A chapter arrives with its surface**, as reference documentation already does, so an outside game that
  pins a new revision finds the page for what it can now use. A code block in the book compiles, and a
  command in it is the tool's.
- **It builds to a site** (WP97), a folder of static pages with the reference beside it and the kit games
  playable in the page, each a web export. Each chapter is there as a page and as the Markdown `llms.txt`
  links.
- **For agents** (WP25). `llms.txt` follows the llms.txt convention (llmstxt.org): a title, a
  summary, and each chapter once, in order, with a line and a link to its Markdown. `llms-full.txt` is the
  one file [section 14](#14-running-a-game-documentation-and-templates) already asks for: every chapter,
  then the reference with each public item's signature, doc comment and example. Both are generated,
  tracked in the book's folder, and refused by the docs check when stale, so a change to the public surface
  shows in a diff of the one file.
- **The tool carries the book of its own version.** A game pins one revision of the SDK, and a published
  site describes the newest. So the installed tool prints `llms.txt`, a chapter or `llms-full.txt` as they
  stood at the commit it was built from, with no network and no engine checkout. A template's `AGENTS.md`
  opens with that command, then `thrum check` and [`thrum mcp`](#an-agents-connection). The command's
  spelling is the builder's. WP25's fresh agent starts from the tool and a new game alone, with no copy of
  the book handed to it, and its record keeps the turns and time to a first passing check, a first picture
  and a finished change as the figure WP8 compares with.

### Hosted play and invite codes

*Built in WP26, over WP5's match and WP7's simulator. Extension points 5 and 2. Needs
[`MATCH-HOSTING`](../MATCH-HOSTING/DESIGN.md) WP1.*

Section 11 gives a match hosted by one player's Mac and joined by a ticket of a hundred characters. Friends
on other networks cannot reach that Mac. So a game may name **a match service**, and then nobody's machine
hosts:

- **One line of the game.** `Multiplayer::players(2..=4).service(url).page(url)`. `service` says where
  matches are found. `page` says where the game's web build is served: the whole public address a browser
  opens to play it, path included, such as `https://play.example.org/games/swarm/`. Neither is part of the
  rule-set identity, and no rule can see either. An address that is not absolute, and a page's address
  that carries a fragment, is refused at startup with the reason.
- **Host.** The standard lobby's *Host* asks the service for a match, giving the game's rule-set identity
  and nothing else. The service starts a host with no window and answers with an **invite code** and the
  host's ticket. The player's game joins by the ticket and is the lowest seat, which is who works a
  windowless host's lobby ([section 11](#11-multiplayer-an-opt-in-over-input-only-networking)). The lobby
  shows the code and the invite link, with a button that copies the link.
- **The invite link is the game's page address with the code as its fragment**, as
  `https://play.example.org/games/swarm/#K7QW3M9X`, and `page` is the one place that address comes from.
  The service's address cannot give it: the service and the website are served from different places,
  and the service has no part in a link. A Mac build and the simulator's app have no page of their own to
  read it from. The Chrome build takes it from the game's line too, and not from the address it happens to
  be loaded from, so the link a player copies is the same on whichever machine they copy it, and opening
  it loads the game's web build, which reads the code and joins that match. A game that names a service
  and no page has no web build to send a friend to: its lobby shows the code, the button copies the code,
  and `invite.link()` is `None`.
- **The seats are the game's, and the host keeps them.** How many seats a match uses is
  `Multiplayer::players`, built into the game's host as into every machine of the match, so a hosted match
  of a two-seat game has two seats. The service is told no seat count and gives a host none. The host admits
  a player or refuses one as full, as [seats](#5-players-actions-and-control) says, and the lobby learns a
  match is full from the host it tried to join, exactly as it does with no service.
- **What the service refuses, and what the lobby says.** The refusals are
  [the service's own list](../MATCH-HOSTING/DESIGN.md#1-the-match-service), nine reasons, each named by a
  fixed word, and the standard lobby has a line for each of the nine. Of a create: full, which here means
  the operator's machine has no place for another match; too many requests; the host did not start; and
  the host is another build of the game. Of a resolve: no such match; another build; and too many
  requests. Of either, for its form or the service's load: too large, too slow to arrive, not understood,
  and busy. The lobby's line for too many requests, busy and too slow to arrive says to try again shortly.
  For a host that did not start it says the service could not start a match. For too large and not
  understood, which no choice of a player's causes, it says the game could not ask the service, with the
  word.
- **A request with no readable answer is a tenth outcome, with a line of its own.** A request to the
  service can fail with nothing the game can read: the service cannot be reached, the request times out,
  or what comes back is not the service's JSON with one of the nine words. The standard lobby has one line
  for all of these, the same on every target, which says the match service could not be reached and to
  try again shortly, and *Host* or *Join* pressed again asks again. In Chrome this is also what a busy
  service looks like, as [the service's design](../MATCH-HOSTING/DESIGN.md#1-the-match-service) agrees:
  the service refuses a busy connection before it has read which page asks, so the browser gives the page
  a failed request and no word, and a refused preflight does the same before the request is ever sent. So
  the Chrome build's lobby is never promised the busy word, and shows this line where a Mac or the
  simulator, which read every refusal's word, show the line for busy. Both say to try again shortly.
  After a successful preflight, the operator’s HTTPS proxy gives the configured game origin permission
  to read its own per-client refusal. Chrome reads `busy` and the lobby shows its busy line. When the
  service reaches its total limit, the proxy forwards the early refusal without origin permission and
  the same lobby shows the unreachable-service line.
- **Join.** A code reaches the join screen as a ticket does: by a link that opened the game, a launch
  argument or a paste, through [GAME-UI's text drop](../GAME-UI/DESIGN.md#9-text-drops-and-the-clipboard).
  The game asks the service for the code's ticket and joins by it. A code for a match of another build of
  the game is refused by the service before any connection, and the lobby says the builds differ. Typing a
  code waits for [the text field](#text-fields-lists-and-more-controls).
- **A browser may now host**, since hosting is asking. So the copy button works in Chrome too
  ([ruling 14](../ARCHITECTURE.md#seam-rulings-for-track-8)).
- **With no service named, everything is as section 11 says**: the Mac hosts and shows its ticket. A game
  on one network, and every test, needs no service.
- **Back after a drop.** A player whose link drops keeps their seat for the match's grace, as built. Their
  machine keeps the ticket and the token of its stay in the target's storage as well as in memory, so a
  reloaded page or a restarted game returns to its seat within the grace, by resolving the same code. After
  the grace it joins as a new stay, as [section 5](#5-players-actions-and-control) says.
- **`thrum serve` keeps [the launch contract](../MATCH-HOSTING/DESIGN.md#2-the-launch-contract)**, whole.
  Started with the contract's three values in its environment, it binds the address and port it is given
  and fails if it cannot, starts its match in the lobby by itself, and reports its ticket and identity as
  the first line it prints. It ends itself when its match ends, when it has stood empty for the time it was
  given, and when the match has run for the longest time. It is empty when no seat is held: nobody is
  connected, and no seat is kept for a player away inside the grace. So the last player's drop never ends a
  match before their grace does. When its standard input closes it ends the match with `SESSION`'s stopped
  reason, so every player is told, and exits. It does so whether or not anything still reads what it
  prints: a service that was killed leaves nobody to read it, and a line the host cannot write is dropped
  and ends nothing. It takes no seat count from the service. Run by hand with no
  such values it is the command of [the tool's table](#the-tool), and watches no input.
- **The longest time is the host's own to keep.** When the match has run for it, the host ends the match
  with `SESSION`'s stopped reason, whoever is seated and with its standard input still open, and exits
  within the contract's five seconds. It waits for nobody to tell it. The service closes the host's input
  at the same time only in case a host does not, so a host that ignored the value would look right under
  the service and is told apart with the input held open.
- **A match the service starts begins with no save, and what it saves ends with it.** The service's hosts
  are copies of one program run from one folder. A slot on that machine's disk would be every match's at
  once: one group's checkpoint would be the next group's *Continue*. So a host started under the launch
  contract keeps the match's saves in its own process and uses no file for them.
  - **It reads no slot.** Every `Game::saved` resource starts at its default. Its lobby is handed no save,
    so the world holds none and the lowest seat's player is offered *Start* alone, whatever file stands
    in the folder. A `restoring` request is refused as on any host with no window.
  - **What it saves it holds in memory.** A saved resource's write and a rule's `Saving` complete as they
    do on any host and go to that process's memory, on no disk, and are gone when the host exits. Nothing
    reads them back: a lobby the match returns to offers *Start* alone, as
    [section 11](#11-multiplayer-an-opt-in-over-input-only-networking) says of any host with no window.
  - **Nothing of it is kept by port, by code or by slot name outside the process.** So two groups of one
    game that save to one slot name save apart, at the same time or one after the other, and a later
    match given a port an earlier one held finds nothing of it.
  - **`thrum serve` run by hand keeps its disk and its *Continue***, unchanged, and is how friends take up
    a saved run. A player's [profile](#saved-progress-for-every-player) is kept on that player's own
    machine and is untouched. Carrying a hosted run from one match to a later one needs storage that
    knows whose run it is, which means accounts, and is not planned.
- **Proved mixed.** One match with a player on the Mac, one in Chrome and one on the simulator, joined by
  code through a match service on this Mac, under `TRANSPORT`'s relay at A0's delay, jitter and loss, with
  a drop and a return.

```rust
Game::new("Swarm").multiplayer(
    Multiplayer::players(2..=4)
        .service("https://matches.example.org")
        .page("https://play.example.org/games/swarm/"),
)
// Session, in a frame function of a game with its own screens:
//   state() -> Hosting { invite, players } gains the invite; invite.code();
//   invite.link() -> Option, the page's address with the code, None where the game names no page;
//   join(text) takes a ticket or a code.
```

### The dev link

*Built in WP28 for a game played alone, and proved there by CPU tests on a game with no window. WP29 attaches
the game in the Mac window and in the Chrome page and proves the link under the tools page. A picture and
the session drawn offscreen arrive with `thrum mcp` in WP32. The simulator's game joins in WP7, and the
link's side of a match, with network conditions, is built in WP31. Extension points 6 and 8. The feature
`dev`.*

An inspector, a profiler, live tweaking, network conditions, an agent's tools and code that reloads all need
one thing: a way into a running game from outside it. Leading engines each have one, such as Godot's
debugger connection and Bevy's remote protocol. Thrum has one, **the dev link**, and everything else is a
client of it.

- **It is the game's connection to the tool that started it.** A game built with `dev` connects out to
  `thrum run` on loopback when it starts: the Mac's process, the Chrome page through the tool's own server,
  the simulator's app, and the offscreen game [`thrum mcp`](#an-agents-connection) starts with no window.
  The tool is the one place clients reach. A game built without `dev` holds none of
  this code and opens nothing, and `thrum export` and `thrum serve` never turn it on.
- **Reading is a committed read.** Publication cannot serve an inspector: a component is published only if
  a frame function names it ([section 9](#9-frame-functions-looks-and-the-interface)), so an enemy's
  cooldown that only a rule uses is on no published page. So the link reads the world itself, as
  [a save's capture](#10-content-assets-saves-and-settings) does: a request is answered between ticks, from
  the world as last committed, by the names the game registered, with every registered component and
  resource given as its fields whether or not any frame function names it. The answer copies what was asked
  for and no more, entities by prefab or component up to the bound the request gives, each with the fields
  of the components the request names beside it, and says the committed tick it was read at. It runs in no
  tick, draws nothing from `Random`, changes nothing and is in
  no digest, and no rule and no picture waits for another's request: it is answered where the next tick
  would start. A paused game that commits nothing answers at once. An entity a client watches is the same
  request made again at each committed tick, for as long as it is watched. With no request standing nothing
  is copied, and the link costs a tick and a frame nothing.
- **Changing the world is input at a tick**, the third of [the four sentences](#the-game-at-a-glance). The
  link can do four things to the world, and each is one a recording holds and a replay repeats:

  | | What it does | How it enters |
  |---|---|---|
  | A shared setting | Sets a field of a shared setting | As that machine's panel edit does: a command, admitted at a tick ([section 10](#10-content-assets-saves-and-settings)) |
  | Input | Holds, presses and steers a seat's actions | It fills the action map, as a device does. Rules cannot tell |
  | Time | Pauses, resumes, and steps a number of the game's ticks | The pause of [section 4](#4-scenes-phases-time-and-pause), which a step ends for that many ticks |
  | **A dev edit** | Sets a component or a resource, spawns a prefab, takes an entity out | A new kind of admitted input. Refused by a game built without `dev` |

- **A change is in the world once the tick that admits it has committed, and not before.** The link's
  reply to a shared setting or a dev edit comes after that commit and names its committed tick. A read or
  a picture at an earlier committed tick shows the world as it was, and one at that tick or later shows
  the change. A paused game admits both as it admits a shared setting's edit from a panel
  ([section 4](#4-scenes-phases-time-and-pause)): in a paused tick, which a game alone steps when the
  input arrives. In a `dev` build a dev edit is one more of the inputs that section lists for a paused
  tick. **That paused tick commits one world, and it is the edit together with what the game's marked
  rules did.** The edit lands as the tick that admits it begins, before its first rule, paused or not, so that
  tick's rules read the edited world. Then
  each eligible rule marked `.even_when_paused()` runs once in its written place, as in any paused tick that
  admits input, reads the edited world, and writes what it writes: a marked rule that counts its runs
  has counted one more, and one that writes the field the edit set has the last word. No unmarked rule
  runs. **Game time stands still**: the game's tick reads what it read, and so does every timer,
  cooldown, cadence and phase clock, since each counts the game's ticks. So an edit made under a pause
  moves the committed tick on by one, and nobody has to step time to see it. It does not promise that
  nothing but the edited field changed: what changed is the edit and the ordinary effects of the marked
  rules, in the one committed world that the reply's tick names. A committed read at that tick, a
  picture of it, the recording, which holds the edit at that committed tick, and that recording's replay
  all give that world, the counter's new count included.
- **A local setting is not the world's, and the link leaves it with its owner.** It belongs to one screen
  ([section 10](#10-content-assets-saves-and-settings)). The link sets it on the screen of the machine the
  client is attached to, exactly as that screen's panel does: it changes that screen at once, is kept on
  that machine, enters no tick, is in no recording and no digest, and reaches no other machine. The link
  and the game's own panel read and write the one value, so they cannot disagree.
- **In a match the link has the authority of the screen it is attached to, and no more.** A shared setting
  is sent only from the machine whose screen may send one: the host's, or under
  [a host with no window](#smaller-entries) the lowest seat's. It goes the way that screen's panel edit
  goes, to the host, which admits it at a tick on every machine. The link on any other machine refuses it
  with the reason. A host with no window is never built with `dev` and has no link and no screen, so
  nothing reaches it but through a player's machine. A dev edit is sent only from a host's own machine and
  admitted the same way, and a match under a host with no window refuses one, since that host is not a
  `dev` build. This is built in WP31, which follows the match. Between WP5 and WP31 the link in a match
  is read-only: it answers a committed read, and refuses a shared setting, input, a pause, a
  step and a dev edit, each with the reason, on every machine. WP5 proves that.
- **A picture**, built in WP32, is the next frame the engine submits for the game the link is attached to,
  through [T2 capture](../T2-CAPTURE/DESIGN.md), as `thrum shot` takes it. The reply carries the image, the
  submission's identity, and where in time the frame was sampled, from T2's record of that submission:
  the two committed ticks it was drawn between and how far from the older to the newer. So a client sets
  a picture beside reads of the same session at those ticks. A picture asked for after a step or an edit
  was answered is of a frame encoded after that tick committed. **A frame of a running game lies between
  two committed poses**, so a thing that moved in the newer tick is drawn at the place the reply's
  fraction gives between the two reads, which is the newer read's place only where the fraction is one.
  A place a dev edit set is drawn the same way: the edit writes the field as a rule's line does, and
  marks no `teleport`. So an entity edited from x = 0 to x = 100 is rightly drawn at x = 50 in a frame
  half-way through the tick that admitted the edit, while a committed read at that tick gives exactly
  100. A proof holds the read to the new place and each picture to its own two ticks and fraction,
  whether the picture is the link's or a T2 capture taken beside the game. A picture the system takes
  of a window carries neither the ticks nor the fraction, so a proof holds one only to a pose at rest,
  which every frame between two ticks that agree draws alike. **A frame of [a session with no
  window](#an-agents-connection) is drawn at its
  newer tick**, with the fraction at one, whenever that session is not running freely: it has no clock to
  stand between two ticks by, so after a step or an edit the picture shows exactly what a committed read
  at the tick it names gives.
- **The tick's profile.** Asked for, the SDK times each rule in its written order, by scene and phase, and
  counts entities by prefab. It is two clock reads a rule while a client asks and nothing otherwise.
  **Nothing means the work is not done**, before the first request and after the last has ended: no rule
  is timed and no prefab's entities are counted. Gathering a profile every tick and dropping it when
  nobody listens is the fault this rules out, since a game run by `thrum run` with its tools closed would
  pay for it. A `dev` build counts those two operations where it performs them, a clock read made to time
  a rule and a count taken of a prefab's entities, so a test holds the count still while no request
  stands. The frame's profile is [CREATOR](../CREATOR/DESIGN.md)'s rows, read as built.
- **Network conditions**, built in WP31. A game in a match can put `TRANSPORT`'s conditioner round its own
  link: a delay, a jitter and a loss rate, set over the dev link for that machine, with the link's round
  trip, loss, ticks run ahead and corrections read back
  ([ruling 13](../ARCHITECTURE.md#seam-rulings-for-track-8)).
- **Settings are built here, whole**: `Game::local_settings`, `Screen<T>` for one and its value kept in this
  machine's storage; a local setting on the panel; and a shared setting's edit admitted at a tick. WP4 was
  to build them with the 3D panel. A 2D game is tuned long before a 3D one runs, so WP4.2 is now WP28.1,
  with its statement and check as approved. [The mix](#audio), in WP18, is then the first local setting
  the SDK registers itself.
- **Its messages are documented**, in the book, with a version, so a maker can write a client of their own.
  The chapter that lists them is WP32's.

### An agent's connection

*Built in WP32, after the tools page, as the dev link's second client (O12). Extension point 8.*

`thrum mcp` is a Model Context Protocol server over standard input and output for the game in the folder it
is run from. It is what lets an agent build and judge a game as a person does with a window, and it is the
same connection the tools page uses, so a person watching sees what the agent does.

| Tool | What an agent gets |
|---|---|
| Start and stop | The game on the Mac, in Chrome, or with no window at all |
| Check | The check's findings, each with its code, span and suggestion |
| Entities, a resource | Entities by prefab or component, with their fields; a resource's fields |
| Settings | Each setting's value and range, and a new value, each with [its owner](#the-dev-link) |
| Input | A seat's actions held, pressed or steered for a number of ticks |
| Time | Pause, resume, and a number of ticks stepped |
| Picture | The next submitted frame, as an image, with the submission's identity, the two committed ticks it was drawn between and how far between them |
| Profile | The tick by rule and the frame by pass |
| Network | The conditions and the link's figures, in a match. From WP31 |
| Reload | Apply pending code, WGSL shader-hook, `.ron` content and cooked-asset changes into the running `offscreen`, `mac-metal` or `chrome-webgpu` session, waiting until the promotion barrier completes and returning what reloaded, whether the world image was kept or the scene re-entered, and step timings. From WP90 |
| Trace input | [An input trace](#tracing-one-input-through-a-replay-wp91-and-wp92) at a chosen committed tick of a saved recording or the active `dev` session's retained recording buffer, with optional T2 submitted pixel diffs. From WP92 |
| Log | Each error since the last read, with its code |

**With no window, the session is the game run offscreen**, which is what [`thrum shot`](#the-tool) starts,
kept running. It is `run()` with [T2 capture](../T2-CAPTURE/DESIGN.md)'s offscreen target where the window
would be: the same world, rules, frame functions, extraction and renderer, built with `dev` and joined to
the tool by the dev link, with no display and no clock but
[the ticks it is told to run](#with-no-window-the-screens-clock-is-the-ticks-run-wp115). It is not `game().test()`, which has no device and
so nothing to submit. It starts paused, and time moves only as the link says: a step runs that many ticks,
and a resume runs as fast as it will go. An edit made while it stands paused is in the world, and in the
next picture, once [the paused tick that admits it](#the-dev-link) has committed, with no tick of the
game's stepped and with whatever the game's marked rules did in that tick beside it. So the picture an agent is given is drawn from the world it has been stepping and
editing, at the committed tick it stands at, and a fresh shot is never started in its place. It needs no
screen and no permission, as a shot needs none.

The bar is Unity's and Godot's MCP servers of 2026 and Bevy's remote protocol: an agent finds out why a
swarm stalls without a person reading a screen to it.

### The tools page

*Built in WP29, over the dev link, for a game on the Mac and in Chrome. It serves the simulator's game from
WP7, and its network part is built in WP31. Extension point 8.*

**A key press in a game run by `thrum run` opens its tools**: `F1` unless the game says another key or none
with `Game::dev_key(..)`. They open as a page in a browser beside the game, served by the tool on loopback,
which `thrum tools` also opens. One page serves a game on the Mac, in Chrome and on the simulator, where no
panel could. It has four parts:

- **Entities.** Every entity, grouped by prefab with a count, filtered by component. **A group opens as a
  table**, a row for each entity and a column for each field the maker chooses from the group's
  components, and a column sorts the rows by its value. So the one enemy in 2,000 whose health is wrong
  is the first row of a sort, though it shares its prefab and its components with every other and has no
  name to search for. The table is one committed read of the whole group with those components' fields,
  at the committed tick it names, and the page does the sorting: a sort is over every entity of the
  group, never over the part of it on screen, and the game sorts nothing. Picking one shows the fields
  of every component it has, a rule's own among them, at the committed tick the page names, live.
  Changing a field is a dev edit, admitted at a tick and [drawn as any move is](#the-dev-link).
- **Profile.** The tick, rule by rule, and the frame, pass by pass, with the counts beside them.
- **Settings.** Every control the game declares, as the panel has them, each with
  [its owner](#the-dev-link): a shared one is the world's, and a local one is that of the screen the page
  is attached to. The page and the game's own panel show one value.
- **Network.** In a match: the three conditions, and the link's figures over time. Until WP31 the page has
  three parts and shows no empty fourth.

The panel CREATOR built, with its settings and its profiler, stays as it is on the Mac and in Chrome. Nothing
here is drawn inside the game's own window: an inspector needs lists and text fields, which the game's
interface does not have, and a second window is how Godot's and Unity's debuggers and a browser's own tools
sit beside what they inspect. The bar for the page is those tools: a person tuning a crowd of 2,000 finds
the slow rule and the wrong value in under a minute, where the wrong value is found by what it is and not
by a label on the entity that holds it.

### Touch on a screen

*Built in WP7, with the simulator. Extension point 4. In the reference since the design was approved.*

[R1](#r1-describing-a-game) has `Touch::stick()`, a stick drawn where a thumb first lands on its half of the
screen, `Touch::button(..)`, `Touch::drag_x()` and `Touch::look_x()`. They fill the same `Stick`, `Axis`,
`Button` and `Heading` a key does. WP7 builds them, for the simulator and for a touch screen in Chrome, drawn
through the interface so they scale with the screen and keep clear of its safe areas. A pad is
[the gamepads entry](#gamepads), in WP15.

### Layers and saved sounds

*Built in WP18, with the rest of [audio](#audio). Extension points 2 and 7. Needs `AUDIO` WP5.*

- **A `Music(..)` file may name layers**: recordings of one piece, of one length. The catalog gives the
  track, and a constant for each layer beside it. A layer's name is its recording's file name without the
  extension, and its constant is that layer's place in the file's list, which is how `AUDIO` takes a gain.
- **A frame function says each layer's volume**, on `Screen<Music>`, where it stays until said again. The
  layers stay in step whatever their volumes, and a change is never a step in level. A frame function may
  say the same volume every frame, as `score` below does: `AUDIO` moves a layer only when its volume
  changes, so a fade said again each frame ends when it was going to. How hard the fight is lives in the
  world, as a resource a rule keeps, and the frame function reads it.
- **A saved sound is heard.** `thrum run` cooks a saved `.wav`, `.ogg` or `Music(..)` file as it cooks a
  sheet. The next play of a sound uses the new one, and music that is playing changes to it. For a layered
  track that covers every save that keeps the list of layer names in its order: a recording saved over, a
  recording in another format under the same name, or another `loop_from`. Each layer keeps the volume last
  said for it.
- **A saved list of layers is a saved catalog.** A layer added, taken away, renamed or moved changes the
  layers' constants, so it is no run-time change, as a sheet's names are not. `thrum run` writes the catalog
  and, as for any saved source file, builds and restarts the game, and the old music plays on until that
  game runs. A game whose code names a layer the list no longer has does not build: the finding is printed
  and the old game and its music run on. A game is never given a track whose layer names are not its
  catalog's, at startup or on a save, so a volume never reaches another recording. `AUDIO` holds the
  line for a running mix: it [refuses to replace](../AUDIO/DESIGN.md#13-music-in-layers) a track with
  data whose layer names differ.
- **Opening a track is the SDK's to hold to the catalog.** That refusal guards the old mix. The rebuilt
  game makes a new mix and adds each track to it, which is another call, and a loader that opened the
  store's old two-layer track under the same name would send the volume said for `BOSS`, now the third
  layer, nowhere or to another recording. So the catalog holds each track's layer names in their order
  beside its constants, and when the SDK adds a track to a mix it compares them with the names `AUDIO`
  [reads back in order](../AUDIO/DESIGN.md#what-audio-provides) for the cooked track. A difference is a
  startup refusal with a code, naming the track, the catalog's list and the store's, and the command
  that cooks the store again. So in the rebuilt game each constant reaches the recording of its name,
  the one put in included.
- A test reads each layer's volume from `screen.music()`.

```ron
// assets/music/night.music.ron, beside its four recordings
Music(loop_from: 12.0, layers: ["calm.ogg", "hunt.ogg", "horde.ogg", "boss.ogg"])
```

```rust
fn score(mut music: Screen<Music>, fight: Res<Fight>) {
    use art::music::night::{BOSS, HORDE, HUNT};
    let heat = fight.heat.f32();                       // 0 at rest, 1 at the worst of it
    let ramp = |x: f32, from: f32, to: f32| ((x - from) / (to - from)).clamp(0.0, 1.0);
    music.track = art::music::NIGHT;                   // its first layer, calm, always sounds
    music.layer(HUNT, ramp(heat, 0.2, 0.4));
    music.layer(HORDE, ramp(heat, 0.5, 0.7));
    music.layer(BOSS, if fight.boss { 1.0 } else { 0.0 });
}
```

## Worked examples

These are real games against the proposed API, and the evidence that [the core](#the-core) reads as a game.
[What a builder may change](#what-a-builder-may-change) says how far a builder may depart from them. Every call
they make has its name in [the reference](#the-reference). Example G uses two entries of
[the extension map](#the-extension-map) that the first release builds, 3D space and gamepads, and says where.

### A. A first 2D game

Rockfall: steer a ship under falling rocks. The first page of the guide ends with a program of about 30
lines: `main`, a `play` scene of two lines (its camera and its players' line), and a `rules` block that holds
the `Pilot` map, `ship` and `steer_ship`, exactly as they stand below. The ship already answers the keys and a
drag on a phone, a second player gets a ship of their own beside it, and `cargo play --record` already
records a run that replays in Chrome. The second page adds the rocks, the score and the end. This is the
whole game, still one file:

```rust
use rules::*;
use thrum::prelude::*;

fn main() -> thrum::Result {
    game().run()
}

/// One value that `main` runs and a test steps.
pub fn game() -> Game {
    Game::new("Rockfall")
        .add(rules_module!(crate::rules))
        .prefab(ROCK, (Shape2d::circle(0.6).color(Color::GREY), Collider2d::circle(0.6).on(ROCKS)))
        .scene(play)
        .scene(game_over)
}

fn play(scene: &mut Scene<Play>) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::fit(24.0, 18.0));
    scene.resource(Score::default()); // a scene's resource starts afresh each time the scene is entered
    scene.players().spawn(ship).control(steer_ship);
    scene.rules((drop_rocks.every(seconds(0.4)), fall, crash));
    scene.each_frame(show_score);
}

/// What the world is and how it changes. Everything that changes the world lives in this block, and the
/// check holds it to numbers that agree on every device, so the game records, replays and goes online as it
/// stands. When the game grows, the block moves to `src/rules.rs` as it is.
mod rules {
    use thrum::prelude::*;

    pub const ROCKS: Layer = Layer::new("rocks");

    prefabs! {
        pub const ROCK: Prefab<Rock> = "rock"; // whoever spawns a rock says how fast it falls
    }

    #[derive(Scene, Default)]
    pub struct Play;

    /// A scene's fields are what it is entered with, so the score travels to the result.
    #[derive(Scene)]
    pub struct GameOver {
        pub dodged: u32,
    }

    #[derive(Actions)]
    pub struct Pilot {
        #[bind(Keys::A_D, Keys::LEFT_RIGHT, Touch::drag_x())]
        pub steer: Axis,
    }

    #[derive(Component)]
    pub struct Rock {
        pub fall_speed: Num,
    }

    #[derive(Resource, Default)]
    pub struct Score {
        pub dodged: u32,
    }

    pub fn ship(joined: Joined) -> impl Spawn {
        let x = joined.player.index() as i32 * 2;
        (Shape2d::triangle(1.0), Transform2d::at(x, -7), Collider2d::circle(0.5))
    }

    pub fn steer_ship(at: &mut Transform2d, pilot: &Pilot, tick: Tick) {
        at.position.x = (at.position.x + pilot.steer * 9.0 * tick.dt()).clamp(-11.5, 11.5);
    }

    pub fn drop_rocks(mut entities: Entities, mut random: Random) {
        let rock = Rock { fall_speed: random.between(num(4.0), num(9.0)) };
        entities.spawn(ROCK.with(rock).at(random.between(num(-11.5), num(11.5)), 10.0));
    }

    pub fn fall(
        mut rocks: Query<(Entity, &Rock, &mut Transform2d)>,
        mut entities: Entities,
        mut score: ResMut<Score>,
        tick: Tick,
    ) {
        for (rock, falling, at) in &mut rocks {
            at.position.y -= falling.fall_speed * tick.dt();
            if at.position.y < -10.0 && entities.despawn(rock) {
                score.dodged += 1;
            }
        }
    }

    /// Written after `steer_ship` and `fall`, so it tests the ships and the rocks where they are now. Every
    /// player's ship is asked, and the run ends for everyone when a rock reaches any of them.
    pub fn crash(ships: Query<Entity, With<Player>>, space: Space2d, score: Res<Score>, mut scenes: Scenes) {
        for ship in &ships {
            if space.touching(ship).on(ROCKS).any() {
                scenes.go_to(GameOver { dodged: score.dodged }); // the first request stands; a second is refused
            }
        }
    }
}

fn show_score(mut ui: Ui, score: Res<Score>) {
    ui.top_left(|ui| ui.text(format!("Dodged {}", score.dodged)));
}

fn game_over(scene: &mut Scene<GameOver>) {
    scene.background(Color::NIGHT);
    scene.accepts::<Play>(); // this scene's screen may ask for a new run
    scene.each_frame(show_result);
}

fn show_result(mut ui: Ui, over: Res<GameOver>, mut request: Request) {
    ui.modal("Game over", |ui| {
        ui.text(format!("You dodged {} rocks.", over.dodged));
        if ui.button("Play again").clicked() {
            request.scene(Play); // Enter, a click and a tap all press the button
        }
    });
}

#[test]
fn a_rock_that_reaches_the_ship_ends_the_run() -> thrum::Result {
    let mut game = game().test()?; // every startup check runs here, and a failed one is this error
    let ship = game.character(Player::FIRST)?;
    let at = game.get::<Transform2d>(ship)?.position;
    game.spawn(ROCK.with(Rock { fall_speed: num(6.0) }).at(at.x, at.y + 3.0))?;

    game.step_until(seconds(2), |game| Ok(game.in_scene::<GameOver>()))?;

    assert_eq!(game.scene::<GameOver>()?.dodged, 0);
    Ok(())
}
```

What the reader did not write: a window, a device, a clock, a schedule, component registration, interpolation
between ticks, sprite batching, a web page, or a line for Chrome. `cargo play` opens it on the Mac and
`cargo play --web` serves it to Chrome. It needs no art: shapes draw with no asset. `game_over` has no camera:
a scene without one shows its background and its interface and draws nothing else. The result modal
opens an exclusive focus scope. Its only button, Play again, receives initial focus. After the result
is submitted, Enter activates that button through GAME-UI's default binding.

The one piece of structure is the `rules` block, and it is the SDK's first sentence written down: rules
change the world, and everything outside the block only shows it. A rule left outside it is named at startup
with the step to take, so a first game cannot run unchecked by accident.

### B. A first 3D scene

A ball you roll round a cooked, textured rock, on lit ground under the physical sky, with Sun sliders. The
first page of the 3D guide ends with it, so the first thing a reader does in 3D is steer. The rock turns, and
the example teaches the one question a maker asks of every value: can it affect play?

```rust
use rules::*;
use thrum::prelude::*;

fn main() -> thrum::Result {
    Game::new("Thrum starter")
        .add(rules_module!(crate::rules))
        .local_settings::<Sun>()
        .scene(clearing)
        .run()
}

/// Where the Sun stands is this screen's own, so these are local settings and may be plain `f32`.
#[derive(Settings)]
struct Sun {
    #[slider(-8.0..=60.0, default = 25.0, step = 0.5, unit = "°", label = "Sun elevation")]
    elevation: f32,
    #[slider(0.0..=360.0, default = 150.0, step = 1.0, unit = "°", label = "Sun azimuth")]
    azimuth: f32,
}

fn clearing(scene: &mut Scene) {
    scene.sky(Sky::clear());
    scene.ground(Ground::flat());
    scene.camera(Camera3d::following_my_character().offset(0.0, 2.0, 6.0).damping(seconds(0.2)));
    scene.on_enter(place_rock);
    scene.players().spawn(ball).control(roll);
    scene.each_frame((move_sun, turn_rock));
}

/// What the world is and how it changes, checked to agree on every device.
mod rules {
    use crate::art; // the asset catalog, which the check builds beside this block
    use thrum::prelude::*;

    #[derive(Actions)]
    pub struct Drive {
        #[bind(Keys::WASD, Keys::ARROWS, Touch::stick())]
        pub go: Stick,
    }

    #[derive(Component)]
    pub struct Rock;

    pub fn place_rock(mut entities: Entities) {
        let granite = Material::textured(art::materials::GRANITE);
        entities.spawn((Rock, Model::new(art::meshes::ROCK).material(granite), Transform3d::at(0.0, 0.0, 0.0)));
    }

    /// One ball for each player. A built-in sphere needs no asset.
    pub fn ball(joined: Joined) -> impl Spawn {
        let x = joined.player.index() as i32 * 2;
        (Model::sphere().material(Material::metal(Color::GOLD)), Transform3d::at(x, 0.5, 4))
    }

    /// Runs once a tick for each player's ball, with that player's input. A stick pushed up is forward, which is −z.
    pub fn roll(at: &mut Transform3d, drive: &Drive, tick: Tick) {
        at.position += vec3(drive.go.x, 0.0, -drive.go.y) * 4.0 * tick.dt();
    }
}

fn move_sun(mut sky: Screen<Sky>, sun: Screen<Sun>) {
    sky.sun = SunAngle::degrees(sun.elevation, sun.azimuth);
}

/// The turn is for show: nothing in the game depends on it. So it belongs to this screen, is worked out for
/// each picture, and uses ordinary floats.
fn turn_rock(rock: Single<Entity, With<Rock>>, mut shown: Shown<Model>, frame: Frame) {
    shown.of(*rock).turn_y(Angle::turns(0.1 * frame.seconds()));
}
```

When the turn matters to play, because it aims a light a guard looks along, it is world state, a rule writes
it, and it uses the numbers that agree on every device:

```rust
#[derive(Component)]
struct Turns {
    per_second: Angle,
}

fn turn(mut things: Query<(&Turns, &mut Transform3d)>, tick: Tick) {
    for (turns, mut at) in &mut things {
        at.turn_y(turns.per_second * tick.dt());
    }
}
```

The sky, the Sun's light and shadows, exposure, tone mapping, reconstruction and the governor are the engine's
defaults. The two sliders appear in the Mac panel and on the Chrome page, a parameter file sets them, and the
profiler is a toggle beside them. Either way the rock turns smoothly between ticks and its shadow turns with
it. The ball is moved by a control function that writes its place and nothing else, so on the guide's first
page it rolls through the rock, and the guide says so. The next page gives the scene
[3D space](#3d-space-and-a-kinematic-character), and the rock stops the ball (WP17). `art` is
[the typed asset catalog](#10-content-assets-saves-and-settings), which `cargo play` writes from `assets/`.

The starter's rules are in its `rules` block from the first line, as the `3d` template's are in
`src/rules.rs`: `Drive`, `Rock`, `place_rock`, `ball` and `roll`. So with `.multiplayer(..)` and the standard lobby on the
game, as [example F](#f-the-same-game-online-with-bots) adds them, a friend's ball rolls beside yours and each
of you sees your own answer at once (O6): `roll` reads only what a match runs ahead. The guide's online page
gives the ball a hop, so what is run ahead leaves the ground plane and tilts, and WP5 and WP14 prove a 3D
match on it:

```rust
#[derive(Component, Default)]
struct Ball {
    rise: Num, // its speed upward
}

const GRAVITY: Num = num(18.0);

/// `hop: Button` is one more field of `Drive`, and `ball` spawns a `Ball::default()` with the model.
fn roll(at: &mut Transform3d, ball: &mut Ball, drive: &Drive, tick: Tick) {
    if drive.hop.pressed && at.position.y <= 0.5 {
        ball.rise = num(6.0);
    }
    ball.rise -= GRAVITY * tick.dt();
    let velocity = vec3(drive.go.x * 4.0, ball.rise, -drive.go.y * 4.0);
    at.position += velocity * tick.dt();
    if at.position.y <= 0.5 {
        at.position.y = num(0.5); // on the ground again
        ball.rise = num(0.0);
    } else {
        at.face(velocity); // in the air it noses up as it rises and down as it falls
    }
}
```

### C. A slice of the V1 showcase

The exit scene: the cooked valley, 10,000 entities of which 1,500 drift, six stops and the hour of the day.

```rust
fn valley(scene: &mut Scene) {
    scene.sky(Sky::clear());
    scene.place(Model::new(art::meshes::VALLEY).material(Material::textured(art::materials::GROUND)));
    scene.camera(STOPS[0].camera());
    scene.resource(Tour::default());
    scene.on_enter(populate); // 10,000 spawns from `layout::PROPS`, 1,500 of them `.with(Drifts { .. })`
    scene.rules((drift, tour)); // `tour` moves on a stop when any player presses `next_stop`
    scene.each_frame((sun_follows_hour, fly_to_stop)); // the hour is a local setting, as example B's Sun is
}

fn drift(mut movers: Query<(&Drifts, &mut Transform3d)>, tick: Tick) {
    movers.par_each(|(drifts, mut at)| {
        let turn = drifts.starts_at + drifts.per_second * tick.seconds();
        at.position = drifts.around + turn.direction_xz() * drifts.radius;
    });
}

fn fly_to_stop(mut camera: Screen<Camera3d>, tour: Res<Tour>) {
    camera.ease_to(STOPS[tour.stop as usize].camera(), seconds(1.2));
}
```

`STOPS` and `layout` are the game's own data, and `layout::PROPS` is a table of prefabs. The valley is placed,
not spawned: it has no gameplay identity, so the scene describes it once and the engine draws it by its
cheapest path. A prop is the same `Model` and material on an entity. The 8,500 that no rule writes cost nothing
after they are placed, and `par_each` spreads the movers over the engine's worker threads. GPU culling, cooked
mesh rows, the recipe for this Mac and the Chrome build are not in the game's code at all.

### D. A precision platformer

Skylark: run, jump with coyote time and a buffered jump, die on spikes, restart at the flag you last touched.
Levels are content: adding one is a file. `src/rules.rs` is the game, and it is [checked](#8-numbers) to give
the same run on every device.

```rust
// src/rules.rs
use thrum::prelude::*;

#[derive(Actions)]
pub struct Controls {
    #[bind(Keys::A_D, Keys::LEFT_RIGHT, Touch::stick_x())]
    pub run: Axis,
    #[bind(Key::Space, Touch::button("Jump"))]
    pub jump: Button,
}

/// "Play the next level" is a value: `scenes.go_to(Level { def: next })`.
#[derive(Scene)]
pub struct Level {
    pub def: Id<LevelDef>,
}

#[derive(Scene)]
pub struct Cleared {
    pub level: Id<LevelDef>,
    pub time: Seconds,
}

/// One file under `assets/content/levels/` for each level.
#[derive(Content)]
pub struct LevelDef {
    pub name: String,
    pub tiles: Tilemap,
    pub par: Seconds,
    pub next: Option<Id<LevelDef>>, // checked when the game starts: it names a level that exists
}

#[derive(Component, Default)]
pub struct Hero {
    pub velocity: Vec2,
    pub on_floor: bool,
    pub coyote: Timer,        // still allowed to jump, just after leaving the ground
    pub buffered_jump: Timer, // a jump pressed just before landing
    pub checkpoint: Vec2,
    pub dying: Timer,         // each hero's own, so one hero's fall never stops another's run
}

/// The whole match plays with one feel: the host's panel sets it and the rules read it.
#[derive(Settings)]
pub struct Feel {
    #[slider(4.0..=14.0, default = 9.0, label = "Run speed")]
    pub run_speed: Num,
    #[slider(8.0..=24.0, default = 16.0, label = "Jump speed")]
    pub jump_speed: Num,
    #[slider(20.0..=80.0, default = 48.0, label = "Gravity")]
    pub gravity: Num,
}

#[derive(Event)]
pub struct Jumped {
    pub at: Vec2,
}

pub const TERRAIN: Layer = Layer::new("terrain");
pub const SPIKES: Layer = Layer::new("spikes");
pub const COINS: Layer = Layer::new("coins");
pub const START: Mark = Mark::new("start");
pub const FLAG: Mark = Mark::new("flag");

prefabs! {
    pub const HERO: Prefab = "hero";
    pub const COIN: Prefab = "coin";
}

// A level the code names. Startup checks it against the files, as it checks a prefab's name.
ids! {
    pub const ROOFTOPS: Id<LevelDef> = "rooftops";
}

pub fn prefabs(game: Game) -> Game {
    let body = Collider2d::rect(0.8, 1.4); // the hero's shape, written once: its move is given this collider
    game.prefab(HERO, (Hero::default(), Sprite::new(art::hero::SHEET).layer(2), body))
        .prefab(COIN, (Sprite::new(art::pickups::COIN), Collider2d::circle(0.3).on(COINS)))
}

pub fn level(scene: &mut Scene<Level>) {
    scene.tiles(
        Tileset::new(art::TILES)
            .solid('#', TERRAIN)
            .solid('^', SPIKES)
            .spawns('o', COIN)
            .marks('@', START)
            .marks('F', FLAG),
    );
    scene.on_enter(build_level);
    scene.players().spawn(hero_at_start).control(run_and_jump);
    scene.rules((collect_coins, touch_flags, reach_the_end));
}

fn build_level(level: Res<Level>, levels: Content<LevelDef>, mut tiles: LevelMut2d) {
    tiles.load(&levels.get(level.def).tiles); // the solid tiles, the coins and the marks, from the file
}

fn hero_at_start(tiles: Level2d) -> impl Spawn {
    let start = tiles.mark(START);
    HERO.with(Hero { checkpoint: start, ..Hero::default() }).at_point(start)
}

/// The hero's whole movement, its death included. Everything it reads is something a match can run ahead
/// with: the hero, its player's controls, the tick, the shared feel and the level's fixed collision. Dying is
/// the hero's own `Timer`, not a phase of the scene, so with a second player this function does not change.
fn run_and_jump(
    hero: &mut Hero,
    at: &mut Transform2d,
    body: &Collider2d,
    controls: &Controls,
    feel: Res<Feel>,
    tiles: Level2d,
    mut jumped: Emit<Jumped>,
    tick: Tick,
) {
    if hero.dying.running(tick) {
        return; // 0.6 seconds in which this hero is not steered
    }
    if hero.dying.finished(tick) {
        hero.dying.clear();
        hero.velocity = Vec2::ZERO;
        at.teleport(hero.checkpoint); // a cut: no picture shows the hero part-way between the two places
    }

    hero.velocity.x = controls.run * feel.run_speed;
    hero.velocity.y -= feel.gravity * tick.dt();

    if controls.jump.pressed {
        hero.buffered_jump.start(tick, seconds(0.1));
    }
    if hero.buffered_jump.running(tick) && hero.coyote.running(tick) {
        hero.velocity.y = feel.jump_speed;
        hero.buffered_jump.clear();
        hero.coyote.clear();
        jumped.send(Jumped { at: at.position });
    }
    if controls.jump.released && hero.velocity.y > 0.0 {
        hero.velocity.y *= 0.5; // let go early for a short hop
    }

    let moved = tiles.move_shape(at.position, body, hero.velocity * tick.dt()).on(TERRAIN);
    at.follow(&moved); // where the move ended, by the path it took: a slide is two legs, not one straight line
    hero.velocity = moved.slide(hero.velocity); // what a wall, a floor or a ceiling stopped is gone
    hero.on_floor = moved.on_floor();
    if hero.on_floor {
        hero.coyote.start(tick, seconds(0.1)); // six ticks
    }
    if tiles.touching(at.position, body).on(SPIKES).any() {
        hero.dying.start(tick, seconds(0.6));
    }
}

/// Written after the heroes' line, so a hero who touched spikes in the tick they reached the end has died.
fn reach_the_end(
    heroes: Query<(&Hero, &Transform2d)>,
    level: Res<Level>,
    tiles: Level2d,
    mut scenes: Scenes,
    tick: Tick,
) {
    let end = tiles.bounds().max.x - 1.0;
    if heroes.iter().any(|(hero, at)| !hero.dying.running(tick) && at.position.x > end) {
        scenes.go_to(Cleared { level: level.def, time: tick.in_scene() });
    }
}
```

`Run` is a scene resource with the coin count, registered in `level` in the full game. `Cleared`'s enter
function writes the time into `Records` when it beats the best, so a best time is recorded only by a tick whose
one transition was the clear. Nothing here asks which hero or how many: every rule, and every frame function
below, walks the heroes there are, so hosting this game with a friend changes no line (K3). A level is a file:

```ron
// assets/content/levels/rooftops.ron
LevelDef(
    name: "Rooftops",
    par: 42.5,
    next: Some("foundry"),
    tiles: [
        "                          F      ",
        "        o o       #####  ###     ",
        " @    #####   ^^             o   ",
        "########################   ######",
    ],
)
```

What this screen shows is another file. Nothing in it can change a run:

```rust
// src/screens.rs
use crate::rules::*;
use thrum::prelude::*;

/// Keys only this screen cares about. They never travel to the rules or to another player.
#[derive(LocalActions)]
pub struct Menu {
    #[bind(Key::Escape, Touch::button("II"))]
    pub pause: Button,
}

pub fn level(scene: &mut Scene<Level>) {
    scene.camera(Camera2d::fit_height(14.0).following_my_character().damping(seconds(0.15)).inside_level());
    scene.backdrop(Backdrop::new(art::SKYLINE).parallax(0.3));
    scene.accepts::<Level>(); // the pause menu may restart the level
    scene.each_frame((animate_hero, dust_on_jump, show_clock, pause_menu));
}

/// A frame function reads the tick, so the clock on screen is the run's own time, and it stands in a pause.
fn show_clock(mut ui: Ui, tick: Tick) {
    ui.top_right(|ui| ui.time(tick.in_scene()));
}

/// Which clip plays is this screen's choice, so it is made here and not kept in the world. Every hero is
/// dressed from its own state, so with two players one hero falls while the other runs on.
fn animate_hero(heroes: Query<(Entity, &Hero)>, mut shown: Shown<Sprite>, tick: Tick) {
    for (entity, hero) in &heroes {
        let clip = if hero.dying.running(tick) {
            art::hero::FALL
        } else if !hero.on_floor {
            art::hero::JUMP
        } else if hero.velocity.x != 0.0 {
            art::hero::RUN
        } else {
            art::hero::IDLE
        };
        shown.of(entity).play(clip).flip_x(hero.velocity.x < 0.0);
    }
}

fn dust_on_jump(jumped: Events<Jumped>, mut draw: Draw2d) {
    for jump in jumped.read() {
        draw.burst(art::effects::DUST, jump.at);
    }
}

fn pause_menu(mut ui: Ui, mut pause: Pause, menu: MyInput<Menu>, level: Res<Level>, mut request: Request) {
    if menu.pause.pressed {
        pause.toggle(); // while paused no rule runs and the game's clock stands, so every timer waits, `dying` too
    }
    if !pause.is_on() {
        return;
    }
    ui.modal("Paused", |ui| {
        if ui.button("Resume").clicked() {
            pause.off();
        }
        if ui.button("Restart level").clicked() {
            request.scene(Level { def: level.def }); // admitted under the pause, and the change of scene ends it
        }
    });
}
```

`src/lib.rs` holds `game()`: `Game::new("Skylark").add(rules_module!(crate::rules))` with `.settings::<rules::Feel>()`,
`.content::<rules::LevelDef>("levels")`, `.saved::<rules::Records>(Slot::new("records"))` for best times,
`.add(rules::prefabs)` and three scenes, each a pair such as `.scene((rules::level, screens::level))`. `main`
runs it. `collect_coins` and `touch_flags` are a few lines each, as example E's `collect_gems` is.

The feel of a platformer is proved without a window, and a whole level stays beatable:

```rust
#[test]
fn a_jump_just_after_the_ledge_still_jumps() -> thrum::Result {
    let (mut game, hero) = hero_just_off_the_ledge()?;
    game.step_ticks(2)?; // in the air, inside the six ticks of coyote time
    game.press(Controls::JUMP);
    game.step()?;

    assert!(game.get::<Hero>(hero)?.velocity.y > 0.0);
    Ok(())
}

/// Without this one, a hero who could jump from anywhere in the air would pass the test above.
#[test]
fn a_jump_after_the_coyote_time_does_not_jump() -> thrum::Result {
    let (mut game, hero) = hero_just_off_the_ledge()?;
    game.step_ticks(8)?; // in the air, past the six ticks
    game.press(Controls::JUMP);
    game.step()?;

    let hero = game.get::<Hero>(hero)?;
    assert!(!hero.on_floor && hero.velocity.y < 0.0); // still falling
    Ok(())
}

/// The hero has run off the first roof and this is its first tick in the air.
fn hero_just_off_the_ledge() -> thrum::Result<(TestGame, Entity)> {
    let mut game = game().test_in(Level { def: ROOFTOPS })?;
    let hero = game.character(Player::FIRST)?;
    game.set(hero, Transform2d::at(5.5, 2.7))?; // the last tile of the first roof
    game.steer(Controls::RUN, 1.0);
    game.step_until(seconds(1), |game| Ok(!game.get::<Hero>(hero)?.on_floor))?;
    Ok((game, hero))
}

/// Recorded once with `cargo play --record tests/runs/rooftops.run`. It fails when a change to the jump or
/// to the level means the recorded run no longer reaches the end.
#[test]
fn rooftops_is_still_beatable() -> thrum::Result {
    let mut game = game().test()?;
    game.play_recording("tests/runs/rooftops.run")?;
    assert!(game.in_scene::<Cleared>());
    Ok(())
}
```

### E. The swarm game's core loop

A hero for each player holds out against a growing crowd, with attacks that fire by themselves and a choice of
upgrade between waves.

```rust
// src/rules.rs: the run. It gives the same result on every player's machine.
use thrum::prelude::*;

#[derive(Actions)]
pub struct Steer {
    #[bind(Keys::WASD, Keys::ARROWS, Touch::stick())]
    pub walk: Stick,
}

pub const HEROES: Layer = Layer::new("heroes");
pub const ENEMIES: Layer = Layer::new("enemies");
pub const GEMS: Layer = Layer::new("gems");

// Names are declared together, so a name with no definition is found when the game starts.
prefabs! {
    pub const HERO: Prefab = "hero";
    pub const BAT: Prefab = "bat";
    pub const ELITE_BAT: Prefab = "elite bat";
    pub const GEM: Prefab = "gem";
    pub const SHOT: Prefab<(Shot, Velocity)> = "shot"; // the hero that fires it gives these
}

#[derive(Scene, Default)]
pub struct Arena;

#[derive(Scene)]
pub struct Ended {
    pub won: bool,
    pub wave: u32,
}

#[derive(Phase)]
pub enum Stage {
    Gathering,
    Wave,
    Intermission,
}

#[derive(Component)]
pub struct Hero {
    pub fire: Cooldown,
    pub fire_every: Seconds,
    pub damage: i32,
}
#[derive(Component)]
pub struct Enemy;
#[derive(Component)]
pub struct Shot {
    pub damage: i32,
    pub fades: Timer,
}
#[derive(Component)]
pub struct Gem;
#[derive(Component)]
pub struct Velocity(pub Vec2);
#[derive(Component)]
pub struct Health(pub i32);

impl Health {
    pub fn hurt(&mut self, by: i32) {
        self.0 = (self.0 - by).max(0);
    }
    pub fn is_spent(&self) -> bool {
        self.0 == 0
    }
}

#[derive(Resource, Default)]
pub struct Run {
    pub wave: u32,
    pub gems: u32,
}

#[derive(Event)]
pub struct EnemyDied {
    pub at: Vec2,
}

#[derive(Data)]
pub enum Upgrade {
    FasterFire,
    MoreDamage,
    Heal,
}

pub fn prefabs(game: Game) -> Game {
    let hero = Hero { fire: Cooldown::READY, fire_every: seconds(0.4), damage: 1 };
    let knight = Sprite::new(art::heroes::KNIGHT).layer(2);
    let bat = Sprite::new(art::enemies::BAT).layer(1);
    game.prefab(HERO, (hero, Health(100), knight, Collider2d::circle(0.5).on(HEROES)))
        .prefab(BAT, (Enemy, Health(3), Velocity(Vec2::ZERO), bat, Collider2d::circle(0.35).on(ENEMIES)))
        .prefab(ELITE_BAT, BAT.variant().with(Health(8)).tweak(|sprite: &mut Sprite| sprite.tint = Color::GOLD))
        .prefab(GEM, (Gem, Sprite::new(art::pickups::GEM), Collider2d::circle(0.3).on(GEMS)))
        .prefab(SHOT, (Sprite::new(art::shots::BOLT).layer(3).glow(0.5), Collider2d::circle(0.15)))
}

/// One tick of the arena, top to bottom.
pub fn arena(scene: &mut Scene<Arena>) {
    scene.space2d(Space2d::cells(4.0)); // part of the rules, so the same for every player
    scene.resource(Run::default());
    scene.players().spawn(hero_in_line).control(move_hero);
    scene.phases(Stage::Gathering);
    scene.phase(Stage::Gathering).lasts(seconds(3)).then(Stage::Wave);
    scene.phase(Stage::Wave)
        .lasts(seconds(60))
        .then(Stage::Intermission)
        .on_enter(next_wave)
        .rules((
            spawn_enemies.every(seconds(1)),
            steer_enemies,
            fire_at_nearest,
            move_bodies,
            enemies_hurt_heroes,
            shots_hit,
            enemies_die,
            collect_gems,
            heroes_fall,
        ))
        .on_exit(clear_enemies);
    scene.phase(Stage::Intermission)
        .lasts(seconds(15))
        .then(Stage::Wave)
        .on_enter(offer_upgrades)
        // Only its clock ends the intermission, and a clock stands through a pause, so an answer is always
        // read here. A game that can leave this phase under a pause writes `scene.rules(take_upgrades)`.
        .rules(take_upgrades);
}

fn hero_in_line(joined: Joined) -> impl Spawn {
    HERO.at(joined.player.index() as i32 * 3 - 4, 0)
}

/// A hero's whole movement: the hero, its player's input and the tick. In a match the local player's hero
/// runs ahead with it and answers at once.
fn move_hero(at: &mut Transform2d, steer: &Steer, tick: Tick) {
    at.position = (at.position + steer.walk * 6.0 * tick.dt()).clamp_to(ARENA);
}

/// Runs as the wave phase is entered. A request made while a transition lands is the next tick's first
/// request, so after the last wave the arena ends one tick later, and no rule of that tick can ask first.
fn next_wave(mut run: ResMut<Run>, mut scenes: Scenes) {
    if run.wave == LAST_WAVE {
        scenes.go_to(Ended { won: true, wave: run.wave });
    } else {
        run.wave += 1;
    }
}

/// Once a second while the wave lasts: a bat for each hero, times the wave's number.
fn spawn_enemies(run: Res<Run>, heroes: Query<&Transform2d, With<Hero>>, mut entities: Entities, mut random: Random) {
    for _ in 0..run.wave * heroes.count() {
        let Some(near) = random.pick(&heroes) else { return };
        let bat = if random.chance(0.1) { ELITE_BAT } else { BAT };
        entities.spawn(bat.at_point(near.position + random.direction() * 30.0));
    }
}

fn steer_enemies(mut enemies: Query<(Entity, &Transform2d, &mut Velocity), With<Enemy>>, space: Space2d) {
    enemies.par_each(|(me, at, mut velocity)| {
        // The heroes are a layer of their own, so this looks at four colliders and not at the crowd.
        let Some(hero) = space.nearest(at.position).on(HEROES).first() else { return };
        let chase = (hero.position - at.position).normalized_or_zero();
        let mut apart = Vec2::ZERO;
        for other in space.within(at.position, 1.0).on(ENEMIES).except(me) {
            let away = at.position - other.position;
            apart += away / away.length_squared().max(0.02);
        }
        velocity.0 = (chase * 2.5 + apart * 0.6).clamp_length(3.0);
    });
}

fn fire_at_nearest(mut heroes: Query<(&mut Hero, &Transform2d)>, space: Space2d, mut entities: Entities, tick: Tick) {
    for (mut hero, at) in &mut heroes {
        let Some(target) = space.nearest(at.position).on(ENEMIES).within(12.0).first() else { continue };
        let every = hero.fire_every;
        if !hero.fire.take(tick, every) {
            continue; // each hero keeps its own time, so a late joiner does not fire in step with the rest
        }
        let aim = (target.position - at.position).normalized_or_zero();
        let shot = Shot { damage: hero.damage, fades: Timer::after(tick, seconds(1.5)) };
        entities.spawn(SHOT.with((shot, Velocity(aim * 18.0))).at_point(at.position));
    }
}

// `move_bodies` adds each body's velocity to its place under one `par_each`, and `enemies_hurt_heroes`
// takes one health from a hero for each enemy that `space.touching(hero).on(ENEMIES)` finds.

fn shots_hit(
    shots: Query<(Entity, &Shot)>,
    mut enemies: Query<&mut Health, With<Enemy>>,
    space: Space2d,
    mut entities: Entities,
    tick: Tick,
) {
    for (shot, hit) in &shots {
        // The path the shot took this tick against the path each bat took, so a fast shot cannot pass
        // through a bat between two ticks. A shot fired this tick starts where it was spawned.
        if let Some(struck) = space.motion_of(shot).sweep().on(ENEMIES).first_hit() {
            if let Some(mut health) = enemies.get_mut(struck.entity) {
                health.hurt(hit.damage);
            }
            entities.despawn(shot);
        } else if hit.fades.finished(tick) {
            entities.despawn(shot);
        }
    }
}

fn enemies_die(
    enemies: Query<(Entity, &Health, &Transform2d), With<Enemy>>,
    mut entities: Entities,
    mut died: Emit<EnemyDied>,
) {
    for (enemy, health, at) in &enemies {
        if health.is_spent() && entities.despawn(enemy) {
            entities.spawn(GEM.at_point(at.position));
            died.send(EnemyDied { at: at.position });
        }
    }
}

/// The gems `enemies_die` just dropped are already here: its spawns landed when it finished.
fn collect_gems(
    heroes: Query<&Transform2d, With<Hero>>,
    space: Space2d,
    mut entities: Entities,
    mut run: ResMut<Run>,
) {
    for hero in &heroes {
        for gem in space.within(hero.position, 1.5).on(GEMS) {
            if entities.despawn(gem.entity) {
                run.gems += 1; // `despawn` is false when another hero took this gem in the same tick
            }
        }
    }
}

fn heroes_fall(heroes: Query<&Health, With<Hero>>, run: Res<Run>, mut scenes: Scenes) {
    if !heroes.is_empty() && heroes.iter().all(Health::is_spent) {
        scenes.go_to(Ended { won: false, wave: run.wave });
    }
}

fn clear_enemies(enemies: Query<Entity, With<Enemy>>, mut entities: Entities) {
    for enemy in &enemies {
        entities.despawn(enemy);
    }
}

/// Each player is asked once in each intermission. The offer is world state, so the cards come back after a
/// lost connection, and an answer that arrives after the wave has started is dropped with the offer.
fn offer_upgrades(mut offers: Offers<Upgrade>) {
    let choices = [Upgrade::FasterFire, Upgrade::MoreDamage, Upgrade::Heal];
    offers.open(Offer::to_each_player().choices(choices).until_phase_ends());
}

fn take_upgrades(mut offers: Offers<Upgrade>, mut heroes: Query<(&mut Hero, &mut Health)>) {
    for answer in offers.accept() {
        let Some((mut hero, mut health)) = heroes.of_player(answer.player) else { continue };
        match answer.choice {
            Upgrade::FasterFire => hero.fire_every = hero.fire_every * 0.85,
            Upgrade::MoreDamage => hero.damage += 1,
            Upgrade::Heal => *health = Health(100),
        }
    }
}
```

```rust
// src/screens.rs: what each player sees. Nothing in this file can change the run.
use crate::rules::*;
use thrum::prelude::*;

pub fn arena(scene: &mut Scene<Arena>) {
    scene.background(Color::rgb(0.05, 0.06, 0.08));
    scene.camera(Camera2d::fit_height(40.0).following_my_character());
    scene.each_frame((pop_where_enemies_die, status, upgrade_cards));
}

fn pop_where_enemies_die(died: Events<EnemyDied>, mut draw: Draw2d) {
    for death in died.read() {
        draw.burst(art::effects::POP, death.at);
    }
}

fn status(mut ui: Ui, run: Res<Run>, heroes: Query<(&Player, &Health), With<Hero>>, me: Me) {
    ui.top_left(|ui| {
        for (player, health) in &heroes {
            ui.bar(health.0 as f32 / 100.0).mine(*player == me.player());
        }
    });
    ui.top_center(|ui| ui.text(format!("Wave {}", run.wave)));
    ui.top_right(|ui| ui.text(format!("{} gems", run.gems)));
}

fn upgrade_cards(mut ui: Ui, mut offer: MyOffer<Upgrade>) {
    // From the world: it stays until this player's answer lands. `open` is an owned copy, so `choose` is free.
    let Some(open) = offer.open() else { return };
    ui.modal("Choose an upgrade", |ui| {
        for upgrade in open.choices() {
            if ui.card(upgrade.name(), upgrade.blurb()).key(upgrade).chosen() {
                offer.choose(upgrade);
            }
        }
        ui.status(offer.status()); // "Sending…" until the host has taken the choice
    });
}
```

These cards come between waves, so a modal suits them. A game that deals cards in the middle of a fight
describes them in `ui.bottom_center` instead: outside a modal the walk stick stays the hero's, and each card
takes `.pressed_by(Cards::FIRST)`, a local action. Several level-ups in a second queue, oldest first.

The fight is proved with the real combat rules and no window. The test tells the two bats apart, so a weapon
that picked the first bat spawned would fail it:

```rust
#[derive(Scene, Default)]
struct Fight;

/// A scene is a function, so a test builds the one it needs from the game's own rules.
fn fight(scene: &mut Scene<Fight>) {
    scene.space2d(Space2d::cells(4.0));
    scene.players().spawn(HERO).control(move_hero);
    scene.rules((fire_at_nearest, move_bodies, shots_hit, enemies_die));
}

#[test]
fn a_hero_shoots_the_nearer_bat_first() -> thrum::Result {
    let mut game = Game::new("fight").add(prefabs).scene(fight).test()?;
    let far = game.spawn(BAT.at(-8.0, 0.0))?; // spawned first, and further away
    let near = game.spawn(BAT.at(3.0, 0.0))?;

    game.step_until(seconds(3), |game| Ok(!game.alive(near)))?;

    assert!(game.alive(far));
    assert_eq!(game.get::<Health>(far)?.0, 3);
    assert_eq!(game.count::<With<Gem>>(), 1);
    Ok(())
}
```

### F. The same game, online, with bots

No rule changes. The game says how many may play and takes the standard lobby:

```rust
pub fn game() -> Game {
    Game::new("Swarm")
        .add(rules_module!(crate::rules))
        .multiplayer(Multiplayer::players(1..=4))
        .lobby(Lobby::standard().starts(Arena))
        .add(rules::prefabs)
        .scene((rules::arena, screens::arena))
        .scene((rules::ended, screens::ended))
}
```

The standard lobby offers playing alone, hosting where this device can host, and joining from a link, a paste or
a launch argument. It shows the host a link to send, shows everyone who is here and how many may come, gives
*Start* to the host alone, and after a refused or closed match says why and offers to try again or go back.
`Lobby::standard().ready_up()` adds a ready mark each player sets for themselves, and `.host_panel(pick_arena)`
gives the host a panel of the game's own, whose choices the scene it starts is entered with. The lobby is an
ordinary scene on the match's clock, so a ready mark and a host's choice travel as any input does
([how](#11-multiplayer-an-opt-in-over-input-only-networking)). A game that wants its own screens uses
[`Session`](#11-multiplayer-an-opt-in-over-input-only-networking).

What made this possible is in the rules already: each player's hero is spawned by `scene.players()`, its
movement is a control function a match can run ahead, the upgrade is an offer, and the numbers agree on every
device. A game played alone is the same game with one player.

Alone, the arena's first tick has one player and one hero. With three friends in the lobby, four heroes stand
in a row on every machine. A friend who joins while a wave is running is sent the world as it stands, and
their hero is spawned at the tick they enter.

A bot is a player whose input a rule writes. Nothing else in the game knows it is not a person: it has a hero
from the same line of the scene, the same control function moves it, and it is offered the same upgrades, which
a rule answers for it.

```rust
pub fn arena(scene: &mut Scene<Arena>) {
    // ..as above, with two lines added before the players' line:
    scene.on_enter(fill_empty_seats);
    scene.rules(bots_flee); // written before the heroes move, so this tick's hero reads this tick's input
    scene.players().spawn(hero_in_line).control(move_hero);
    // ..and one rule added to the intermission, before `take_upgrades`:
    scene.phase(Stage::Intermission).rules((bots_choose, take_upgrades));
}

/// `PlayersMut` is the roster a rule may change. A frame function is given `Players`, which can only look.
fn fill_empty_seats(mut players: PlayersMut) {
    while players.count() < 4 && players.add_bot().is_some() {}
}

/// A bot's answer goes through the same check as a person's: once, for a choice it was offered.
fn bots_choose(mut offers: Offers<Upgrade>, players: Players, mut random: Random) {
    for bot in players.iter().filter(|player| players.status(*player) == PlayerStatus::Bot) {
        let Some(open) = offers.pending(bot) else { continue };
        if let Some(choice) = random.pick(open.choices()) {
            offers.answer_for(bot, open.offer, *choice);
        }
    }
}

fn bots_flee(mut bots: BotInputs<Steer>, heroes: Query<(&Player, &Transform2d), With<Hero>>, space: Space2d) {
    for (player, at) in &heroes {
        if !bots.is_bot(*player) {
            continue;
        }
        let nearest = space.nearest(at.position).on(ENEMIES).first();
        let away = nearest.map_or(Vec2::ZERO, |bat| (at.position - bat.position).normalized_or_zero());
        bots.set(*player, Steer { walk: Stick::toward(away) });
    }
}
```

**A person is never turned away for a bot.** A friend who joins this arena while bots fill it takes the
lowest seat a bot holds: in that tick the bot leaves as any player does, with its hero and its part in an open
offer, and the friend joins with a hero of their own. Seats, bots and joins are world state and admitted input,
so the host, the friend's machine and a replay agree ([seats](#5-players-actions-and-control)).

A match is proved in one process, in simulated time, with a slow link:

```rust
use thrum::TestMatch;

#[test]
fn a_late_joiner_gets_a_hero_that_answers_at_once() -> thrum::Result {
    let mut table = TestMatch::new(game)?;
    table.host().start()?; // presses *Start*, so the lobby enters the scene it `starts`
    table.step_for(seconds(5))?;

    let late = table.join(Link::delayed(millis(120)))?;
    table.step_for(seconds(1))?;
    let hero = table.peer(late).my_character()?;
    let before = table.peer(late).shown::<Pose2d>(hero)?.position.x;

    table.peer(late).steer(Steer::WALK, Stick::RIGHT);
    table.step_for(millis(50))?; // less than one trip to the host

    assert!(table.peer(late).shown::<Pose2d>(hero)?.position.x > before); // predicted on their own screen
    table.step_for(seconds(2))?;
    assert!(table.digests_agree()); // and every world is still the same world
    Ok(())
}
```

### G. A third-person 3D slice, on the extension map

Hollow Vale: walk a valley, carry a relic on your back, stay out of a warden's sight, alone or with a friend.
**This example uses entries of [the extension map](#the-extension-map) that the first release builds** (O8):
`Space3d`, `Level3d` and `move_shape` in [3D](#3d-space-and-a-kinematic-character), and
[the gamepad bindings](#gamepads). It is the 3D game the design leads to.

```rust
#[derive(Actions)]
pub struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK, Touch::stick())]
    pub go: Stick,
    /// Which way the player is looking. It is kept on their own machine at the frame rate, so the camera
    /// turns with no delay, and its latest value travels with each tick's input.
    #[bind(Mouse::look_x(), Pad::RIGHT_STICK_X)]
    pub look: Heading,
    #[bind(Key::E, Pad::SOUTH, Touch::button("Take"))]
    pub take: Button,
}

pub const BACK: Part = Part::new("back"); // a named place on the pilgrim, declared in its prefab

pub fn vale(scene: &mut Scene<Vale>) {
    scene.phases(Chapter::Arrival);
    scene.on_enter((load_the_valley, begin_or_resume)); // the ground and its solid models, from content; then the journey
    scene.players().spawn(PILGRIM).control(walk);
    scene.rules((take_or_set_down, wardens_look, wardens_move, wardens_catch));
}

/// The valley's ground and what stands on it, from content. Each solid thing is on the layer named here.
fn load_the_valley(vales: Content<ValeDef>, mut level: LevelMut3d) {
    let vale = vales.get(HOLLOW_VALE);
    level.load(&vale.terrain, TERRAIN); // the hills: drawn and stood on, on TERRAIN
    for boulder in &vale.boulders {
        level.add(Model::new(boulder.mesh), boulder.pose, SOLID); // drawn, and solid on SOLID
    }
}

/// "Forward" is away from the camera, and the camera's angle arrives as input. The pilgrim's own collider is
/// the shape that moves. Everything here is something a match runs ahead.
fn walk(
    at: &mut Transform3d,
    body: &mut Body,
    shape: &Collider3d,
    input: &Walk,
    tuning: Res<Tuning>,
    ground: Level3d,
    tick: Tick,
) {
    let forward = input.look.direction_xz();
    let wish = (forward * input.go.y + forward.right() * input.go.x) * tuning.walk_speed;
    body.velocity = vec3(wish.x, body.velocity.y - tuning.gravity * tick.dt(), wish.z);

    let moved = ground
        .move_shape(at.position, shape, body.velocity * tick.dt())
        .max_slope(Angle::degrees(40.0))
        .step_up(0.3)
        .on((TERRAIN, SOLID));
    at.follow(&moved);
    body.velocity = moved.slide(body.velocity);
    if wish != Vec3::ZERO {
        at.face(wish);
    }
}

fn take_or_set_down(
    pilgrims: Query<(Entity, &Player, &Transform3d), With<Pilgrim>>,
    inputs: Inputs<Walk>,
    space: Space3d,
    mut entities: Entities,
) {
    for (pilgrim, player, at) in &pilgrims {
        if !inputs.of(*player).take.pressed {
            continue;
        }
        let back = entities.part(pilgrim, BACK);
        if let Some(carried) = entities.children(back).next() {
            entities.detach(carried).keep_world(); // it stays where it is, on the ground
        } else if let Some(relic) = space.within(at.position, 1.8).on(RELICS).first() {
            entities.attach(relic.entity).to(back).keep_local(Transform3d::ORIGIN);
        }
    }
}

fn wardens_look(
    mut wardens: Query<(&Transform3d, &mut Mind), With<Warden>>,
    pilgrims: Query<&Transform3d, With<Pilgrim>>,
    space: Space3d,
    tuning: Res<Tuning>,
    tick: Tick,
) {
    for (at, mut mind) in &mut wardens {
        let eye = at.position + Vec3::UP * 1.6;
        for pilgrim in &pilgrims {
            let chest = pilgrim.position + Vec3::UP * 1.0;
            // One ray: a space meets the level too, so a hill hides a pilgrim as a boulder does.
            let hidden = space.ray(eye, chest).on((TERRAIN, SOLID)).first_hit().is_some();
            if eye.distance(chest) < tuning.sight && !hidden {
                *mind = Mind::Chasing { last_seen: pilgrim.position, gives_up: Timer::after(tick, seconds(4)) };
            }
        }
    }
}

pub fn vale_screen(scene: &mut Scene<Vale>) {
    scene.sky(Sky::clear());
    // The ground is the terrain `load_the_valley` loaded: drawn from the source the rules stand on.
    scene.camera(
        Camera3d::orbiting_my_character()
            .yaw(Walk::LOOK)
            .distance(6.5)
            .height(1.5)
            .damping(seconds(0.12))
            .avoiding((TERRAIN, SOLID)),
    );
    scene.each_frame((sun_follows_the_hour, journal, save_at_the_shrine));
}
```

A warden's state machine is an enum with timers in it (`Mind`), which rewinds and saves with the world. The
journey is saved at the shrine and resumed from the title screen, into the chapter it was saved in:

```rust
#[derive(Save)]
#[save(version = 2, from = ValeSaveV1)]
pub struct ValeSave {
    pub hour: Num,
    pub chapter: Chapter,
    pub chapter_clock: PhaseClock, // how long the chapter has run and how long it has left: `chapter.clock()`
    pub relics: Kept<(Relic, Transform3d)>, // each relic, by its prefab's stable name, where it lies
    pub wardens: Kept<(Warden, Mind, Transform3d)>, // each warden with its mind and its timers, asleep or awake
}

/// Reads the world at a committed tick and returns what to keep. It runs when a save is asked for.
pub fn capture(day: Res<Day>, chapter: Phase<Chapter>, keep: Keep) -> ValeSave {
    ValeSave {
        hour: day.hour,
        chapter: chapter.get(),
        chapter_clock: chapter.clock(),
        relics: keep.all(RELIC), // a relic on a pilgrim's back is kept where it stood in the world
        wardens: keep.all((WARDEN, NIGHT_WARDEN)),
    }
}

/// A save chosen on the title screen arrives here, as input to this tick.
fn begin_or_resume(
    restored: Restored<ValeSave>,
    mut chapter: PhaseMut<Chapter>,
    mut entities: Entities,
    mut day: ResMut<Day>,
) -> thrum::Result {
    match restored.get() {
        Some(save) => {
            // The chapter carries on with the clock it had. No chapter is entered, so its sting does not play
            // again, and its length is not asked for again, so it ends when it would have.
            chapter.resume(save.chapter, save.chapter_clock);
            day.hour = save.hour;
            entities.respawn(save); // every kept relic and warden, each from its prefab with what was kept
            Ok(())
        }
        None => new_journey(&mut entities, &mut day), // an error here refuses the tick: never half-entered
    }
}

// In the game: `.save::<ValeSave>(capture)`. The title screen shows *Continue* where
// `saves.peek::<ValeSave>(Slot::AUTO)` is `Loaded::Ready`, and asks with
// `request.scene(Vale).restoring::<ValeSave>(Slot::AUTO)`.
```

With a friend it is the same valley. The game says `.multiplayer(Multiplayer::players(1..=2))` and takes the
standard lobby, and no rule above changes (O6): `walk` reads only what a match runs ahead, so a guest's pilgrim
answers at once against the ground it stands on. [Example F's test](#f-the-same-game-online-with-bots) proves
it here with `shown::<Pose3d>` in place of `shown::<Pose2d>`.

## Research and selection

Bevy 0.20, Godot 4.6, Unity, Unreal's gameplay framework, Photon Fusion 2, macroquad, lightyear and bevy_ggrs
were each read for how a game's code is shaped, not for its features, and the owner's review of 26 November
compared the first design with seven of them line by line. Its findings are the decisions above. The choices
that give the core its shape, and what would change each:

1. **Plain-data components and rule functions, not objects with methods** (from Bevy, with its names: `Query`,
   `Res`, `With`, `Single`). Thrum's simulation is a fixed tick over registered state that is rewound,
   replayed, digested and shared by causes, and only state the engine can see whole can do that. Godot's state
   inside objects cannot. *It would change* if multiplayer and replay were dropped from the SDK's aims.
2. **One written order, with no schedule graph.** Bevy's graph finds parallelism between systems and is the
   largest source of surprises in Bevy code. Thrum's parallelism is inside a rule, where a crowd's cost is.
   *It would change* if a profile showed whole rules that could run side by side dominating a tick.
3. **What a rule did is what the next rule sees** (R2), in place of edits that land when a tick ends, which
   made a stomp, a pick-up and a wave's last clean-up each a tick late.
4. **Two kinds of function, told apart by type** (from Fusion's `FixedUpdateNetwork` and `Render`). A rule
   cannot take `Ui` and a frame function cannot take `ResMut<T>`, and each mistake is a compile error.
5. **Looks are components, and how one screen dresses them is not** (R6).
6. **One vocabulary for 2D and 3D, with the dimension in the name where the two differ.**
7. **Portable numbers in rules, floats on the screen** (D1, R4). `f32` everywhere for games played alone would
   make "turn on multiplayer" a rewrite and give up replay across devices.
8. **A scene is a type, a prefab and a layer are typed constants, and an action is a field**, so each is found
   by an editor's completion, checked by the compiler and named the same in a save, a recording and an error.
9. **The interface is described each frame and kept by the engine**, where current interface kits have settled
   (React, SwiftUI, Compose).
10. **One package, with a `rules` module checked by being built alone**, not a rule crate a first-time maker
    must learn a workspace for.
11. **A controlled character that a match runs ahead, and a confirmed world round it** (from Fusion's
    predicted controller and Factorio's latency hiding), not whole-world rollback, which `SESSION` measured at
    about 50 ms a correction for a crowd of 10,000. Unreal's separation of a player, their controller and
    their pawn gives a player who outlives their character and a bot that is a player.
12. **Only input travels** (from lightyear's and bevy_ggrs's deterministic replication), made the only way to
    write a rule and not bolted on afterwards.

## The system as it runs

### State and owners

| State | Owner | The SDK's part |
|---|---|---|
| Entities, components, resources, the tick, rewind, publication | `thrum-core` (G1, G2S) | Registers what the game's description names; adapts rule functions to registered systems; asks for the barrier after each |
| The rules profile, the digest, the 2D index, fixed collision and the character move; rigid bodies in 2D, their contacts and what sleeps (O14) | `SIM-2D` | `Num` and friends are its numbers; `Space2d` is its index, one for each layer; `Level2d` is its fixed collision. The SDK names the step, a body and a contact, and keeps no body state of its own |
| The 3D index, fixed collision from meshes and a heightfield, and the 3D character move | `SIM-3D`, a new module (O8) | `Space3d` is its index, one for each layer; `Level3d` is its fixed collision, built from the level's recipe |
| The mix, its voices and each target's sound output | `AUDIO`, a new module (O8) | `Audio`, the `Sound` look and `Screen<Music>` say what should be heard. Nothing heard is world state |
| The frame, the recipe, reconstruction, EDR, the governor | `APPLE-TILE`, `APPLE-PRESENTATION` | None. A game gets them by default |
| Sprite rows, sheets, the 2D scene | `RENDER-2D` | Maps `Sprite`, `Shape2d`, the tile layer and `Transform2d` to rows. For a cooked entity sprite, supplies its published pose pair at extraction and the frame function's resolved appearance for each picture. The GPU interpolates the endpoints at the same host alpha the function read. [RENDER-2D WP7](../RENDER-2D/DESIGN.md#3-sprite-rows) |
| Sky, Sun, air | `ATMOSPHERE` | `Sky` sets its inputs |
| Cooked products and live edits | `CONTENT-LOOP`, `COOKED-DRAW` | Resolves the catalog's names; gives an entity's `Model` its cooked mesh row and a placement to the cooked placement as built; cooks content files; in a game with 3D space, gives a running game no new mesh or terrain whose cooked collision differs from the one it started with |
| The 3D scene's entity rows and the passes that place them | `thrum-render` | Maps an entity's `Model`, its material and `Transform3d` to a row |
| Typed controls, parameter files, the profiler | `CREATOR` | `Settings` declares controls |
| The interface tree, events, fonts | `GAME-UI` | `Ui` keeps the tree |
| The device, recovery, the game contract | `HOST` | Implements the game contract once, for every game |
| The match, the roster, prediction | `SESSION`, over `TRANSPORT` | Implements the session's world once, and gives a control function to the predicted controller as its step |
| Which scene and phase run, the tick each was entered at and the transition asked for; the seats, with who is a bot and each button's last count; whether the game is paused, by whom, and the game's tick; open offers, and commands and answers waiting for a pause to end; the turn kept for each player's heading; the level's recipe, with each tile map's identity, origin and the sheet its load named, and the pieces that stand; each phase's clock; the lobby's setup; each player's profile; the pieces of a save being brought in, and the save a host with no window read before the first tick, until its lobby is left; which prefab each entity was spawned from; what a leaver's seat held, until the tick they left in ends; an offer's choices once they are drawn; how many times a function has run inside a tick at the game's tick, which no run outside a tick changes | The world, as resources and components the SDK registers | Keeps them as world state, so they are digested, rewound and sent to a late joiner |
| Events for the frame, effects under way, `Screen<T>` with the input context, `Shown<L>`, bindings with a pad's, the music and the sounds under way, the built collision of each recent level recipe, the path a followed move gave an entity until its tick ends | The SDK, as this screen's or this machine's state. It is not world state and is in no digest | The ring of recent ticks' events, each cursor, the count of this player's predicted emissions shown for each recent tick, the bursts still playing; on each machine, whether its screen shows the pause, which decides what its sampler counts, which `Player` the machine is and what its profile's slot last held |
| Saves and recordings | The SDK, in each target's storage | Runs the capture on the world as last committed, writes away from the tick, brings a save in as input, and keeps a profile's slot equal to what the world confirms for its own player, after a tick and after a baseline. It records each pass of the rules check against the rule sources' digest, in the game's build folder |
| Which matches are running, and each one's invite code | [`MATCH-HOSTING`](../MATCH-HOSTING/DESIGN.md)'s match service | Asks it for a match and for a code's ticket. Keeps this machine's ticket and the token of its stay in the target's storage |
| What a client of [the dev link](#the-dev-link) asked for, and the conditions put on this machine's link | The SDK, as this machine's state, in a game built with `dev` | Not world state, and in no digest. What a client changes in the world enters as input at a tick, what it reads of the world is copied between ticks from the world as last committed, and a local setting it sets stays that screen's |
| The game's scenes, rules, looks and content | The game | — |

Rules run on the world's own thread where the shell has one, as today. Frame functions never wait for them:
they read published pages, on the thread that samples the scene.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The `thrum` crate** | Every game, the kit games, the templates | [The core](#the-core), sections 1 to 13, with the names in [the reference](#the-reference) |
| **The game commands** | Every game | [Section 14](#14-running-a-game-documentation-and-templates), as the commands of [the tool](#the-tool), `thrum`, from WP23, with [export](#export) and [code that reloads](#code-that-reloads) |
| **The SDK guides and the one file** | Game makers and their agents | [Section 14](#14-running-a-game-documentation-and-templates), as [the book](#the-book) |
| **The dev link's messages** | The tools page, `thrum mcp`, a maker's own tools | [The dev link](#the-dev-link) |

**Asked of other modules.** Each is new work inside state another module owns, built by this module's builder
under [the seam rulings](../ARCHITECTURE.md#seam-rulings-for-game-sdk), on what the owner has landed, and the
owner's afterwards. No contract's text changes. C01's stable identities, C02's committed state, C11's event
order and C13's authority are what the core stands on.

1. **The rules profile** (`SIM-2D`): literal constructors that are `const`; angles and turning; `thrum` as a
   dependency checked rules may have; refusals of files, sockets, processes and standard input; a check of a
   game's `rules` module built on its own, outside the engine's registry; and, as additions to `thrum-sim2d`,
   exact tests for rectangles and capsules beside the index's circles, fixed collision built from tiles and
   shapes, the box and circle move that reports its contacts and the legs it took with the time of each,
   and [the 2D contact tolerance](#7-space-and-the-level) as a public constant its sweeps and moves hold.
2. **The registered simulation** (core): queries over several components with filters; a barrier after each
   registered system at which the tick's staged structural edits are applied, inside the tick's one
   transaction, for a schedule that asks for it; and what a parent link and a disabled entity need.
3. **The shells and the tool** (`CREATOR`, `HOST`, `GAME-UI`): what the window, the page and the phone shell
   still assume of the V1 game or the sky kit; local actions, the pointer and its capture handed to the SDK;
   storage for saves on each target; a driver that need not step a paused tick that admits nothing; the game
   commands in `./dev`; and, for O8, a pad's sticks, buttons and triggers and its rumble on the Mac and in
   the browser, and a game hosted with no window.
4. **The interface and the match** (`GAME-UI`, `SESSION`). WP5 supplies the game’s maximum to the
   host admission interface from `SESSION:WP9` and the complete controller snapshot and its comparison
   to `SESSION:WP10` for live play and rehearsal. A press count and a sampled bit on
   the input frame's axes; seats, with bots, that the SDK keeps in world state over `SESSION`'s slots; a lobby
   that runs on `SESSION`'s ticks from the moment of hosting; a pause kept as world state while the host goes
   on committing; a save brought in as pieces budgeted against the host's whole 920-byte frame, with a
   failed restore retried inside the world's one step; a note of a step's
   emissions held in the `Rules` value the SDK gives the predicted controller; a player's name sent as
   their first command; a `Heading` carried as a latest-value action; and a 3D world's image, digest and
   control function all use the existing SESSION interfaces.
5. **The repository guard** (`REPO-RULES`, `GAME-SPLIT`): `thrum` registered, and
   [the rule](#1-a-game-one-crate-one-package-one-value) that every package of a game names no engine crate but `thrum`.
6. **The 3D scene's entity rows** (`thrum-render`, and `CONTENT-LOOP`'s cooked mesh rows): the turn and the
   scale at both ticks, interpolated by every pass that places an entity row; a row's mesh chosen by name
   when its entity is spawned; and a row's material taking a texture.
7. **3D space** (`SIM-3D`, a new module the owner's answer to question 1 asks for). Used through its public
   interface, as `SIM-2D`'s is: an index of spheres, capsules and cuboids on layers that answers overlaps,
   rays and swept shapes; fixed collision built from triangle meshes, a heightfield and boxes, each on the
   layer the SDK gives it from the level's recipe, which answers the same for the layers asked and the
   height of the ground on them; and a kinematic move against both that slides, climbs a step, holds to a
   slope, and reports the legs it took with their share of the step, and its contacts with each one's
   normal, where the mover stood, how deep it began and the motion it had left. Its contact tolerance, a
   public constant of its pair tests, is what [touching](#7-space-and-the-level) means in a 3D game. All of
   it is in the rules profile's numbers and equal on the three targets, with no rigid body. [The module list](../ARCHITECTURE.md#track-7-the-game-sdk) holds the interface.
8. **Sound** (`AUDIO`, a new module the owner's answer to question 3 asks for). Used through its public
   interface: sounds and music cooked from `.wav` and `.ogg` sources; a mix on the Mac, in Chrome and on the
   iPhone simulator that plays a sound as a voice with a volume, a pitch and a place, loops one, streams
   music and cross-fades it, and bounds the voices of one sound; three volumes; and the mix rendered to a
   buffer with no device, so a test reads what would be heard. It runs off the frame and off the tick.
   From 2 December 2026, also [music in layers and a replaced track](../AUDIO/DESIGN.md#13-music-in-layers),
   from `AUDIO` WP5.
9. **The match service** ([`MATCH-HOSTING`](../MATCH-HOSTING/DESIGN.md), a new module). Its create and
   resolve requests are used as built, with their refusals. `thrum serve` and `thrum export --server` keep
   its launch contract, and the export writes the `host/` folder of its operator's package. The seat count
   stays this module's: the service carries none. So do the invite link, made from the game's own page
   address, and a hosted match's saves, which the host keeps in its own process as the contract asks.
10. **The pinned backend as an opt-in** (`APPLE-PRESENTATION`'s capability code in `thrum-render`) and
    **ranges in published manifests** (`REPO-RULES`' registry):
    [rulings 10 and 11](../ARCHITECTURE.md#seam-rulings-for-track-8).
11. **The game commands as a tool** (`tools/xtask`, `./dev`, and `CONTENT-LOOP`'s cooker, watcher and dev
    server, used as built): [ruling 12](../ARCHITECTURE.md#seam-rulings-for-track-8).
12. **The conditioner round a real link** (`TRANSPORT`) and **the clipboard in Chrome** (`GAME-UI`):
    [rulings 13 and 14](../ARCHITECTURE.md#seam-rulings-for-track-8).
13. **An opening line in the other modules' guides** that sends a game maker to the book:
    [ruling 15](../ARCHITECTURE.md#seam-rulings-for-track-8).

## Cost

The SDK is a layer over engine paths that are already costed. It must add nothing that scales with the number
of entities beyond what the engine does.

| Work | Account |
|---|---|
| A rule | One call each tick through the engine's registered callback, into a function monomorphised for the rule's parameters. The loop over entities is inside it: no dynamic call for each entity and no allocation in a tick |
| The barrier after a rule | Nothing when the rule staged no structural edit, which is most rules in most ticks. Otherwise the staged batch, once |
| A query | A walk over the engine's columns. `par_each` uses the engine's chunks |
| A space query | One index for each layer, with its storage kept. A layer is rebuilt at most once after each rule that changed it, and not at all in a tick that did not: a crowd that moves once a tick is indexed once a tick, as the reference crowd is |
| The level | Built once for what is solid in each recipe, when a rule that changed it finishes, and kept by that identity while a rewind or a step run ahead may ask for it. A character move tests the tiles its box sweeps |
| A followed move's path | Kept only for an entity whose path this tick is something other than one straight leg that took the whole tick from where the entity stood as the tick began: a move that bent, one that was stopped and came to rest before the tick was over, or one that began somewhere else. Dropped when the tick ends. A move that met nothing, a step along the floor stood on, and a carry with a step across open ground each come to that one leg and keep nothing, so a crowd that follows its moves across open ground pays for none |
| A parent's children | `under(parent)` walks that parent's own children and searches nothing else. An entity with no parent and no child pays nothing for the tree |
| Where an entity came from | One small value on each entity spawned from a prefab, which a spawn from a bare tuple does not carry |
| A control function | One call for each player's character |
| The access check | Against signatures and prefabs at startup, when an entity with a new set of components first appears, and when a player is given another character |
| Extraction | Changed rows only, mapped by code written once in the SDK. A tile layer is extracted when it is loaded |
| A frame function | Runs once a frame, over what it names |
| The interface | A description of tens to a few hundred nodes compared with the last one. An unchanged interface draws once |
| A save | The capture, once, on the world as last committed, with no tick stepped for it; the file is written off the tick. A restore is gathered a frame's room of pieces a tick, about 850 bytes in a match, and decoded once |
| A save's kept entities | Read once at the capture, over the entities of the prefabs it names, and spawned once at the restore, after one pass that takes out what stands of those prefabs |
| Sound | Mixed by `AUDIO`, off the frame and off the tick. A frame function's call queues a voice and returns |
| A pause | A paused tick that admits input runs the rules marked for it. One that admits nothing moves the committed tick and nothing else, so alone it is not stepped, and a recording keeps the count |
| A capability left out | Nothing: a 2D game compiles no 3D pass, a game with no interface has no stage, a game without the `multiplayer` feature links no network crate |
| The dev link | Nothing in a game built without `dev`, which holds none of its code. With it and no client asking, nothing in a tick or a frame: no copy, no rule timed and no entity counted, before the first request and after the last has ended. A read is one copy of what was asked, made between ticks from the world as last committed, and the tick's profile is two clock reads a rule while a client asks for it. The tools page's table is one such read of a group, and its sort is the page's |
| A reload | The check, the compiler's rebuild, and one world image taken and installed, as a joining machine's is |

**Tripwires**, recorded and investigated while building goes on; none is a pass condition beyond a missing
measurement or a collapse:

- the reference crowd's behaviours at 10,000 bodies as SDK rules cost about 25% more a tick than the
  hand-written reference, the brief's figure for a comparable regression;
- any allocation in a warmed tick or frame of the 2D starter that the same scene on the engine's API does not
  make;
- a frame of the showcase on the SDK that costs about 25% more than the same frame on today's API.

## The work packages

The original release outline follows. WP46–WP56 cover the review fixes. WP86 tries the material interface once round one is Done. WP87 follows WP65 and `TERRAIN:WP4`, and WP88 follows WP84. The plan names each in build order, last changed on 20 December 2026 as set out below, and [the done-when file](DONE.json) holds
the items of each package as it is planned. Package numbers are stable across replans. The owner's yeses (O8) added WP15 to WP19, widened WP13 and WP5, and ask for two
engine modules, `SIM-3D` and `AUDIO`, which [the module list](../ARCHITECTURE.md#track-7-the-game-sdk) names
and whose own planners plan them. A work package builds an entry of
[the extension map](#the-extension-map), or a part of
[what the first outside game asked for](#what-the-first-outside-game-asked-for), only where this table gives
it one.

**Reordered on 19 December 2026, for agents.** The owner, through the lead, wants two things moving straight
after the export: the docs an agent builds from, and frame inspection for agents. So after WP27 come the
book, WP25 and WP97, then [frame inspection for today's games](#frame-inspection-for-todays-games-wp85-wp79-and-wp80),
WP85, WP79 and WP80, each needing nothing unfinished. They stand ahead of the review fixes, WP47–WP56, whose
items are unchanged. WP25 was split: it keeps the chapters, the guard, `llms.txt` and the fresh agent, and
WP97 builds the site. WP79, WP80 and WP85 were cut to the 2D scene an SDK game can draw today, and what they
held for the valley walk moved, items unchanged, to WP94, WP95 and WP96, which stay parked where the old
three stood, on deliveries [named with what has landed](#what-the-3d-observations-wait-for-wp94-to-wp96).
The rest of the order is as set on 18 December.

**Added on 20 December 2026, for the three demo games.** WP103 to WP113 are
[what the three demo games asked for](#what-the-three-demo-games-asked-for-wp103-to-wp113), on the same words
of the owner. Three bug fixes, WP103 to WP105, and the number and colour conversions, WP106, stand straight
after WP85, ahead of WP99. WP99 gains one item, WP99.4, for zoom and an offset. WP56 moves from the end of
the review fixes to stand after WP100, rewritten so that a level costs a picture the cells in view; it was
not started. WP107 to WP113 stand after WP102, ahead of WP98. WP52's example of a key the SDK lacks changed
from `Key::Shift` to `Key::Hyper`, since WP110 adds Shift. No other item, bar or `depends_on` changed.

**Added on 19 December 2026, for the story-led 2D game.** WP99 to WP102 are
[what the second outside game asked for](#what-the-story-led-2d-game-asked-for-wp99-to-wp102), on the owner's
words through the lead. WP99, the camera, and WP100, the sheets, stand straight after WP85, ahead of WP79.
WP101, the fill, and WP102, the backdrops, stand after WP47, which is part built, ahead of WP98. No item, bar
or `depends_on` of another work package changed.

**Added on 19 December 2026.** WP98 stands after WP47 and changes nothing before or after it. It takes the one
measurement the maturity ledger still called unmeasured for the SDK, the natural wake of a watched Mac window,
and starts once `PLATFORM-RUNTIME-MAC` WP21 is Done.

**Reordered on 18 December 2026, so that work which can start is not queued behind work that waits.** The
owner: "Let's get everything moving that we can, like the export." A module builds its work packages in order,
and the head of the queue, WP86, was waiting on `WATERS:WP41`. The open work packages now run in four groups,
each in the order it had:

1. **Export.** WP26, then WP27, because WP27.4 joins the exported host by WP26's invite link. Everything else
   they use is Done: WP5, WP7 and WP18 here, `MATCH-HOSTING:WP1` for the match service and `MATCH-HOSTING:WP2`
   for the operator's package and its Linux recipe.
2. **Work with nothing unfinished ahead of it.** The review fixes, WP47–WP56. WP86, which waits only on
   `WATERS:WP41` (In Progress on 18 December) and stays ahead of WP57 because `CONTENT-LOOP:WP23` waits on it.
   Bare ground, WP57–WP65. Discovery and preflight, WP74–WP76. The book, WP25, which embeds WP27's web exports
   and needs no 3D chapter.
3. **Work that waits on another module's open work package.** WP4 on `RAY-TRACING:WP6`, with WP14, WP16 and
   WP17 behind it, then WP87 on `TERRAIN:WP4`.
4. **Work over the river, cloud and mist providers.** On 18 December `RIVERS`, `CLOUDS`, `ATMOSPHERE` and
   `WATERS` beyond its WP41 are held for the owner's own sessions. The reach, weather, planting and route-cost
   packages, WP66–WP73 and WP77, draw and judge what those modules provide, so they come after the groups
   above, followed as before by WP78, WP83, WP84, WP88 and WP89, which build on them. Their own `depends_on`
   are unchanged, so they start when the queue reaches them.

The book judged whole, the sittings, the showcase and the close (WP8, WP93, WP19, WP9 and WP10) stay last. The
reorder changed no item, bar or `depends_on`.

**Reordered on 2 December 2026, for the first outside game** (O9, O12). That game is 2D, so WP23 to WP32 are
new and the 3D work packages (WP4, WP14, WP16 and WP17) follow the 2D and online ones. Its next milestone is
a working game for one player, on the Mac and in Chrome, with no match (O12). So after WP3 come the tool
(WP23), the interface (WP6), and the dev link with its tools page (WP28 and WP29), each with its chapter of
the book but WP28, whose link a maker works through the page. An agent's connection (WP32) comes next: it
is a second client of the link, and the milestone's inspector does not wait for it. The crate made ready to
publish, saves, the match and hosting follow, in the order they had among themselves. Nothing a Done or a
started work package built changes. WP4 was parked while work ahead of it was built, and reopened on
8 December 2026 in its reordered slot after WP18, where it waits on its `depends_on` (`RAY-TRACING:WP6` and
`MESH-SHADING:WP3` among them). It keeps its items (plus WP4.6 for the `3d` template and chapter) except
WP4.2, which moved to WP28.1.

**4 December, the next outside game.** The earlier SDK work through WP7 keeps its place. WP15 supplies the
pad adapter. WP18 uses the live Mac, Chrome and simulator shells after WP7. Its exported-site proof
belongs with WP27, which follows hosted play (WP26). The 3D foundations WP4, WP14, WP16 and WP17
preceded WP26 until 18 December 2026. WP4 is unparked, with all its recorded `depends_on` waits intact. This ordered the earlier SDK
promises so the post-exit [racer work](../ARCHITECTURE.md#track-9-the-engine-for-the-racer) could reuse
them while MATCH-HOSTING was held. SPLIT-SCREEN WP4 integrates the public SDK's camera, level and
frame-function interfaces with the region and guided-move providers. Its WP5 implements view-local shake on the
existing rig and exposes optional motion blur. GAME-SDK retains its single-camera defaults.

**WP33 was split from WP6 on 3 December 2026 and is built before it.** WP6's code is merged, and four reviews
each found a new fault in the same two places: how `TestScreen` gives a click to a control, and what becomes
of an answer that waits for a pause's end. Sections [13](#13-tests-without-a-window-recordings-and-pictures)
and [6](#6-commands-offers-and-requests) now settle both, with
[the report](#12-mistakes-that-explain-themselves) of an answer lost unread. WP33 builds them on WP6's code
with nothing drawn on a screen, and WP6 is then proved and reviewed whole, with its items as they were.

**What moved with the order.** A proof is listed under the first work package that has everything it uses,
and the dev link now comes before the match, recordings, the simulator, export and sound. So:

- The dev link's side of a match is a work package of its own, WP31, after the match: the authority of the
  screen a link is attached to, network conditions, and the tools page's network part.
- A recording that holds a dev edit is proved in WP13, an export with none of the link's code in WP27, and
  the simulator's game on the link and beside the tools page in WP7.
- Local settings are built in WP28, with the rest of settings. WP18 was to build them first, for the mix.
- `thrum mcp` was WP28's and is WP32, after the tools page, with the picture, the session drawn offscreen
  and the chapter that lists the link's messages. WP28 keeps the link and the four proofs the page stands
  on. WP28.5 to WP28.8 are WP32.1 to WP32.4, each with its statement and check as approved.
- WP24 follows the tools page and `thrum mcp`. Until it is Done a game names `thrum` by the repository and
  a revision, which WP23 proves and the first outside game does.

The reorder changed no item's bar. WP23.2 names `--mac`. WP23.6 and WP6.10 say what their chapters teach and
carry the opening lines of the guides those chapters replace, which WP25 was to write. The design review
of the reorder then changed three proofs, each to what the design already said: WP28.4 holds a `dev`
build to no profiling work while no client asks, by a count of that work; WP28.2 reads a named
component's fields beside each entity listed, which the page's table stands on; and WP29.2 and WP29.3
find the planted enemy by sorting on its health, and judge the edited place by the committed read and
each capture by its own two ticks and fraction.

| Work package | Builds | Waits for |
|---|---|---|
| WP1 | Sections 2, 3 and 4 with no window, for [the headless subset](#what-wp1-compiles): the world, rules in written order with each rule's edits landing when it ends, parameter structs, scenes as types, phases with their clock and `resume`, timers, the test harness; the surface and documentation checks | Nothing |
| WP11 | Prefabs and the tree of section 2: prefab names in `prefabs!` blocks that the program lists for the SDK, variants and what a spawn must bring; `Transform2d` and `Transform3d` as plain data made from integers; children, parts, attaching and disabling, with turns that are quarter turns, which need none of WP2's angle maths (WP2.3 proves `keep_world` under any other angle); `keep_world` with its bound and its refusals; the access check made on what exists | Nothing |
| WP20 | [The rules check under load](#1-a-game-one-crate-one-package-one-value): no time limit of its own on anything it starts, and warm rebuilds in its suite and the 2D profile guard. Placed before WP2's next round, because its fault fails `workspace-tests` and every work package's Ready for Review on main | Nothing |
| WP2 | Sections 5 and 8 and `Space2d`: the numbers page and the rules check; action maps and how a button's presses are counted, players as stays in seats, a controlled character, bots; the crowd on the SDK, equal on three targets, with its cost | `SIM-2D:WP3`, Done |
| WP21 | [Linked game fixtures under builder load](#linked-game-fixtures-run-within-the-fast-test-budget-wp21) | Nothing |
| WP12 | The rest of section 7 and content: the level's recipe and fixed collision, tile maps, a space that meets the level, the character move and the path a followed move leaves, a contact's depth; typed content, its validator and IDs; and a shared setting as a game resource with its defaults, which rules read and a test sets, with no panel. Example D's rules, proved with no window | Nothing |
| WP22 | [Compile-error fixtures keep reporting their diagnostics as the Cargo build directory grows](#compiler-arguments-for-compile-error-fixtures-wp22) | Nothing |
| WP3 | 2D on screen: section 9 in 2D, section 14's commands and the asset catalog for the Mac and Chrome, with [sheets cooked from source images](#sprites-clips-and-tiles-from-source-images), the first `run()`, which plays only rules the check has passed as built, cameras and rigs, `Shown`, local actions, input contexts, the pointer, the pause alone and `--shot`. Rockfall and Skylark without their interface | `RENDER-2D:WP7` for dressing a retained moving sprite |
| WP23 | [The tool](#the-tool): `thrum`, installed with no engine checkout, with `new`, `run` for the Mac and for Chrome, `check` and `shot`; the `2d` and `platformer` templates; a restart on a saved source file into the scene the game had reached, with whatever value a rule entered it with and with every handle that value carries still naming nothing, and into the starting scene with a line that says why where the rebuilt game cannot return to it; the tool and the crate held to one version at each command's dispatch; every command a message or a guide names, as a maker outside the checkout can run it; and the book's first chapters, from installing to a first sprite on screen, with the guard that keeps a chapter clear of the engine's internals, the opening line of the two sprite guides and the README's line for a game maker | Its own WP3 |
| WP33 | On WP6's merged code, with no window: [a click or a choice by name](#13-tests-without-a-window-recordings-and-pictures) found in a whole picture and pressed in the next, with a modal's routing rules, and [an answer that holds its player's part in an offer open](#6-commands-offers-and-requests) through a pause and the first tick after it, with the report of one lost unread | Nothing |
| WP6 | Section 6 and the interface: modals, commands, offers that queue with a bot's answer, requests, what a menu does under its own pause, and `TestScreen`. The interface of Rockfall (its score and result page) and of Skylark (its pause menu). The `ui` feature, the `top-down` template, and the book's chapter with the opening line of the interface guide | `GAME-UI:WP4` |
| WP28 | [The dev link](#the-dev-link) for a game played alone, both its ends, proved on a game with no window: committed reads, dev edits, input, time and the tick's profile, with its profiling work counted; and settings whole, which are local settings with their storage, a local setting on the panel and a shared setting's admitted edit, as WP28.1, which was WP4.2 | Its own WP23, for the tool a game's link reaches |
| WP29 | [The tools page](#the-tools-page), opened by a key: its entities, profile and settings parts beside a game on the Mac and in Chrome, with the link attached to the game in the Mac window and in the Chrome page through the tool's own server, the frame's profile over it, and the book's chapter | Its own WP28, and WP6 for the `top-down` template's crowd its proof tunes |
| WP32 | [`thrum mcp`](#an-agents-connection), the link's second client: its tools, the session drawn offscreen, [a picture](#the-dev-link) with its two ticks and fraction, with no window, in the Mac window and in Chrome, and the book's chapter, with the link's messages | Its own WP29, so that the inspector the game's milestone needs waits for nothing of an agent's connection (O12) |
| WP24 | [One crate, with versions and features](#one-crate-with-versions-and-features): the published set of crates, packaged and built from their packaged files; the tool installed from a registry on this Mac and a game it makes built from that registry, with no patch and with no path and no git source among what it depends on, on the Mac and in Chrome, each as the template wrote it and with the one engine line alone; the pinned backend as an opt-in the running game's capability selection shows; ranges for outside dependencies; one version and the changelog; and the reference as docs.rs builds it | Its own WP23 |
| WP34 | The default workspace build keeps qualification capture compression on Mac. SHA-2 assembly is optional and may be enabled only for Apple targets. Linux and Windows type-check the workspace and its tests, and the packaged SDK retains WP24’s archive, pinned and portable game, and docs.rs paths | Its own WP24 |
| WP13 | Saves and recordings: a saved resource, a run saved and resumed alone into its phase, the entities a save keeps, [a profile](#saved-progress-for-every-player) for a game played alone, `--record`, `--replay` and `play_recording`, with each input held at its committed tick, a dev edit and a shared setting set over [the dev link](#the-dev-link) among them | Its own WP6, WP28 for the dev edit, and WP32 for the session with no window its proof records |
| WP5 | Section 11: the crowd hosted and joined, a control function run ahead with what it reads, the standard lobby on the match's clock with `continues` and `continues_with`, seats and bots in a match, a pause in a match, a save restored in a match, a guest's profile brought in and kept, [a host with no window](#smaller-entries), as `thrum serve`, and the save it brings in, the `multiplayer` template and the book's chapter, `TestMatch`, a 3D match rehearsed with no window, and [the dev link](#the-dev-link) held to reading in a match until WP31 | `SESSION:WP7`, `SESSION:WP9`, `SESSION:WP10` |
| WP31 | [The dev link](#the-dev-link) in a match: the authority of the screen a link is attached to, each setting with its owner across machines, network conditions with the link's figures, `thrum mcp`'s network tool and [the tools page](#the-tools-page)'s network part | Its own WP5, for the match, WP13, for the match's recording, WP29 and WP32. [Ruling 13](../ARCHITECTURE.md#seam-rulings-for-track-8) for the conditioner |
| WP7 | The iPhone simulator: `thrum run --ios`, with its restart on a saved source file, and [touch on a screen](#touch-on-a-screen), with the drawn stick and buttons there and on a touch screen in Chrome; and the simulator's game on [the dev link](#the-dev-link), with [the tools page](#the-tools-page) beside it | `GAME-UI:WP6` |
| WP15 | [Gamepads](#gamepads): a pad as a binding for every action kind, a trigger, a modal worked by pad, the prompt's glyph for the device last used, remapping, a `Heading`'s sensitivity and inversion, and rumble, on the Mac and in Chrome | Its own WP6. Pad input in the shells is its own to build, under ruling 3 |
| WP18 | [Audio](#audio): sounds and music cooked into the catalog, `Audio`, the `Sound` look with `Shown<Sound>`, `Screen<Music>` and `Mix`, on the Mac and in Chrome, with function on the simulator, with [layers and saved sounds](#layers-and-saved-sounds), the `sound` feature and the book's chapter; `Mix`, the first local setting the SDK registers itself, over the local settings WP28 built | `AUDIO:WP4`, Done, for the mix on the three targets, and `AUDIO:WP5` for music in layers. Its own WP7, for the simulator output |
| WP86, WP87, WP88 | [Surface layers](#authoring-surface-layers) | After round one, after WP65 and TERRAIN WP4, then after WP84 respectively |
| WP57–WP84 | [External terrain and capture](#external-terrain-and-capture), followed by the reach, weather, planted families and route costs | After the review fixes. Provider prerequisites are listed per package in DONE.json |
| WP4 | 3D on screen: section 9 in 3D, with entities' models drawn as entity rows that turn, scale and take a texture, placements, and the settings' panel for a 3D scene, over the settings WP28 built, plus 3D `Scene::shader` live reload (`cooked_surface` over `COOKED-DRAW`'s `MaterialReload`) and 3D `Camera3d`/`Model` Stage 3 input-trace presentation diffs. The starter, stones and the lighthouse are written on the SDK as new kit games, alongside the `3d` template and chapter | For its change to the instance passes, the V1 work packages that hold them (`RAY-TRACING:WP6` and `MESH-SHADING:WP3` among its `depends_on`; reopened in its slot after WP18 on 8 December 2026) |
| WP14 | A 3D match on screen (O6): the 3D starter hosted on the Mac and joined from Chrome and a second Mac process through the standard lobby, each player's ball answering at once on their own screen | Its own WP4 and WP5 |
| WP16 | [3D space](#3d-space-and-a-kinematic-character) with no window: reusing `DYNAMICS-3D` WP6's `Collider3d` in `Space3d`, `Level3d` and `LevelMut3d` over `SIM-3D`, wiring `Level3d`'s `FixedLevel` and stable `LevelPiece` IDs (and `LevelMut3d::remove` island wake) into `physics3d::step`, a terrain as content, the character move, a 3D character run ahead against the level in a rehearsed match, and `LevelMut3d` piece edits in Stage 2/3 input-trace diffs | `SIM-3D` (Done) and `DYNAMICS-3D:WP6` for `Collider3d` and `physics3d::step`. Its own WP60 for the ground queries it extends, and WP4 for the 3D screen diff WP16.5 extends |
| WP17 | 3D space on screen: a terrain drawn from the source that is stood on, what a level adds and places drawn, [`Aim` and a rig that pitches](#camera-pitch-and-rigs) with the pitch's inversion and a boom that avoids the level, the 3D starter given ground and a rock that stops the ball, and [a solid shape's edit held for the next start](#10-content-assets-saves-and-settings), on the Mac and in Chrome | Its own WP4 and WP16 |
| WP26 | [Hosted play and invite codes](#hosted-play-and-invite-codes): the game's line that names a match service and the game's page, *Host* and *Join* by code and by the invite link made from that page's address, a seat kept through a reload, a hosted match's saves kept to that match, a host that ends at its own longest time and finishes a stop with nobody reading its output, the lobby's line for a service that gives no readable answer, and one match of the Mac, Chrome and the simulator under delay, jitter and loss | Its own WP5 and WP7, and `MATCH-HOSTING:WP1` |
| WP27 | [Export](#export): the app bundle, the folder for a static host, the Xcode project and the host for Linux, each with none of the dev link's code. The exported web game plays WP18's sound from a relative path | Its own WP7, WP18 and WP26. `MATCH-HOSTING:WP2` for the recipe the host runs under |
| WP25 | [The book](#the-book) as a book that matches the SDK: a chapter for every part of today's surface, the guard that fails when the book and the SDK drift, WP23's link guard held over every chapter, the opening line of the guides WP23 and WP6 left, the README's path to the book alone, `llms.txt` and `llms-full.txt`, the tool's command that prints them, and a fresh agent that builds from them | Nothing unfinished |
| WP97 | [The book](#the-book)'s site: static pages with the reference beside them, and Rockfall and Skylark playable in their chapters | Its own WP25 and WP27 |
| WP30 | [Code that reloads](#code-that-reloads): a saved source file carried into the running game with its world kept, on the Mac (in a leased background window), drawn whole at the rebuilt game's capacity and beside a controls panel that shows the rebuilt game's settings, and in Chrome, with function on the simulator; a restart that says why where the world could not be kept, because its shape changed, the world's capacity included, or it names a record, a map, a prefab or an open offer's function the rebuilt game cannot rebuild, or the scene could not be returned to; and a recording that starts from what the rebuilt game entered, the image where it was kept and the scene's entry where it was not. Moved ahead of WP86 on 15 December 2026, with its attended foreground OS-window focus check split to WP93 | Its own WP5, WP7 and WP28 (all Done) |
| WP90 | [An agent's change-and-see loop](#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93): warm-cache reload in seconds across Rust game code, 2D WGSL shader hooks (`ShaderAsset`, `Scene::shader` `shade_sprite` on `SpritePass`; 3D `cooked_surface` wires in WP4), dynamic `.ron` scenes and content, and `CONTENT-LOOP` cooked assets in `thrum run` and in `thrum mcp` (`offscreen` with no window, `mac-metal` and `chrome-webgpu`), with `thrum mcp`'s `reload` barrier and warm step-time tripwires | Its own WP30, WP32 and WP45 (WP32 and WP45 Done) |
| WP91 | [Tracing one input through a replay](#tracing-one-input-through-a-replay-wp91-and-wp92), in `crates/thrum` and `crates/thrum-ui`: optional backward-compatible `screen_events` in `Recording` plus hypothetical input probes at tick `T`, uninstrumented replay to `T - 1`, single-tick Stage 1 UI/handler/action routing, Stage 2 rule execution and `dev_read` world diffs (`LevelMut2d`), and Stage 3 CPU 2D/UI semantic presentation diffs (`Camera2d`, sprites, 2D shapes, tiles, UI, audio/rumble; 3D `Camera3d`/`Model` and `LevelMut3d` wire in WP4 and WP16) with zero idle cost and bit-identical tick digests | Its own WP13 and WP28 (both Done) |
| WP92 | [Tracing one input from the CLI and MCP](#tracing-one-input-through-a-replay-wp91-and-wp92): `thrum trace` and `thrum mcp`'s `trace_input` over saved recordings and a live `dev` session's retained recording buffer, paired `T - 1` and `T` T2 submitted frames and pixel-diff bounding boxes on Mac offscreen Metal and Chrome WebGPU, and the book and `AGENTS.md` updates | Its own WP91 and WP32 (WP32 Done) |
| WP93 | Foreground Mac OS-window and controls-panel focus sitting across a live code reload (`THRUM_BACKGROUND=0`), split from WP30 so unattended reload and input tracing land without waiting on a panel sitting | Its own WP30 |
| WP98 | One [watched launch begun while the display is asleep](#docking-experiment-handoff-for-game-sdk), kept as a tracked record of whether the game drew in its first window, with the maturity ledger stating the result | `PLATFORM-RUNTIME-MAC` WP21 |
| WP99 | [The 2D camera rig](#the-2d-camera-rig-wp99): bounds, a dead zone, a lead and a shake, with the `platformer` template inside its level | Nothing unfinished |
| WP100 | [A game's sheets are packed](#a-games-sheets-are-packed-wp100) by kind and `unit` into shared sheet products, and the tool reports how they fill a scene's slots before launch | Nothing unfinished |
| WP101 | [A fill over the whole screen](#a-fill-over-the-whole-screen-wp101), `ui.fade`, under the interface or over it | `RENDER-2D` WP13, for its reading in a lit scene |
| WP102 | [Backdrop layers](#backdrop-layers-wp102) with parallax and repeats, placed from the picture's own view | Its own WP99; `RENDER-2D` WP13, for an unlit layer |
| WP8 | The book judged whole: every chapter against what is built, the content reference, [the guard](#1-a-game-one-crate-one-package-one-value), and three fresh agents | Its own WP1 to WP7, WP15 to WP18 and WP23 to WP32 |
| WP19 | The owner's sitting: the owner plays a 2D game and a 3D game with a pad in hand and the sound on, and says what is wrong | Its own WP15, WP17 and WP18 |
| WP9 | The showcase on the SDK, in the games repository | `GAME-SPLIT:WP4`, which follows the V1 exit |
| WP10 | The old creator route removed | Its own WP9 |

**9 December 2026, game AI.** Five more are named, WP35 to WP39, from
[what the game AI round found](#what-the-game-ai-round-found). Each is a heading in the plan with no
items, and gets items only after the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai).

| Work package | Builds | Needs |
|---|---|---|
| WP35 | [Navigation](#navigation-and-path-queries) with routes, filters, areas and gates; groups, steering and avoidance of [non-player characters](#non-player-characters); a rig with its locomotion set from [skeletal animation](#skeletal-animation); and three small games written and compiled on those words | `NAVIGATION:WP7`, `NPC:WP2`, `ANIMATION:WP2` |
| WP36 | The rest of [non-player characters](#non-player-characters): spots, scored choice with `Why`, senses and percepts, tiers with the `Dormant` filter, flow fields where NPC has built them; activities and stances; `Random::for_entity` in any rule; and three small games on those words | Its own WP35. `NPC:WP6`, `ANIMATION:WP8` |
| WP37 | [Solid entities](#solid-entities) | Its own WP16 |
| WP38 | [Driven characters and moves resolved together](#driven-characters-and-moves-resolved-together) | Its own WP14. `SIM-3D:WP6`, `NPC:WP8` |
| WP39 | A save that keeps who was chasing whom, from [the smaller entries](#smaller-entries) | Its own WP36 |

**10 December 2026, the owner's four gaps.** WP35 and WP36 gain what
[the four gaps changed](#what-the-owners-four-gaps-changed), and two more are named, WP40 and WP41. All are
headings with no items until the owner approves the track.

| Work package | Gains or builds | Needs |
|---|---|---|
| WP35 | `npc::neighbours`, which its groups need and a scene writes above `npc::bodies()` until WP36 brings `npc::minds()`; `npc::bodies()`; and the startup check of pass order, for the passes built by then | As above |
| WP36 | `npc::standard()` and `npc::minds()` with their defaults; `Routine`, `Step` and `scene.routine(..)`, with the routine shown in `Why`; the chapter of the book that opens with [characters at a glance](#characters-at-a-glance); and its three small games written with routines and one line of passes | As above. `NPC:WP10` comes before `NPC:WP6` |
| WP40 | [Advice from outside the tick](#advice-from-outside-the-tick): asks, the adviser on one machine, advice admitted as input and held by a recording, `game.advise` in a test, and one small game whose townsperson is leaned by a scripted adviser, replayed bit for bit with the adviser absent | Its own WP36 and WP5 |
| WP41 | A motion database as a rig's motion source, `Gesture` and `ReachFor`, and the walker library in the 3D template. The wanted motion ANIMATION reads: `npc::avoid` copies a steered character's `Intent` with its stop ahead, a control function or a rule writes `Intent` for any other, and the startup refusal of a motion-matched prefab with neither. Its proof includes one character on a route and one under a player's control function, each seen to slow before it stops | Its own WP36. `ANIMATION:WP6`, `ANIMATION:WP10` |

**10 December 2026, the second round.** The same work packages gain what
[the second game AI round found](#what-the-second-game-ai-round-found). None is new, and all stay headings
with no items until the owner approves the track.

| Work package | Gains | Needs |
|---|---|---|
| WP35 | The nav agent, filter, paces and avoidance priority on `Steering`; `.pace(..)` on a `Steer`; `Steer::by_game()` and the one-mover rule in `npc::walk`; `.after` and `.before` for the passes built by then; `nearest_point` with its area and gate; `Shown<Model>`'s words for reading clip marks (`ClipMark`, each report carrying entity, mark, `moment` and world `at`, plus `missed() -> u32`, returning none until `ANIMATION` WP7 wires mark evaluation); the 2D forms of the navigation calls wait for parked `NAVIGATION:WP6` | As above, `NPC:WP10` and `NPC:WP11` |
| WP36 | The wants a step sets through `StepRun` and the refusal of a direct write; `.exit_with`; `.kept()`, a lost spot that fails its routine and `.about(spot)`; `pick_up` and `put_down`; `scene.crossing` and `scene.at_gate` with their defaults and `Events<GateOpened>`; `.overlay(f)` and the three levels of `LookAt`, `Gesture` and `ReachFor`; `.about(percept)`, `Lost`, a noise that tells and a percept of a place; named routines, `Events<RoutineEnded>`, `emit_with` and `step.send`; the sense words; `Events<Dozed>` and a noise that wakes; `Why`'s named values and `Whys`; `.keyed(..)` on a keyed draw. Its three small games use a known target, an overlay and a crossing | As above, and `NPC:WP11` and `NPC:WP12` |
| WP38 | `Group::course`, `CourseView`, the course wants on `Steer` and `CourseAnswer`; a person in the seat holding the choice; `Away::Driven` | As above |
| WP39 | `AiState` with the routine's cursor, what it holds, the overlay and what is carried | As above |
| WP40 | `asks.ask_world(brief)`, and the brief given back with the answer | As above |

**10 December 2026, the third round.** The same work packages gain what
[the third game AI round found](#what-the-third-game-ai-round-found), and one is new, WP44. All stay headings
with no items until the owner approves the track.

| Work package | Gains or builds | Needs |
|---|---|---|
| WP35 | `SteerAnswer` for a character a control function moves, in place of the startup refusal; `GateKind` and `NavKey`; a gate's lock set and read by a rule, with `Events<GateShut>` | As above |
| WP36 | `StepView` and the shapes of every step function; `RoutineEnded`'s fields, the ending a despawn makes and `routines.start` answering `Started` or `Refused`; `Step::forget_target()`; the routine value; `::from(f)` on any argument; a rule's write under a step's; `.hurried(..)`; `Step::claim_spot` and a `pick_up` that claims first; `Step::hold`, `Holds` and `Held`; a routine on a player's character; `Sense::of(..).test(f)` and `PerceptId`; `KeepAwake::until`, `.for_at_least(d)` and a sleep step that ends on waking; `close_tagged`, `npcs.think_now` and the read-only `Routines`; the kinds' names; the two startup warnings. Its three small games use a routine value, a held body and tiers with no dormant radius | As above |
| WP37 | A door: `.solid().gate(Gate::of(KIND))`, the `Gate` component and `.shuts_after(d)` | As above, and `NAVIGATION:WP7` for the leaf that changes no tile |
| WP38 | `Group::course(G).line(f)`, `CourseTrim`, a neighbour's `room`; `CoursePlace`, `course.put`, `crossed_seam` and `Events<Impact>`; `.when_leaving(Leave::Driven)` | As above |
| WP39 | The routine value and a held body in `AiState`; an `Entity` that names a level-built entity remapped by the level's recipe; a kept door with its `Gate` | As above, and its own WP37 |
| WP40 | `Events<Lapsed<B>>` with who and the brief; an answer's entities held to its brief's; `game.advise_world` | As above |
| WP44 | [Game speed and a day clock](#game-speed-and-a-day-clock): `Game::speeds`, `request.speed`, `scene.day`, `Day`, spans and hours in the character words, and `game.step_until_hour`. Its proof is a small colony that reaches the same digest at 1x and at 3x, and a town whose shift ends at the same hour after its day's length is changed | Its own WP36. `NPC:WP6` for waits until a moment of the clock |

Each work package's surface arrives with its reference documentation and its rows of
[the mistakes table](#12-mistakes-that-explain-themselves), because WP1's guard holds every later one to them.
A work package is compared with the worked examples only for the surface it builds.

What the planner who gives a later work package its items carries into them. Each proof is listed under the
first work package that has everything it uses, so no item waits on a later one.

- **WP12:** a level loaded from a content file in an enter function; a shape given as the character's own
  collider that lands on a floor, stops at a wall, passes up through a one-way tile and stands on it;
  `moved.slide`; a `teleport` that sets the place and marks the tick; a ray and a `motion_of(..).sweep()` asked
  of the space on two layers, one the level's and one of colliders, each reporting whichever stands nearer
  along the path, with no entity for the level; a hit's normal pointing toward the mover on a floor, a wall
  and a ceiling, and a sweep that starts in contact reporting fraction zero with a normal that is not zero; a
  move asked of the space on its mover's own layer, which with `.except` passes its own collider and stops
  at another's; a shape at rest beside a wall it is not moving into, whose move reports `wall()`; a glyph
  whose spawn function reads `Placed` and a content record and spawns a `Prefab<N>` with its `N` at each
  such cell, in row order, the same after a rewind and a replay, and one defined outside the `rules` module
  refused at startup; two maps loaded side by side with `add_tiles`, each wall where its origin puts it; one
  map loaded at one origin `.drawn_with` each of two sheets by a rule that keeps no note of which, where the
  two worlds' digests differ, a rewind to a tick at which the other sheet was loaded gives that tick's
  digest again, and both give the same `move_shape` answers from one built collision, which a count the
  test reads shows; a
  tile map from a file and a rectangle a rule added later, both giving the same `move_shape` and `ray` answers
  after a rewind and a replay; one content record that holds two tile maps with a wall in different places,
  and a list of them, where loading each gives its own wall before and after a rewind to a tick at which the
  other was loaded; a validator that counts a map's cells of one glyph; a content record refused before play
  by its type and by the game's validator; a validator that takes a second content type and refuses a level
  that names an enemy with no record; an `Id` declared in an `ids!` block and used only in a branch of
  a rule, refused at startup when no file has its name, with the nearest name; rules that read a shared setting registered with its defaults and
  set by the test; a rectangle a rule added and kept as a `LevelPiece` in a resource, removed by a later
  rule with `remove` returning true once and false after, where a move that stopped at it passes, the
  recipe's count goes down by one, and a rewind to a tick before the removal stops the move again; an
  entity teleported in a tick whose `motion_of(..).sweep()` meets nothing that stands between the two
  places; **the three ways a path meets a thing, against the level**, as WP2.12 proves them against a
  collider: a swept circle that meets a wall on the way, whose `mover_position` touches the wall and does
  not overlap it, with a `depth` of zero and a `remaining_motion` that with it ends where the path ended;
  one that begins touching the wall, which reports fraction zero, the place it began, a depth of zero and
  the whole path; one of radius 1 that begins with its centre half a unit inside the wall's face, which
  reports fraction zero, the place it began, a depth of 1.5 along the wall's normal and the whole path, and
  which set at `mover_position + normal * depth` touches the wall and does not overlap it; each of the
  last two reported the same when the path leads away; and a move that begins inside a wall, which reports
  that contact first with its depth, goes no deeper, travels the part of its step that leads along and
  out, and is not pushed out; **a followed move:** a hero whose step of (3, 3) from (0, 0) is
  stopped by a wall when its centre reaches (1, 1) and slides up it to (1, 3), with a still circle on
  another layer at (1, 2) and the two radii summing to 0.20, where after `at.follow(&moved)` the hero's
  `motion_of(..).sweep()` reports the circle with a `fraction` between one third and one, a `mover_position`
  on the wall's leg, `mover_position + remaining_motion` at (1, 3) and an `approach_speed` that is the
  second leg's own, three units in a tick's length, and the same move with its position
  written by hand reports nothing; a circle that crosses the wall's leg and is gone before the hero's first
  third of the tick is over, which is not reported, and one that crosses it while the hero is on it, which
  is; a position written after the `follow`, after which the path is the straight line again; a move that
  met nothing, followed, which sweeps as the same position written by hand does; **a move stopped
  short:** a hero whose step of (4, 0) from (0, 0) is stopped by a wall when its centre reaches (1, 0),
  with a still circle on another layer at (0.7, 0) and the two radii summing to 0.20, where after
  `at.follow(&moved)` the sweep reports the circle at a `fraction` of one eighth with
  `mover_position + remaining_motion` at (1, 0), and the same end written by hand reports it at one half; a
  circle that crosses the hero's line at (0.75, 0) three quarters of the way through the tick, which the
  hero that followed does not report and the one written by hand does; and a circle that comes against
  (1, 0) in the tick's last quarter, which the hero that followed reports with a `mover_position` of (1, 0),
  a `remaining_motion` of nothing and an `approach_speed` that is the circle's own; **a carried rider:** a
  rider that follows a carry of (2, 0) from (0, 0) that met nothing, and then a move of nothing from where
  it stands, with a still circle on another layer at (1, 0) and the two radii summing to 0.20, whose sweep
  reports the circle at a `fraction` of 0.4; the same rider with a second move of (0, 1), whose path is
  the straight line to (2, 1), so that a still circle at (1, 0.5) is reported at a `fraction` between 0.4
  and 0.5 and one at (2, 0.5), which the carry and then the step taken one after the other would pass
  through, is not; the same carry written by hand as a position and the move of (0, 1) followed after it,
  which reports the same two answers; and a second move followed from another place, after which the path
  begins at that place and the circle at (1, 0.5) is not reported; and each of these the
  same after a rewind and a replay; a group of rules `.during` two of a scene's three phases, which runs in those two and not in the
  third; a `List` in a scene's fields, read in the scene entered with it; a `Side` kept in a component; a
  test that names a fixture's record with `test_id`, reads it back with `content`, and hands a value to
  `game.run` in a closure; and example D's two coyote tests.
- **WP3:** a picture the engine encodes and drops, with an event delivered to its run and a `burst` started
  in it shown in the next; a `teleport` with no picture between the two places; a pause, toggled by a local
  action, in which the game's tick stands and no timer moves, and which the same key ends; a rule marked
  `.even_when_paused()` that counts its runs, which runs in a paused tick that admits a join and in no
  paused tick that admits nothing, while no unmarked rule runs in either; a run paused at the game's tick
  40 and stepped through ten paused ticks that admit nothing, beside the same run with those ten left out:
  in both `Tick::number()` reads 40 until the pause ends and 41 in the first tick after it, every component and resource reads
  back equal value by value, and the two digests differ, because the first run stands ten committed ticks
  further on; a game with no `rules` module, which `test()` steps and `run()` and `cargo play` refuse, each
  naming its rules and `mod rules { .. }`; a tap of a shared button made during that pause, which no tick
  after it reads, a tap made after it, which is read once, and a direction held through it, which is still
  held after with no `released`; a key bound in two input contexts driving only the active one's action, and
  a key that went down in one not pressing the other's; a frame function that reads a `Timer` through `Tick`
  and shows the same time left a rule reads, and one that draws `frame.fraction(&cooldown)`, which moves
  between two ticks while `cooldown.fraction(tick)` reads the newer tick's and which stands in a pause; a
  frame function that switches this screen to an input context with no `Heading` bound to the mouse, which
  frees a captured pointer, and back to the play context, which captures it again; a map loaded
  `.drawn_with` one of two sheets, drawn with that sheet and drawn with it again after a rewind past a load
  that named the other; a following rig whose damping a frame function changes through `Screen<Camera2d>`, which goes
  on following; `Camera2d::exactly` showing the same rectangle in a wide window and a tall one; a sheet with a
  clip and two tiles cooked from an image and its file, a misspelled frame refused by the check with the
  nearest name; a frame function that asks for `PlayersMut`, which does not compile; a game outside the
  checkout, laid out as the templates are, whose registered frame function does float arithmetic and keeps a
  `HashMap`, which passes its check and runs; and the same game built by Cargo alone, with no `cargo play`
  command, which runs through `game().run()` once `cargo play --check` has passed; which runs again with no
  new check when Cargo alone builds it with a feature of its own package turned on, a feature its `game()`
  reads to choose a resource's starting value; and which, with a file
  read then put inside its `rules` module and built by Cargo alone again, is refused by `run()` before the
  first tick with a message that names the check, while `cargo play` refuses it in the check with the line;
  and a rule marked `.even_when_paused()` that draws from `Random` in two paused ticks at one game's tick,
  whose two draws differ and are the same two in a replay and in a run that committed ten empty paused ticks
  between them.
- **WP4:** example B's cooked, textured rock turned by the example's rule `turn`, with `turn_rock` left out
  and the tick rate low enough to see, so its `Transform3d` holds two different turns at two adjacent ticks:
  pictures captured between those ticks show the rock at turns between the two, its lit faces and its cast
  shadow together, and with `turn` taken out of the scene the same capture shows it still. Then the
  decorative turn alone: with the camera and Sun fixed, two pictures at distinct `turn_rock` angles
  show the granite's lit faces and cast-shadow outline turning together through `Shown<Model>` while
  its published `Transform3d` stays fixed. A built-in cube does not stand in for the rock. An orbiting rig whose
  distance a frame function changes through `Screen<Camera3d>`, which goes on orbiting. A rule that calls
  `players.face` for a player, after which a later rule of that tick reads the new heading, a frame sampled
  before it turns the heading only by what the mouse moved since, and the rig cuts to it. And example B's
  ball, steered by the keys on the Mac and in Chrome.
- **WP33:** a button on the status display whose handler opens a modal, clicked by name, which succeeds
  and shows the modal; a button behind that open modal, whose click fails with nothing run; a modal and the
  display behind it that each hold a button of one label, where the click presses the modal's; two enabled
  controls of one label in reach, where the click fails and neither handler runs, read from a `Screen` value
  each would set; a page a pending key turns during the first picture, where the click and the keyed choice
  each fail and nothing is delivered; a key that opens a menu followed at once by a click on the menu's
  button; a click and a keyed choice after an explicitly discarded picture, each found in the last one
  submitted; Enter given with a modal's Confirm focused and then a click on a button that is not there,
  where the key presses Confirm once and the click fails; an answer admitted under a modal's pause to an
  offer whose deadline is the first tick after the pause, read once then by an unmarked rule; an
  `until_phase_ends` offer put to two players, one of whom answers before a marked rule changes the
  phase under the pause, where until the pause ends the one who answered keeps the offer, its cards and
  Sending and the other has no offer; that answer read once, on the first tick after the pause, by a
  scene rule that calls `accept` without filters. With the reader in the ended phase's block, the
  unread answer expires at the end of resumed tick 1 with one loss diagnostic. With only the duration
  changed to the default, the same reader awards the original choice once when its phase returns.
  A request held from phase entry can also land on the paused tick that admits the reply. The answered
  hand stays open through that boundary, and a scene reader filtered to the ended phase misses it on
  resume. Replies first sent at or after the deadline or after the boundary earn nothing.
- **WP6:** an offer answered twice, answered late, answered for a bot by a rule, and shown to a player who
  joins while it is open; three offers opened to one player in one tick, shown and answered one at a time in
  the order opened; a command sent in a dropped picture, admitted once; a `request.scene` the scene does not
  accept; a pause menu as a modal that the key which opened it closes; a modal opened in a scene whose input
  context binds a `Heading` to the mouse, which frees the captured pointer for its buttons and gives it
  back when it closes; a modal that holds the pause, whose
  button sends a command that a rule marked `.even_when_paused()` reads, after which the world closes the
  modal and the pause ends; a command no such rule takes, sent during a pause and read once in the first tick
  after it; a `request.scene` sent from a pause menu, which lands and ends the pause; a card outside a modal
  pressed by a local action while the stick that walks the hero goes on walking it; an offer with no expiry
  opened in one phase and answered in the next; a card chosen inside the loop that walks an open offer's
  choices; three offers opened to one player in one tick with `.choices_with`, whose function leaves out
  what the hero already holds, where the second hand is drawn only when the first answer has landed and
  leaves out what it gave, the function is asked once for each, a player who reconnects is shown the hand
  already drawn; two offers of one type of choice opened to one player in one tick, each with its own
  function of the two the scene lists in `deals`, each dealt by its own; an offer put to each player with
  `.choices_with`, joined by a second player after the first player's hand is drawn, who is dealt a hand
  of their own by the function asked for them while the first player's cards stay as drawn; a scene whose
  `deals` lists a function defined outside the `rules` module, one whose `deals` lists a closure, and a
  game whose scenes list two functions of one name, each refused at startup; `.choices_with` given a
  function its scene does not list, and given a closure, each of which refuses the tick with the world
  unchanged; an answer admitted while
  a modal holds the pause and no marked rule takes it, reported once with its type; a struct of frame
  parameters taken by two frame functions; and `advance`, after which an eased camera has arrived with no
  tick stepped.
- <a id="wp13-proof-cases"></a>**WP13:** example A as it stands, one file with its `rules` block, recorded by `cargo play --record` on
  the Mac and replayed by `--replay` in Chrome and by `play_recording` in its own test, each to the run's
  digest; a game with no `rules` module refused by `play_recording` with the step to take; two recordings of
  one run alone that differ only in a pause, during which two commands are admitted in one tick in the first
  and in successive ticks in the second: a rule marked `.even_when_paused()` counts one run in the first
  and two in the second. The recording of each run reproduces its digest at every committed tick. Rebuild
  with the marked rule's increment changed from one to two. With that new rules digest, `play_recording`
  consumes the original recording of the two commands admitted together and ends at its recorded tick with
  a count of two. A run stepped through ten empty paused ticks replays to its ending committed tick and
  digest. Startup refuses a capture defined outside the `rules` module. The rules check refuses a
  `Save` whose version conversion is defined outside that module. A successor build restores a save
  written by its predecessor. In a game with two registered save types, each request reaches its own
  capture. A solo player asks for a save from a pause menu during a jump. Its
  capture takes `Random` and keeps one draw. The save is written with the menu still open and no tick stepped, the
  committed tick and the digest the same before and after, the hero in the air when it is restored, the
  draw the file holds the one `TestGame::save` returns for that world, and, beside the same run with no
  save asked for, a rule's draws after the pause and the digest at every committed tick equal; a save whose `save_if` condition takes `Random`,
  asked through `saves.can_save` twice in one picture of a pause menu at one paused tick, where the two
  answers are equal, the committed tick, the game's tick and the digest stand, and, beside the same run
  with the menu never opened, a rule's draws after the pause and the digest at every committed tick are
  equal. With a condition on game state, an allowed menu save and an allowed rule save each write their
  committed value. After the condition turns false and the value changes again, the menu reports saving
  unavailable. Trying each route leaves the previous slot value recoverable.
  **Restore:** a phase whose `lasts` function read ten seconds from a shared setting on entry, captured
  four seconds in after the setting had changed to twenty, which ends six seconds after the restore with no
  enter function of any phase run and that function not asked again; a save captured in a phase after its
  `then_run` rule had run and asked for nothing, whose clock reads `left()` as `None`, restored, in which
  the rule does not run again; at one tick a second, a save a frame function asks for straight after a
  scene was entered with a clock whose time left is zero, before any tick, in a phase whose `then_run`
  rule counts its runs: the save's clock reads `left()` as zero, the committed tick and the digest stand,
  and restored, the rule runs once, in the first tick after the restore, and in none of the next ten; a
  `Timer`
  of four seconds saved two seconds in and one of eight seconds saved six seconds in, each restored with
  two seconds left, the first with a `fraction` of one half and the second of three quarters, and a
  `Cooldown` saved part-way through its wait whose `left` and `fraction` read after the restore what they
  read at the capture, and whose ring, drawn by a frame function from `frame.fraction` in a picture taken
  at the committed tick with no time passed since it, is the same before the capture and after the
  restore; a restore whose enter function fails, a save over its limit and a damaged one, each leaving the
  world as it was and the scene not entered, with the step that tried it returning no error and the next step
  running; a recording that holds a restored save and a saved resource's starting value, replayed with
  another value in the slot to the same digest. **Kept entities:** a save with two `Kept` fields, one of two
  prefabs and a variant, captured with one entity disabled and one hanging under an entity of the other
  field by a spawn's `.child`, and restored into a fresh scene: each comes back from the prefab it was
  spawned from with its kept components, a `Timer` among them with its time left, the disabled one disabled,
  the child under its parent at its local place, a definition's own child once and not twice, and a player's
  character excluded. A kept relic attached to that character away from the origin returns parentless at
  the world position read before capture, distinct from its local offset. Two captures with no tick
  between them have equal kept fields. An entity of a named prefab that lacks a listed component fails
  the capture with the three names and writes nothing; a file whose
  kept name the game no longer declares, which is `Loaded::Failed` with the field and the name, and the
  same file loaded through a conversion that renames it; two entities of a `Prefab<N>` spawned with
  different values of its `N`, each coming back with its own; `keep.all` of that prefab into a `Kept` that
  leaves its `N` out, which does not compile and names the component; a file that names a prefab whose
  spawn must bring a component its field does not hold, which is `Loaded::Failed` with the field, the name
  and the component; and the size of a save that keeps a thousand entities, recorded beside its limit.
  **A level and a save together:** a map whose glyphs place two coins and a moth, with one coin collected,
  saved with a `Kept` field filled from the coin's prefab and restored into a scene whose enter function
  loads the same map and then calls `respawn`: a move is stopped by the floor where the map put it, exactly
  one coin stands, in the survivor's cell, and the moth stands once; the same with the load in one enter
  function and the `respawn` in the next; the same save taken with both coins collected, restored to no
  coin; and a field a conversion started as `Kept::none()`, whose `respawn` takes nothing out. **A profile alone:** registered with `Game::profile`, read before
  the first tick from a fixture, written to the slot when a tick commits a change to the player's value and
  not by a step a test rewinds, restored from an older version through its chain, landing as the default
  where its `validate` fails, and held in a recording, which replays to the same digest with another value
  in the slot. **Chrome storage:** in ordinary solo play, save a run at a checkpoint beyond the start
  and commit a personal best above the default. After both writes complete, close the page. A fresh page
  for the same game and origin reads that best before its first tick and restores the checkpoint from
  its run slot, with no recording supplied. **What the dev link changed, in a recording:** a run of a
  game built with `dev` in which the link sets a component by a dev edit and sets a shared setting, each at its committed tick and one of
  the two under a pause, whose recording holds both at those ticks and replays in a test to the run's
  digest at every committed tick, with both values read back; the same recording refused, with the reason,
  by a game built without `dev`; and the recording of a `thrum mcp` session with no window, which holds
  the edit made under its pause at that committed tick and replays in a test to that tick's digest, with
  the new place and the marked rule's new count read back.
- <a id="wp5-proof-cases"></a>**WP5:** a control function that reads a shared setting, the phase, the level and `tick.in_scene()`, run
  ahead for a player who joined at a tick other than zero, in a scene entered at a tick other than zero:
  every step it runs ahead with the frame the host then admits for that tick, while nothing it reads has
  changed, equals the host's, and a hero the function holds still for the scene's first two seconds is
  released at the host's tick and not the joiner's; a frame the host holds, after which that tick is
  corrected; the host changing that setting while the character stands still, after which the peer is
  corrected and its later steps are equal again on the same terms; the same phase entered again, corrected
  the same way; a function that sends one dust event when run ahead and two at the confirmed tick, where
  the player's screen is given the first once, when predicted, and the second once, at the confirmation,
  and one that sends the same event in every run, given once across a correction; two players
  who send the same event from the same control line in one tick, where each screen is given its own
  player's when it is predicted and the other's at the confirmation, each once and each with its own place;
  a multiplayer controller taking `Query` refused at startup with the parameter and `.unpredicted()`
  named, and the same match starting with that opt-out on the control line; a press sent on a late frame
  and one made across a neutral frame, each read once; with the last count read at five, a tap made while a peer's screen shows a pause and a tap made
  after it shows the game running, each with that peer's frames lost through the pause's end, where the
  first is never read and the second is read once; a person joining a table bots have filled, with the same
  seats, characters and digest on the host, the joiner and a replay, and a shot the bot had fired naming
  nobody afterwards.
  **Two-seat admission.** The game declares `Multiplayer::players(1..=2)`. A third person tries to join the listen
  host while its guest is present and again while that guest is away within grace. On each attempt SESSION
  answers Hello with `Refusal::Full`, `TestMatch::join` returns the match-full error, and the joining player's
  standard lobby says the match is full. Neither attempt produces a join event or a character. The guest
  returns with their token within grace and recovers their seat, character and open offer.
  **Lobby and play.** A ready mark and a host's
  panel choice, made in the lobby from a panel that lists content, carried into the scene it starts and
  read as `Res<Setup>` by a rule of the scene after that, and a rule that returns everyone to the lobby; a pause ended from a peer, with no burst of ticks after, and a command a peer sent during it
  read once; a run with a pause in which a marked rule runs once, on a command, recorded alone, where the
  driver commits no paused tick that admits nothing, and replayed as a match, to the run's digest at every
  committed tick; the same script played live in a match, whose host commits a paused tick each tick, after
  which every component and resource reads back equal to the run alone, at a committed tick further on by
  the paused ticks the host committed; a rectangle a rule added to the level, met by a
  peer who joined after it; a map a rule loaded `.drawn_with` one of two sheets, drawn with that sheet on
  the screen of a peer who joined after the load; a save within 1 KiB of its 64 KiB limit that the host restores while peers play
  and while the host sends a command in some of the same ticks, arriving over many ticks with no frame
  `SESSION` refuses and every world's digest equal afterwards, and a damaged one, after which the match goes
  on, the scene is not entered and the digests are equal. On an ordinary guest's screen with a windowed
  host, `saves.can_save` is false even when the host can save. The host's checkpoint, the guest's valid
  checkpoint and the live scene each hold a different value. Try a guest save and a guest restore. After each refusal,
  the host's slot still contains its checkpoint and both worlds match a run that stepped the same inputs
  without the request.
  **Rehearsed 3D match.** Example B's hop writes a `Transform3d` from a `Stick`, a `Heading` and a
  `Button`. The character leaves the ground and faces along its velocity. Step the delayed link to a
  picture before the late joiner receives confirmation of its hop input. Compare its shown `Pose3d` with
  takeoff. It has travelled across the ground, risen and tilted while the input is still unconfirmed.
  At a midair correction its height eases to the host's and its turn takes the shorter rotation. A peer
  joining during another player's hop sees its confirmed height and tilt. At convergence every world's
  digest and each character's `Transform3d` agree, including height and rotation. **A guest's profile:**
  a peer that joins with a profile of 12 KiB, whose `PlayerJoined` is read only once the value has landed
  and whose rules then read it; the same join with the guest's frames lost for a second in the middle,
  which finishes; a guest whose link drops while a rule raises their best, and who returns within the grace
  to find it in their slot though they stepped no tick that changed it; a guest who returns after the grace
  and joins as a new stay with what their slot held; a value that fails `validate`, landing as the default
  on every machine; no slot written for another seat's player or for a bot; and the digests equal
  throughout. **`continues`:** a host's lobby given a save by `TestMatch::setup(game).with_save(slot, save).start_match()`, where
  *Continue* enters the scene with the save restored on the host and on a guest who joined the lobby, and
  *Start* from the same lobby enters it afresh; with `continues_with`, a save made in region B continued
  from a lobby whose `starts` names region A, which enters region B on every machine and passes a scene's
  own check of its save against its value, while *Start* enters A; and a `continues_with` function defined
  outside the `rules` module refused at startup.
  **A host with no window:** `cargo play --host` on the Mac, joined from Chrome and a second Mac process,
  with no renderer, window or GPU crate in the host's program, the lowest seat's player pressing *Start*,
  and the digests equal. **Its save:** the same host started with a save in the slot its lobby continues
  from and nothing in the Chrome player's storage, where the lowest seat's screen shows *Continue*, the
  press enters the scene with the save restored on the host and on both peers, and the digests are equal;
  started with that slot empty, and with a file of a newer version, where the host prints which and the
  lobby shows *Start* alone; and in a rehearsed match started with `start_match_with_no_window()`: a peer
  who joins the lobby after the host started is shown *Continue*, no player's input frame carries a piece
  of the save, the world holds none of its bytes once the lobby is left by *Continue* and by *Start*, a
  recording of the match replays to its digest with another value in the slot, `saves.can_save` is false
  on the lowest seat's screen and its `restoring` request is refused with the message, and a rule's
  `Saving` writes the host's slot. **In the harness:** `peer(p).my_player()` for a peer between a wreck and a
  relaunch, and `set_resource` on the table changing every machine alike. **The dev link in a match, until
  WP31:** in a rehearsed match of games built with `dev`, the host's link and a guest's each answer a
  committed read and each refuse a shared setting, input, a pause, a step and a dev edit with the reason,
  and the digests are equal throughout.
- **WP14:** example B's game with its hop, `.multiplayer(..)` and the standard lobby, hosted on the Mac and
  joined from Chrome and a second Mac process: a late joiner's ball on the host's screen, the joiner's own
  ball rolling and leaving the ground on their screen before the host confirms it, another player's hop seen
  at its height on each screen, and the three digests equal; captured in motion on the Mac and in Chrome.
- **WP15:** an action map whose `Stick`, `Axis` and `Button` are each bound to keys and to a pad, driven by
  scripted pad state through the shell's own route on the Mac and in Chrome, with the rules reading the same
  values as from keys; a trigger that presses its `Button` past half its travel and fills an `Axis` by its
  travel; a pause menu opened, walked with the D-pad and the stick, activated with south and closed with
  east, while the stick that walks the hero is not read by the game under the modal; `ui.prompt` showing the
  key after a key press and the pad's glyph after a pad press, captured on both targets; a remap screen
  that listens and rebinds a pad button, kept across a restart; `sensitivity` and `invert_x` on a `Heading`,
  where the same scripted movement of the right stick, and of the mouse, turns the angle the rules read
  1.4 times as far under `sensitivity(.., 1.4)` and the other way under `invert_x`, each kept across a
  restart (the pitch's `invert_y` is WP17's);
  a `Rumble` pulse that reaches the shell's pad route and is nothing with no pad; and no pad crate in the
  closure of a game built with `thrum`'s default features off. A pad in a person's hand is WP19's.
- **WP16:** each proof of WP2.2, WP2.12 and WP12 for a space and a level, with a 3 on it, over `SIM-3D`
  and `DYNAMICS-3D` WP6's `Collider3d`: an overlap, a ray and a swept sphere against colliders (including
  exact placed parts on `.turned(Rot3)` and `Collider3d::compound` entities deduplicated per `Entity`,
  and `.sensor()` colliders) and the level on two layers, with no entity for the
  level; `Space3d::move_shape` stopped by solid `.turned` and `::compound` parts while passing `.sensor()`
  targets, and `T0310` refusal when a `::compound` or `.sensor()` collider is passed as a `move_shape`
  mover; `Body3d` dynamic bodies landing on `Level3d` terrain, solid `add` models and `add_box` pieces
  (`Contact3d { b: None }` per `LevelPiece`, passing decorative `place` pieces) and waking selectively
  when `LevelMut3d::remove` removes their supporting `LevelPiece`; a capsule moved by `Level3d::move_shape` over a terrain made with `Terrain::from_heights`, which
  walks up a slope under `max_slope` and is stopped by a steeper one, climbs a step under `step_up` and is
  stopped by a taller one, holds to a slope it walks down with `snap_down`, and is not pulled down while it
  rises; a terrain loaded on one layer with a box added on another, where a ray, a swept sphere and a move
  asked on the terrain's layer alone meet the hill and pass the box, asked on the box's layer alone meet
  the box and pass through the hill, and asked on both meet whichever stands nearer; `ground_height` under
  that box, which is the terrain's height on the terrain's layer and the box's top on both; a climbed step
  followed with `follow`, whose legs a sweep of the capsule meets as it does a slide's; `hit.surface` for a
  floor, a wall and a ceiling; a model added with `add`, solid from its own triangles, and one given to `place`, which
  stops nothing; a piece removed, with a rewind; a mark set and read; a terrain and a level built from a
  content record in an enter function, the same after a rewind and a replay and for a peer who joined
  after; the same digests for a scripted walk on the Mac, in Chrome and on the simulator; and in a rehearsed
  match, example G's `walk` run ahead against the terrain for a late joiner, corrected when the host
  removes a piece under them.
- **WP17:** example G on the Mac and in Chrome through T2 capture: the terrain drawn where the pilgrim's
  feet meet it across a walk over a ridge; an added model and a placed one drawn, the first stopping the
  pilgrim; a rig that takes an `Aim` and pitches within its limits, whose boom shortens against a hillside
  and a wall and lengthens again; `game.steer` of an `Aim` in a test; `invert_y` on that `Aim`, where the
  same scripted push of the right stick, and of the mouse, pitches it up with it off and down with it on,
  within the pitch's limits and with the yaw as it was, and `invert_y` given a `Heading` does not compile;
  and the 3D starter's second page, on which the rock stops the ball, alone and in WP14's match. **A solid
  shape edited while the game runs:** with the ball at rest on the starter's rock under `cargo play` on
  the Mac, the rock's source made taller and saved: no later picture shows the taller rock, the ball rests
  where it did, and the console and the panel name the asset that is waiting; started again, the rock is
  drawn taller and the ball rests on its new top; and that rock's texture changed alone, which is redrawn
  in the running game with the ball's rest unchanged.
- **WP18:** a `.wav` and an `.ogg` cooked into the catalog, a `Music(..)` file making a `MusicAsset`, and a
  misnamed sound refused by the check; with `AUDIO`'s mix rendered to a buffer and no device: a sound played
  on an event present in the buffer once, a sound sent by a predicted event not played again at its
  confirmation; under `.limit(4)`, forty plays spread evenly through one second: of a sound one second long,
  where the buffer never holds more than four voices of it, four are heard and thirty-six dropped, and one
  more play made after the first voice has ended is heard; and of a sound 10 ms long, where all forty are
  heard and no two voices of it sound together; a sound `.at` a place louder
  near the camera than far and on the side it stands, a thing's `Sound` starting and stopping with its
  entity and with `disable` and `enable`, `Shown<Sound>` turning one down for one screen, music that
  cross-fades on a change and does not restart when the same track is said again, a pause that holds a
  thing's `Sound` and leaves the music; **`Mix`, over the local settings WP28 built:** `Mix` at its
  declared defaults on a machine with nothing stored, set through `Screen<Mix>` by a frame function, read
  back changed in the same picture, kept in that machine's storage and read back after a restart with no
  tick's digest changed, shown on the panel and on [the tools page](#the-tools-page) as that screen's
  own, and a rule that takes `Screen<Mix>` refused by the compiler; the same
  through the device on the Mac and in Chrome, with function on the simulator; no audio crate in the closure
  of a game with `thrum`'s default features off; and no stall of a frame or a tick while a sound loads,
  recorded as a tripwire. How it sounds is WP19's.
- **WP8:** the guard's refusals; an unfamiliar change made from the guides alone; the guides' pages for a
  pad, for sound and for 3D space. For the content reference, reconcile the six rows of section 2's
  table with section 10's two excluded handles and additional content kinds. Link each permitted field
  family to a runnable authored example and rule readback, reusing WP12's proofs. This release-wide
  reference check comes after the asset catalog and offers exist. WP12.12 owns the four reviews' named
  field families now.
- **WP19:** one sitting, with `needs` of `human_feedback` and `hardware`: the owner plays the 2D template's
  game and example G's with a pad in hand and the sound on, on the Mac, and says of each what is wrong with
  how the pad feels, how the camera follows and how the game sounds. What they ask for is planned from
  their words.
- **WP7**, beside the simulator: an action map whose `Stick`, `Axis`, `Button` and `Heading` are bound to
  `Touch::stick()`, `Touch::stick_x()`, `Touch::button(..)` and `Touch::look_x()`, driven by scripted touches
  with no window: a thumb that lands on the stick's half makes the stick there, a drag fills the stick up to
  its edge and no further, a second finger on the other half turns the heading while the first still walks, a
  lifted thumb releases the stick, and a touch on a drawn button presses its action and nothing under it. The
  same on the simulator and on a touch screen in Chrome, drawn clear of the safe areas at each rotation.
  And [the restart](#the-tool) under `thrum run --ios`: with play taken into a scene the command did not
  launch, a scene a rule entered with a game's own `Data` enum among its fields, a rule's constant saved, after
  which the simulator's game starts again in that scene with that value and the new constant read back.
  And [the dev link](#the-dev-link) from the simulator's app, function alone: a game started by
  `thrum run --ios` answers a committed read and admits a dev edit through the tool, and
  [the tools page](#the-tools-page) opened beside it lists its entities and changes a field, seen in the
  simulator's game.
- **WP26:** a `TestMatch` given a match service that runs inside the test: *Host* from one peer gives a code,
  and two more join by it; a code for another rule-set identity is refused before a link is opened, with the
  lobby's words; a peer whose machine is restarted inside the grace returns to its seat with its score, by the
  code alone, and one restarted after the grace joins as a new stay; a game of two seats hosted through the
  service, which seats two and refuses a third as full with the lobby's words, where the same test with a
  game of four seats seats the third; each refusal of the service shown with its own line of the lobby; a
  service that cannot be reached, and one whose answer is not its JSON, each shown with the lobby's line
  for no readable answer, after which the same press asks again and succeeds once the service answers; a
  game with no service named hosts and joins by ticket as WP5 proved; a game that names a service and a
  page, whose `invite.link()` is the page's address, path included, with the code as its fragment, and one
  that names a service and no page, whose link is `None` and whose button copies the code; `thrum serve`
  started with the launch
  contract's three values, which holds the port it was given, reports one line with its ticket and identity,
  ends itself when nobody has joined for the empty time, stays up while its only player is away for longer
  than the empty time and less than the grace and seats them again, and ends its match with the stopped
  reason when its standard input closes, also when its standard output was closed first, with the seated
  peer told the stopped reason and the process gone within five seconds. **The longest time, kept by the host:** `thrum serve` started with
  a longest time the test outlasts and an empty time it never reaches, with one peer seated and connected
  throughout and the test holding the host's standard input open to the end: the peer is told the match
  ended with the stopped reason no earlier than the longest time, and the process exits by itself within
  five seconds after it, its input never closed. **A hosted match's saves:** a game with a saved resource
  and a lobby that `continues` from a slot, whose rule changes the resource and saves a run to that slot,
  in a folder where a `thrum serve` run by hand has already written that slot. A first host started there
  under the contract reports as its first line and reads no slot: its lobby offers *Start* alone and its
  resource reads its default, and its match then saves. A second host started under the contract on the
  port the first held, after the first has exited, and a third started beside the second, each start the
  same way and hold nothing another saved. The slot's file is afterwards byte for byte what the hand-run
  host wrote, and `thrum serve` run by hand there offers *Continue* from it. Then the real thing:
  `MATCH-HOSTING`'s service on this Mac at one address, and the game's Chrome build served at another,
  which is the page the game names: one match hosted from a Mac window, whose copy button puts the invite
  link on the clipboard; that link, taken from the clipboard and opened in Chrome as it stands, loads the
  game's page and joins that same match, with one roster and one code on both screens; the simulator
  joined from an address it is opened with; all three through `TRANSPORT`'s relay at A0's conditions for
  ten minutes, with the Chrome page reloaded once and back in its seat and every machine's digests equal;
  and the copy button in Chrome putting the same link on the clipboard; and, with that service's total of
  unfinished requests held by slow senders, the invite link opened in Chrome shows the lobby's line for
  no readable answer and never the busy line, where a Mac window that joins by the code then shows the
  busy line, and the Chrome lobby's *Join* pressed again once the service has room joins the match. Its
  inspection is of the lobby:
  the code large enough to read aloud, and what a player is told while a match is found, when the builds
  differ and when the match is full.
- **WP27:** each export run in a folder that holds only the export, with the game's folder and the engine's
  checkout out of reach: the app bundle opened and steered; the web folder served by a plain static server
  under a path that is not the root, opened in Chrome and steered; the Xcode project built by
  `xcodebuild` and run on the simulator; the Linux host written as a `host/` folder, put in `MATCH-HOSTING`'s
  operator's package with no edit and started by its service under its recipe, with the game's page named
  as the address the web folder is served at, path included, and the match hosted from the exported app
  and joined by opening in Chrome, as it stands, the invite link that app's lobby copied. An export refused for a failing check and
  for a stale catalog, each with the step to take. The size of each, recorded. Each of the four exports
  of a game that `thrum run` builds with `dev`, whose closure holds none of the dev link's code. With the game's
  folder out of reach, the exported web game served under a non-root path plays a cooked sound through
  the Chrome device.
- **WP25:** every public name, command, flag, MCP tool, template and feature of today's SDK named in a
  chapter, with every chapter's code compiled and every command the tool's, and a guard that fails when
  either side drifts; a chapter that links outside the book refused, with controls beside it; each of the
  other modules' guides opening with the line that sends a game maker to the book, the three WP23 and WP6
  wrote among them, and the README's path for a game maker going to the book alone; `llms.txt` listing
  every chapter once and `llms-full.txt` holding the chapters and the generated reference, a stale one
  refused; the installed tool printing both for its own version; and a fresh agent, commissioned by the
  lead, that makes and changes a 2D game in a folder of its own from the tool's docs alone, with no engine
  checkout to read.
- **WP97:** the site built from the book into a folder, and Rockfall and Skylark playable in their pages
  in Chrome, from their web exports.
- **WP28:** WP4.2, moved here as WP28.1 with its statement and check as approved, which builds local
  settings with it. Then, with no window: a game built without `dev` whose closure holds none of the link's
  code and which, started with the link's address given as the tool gives it, never connects to it; a
  client that reads a crowd's entities by prefab, with a named component's fields beside each, and one
  entity's components by field, equal to what a `TestGame` reads at that tick, where one of those components
  is a cooldown that a rule writes and no frame
  function names, and no sprite or other look is drawn from it; that entity watched for ten ticks, each
  answer naming its committed tick and holding that tick's value; a read answered while the game is paused
  and commits nothing; the digest at every committed tick equal with the reads made and without; a dev edit
  that sets a component, one that sets a resource, one that spawns a prefab and one that takes an entity
  out, each admitted at a tick its reply names, shown by a read at that tick and by none before it, and
  given again at the same tick after a rewind, to the same value and the same committed digest; a shared
  setting set over the link, which a rule reads at the admitting tick and not before; a local setting set
  over the link, which changes that screen in its next picture, is in that machine's storage, steps no tick
  and changes no digest, and which that screen's panel then reads as the same value; input held for a seat
  through the link, which a rule reads as it reads a key; a pause, three ticks stepped and a resume, with
  the game's tick as [section 4](#4-scenes-phases-time-and-pause) says; the tick's profile naming every
  rule of the scene in its written order, asked for and then not, with the allocation count of a warmed
  tick equal with the link idle and with `dev` off, and equal again once a watch has ended; and **the
  profile's work counted**, each clock read made to time a rule and each count taken of a prefab's
  entities: zero at every tick from startup to the first profile request, with a client attached and
  reading entities, rising at each tick while a request stands, and standing still from the tick after
  the last request ends. What needs a later work package is proved there: the link under a game in the
  Mac window and in Chrome in WP29, a picture and the session drawn offscreen in WP32, a recording that
  holds a dev edit in WP13, an export with none of the link's code in WP27, the simulator's game in WP7,
  and everything of a match in WP31.
- **WP29:** `F1` in a game run by `thrum run` opening the page, `Game::dev_key` changing and removing the
  key, and `thrum tools` opening the same page; the page beside a game on the Mac and in Chrome, which is
  the `top-down` template's game with its crowd set to 2,000 enemies of one prefab, whose health varies
  across the crowd: one enemy planted with ten times the health the prefab gives and nothing else to
  mark it, found as the first row of the enemies' table sorted by its health column; an entity picked in
  that crowd and its place changed, with a committed read at the tick the page names giving exactly the
  new place, and every T2 capture taken after it drawing the enemy where the capture's own fraction puts
  it between the reads at its two ticks; a slow rule planted in the scene and found from the profile; a
  setting dragged and the game following, with each setting shown with its owner. Its inspection is of
  the page beside the running game, against Godot's remote scene tree and debugger and Chrome's own
  tools, and its reviewer is told that one enemy's health is wrong and not which. The page beside the
  simulator's game is WP7's proof, and its network part is WP31's.
- **WP32:** `thrum mcp` driven by a script as an agent would
  drive it: the 2D starter started with no window, the ship found with its place and the committed tick, a
  picture taken, input sent, ticks stepped and the ship found moved; a second picture, whose reply names
  the committed tick of that second read as its newer tick with the fraction at one, and in which the ship
  is drawn at the place that read gave, where the first picture shows it at the first place; **an edit
  under the pause:** in a game with a rule marked `.even_when_paused()` and an unmarked rule that each
  count their own runs in a resource, and a `Timer` part-way through its wait, with the session standing
  paused, a dev edit that moves the ship to a place steering could not have reached by then, whose reply
  names a committed tick one past the last; a read at that committed tick, which gives the new place,
  the marked rule's count one more than it read before the edit, and the unmarked rule's count, the
  game's tick and the timer's time left as they read before it; the next picture, whose reply names the same session and that
  committed tick with the fraction at one, and which shows the ship at the new place, where the picture
  before the edit shows it at the old. Then the same script
  against the Mac window and the Chrome page, where a frame may lie between two ticks: every step as
  above but the fraction, which need not be one, and the drawn place, which in every picture is the place
  the reply's fraction gives between the reads at the reply's two ticks, with one picture among them
  taken while the ship moves on the game's own clock, whose fraction is under one. Then the chapter's
  list of the link's messages held to the messages the link takes, and each template's `AGENTS.md`
  naming `thrum mcp`.
- **WP31:** in a `TestMatch`, a dev edit and a shared setting sent by a guest refused and by the host
  admitted on every machine, and held by the match's recording, which replays to its digest; **each setting with its owner:** a local setting set over one peer's link,
  which changes that peer's screen in its next picture, is in that machine's storage, steps no tick, changes
  no digest, is absent from the match's recording and leaves the other peers' value as it was, and which
  that peer's panel then reads as the same value; and in a match started with
  `start_match_with_no_window()`, a shared setting sent over the lowest seat's link, admitted at one tick on
  every machine and held by the recording exactly as that seat's panel edit is, the same sent over another
  seat's link refused with the reason, and a dev edit refused; conditions put on one
  peer's link, after which its measured round trip rises by twice the delay and the match stays equal, set
  and read back through `thrum mcp`'s network tool as well; and, beside a match of the Mac and Chrome,
  [the tools page](#the-tools-page)'s network part, with a delay set and the figures rising. Its inspection
  is of that part of the page beside the match.
- **WP30:** with a game running alone on the Mac and in Chrome: a rule's constant changed and saved, in a
  game that declares a prefab in a `prefabs!` block and a record's ID in an `ids!` block, in a
  scene whose level is two maps listed by one record and with a game resource that holds that ID
  and that prefab, after which the rebuilt game's startup refuses nothing, with the prefab and the ID
  declared by both builds, and play goes on from the same tick with the new value, every entity where it
  was, both maps' walls where they were and the resource as it was; **the Mac's window through that
  reload:** the system's window list, read before the save and again once play has gone on, gives the
  window that presents the game the same window number, the same owning process and the same frame,
  and lists for that process after the handoff the windows it listed before, number for number, with
  none new: the game's window and the controls panel, which has a number of its own and is no second
  game window; the game that answers over the dev link is that process, before and after;
  a picture the system takes of the game's window by that number after the handoff, taken with the
  entities at rest, so that committed reads of the rebuilt game a second apart give them the same
  places, shows them at exactly those places, which are not the places the system's picture before
  the save showed them at, that picture taken at rest likewise; no picture the system takes of an
  entity in motion is held to a committed place, since it carries neither its two ticks nor its
  fraction; and a key of one of the game's actions, delivered to that window by the system and not
  sent over the dev link, is answered by a rule that uses the new constant; a frame function changed,
  likewise; **a setting's control changed:** with a shared setting whose slider is declared
  `4.0..=14.0` with the label "Run speed" and stands at 9, the declaration made `4.0..=20.0` with the
  label "Sprint speed" and saved, its field and type as they were: the image is installed and the
  world's value reads 9; on the Mac the controls panel is the window it was, by its number, its
  control reads the new label and the two ends of the new range, and that control, dragged to its far
  end by the system's pointer and not set over the dev link, gives the world 20 at a committed tick,
  which a rule reads; the tools page lists the control with the new label and range; and in Chrome
  the page's control reads the same after its reload. Then, with the world's value at 20, the
  declaration made `4.0..=12.0` and saved: the tool's line names the setting with 20 and 12, and the
  world, the panel and the tools page each read 12; **the recording that starts at that reload**
  holds the image with the setting at 20 and, at the rebuilt game's first tick, the command that sets
  that setting to 12, and no other edit of that setting; it replays on its own in a test, under the
  rebuilt rules, to the run's digest at that tick and at every committed tick after it, and the
  setting reads 12 where the replay ends;
  a component given a field, after which the game starts again in its scene and the tool
  names the component, on the Mac in the window of the same number and process; **a reload that cannot
  keep the window**, on the Mac: a feature of `thrum` turned on in the game's manifest and a rule's
  constant changed and saved, after which the tool's line says the engine is built otherwise and the
  window is opened again, the game stands in its scene by an ordinary entry with the new constant, in
  a window of another number and process, and a second constant saved after that is carried into that
  window with the world kept and the window's number as it then was; **the phase at the handoff:** in a scene of three phases that starts in its first,
  with play standing in the second, part-way through its clock, and the scene's phase, that phase's
  clock and the game's tick watched over the link: a rule's body changed inside that phase, after which
  the new program's first answer names the second phase, with the clock's ticks run moved on from the old
  program's last answer by exactly as far as the game's tick moved between the two, and its ticks left
  down by the same; and a new phase written into the scene's description before the second, with no
  component or resource changed, after which the tool names the phase, and the new program's first
  answer names the scene's first phase, with the game's tick counting from the scene's entry, that
  phase's clock at exactly that many ticks run with the rest of its whole length left, and the scene's
  enter functions run once. That scene's enter functions resume nothing, so its first phase is what an
  ordinary entry gives it. The handoff is all that second proof reads: play is then carried on until
  the scene reaches the added phase in the ordinary way, and its rules run there, which is correct.
  **A scene that resumes its phase:** in a scene whose value carries a phase that is not its first and
  a `PhaseClock` part-way through that phase's length, and whose enter function calls
  `PhaseMut::resume` with both, a component given a field, after which the tool names the component and
  the new program's first answer names the phase the value carries and not the scene's first, with the
  clock's ticks run moved on from the value's by exactly the game's ticks since the entry, its ticks
  left down by the same, and no enter function of that phase run.
  **The scene the edit took away:** with play in a scene that is not the game's first, entered by a rule
  with a game's own `Data` enum among its fields, a component given a field, after which the game starts
  again in that scene with the enum's value read back; then that scene renamed, with every line that
  names it, and saved, after which the tool's line names the scene it could not return to and the game's
  first scene, and the game stands in its first scene with its `Default` value; **a record the world
  names, taken away:** with a game resource holding the ID of a content record that the running
  scene's value does not name, and a rule that reads that record through the resource each tick, the
  record's file renamed with every line of the game that names it, the `ids!` line that declares its
  ID among them, and no type, scene, phase or prefab
  changed: the rebuilt game's startup refuses nothing, though the old build's `ids!` line for the old
  name is still loaded on the Mac; no image is installed, the tool's line names the record that is gone
  and the resource and field that held its ID, the game starts again in its scene by an ordinary entry, the resource reads
  the value the rebuilt game gives it and never the old ID, and play goes on for a hundred ticks with
  the rule reading the renamed record; **a map the level names, taken away:** with a level record that
  lists three maps, a scene that loads every map its record lists as it is entered, and the hero
  standing on the first map's ground, the last map taken out of the record's list and a rule's constant
  changed, and no type, scene, phase or prefab changed: no image is installed, the tool's line names
  the record and the field of the map that is gone and says the level's recipe held it, the game starts
  again in its scene by an ordinary entry that loads the two maps left, and play goes on for a hundred
  ticks with the hero held up by the first map's ground and a level query stopped by the second map's
  wall; **a prefab that came to ask more:** with a game resource of type `Option<Prefab<()>>` that
  holds a prefab, that prefab changed in its `prefabs!` block to ask its spawns for a component the
  game already registers, with every line changed that the build then needs and the resource's type
  left as it was, and no component, resource, scene, phase or prefab's name changed: no image is
  installed, on the Mac as in Chrome, though the old build's declaration of that prefab, asking
  nothing, is still loaded there; the tool's line names the prefab, what it now asks, and the resource
  and field that held it, the game starts again in its scene by an ordinary entry, the resource reads the value the rebuilt
  game gives it, and play goes on for a hundred ticks; **the world's capacity changed:** the game's
  `max_entities(128)` made `256` and the number of entities its scene's enter function spawns made 200
  from 100, each drawn as a shape and nothing else at a place of its own, and saved, with no type,
  scene, phase, prefab, record or map changed:
  no image is installed, the tool's line names the capacity with both numbers, the game starts again in
  its scene by an ordinary entry, and play goes on for a hundred ticks; on the Mac that entry is in
  the window of the same number, and the system's picture of that window, taken at rest, shows a shape
  at each of the 200 places a committed read gives, those of the entities beyond the first 128 among
  them; **queued hands across a
  reload:** with three offers of one type of choice opened to one player in one tick by a phase's enter
  function, which runs once on entry and at no later tick, the first two with
  `.choices_with(weapon_hand)` and the third with `.choices_with(shield_hand)`, two named functions the
  scene lists in `deals` whose cards differ, the first hand on screen and the other two not yet drawn.
  First a rule's constant is changed and saved: the image is installed with the first hand as it was
  drawn and two offers still waiting, and the enter function does not run again. When the first answer
  is given after the reload the second hand is drawn in that tick and not before, by `weapon_hand`
  asked once, leaving out what the first award gave. When the second answer is given the third hand is
  drawn in that tick, by `shield_hand` asked once, and holds that function's cards and none of
  `weapon_hand`'s. Then, from the same standing, the enter function is changed to give the third offer
  fixed choices and `shield_hand` is deleted, with `weapon_hand` and its two offers left as they were:
  no image is installed, the tool's line names `shield_hand` and the type of the offer that waited for
  it, the game starts again in its scene by an ordinary entry, and play goes on for a hundred ticks;
  **a hand for a player who joins after a reload:** with one offer put to each player with
  `.choices_with(hand_for)`, whose cards differ by the player it is asked for, one player seated,
  that player's hand drawn, on screen and unanswered, so that no hand of the offer is undrawn, and a
  rule that adds a bot when an input is given. First a rule's constant is changed and saved: the image
  is installed with the player's cards as drawn. The input is then given, and the bot is dealt a hand
  by `hand_for` asked once, for the bot, which `offers.pending` reads back as that function's cards for
  the bot, while the first player's cards read back as they were drawn. Then, from the same standing
  before the bot is added, the rule that opens the offer is changed to give fixed choices and
  `hand_for` is deleted: no image is installed, the tool's line names `hand_for` and the type of the
  offer that waited for it, the game starts again in its scene by an ordinary entry, and play goes on
  for a hundred ticks; a save that breaks the
  check, after which the old game runs on and the finding is printed; **the two recordings of a
  reload**, made with enemies already spawned and damaged when a rule's
  constant is saved: the first ends at the reload, says so, and replays under the rules it was made with to
  the tick it ended at; the second starts from the image, takes an input after the reload that a rule
  answers, and replays on its own in a test, under the rebuilt rules, from the image through that input to
  the run's digest at every committed tick, with each enemy's place and damage read back equal at its first
  tick; and the second refused, with what stood in the way, by a program whose shape differs; **the two
  recordings of a reload that could not keep the world**, made the same way when a component is given a
  field, in a scene whose value carries three names of things gone before it was entered, which are the
  `Entity` of the first entity the run spawned and the `LevelPiece` of the first thing the run added to
  its level, both of which left with the scene before, and the `Player` of the first bot the run added,
  which a rule removed in the scene before, and which by the end of its first tick has spawned an
  entity, added a rectangle to its level and added a bot: the first ends at the reload and
  replays under the rules it was made with; the second holds no image, starts from the entry of the
  scene the rebuilt game entered, with that scene's value and the world's counts, takes an input
  after the restart that a rule answers, and replays on its own in a test, under the rebuilt rules,
  from that entry through that input to the run's digest at every committed tick; in the rebuilt game
  and again in that replay, after the scene's first tick, the carried handle names no entity and is not
  the handle of any entity alive, `remove` given the carried piece returns `false` and the rectangle
  still stops a level query, `players.status` of the carried player is `Gone` while the bot the scene
  added reads `Bot` under a `Player` that is not the carried one, and the person playing is the
  `Player` they were before the reload and reads `Here`; and the recordings made after the record, the
  map and the prefab were taken away, the capacity was changed, and `shield_hand` and `hand_for` were
  each deleted above, each of this second kind and replaying the same way; **the recording of the queued
  hands that were kept**, which starts from the installed image with two hands undrawn and holds the
  first two answers: it replays on its own in a test, with the enter function that opened the offers
  never run, to the run's digest at every committed tick, with the second and third hands drawn at the
  ticks the run drew them and each equal to the run's, and it is refused, with the function named, by
  a program built without `shield_hand`; **the recording of the offer a player joined**, which starts
  from the installed image with no hand undrawn and holds the input that adds the bot: it replays on
  its own in a test to the run's digest at every committed tick, with the bot's hand equal to the
  run's and the first player's cards as drawn, and it is refused, with the function named, by a
  program built without `hand_for`; a reload
  asked for in a match, refused with the reason. On the simulator, function alone: the constant saved, and
  play going on from the same tick with the new value. The time from the save to play going on, for the 2D
  starter and the crowd of 10,000, recorded.
- **WP18**, beside the proofs above: a `Music(..)` file with four layers cooked into a track and four layer
  constants; `music.layer(..)` read back by `screen.music()`; in the buffer, a layer brought in a minute
  after its track started, sounding from the minute's frame; a frame function that says one volume at every
  frame of a fade, which ends when a volume said once would end it; and, with a game running, a saved `.wav`
  heard on its next play, a saved layer changing the music that is playing with every layer at the volume
  last said; and **a recording put in**, in a track of two layers, calm and boss, each recording a tone
  of its own pitch so that the output shows which sounds, with a game that says boss at nothing through
  its constant and sounds calm: the `Music(..)` file saved with a third recording, hunt, put in before
  boss, and the game's code given a line that says hunt's volume through its new constant. The old
  music plays on with boss still quiet until the rebuilt game runs. Then the observation goes on in the
  rebuilt game's output: the track read back from its mix has the three names in the file's order; with
  hunt said up and boss at nothing, hunt's tone sounds and boss's does not; with boss then said up
  through its constant, which is now the third place, boss's tone rises and hunt's level does not
  change. And a rebuilt game given the store's old two-layer track under the three-layer catalog is
  refused at startup, with the track, both lists and the command that cooks it again.

### What WP1 compiles

WP1 has no window, no input, no prefab and no space query. Its test games are written from this subset, and
may be [sketches with no `rules` module](#1-a-game-one-crate-one-package-one-value), which `test()` steps:

- **The game and its scenes:** `Game::new`, `.scene(..)` with one function and with a tuple, `.resource(..)`,
  `.component::<T>()`, `.max_entities(..)`, `.tick_rate(..)`, and `.test()` and `.test_in(..)`, which return
  a result; scene types that
  derive `Scene`, with and without fields; in a scene, `resource`, `on_enter`, `on_exit`, `rules`, `phases`,
  `phase(..)` with `on_enter`, `rules`, `on_exit`, `lasts`, `then` and `then_run`, and `add`.
- **Rule parameters:** `Query` with `With`, `Without` and `pair_mut`, `Single`, `Res`, `ResMut`, `Entities` (`spawn` of a
  tuple, which returns its `Entity`, `despawn`, `insert`, `remove`), `Events` and `Emit` for the game's own
  events, `Tick`, `Random`, `Scenes`, `Phase` with `clock` and `PhaseMut` with `resume`, and a struct that derives
  `Params`; `every`, `when` and `par_each`.
- **Data:** the `Component`, `Resource`, `Data`, `Event`, `Scene` and `Phase` derives, `Timer`, `Cooldown` and
  `PhaseClock`,
  with plain components in place of transforms and looks. `Num` and `Vec2` are the profile's numbers as they
  stand, made from integers. Literals, angles and `Vec3` arrive with WP2.
- **The harness:** `step`, `step_ticks`, `step_for`, `step_until`, `spawn`, `despawn`, `set`, `get`,
  `resource`, `set_resource`, `count`, `find`, `single`, `alive`, `phase`, `scene`, `in_scene`, `go_to`,
  `go_to_phase`, `run`, `events`, `digest` and `rewind`.

From the examples, that is: example A's `Score`, `drop_rocks` with its cadence, `fall`, and `Play` and
`GameOver` joined by `go_to` with the score as the scene's field; and example E's `Run`, `Stage`, its three
phase blocks with their lengths, `next_wave`, `enemies_die`, `heroes_fall` and `clear_enemies`, with a tuple
in place of each prefab and a plain position in place of `Transform2d`.

## Risks

1. **Core cannot apply structural edits after each system inside one transaction.** Early sign: WP1's first
   item, which is written to be tried before anything else. If it cannot be built, the builder ends `BLOCKED`
   and the planner brings the owner the choice, because R2 is the owner's.
2. **The API in the examples cannot be built as written.** The likeliest places: an action map read as plain
   fields over the input frame, a control function with its context as a predicted controller, the access
   check made on what exists and seen through a parameter struct, frame functions with no window, and the
   interface kept from a per-frame description. Early sign: WP1, WP2, WP5 and WP6. The builder writes the
   difference in the log and ends `BLOCKED`, because a change of shape is the owner's to approve.
3. **A convincing fake of K2:** an example that reads plainly because the plumbing moved into a helper file
   of the game. Early sign: the reviewer's count of game lines includes every file of the game.
4. **The surface is too wide to document well.** Early sign: WP1's surface check, which fails a public item
   with no example, and WP8's agents.
5. **Angles and 3D turns in the profile differ on one target.** Early sign: WP2's conformance run. The fallback
   is a table.
6. **Compile errors from typed parameters read badly.** Early sign: each work package's mistakes item, which
   holds the message text.
7. **The layer costs the crowd its speed**, with a barrier after each rule and layers rebuilt on change.
   Early sign: WP2's cost record.
8. **Turning, textured models change passes the V1 exit stands on.** Early sign: an exact image that moves in
   WP4. A row that does not turn and has no texture is placed and shaded exactly as today.
9. **A wrong substitute for K7:** a fresh agent that succeeds because it read the examples' source in the
   engine checkout. Its brief allows the guides, the one file and the template, and its record lists every
   file it opened.
10. **A target's program cannot carry the list of `prefabs!` and `ids!` blocks.** Registration at link time is
    ordinary on the Mac and the simulator; on the browser target it needs the program's constructors run at
    start. Early sign: WP11.3 on the Mac, and WP2's conformance runs, whose trace row carries how many
    prefab names the SDK knew before it read the game's description. If a target cannot carry the list, the
    builder ends `BLOCKED`, because rooting a block by a line of game code is a change of shape.
11. **A 3D game's action set does not fit `SESSION`'s input frame.** Three 16-bit axes carry every button,
    `Axis` and `Stick` of the set, and a `Heading` rides an action. Early sign: WP2.4, which holds a set of a
    `Stick`, a `Heading` and four `Button`s that must fit. If an ordinary set cannot, the builder writes a
    proposal in `SESSION`'s log (ruling 4) and ends `BLOCKED`.
12. **An entry of the extension map turns out to need a core name changed.** That would mean the shape was
    not locked. Early sign: the design review of this design, which checks each entry against the core, and
    the plan of the first entry the owner asks for. The planner brings the difference to the owner before
    anything is built.
13. **The built program cannot carry its rule sources' digest without a line of the game.** `run()`'s
    refusal of unchecked rules, and the rule-set identity, both rest on that digest being fixed when the
    game is compiled. `SESSION`'s reference derives one in a build script, which a one-file game does not
    have. Early sign: WP3's item for a game built by Cargo alone. If it needs a line of the game's code, a
    second source file in the one-file starter, or a way to start a game that `cargo run` does not reach,
    the builder ends `BLOCKED`, because each is a change of shape.
14. **`SIM-3D` and `AUDIO` are not planned yet.** WP16 and WP18 wait for them, and WP17, WP8 and WP19 behind
    those. Early sign: the status page shows either with no plan while WP7 is being built. Nothing before
    WP16 waits: the 2D SDK, multiplayer, saves, the simulator and gamepads are built without them.
15. **No agent can hear a game or hold a pad.** An agent proves what was asked for and that it arrived: the
    samples in the mix, the action a pad state fills. Whether a pad feels right and a game sounds right is
    the owner's, in WP19, and a "no" there reopens WP15 or WP18. Early sign: the first capture of a mixed
    buffer, and the first scripted pad run on the Mac.
16. **A terrain cannot be drawn from the source it is stood on.** The engine draws cooked meshes, so the
    cooker must make a terrain's mesh and its collision heights from the one height image. Early sign:
    WP59 compares the decoded draw and collision before WP63 submits the ground. Repair a mismatch
    at the common grid cook so terrain queries and the drawn surface keep the same diagonal.
17. **A save that keeps entities outgrows its limit** in a game with thousands of them. Early sign: WP13's
    record of a save of a thousand entities beside the 64 KiB default. `#[save(max_kib = n)]` raises it.
18. **The compiler cannot hold `keep.all` to what a prefab's spawn must bring**, or says it in words nobody
    can read. It is a bound over two lists of types, as a spawn's own check is. Early sign: WP13's first
    doc test that must fail. If the type cannot say it, the builder writes the difference in the log and
    ends `BLOCKED`: the same check made when the capture first runs is the fallback, and moving a mistake
    from the compiler to a run is the planner's to bring to the owner.
19. **A transform cannot carry a followed move's path to the end of its tick without every entity paying
    for it.** `follow` is a call on plain data, as `teleport` is. Early sign: WP12's followed-move proof,
    and the size of a transform before and after it, which WP12's builder records. If only a path kept in
    every transform can be built, the builder ends `BLOCKED`, because the crowd's cost is the owner's.
20. **A function's name is the compiler's rendering of its path**, which two versions of the compiler may
    spell differently. [The promise](#3-rules-and-the-tick) is one version of the compiler: every profile,
    feature set and target it builds draws alike. Two programs built by two versions are two builds, and
    the build is in [the rule-set identity](#11-multiplayer-an-opt-in-over-input-only-networking), so they
    start no match together; a recording replayed by a program built with another compiler may draw
    differently, as it may after any change to the rules. Early signs: WP1.3's literal draws in a debug
    and a release build, and WP2's digests on the three targets, which one compiler builds. If a profile or
    a target renders a path differently, the builder ends `BLOCKED`.
21. **Rust gives two functions one path**, as it does two declared under one name in two blocks of one
    function's body. [The SDK refuses the pair](#3-rules-and-the-tick) where both take `Random`, by asking
    whether the two have one Rust type. Early sign: WP1.3's pair. It also gives a function declared in the
    body of a root function named `rules` the path of one in the module, which no type can settle where
    only the outside one is registered, so
    [the check holds the name](#1-a-game-one-crate-one-package-one-value). Early sign: WP2.10's three
    games. If the check cannot learn the root's names from the compiler, the builder ends `BLOCKED`.
22. **The engine does not build or run on the released wgpu crates.** Early sign: WP24's first build of the
    packaged crates with no patch. If the Mac cannot be made to run without the pinned backend, the builder
    ends `BLOCKED` with what stood in the way, and the planner brings the owner the other course: the three
    wgpu crates published under names of Thrum's own, which is more to publish and to keep in step.
23. **The package's name.** `thrum` on crates.io is another project's. The design keeps the library's name
    and makes the package's a setting, so the owner's choice costs one line. A binary named `thrum` from that
    project could shadow the tool on a maker's path, and the tool's first message says which program it is.
24. **A first build is slow.** An outside game compiles the engine from source, some minutes on this Mac.
    Recorded in WP23, as a tripwire. Prebuilt parts are not planned.
25. **The dev link becomes a second way to change the world.** It would break replay and a match. Every
    change it makes is input at a tick. A dev edit is proved through a rewind in WP28, a recording in WP13
    and a match in WP31, and a reviewer's question in WP28 asks for any path from the link to world state
    that is not input.
26. **A world image does not survive a rebuild** that changed no type, because a layout moved. Early sign:
    WP30's first reload. The fallback is the restart in the same scene, which WP23 already gives.
27. **Docs written a chapter at a time do not make a book.** WP25 and WP8 read it whole, the second with
    fresh agents, and what they find is planned from their reports.
28. **This module is one lane of thirty-three work packages.** The game is served in order, and a later
    requirement waits for the ones before it. If that proves too slow, the tool can become a module of its
    own with its own builder: it is a crate apart, and the seam is [the dev link](#the-dev-link) and the
    launch contract. That is the lead's and the owner's call, and is not planned.
29. **The engine does not stay loaded once under a game that is loaded again.** It cannot be built as a
    library that two builds of a game share, or a rebuilt game brings a second copy of some engine state
    with it. Early sign: WP30's first reload on the Mac, which is built before any other case. Nothing
    else keeps both the window and the presentation path an exported game has, so the builder ends
    `BLOCKED` with what stood in the way, and the planner brings the lead the other course: a process
    that only holds the window and shows the pictures of a separate game process, which gives a game in
    development another presentation path than the one it ships with.

## Proof

- **Correctness**, where a fault is silent and costly: written order and what a rule sees; equal digests when
  a run is repeated, rewound and replayed, and on the three targets; a refused tick leaving the world
  unchanged; the access checks; a match that stays equal, in 2D and in 3D. CPU tests on small worlds.
- **Equal digests are never the only witness.** A digest that left something out would agree with itself. So
  a refused tick is proved by reading the components, the resources and the entities back, value by value;
  the digest is shown to change when any one of them changes; and the crowd's trace carries witnesses of the
  work it claims.
- **Mistakes**: one test for each row of [the table](#12-mistakes-that-explain-themselves), holding the
  message's code, object, cause and next step.
- **The surface**: no type of another crate in `thrum`'s public signatures, Rust's own and the game's own
  apart; an example on each public item; guides that compile.
- **The shape**: a design reviewer checks each entry of the extension map against the core: it names its
  extension point, adds names and changes none.
- **Looks**: the kit games drawn on the Mac and in Chrome, inspected in motion through T2 capture.
- **Sound and pads**: in tests, by what was played and what reached the mix, and by the action a scripted
  pad fills. How they sound and feel is judged by the owner, once, in WP19.
- **The docs**: three fresh agents, commissioned by the lead as `CREATOR`'s was, one for each kind of game,
  each then asked for a change the guides did not show.
- **Cost**: the tripwire records above.
- **The tool, from outside**: every proof of the tool runs in a folder outside the engine's checkout, with
  the checkout out of reach, so a path back into it fails the proof.
- **Ready to publish**: a game built from the packaged crates through a registry on this Mac, with no
  patch, and no path and no git source among what it depends on.
- **Hosted play**: a match in a test with a service inside it, then one real match of the three targets
  under A0's conditions, by invite code.
- **The dev link**: a dev edit through a rewind, a recording and a match, each in the first work package
  that has what it uses, and a closure with none of it in a game built without `dev`. The tools page is
  inspected beside a running game.

## What a builder may change

The core, the reference and the worked examples are the shape the owner approved. A builder may change a **spelling**: a
method's name, an argument's order, a derive's attribute, where the game's code would read as well or better.
Each is a line in the log. A builder may not change the **shape**: add a concept a game maker must learn,
remove one of the fifteen words, change what a rule sees or when its edits land, change the written order,
change what a control function may read or which of it a match runs ahead, change what happens in a pause,
move a number between the portable kind and the float kind, move a line of plumbing into game code, make a
game name an engine crate, build an entry of the extension map that
[the work packages](#the-work-packages) do not give its work package, or build something that closes one of
the eight extension points. Where the shape cannot be built, the builder ends `BLOCKED` with the difference, and
the planner brings it to the owner.

When a work package is Done its examples in this design are replaced by the ones that compile, so the design
keeps reading as what is true.

## Open questions

- **How many entities a world holds by default.** WP2's builder chooses from the cost record and documents it.
- **How the check asks the compiler what the crate's root names `rules`.** The SDK learns a registered
  function's module from its path, and [the check](#1-a-game-one-crate-one-package-one-value) makes that
  path the module's alone. WP2's builder chooses how the check asks, and says in the log what it runs.
- **How the built program comes to carry its rule sources' digest with no line of game code**
  ([risk 13](#risks)). WP3's builder chooses, for `run()`'s check, and says in the log what a game maker
  sees. WP5 derives the rule-set identity from the same digest, with the content and the build.
- **Whether 64 KiB is the right default limit for a save.** At the host's frame budget it takes about a
  second and a third to bring in to a match. WP5 records the time it measures.
- **How a followed move's path reaches the end of its tick** ([risk 19](#risks)): what a transform carries
  and where the legs and their times are kept. WP12's builder chooses, and says in the log what an entity
  pays whose path is one straight leg over the whole tick.
- **Which fixed direction is the normal where no way out is the shallowest.** WP2's builder chooses, and the
  reference says it.
- **How WP17 reads a height image.** Its adapter targets WP58's grid. The project supplies cell spacing.
- **Which sound formats a `MusicAsset` streams from.** `AUDIO`'s planner chooses, and WP18 follows.
- **How the tool learns the revision it was built from**, for the dependency line a template writes and for
  the comparison with a game's `thrum`. WP23's builder chooses, and says in the log what a maker sees when
  they differ.
- **Which program builds the book's site, and which library speaks MCP.** WP25's and WP32's builders choose,
  register what they add, and say why in the log.
- **How an action set is packed into the input frame**: how many presses a button's count holds, above the
  three the design asks for, and how fine a stick is. WP2's builder chooses from what fits, and the reference
  says it.

## Linked game fixtures run within the fast test budget (WP21)

Fifteen runtime cases in `thrum::it` compile and link a disposable game inside the timed test.
Ten timed out together in the second workspace run on `f4096dc5fffe` and passed individually in
1.49–4.60 s. Five others timed out on `55c61b79125f` and took 8.391–9.285 s in the second run.
WP12 already split multi-game cases and stripped the executables. Build the fixtures before nextest
times the cases. Reuse the Cargo-built fixture pattern in `level_content` where it preserves the
game's declarations, rules-module identity and allocation counter. Isolate incompatible declaration
sets so another fixture cannot supply a missing definition or make a valid game fail at startup.
Actual compile-fail diagnostics still need the compiler.

WP21.1 runs these fifteen cases on the default scheduler with retries off. Keep their existing
assertions and the filters used by open items.

- The linked arrival case, both `prefabs` cases, both linked ownership cases and the linked glyph
  placement/replay case.
- The four `mistakes_prefabs` cases for a missing part, prefab overlap, tuple-part overlap and a
  disabled ancestor.
- `family::prefab_under_lands_at_the_next_rule` checks that the spawning rule sees no child yet.
  The next rule sees the child, its parent and its world position.
- The four `mistakes_prefabs::linked_declaration_` cases each start their own game with a missing
  definition: a defined sibling, an unused block, use as a base and use as a part. Each checks the
  T0210 startup message for the prefab name and constant, the declaring block, the cause and the
  suggested `Game::prefab` fix.

GATE-TIME WP21 owns scheduling overlapping workspace builds.

## Compiler arguments for compile-error fixtures (WP22)

The six SDK compile-error tests need the real compiler. In the merge runner's
`build/<package>/<unit>/out` layout, `compiler_dependencies()` enumerates every unit output.
The callers in `mistakes.rs`, `numbers.rs` and `prefabs.rs` each put those paths on the
command line. With 6,363 debug units, the OS refused to start the compiler.

Give all three callers one way to pass dependency search paths. The number and total byte size
of arguments passed to the OS must be independent of the number of stale units. A rustc response
file scoped to one invocation meets that bound. Selecting only the dependencies of the linked SDK
also meets it. Preserve the flat `deps/` layout used by package tests and the existing compiler
modes, including JSON diagnostics, metadata-only checks and compilation of a binary.

## A repeat run builds on the last one (WP45)

`thrum run`, `serve`, `check` and `shot` all pass through the rules check before they build the game.
For a game whose root module holds an item a macro could expand, the check asks the compiler for the
root's items: `check_root_name` in `tools/thrum-cli/src/rules/probe.rs` runs `cargo rustdoc` with
`RUSTC_BOOTSTRAP` set, in the game's own target folder. `proc-macro2`'s build script asks Cargo to run
it again when that variable changes, so the step rebuilds `proc-macro2` and everything built on it, and
the declaration probe that follows, without the variable, rebuilds them a second time. Measured on a
warm `multiplayer` game on 12 December 2026: 21 crates in the first step and 74 in the second, on every
run. A game maker pays that on each `thrum run`, and PLATFORM-RUNTIME-MAC WP9 cannot build a game
before its display lease, because the leased run always compiles.

The rule: **nothing the rules check does may change what the game's shared build is keyed on.** The
steps of one command, and the same command run twice, must leave Cargo's record of the game's
dependencies as the game build left it. A step that needs a compiler environment or flags the game
build does not use either works in a folder of its own under the game's target folder, or gets its
answer without them. The builder chooses which, by what the first run and the repeat run then cost.
The same rule covers every other variable or flag the check sets for one step only, such as
`THRUM_WEB_RULES_PROBE`, which `thrum`'s own build script watches.

What stays as it is: the tool needs only the stable toolchain; the check refuses the same games with
the same messages, the root-name refusal with its file and line among them; the receipt of checked
rules and the digest the game is built with are unchanged.

What counts as compiling is Cargo's own account: a unit Cargo does not report as fresh. The check's
two small helper programs, which the tool compiles itself with `rustc` and which have no dependencies,
are outside it. WP45.1 measures a command up to the end of its game build, which is where a leased run
must already be fresh.

## What the next work packages start from

**WP3.** Once [RENDER-2D WP7](../RENDER-2D/DESIGN.md#3-sprite-rows) lands, route Skylark's cooked hero through the
retained world row. For WP3.10, trace the published pair and host alpha from the frame function to the GPU draw.
Mark the hero for picture transforms at extraction. Submit its selected frame and picture-local appearance,
including flash colour and amount, scale and offset, through WP7. WP3.10 follows the SDK's flash across a
dropped picture and checks the restored geometry and black marking after expiry.
Refresh the affected Mac, Chrome and offscreen T2 captures. Keep the record drivers with the module's evidence.

**WP23.** WP3 left `cargo play` as an alias that runs `scripts/play_game.py` from an engine checkout. What
that script does moves into the tool's crate, which the checks name `thrum-cli`, with one integration test
target, `it`. Both are registered when they land, under
[ruling 12](../ARCHITECTURE.md#seam-rulings-for-track-8). `cargo play` keeps working in the checkout through
the same code, because WP6's and WP4's items run it. The outside games of WP23.1 to WP23.3 and WP23.7 name `thrum` by a
git source, and the commit being built is not on the remote, so that source is a copy of the commit inside
the scratch folder. The templates carry the two `[patch]` lines for the pinned backend, and until WP24 a game
cannot build without them. `thrum`'s changelog starts here, with what a game can now use. The four SDK
messages that name `cargo play` today, in `game/assets.rs` and `game/checked.rs`, name the tool's command
instead, and WP23.5 keeps them so. The `platformer` template carries two levels, as Skylark does, which
`thrum run --scene` starts by name. The restart of WP23.7 and WP23.3 needs more than a level: a scene that
play reaches, that the command did not launch, and whose value no `--scene` argument can write. The proof
adds that scene to the game it made from the template. A rule enters it from the first level with the
level's ID, an enum the game derives as `Data`, a prefab the game declares, and three names of things
gone by then: the `Entity` of the first entity the run spawned, the `LevelPiece` of the first thing the
run added to its level, and the `Player` of the first bot the run added, which a rule of the first level
removed. By the end of its first tick the scene has spawned an entity, added a rectangle to its level
and added a bot. The proof's edits are made to that scene, that enum, that level's record and that
prefab's name. Each carried name is the first of its kind the run gave because a world that counted
from nothing would give that number again to the first thing the returned scene spawned, added or
seated. WP23.2 keeps the plain restart of the `2d` game, and runs it by `thrum run --mac` and by plain
`thrum run`, which on a Mac are one command.
WP23.4 is proved where each command is dispatched, in a game folder the test
makes, and not on the comparison function alone. WP23.6's chapters are what the first outside game's
session reads next (O12). That game was not made by `thrum new`, so the chapters say what a game's manifest
holds until WP24, the git source and the two patch lines, and how a game that moves its revision forward
gets the tool that matches. The guard of WP23.6 reads every page under `docs/sdk/`, so each later chapter
is held by it without a new guard.

**WP24.** WP24.2's build on the released wgpu crates comes first, because [risk 22](#risks) is found there.
Its game is made by the tool installed from the registry, so the template's engine line for a tool built
from a packaged release is built here. The two patched wgpu copies are not on the registry: the template's
two patch lines name them in Thrum's repository, as WP23's do, through a copy of the commit in the scratch
folder. The capability record that WP24.2 reads is the running game's, which names each hardware feature
it admitted.
The change inside `thrum-render`'s capability code is gating only, under
[ruling 10](../ARCHITECTURE.md#seam-rulings-for-track-8): with the pinned backend nothing the engine draws
changes. V1 work packages are open in that crate, so the builder integrates on what has landed and keeps
their tests passing. The package's name is one setting, `thrum-engine` until the owner says otherwise, and
the library stays `thrum`. Nothing is published or tagged and no licence is added: `publish` stays off in the
tracked manifests, the registry of WP24.2 is a folder on this Mac, and the workspace's version stays where it
is.

**WP34.** The workspace uses the Mac shell’s default qualification compression. The packaged SDK opts
out so the Mac reference can build with its target C compiler disabled. Both paths use the same
`thrum-app` manifest. The default Mac normal dependency graph must enable `qualification-compression`
on `thrum-app` itself and resolve `zstd` with `zstdmt`. These select and build the compressed spool
writer in a non-test Mac build. The default feature must keep SHA-2 assembly off non-Apple targets, including
when Cargo resolves the native test dependencies.

**WP33.** WP6's code is on the main branch, and WP33 changes two places in it. `TestScreen::activate` in
`crates/thrum/src/game/screen.rs` hands a named target to `ButtonView::clicked` in
`crates/thrum/src/frame/ui.rs`, which takes it on the first control that matches while the picture is
still being described. So a control behind a modal described later takes it, and what its handler wrote
to a `Screen` value stays after the call fails. The path taken after an explicitly discarded picture
already finds the control among the submitted controls and presses it by identity, as `Interface::key`
does for Enter and as `game/play/hosted/interface.rs` does on a screen: that becomes the only path, after
the picture a question runs. `test_screen::an_action_resolves_and_activates_one_picture_even_when_the_next_picture_changes`
holds the old rule, one picture and Shield delivered, and is rewritten to the new one. In
`crates/thrum/src/input/offer.rs`, `Book::admit` judges a reply and `Offers::accept` judges it again
against the offers still open, after `Book::synchronize` has removed an expired offer and `Book::end_phase`
a phase's. Both remove an offer whole, so a part kept for the one player whose answer waits, while the
others' parts close, is new. `Book::waiting` keeps a reply until some `accept` runs and nothing ends its
wait, where `State::commands` is cleared as the first tick that is not paused ends: the end of an answer's
hold with that tick, and the report of one lost unread, are new too. The report is read where the wait's
is, from `TestScreen::diagnostics`. WP6.2's cases stay as they pass today. WP33 runs none of WP6's
inspections.

**WP6.** WP33 is built first, and nothing else of the fourth review is open: prove WP6.4 and WP6.6 again
on WP33's code. WP3 supplies the play context, pointer capture and solo pause.
[GAME-UI WP4](../GAME-UI/DESIGN.md) supplies focus, hit testing and input routing for the submitted layout.
Example E's card loop serves the live insertion in WP6.7: offer A, B and C from the start, declare only A
and B first, then insert C between them while B has focus. The windowless roster exercises a returning
player's hand and, for WP6.11, a joining player's. A scene's `deals` line is new with this work package: startup
keeps each scene's listed functions, and an open offer holds its function's name. WP5 covers the network connection, WP7 the phone shell and WP15 the pad. WP6.10 is the `ui`
feature, the `top-down` template and the book's chapter. The chapter teaches the four things the first
outside game builds next (O12): a status display, a pause menu, a choice of cards from an offer, and a
title page and a result page. Its template and its chapter name `thrum` commands, which
WP23.5's guard reads.

**WP28.** WP23 left a tool that starts a game and is told its scene at each entry. The dev link is the
general way into a running game, with the game's side behind the `dev` feature, and the builder chooses
whether WP23's telling moves onto it. Its CPU tests are in the tool's
test target, `thrum-cli`'s `it`, which builds its fixture games with `dev` and without, so no test file
sits behind a Cargo feature. WP28.1 is WP4.2 as approved and needs no `dev`: it builds local settings,
their storage and the panel's side of a setting, in `thrum`'s own `it`. All four items are CPU tests on
a game with no window, with ticks and pictures stepped by the test, and none needs the GPU. So WP28
builds the link's two ends and every message the tools page uses, and stops there: `thrum mcp`, the
link's picture, the session drawn offscreen and the chapter that lists the messages are WP32's, and the
game in the Mac window and in the Chrome page is attached in WP29. The count of profiling work in
WP28.4 is taken where the work is done, at the clock read and at the count of a prefab, and nowhere
else. Nothing here needs a match, and no code for one is built: the link's authority in a match and
network conditions are WP31's, and `.multiplayer(..)` does not exist yet. A recording is WP13's, so
WP28.3 proves a dev edit by a rewind.

**WP29.** The page is a client of WP28's link, served by the tool on loopback. WP28 proved the link on
a game with no window. This work package attaches the game in the Mac window and, through the tool's
own server, the game in the Chrome page, and `CREATOR`'s profiler rows supply the frame's profile, read
as built. Its proof runs beside the `top-down` template's game from WP6, made outside the checkout,
with its crowd set to 2,000 enemies of one prefab and two things planted: a rule that does needless
work, and one enemy with ten times the health the prefab gives. The other enemies' health varies
across the crowd, as a crowd's does once a fight has worn it down, and nothing but that one value marks the
planted enemy, so it is found by sorting the table and by no other route. The page has three parts
until WP31 adds the fourth. A browser driven by a script works the page, and the game beside it is
captured through T2, whose record of each submission gives the two committed ticks and the fraction,
so the proof needs no person at the screen and no picture from the link. An edited place is judged as
[a picture](#the-dev-link) is: the committed read gives the new place exactly, and each capture is
held to its own two ticks and fraction.

**WP32.** WP28 built the link and WP29 attached it to the game in the Mac window and in the Chrome
page. This work package adds the link's picture, the session with no window, which is the game drawn
offscreen and needs the GPU and no screen, and `thrum mcp` over them. T2 capture supplies a picture
with its record of the submission, as `thrum shot` uses it. Its items are WP28.5 to WP28.8 as approved,
renumbered. The chapter lists the link's messages with their version, and a test holds the list to the
messages the link takes.

**WP4, while parked.** WP4.2 moved to WP28, as WP28.1, with its statement and check unchanged, and WP28
builds local settings, their storage, the panel's side and the admitted edit. WP4's panel for a 3D scene
stands on them. Example B and [seam ruling 8](../ARCHITECTURE.md#seam-rulings-for-game-sdk) distinguish the rule's
turn between ticks from the decorative turn applied for a picture. The existing starter, stones and
lighthouse supply the authored scenes and parameter files, and their SDK versions live beside them until
WP10. WP12 supplies the shared settings resource, and panel edits reach it through tick admission.

**WP4 and WP6** follow [WP21's fixture rules](#linked-game-fixtures-run-within-the-fast-test-budget-wp21):
CPU guards stay in the existing `thrum::it` target, linked game fixtures are built before Nextest times
them, incompatible declarations are isolated, and each uses the smallest game that distinguishes the
outcomes. Only compiler diagnostics need the compiler inside a test. Ticks, input and frame time are
advanced explicitly, and captures and timing records stay in the work package's evidence.

## SDK integration checks

- **WP4** keeps the legacy `thrum_app::sky` scenes until WP10 under seam ruling 6 and preserves the
  stationary `MeshPlacement` layout. Keep `templates::` a fast file check. Build and test the external
  `3d` template in `WP4/check.py`, and wire 3D `Scene::shader` -> `COOKED-DRAW`'s `MaterialReload`
  (`cooked_surface`) (`change_and_see_3d::` in `thrum-cli::it` plus Mac and Chrome `reload` proofs in
  `WP4/check.py`) alongside 3D `Camera3d`/`Model` Stage 3 input-trace presentation diffs (`input_trace_3d::`
  in `thrum-engine::it` with `--features dev`).
- **WP16 and WP17** expose 3D space and terrain even with `--no-default-features`, reuse `DYNAMICS-3D`
  WP6's `Collider3d`, feed `Level3d`'s `FixedLevel` and stable `LevelPiece` IDs into `physics3d::step`,
  and wire `LevelMut3d` piece edits into Stage 2/3 input-trace diffs (`input_trace_level3d::` in
  `thrum-engine::it` with `--features dev`). Ensure `thrum-sim3d` is registered on `thrum-engine` in
  `.config/architecture.toml` when WP60 or `DYNAMICS-3D` WP6 first needs it. Under seam ruling 9, WP17 uses the WP59 cook for
  mesh and collision, promotes texture edits live and holds changed solid geometry until restart.
- **WP26** uses the existing `thrum-matches` HTTP protocol and GAME-UI browser clipboard route under
  seam ruling 14. **WP27** keeps `export_guards::` offline and fast for refusals and `--no-dev`
  closure checks. Build, scan and measure all four release exports in `WP27/check.py`.
- **WP25** covers seam ruling 15’s guides and `docs/MATCH-HOSTING.md` in
  `scripts/test_sdk_guides.py` through `Book.test_standalone_book`, the surface guard through
  `test_sdk_guides.Coverage` and the generated files through `test_sdk_guides.Llms`. The guard reuses
  `scripts/sdk_surface.py`'s rustdoc reading. The tool's docs command is tested in `book::` in
  `thrum-cli::it`. **WP97** builds and serves the site in `WP97/check.py`. The program that builds it is
  not a dependency of `./dev check`.
- **WP85, WP79 and WP80** keep CPU guards offline (`frame_costs::`, `frame_layers::` and `pixel_source::`
  in `thrum-engine::it` with `--features dev`, and their `_cli` twins in `thrum-cli::it`) and prove the
  Mac offscreen and hardware Chrome records in their own `check.py`. Each adds its tool and its schema to
  the agent chapter, which WP25's guard then requires.
- **WP30 and WP93** precompile separate library variants for `code_reload_world::` and
  `code_reload_recordings::` in a `.config/nextest.toml` setup script outside the ten-second timer.
  WP30.3 stays unattended. WP93.1 (split from WP30.6) uses `THRUM_BACKGROUND=0`: check the unlocked console,
  Screen Recording and Accessibility before taking `gpu`; missing permissions mean `BLOCKED needs_access`.
- **WP90** keeps `change_and_see::` CPU guards offline in `thrum-cli::it` and runs real Mac (`offscreen` and
  leased `mac-metal`) and hardware `chrome-webgpu` 2D warm-reload proofs (`shade_sprite` on `SpritePass`) in
  `.orchestrate/evidence/GAME-SDK/WP90/check.py`, recording warm `step_ms` breakdowns, compiled unit counts
  and machine load as tripwires rather than flaky wall-clock gates. 3D `cooked_surface` (`MaterialReload`)
  wires in `WP4`.
- **WP91 and WP92** keep CPU trace proofs (`disposition` Router witness tests in `thrum-ui`,
  `input_trace_routing::` and `input_trace_rules::` in `thrum-engine::it` with `--features dev`, and
  `input_trace_cli::` in `thrum-cli::it`) offline, and prove paired `T - 1` and `T` T2 submitted frames and
  pixel-diff bounding boxes on Mac offscreen Metal and hardware Chrome WebGPU in
  `.orchestrate/evidence/GAME-SDK/WP92/check.py`. Adding `#[cfg(feature = "dev")]` test modules to
  `crates/thrum/tests/it.rs` requires appending `it` to the existing `thrum-engine` feature line in
  `.config/long-tests.txt` (`thrum-engine features=multiplayer,dev lib it`) so `scripts/repo_check.py`'s
  `check_feature_tests` covers `it` without adding a new main-tier line. Every new public item in
  `crates/thrum` (`ShaderAsset` and `Scene::shader`) carries a runnable doctest and exposes only
  `std`/`core`/`alloc` types so `scripts/sdk_surface.py` passes unchanged.
- **WP8** enforces seam ruling 5 in `repo_check.py` and `game_gate.py`. Exempt the proving ground and
  its iPhone app, engine proofs under `examples/`, old sky-kit scenes until WP10 and the sibling
  showcase until WP9. **WP9** removes the `v1-game` package exemption from `.config/architecture.toml`.
  Retain the narrow `thrum-app` exception for the sibling showcase’s thin iPhone shell and check
  that it compiles for `aarch64-apple-ios-sim`.

## External terrain and capture

From 13 December 2026 the forest valley is an independent SDK consumer. This design follows inspection of
the V01–V08 log, example index 7f99e2f8460a, the SDK tool and the proving ground. First a maker can change
a bank and see it under daylight from their own four camera marks. Walking over a tile edge changes neither footing
nor shading abruptly. The second target loads the same world. The owner and valley team own generation,
conversion, asset selection, composition, routes and artistic acceptance. Nothing in Thrum reads their index,
runs their builder, depends on a sibling checkout, or changes either V1 project, pins or baselines.

### Authoring surface layers

Use `scripts/sdk_surface_layers.py` for WP86, WP87 and WP88. WP86 precedes WP57’s landscape driver.
WP87 reuses both WP86 clients with independently authored data.

WP86 tries the [shared interface](../ARCHITECTURE.md#walking-scale-terrain-materials) against
a disposable catalog and shader prelude before provider implementation. Compile two outside
clients and validate WGSL, including branching on equal-roughness surfaces. Return friction
requiring an interface change to the planner in LOG before dependants start.

WP87 extends the WP58 manifest with optional terrain appearance v1. The terrain references
a catalog surface by explicit nonzero u32 key, shared across its tiles and levels. Different
terrain records can share or independently name surfaces. Keys survive edits, sorting and
recooks. Omission retains WP65. Describe the following in the installed guide and example.

- Broad sRGB colour and one linear coverage plane per layer plus optional linear wetness
  (absent means dry) share a rectangular grid of at least two samples per axis spanning the
  terrain endpoints in WP58 order. Resolution may differ from heights. Samples at both ends
  map to texel centres. Use RGB8 colour and R8 masks covering [0,1] in row order.
- One to four layers each have a unique nonzero local u32 key, finite positive metres per
  repeat, periodic sRGB RGB8 colour, linear RGB8 tangent normal (+U,+V, outward, 128 flat XY)
  and linear R8 roughness. Match dimensions within each triple. Name one default key.
  Use the same relative file, length and digest rules as heights.
- An optional project WGSL file selects the [surface hook](../COOKED-DRAW/DESIGN.md#sampling-the-current-surface).
  Ship the declarations and examples. Include source and keys in appearance identity only.
  Reject duplicate definitions, unresolved keys, fifth layer, incompatible registration,
  invalid scale, length, digest or shader with WP58 diagnostics and preserve the last good set.

WP87 cooks through WP61 and exercises the installed tool on both WP65 targets with the
[TERRAIN walk](../TERRAIN/DESIGN.md#proof-on-independent-ground) on uniform tiles. WP88 adds
the same appearance to the WP84 route. Resolve layers with the admitted generation, including
on return, and keep the original closed entry, collision and water checks.

### What the maker writes

Extend the installed tool and the existing game catalog. These are proposed invocations for an external game
with one pinned engine dependency, package `thrum-engine` imported as `thrum`. Keep current shot syntax.

```sh
thrum cook --target mac
thrum shot bank.png --mark "Gravel bar" --tick 60
thrum shot frames --all-marks --tick 60
thrum cook --target web
thrum run --web
thrum shot frames-web --all-marks --tick 60 --web
```

The converter writes versioned SDK source data to the project. Give it a documented manifest with relative
paths, explicit lengths and hashes, a project revision label and stable catalog keys. Publish a small annotated
example and refusal guide. No Rust build dependency for conversion. The CLI alone drives the current C05
cooker and cache. No public raw cooked layout, mesh upload, solver or GPU API. In WP57 try the proposed
surface in two compiling external Rust programs using a disposable signature sketch before implementation.
Report signature or ownership problems in LOG for planner resolution before building dependants.

- A content record names a `Terrain`. Load it once on scene entry with `level.load(&land.terrain, GROUND)`.
  Read `land.terrain.sample(x, z)` headless or running for optional height, geometric normal, class, planting
  weight and relief. Use the existing rule numbers and layer. WP60 brings forward only this load and ground
  query subset of WP16. A scene registers named views as `Camera3d::looking_at(eye, eye + forward).fov(degrees)`
  with output extent. The CLI selects one by exact name or all in declaration order. Use the normal scene
  camera and Sky for interactive use and the same view at capture. No second capture renderer.
- The grid is a single bounded image, +Y up, metres, first x/z sample at the declared origin, positive
  square spacing, x fastest along +X then rows along +Z. At least two vertices per side. One little-endian
  binary32 absolute height per vertex. Matching surface planes carry a class key into a material table,
  [0,1] planting weight and nonnegative micro-relief in metres. Map earth, needles, scree and rock through
  the table. Use binary32 for both scalar planes. Nearest class with half ties toward increasing indices,
  00–11 triangle interpolation for continuous fields, no displacement from relief. Preserve the outer vertices, return absent outside.
  Reject misregistered planes including origin, dimensions, spacing or source mismatch, overflow before
  allocation, non-finite fields, invalid keys and unsupported versions with typed path, field or sample,
  expected and actual values and remedy. Keep the prior complete publication on failure and fail the shot.
- Quantize once at input. Binary32 samples survive exactly at vertices. For the first fixture require absolute errors at most 1 mm in height, 0.00001 in weight and
  0.00001 m in relief, with exact class. Report mesh error separately. Full detail adds zero
  simplification error. Measure decoded vertex error including any product quantization. Compare
  independent triangle evaluation, decoded fine draw coordinates and SIM-3D queries on both sides of the
  00–11 diagonal, at both tile edges and at the far corner. For example a unit rise at 11 alone yields
  0.5 m at centre, where bilinear height would give 0.25 m. Use SIM-3D's existing Heightfield and fixed
  level. Apply changes to rule data on restart.
- At catalog load, extend the game record digest in the handshake with the terrain key and a digest of
  the canonical data the rules actually read. Include grid dimensions, origin, spacing, heights (which
  determine normals and the solid), resolved class keys, planting weights and relief in grid order.
  Hash once from the loaded values. A record referencing the same key can otherwise hide a changed plane.
  Keep the solid subkey for collision reuse. A change from scree to earth changes rule-set identity even
  with identical collision. A new scree swatch, camera mark, project label or target recipe does not.
- Cook cullable tiles internally from that grid via CONTENT-LOOP, duplicating common vertices from the
  same samples and using adjacent samples for normals. Use 64-cell tiles for the trial and include partial last tiles. Start at full detail,
  including through shorelines, so no independent edge simplification or LOD history changes are required.
  A 513 by 769 grid is 394,497 samples, 1,577,988 height bytes and 786,432 triangles before culling.
  Measure cook time, resident and upload bytes, visible tiles and pass time. Preload once, cull per view,
  reuse placements, and measure unchanged frames for reuploads. If traversal cost warrants LOD, return to
  TERRAIN's stitched edges and accepted-history rule before enabling it. No streaming requirement here.
- Use one source digest over canonical inputs including referenced bytes, separate subkeys for solid,
  appearance, views and later reach, and record the opaque project label separately. Target recipe, format
  and cooker version participate in product identity. Publish a complete catalog atomically. Run and shot
  ensure freshness, recooking changed inputs and derivatives or diagnosing stale, incompatible or missing
  products by key with a recovery command. Reject mixed roots at load. Only cooked project products travel
  to the browser. A changed camera reuses terrain, a changed bank invalidates collision, draw and dependent
  river, a material replacement preserves collision. A new process suffices for creative iteration.
- Named views use finite eye, nonzero direction independent of world up, vertical FOV in (0,180) degrees
  and positive pixel dimensions. Reject duplicate or unknown camera marks and unsafe output paths. Reset to one
  starting state and fixed history warm-up per view, advance to the requested tick with held environment,
  and record actual submitted view, lens, extent, tick, light/time, quality, recipe, fallback, adapter,
  project label, source and loaded product IDs and engine revision beside the image. Compare repeated held
  frames against the same-target repeat variation and a moved-camera control. A saved request alone proves
  nothing about what ran.

### Later consumers of the same catalog

**V04 and V06.** Bind one optional river reach to the terrain key. Accept ordered downstream sections with centre
and left/right limits in world x/z metres, a bounded solve extent and spacing, Manning n in s/m^(1/3),
a spring point, radius (m) and discharge (m³/s) or upstream seed, extent, stage and range (m), and downstream
receiver seed, extent and low stage (m). Treat the supplied conditions as a trial. Sections delimit and
check the corridor. The fine triangles supply bed heights. Follow [TERRAIN's wet footprint](../TERRAIN/DESIGN.md#from-ground-contact-to-water-and-mist)
including the folded-bank test. Refuse an inconsistent crossing with location and request refined inputs.
Never reshape the author's bed or take a provisional plane for solved water. Bound the lattice to the
reach, cost cells and solve time offline, cache by terrain, survey, boundaries and solver version. RIVERS
already supplies Grid, Declaration, solve, key and write. Check connected positive depth from inlet to
receiver and escapes across the declared banks. Identify section and world position on failure.
Load the same chart into WATERS on both targets. A public water sample at x/z returns absent on dry ground,
otherwise level, depth and current from that map. Rules can read this sample, so extend the same
catalog digest with chart presence, grid registration, wet coverage and canonical level, depth and current
data in grid order. Use the same solved values across targets. Reflection settings stay cosmetic.
Return probe velocity, depth and chart loss in W/m² for a failed riffle or pool trial. Use the map for reflections and mist support as well.

**V05.** Expose existing ENVIRONMENT controls through settings and held tick presets with units, ranges
and supported or experimental status. One state drives ATMOSPHERE daylight, CLOUDS cover and mist and
WATERS wind. Supply solved positive-depth surface support to mist over the river and fine heights elsewhere.
Replay project camera samples and timed edits through the same clock. Reflections follow the active recipe.

**V07.** Accept catalog families referring to cooked mesh and material variants, cutout mode, root
anchor, bend weights and distance representations. The project supplies stable string instance IDs, family,
transform, variation seed, exclusions and protected IDs. Document root position in world metres, finite
clockwise yaw in degrees viewed from above, positive finite uniform scale and opaque or cutout coverage
(alpha below 0.5 discarded in colour and Sun depth). At binding, select the zero-based entry in the
family’s declared variant list by unsigned seed modulo variant count. Group instances by the selected
mesh and material and use that variant’s distance products across views and shadows. Instance order
cannot affect selection. The stable ID still supplies wind phase and a seed edit leaves the root fixed.
Check exclusions for ordinary placements and preserve explicit protected placements.
Use ground samples for attachment. Bind living instances to
VEGETATION's wind, view selection, shadow and reflection paths and inert wood and rock to cooked placements.
Reuse family products across instances and update changed families by key. No procedural forest authoring.

**V08.** Extend the existing profile and capture report with the route interval, active settings, frame
distribution, visible instance counts, resident byte accounting by resource owner and named pass costs for
ground, water, sky, vegetation, shadows and reflections. Keep shared passes separate, mark unavailable
counters with reasons, use asynchronous timing and never wait for readback to advance a frame.

### Inspect, replay and change an external scene

V11–V13 extend the same installed commands. The following proposed examples show the whole loop.
An agent can use exit status, JSON and named artifacts alone. No editor, private store, game checkout
or additional protocol. The valley supplies conversions, stable IDs, art, biological rules, replacement
assets, vendor access and long-term storage. A placement remains static. A cut replaces records at
a committed boundary, without making a placement a moving entity.

```sh
thrum inspect --target mac --message-format json
thrum cook --target mac --dry-run --message-format json
thrum shot costs --trace walk.run --observe frame-costs --message-format json
thrum shot before --trace walk.run --observe all --message-format json
thrum inspect --capture before --pixel 512,360 --frame 30 --message-format json
thrum patch cut.json --dry-run --message-format json
thrum shot after --trace walk.run --patch cut.json --observe all --message-format json
thrum shot restored --trace walk.run --patch after/undo.json --observe all --message-format json
```

**Provisional valley trials (13 December).** Use these values in independent SDK fixtures and WP74
example requests. They are project data. Preserve the earlier snapshot, the frozen V1 fixture and checks.
Do not require the valley checkout, prescribe limits for other projects or advertise a supported revision.

- WP76 budgets the first 16 m cell at 8,192 records, 512 KiB placement bytes and 256 shapes.
  Mac allows 96 MiB mesh, 64 MiB texture and 8 MiB uploads/frame. Chrome allows 64 MiB mesh,
  48 MiB compressed textures and 4 MiB uploads/frame. Charge actual fallback bytes against the limit.
  Deduplicate mesh, texture and total mip payload separately over admitted products. Mips included
  in texture bytes are a breakdown. Predict cool and warm uploads separately, then measure in WP77.
  Use project-supplied derivatives and dependency keys for Douglas fir spray. An alpha edge edit
  changes the needle mask, coverage-preserving mips, baked distant silhouette atlas, target encodings
  and downstream fingerprints while fixed UVs and pivot preserve geometry. Bark roughness alone
  changes bark ORM and affected profiles, preserving colour atlas, meshes, collision and placements.
- WP77 starts Trail at x/z (23,18) m, eye 1.65 m above ground, yaw −16°, pitch −4°, linear exposure
  1.09 with auto off. Terrain, habitat and environment seeds are 731, 17971 and 409. Hold local
  forward/right m/s and yaw degrees/s (positive −Z toward +X) at (1.8,0,0) from tick 0 and
  (0,0,18) from tick 60 at 60 Hz. Sample after both listed ticks. WP95 picks the visible surface
  first. Return pixel, sample, world ray origin and hit, instance, primitive, actual LOD and ambiguity.
  A second pick through water can wait.
- WP78 and WP81–WP82 use string IDs preserving all decimal digits. Protect crown, pool, rim,
  windfall and canopy with their descendants. Editable elder (8171163347848179019) at (27.5,19.65)
  changes from fir-2 to stump-0, horizontal disc radius 0.6281 to 0.40 m. Add fallen/elder
  (9667889052886018936), a disc of radius 0.28 m swept from (27.5,20.55) to (27.5,24.35).
  For avatar radius 0.24 m, (28.24,19.65) goes blocked to free, (27.5,22) free to blocked,
  and the centre stays blocked. Use independent XZ distance tests as oracle for actual movement.
  Cinder Reach binds protected canopy (3989928049215792638), parasol-3 at (16.7,13.2), with
  its own materials, wind and placements through the same schema.
- Season cycles from spring in [0,1). Wetness, snow coverage, growth (seedling to mature) and damage
  (intact to broken) use [0,1]. Wind is world velocity in m/s. Material, sway and cosmetic damage
  leave solids intact. Only an explicit stage swap or cut changes them together with the visible state.
  The adapter decides thresholds.

**Discovery and preflight (WP74–WP76, after WP65).** Try the calls first with disposable consumers.
Version the machine report and provide schema, units, examples, compatibility failures and recovery
in the SDK book. Emit one result even on a content error, keep progress on stderr. Inspect from a
clean project without cooking, then optionally inspect a named catalog entry or published product.
Distinguish SDK and tool versions, accepted input versions, target recipe possibilities, detected
capabilities and effective choices observed in a run. Derive fields from the actual import descriptors,
registry and catalog. Include accepted encodings, channel meaning, ranges, coordinate conventions and
cost units. A missing probe is unknown with a reason. Add new semantics as providers land, including
the V07 wind and tangent conventions where available.

Use the WP58–WP61 catalog path for both dry and real cooks. Stage candidate products privately,
compare against the pinned complete root and discard the candidate on preview or failure. Only promote a
successful real candidate if inputs and base still match. Inspected thrum-cook/src/cooker.rs at
`b5aa71416`. CookReport counts work and lists failed assets separately from profile refusals. A manifest
may retain old products. CONTENT-LOOP WP12 owns command failure and cache identity. Consume its results
directly. A required failure is fatal even with a cache hit or surviving product. Report allowed portable
fallback separately. Never test a dry run by publishing and rolling back.

Carry source correspondence through SDK conversion. Report code, severity, source key and hash,
primitive, authoring cell, target, expected, actual and remedy, with explicit absence for inapplicable
fields. Check declared count and byte limits by scope, charging shared products once per scope. Label
estimates, exact cooked sizes and measured costs separately. Walk reverse references on changed keys,
comparing old and candidate hashes to distinguish affected, rebuilt, changed, removed and reused products.
A rebuilt identical product is unchanged. Preserve both roots' identities. A cold comparison has no base.

**Measured replay (WP77, after WP73).** Today tools/thrum-cli/src/args.rs and the Mac shot in
crates/thrum/src/game/play/mac.rs give a PNG after 45 steps at 750 ms with an optional witness.
Reuse its submission check, WP64–WP65's mark reset, WP13's admitted inputs and start state, WP70's
environment timeline and WP73's intervals. One request selects a mark and tick or a timed recording
and sample ticks. Pin the world, patch revision, rate, seeds, initial time, weather, exposure, camera
and warm-up. Isolate saves. Validate trace version, order and compatibility before playback. Check
unchanged replay digests. For an explicit edit fork from the same start, identify the changed inputs
and measure divergence separately. Refuse incompatible starts. For streaming use recorded admissions
from CONTENT-LOOP WP16 where compatible, recording new decisions for an edited collision world.

Join actual settings, view, time, committed tick, frame and submission to T2 images and measured
intervals in one report. Keep observation overhead and fixed stepping distinct from real frame time.
Use a matched uninstrumented timing pass within the command when inspection alters costs. Publish the
report last, listing artifact hashes and omissions. Fail on missing requested frames or mismatched
evidence. Report unavailable optional observations individually with reasons.

**Frame costs (WP96, V11–V13 after WP77).** WP85 ships the part of this a 2D game has today, as
[frame inspection for today's games](#frame-inspection-for-todays-games-wp85-wp79-and-wp80) sets out, and
WP96 extends the same report, by the same submission identity, to the walk. A game reads WP73's public profile for a completed
submission. An agent requests the same data in WP77's versioned JSON with images optional. Give both
a worked example finding the largest exclusive costs, shared time and resident owners on a moving
view. The proposed `--observe frame-costs` selects counters alone without image readback. Reuse WP29's CREATOR rows for live display. Rounded strings and rolling windows lose frame
identity. Use the underlying measurements. T2 already supplies submission identity for images.
Keep WP73's interval summaries and WP77's matched replay, including the timing-only pass. No second
recorder, panel or qualification route.

Join by run, device generation and submission, retaining tick, view, recipe, effective settings,
content generation and draw path. Freeze submitted residency and selection before advancing. Collect
delayed results asynchronously into bounded storage. Report omissions and faults explicitly. Never
attach the newest counters to an older completion. Disabled observation adds no timestamps, scans,
copies or waits. Reuse allocation and selection updates, avoiding a walk of placements per frame.
Process timing endpoints off the submission path in O(p log p) time and O(p) space for p passes.
Measure retained bytes, observation cost and report lag with the same trace on and off.

- Keep host step wall, GPU span, queue observations and completion latency separate. Break down
  host work by tick, extraction, upload, recording and submission where measured. Count nested
  scopes once. Keep parallel work on its own clock. Show pending depth and distinguish observed
  completion cadence from latency. Only report queue delay with matched commit and execution
  events on comparable clocks. Unknown delay stays unknown.
- For each clock sweep half-open intervals between sorted endpoints within its measured span.
  Charge one active system once even for nested passes. Charge concurrent systems once to shared
  time with participants. A fused forward draw serving ground and plants stays shared. Keep gaps
  and unknown ownership explicit. Exclusive, shared and unassigned durations partition the span
  within timestamp precision. Retain WP73's names and inclusive durations for drill-down. Rank
  exclusive time per clock, showing when shared work prevents a conclusion. Distinguish skipped
  work from unavailable or invalid timestamps. Never infer endpoints from sums or add clocks.
  Estimate savings only by comparing matched whole frames in both orders against unchanged repeats,
  holding the view and quality fixed and checking separate images for changes to the art.
  For example, in a 10 ms span with sky active in [0,6), a nested sky pass in [1,3) and water in
  [4,9), show 4 ms sky, 3 ms water, 2 ms shared and 1 ms uncovered. The 2 ms belongs to neither
  exclusive ranking.
- Show logical resident bytes at submission for geometry, sampled textures, terrain and instances.
  Count each live allocation once, including retained levels and mips. Assign terrain-owned buffers
  and images to terrain with component subtotals. Show cross-owner allocations once as shared.
  Detail and atlas references cannot multiply texture bytes. Separate active and retiring resources,
  staging, transfers, render targets, driver totals and process peaks. A cull alone frees nothing.
- Per view and stage report candidates, rejected and kept by kind in their own units (terrain tiles,
  plant cells and instances, camera instances, meshlets). Reconcile candidates to rejected plus kept
  at that stage. Keep transition duplicates, caster draws and secondary views distinct. On Direct
  show the selections actually made, including CPU tile and plant tests. Mark bypassed GPU lists
  inapplicable. A missing readback has a reason. Neither state is a measured zero.

**Provider requests before WP96 can start.** The [track 15 producers](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages)
own these additions. CREATOR WP9 supplies attribution over the endpoints WP85 added under
[seam ruling 20](../ARCHITECTURE.md#seam-rulings-for-track-8).
[What has landed of each](#what-the-3d-observations-wait-for-wp94-to-wp96) was checked on 19 December 2026.

| Owner | What the existing observations lack |
|---|---|
| Frame runtime (APPLE-TILE timing feed) and CREATOR | The timing feed supplies durations and endpoints under [seam ruling 20](../ARCHITECTURE.md#seam-rulings-for-track-8). Preserve system ownership through completion, including fused work and coverage. Expose measured host scopes and pending depth where available. CREATOR projects exclusive, shared and missing costs into the existing profiler rows. |
| CONTENT-LOOP and COOKED-DRAW | Extend committed mesh and detail accounting to distinct allocations across generations, promoting needed draw-probe texture and instance totals to supported observations. Associate delayed meshlet counts with the actual submission. |
| TERRAIN and VEGETATION | Identify terrain allocations and tile decisions, and plant cell and instance decisions per view alongside existing foliage and transition totals. |
| CULLING | Reuse FrameSample camera counts for active and drawn. Supply missing per-kind attribution and distinguish bypass from failed collection. |

Use independent generated content only. Private consumer files, measurements and footage stay outside
source control and qualification. No frame-rate threshold follows from a contended diagnostic.

**Inspection and identity (WP94–WP95).** WP79 and WP80 ship the layers and the pick of a 2D frame first.
What follows is the 3D scope, which waits. T2 already taps submitted output on both targets.
SCENE-VIEWS supplies clipped secondary colour, coverage, depth and a view record for a consumer.
That mirror can see a different tree. Neither result identifies the main visible instance. Request
opt-in observations of the submitted main view, retaining the stage, units, encoding, dimensions,
validity, view and submission of depth, IDs, surface and water masks, normals, shadow, motion and
reflection contributions. Distinguish sampled water reflection from raw mirror colour. Keep unsupported
layers explicit. Require usable main depth and identity for the pick proof on both targets.

Resolve a top-left output pixel centre through the recorded viewport and render scale to the source
sample, using its actual jittered inverse view-projection and depth convention. Divide by homogeneous
w and restore world origin in metres. Record the selected sample. A reconstruction edge can mix
surfaces. Flag ambiguity or unavailable correspondence. Pick the visible surface, with a distinct sky
miss and invalid-coordinate error. Never infer identity from a collision ray, colour or nearest root.
Capture the winning covered sample after deformation, cutout and depth testing. Freeze V04's single
loaded reach key and authored source hash in the submission table. Where WATERS coverage shows water
won the main-view depth test, pair the point reconstructed from that depth with the frozen reach key
and source hash, even when the opaque ID underneath names a bed cell. For geometry, join its compact ID
through the frozen submission table to the author ID, source hash, mesh and material keys and hashes,
family, representation, residency, effective tier and fallback. Ground resolves to its source cell.
Keep notes by author ID with original world point and revision. Re-query by ID after a layout change,
report removal, and reject mismatched image, table or generation even if draw slots have been reused.

**Close inspection (WP74, WP94–WP95).** A saved shot can name an instance, eye and target in
asset-local metres, world near distance in metres, vertical FOV, extent and a bounded pixel rectangle
around the projected target. Resolve the committed root, pivot, scale and yaw once per sample. Transform
both points by the actual model matrix before wind, use world up and record both spaces. Reject missing
IDs, degenerate views and nonpositive or nonfinite near planes or ones clipping the target. Preserve
the near plane through projection, culling, depth reconstruction and playback. Compare a context shot
with a second submission filtering geometry and casters to that instance, keeping camera, light, exposure,
tick, residency and detail selection fixed. Reset histories independently. Retain the intact scene.

For each rectangle count winning covered samples by instance, source primitive and actual distance
product, including both contributors during a transition. Identify baked products honestly where no
original triangle survives. Keep main and Sun results distinct. Project the same join into the light
view and return caster depth, coverage and primitive IDs with pass-specific LOD, wind phase and frame.
Show synchronized crops across wind and a real detail change (vary the diagnostic detail bias at fixed
pose, record actual choices). A visible gap is content evidence. Hidden or unresolved samples cannot
certify contact. Bound copies to requested regions and frames. No per-frame scan when disabled.

**Reversible changes (WP78, WP81–WP82).** Preview a versioned project delta against a base root
and prior edit revision. Resolve one ID, family membership or a half-open [min,max) world XZ box of roots once,
including nonresident records. Ignore crown-only crossings. Expand children with parents, skip protected subtrees in bulk with a reason per skipped ID and reject direct protected edits. Freeze sorted unique eligible IDs, checking exclusions, transforms,
references and capacity before any change. Use WP71 bindings and CONTENT-LOOP WP14's overlap index.
Report old and new bounds, affected cells, product dependencies, fixed pieces, caster and reflected
view invalidations. Keep predicted work separate from observed changed draws, shadow and reflection
samples and collision hits. A preview never mutates the scene.

The game supplies shared season, growth, damage, wetness, snow coverage and wind values and sparse overrides.
Resolve override before shared value, clearing restores inheritance. Use the committed ENVIRONMENT
sample for ambient wind and wetness where present. The project maps state to explicit variants,
materials, wind response and solids. Record rule-visible state in world identity and replay at the
committed tick. Cosmetic choices stay out of rule digests. Keep the durable delta with the game.
The SDK returns a receipt with the exact prior values including absent overrides and an inverse bound
to the resulting revision. The inverse carries or references the forward delta so a fresh process
can reconstruct its parent. Reject stale undo without overwriting a newer edit.

For a cut, replace the tree in place by its stump under the same ID and add a distinct log ID in one edit.
Use CONTENT-LOOP WP15–WP18 for demand, staging, commit before movement, stale completion rejection,
eviction, re-entry and submitted detail. Until ready retain the previous complete state or close entry.
Refresh old and new bounds together across collision, direct draw, casters and reflected views,
invalidating incompatible history. Revisit with the cut intact, then undo and revisit. Reuse WP19 route
evidence for eviction and timing. A second biome replaces data and bindings on the same engine pin.

**Cost and ownership.** Index once per root, page large reports and visit only candidates and changed
dependencies per edit. A four-byte ID per 45,139 records costs 180,556 bytes before metadata.
At 1280 × 720, ID and depth at four bytes each cost 7,372,800 bytes per sample before padding.
Request only selected frames and layers, bound asynchronous copies by T2 capacity, drain outside the
tick and retain tables only as long as needed for export. No capture allocations or readbacks when
off. Record candidates, affected IDs, changed uploads, staging peak, observation bytes and measured
pass costs for independent 7,645, 32,361 and 45,139 instance trials. A one-ID change must leave
unrelated products and uploads alone. Revisit the index if distant additions increase local work.

The following are requests to the lead for provider planning. They confer no access to provider
files. Link actual deliveries before releasing the corresponding integration packages.

| Owner | Delivery needed beyond existing work |
|---|---|
| CONTENT-LOOP | If CookReport loses primitive or dependency detail, preserve structured source correspondence through import. Extend WP17's single move to atomic suppression, insertion, replacement and inverse across regions with actual affected generations. |
| SIM-3D | Confirm grouped fixed-piece replacement and queries at one admission boundary. Supply any missing atomic support behind CONTENT-LOOP. |
| T2-CAPTURE | Associate opt-in layer readbacks and validity with the submitted frame, including discard, resize and device loss. |
| COOKED-DRAW, TERRAIN, VEGETATION | Supply visible IDs, surface and normal observations for their respective geometry with actual coverage and distance selection. VEGETATION also consumes changes to instance state in direct, caster and reflected draws. |
| VEGETATION | For the close pair expose actually submitted per-instance primitive and LOD contributions, transition weights and applied wind phase per main and Sun pass. Support pinned selection for isolation and a controlled detail switch. |
| T2-CAPTURE, ATMOSPHERE | Associate the light projection and bounded Sun depth, caster ID and coverage samples with the main submission. |
| CULLING, ATMOSPHERE | Refresh affected visibility and caster bounds, Sun coverage and shadow observations including the distant caster map. |
| APPLE-PRESENTATION | Expose motion validity and output-to-render sample mapping for active reconstruction recipes. |
| SCENE-VIEWS, WATERS | Refresh affected secondary views and their casters. WATERS supplies wet coverage and effective reflection contributions, including history invalidation. |
| ENVIRONMENT, CREATOR | Supply any missing committed ambient samples and measured profiler rows respectively. |

### Local ground after the uniform grid proof

WP83–WP84 extend the converter manifest after WP65 and the river and planting proofs. WP58 accepts
one spacing for the whole field. Keep that field unchanged. For a separate revision supply optional
rectangles by minimum base cell x/z and positive cell counts w,h with uniform subdivision r of 2 or 4.
Each contains (rw+1) by (rh+1) absolute heights in the base encoding and order, spacing divided by r.
Use 00–11 fine triangles. Require disjoint interiors, in-bounds extents and perimeter heights matching
base triangle interpolation rounded to binary32. Merge edits across a shared edge in authoring when
the edge itself needs displacement. Retain base class, weight and cosmetic relief sampling throughout.

Cook once before tile partition. Replace covered faces, splitting adjoining edges at the union of
boundary samples and triangulating each affected neighbour triangle within its original plane.
Use common edge vertices and one normal per shared vertex across tiles. No overlapping base collider.
For refined catalogs use SIM-3D fixed triangle meshes by tile from those same faces and index by base
cell for ground lookup. Keep the existing Heightfield path without patches. Include canonical sorted
patch data and triangulation version in solid, rules and dependent product keys. Publish on restart.
Draw, caster, planting, walk and contact use those triangles. Sample them for the river solve and
check wet coverage against them, refining the solve or refusing unresolved folds as in WP66.
Resolve a pick to base cell and patch subcell where applicable. Admit matching tile generations before
crossing under CONTENT-LOOP WP16, retaining support or closing entry while absent. Keep bed and solved
chart pinned to the same catalog through eviction. No automatic return to coarse heights.

Budget 2(r²−1) extra faces per refined cell plus edge splits. Check counts and byte limits before
allocation. Index only occupied cells, reuse unchanged tile products outside the normal and edge
neighbourhood and measure collision build, query, cook, solve, upload and resident costs against base.
Prototype conversion and a seam query with the WP74 clients before settling the manifest.

### Grounded instances on return

WP89 extends WP71's project bindings with an optional full rotation and either a local
support or a list of keyed shared piece products and local poses, using
[VEGETATION's contract](../VEGETATION/DESIGN.md#ground-contact-for-shared-instances-wp16wp18).
Keep legacy yaw, ordinary inert placements and gameplay unchanged. Carry this through
project validation, dependency keys, installed public calls and headless reports by string
ID and piece. A project uses the existing cooked meshes and WP84 admission, with TERRAIN
providing the selected faces for each resident patch. Include split neighbour faces.
Charge retained leases and instance data against the existing trial caps.

Repeat WP88's delayed crossing, reversal, eviction, slot reuse and return with the WP18
sample across 2× and 4× joins. Restart with an edited patch under the same IDs. Compare
the first admitted submission and the headless report to the new decoded faces. Keep the
old catalog usable on failed replacement. Document the two public examples and refusal
cases in the installed guide. The game and art stay external.

**For WP89's builder.** Repeat the crossing on real WP84 admission, after WP88. Publish the installed
examples and report the revision to the lead.

### Consumer acceptance after SDK proof

The team's 13 December answers distinguish their trial from the independent SDK fixtures. Provide the public
probe, shot and reporting commands so the team can run these comparisons on revision 7f99e2f8460a.
Show the installed commands in the delivery guide. Use the terrain probe at world x/z for WP60 samples,
the river cook diagnostic at the trial probe for WP66 velocity, depth and loss, and the WP73 profile
report for measured frame costs by interval. Fixed playback time identifies the interval only.
Keep the inputs and expected values on their side. The eleven probes include the x = 64 m seam at z = −32 m
and its neighbours at ±0.25 m, both sloping half cells and all four classes. Use their exact four vectors
with world up, no roll, 58° vertical, 1280 × 720. Hold clear Sun elevation 38°, azimuth 235° clockwise from
−Z and one reported exposure across views and devices. Opening shows the tongue left, Trail the path and
channel, Gravel bar the shallow bed, Overlook the bend and slopes. Against base, independently raise the bank
at (37, −32) by 0.50 m feathered over 5 m, darken scree and turn Opening from −27° to −22° yaw. Keep the
seam fixed. Echo /base, /bank1, /scree1 and /turn1 labels with their full revision prefix.

Their hydraulic trial uses the section centres from z = −640 to 70 m with 24 m either side in x, bounded
end caps, a 12 m³/s spring of radius 3 m at (−7, −640), n = 0.045 and a receiver centred on the supplied
seed (−15, 78) within x [−31, 1], z [66, 90] at −1.4 m. Include the receiver in the solve extent. Neither
nominal banks nor provisional stages prescribe water. Probe tongue, shallow reach, pool, bank and trail.
Return failures for author revision. Do not promise this trial solves.

Use 3° elevation and 333° azimuth for held sunset. Compare clear and thin river mist, including upper
ridge, tree silhouettes and reflected sky gap. Measure the first and second ten seconds of a 2 m/s walk
at 1.65 m eye height separately from a stationary overlook. Exclude the 2.4 m trail and solved wet area
from fern placement, preserve hero transforms and exercise a frond variant and opaque cobble replacement.

### Delivery and ownership

GAME-SDK owns source validation, catalog orchestration, scene extraction, commands, guides and outside
proofs over existing providers. The terrain example's binding is in `examples/v1-game/src/forest_terrain.rs`.
Use the crate interfaces it consumes. Do not link the example. WP4 extends the shared camera, sky and
submission path with moving models, orbit and kit games. WP16 completes general queries and movement.
WP17 adapts the height image and metadata into this same cook and adds third-person controls and live edits.
The later scatter extension remains distinct from explicit placements.

Route provider gaps to the lead for separate planning. TERRAIN owns generalising any example-only tile or
surface preparation required beyond the SDK composition. CONTENT-LOOP owns missing target material products,
COOKED-DRAW their draw support, SIM-3D any missing field query. RIVERS owns new boundary or solve diagnostics,
WATERS any mismatch between chart queries, draw and reflections. ENVIRONMENT owns missing time or weather
state, CLOUDS low mist response, ATMOSPHERE lighting response. VEGETATION owns missing family, wind or
reflected instance support. CREATOR owns missing profiler rows and T2-CAPTURE missing submission records.
These are requests if the existing path falls short. No provider contract changes here. Return a concrete
shortfall before building a substitute. No wait on forest art, V1 migration or an attended sitting.

Each check below names a case in a builder-supplied SDK proof driver. Keep small CPU regressions in the
owning existing test binaries. Stage an independent project outside the workspace in a disposable directory,
using the installed tool and pinned public dependency, isolated caches and independent test data. Remove
the directory afterwards. No private stores or paths into engine sources. Use an asymmetric second grid,
a folded cell, contrasting materials and landmarks, plus the full consumer dimensions. For device checks
save T2 fixed submitted sequences, actual adapter and load, timings and input identities in module evidence.
Inspect at output size and normal speed. Use hardware Chrome WebGPU, reject software. Compare framing and
geometry across recipes, never demand identical shading. Record first verified merged revision and commands
for the lead at Mac and Chrome delivery. The external team runs those on its own conversion. Keep its actual
valley acceptance separate from SDK evidence. No shipping or display-refresh claim.

## The rules check refuses process-local state, and each refusal is tested (WP46)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), finding T2-2 and the medium T2-3. `thrum check` is the only thing
that holds a game's rules to D1. It forces three Clippy lints from the deterministic rules profile and refuses `cfg`,
`path`, `allow`, `expect`, `include` and `env` by syntax. It does not refuse state that outlives a call and
differs between two processes, so a rules module with `static NEXT: AtomicU32` passes and the check calls it
portable. And the checker itself has no test that feeds it a violating module: the merge's suite tests the
Python twin in `scripts/game_rules.py`, so an edit that stops the Rust checker refusing `env!` or `Instant`
passes every check.

From WP46:

- **The deterministic rules profile `thrum check` ships equals the engine's.** [`SIM-2D` WP4](../SIM-2D/DESIGN.md#the-profile-holds-the-base-crate-and-refuses-process-local-state-wp4)
  adds `RandomState`, `hash_one`, the atomic and lock types, the lazily initialised cells and `thread_local!`
  to the engine's profile. `tools/thrum-cli/support/portable-profile.toml` is a copy of it, and a test fails
  when the two differ.
- **The checker refuses by syntax what a lint cannot see in a game's module:** a `static mut`, a
  `thread_local!`, an `unsafe` block or function, and a `static` whose type names an atomic, a lock or a
  lazily initialised cell. A `static` of plain data passes.
- **Each refusal has a test through the shipped checker.** A table of rules modules, each one passing module
  with one construct added, covers the new refusals and the ones the checker already made, and asserts a
  diagnostic that names the construct and says what to use in its place.
- **The advice is the checker's, in the text a game maker reads.** The copy cannot reword the profile's
  `reason` strings, because it must stay equal to the engine's. The checker maps each refused path or lint to
  what to use in its place, as it already does for `float_arithmetic`. A case asserts the text `thrum check`
  prints by default, not only the JSON findings `thrum mcp` reads.
- **The proof runs every case, in whichever tier it sits.** Every case is a test in `thrum-cli` with
  `rules_refusal` in its name. A refusal by syntax needs no compiler. A refusal a lint makes shows only when
  the shipped tool compiles the rules crate, which is cold far past the merge tier's ten seconds for one test.
  Such a case shares one prepared build and stays in the merge tier where that makes it fast; where it cannot,
  it is a long test, which WP46.1 asks for. The item's check therefore has two parts: the merge tier's cases
  under Nextest, then the ignored cases as `./dev long-tests` runs them, with no time limit. A lint case that
  fails or is never run cannot pass it.

The checker is `tools/thrum-cli/src/rules.rs` with `rules/probe.rs`. A game maker who wants a table computed
once passes it in as data. A game's rules may therefore hold no atomics, locks or lazy statics at all; this is
an assumption in the plan. Not done here: the three copies of the checker (Rust, Python and the digest in
`thrum-derive`) stay three, which is the rest of T2-3 and a later round's.

## The code review's engine fixes (WP47 to WP56)

Added 13 December 2026 from round two of the
[code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december). The review read
`038917660`. No file of `crates/thrum`, `crates/thrum-derive`, `crates/thrum-app` or
`crates/thrum-core/src/sim` that a finding names has changed between it and `a24cb27b9`, where this was planned,
so each finding below stands as the review wrote it. A builder reads its finding in
`tmp/code-review-2026-12-12/result.json` of the main checkout by its ID, for the path it traced.

Each of these work packages changes behaviour a game maker meets only when something goes wrong, so each is
proved by a test that makes it go wrong. None adds a feature. What `thrum`'s changelog says of each is one line.

### Rules stay sound after an edit of the family tree or a refused callback (WP47)

Findings GAP4-1 and G2b-2, both in how a rule's call ends in `crates/thrum/src/scene/program.rs`.

- **The overlap check follows every change to what a query matches.** Two queries of one rule may name the
  same component, one to write and one to read, while no entity matches both. The check for that (`T0303`)
  runs after a rule over the entities the rule changed, but only when the rule staged an edit of the world.
  Enabling an entity, disabling one, and moving one under or out from under a disabled parent change only the
  family tree, so the check is skipped and the next rule can be lent `&mut T` and `&T` to one component:
  undefined behaviour from safe code. From WP47 the check runs after any rule that changed an entity, whatever
  kind of change it was, and before the next rule. Its cost is the changed entities, as now; a rule that
  changes nothing still pays nothing, which keeps the [cost table](#cost)'s line for the barrier after a rule.
- **Where the fix sits.** The skip is `thrum-core`'s (`sim/runtime.rs` calls the game's hook only when edits
  exist), and `thrum-core` is not this module's. The SDK can reach the same result from its own side, by
  checking when a rule's call ends with family changes and no world edit. A builder who finds the engine's
  hook the better place proposes that in the log; the items do not depend on which.
- **A refused glyph callback returns what it borrowed.** `place_glyphs` lends the entity directory to the
  rule's scratch and returns it only when the callback succeeds. A callback that returns an error or panics
  leaves it lent, and the next tick panics on `expect("directory loans ended")`, which hides the first
  message. From WP47 the directory is returned on every way out, so a refused tick can be stepped again and
  reports its own error.

### A saved slot is never overwritten because it could not be read (WP48)

Finding G1b-3. At startup a persisted resource's slot is read, and anything other than a save that reads
becomes the type's default with no word said; the first change then renames a new file over the old one. A
player on an older build, or one whose disk gave a read error once, loses the whole save.

From WP48, what the host finds decides what happens, for a game's slots and for each player's:

| The slot holds | The game starts with | The stored save | Writes to the slot this run |
|---|---|---|---|
| Nothing | The default | | As now |
| A save that reads, after its chain of versions | The save | | As now |
| A save of a newer version | The default | Untouched | Refused |
| Something the host could not read (an I/O error) | The default | Untouched | Refused |
| A damaged save: truncated, a checksum or limit that fails, a layout with no conversion, a payload that fails its check | The default | Set aside beside the slot, one copy for each slot, replacing an older copy | As now |

- **The game always starts.** A bad slot never stops a launch.
- **The reason is said twice:** the host prints one line naming the slot, what it found and what it did, and
  `saves.status(slot)` is `SaveStatus::Failed` with the same reason from the first frame, so a game can show
  it. A refused write, from a change or from a `Saving` request, reports the same status and writes nothing.
- **A damaged save is kept so that a person can recover it**, and the slot works again at once. A newer
  save and an unreadable one stay where they are because the file may be good: the build that wrote it, or
  the next launch, reads it.
- **Every backend does the same:** the folder on the Mac and the iPhone, the browser's storage, and the
  memory backend the tests use.
- Not changed: the *Resume* path already reports a newer or damaged save on the slot, and a host with no
  window already prints what it found.

### Local settings never stop a launch or a frame, and every platform keeps them (WP49)

Findings G1b-2 with G2c-1, the fatal half of A1a-1, and the part of G1a-5 that is a defect.

- **Restoring settings is best effort, key by key.** A stored value the game no longer accepts (outside its
  slider's range, of another type, for a field that is gone) is skipped: that setting takes its declared
  default and the others are restored. A file that cannot be read or parsed gives every setting its default
  and is kept beside the store as one copy. The host prints one line for each. Nothing in this path returns an
  error to the launcher.
- **A write that fails is reported once and tried again when a setting next changes.** It is not an error of
  the frame or of the edit, so it neither ends the run nor fails the edit that caused it, and it is not
  retried every frame. This is what bindings already do.
- **A written file is whole or absent.** Settings and bindings are written the way saves are: to a temporary
  file, synced, then renamed.
- **One function attaches a game's local stores, and every launcher calls it.** The Mac, Chrome and iPhone
  launchers each attach the settings store and the bindings store by hand, and the iPhone's forgot bindings:
  a player's remapped controls and look settings are lost on every restart there, against
  [section 5](#5-players-actions-and-control). From WP49 the launchers give one function where this machine
  keeps things, and it attaches both. The iPhone keeps bindings in the game's `Documents/Thrum/<package>`
  folder beside its settings.
- Not done, with the reason: the rest of G1a-5. Merging the three launchers' whole start-up is a
  restructuring with no defect behind it today, and goes with the medium round. A pad on the iPhone is outside
  this release by the plan's assumption, and recording on the Mac only is a
  missing feature, not a fault.
- Not done, with the reason: the general half of A1a-1, that any error from a game's edit ends the run in
  `thrum-app`'s render actor. After WP49 no fault of storage reaches that path, and what remains are refusals
  of a programmer's mistake. A channel for a refused edit is `HOST`'s to plan with its medium findings.

### Saves and settings are written off the tick and off the render thread (WP50)

Findings G1b-1 with G2c-3, and the cost half of A1a-1. The [cost table](#cost) says a save's file is written
off the tick. It is written in it: the native backend creates the folder, writes, syncs (a full flush on
macOS, milliseconds to tens of milliseconds) and renames on the thread that steps the world, with the world
locked; and a dragged settings slider serialises and writes the file inside the render job on every frame the
value changed.

- **One writer for each store, off both threads.** The tick and the frame hand over encoded bytes and return.
  The write keeps its sequence (temporary file, sync, rename) on a writer the store owns. The browser backend
  already queues; the native one gains the same shape. Encoding stays where it is, on the committed world.
- **The newest value wins.** Bytes handed over while an earlier write of the same slot or file has not
  started replace it. A resource that changes every tick is therefore written as fast as the disk takes
  writes and no faster, and never queues without bound.
- **The status tells the truth.** `SaveStatus` is `Writing` from the hand-over and `Written { at }` or
  `Failed` when the writer reports, read when the game polls as now. WP48's refusals are decided at the
  hand-over and never reach the writer.
- **Nothing is lost at exit.** Closing the game, or a test dropping it, waits for handed-over writes.
- **Tests stay exact.** The memory backend and a recording's replay write nothing to disk and keep their
  present order, so a test that reads a status after a step sees what it sees now.
- **The range:** a slot of the largest size a save type declares; a resource changed on every tick for a few
  hundred ticks; a slider dragged for a few hundred frames; a writer that fails; exit with a write pending.
- A measurement, not a pass condition: the time a tick and a frame spend in storage before and after, in the
  work package's record.

### A type's identity is its name and fields, and nothing else of its source (WP51)

Finding S3a-1. `#[derive(Component)]` and the other data derives build a type's schema identity from the
field list as source text, and `#[derive(Save)]` builds a save's layout the same way. The text holds each
field's attributes and visibility. So a doc comment on a field, `pub` added or removed, or a changed
`#[bind]` gives the type a new identity: saves stop loading with "no conversion for that save version and
layout", recordings stop replaying and peers are refused, for an edit that changed no data.
[Section 2](#2-the-world-entities-components-resources-and-prefabs) says identity comes from the name and
fields.

From WP51 a type's identity is made from exactly these, in order:

1. the module path and name of the type, as now;
2. for an enum, each variant's name;
3. each field's name, or its position in a tuple;
4. each field type's own identity, which the derive already folds in.

Not part of it: any attribute (doc comments, `#[bind]`, `#[sent]`, `#[save]`, lints), visibility, the
spelling of a field's type (`Health` and `crate::Health` are one type), whitespace and comments. The wire
role of an action's field (`#[sent]` or bound) stays in the action map's wire identity, where it is today,
because it changes what is sent.

- **The module path stays.** Identity is the key the world's registry files a type under, so two types of
  one name in two modules must differ. Moving a type or renaming the package therefore still changes its
  identity, as renaming the type does, and a save that must survive that carries a `#[save(from = ..)]` step.
  The review asked for the path to go as well; this is the reason it does not.
- **Every identity changes once, here.** Saves, recordings and join images written before WP51 do not load
  after it, and the changelog says so. Recorded fixtures in this repository that hold an identity are
  recorded again in this work package. No shipped game holds a save: the games in `thrum-games` declare no
  saved resource.
  `python3 scripts/game_gate.py v1-game` shows whether the showcase game holds a recorded identity; one that
  changes here is recorded again, not a fault.

### A binding is a value the compiler checks (WP52)

Finding G2a-1 with S3a-2. `#[bind(Key::Space)]` is kept as text and looked up by name when the game runs. A
misspelt key, a key the SDK does not have (`Key::Hyper`), or a source of the wrong kind for the field
compiles, never fires, and nothing says so; the prompt shows the misspelling.

- **Each binding is an expression of a public binding type, and the derive emits it as code** typed against
  its field: a `Button` takes a button source, an `Axis` an axis source, a `Stick` a stick source. So
  `Key::Spcae`, `Key::Hyper` and a key pair on a `Button` are compile errors that point at the attribute.
  (`Key::Shift` was the example until [WP110](#more-keys-and-the-pointer-in-the-world-wp110) planned that key.)
- **The value is what the game samples.** The input sampler reads the values the derive emitted. So whatever
  compiles works, including a path-qualified name (`thrum::Key::Space`) and a game's own `const`. The name
  shown in a prompt and stored in a remap is derived from the value.
- **Every spelling the guides, templates and examples use today keeps compiling and means the same:**
  `Key::..`, `Keys::WASD` and the other key pairs, `Mouse::look` and `Pointer::LOOK`, `Pad::..` and
  `Touch::stick()` with its options. Names that were only text become real items of `thrum`.
- **A stored remap that names a source this build does not have** is skipped with one printed line, and the
  action keeps its default, as WP49 treats a stored setting.
- WP51 took `#[bind]` out of a type's identity, so WP52 changes no schema.

### Bytes from a peer or a file are refused when they are decoded (WP53)

Findings G2b-1 and GAP4-3: two decoders that trust what they read.

- **A heading from the wire is finite and canonical or it is not admitted.** `Heading`'s decoder takes any
  32 bits, so a peer can put a NaN or an infinity into every machine's world, where the first rule that
  stores it refuses the tick, on every tick. From WP53 the decoder does what `Rot3`'s does: a word that is
  not finite, or does not come back the same through `Angle::input_bits`, is not taken, and the player's
  last admitted heading stands. The sample's other fields are admitted.
- **A world image's waiting replies are checked against its offers.** `Book::read_image` checks the offers
  and takes the waiting replies as they come; `Offers::accept` then `expect`s what live play guarantees. From
  WP53 the decoder holds a waiting reply to what admitting it live would: its offer is in the image, its
  player holds a hand there unless the offer has ended, the hand is unanswered, and no two replies share a
  player and an offer. An image that fails is refused as invalid at decode, before any rule runs.

### A failed Host and a reconnect leave the player in the game (WP54)

Findings N1-1 and N1-2, with the medium N1-4, which is why no test saw N1-2.

- **Pressing *Host* cannot lose the solo game.** The solo world is moved out before the listener is built,
  so a listener that fails drops it and leaves the game in a state every later call panics on. From WP54 a
  *Host* that fails leaves the solo game running as it was, with the session closed and the reason shown
  where a bad ticket's already is. A socket that fails after the press does the same.
- **A grace period the match cannot hold is refused when the game is declared.** A match counts grace in at
  most 65,535 ticks. `Multiplayer::grace` longer than that at the game's tick rate is refused where the
  player range is, by `check_multiplayer` when the game starts, with the limit in seconds at that rate.
- **A profile upload takes its place from the host.** A guest sends its profile in pieces and counts what it
  has queued, not what the host has. After a reconnect the count is ahead, the host drops every later piece,
  and the player never gets a seat. From WP54 each piece starts at the offset the confirmed world's intake
  holds for the seat, so a lost link, a reclaimed seat and a seat begun again after grace all resume from
  what the host has.
- **The harness reconnects the way the game does.** `TestMatch::reconnect` builds a new world, while the
  shipped guest keeps its world and replaces the link. From WP54 the harness's reconnect goes through the
  guest's own path, so a test of a reconnect tests what ships. Tests that relied on a fresh world are changed
  to say so. A fault this uncovers outside profiles (the review names a reply queue of the dev link) is
  recorded in the log with its failing test marked for the medium round, not fixed here.

### A sweep asks the layer's index before it tests a body (WP55)

Finding GAP4-2. An area query asks the layer's grid for candidates. A sweep, a ray and `move_shape` do not:
they run the exact test against every body on every layer named, up to eight passes for one move. Shots
swept against a crowd of 10,000, as the reference crowd does, cost about 120,000 exact tests a tick. The
[cost table](#cost) promises one index for each layer; this path does not use it.

- **A sweep, a ray and a move take their candidates from the index**, by the bounds of the path swept, then
  run the exact test on those. The index is the one the layer already has, with whatever it needs to hold
  shapes that are not circles and bodies with a followed path.
- **Nothing a game can observe changes.** The same hits come back in the same order with the same values,
  so every recorded digest holds, the reference crowd's among them. A change to a digest is a fault of the
  work package, not a re-recording.
- **The count is a test's to read**, as index builds are (`space_index_builds`): the number of exact tests a
  query made. It is a harness reading and costs a game nothing.
- A measurement, not a pass condition: the reference crowd's tick before and after.

### A level draws every tile it has, within a limit the scene sets (WP56)

Finding G1a-1, and the swarm game's E9. A drawn tile takes a slot from a pool of the entity capacity plus
2,048. A level with more drawn cells than that (2,304 at the default capacity, counted across its layers)
shows holes, with no error and no count. The swarm game's 13,000-cell valley drew no ground at all until it
raised `max_entities` to 16,000, and its headless test then took eight times as long.

Rewritten on 20 December 2026, before any of it was built. The first plan gave every drawn cell a row of
the sprite world, so a picture's work grew with the level. Godot's `TileMapLayer`, Unity's Tilemap Renderer
and `bevy_ecs_tilemap` all draw a map by the part in view, and so does this.

- **A picture is given the cells its view shows, and no others.** A level's drawn cells are no longer world
  rows. For each picture the SDK finds, on each tile layer, the cells the picture's view covers, grown by
  one cell on each side, and gives the renderer a row for each as
  [frame rows of the one draw](../RENDER-2D/DESIGN.md#3-sprite-rows), which that pass already takes at a
  crowd's count. So a map many screens wide costs a picture what one screen of it costs, a game with no
  screen builds no tile row at all, and a tile takes no entity and nothing of `max_entities`. No file of
  `thrum-render` changes.
- **What a picture shows is what it showed.** A cell's row has the frame, tint, place, layer and sort value
  its world row had, and joins its neighbours with no seam, since a tile frame's join is the frame's own.
  On a layer that holds only tiles the picture is the same. On a layer tiles share with sprites, a cell is
  ordered among them as any frame row is, exactly and with no band. A lit scene lights it, the scene's
  shader shades it, and [frame inspection](#the-layers-of-a-2d-frame-wp79) still names its level and cell.
- **The limit is one declared number, and the sprite pass is prepared for it.** A scene's level holds at
  most its tile limit of drawn cells, counted across its layers: 16,384 unless `scene.level_tiles(n)` says
  otherwise, beside `scene.level_shapes(n)`. The most a view can show is the whole level, so the host
  declares the sprite capacity plus the largest tile limit of the game's scenes as the pass's frame-row
  capacity, and no tile row can be dropped. That capacity is storage and not work. The refusal below and
  the declared capacity read the one number; the pool and its `+ 2,048` go. A game with no tiles declares
  no tile rows, as now.
- **A level over the limit is refused where it is made, so one never reaches the screen.** The level changes
  only by a rule's `load` and `add_tiles`, and by a world image (a join or a save). `load` and `add_tiles`
  count the drawn cells the level would have and refuse a level over the limit as they refuse a piece over
  `level_shapes` (`T0607`): an error with its own code that names the scene, the drawn cells, the limit and
  `level_tiles`, and the level stays as it was. A world image whose level draws more than the limit is
  refused as an image with too many pieces is. The count is the rules' own, made from the recipe, the
  tileset and the content with no renderer, so a windowless Host and every peer refuse the same level. The
  limit is part of the rule-set identity, as `level_shapes` is; that changes each game's identity once, in
  the release that carries WP51's change.
- **A limit the device cannot hold is refused at start-up.** The renderer's own check of the row storage
  against the device's storage binding size (`RenderError::SpriteRowStorageLimit`) is the only limit above
  the declared one. The SDK does not compute a second: it reports that refusal as the game's start-up
  error, naming the scene with the largest tile limit, that limit and `level_tiles`.
- **The range:** at the default limit, a level of 2,304 drawn cells and of 16,384; at a declared limit of
  120,000, a level of one layer of 100,000 drawn cells and of three layers of 40,000; a view of 40 by 23
  cells and a view of the whole level; a view that crosses 300 cells, and one that zooms; a level swapped
  for a larger one while the game runs, and back; one cell over the limit.
- Records, not pass conditions: the time of a picture and of a headless test with a 282 by 46 level beside
  the same with a 40 by 23 level. If the cells in view are ever what costs, the SDK keeps a view's rows
  until the view crosses a cell, which changes nothing above.

## An agent's change-and-see loop (WP90, with WP30 and WP93)

For the current workflow and open measurements, see the
[docking experiment handoff](#docking-experiment-handoff-for-game-sdk).
The following list describes the starting point **before WP90**, when
going from an edit to a picture took tens of seconds or minutes.

1. `thrum mcp`'s `agent_game` session (`offscreen`, `mac-metal` and headless `chrome-webgpu`) has no file
   watcher, no `reload` tool and no persistent two-part Mac host, so an agent must `stop` and cold-start from
   tick 0 on every edit.
2. Each reload in `thrum-cli` runs `cargo metadata` three times, runs `check_isolated` (`cargo clippy` on
   lifted `src/rules.rs`) even when `rules` did not change, spawns `cargo rustdoc` (`probe::check_root_name`)
   whenever `src/lib.rs` holds any `#[derive]` or `prefabs!`/`ids!` macro, compiles the whole game crate once
   in `probe::build` (`--cfg=thrum_rules_probe` plus `rules-entry`) and a second time in `launch::build`, and
   passes `THRUM_CHECKED_RULES_DIGEST` in the compiler environment where changing rules invalidates Cargo's
   unit fingerprint.
3. Saving `assets/content/*.ron` triggers a full Rust check and rebuild (and on Chrome a `wasm-bindgen`
   re-bundle because `THRUM_SDK_CONTENT_JSON` embeds content at compile time), and SDK scenes have no live WGSL
   shader-hook promotion over the dev link.

### Module ownership

`GAME-SDK` owns the whole inner change-and-see loop (O13), with no new fifth module:

- **`GAME-SDK`** already owns `crates/thrum`, `tools/thrum-cli`, `thrum run`, `thrum mcp`, the dev link (WP28),
  the world image (WP5), live code reload (WP30) and repeat-run build freshness (WP45). Putting the warm
  loop in a separate module would split `tools/thrum-cli/src/launch.rs`, `rules.rs` and `crates/thrum/src/game/play`
  across two owners.
- **`CONTENT-LOOP`** keeps cooked assets, the BLAKE3 store, the file watcher and `DevServer` as built (WP1 to
  WP12 Done). `GAME-SDK` reads `Publications` and `AssetStore` head generations rather than building a second
  asset watcher.
- **`CREATOR`** keeps `thrum-controls` (`Declarations replaced whole` under ruling 18) and `ProfileWindow`.
  **`COOKED-DRAW`** (`crates/thrum-asset-gpu/src/material.rs`) keeps 3D `MaterialReload` (`cooked_surface`) as
  built.
- **`GATE-TIME`** keeps merge and main workspace test tiers (`./dev check`), never the inner edit-and-see loop
  of a running game.
- **[Rulings 18 and 19 of track 8](../ARCHITECTURE.md#seam-rulings-for-track-8)** cover the two narrow engine
  hooks: `FrameHost` replacing a prepared scene on the kept device inside `thrum_app::offscreen::Offscreen` as
  well as the AppKit window, and an optional WGSL fragment hook (`shade_sprite`) on `RENDER-2D`'s `SpritePass`
  (`crates/thrum-render/src/sprite`, Done).

### How far live reload goes for Rust, shaders, scenes and assets

Public Rust semantics (O2: Rust only, no scripting layer, no binary function hot-patching) and D1 determinism
stay intact across four rungs:

| Rung | Edit kind | Rust / wasm compile | What happens in the running session | Warm wall time (target, measured as tripwire) |
|---|---|---|---|---|
| **1. Assets & WGSL shader hooks** | Source art (`assets/*.png`, sheets, textures, sounds) or `ShaderAsset` (`assets/*.wgsl`) | **0 units** | `CONTENT-LOOP` cooks and publishes art; `reload_shader` validates WGSL with `naga` and swaps the 2D `SpritePass` (`shade_sprite`, WP90) or 3D `MaterialReload` (`cooked_surface`, wired in WP4) pipeline at a frame boundary. Tick count and world digest do not change; invalid WGSL keeps the prior shader and reports `file:line:column` | Milliseconds to ~0.5 s |
| **2. Scenes & content data** | `assets/content/*.ron` | **0 units** | `dev` builds read `.ron` from disk on Mac and `/__thrum/content.json` in Chrome (`thrum export` keeps static embedding). `content::Catalog::compile` and every registered validator run live; invalid `.ron` keeps the running world untouched with `T06xx`. Valid `.ron` keeps the live world image (starting a new image-rooted recording) when loaded level-map geometry and world-referenced IDs hold, or cleanly re-enters the current scene on the kept device/tab when a loaded map's solid layout or a referenced ID changed | < 0.5 s |
| **3. Compatible Rust game code** | Rule logic or constants, frame functions, UI, cameras, looks, settings ranges, or new unused types/assets | **1 thin game crate** (0 `rules` clippy when `rules` digest is unchanged; parallel when changed) | Persistent Mac two-part engine host (`offscreen` or `mac-metal`) loads the new game `.dylib` on the kept Metal device (and kept AppKit window when windowed); Chrome reloads the kept headless/visible tab against the warm `DevServer` wasm bundle. World image installs at the exact committed tick and a new image-rooted recording begins | ~1–3 s on Mac, ~2–4 s in Chrome |
| **4. Structural Rust or engine-boundary edits** | (a) Changed component/resource/scene layout, phase order, `max_entities`, or deleted world-referenced ID/map/`Prefab<N>`/`deals`; (b) changed `thrum` Cargo features, lockfile engine dependencies, toolchain or 2D-vs-3D surface contract | (a) **1 thin game crate**; (b) **host + game** | (a) Refuses the world image naming what stood in the way and deterministically re-enters the active scene on the **same** kept Metal device/window/tab (~1–4 s); (b) restarts the host process once (~5–20 s) and resumes warm reloads | ~1–4 s for (a); ~5–20 s once for (b) |

### What makes the warm Rust path seconds instead of minutes

1. **Cached Cargo graph.** `thrum-cli` resolves `cargo metadata` once when a `thrum run` or `thrum mcp` session
   starts and re-runs it only when `Cargo.toml`, `Cargo.lock` or `.cargo/config.toml` changes (0 `cargo metadata`
   subprocesses on `.rs`, `.ron`, `.wgsl` or art saves).
2. **Receipt-gated and parallel rules check.** `tools/thrum-cli/src/rules.rs` (`digest`) and
   `crates/thrum-derive/src/rules_sources.rs` (`fingerprint`) share the same canonical `rules` token hashing
   in the host-only `thrum-build-id` crate. The `thrum-rule-sources-v1` source hash in
   `RulesModule::digest()` stays byte-for-byte compatible with Format 1 recordings, multiplayer identities
   and the checkout's `cargo play` checker. The installed command and `RulesModule::pass_digest()` use a
   separate token digest under the same profile to verify `target/checked-rules/<digest>`. That split keeps
   layout edits cheap while preserving the original replay comparison. The isolation proof under
   `checked-rules/isolated/` covers that token digest, the tokens of the lifted local `src/art.rs` if present,
   the isolated manifest, compiler and checker revision. It can skip Clippy on frame, UI, camera or look edits.
   A change to the lifted declarations needs a fresh proof. A successful isolation check by itself grants
   no permission to play. When `rules` or `src/art.rs` did change,
   `check_isolated` (Clippy without dependencies, in its isolated target directory from WP45) runs **concurrently**
   with the thin game crate build rather than serially ahead of it. Native `dev` builds read the checked-rules
   receipt from disk and `tools/thrum-cli/src/launch/web.rs` passes the verified receipt digest to the browser
   `dev` page (`thrum export --web` keeps embedding `THRUM_CHECKED_RULES_DIGEST`), avoiding a changing
   `THRUM_CHECKED_RULES_DIGEST` environment variable in `rustc` that would invalidate Cargo's unit fingerprint.
3. **Fast root-module check without `cargo rustdoc` on ordinary games.** `rules::root_can_expand` recognises
   passive `#[derive(..)]` and inert attributes alongside `thrum`'s own declarative macros (`prefabs!`, `ids!`,
   `rules_module!`) by syntax inspection, invoking `probe::check_root_name` only when the crate root invokes an
   arbitrary macro that could expand a second `mod rules`.
4. **Single game compile per reload.** Startup validation (`Game::startup_checks`: schedules, access conflicts,
   prefabs, content IDs, shader hooks) runs inside the newly loaded candidate library (on Mac) or a fast host
   validation call before handoff, eliminating `probe::build` (`--cfg=thrum_rules_probe` plus `rules-entry`)
   from the reload loop so the game crate compiles once instead of twice. On failure, the candidate is
   discarded and the live game continues uninterrupted at its current tick.

   In Chrome, removing the probe still left two stale Cargo targets on every save. The generated
   binary only calls the library's `game().run()`. For that exact token sequence, compile the
   library as a development wasm `cdylib` with that same start function and its own output directory.
   Cargo remains responsible for dependency selection, feature checks and linking. A custom `main`
   keeps its original executable and its full unit count, as do ordinary builds and exports.
   A level-map ID alone survives a change to the cells it names. On a real edit this let the
   candidate replace collision under a kept world. The development image records a per-map digest
   of the solid cells in the loaded level recipe, including their world centres, size, layer and
   one-way flags. Compare these against the candidate during image decoding, before installation.
   Cosmetic glyphs, unloaded maps and tuning leave this check unchanged. The field is optional on
   older images and does not change the D1 encoding of the world.
   Removing a game's last prefab also removed the engine's `Origin` column. The original
   diagnostic named that column, which was absent from the game source. Check prefab names
   before component columns so the scene-entry reason identifies the declaration that changed.
5. **Shader hooks in `crates/thrum`.** A game declares `pub const TINT: ShaderAsset = ShaderAsset::new("tint");`
   (resolving `assets/tint.wgsl` in the catalog) and attaches `scene.shader(art::TINT)`. In 2D scenes (built in
   WP90), the file defines `fn shade_sprite(sample: SpriteSample) -> vec4<f32>` over
   `SpriteSample { color, uv, tint, world_xy }` (ruling 19); when 3D scenes (`Camera3d` and `Model`) land in
   WP4, 3D scenes dispatch `Scene::shader` to `COOKED-DRAW`'s `MaterialReload` (`cooked_surface`). `thrum check`
   validates every `ShaderAsset` against its scene prelude with `naga` before launch, and `reload_shader`
   promotes edits at a frame boundary with zero Rust rebuild. Only retained world slots use the hook.
   The first Metal picture showed the background and camera bars being shaded as well. A specialization
   constant in the optional pipeline identifies the existing boundary between world slots and per-frame
   paint, independently of paint order. The built-in pass stays unchanged. After a rejected GPU swap,
   module compilation spans locate the error in the original file and exclude the SpriteSample prelude.
   Because a shader hook runs only during frame
   extraction/rendering, rules cannot read it and D1 world digests cannot drift.
6. **Windowless and windowed `thrum mcp` parity.** The same launch and admission path also serves the
   automatic watcher on `thrum run --offscreen`, `--mac` and `--web`. A solo offscreen run starts paused,
   like MCP, and prints its loopback tools URL so another process can attach. A web save made before
   opening the page reports `waiting_for_tab`. With no tab present there is no world or submission to claim.
   In Chrome the replacement page can post its outcome ahead of its first dev-link exchange.
   This made the first status query fail after a successful reload. Hold that outcome until the new
   link is attached, and check the generation under the same lock as the exchange. A startup refusal
   is delivered immediately even if the rejected page never attaches. The handoff also carries the
   current pause bit. Using only the original launch mode made a paused `run --web` resume after a
   component change. A clean entry now records the same pause step on Mac and in Chrome and reports
   its tick after that step. A kept image needs no additional step.
   The Mac window reports output metrics on change. Rebuilding the UI from defaults halved
   unchanged text on a 2× display until the next resize. The host therefore retains the last
   density and safe area even while the game has no UI. The replacement starts with those metrics
   and a fresh router. Data-only edits also reset the submitted layout and input routing while
   retaining the window metrics and the prepared font and sheets on both platforms. The first
   submitted layout determines how the shell routes subsequent input.
   The Mac host looks up a single C entry in the game library. Keep the shared Rust engine
   as a `dylib`, and link each game shim as a `cdylib`. No later compilation consumes that
   shim as a Rust crate. macOS scans each new library file as `dlopen` maps it, one at a time for the
   whole computer, so a development host places the library in memory itself, as a JIT does
   (`host_dylib/memory.rs`). It reads the file's bytes, binds its symbols, registers its unwind tables so
   that a panic in a rule is still caught, and runs its constructors once. A library it cannot place,
   such as one with thread-local variables, goes to `dlopen`. The reply's `loaded_by` says which.
   A save that changed only the game's own Rust does not start Cargo (`direct.rs`). A wrapper records
   the exact compiler command that Cargo gives the game library and the isolated rules, and the tool runs
   it again. The entry function compiles from the library's metadata while the library's code is still
   being generated, and the system linker leaves every symbol for the host to find. A changed manifest, lockfile,
   configuration, toolchain, asset catalog or path dependency takes the Cargo path, as does a game with a
   build script.
   A rule edit once spent 8.5 seconds handing over a world after a 4.1-second build.
   A compatible library can reuse the prepared 2D scene when the entity and slot capacities,
   UI presence, store, sheet order and shader sources still match. Install the new catalog,
   discard extraction history and reset routing as for a content save. A pending shader,
   different resources or a structural re-entry still require whole-scene preparation.
   `thrum mcp` keeps a `Changes` watcher on the started game's
   directory (`offscreen`, `mac-metal` or `chrome-webgpu`) and exposes a `reload` tool (also triggered
   automatically before `step` or `picture` when an agent opts in or calls `reload` explicitly). `reload` blocks
   until pending asset cooks, shader-hook swaps, `.ron` content compilations or thin-library/tab handoffs have
   promoted into the live session, so the very next `picture` or committed read is guaranteed to reflect the
   change. It returns structured JSON naming `reloaded` (`assets`, `shaders`, `content`, `code`), `world`
   (`kept` at `tick`, `reentered_scene` with `reason`, or `restarted_host` with `reason`), `compiled_units`,
   and `step_ms` (`cook_ms`, `check_ms`, `compile_ms`, `handoff_ms`, `total_ms`).
7. **One publication per save.** The active watcher owns the store. On an explicit reload the command
   compares source fingerprints with the cooker's committed cache under its existing admission lock. A
   delayed file notification therefore cannot make a request return the old generation. The command waits
   for the submitted generation and manifest reported by the running device. A paused Mac trial showed a
   new background without the ship in the first changed submission. The replacement scene has its own
   cooked-asset contribution. Its drawn generation governs the reply, even for an unchanged texture after
   a Rust save. The previous contribution's statistics cannot establish that the new scene drew.
   In Chrome the game page reads
   typed content from `/__thrum/content.json`. Both platforms use the entry compiled into the current game
   module to construct and validate a data-only candidate without a Cargo invocation. The handoff includes
   collision fingerprints for the loaded maps. A map key alone survives a change of solid cells. Comparing
   the actual cell centres, tile size, collision layers and one-way flags at restore time keeps cosmetics
   and unrelated maps independent of collision layout. No comparison runs on an ordinary tick.
8. **Validate in place before handoff.** The native loader verifies the isolated proof and starts the new
   game in the candidate declaration set. The browser boots the candidate wasm in a temporary document in
   the existing tab. This runs the actual wasm startup checks without opening another window or acquiring a
   GPU device. Only a successful candidate can request the live image and replace the page. A startup
   refusal therefore leaves the running tab, world and tools bridge intact. The browser acknowledges the
   installed image and the new submitted generation before the agent sees success. Checks overlap compilation,
   so the sum of the phase timings can exceed wall time.

### What it costs

- **Shipping builds (`thrum export`, `thrum serve`, games built without `dev`) pay zero**: one static binary or
  wasm bundle, static embedded content catalog, zero shared-library indirection, zero dev link or reload code.
- **In `dev` builds**, tick execution crosses the engine/game library boundary once per tick (`step`) and frame
  preparation once per frame (`extract`/`paint`), never per entity or per query row. Each Rust code reload
  retains one idle thin game library in the Mac host process until `stop` (typically hundreds of KiB
  of code/rodata; never unloaded, avoiding Rust vtable or thread-local drop hazards); asset, shader-hook and
  `.ron` content reloads load none. Warm `step_ms` breakdowns, compiled unit counts and machine load
  are recorded as tripwires on both Mac and Chrome.

### Trying the same approach after a save

The builder's question can concern a movement over several ticks. The old loop costs a trip
back to the approach, then one input request per control change and three round trips per
sample for stepping, a submitted picture and a read. In the Narrows exercise that was six
extra approaches and 82 pictures for one design decision. Count from the save through
the first affected picture and the whole sequence, including refusals and recovery.
Keep launch, compilation, the parallel isolation check and promotion separately visible.

MCP can exercise a paused solo game with ordinary timed input, step, read and picture
requests. It can return to the approach with the same bounded history rewind a game
test uses. Rewind restores committed simulation state and truncates the branched
recording. Check both the returned tick and the digest. The real game shows the
movement. Screen-local animation, external effects and physical input remain live.
Refuse matches, streamed recordings, pending controls and unsupported save storage
before the first step. No scene replacement, new render pass or UI routing contract
is involved. A still uses the existing picture request directly.

The cost is at most 120 ordinary steps, 32 control changes and 12 sampled submissions,
plus one rewind in the existing history window. Group the requests for each sample in
one broker poll. A 960 by 540 RGBA read is 2,073,600 bytes before compression. Encode
one at a time and bound the comparison retained by MCP. A refused save preserves the
previous comparison. A changed playhead cannot silently stand in for the old approach.
No new work per simulation tick or public Rust game API is required. Check exact state
and decoded pixels against individual steps on Metal and WebGPU, including after a
fresh start. Use a fast lossless PNG encoder for the usual sprite capture. For
large, noisy images fall back to adaptive filtering before applying the comparison
budget. Twelve samples share an 8 MiB payload limit. A pinned comparison holds
one such result, even if a particular call requests interleaved pairs.

Recover the steering from a live attempt before rewinding it. Forty-four individual
traces reconstruct the world and replay the shared prefix 44 times. The live
`trace_input` range starts once at the closest retained root preceding the first
requested tick. It uses the running build's immutable content and the ordinary D1
decoder and digest check for every commit, including the prefix. Across a rotation
the second segment supplies the subsequent inputs. The game retains no additional
history. Copy only the root and one admitted input at a time. Read the initial
action maps and up to 120 successive states in the isolated world. Keep changes
at zero-based offsets, all verified digests and at most 256 KiB of result. No screen
event replay, picture, new device, subscription or per-tick observer is needed.
Refuse a missing interval, digest mismatch or oversized result as a whole.
For complete button holds and digital steering from neutral, the CLI can
translate changes into timed seat actions. Offer the ordinary experiment
arguments only after checking the whole plan and the shared reply budget.
Never perform a rewind or install a new plan as a side effect of a trace.

An owned game runs the existing reload path. For a watched game, attach can wait
for this folder's loopback health check. An experiment waits for a watcher receipt
across a browser navigation. Record the waiters before scanning. Answer only
after a stable scan, a check of the accepted inputs or a refusal, and the cooker's
publication check. The watcher alone decides to build or promote. A waiter times
out after 120 seconds. It never gives the game a library path or advances time.
Hold asset publication through the turn and rewind on both paths. For an
attached experiment the watcher also waits for the client to acknowledge the
receipt before its next pass. End the wait at disconnect, after three seconds
without a poll or after 15 seconds in total. A late acknowledgement cannot
replace a comparison with pictures from two different saves.

A waiting reader can wake a scan. The watcher still requires a second
observation of stable source after its quiet interval. Keep at most one
outstanding HTTP poll per attached reader for 100 ms. Continue to accept
the tools page and other readers. The native connection has one writer
that wakes on broker commands, independent of responses and events. A
paused offscreen host waits for readable input up to its usual idle
interval. Only the ordinary pump consumes the bytes. The browser exchange
and idle offscreen host can send an already retired picture without another
frame. Each request still gets one actual submission.

The current browser receives the pending validation number on its regular
development exchange. After the switch a stale tab sees the new number
without entering the new server link. Keep a fallback generation request
when the exchange stalls. Never ask a stale page to validate.

Finding the tools socket does not prove that the window can service the
first request. Keep one status pending for the time left in the attach
wait, with the usual 15-second minimum. A newly owned Mac window allows
45 seconds after connection. An attachment failure releases that observer
and leaves its owner alone.

Status can arrive while a leased Mac window is still hidden. Confirm
the first picture as well. If the window becomes visible but has never
submitted a frame, the private Mac shell gives its display link one
second to respond. A callback restarts that interval, including one
queued for delivery. Hiding the window cancels the interval. After a
full second of visible silence the shell can reconnect the link once
on the same view. It keeps the target and requested frame rate. This
does not wake a display, reopen the window or change a foreground run.

The native host has up to 90 seconds to confirm a new library. Chrome can
switch editions and then lose the replacement page's confirmation. On
either platform keep unconfirmed code separate from a known rejection.
Return `unconfirmed`, preserve that uncertainty through another error and
require a successful code reload even for an exact revert. A private replay
cannot claim to use the accepted code until that confirmation. In Chrome
use the server's generation to tell whether a switch happened. A failed
hidden validation leaves the current page alone.

The small game also paid to compile engine work on every Rust edit. In its development
library, tree operations and sorting alone accounted for about 63 KiB of 209 KiB of
machine code. Keep the typed dispatch at the game boundary and do the transform path
update and content file traversal in the engine. Preserve the existing fast skip for
inactive paths, record order, duplicate checks and exact validator results. The
two-part Mac launcher checks the actual library before opening a device and
publishing a startup receipt. This saves one probe build on every start. The
development browser validates then loads the same module. Skip TypeScript output
and debug names for this private bundle. On the generated web launcher only,
optimize the engine, app, GPU asset and render packages for size. This
reduces the code linked and transformed on every save. On the Mac library
and generated Web path, optimize the resolved PNG encoder's compression and
checksum dependencies for repeated submissions. Follow the admitted graph
and use resolved package IDs for the extra overrides. If Cargo reports
a package profile conflict before building, retry with the ordinary profile.
The private Web bundle
discards DWARF during binding. Skip generating it for the edited game library
and strip dependency debug data at link time. Preserve the target features
section that wasm-bindgen uses to select its calling convention. Stripping all
symbols removed that section and changed the generated JavaScript in the
Narrows exercise. Keep the Cargo profile of the game, debug assertions, custom
entry points and exports intact. `THRUM_WEB_DEBUG_NAMES=1` restores the usual
compiler settings and names. Cargo still selects and builds the game and its
dependencies. The isolated check and real startup validation still run.

On a first solo launch, the isolated rules check, native game or startup
probe and Web compilation have separate target directories. Where there
are at least two jobs per build, divide available parallelism between
them. Keep the usual sequential startup for a caller with
`CARGO_BUILD_JOBS` or `CARGO_MAKEFLAGS` and for the guarded window lease.
Verify the source and run the actual startup check before publishing a
pass. A warm save keeps the usual Cargo job budget.

Each of those target directories starts from the person's shared engine build (`engine.rs`). The
first game on an SDK revision, or on a checkout for a path dependency, copies the units it compiled
that are not its own to `~/Library/Caches/thrum/engine`. Later builds with the same compiler,
features and profile receive those units before Cargo runs, and Cargo's fingerprints still decide
whether each one fits. A second game that starts during a first build waits for it. A game in the
engine's own workspace keeps the workspace's target folder.

Before a lease, [the build helper](../../../scripts/lease_build.py)
can offer to wait for both the rules check and the Mac game library.
The CLI accepts only for a solo two-part window prebuild with room for
both tasks. It identifies itself to the helper on its own library build,
waits for the rules result, checks the selected source and exits without
starting a host. Either failure refuses the prebuild. The separate rules
package stays locked from invalidation through compilation. An older
helper or tool keeps the original sequence and stops at the game build.
The first build in the lease must still be fresh.

Cargo can resolve a new game to a different `wasm-bindgen` release from an
existing one. Keep the matching executable on `PATH` first. Otherwise, check
the version under the user's absolute Cargo home, in
`thrum/web/<version>/bin`. Check the executable's own version before cooking
or building. Keep that selection for ordinary saves and consult the resolved
version again when binding a new candidate. Only the builder installs a tool.
This keeps a new game from displacing the tool another game needs.

A copied Rust file can retain both its size and its old modification time. In
one such edit the tool reported success while Cargo reused a stale game and the
old caption remained visible even after saving again. On Unix include identity
and change time in the cheap watch scan. Decide to build from changed bytes.
An identical save still costs zero units. On an actual build, give Cargo the
code hash and the revision of the source files through a tracked `option_env!`
in the selected development entry. A compiler can read a second save under
the first save's hash. Restoring the first file must then force a fresh
compilation even if it has its old timestamp. Recheck bytes and revision
before handing over a candidate. A superseded build leaves the game running.
Check the Rust revision at initial startup too. If it changed during the
first build, refuse that start before opening a device and identify the retry.
These checks do not enter the D1 proof or the engine package.

A separate local rules package has no game entry. For this layout only,
give Cargo a private target and build directory under `target/thrum-rules`.
Lock its input record through the build. When that package's revision
changes, ask Cargo to discard just its outputs there before building. This
costs an extra Cargo invocation on a rules edit and a cold build on first
use. A UI edit with unchanged rules retains the dependency. No source
timestamp or ordinary project build output needs to change.

Web also compiles a native startup check under `target/rules-web-probe`.
Use the same game revision for this build and the Web module, and refresh a
separate rules package in each private output. Otherwise a copy can work
in the open tab, then fail its digest check on the next launch.

On the Mac, query the compiler version and library directory alongside Cargo,
and key the host by the resolved graph, compiler and selected engine library.

### Docking experiment handoff for GAME-SDK

Start with [the 400 ms turn launcher](../../../scripts/sdk_docking.py).
The generated game records a live approach, reuses the timed controls,
rejects an invalid edit and verifies the selected rule after launching
again. In the example, the stronger brake stops the initial drift in
three ticks instead of five. Limiting lateral speed to 10 cm per tick
keeps the usual approach and stops the long hold 49 cm from centre
with no drift. All 36 tested 400 ms holds docked. Fourteen shorter late
inputs still missed. Keep this choice in the fixture. The engine supplies
the comparison and replay.

The [maturity ledger](../../design/maturity.json) separates the results
from the implementation. On the shared Mac, start from
`.orchestrate/evidence/GAME-SDK/docking-followup/report.md`.
Use `commands.md` there to repeat a measurement, `timing.html` to open
one pair and `recovery/windows.md` for the process and window records.

- **Next Mac check.** The original sleeping display left a visible leased
  window with zero callbacks through two 120-second attaches. The controlled
  test paused the initial display link on both releases. The old window
  never drew. The corrected window submitted after 1.05 s of visibility.
  A second run answered one attach and replayed all six images in that
  run's original window. A natural wake on the corrected version is
  WP98's to observe: one watched launch from `commands.md`, begun while
  the display is asleep, kept as a tracked record whose result the
  [maturity ledger](../../design/maturity.json) then states. It waits for
  `PLATFORM-RUNTIME-MAC` WP21, after which a lease wakes a sleeping panel
  itself before its command starts.
  Take it when the display has gone to sleep by itself or by the display
  sleeper: never put it to sleep or wake it to arrange the take, and wait
  if the owner is at the Mac. If the window stalls, the repair is WP98's
  where it lies in the watched launch or the shell's display link; where
  it lies in the lease's wake, WP98's builder writes the proposal in the log.
  Check the sleep flag as the launch begins and at game start, after
  waiting for the GPU slot.
  Keep the original PID and window number through visibility, first
  submission and the replay. A status reply alone can arrive while hidden.
  Follow [the window policy](../../CAPTURE.md#unattended-appkit-windows).
  Leave sleep, wake, placement and lease policy with Platform runtime Mac.
  Ask the lead before widening seam 18 again or changing seam 19.
- **Next timing decision.** The four later window pairs include the parallel
  prebuild. Keep these separate from the 24 original cold pairs. The
  prebuild helped on cold starts but cost 45 ms per matched warm repeat
  at the median. For live Rust edits compare compilation, loading and
  submission separately. The offscreen MCP results were mixed. Reuse the same bytes,
  turn and pin, reverse the order and retain the slow attempts. A long
  native load can still dominate one save. Do not treat a timeout as a
  rejection or skip confirmation on a revert.

## Tracing one input through a replay (WP91 and WP92)

`GAME-SDK` already records authoritative admitted inputs per tick (`Recording` in WP13), inspects live entities
and resources (`Value::read_fields` / `dev_read` in WP28 and the tools page in WP29), and captures submitted
frames with exact tick bounds (`thrum mcp` in WP32, over `T2-CAPTURE`). What an agent still cannot ask without
adding ad-hoc logging and recompiling is *why* an input did or did not act at tick `T`: whether a modal scrim or
disabled button ate the press, whether `InputContext` or pause suppressed it, which rules read the resulting
action or command and what each wrote, and which pixels or UI nodes changed on screen as a result.

### Extending D1 recordings without breaking determinism or Format 1

Authoritative D1 `recording::Input` stores the admitted `RecordedFrame`s, `commands`, `replies`, `settings`,
`pause` and `edit` for each committed tick. Raw OS/browser events that an interface control swallowed or a
paused screen ignored never enter `RecordedFrame`. To trace real presses and touches without changing D1's
rule-set identity, world digest or `SESSION` wire packets:

- `Committed` in `crates/thrum/src/game/recording.rs` gains an optional backward-compatible field,
  `#[serde(default, skip_serializing_if = "Vec::is_empty")] screen_events: Vec<RecordedScreenEvent>`, capturing
  timestamped raw screen inputs (key press/release, pad button/axis/stick, pointer move/down/up, touch
  down/move/up with `(x, y)` and viewport size) observed prior to that committed tick during `dev`, `--record`
  and `TestScreen` runs. The ordered observations also include frame samples, viewport and safe-area changes,
  and submission boundaries. A skipped picture still runs local handlers. Only a submitted picture replaces
  the interface used for hit testing. Multiple pictures can precede one tick, and a tick can have no picture.
  Reconstructing one artificial picture per tick would change focus, held contacts and local writes.
  A draw with non-default UI metrics carries the selected pixels per point and safe-area insets in points.
  The paint step already holds the display lock. It annotates the sampled draw there, so a recording can
  start after the last window resize. A private renderer and the CPU replay use the same metrics. The input
  and reported bounds remain in physical pixels. Without those metrics a 1600 × 900 replay of a 2× Mac
  window drew a half-size panel and routed a touch inside the button to the modal scrim. Older draws default
  to one pixel per point and zero insets.
  The private renderer uses the immutable paint rows from each replay submission. Repainting the same
  controls against a fresh router lost the focus highlight on a submitted button even with correct bounds.
  A discarded draw can update the draft, while the previous submission still supplies the T−1 picture.
  Record the highlighted node when selecting its tint. Logical focus changes at submission when a modal
  opens, and a touch on its scrim can hide the highlight without moving focus. A separate
  `focus_highlight` change includes the painted node’s pixel bounds so this visible effect is attributable.
  At the selected tick reflow the most recently submitted controls if the requested viewport changed.
  Synthesize an initial interface only for headless histories. In a dropped-picture fixture an extra
  draw incorrectly routed Enter to the next button. A separate teleport fixture exposed a drift of
  29 pixels. Replay uses the hosted camera calculation, including cuts pending until submission,
  and distinguishes a TestScreen control update from a full picture submission.
- Existing Format 1 recordings without `screen_events` load unchanged, and `screen_events` never participate in
  world digests or multiplayer packets.
- In addition, `thrum trace` and `thrum mcp`'s `trace_input` accept an optional `--input <spec>` probe (for
  example `key:Space`, `pad:South`, `click:420,260` or `touch:180,640` with viewport dimensions) that either
  follows a matching press and its contact in the recorded `screen_events` at tick `T` or evaluates that raw probe against the exact reconstructed
  interface and world state at the start of tick `T` on *any* D1 recording (including headless input-only
  recordings and WP30/WP90 image-rooted reload recordings). A replacement click
  must not inherit a purchase, offer answer or scene request from the displaced click.
  A sparse screen observation marks a newly queued outbox head, reply positions, pause
  or scene request. On an unmatched probe the replay replaces these contributions only
  and admits a pending outbox head once. Direct commands and edits survive. Matching
  presses and ordinary playback keep the original admitted inputs.
- Every `dev` session also retains a bounded in-memory recording buffer from launch (or from the latest reload's
  baseline image), so an agent connected over `thrum mcp` can call `trace_input` on an earlier or just-stepped
  tick immediately without having launched with `--record`. The CLI accepts `thrum trace --live --tick T`
  in place of a saved recording. It finds the same loopback address as `thrum tools`, reads through the MCP
  attach path. A separate process for every query cost between 5.1 and 17.8 seconds
  in two warm runs on each device. A live query without pictures can use the registered dev entry
  in the loaded library to run the same replay against a separate world, local screen and save
  backend. It never advances the live game or invokes its handlers. A prior CLI required a file even
  though an MCP peer already had the retained inputs. Sharing attachment preserves the active
  instance and its tools marker.
  A picture query needs a separate renderer to submit both frames. Rebuilding the game from
  disk for that renderer took up to 27.9 seconds on a warm cache. It could also try to build a
  change that the running game had just rejected. When MCP owns the game and the requested
  target matches, start a private replay of the accepted Mac library or Chrome bundle. Use
  the accepted content records and shader sources with the same cooked store, a separate
  tools link and independent frame submissions. On Mac the records come from the bytes
  already read to identify the accepted edition. In Chrome each private origin serves that
  edition with a new tools URL. No reload or change notification is consumed by a query.
  Saved recordings, another target and clients without the program still launch a private
  session from the game folder.
  The live range covers two segments. Each rotates at 4,096 commits or 65,536 screen observations.
  `status` reports its inclusive endpoints and the current segment's start or image root. An image
  holds the world, while the submitted menu and held contacts come from the prior screen events.
  A probe just after rotation picked the first button after the second was submitted. For queries
  in the new segment, include the preceding retained run when it has screen events. Join only on
  demand, leaving both live segments and any file writer alone. Earlier screen history expires with
  the older segment. Use a file recording from launch when a query needs that history.

### Replay to `T - 1` and single-tick instrumentation at `T`

Tracing tick `T` replays the recording **uninstrumented** from its start (or baseline world image) through
committed tick `T - 1`, snapshots the pre-tick world and screen presentation at `T - 1`, and enables trace
hooks **only during tick `T`**. When a recording carries `screen_events` on ticks `1..T - 1`, replay through
`T - 1` advances screen-local state (`Display`/`Router` focus and active contacts, `InputContext`, `Screen<T>`
and `pointer_captured`) from those events while keeping `Committed.input` authoritative for world commits, so
held contacts (`suspended_contact`, `slid_off_control`), focus and prior `LocalActions` writes arrive intact at
`T - 1`. Normal play and uninstrumented ticks `0..T - 1` pay zero trace allocations, zero extra clock reads and
zero world clones (verified by a counter guard, as WP28.4 guards idle profiling). Stepping tick `T` under
tracing must commit the **bit-identical world digest** as uninstrumented `play_recording` at tick `T` (or, when
`--input <spec>` injects a counterfactual event at tick `T` rather than filtering a recorded event, as an
uninstrumented step of that same counterfactual `TickInputs`).

The trace produces one structured JSON report (and concise human summary on the CLI) with three causal stages:

1. **Stage 1 — Screen, UI and handler routing (`where the input went first`).**
   - Reconstructs tick `T - 1`'s submitted interface layout and runs the traced event(s) through `GAME-UI`'s
     `Router` disposition witness ([ruling 19](../ARCHITECTURE.md#seam-rulings-for-track-8)) and the SDK's
     `Display` / `TestScreen` adapter:
     - **Consumed by UI**: names the hit or focused `NodeId`, control kind, label or `ChoiceKey`, drawn and hit
       bounds `[x, y, w, h]`, touch-overlay widget (`Touch::stick` or `Touch::button`) when applicable, and
       whether it **activated** (`Intent::Activate` / `Cancel`) or was **swallowed without firing** with the
       exact reason. `thrum_ui::Router`'s witness covers `disabled_control`, `disarmed_scope` (proved directly
       in `crates/thrum-ui` over `Router::open(..., armed_at)`), `exclusive_scope`, `slid_off_control` and
       `suspended_contact`; because SDK `Ui::modal` opens immediately armed (`Scope::default()`,
       `armed_at = now`), `Display` maps `Router`'s `exclusive_scope` to `exclusive_modal_scrim` and reports the
       SDK-reachable reasons (`disabled_control`, `exclusive_modal_scrim`, `slid_off_control`,
       `suspended_contact`).
     - **Frame-function handler effect**: when a UI control activated or a frame function read `LocalActions`,
       records what the frame closure queued for tick `T`: `Outbox` `Command`s (type and fields), `Offer`
       `Reply` (offer ID, choice key and waiting/immediate state), `Request`s (pause, resume, scene change,
       save, `InputContext` change) or `Screen<T>` local writes.
     - **Gameplay action binding**: when the event passed past UI (`passed_to_game`), records whether gameplay
       sampling admitted or suppressed it (`paused_screen_ignores_new_press`, `inactive_context` naming active
       vs required `InputContext`, `pointer_capture_gesture`, or `unbound_input`), and lists every `Actions`
       field transition admitted into tick `T`'s `InputFrame` (`pressed` count, `held`, `released`, axis/stick/
       heading `before -> after`). When no `screen_events` or `--input` probe are present, Stage 1 reports
       `source: "admitted_recording"` with the action and command transitions recorded at tick `T`.
2. **Stage 2 — Rules and world diff (`what the game's rules did with it`).**
   - Walks `Program`'s flat schedule at tick `T` in written order, recording for every rule whether it **ran**
     or was **skipped** (`paused`, `inactive_phase`, `cadence`, `condition_false`) and whether it **read the
     traced input** (`Inputs<A>`, `control` function `&A`, `Commands<C>` or `Offers::accept` matching Stage 1's
     seat, action, command or offer reply). A rule receives a typed Rust map. Tracing observes each seat
     borrowed through `Inputs::of` (including iterator reads) or supplied to a control function and identifies
     the selected contact's effective bindings on that map. It cannot observe an arbitrary Rust field load.
     A single control line may take both `&A` and `Inputs<B>`. Only the former
     is automatically a control read. An actual seat lookup through the latter is
     reported separately, including when both parameters use the same map.
     Command and offer readers are identified from the messages taken at that rule.
   - Across `Program`'s post-rule barrier, diffs only the components and resources in that rule's `Signature`
     write set plus its staged structural `Changes` (`spawn`, `despawn`, `insert`, `remove`, `enable`/`disable`,
     `set_parent`, `Events<E>`, phase/scene transitions, `LevelMut2d` piece and tile edits in WP91, and
     `LevelMut3d` piece edits when 3D levels land in WP16), serialising changed fields `before -> after`
     through WP28's existing `Value::read_fields` (`dev_read`) and `Data::same_encoding` — never a parallel
     inspector serializer.
3. **Stage 3 — Screen diff (`what changed on screen between T - 1 and T`).**
   - Always computes a deterministic CPU **semantic screen diff** comparing frame extraction at `T - 1` and `T`
     (at interpolation fraction `1.0`): in WP91 over the 2D/UI/audio surface (`Camera2d` pose/projection
     `before -> after`; extracted sprites, 2D shapes and tiles added, removed or moved with entity, prefab,
     asset/frame, world position, world and projected screen bounds using the cook's grid, pivot and units),
     interface tree diffs for modals opened/closed,
     focused node, control text/enabled changes and active `InputContext`; and emitted `Shown<Sound>`, `Audio`
     or pad rumble requests, extended in WP4 to 3D scenes (`Camera3d` pose/projection and moving entity or
     stationary `scene.place` `Model`s with world and projected screen bounds) and in WP16 to `Level3d` pieces.
   - Keep playing voices and drawn effects in both pictures. Project temporary effects with the same
     quad as the host. One-shot sound and rumble requests start with an empty list at the first picture.
     Comparing the test speaker's accumulated list included old sounds, and comparing two equal pulses
     could suppress a new request. Discard these queues while replaying the prefix and collect only
     the requests made across the selected input and its resulting picture.
   - When `--pictures <dir>` (CLI) or `pictures: true` (`thrum mcp` `trace_input`) is requested on Mac
     (`offscreen` Metal) or Chrome (`chrome-webgpu`), renders and captures tick `T - 1` and tick `T` at
     fraction `1.0` through `T2-CAPTURE`, returning both PNG paths (or MCP image attachments), their T2
     submission IDs, `changed_pixels`, `changed_fraction`, `max_channel_delta`, and the tight screen-space
     bounding box `[min_x, min_y, max_x, max_y]` of changed pixels alongside the semantic diff.

## Frame inspection for today's games (WP85, WP79 and WP80)

*The owner, 19 December 2026, through the lead: frame inspection for agents moves now, straight after the
export, with its release scope kept honest and no inspection promised of producers that do not exist yet.*

[Inspect, replay and change an external scene](#inspect-replay-and-change-an-external-scene) designed three
observations for the valley walk: what a submitted frame cost, its layers, and a pixel followed back to what
was authored. All three were parked on deliveries from other modules. Most of those deliveries have not
landed and none is planned ([the table below](#what-the-3d-observations-wait-for-wp94-to-wp96)), and the
walk itself, with its terrain, plants, water and sky, is this module's WP57–WP77, not yet built.

What a game written on `thrum` can draw today is a 2D scene: sprite rows for entities, tiles, shapes and
bursts, and the interface over them. The 3D games that exist, the valley among them, are written on the
engine's own kit (`thrum_app`), which the tool and its dev link do not reach until WP4 and WP57–WP73. Every row of such a frame is built by the SDK's own extraction, drawn by `RENDER-2D`'s
sprite pass and read back by `T2-CAPTURE`'s submitted-image tap, all as built. So the three observations ship
now for that scene and ask one thing of another module, the pass endpoints that WP85 adds to the frame
timing feed itself ([what holds for all three](#what-holds-for-all-three)). An agent making a 2D game gets them at once. The 3D
scope keeps its design and its items as WP94, WP95 and WP96, and the report shapes below are the ones those
extend, so nothing built now is thrown away.

### What holds for all three

- **One submission.** Every answer names the session and submission T2 gave the picture, the committed ticks
  and fraction, the view, extent and scale, the device generation and the world digest. No answer is put
  together from a newer or an older frame. Asked about a submission the game no longer holds, the tool
  refuses and says so.
- **Two ways in, one report.** `thrum mcp`, for a session on `offscreen`, `mac-metal` or `chrome-webgpu`, and
  the installed tool replaying a saved recording to a tick, as `thrum trace` does. Both give the same
  versioned JSON. The spellings are the builder's, and each tool, its schema and a worked example go into the
  book's agent chapter in the same work package, which [the book's guard](#the-book) requires.
- **Only in a `dev` build, and free when unused.** With nothing asked for, a picture keeps no table, makes no
  copy and reads no timer, held by a count of that work, as WP28.4 holds idle profiling.
- **Solo.** Layers and picks need a held game: a paused solo session, or a replay stopped at a tick. A match
  is refused. Frame costs need no hold.
- **One thing of another module changes.** Under
  [seam ruling 20](../ARCHITECTURE.md#seam-rulings-for-track-8), WP85 adds each timed pass's begin and end
  to the frame timing feed in `thrum-render`'s timing files. `SpritePass`, the T2 tap and the rest of the
  frame runtime stay as built, because no ruling allows another change there for this. A builder who finds
  one is needed stops and writes the proposal in the log.

### What a frame cost (WP85)

One report for one submission, from two sources that already exist: the completed frame sample the frame
host hands the SDK for each submission (`thrum_render::runtime::FrameSample`), and the SDK's own rule
profile for the ticks that submission served. Today the dev link sends the pass times as rounded strings
with no reasons, and the rule times apart from them. The report carries the numbers themselves.

- **Host time.** The tick, split by rule in the order the scene writes them, with what the rules do not
  cover as a named remainder; then extract, upload, and encode with submit; and the wall time of the call.
  A rule's time belongs to the ticks that call committed, so a picture that served no tick has no rule
  time, which is not a zero. Host time and GPU time are different clocks and are never added.
- **GPU time.** Each pass that ran, with its name, its category, its begin and end as offsets from the
  start of the timed span, and its nanoseconds, which are its end less its begin; the passes the graph
  declared and did not run; the passes that ran without a timer; the clears; and the timed span, which is
  what the frame's passes took on the GPU. When there is no GPU time the report says which of three things
  happened: timing was not asked for, the adapter has no timestamp queries, or the timing readback failed.
  A report asked for before its submission's times arrive says pending.
  - **Pass times overlap, so the report splits the span.** A pass's time runs from the start of its vertex
    work to the end of its fragment work. A tile GPU starts the next pass's vertex work while this one's
    fragments are still shading, so the times of neighbouring passes overlap and do not add: on the M3 Max
    the three passes of a 2D frame add to 2.2 to 2.5 times the span. That is the true shape of the frame
    and the report shows it. An agent that summed the pass times would count the shared time twice or more,
    so the report also gives the span split three ways: the time each pass covers alone, the time several
    passes share, with those passes named, and the time no pass covers. The three sum to the span. Shared
    time is charged to no pass. The time a pass covers alone is what one frame can rank passes by, and
    where most of the span is shared the split shows that one frame cannot rank them.
  - **The split is a sweep of measured endpoints.** It is
    [the sweep WP96 extends to systems](#inspect-replay-and-change-an-external-scene), taken here by pass,
    because a 2D frame's passes have no system owners: half-open intervals between the sorted endpoints,
    cut to the span. The endpoints are the frame timing feed's, under
    [seam ruling 20](../ARCHITECTURE.md#seam-rulings-for-track-8), from the counters each duration is
    taken from. The report never places a pass from a duration or a sum. The feed keeps the span it has,
    from the first timed pass's begin to the output's end, so a pass may begin before it or end after it:
    that part of the pass is given beside the pass and is in none of the three. A frame with no timed span
    keeps its passes' endpoints and gives the reason it has no split.
  - **Chrome's report is the same.** It has the same fields from the same feed. Chrome rounds its
    timestamps to a coarse step (65.5 µs in the Chrome WP85 ran), so its endpoints move in that step and
    the split still sums to the span.
- **Sprite work.** World rows and frame rows accepted, draws, shaded pixels with the output's pixel count
  beside them so overdraw reads directly, rows waiting on a sheet, rows naming a frame the sheet lacks, and
  rows the interface dropped. Uploads for the frame in rows and bytes.
- **Memory the scene holds.** Each sheet page the scene binds from the publication that frame drew, once,
  by sheet name, with its extent, format and logical bytes, and the rows' storage at its capacity. These
  are logical bytes of the game's own 2D content. A driver total or a process peak is a different thing
  and is not reported.
- **What it does not hold.** The sprite pass has no culling stage, so culling reads inapplicable with that
  reason, as does every 3D section. WP96 fills them when their producers exist.

Three submissions can be outstanding at once and complete out of order, so the report is joined by
submission and never by arrival.

### The layers of a 2D frame (WP79)

A layers request, in a held game, makes one extraction and submits it up to three times through the same
sprite pass and the same tap. Rules and the frame function run for none of the extra pictures, and the
tick, the world digest and the next ordinary picture are what they would have been.

| Layer | What it is |
|---|---|
| `colour` | The picture as `picture` returns it |
| `world` | The same rows with the interface's paint list left out |
| `interface` | Where `colour` and `world` differ, with the drawn bounds of each interface node |
| `identity` | Each row drawn in a flat code in place of its colour, with the row's own coverage, order and clipping |

With the identity picture comes its **table**: for each code the row's author (an entity by stable ID, a
level tile by level and cell, or a burst by effect), its sprite layer, sort value, sheet and frame. The
sprite layer and draw order of a pixel are read from the table, so they need no picture of their own.
Those three are every author a row has today. `RENDER-2D:WP9`, planned on 19 December 2026 and not built,
will let a frame function draw sprites that are no entity. Nothing is promised of them here: a row the SDK
recorded no author for keeps its own code, and the table gives its sprite layer, sort value, sheet and frame
and says its author was not recorded. It is never given a neighbour's.

- **Identity comes from the GPU.** The pass that drew the colours draws the codes, from the same kept rows.
  A row's flash at full replacement already draws a flat colour with the sheet's own coverage, and WP90's
  shader hook gives a hard edge where one is needed, both through interfaces this module already uses. The
  SDK never replays the painter's order on the CPU to guess who won.
- **A pixel has one owner or says it has not.** Identity names the front-most row covering at least half
  the pixel and marks the pixel soft where that coverage is not whole. Background is nothing. A row drawn
  through the game's own shader hook is marked, because its coverage is the built-in pass's and the game's
  hook may differ.
- **Layers a 2D scene cannot give are listed as unavailable, each with its reason**: depth, normals,
  shadow, motion, reflection and water. They are WP94's, and the same list grows there.
- **Stale is refused.** A table is kept for a bounded number of replies and belongs to one view, extent and
  device generation. A resize or a device replacement between a picture and its layers is refused, as is a
  table that has expired.

### A pixel back to what was authored (WP80)

- **Pick.** A top-left output pixel of a layers reply is mapped through that reply's recorded view, zoom,
  extent and scale to a world point in the game's units, and its identity code is resolved through that
  reply's table. For an entity the answer gives its stable ID, prefab, sprite layer, sort value, sheet and
  frame, and the sprite's source file under `assets/`. For a tile it gives the level file, cell and tile
  name. For a burst it gives the effect and where it was emitted. For a row with no recorded author it
  gives what the table has and says so. The interface nodes whose drawn bounds
  hold the pixel are listed front first, with whether the interface painted there. Background is nothing,
  and a pixel outside the picture is an error.
- **Follow.** An agent keeps the stable ID. Asked by ID later, the tool gives the entity's drawn bounds in
  the current picture and how many pixels of it are visible, after it has moved, changed sprite layer or
  been reordered by a spawn. Fully covered, off screen and despawned are three different answers.
- **Never from the wrong frame.** A pick resolves through the table of the reply it names. A table from
  another reply is refused even where a row's slot has been reused.

### What the 3D observations wait for (WP94 to WP96)

Code checked on 19 December 2026, producer IDs updated on 20 December. Each also waits on this module's own walk and measured
replay, WP73 and WP77, and on the 3D scene they draw.

| Observation | Landed | Still needed, and from whom | Planned |
|---|---|---|---|
| Frame costs on the walk (WP96) | Pass durations by name and category with not-run, unmeasured and cleared passes and the timed span; host time for tick, extract, upload and encode; three ordered delayed timing reports (`APPLE-PRESENTATION` WP21); camera culling counts with their mode and the reason it was selected; the drawn content's generation and manifest hash (`CONTENT-LOOP` WP6) | A system owner for each pass, fused work included, from the frame timing feed, and `CREATOR`'s rows for exclusive, shared and missing cost. Distinct allocations by owner for meshes, terrain and instances (`CONTENT-LOOP`, `COOKED-DRAW`, `TERRAIN`). Tile and plant decisions for each view (`TERRAIN`, `VEGETATION`). Culled counts by kind (`CULLING`) | Keep `COOKED-DRAW` WP7 and WP85's endpoints. Link `COOKED-DRAW` WP10, `TERRAIN` WP6, `VEGETATION` WP22, `CREATOR` WP9, `CULLING` WP5 and `CONTENT-LOOP` WP32 before release |
| Layers of a 3D frame (WP94) | Submitted colour stages with session, submission and device generation (`T2-CAPTURE`); render extent, output scale and jitter phase on every frame sample; the ground selection reader (`TERRAIN` WP5); Sun cascade coverage and texel size for the main and mirror views (`SCENE-VIEWS` WP5) | Depth and identity readbacks tied to the submitted frame through discard, resize and device loss (`T2-CAPTURE`). Visible identity, surface and normal outputs (`COOKED-DRAW`, `TERRAIN`, `VEGETATION`). Wet coverage and reflection contributions (`WATERS`, `SCENE-VIEWS`). Motion validity (`APPLE-PRESENTATION`) | `T2-CAPTURE` WP6, `COOKED-DRAW` WP10, `TERRAIN` WP6, `VEGETATION` WP22, `SCENE-VIEWS` WP6 and `APPLE-PRESENTATION` WP31. Still held without IDs are D5 and D7 |
| A valley pixel and the close join (WP95) | What WP94 has | WP94 itself. Submitted primitive, detail and wind records for one instance, with pinned selection (`VEGETATION`). Sun depth, caster identity and coverage tied to the main submission (`T2-CAPTURE`, `ATMOSPHERE`) | WP94, `VEGETATION` WP22 and held D7 |

Keep all three parked. At release recheck the full producer contracts and add each cross-module
`depends_on` under [track 15](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages).
WP96 uses CREATOR's attribution and CONTENT-LOOP's unique allocation totals, retaining reasons for
missing measurements. A heading alone does not clear a dependency.

## What the story-led 2D game asked for (WP99 to WP102)

19 December 2026. The second game built on the SDK from outside the engine is a story-led 2D platformer, "Last
Light at Gull Point", pinned at `08d8d3124`. Its `ENGINE-FEEDBACK.md` lists twelve gaps. The lead's task
carried the first five with the owner's words of that day:

> be careful to assess each feature request and test to see if it belongs in the Thrum engine. Test this against
> whether it belongs in the game or in the engine, use leading game engines as your reference for how to decide
> and lean on a planner to help you make the call.

Entry 3, light and darkness, is [`RENDER-2D`'s](../RENDER-2D/DESIGN.md#what-the-story-led-game-asked-for), with
its names in [R5](#r5-looks-cameras-the-interface-and-assets). The other four are this module's. Each is put to
the owner's test: engine or game, by what Godot, Unity, Unreal and Bevy do.

| Entry | Asked | Godot 4 | Unity | Unreal | Bevy | The call |
|---|---|---|---|---|---|---|
| 2 | A camera that stops at the level's edges | `Camera2D.limit_*` | Cinemachine's Confiner 2D | By hand in 2D | By hand | **Engine.** The two engines with a 2D camera rig both ship it, and the game's words hold: "every side-scroller needs bounds". This design named `.inside_level()` and `.inside(rect)` on 27 November and no work package built them. WP99 |
| 2 | A dead zone the player moves in without moving the view | `drag_*_margin` | Cinemachine's dead zone | Camera lag on a spring arm | By hand | **Engine.** It is state of the rig between pictures, and the rig is the SDK's. WP99 |
| 2 | A view that leads the way the player runs | By script, through `offset` | Cinemachine's lookahead | By hand | By hand | **Engine.** One of four ships it, so the test is close. It is taken because the rig already owns the follow and its damping, a lead computed outside the rig fights both, and it costs one number on the camera's line. WP99 |
| 2 | A shake on thunder | By script, through `offset` | Cinemachine Impulse | Camera shake classes | By hand | **Engine.** Two of four, and this design already named `camera.shake(amount)`. A shake must sit on top of the rig and inside its bounds, which only the rig can do. What shakes, when and how hard is the game's. WP99 |
| 1 | More than seven sprite sheets, and a report before the game starts | No count: a texture for each image, with batches that break | Sprite Atlas packs sprites into shared pages | No count | No count; `TextureAtlasBuilder` | **Engine.** No leading engine counts a game's images. The limit is the renderer's eight texture slots, which keep its one draw unbroken, so the answer is Unity's: pack. WP100 |
| 4 | A fade between chapters and a flash, over the whole screen | A `ColorRect` on a `CanvasLayer` | A UI `Image` | `StartCameraFade`, or a UMG image | A full-screen UI node | **Engine**, for the fill: all four give a game a rectangle over everything. **Game**, for the fade's timing: three of the four leave it to a tween or a script, and a frame function already reads every clock. This design named `ui.fade(colour, amount)` and no work package built it. WP101 |
| 5 | Backdrop layers that move more slowly than the level | `Parallax2D` | By script | By hand | By hand | **Engine**, by a narrow margin: one of four ships it. It is taken for two reasons. A layer has to be placed from the view the picture is drawn with, after the rig's follow, its bounds and its shake, and a frame function runs before the rig settles (at `83f8e47fb` the play host runs a picture's frame functions and then `camera_for_picture`), so the game's own layers, drawn from the camera's centre, trail the level by a picture. And this design named `scene.backdrop(Backdrop::new(..).parallax(0.3))` on 27 November. Which layers a level has, and their art, are the game's. WP102 |

Entries 6 to 17 of the game's file are weighed in
[what the three demo games asked for](#what-the-three-demo-games-asked-for-wp103-to-wp113).

**The order** is by how much each blocked the game, and by the lead's task: the camera first, then the sheets,
both of which the game called moderate blocks, straight after WP85. The fill and the backdrops, which the
game worked round, follow frame inspection (WP79 and WP80) and WP47, which is part built. All four are 2D, need nothing unfinished, and
change no item of another work package. Each is proved as an outside game meets it: a game made with
`thrum new` outside the checkout, the public API alone, and the book.

### Choices the owner can overturn

The plan file carries the order as its assumption. These are the planner's other readings of the owner's
words, each settled in the section named:

- A camera's dead zone, lead and shake are in world units and seconds. A shake stays inside the camera's
  bounds, and two shakes take the larger, never the sum ([the rig](#the-2d-camera-rig-wp99)).
- A game's sheets share one of a scene's eight slots when they share a sampling kind and a `unit`, so the
  count that is left is of kinds and densities, and `thrum check` reports it
  ([packing](#a-games-sheets-are-packed-wp100)).
- A fade lies under the interface unless it says `.over_interface()`
  ([the fill](#a-fill-over-the-whole-screen-wp101)).
- Backdrop layers sit behind the level only ([backdrops](#backdrop-layers-wp102)).

**Where a builder starts.** WP99: the rig is `crates/thrum/src/frame/camera.rs`. WP100: the SDK's sheet cook
is `crates/thrum-cook/src/sheet/sdk.rs` and the catalog is `tools/thrum-cli/src/catalog.rs`; `RENDER-2D`'s
pass, slots and sheet product stay as they are. WP101: `thrum-ui`'s tree has a fill, and the adapter is
`crates/thrum/src/frame/ui.rs`. WP102 reads the view WP99's rig settles, and takes `.unlit()` from
`RENDER-2D` WP13.

### The 2D camera rig (WP99)

The rig of [section 9](#9-frame-functions-looks-and-the-interface) gains four things. Each is a word on the
camera's line in the scene, and a number a frame function changes through `Screen<Camera2d>`.

| A game writes | The rig does |
|---|---|
| `.inside_level()`, or `.inside(rect)` | No picture shows anything outside the rectangle: the level's bounds, as `Level2d::bounds()` gives them, or the one named. Where the rectangle is narrower than the view on an axis, the view is centred on it on that axis. A scene with no level that says `.inside_level()` is refused at startup by name |
| `.dead_zone(width, height)` | A rectangle of the world, centred in the view. While the followed point is inside it the view does not move for it. When the point leaves, the view moves so the point stays on the rectangle's edge |
| `.look_ahead(seconds)` | The view leads the followed entity by where it will be in that time at the velocity this picture shows, so a figure running right sees more of what is to its right. The lead eases in and out with the rig's damping, and returns to nothing when the entity stops |
| `camera.shake(amount)` | The view is displaced by up to `amount` world units on each axis, differently in each picture, dying away over the rig's `shake_time`, 0.4 seconds unless the game sets it. A shake asked for while one plays takes the larger of the two and starts its time again; shakes do not add |

- **One order, in every picture.** The followed point as this picture shows it, between ticks and predicted;
  the lead; the dead zone; the damping; an ease, if one is playing; [the offset and the zoom](#zoom-and-an-offset-on-the-2d-rig-wp994);
  the bounds; then the shake, held inside the bounds. So bounds are never broken by a lead, a zoom or a
  shake, and at a level's corner a shake moves only the way it can.
- **A shake is on top of the rig and never changes it.** When it ends, the view is where it would have been
  with no shake. It plays on this screen's clock, in a pattern that depends only on that clock, so a replayed
  capture shakes the same way. It moves the world's picture and not the interface.
- **A cut is a cut.** After `at.teleport(point)` or `camera.cut()` the view is at its followed point, inside
  its bounds, with no lead carried over.
- **Everything is this screen's.** Two players of one match have two rigs. A rule still cannot read a camera,
  the world's digest does not depend on one, and `Camera2d::exactly` still shows its rectangle and no more.
- **Reading it back.** `camera.view()` is the rectangle the last picture showed, which the reference already
  named and a backdrop or a culling frame function needs. The test screen answers it. Read inside a frame
  function it is this picture's rectangle before any shake, since
  [the rig settles before frame functions run](#a-camera-that-follows-in-every-picture-wp103).
- `rig().bounds`, `rig().dead_zone`, `rig().look_ahead`, `rig().shake_time`, `rig().zoom` and `rig().offset` are the rig's numbers, changed
  as `rig().damping` is: a new room sets new bounds and the rig goes on working.

The amounts are world units and seconds, as `Camera2d::fit(24.0, 18.0)` and `.damping(seconds(0.15))` are,
where Godot and Cinemachine use fractions of the screen: a game's rules and levels are in world units, and a
dead zone that is a fraction of the screen changes size with the window on a `fit` camera.

How hard a shake is, and whether a player may turn shakes down, are the game's: it scales `amount` by a
setting of its own. The 3D rig's shake is [`SPLIT-SCREEN` WP5's](#the-work-packages), with the same call.

The `platformer` template says `.inside_level()`, so a game made from it never shows the void the story game
found at "the left edge of the level".

### A game's sheets are packed (WP100)

A sheet, to a game maker, stays what [it was](#sprites-clips-and-tiles-from-source-images): an image and a
file beside it. What changes is what the cook makes of them. It made one sheet product for each sheet, each
product takes one of [the renderer's eight slots](../RENDER-2D/DESIGN.md#5-one-pass-one-draw), and the SDK's
own sheet takes one, so a game's eighth sheet stopped it at startup with "sprite sheet 'words' exceeds the 8
sheet slots", and `thrum check` had said nothing.

- **The cook packs.** All of a game's sheets of one sampling kind and one `unit` are cooked into one product:
  their frames packed together into its pages, each frame with its own grid cell, origin, gutter and tile
  mark, exactly as a sheet cooked alone gives them. `RENDER-2D`'s source form already holds many images with
  a grid each, so the product, the pass and its slots do not change. Sheets differ in kind or `unit` only
  where a game mixes pixel art with painted art, or art drawn at two densities, so most games fill one or
  two slots however many sheets they have.
- **Nothing a game writes changes.** A sheet keeps its name, its folder and its catalog module, and
  `art::hero::RUN` is the constant it was. A frame's name inside a product is its sheet's name and its own.
- **A product that grows past the cooker's size limit is split** into two of the same kind and `unit`, and
  each takes a slot.
- **The count is reported before the game runs.** `thrum check`, and `thrum run`, `thrum shot` and
  `thrum export` before they launch anything, count the products a game's sheets need against the slots a
  scene has. Over the count, one message names each group with its kind, its `unit` and its sheets, and says
  which sheets to give one `unit` to bring it under. Within it, `thrum check` says how many of the slots
  the game's sheets fill, in each of its message formats.
- **A saved image recooks its group.** The save is still shown in the running game in one frame, with the
  catalog unchanged. The cook's time for that save is recorded with the group's size. If a real game's
  save-to-see time grows with its art, keeping each sheet's packed frames between cooks is designed here
  before anyone builds it.

The engine's own limit and its message stay, for a program written on the engine's kit.

### A fill over the whole screen (WP101)

`ui.fade(colour, amount)` draws one colour over the whole output at an opacity from 0 to 1, which the SDK
clamps. It is [GAME-UI](../GAME-UI/DESIGN.md#interfaces)'s fill, placed by the SDK's adapter.

- **Whole means whole:** the world's picture, the bars beside an `exactly` camera and the safe-area margins,
  at every window size and density.
- **Under the interface, unless it says otherwise.** A fade lies over the world and under every control,
  however the frame functions that describe them are ordered, so a chapter's title shows over a black
  screen. `.over_interface()` puts it over the controls too, for a fade of everything.
- **It takes no input.** A press passes through a fade to the control or the game beneath. A screen that
  must hold input is a modal.
- **It lasts one picture,** as everything a frame function describes does. A fade over time is a frame
  function that reads a clock and sets the amount: `ui.fade(Color::BLACK, frame.fraction(&leaving))`. A
  flash is the same with white and an amount that falls. An amount of 0 draws nothing and costs nothing.
- **It blends as the interface does,** in linear light, with white at SDR white. It is not lit by
  [a lit scene](../RENDER-2D/DESIGN.md#10-light-and-darkness) and not shaded by the scene's shader.
- The test screen answers a picture's fades with their colour, amount and place.

If `thrum-ui`'s tree cannot give a fill the whole output, margins included, the builder adds that to the
fill under [ruling 21 of track 8](../ARCHITECTURE.md#seam-rulings-for-track-8), as an addition.

A colour grade over the whole picture is [not planned](../RENDER-2D/DESIGN.md#what-the-story-led-game-asked-for).

### Backdrop layers (WP102)

`scene.backdrop(Backdrop::new(art::sky::DUSK).parallax(0.1))` adds one layer behind the level. A scene says
it once for each layer, from the farthest to the nearest.

| A game writes | The layer |
|---|---|
| `Backdrop::new(sprite)` | Is one frame of a sheet, drawn behind every sprite layer of the world, over the background colour, in the order the scene lists its layers |
| `.parallax(f)`, or `.parallax_xy(x, y)` | Moves across the screen at that fraction of the level's speed: at 0 it is fixed to the screen, at 1 it moves with the level. Without the call a layer is fixed to the screen |
| `.at(point)` | Has its pivot at that world place when the view is centred on the world's origin |
| `.repeat_x()`, `.repeat_y()` | Is repeated on that axis to cover the view, however wide the window, with joins that show no seam |
| `.scale(s)`, `.tint(colour)`, `.unlit()` | As a drawn sprite takes them |

- **A layer is placed from the picture's own view:** its place is its `at` plus the view's centre times one
  minus its parallax, with the centre the picture is drawn with, after the rig's follow, bounds and shake.
  So a layer at parallax 1 stays on the level's tiles to within half an output pixel in every picture, and
  no layer trails the level by a picture while the camera eases or shakes.
- **It is this screen's.** `Screen<Backdrops>` lets a frame function change a layer's tint and offset and
  hide it, for a dusk that deepens. No rule reads a backdrop and the world's digest does not depend on one.
- **It is drawn as sprites are,** as frame rows of the one sprite draw, so it needs nothing new of
  `RENDER-2D`. A repeating layer's frame is cooked as a tile frame, which is how adjacent copies share their
  edge. In a lit scene a layer is lit unless it says `.unlit()`.
- A layer scales with the view as the level does. The test screen answers each layer's place in a picture.

Layers in front of the level, a layer that scrolls by itself, and a change of scale with depth are not
built: the game asked for "a far sky, a headland and the village moving more slowly than the playfield".

## What the three demo games asked for (WP103 to WP113)

20 December 2026. Three games were built on the SDK from outside the engine, all pinned at `08d8d3124`: the
story-led platformer "Last Light at Gull Point" (S below), the systems game "Waterbearer" (W) and the swarm
game "Emberline" (E). [The first batch](#what-the-story-led-2d-game-asked-for-wp99-to-wp102) answered S1 to
S5. This is the rest, under the same words of the owner: decide engine or game by what Godot, Unity, Unreal
and Bevy do. S, W and E numbers are the entries of each game's `ENGINE-FEEDBACK.md`: S2's addendum and S6 to
S17, W1 to W11, and E1 to E14. E15 to E17 of the swarm game's file came later and are
[weighed below](#what-the-swarm-game-asked-next-wp114-to-wp116).

### Bugs: the engine does not do what this design says

No engine-or-game question arises. Each is fixed first.

| Entries | What happens | Fixed in |
|---|---|---|
| S2 addendum, W3, E12 | A camera that follows does not follow in every kind of picture. The headless test screen never settles the rig, so `centre()` and `drawn_sprites` stay where the scene started. A trace's picture skips the follow, so the camera sits at the origin. A frame function reads the last picture's centre | WP103 |
| S17, W11, E12 | `thrum trace` gives up on a recording's later ticks with `T0902 the game did not answer trace_prepare`: the tool waits a fixed 15 seconds for a replay whose length grows with the tick. A recording a test wrote after `go_to` does not replay (`T0401 digest mismatch at committed tick 1`). Two traces at once fail on the cook store's lock | WP104 |
| S13 | Once a test has used `game.screen()`, `steer`, `hold` and `press` do nothing, with no error | WP105 |
| E10 | A `Music` record with no `loop_from` loops, where [the book](../../sdk/sound.md) says it plays once | WP105 |
| S14 | `thrum shot target/shot.png` fails where the folder is missing, and its error names no path | WP105 |

### Engine or game

| Entries | Asked | Godot 4 | Unity | Unreal | Bevy | The call |
|---|---|---|---|---|---|---|
| S12, W2, E1 | A rule's `Num` and `Vec2` as floats in a frame function | One float type | One float type | One float type | One float type; fixed-point crates give `to_num` | **Engine.** [Section 8](#8-numbers) named `.f32()` on 27 November and nothing built it, so all three games wrote `(n * 4096).to_i32() as f32 / 4096.0`. WP106 |
| W9 | `-=` and `*=` on vectors, `powi` | Yes | Yes | Yes | Yes | **Engine.** WP106. `exp` and `powf` are **not planned**: the profile has no exactly rounded form of them, and one falloff curve is a table or a polynomial in the game |
| W5 | A colour written as an art tool gives it | `Color("#efe6d2")`, `Color8` | `Color32`, `ColorUtility` | `FColor::FromHex` | `Color::srgb`, `Srgba::hex` | **Engine.** `Color::rgb` takes linear values and said only "straight RGBA components". WP106 |
| W3, E3 | Zoom and an offset on a following camera | `zoom`, `offset` | Orthographic size, tracked object offset | `OrthoWidth`, socket offset | The projection's `scale` | **Engine.** All four. Added to WP99 as WP99.4. E3's shake and W3's lead are WP99 already |
| E9 | A tile level that costs what the view shows, with a budget of its own | `TileMapLayer`, drawn by quadrant | Tilemap Renderer, chunk mode | Paper2D tile maps | Not shipped; `bevy_ecs_tilemap` draws chunks | **Engine.** Every tile renderer in use costs a picture its visible cells. [WP56](#a-level-draws-every-tile-it-has-within-a-limit-the-scene-sets-wp56) is rewritten to that and moved up |
| S7, W9, E7 | `Phase` in a frame function | Any script reads any state | The same | The same | `State<S>` in any system | **Engine.** [R4](#r4-what-a-frame-function-may-take) lists `Phase<P>` and it does not compile. WP107 |
| S7, E11 | More than six parameters, in a bundle | — | — | — | `#[derive(SystemParam)]` | **Engine.** [Section 9](#9-frame-functions-looks-and-the-interface) says a struct of frame parameters is one. WP107, with an error that names the limit |
| E5 | Which player this screen is | `multiplayer.get_unique_id()` | `NetworkManager.LocalClient` | `GetFirstLocalPlayerController` | A marker component, by hand | **Engine.** R4 names `Me`, and only the test harness has it. WP107 |
| S8, W4 | Helper modules for rules, and the art catalog in a rule | Any script preloads another | Any assembly | Any module | Any module | **A docs fix and a clearer refusal, not new engine work.** [Section 1](#1-a-game-one-crate-one-package-one-value) already makes the rules module `src/rules.rs` or `src/rules/` and everything under it, checked beside the catalog. The book says only `src/rules.rs`, so both games put helpers outside it. Code outside the module stays out of a rule's reach: the check holds what a rule calls to the profile, which is what makes one recording give one result on every device, and no leading engine promises that. WP108 |
| S10 | A frame and a clip of one name in a sheet | Separate namespaces | Separate | Separate | — | **The refusal stays**: a sheet's catalog module has one constant for a name, with the kind in its type. The message must say what to rename, and `thrum check` must say it first. WP108 |
| E14 | Write the asset catalog without starting the game | `--import` | A batch-mode reimport | The cook commandlet | — | **Engine.** `thrum cook`. `thrum check` stays read-only. WP108 |
| S17, W11 | Pictures at many ticks from one replay | Movie Maker mode writes every frame | Recorder, at an interval | Movie Render Queue; replays scrub | — | **Engine.** WP109 |
| E12 | Seek a recording from a kept snapshot | — | — | Replays hold checkpoints | — | **Not planned.** A recording stays its inputs, so it stays small and portable (D1). With WP104 a replay runs as a test's does, and WP109 takes every picture from one replay. If WP104's record shows a replay much slower than the test that made it, a planner returns to this |
| W11 | A recording that a rules edit makes unreadable | — | — | Replays are tied to a build | — | **By design.** A replay reproduces digests only under the rules it was made with. `play_recording` in a test applies the inputs under new rules where they still fit ([section 13](#13-tests-without-a-window-recordings-and-pictures)). WP104 makes the error and the book say so |
| W11 | `thrum run --offscreen --replay` | | | | | **Not built.** `thrum trace` is the one way to a recording's pictures, and WP109 gives it many |
| W10 | A ninth sheet found only by a replay | | | | | Answered by [WP100](#a-games-sheets-are-packed-wp100): the count is reported by `thrum check` |
| E8 | A sheet whose frames differ in size | `AtlasTexture` regions | The Sprite Editor's free slices | Extracted sprites | Atlas layouts from rectangles | **Engine, and not planned now.** The game wanted it to save sheet slots. With WP100 a sheet for each size costs no slot. It waits for a game that still asks |
| W8 | The pointer's place in the world, for aiming | `get_global_mouse_position()` | `Camera.ScreenToWorldPoint` | `DeprojectScreenPositionToWorld` | `Camera::viewport_to_world_2d` | **Engine** for the conversion on the screen, which R4 names as `camera.world_point(&pointer)`. **Game** for what carries it to a rule: a `Heading`, a `Stick` or a command, which the wire already has. No new kind of action. WP110 |
| S11 | Shift, digits and punctuation as keys | Every key | Every key | Every key | `KeyCode` | **Engine.** WP110 |
| S9 | An enum in a content record | Exported enums | Serialised enums | `UENUM` in data assets | Reflected enums | **Engine.** WP111 |
| E13 | Several players on one machine and one screen | Input by device, by hand | `PlayerInputManager` | Local players | Gamepads as entities | **Engine.** All four give each device to a player. WP112 tries the calls and WP113 builds them. [`SPLIT-SCREEN`](../SPLIT-SCREEN/DESIGN.md#local-input-and-sound-wp2-and-wp3) WP2 plans the same binding of a pad to a player for two views, behind the showcase; the planner who gives WP113 its items settles the two as one |
| W1 | 2D rigid bodies with contact events | `RigidBody2D` | `Rigidbody2D` | Chaos, held to a plane | Not shipped; `avian2d`, `bevy_rapier2d` | **Engine.** Three of the four ship it, and Bevy's games take one of two crates. In the first release by the owner's decision of 20 December 2026 (O14, "Yes, build them"), which lifted O4 for 2D: [`SIM-2D`](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13) WP10 to WP13 |
| S6, W6, E2 | Interface text with a style, images and the game's fonts; text in the world | `Label`, themes, `FontFile`, `TextureRect` | TextMeshPro, UI Toolkit | UMG | `Text`, `TextFont`, `ImageNode`, `Text2d` | **Engine.** [`GAME-UI`](../GAME-UI/DESIGN.md#what-the-three-demo-games-asked-for-wp7-to-wp9) WP7 to WP9 |
| S15, S16, W7 | Rectangles, lines and circles; particle effects | `draw_rect`, `Line2D`, `GPUParticles2D` | `LineRenderer`, Particle System | Canvas draws, Niagara | `Mesh2d`; not shipped, `bevy_hanabi` | **Engine.** [`RENDER-2D`](../RENDER-2D/DESIGN.md#what-the-three-demo-games-asked-for-wp16-and-wp17) WP16 and WP17 |

E4's lights and additive sprites are [`RENDER-2D`](../RENDER-2D/DESIGN.md#10-light-and-darkness) WP12 and
WP13, and E8's sheet count is WP100.

### The order

Bugs first, then what every game met on its first day, then the high ones. In this module: WP103, WP104 and
WP105 (bugs), WP106 (numbers and colours, which all three games worked round in every frame function), then
WP99 and WP100 as the first batch placed them, then WP56 (tiles, which the swarm game called high). WP107 to
WP111 follow WP102, and WP112 and WP113 follow them. Text, shapes, particles and bodies are built in their
own modules at the same time, under [seam rulings](../ARCHITECTURE.md#the-second-batch-from-all-three-games),
so this module's queue does not hold them back. The plan file carries the order as an assumption.

Each is proved as an outside game meets it: a game made with `thrum new` outside the checkout, the public
API alone, and the book.

### What the owner can overturn in the second batch

The plan file carries the order as its assumption. These are the planner's other readings:

- A game's helper modules go under `src/rules/` and stay held to the rules check
  ([shared code](#shared-code-and-a-tool-that-says-what-is-wrong-wp108)).
- `exp` and `powf` on `Num`, recordings with checkpoints, sheets with frames of mixed sizes, a replay under
  `thrum run` and a world-point action are not planned ([the calls](#engine-or-game)).
- A machine seats up to four local players on one screen, outside an online match, and WP113 gets its
  items after WP112's trial ([local seats](#several-players-on-one-machine-wp112-and-wp113)).
- WP56 refuses a level over its scene's declared tile limit, and tile storage does not grow
  ([tiles](#a-level-draws-every-tile-it-has-within-a-limit-the-scene-sets-wp56)).

**Where a builder starts.** WP103 to WP105 are bugs. WP103: the follow is `camera_for_picture` in
`crates/thrum/src/game/play/hosted/camera.rs`. WP104: the tool's wait is `DEADLINE` in
`tools/thrum-cli/src/mcp.rs`. WP56: no file of `thrum-render` changes. WP109 uses WP104.3's outside game and
its recording. WP112 proves call shape only and writes its friction in the log, for a planner. WP117: the
settle is `settle` in `crates/thrum/src/game/camera.rs`, where `930c39fd6` lands the rig in every picture
with no screen time (`dt <= 0.0`), the trace's picture after its tick among them. Reversing that commit is
not the fix: it is also what lands a shot's picture and a paused session's, which only the outside game of
WP103.2 proves. WP117.2's record script starts from WP103's,
`.orchestrate/evidence/GAME-SDK/WP103/outside_game.py`.

### A camera that follows, in every picture (WP103)

At `bfb98d0f3` the follow is settled by `camera_for_picture`, which the window's draw and the trace's draw
call and the headless test screen never does. A trace's picture is frozen and skips it. And the play host runs
a picture's frame functions before it.

- **One settle, for every kind of picture.** The test screen's picture, a window's, `thrum shot`'s, an MCP
  picture and both pictures of a trace settle the rig by the same step, from the world as that picture
  shows it.
- **The rig settles before the scene's frame functions run.** So `centre()`, and [`view()`](#the-2d-camera-rig-wp99)
  once WP99 builds it, read in a frame function are this picture's, before any shake. A frame function that
  moves the camera itself (`centered_on`, `ease_to`, `rig().follow`, a rig number) changes the picture that
  made the call, as now. Read by a test after a picture, both are what that picture showed.
- **The first picture is on its target.** The first picture of a scene, the first after the followed thing
  changes, and a picture with no picture before it in its run (a shot, an MCP picture after paused steps, a
  trace's of a recording that holds no picture) are at the followed point with no ease from where the scene's
  camera started.
- **A trace of a recording that holds pictures keeps the camera they left (WP117).** Such a recording has a
  screen clock of its own. The trace replays its pictures as they were drawn, each with its recorded screen
  time, so the rig stands where the run's last picture left it. The picture the trace itself takes after the
  tick has no screen time since that one, so the rig does not ease in it: what the report says moved on
  screen is what the tick moved, as [WP91](#tracing-one-input-through-a-replay-wp91-and-wp92) reports it.
  A cut is still a cut: a teleport of the tick, or a followed character it replaced, lands the rig in that
  picture. A recording with no picture of its own, such as a windowless test's, has no rig to keep, and both
  of the trace's pictures are on the followed point, as the bullet above says.
- Nothing of the world changes: a rule still cannot read a camera and the digest does not depend on one.
- [Backdrop layers](#backdrop-layers-wp102) are still placed by the engine. A frame function now reads
  this picture's view, but before its shake, and a layer must be placed after it.

### A whole game's recording replays and traces (WP104)

- **The tool waits on progress, never on a fixed time.** While it replays to the tick asked for, the game
  reports the tick it has reached. The tool gives up only when no tick has been committed for its silence
  deadline, and then says the tick reached and the tick asked for. A long recording is not a failure.
- **The replay before the tick encodes no picture.** It runs the recorded screen events, which screen state
  needs, and submits nothing until the pictures asked for. WP104 records its ticks a second beside
  `play_recording`'s on the same file. That is a record and not a pass condition.
- **A recording a test writes always replays.** A change a test makes between ticks (`go_to`,
  `go_to_phase`, `spawn`, `despawn`, `set`, `set_resource`, `restore`, and a `run` that changed the world)
  starts the recording again from the world as the change left it, as it already starts the history `rewind`
  reaches. The recording then holds that world's image in place of its seed and first scene, which is how
  [a recording begun at a code reload](#13-tests-without-a-window-recordings-and-pictures) starts, and its
  first tick is the tick of the change. A trace of an earlier tick is refused with the recording's first
  tick. So a test may `go_to` a late scene and record from there, which is the `--scene` W11 asked of
  `thrum trace`.
- **A second trace waits for the cook store.** A tool that finds the store locked by a live process waits
  for it and says so on one line. It takes the lock from a process that is gone.
- **A recording made under other rules says so**: the refusal names both rule-set identities and says to
  record again, or to replay the inputs under the new rules with `play_recording` in a test.

### Three traps (WP105)

- **A test's controls and its screen's keys are two devices of one player.** `hold`, `press` and `steer` on
  a `TestGame` act whether or not the test has used `game.screen()`, and combine with keys pressed on the
  screen by the rule the sampler already has for a keyboard and a pad bound to one action.
- **A track with no `loop_from` plays once**, as the book says, and is then silent. `loop_from: 0.0` loops
  the whole track. The cooker's record for a game's music is `thrum-cook`'s, in
  [`AUDIO`'s](../AUDIO/DESIGN.md) files: WP105 changes that one default under
  [the track's ruling](../ARCHITECTURE.md#the-second-batch-from-all-three-games), and gives `loop_from` to
  every template and kit track that is meant to loop.
- **`thrum shot <path>` writes at that path under the folder the command was run from**, making the folders
  it needs. A path it cannot write fails with the absolute path and the system's reason.

### Numbers and colours on the screen (WP106)

- `Num::f32()` is the float the `Num` holds. `Vec2::f32()` is `[f32; 2]` and `Vec3::f32()` is `[f32; 3]`,
  the forms the frame calls take and `centre()` returns. `Vec2f` stays a name nothing builds yet.
- **They are the screen's.** [The rules check](#8-numbers) refuses `.f32()` in a rule by line, as it refuses
  any float there.
- `Vec2` and `Vec3` take `-=`, `*=` and `/=`. `Num::powi(n)` is repeated multiplication in one fixed order,
  each product rounded once, so it gives the same bits on every device.
- `Color::rgb` takes linear values, and its documentation says so. `Color::srgb(r, g, b)` and
  `Color::hex(0xefe6d2)` take what an art tool shows. All three are `const`. The book's first colour is
  written with `hex`.

### Zoom and an offset on the 2D rig (WP99.4)

Two more words on [the rig](#the-2d-camera-rig-wp99), each a number a frame function changes through
`rig()`.

| A game writes | The rig does |
|---|---|
| `.zoom(z)` | Shows the camera's rectangle divided by `z` on each axis about the same centre: at 2 everything is drawn twice as large. It is taken as set, with no ease, so a game that zooms with speed smooths the number itself. A value outside 0.01 to 100, or not finite, takes the nearest end |
| `.offset(x, y)` | Centres the view that far, in world units, from where the follow, the lead, the dead zone and the damping put it |

In the rig's one order the offset and the zoom come after the ease and before the bounds, so a zoomed or
offset view still lies inside its bounds, and the shake is still last.

### A frame function's parameters (WP107)

- `Phase<P>` is read in a frame function as a rule reads it, as of the newer tick of the pair.
- A `#[derive(Params)]` struct of frame parameters is one parameter. A function takes six, each of which
  may be a bundle, and a bundle may hold another. A bundle that holds a rule's parameter (`ResMut`,
  `Entities`) is a compile error in a frame function that names the field's type.
- `Me` gives `player()` and `character()`: the player this screen is, on a machine alone, in a match and
  in `screen_of(player)`.
- A function of seven parameters fails with an error that says a frame function, or a rule, takes at most
  six and names `Params`. Until now it read as a wrong parameter type.

### Shared code, and a tool that says what is wrong (WP108)

- **Shared code goes under `src/rules/`.** A module there (`src/rules/sky.rs`, declared in `src/rules.rs`)
  is rule code, held to the profile, and a frame function uses it as `crate::rules::sky`. A rule names art
  by the catalog, `crate::art::fx::DISC`. The book's rules chapter says both and why.
- **`thrum check` reports a rule's import from outside the rules module** as one finding with a code, the
  file and line and "move it under `src/rules/`", and `thrum run` and `thrum shot` stop on the same finding
  before they cook or launch. It was a compiler error that showed first in `thrum shot`.
- **A frame and a clip of one name**: one finding from `thrum check` that names the sheet's file, the name
  and both uses, and says to rename one.
- **`thrum cook`** cooks a game's assets and writes `src/art.rs`, and starts nothing. `T0612` names it.
  Run twice, the second changes no file.

### One replay, many pictures (WP109)

`thrum trace <recording> --pictures <dir> --ticks 600,1800,3000`, or `--every 600`, replays once and writes
one picture for each tick named, at that tick with nothing between ticks, and an index of tick, scene, file
and submission. It gives no report of an input: that is `--tick`, which stays as it is and is refused beside
`--ticks`. A tick past the recording's end is named, and the pictures before it are still written.
`thrum mcp` has the same as `trace_pictures`. Each picture is the one `--tick` gives for that tick.

### More keys, and the pointer in the world (WP110)

- **Keys.** `Key` gains `Shift`, `Control` and `Alt` (either side), `Digit0` to `Digit9`, `Minus`, `Equal`,
  `BracketLeft`, `BracketRight`, `Backslash`, `Semicolon`, `Quote`, `Comma`, `Period`, `Slash`, `Backquote`,
  `Backspace`, `Delete`, `Insert`, `Home`, `End`, `PageUp`, `PageDown` and `CapsLock`. A key is a place on
  the keyboard, as Godot's physical keys and the web's `code` are, so WASD is the same four keys on every
  layout. A browser's and the system's own shortcuts still act, and the book says which to avoid.
  `Key::Shift` was [WP52](#a-binding-is-a-value-the-compiler-checks-wp52)'s example of a key the SDK lacks.
  Its example is now `Key::Hyper`.
- **The pointer in the world.** `camera.world_point(&pointer)` on `Screen<Camera2d>` is the world place
  under the pointer in this picture's view, and `camera.screen_point(world)` is its inverse. A frame
  function carries it to the rules as a `#[sent]` `Heading` or `Stick`, or in a command. The book shows aim
  at the cursor and click to move.

### Enums in content (WP111)

A `#[derive(Data)]` enum is a permitted field of a content record: unit variants written by name, and
variants that hold permitted fields. A misspelt variant fails the content check with the file, the line,
the field and the nearest variant. A variant's name is part of the rule-set identity.

### Several players on one machine (WP112 and WP113)

What is proposed, for WP112 to try in two small programs before anything is built:

- **A machine may seat several players.** A game says how many (`.local_players(1..=4)`). A device that
  holds no seat takes the lowest free one when its player presses its join button: the keyboard and
  pointer are one device, and each pad is one. The world sees `PlayerJoined`, as for any join.
- **Each seat samples its own device**, at the tick boundary, into that player's own action maps. A pad
  that goes is its seat away for the grace, and the seat is taken back by a press of join.
- **One screen.** `Me` is the screen's first local player, who owns its pause and menus. `LocalPlayers`
  lists the seats on this machine, and a frame function reads another seat's map and answers another
  seat's offer by naming the player. How the camera frames them is the game's: it sets the centre and the
  zoom.
- A view for each player is [`SPLIT-SCREEN`'s](../SPLIT-SCREEN/DESIGN.md). Several seats of one machine
  inside an online match are not built.

WP113 gets its items from a planner once WP112's friction is in the log.

## What the swarm game asked next (WP114 to WP116)

20 December 2026. The swarm game "Emberline", still pinned at `08d8d3124`, added E15 to E17 to its
`ENGINE-FEEDBACK.md` after [the second batch](#what-the-three-demo-games-asked-for-wp103-to-wp113) was
planned. They are weighed here under the same words of the owner: decide engine or game by what Godot,
Unity, Unreal and Bevy do.

### Engine or game, for E15 to E17

| Entry | Asked | Godot 4 | Unity | Unreal | Bevy | The call |
|---|---|---|---|---|---|---|
| E16 | A match stays paused while every friend picks a gift card, and plays on when the last has picked. Met: the match stood still for good | `SceneTree.paused` is one flag on one machine and is not sent to peers; a game counts who is choosing | `Time.timeScale` is local, and Netcode has no pause; the same | `AGameModeBase::SetPause` keeps a list of pausers, each with a delegate that says whether it may be cleared, and the game runs when the list is empty | `Time<Virtual>::pause()` is local, and Bevy ships no networking | **Engine, and a bug.** In three of the four a pause is not shared, so a game that shares one counts its holders itself. In Thrum the pause is world state admitted at a tick ([section 4](#4-scenes-phases-time-and-pause)), and a screen reaches it only through the engine's own request, so only the engine can count. Unreal, the one that shares a pause, keeps the holders. [Section 4](#4-scenes-phases-time-and-pause) already promises "a pause is one thing, alone and in a match", and `.pausing()` did not keep it. WP114 |
| E15 | A picture taken through `thrum mcp` after paused steps shows what a player would see. Met: every `.lasting` sprite and burst of the stepped ticks at once | `--fixed-fps` and Movie Maker mode give each frame a fixed step of time, whatever the wall clock | `Time.captureFramerate` gives each frame the same `deltaTime` | `-UseFixedTimeStep` and `FApp::SetFixedDeltaTime` | `TimeUpdateStrategy::ManualDuration` | **Engine.** All four give a run with no display its frame time from its steps. The screen's clock is the SDK's, and a game cannot move it. [The session with no window](#an-agents-connection) said "no clock" and never said what the screen's clock reads. WP115 |
| E17 | The standard lobby as the game's title screen: a backdrop, title art and music behind *Play alone*, *Host* and *Join* | No lobby is shipped: the first menu is a scene of the game's, with a `Theme` | No lobby screen is shipped: the Lobby and Relay samples are ordinary scenes a game decorates | The front end is a map and UMG widgets of the game's own, as Lyra's is | A state and interface systems of the game's own | **Engine**, for letting the game's description reach the lobby's screen. In all four the first screen is the game's own scene, so dressing it needs nothing. Thrum's standard lobby is the engine's scene (hosting, joining, invite codes and [nine refusals](#hosted-play-and-invite-codes)), and a game that rebuilds all of that from `Session` to put a picture behind a menu pays for the engine's choice. [The smaller entries](#smaller-entries) already gave the call's shape, `fn camp(scene: &mut Scene<Lobby>)`, for after the first release. **Game** for the art, the music and what moves. WP116 |
| E17 | A second description of one scene type is ignored without a word | — | — | — | Adding one plugin twice panics and names it | **A bug.** `Description::scene` keeps every description and a scene is found by its first. Refused when the game starts. WP116 |

### Where the three stand in the queue

Bugs first, as [the second batch](#the-order) placed its own. WP114 stands straight after WP103, which is
being built: the swarm game called E16 high, and it froze a co-op night. WP115 stands after WP105, with the
other traps of the tool, because it misleads an agent that judges a look from a picture. WP116 stands after
WP102, ahead of WP107. No other work package or item changed.

Each is proved as an outside game meets it: a game made with `thrum new` outside the checkout, the public
API alone, and the book.

### What the owner can overturn in the third batch

- `Pause::off()` does not end the hold of a pausing modal on another player's screen, or on one's own.
  Any player who may pause may still end a pause made with `Pause::on()`, as now
  ([pause holds](#a-match-stays-paused-while-any-screen-holds-it-wp114)).
- A player who is away, or has left, no longer holds the pause. The match does not wait out their grace.
- A game describes the lobby's screen and not its world: rules, spawns and resources in a lobby description
  are refused, and stay [after the first release](#smaller-entries)
  ([the dressed lobby](#a-game-dresses-the-standard-lobby-wp116)).
- The screen's clock follows the ticks only where there is no window. A paused game in a window that is
  stepped keeps its display's clock
  ([the clock](#with-no-window-the-screens-clock-is-the-ticks-run-wp115)).

### A match stays paused while any screen holds it (WP114)

At `08d8d3124`, and unchanged at `9e0170448`, the world keeps one `by` for the pause. Read in the code, with
the functions named so a builder finds them:

- A screen sends only a change of its own wish (`apply_screen_interface` in
  `crates/thrum/src/game/screen.rs`).
- The host admits a request only where it differs from the pause as it stands (where
  `crates/thrum/src/game/multiplayer.rs` reads `admitted_pause`). So a second player's request under a pause is dropped, and the
  first modal to close resumes the match under the other player's open cards. A request that follows
  another closely is compared with a pause the earlier one has not yet changed.
- A guest's request that has not been sent is cleared when its match screen is reset
  (`reset_match_screen`), and the screen is not asked again.

The planner did not reproduce the freeze E16 reports, and none of the three alone explains why
`TestGame::unpause` did not end it. **WP114's builder starts by reproducing it**, from the entry's repro in
`/Users/ryannel/Workspace/thrum-demos/swarm-redux` (read it, change nothing there), and writes the cause in
the log. What follows is right whatever the cause, because it is what two screens' modals must mean.

- **The world keeps who holds the pause.** Its pause record holds the switch, with who turned it on, and
  the modal holds: each player whose pausing modal is open, in the order they took hold. The game is
  paused while the switch is on or any player holds. The record is world state as the pause is now:
  digested, rewound, saved and sent to a late joiner.
- **A request says only its sender's own part**: my modal holds, my modal has let go, the switch on, the
  switch off. The host applies each admitted request to the record as it stands, in the order admitted,
  and compares none with whether the game is paused. So two screens' requests cannot undo each other, and
  one that says what the record already says changes nothing.
- **A hold follows its screen's modal.** It stands from the tick that admits the modal's opening to the
  tick that admits its closing. A screen compares what its picture shows with the world's record of its
  own player's hold and asks again while they differ, so a request lost to a reset or a reconnect is made
  good. How often it asks is the builder's.
- **A hold ends without its screen** when its player leaves, is away or is replaced by a bot, and when a
  scene request lands, which ends the switch and every hold as it ends the pause now. A modal still open
  in the new scene, or on the screen of a player who comes back, holds again.
- **The switch is what `Pause` works**: `on()`, `off()` and `toggle()` in a frame function,
  `TestGame::pause()` and `unpause()`, and the dev link's pause and resume. Any player who may pause may
  turn it off, as now. Turning it off lets no modal go: the game stays paused until the last pausing modal
  closes. This is Unreal's list of pausers, where each says whether it may be cleared. The dev link's step
  runs its ticks whatever holds the pause, as now.
- `Pause::is_on()` is true while the game is paused. `Pause::by()` is who turned the switch on, or else the
  player whose modal has held longest, so a player who has picked can be shown who the match waits for.
- **Who may** is unchanged: `Pausing::Nobody`, `Host` or `Anyone` in a match, and always alone. A pausing
  modal on the screen of a player who may not pause holds nothing.
- **A modal shown because the game is paused must not say `.pausing()`**: it would hold the pause it
  shows, on every screen. A pause menu keeps whether it is open in a `Screen<bool>`, as
  [the book's](../../sdk/interface.md) does, or shows an ordinary modal while `pause.is_on()`. The book
  says so.
- **Older recordings and saves keep their meaning.** One made before this change holds one pause with one
  player: it is read as the switch, turned on by that player. Its recording replays to the digests it
  holds, so a record with no modal hold digests as the old record did.
- **A build from before this change does not play with one after.** What a pause request means on the
  wire changes, so the identity that already refuses two different builds at the join differs between them.
- No rule reads a hold, and nothing else of [section 4](#4-scenes-phases-time-and-pause) changes: what a
  paused tick admits, the two counts and a save under a pause are as they are.

### With no window, the screen's clock is the ticks run (WP115)

At `08d8d3124` a picture's time is the display's time since the picture before it. The session with no
window has no display, so its screen's clock stood still however many ticks were stepped. Everything the
SDK plays out on that clock stood with it: a sprite, a light or a shape drawn `.lasting(..)`, a burst, a
flash, a clip `play` started, a shake. Each burst of 600 stepped ticks was still in the picture, and
`Frame::dt()` read zero.

- **Each tick the session runs moves the screen's clock on by one tick's length**, whether a step ran it,
  `picture`'s `step`, or a resume. The scene's frame functions run once for that tick with that `dt()`, as
  on a display that shows every tick, and no picture is submitted for them
  ([a replay before its tick](#a-whole-games-recording-replays-and-traces-wp104) runs the screen the same
  way).
- **So a picture shows what a player watching would see at that tick.** A thing drawn `.lasting(d)` is in
  the pictures of the `d` of stepped time after it is first drawn, and in none after.
- **While the session stands, nothing on the screen moves.** A picture asked for with no tick run since
  the last has a `dt()` of zero, and the two are equal pixel for pixel.
- This is the run `thrum shot` starts, so a shot of a later tick is drawn by the same rule.
- A session with a window keeps its display's clock, and a step there is as it was. Nothing of the world
  changes: a rule cannot read the screen's clock and no digest depends on it.
- [The agent's chapter](../../sdk/agent.md) says how the screen's clock moves with no window.

### A game dresses the standard lobby (WP116)

At `08d8d3124` `Game::lobby` registers its own description of `Scene<Lobby>`. A game's description of the
same type is kept and never found, so the game built, `thrum check` passed, and the lobby showed nothing of
the game's.

- **A game describes the lobby's screen, and the standard lobby keeps the lobby's work.** With
  `.lobby(Lobby::standard()..)`, one `Game::scene(title)` with `fn title(scene: &mut Scene<Lobby>)` is
  merged into the standard description. It may hold the lines that describe a screen and touch no world
  state: `camera`, `background`, `music`, `shader` and `each_frame` as built today, `backdrop`
  ([WP102](#backdrop-layers-wp102)) and `lighting` (`RENDER-2D` WP13), which are built before WP116, and
  any line of that kind built later. They hold on every machine's screen whenever the lobby is the scene,
  on entering it first and on `scenes.go_to(Lobby)`.
- **The game's frame functions run after the standard screen's**, in the order written. The standard
  screen keeps the centre of the interface. The game draws the world's picture behind it with `Draw2d`, sets
  `Screen<Music>`, and uses the interface's other places.
- **`Lobby::standard().title(text)`** is the heading the standard screen shows where it said "Lobby", in
  each of its four states: before a session, joining, in a match and closed with a reason. `.title("")`
  shows no heading, for a game whose title is art.
- **A line that describes the world or its input is refused when the game starts**: `rules`, `on_enter`,
  `on_exit`, a `players()` line's `spawn` or `control`, `resource`, `phases` or `phase`, `accepts`,
  `deals`, `space2d`, `tiles` and `input_context`, and any line of that kind built later. One message
  with a code names the line, says the standard lobby keeps the lobby's world, and says a game that needs
  more builds its lobby from `Session`. [Rules in the lobby](#smaller-entries) stay after the first
  release.
- **A second description of one scene type is refused when the game starts**, with one message that has a
  code and names the type. That holds for every scene type, and for a second description of the lobby
  beside the game's first. `thrum check` reports both refusals, as it reports every startup check.
- The controls keep their looks: [themes for controls](../GAME-UI/DESIGN.md#what-the-three-demo-games-asked-for-wp7-to-wp9)
  are not built. Nothing of the world changes: a dressed lobby's digest is the plain lobby's.

## Lighting and the camera in the SDK (WP118, a heading)

Added 20 December 2026, from the owner's words in chat that day: "Let's get GI in now and just start fleshing
out and polishing up Thrum ... build in a cohesive design."
[Lighting and the camera, designed as a whole](../../design/decisions/LIGHTING-AND-CAMERA.md) plans the engine
side in `LIGHTING` and `POST-PROCESS`, which prove themselves through the sky kit. What a game written against
this crate says is this module's, and it is not designed yet: WP118 has no items.

The engine side fixes three things the SDK's names must fit:

- **A scene asks.** Bounced light, reflections and the camera's stages are requests fixed when a scene is
  prepared, each off unless asked, as ambient occlusion is.
- **A camera has effects, set each picture.** Focus distance and aperture, shutter angle, bloom, a grade,
  vignette and chromatic aberration are plain values beside the camera, so a frame function blends them. The
  game chooses what is in focus and where a look applies.
- **A player has graphics settings.** Lighting and camera quality are quality settings with presets, which
  change how much is drawn and never the world, so they belong beside a game's local settings and no rule
  reads them.

A planner gives WP118 its calls and items once `LIGHTING` WP1 and `POST-PROCESS` WP1 have landed, with a small
program written against the proposed calls first, as this design did for 3D space. The owner approves the
names, as for every public name of this crate.

## Creative development and 3D physics (WP119 and WP120)

20 December 2026, from [track 15 of the module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics)
and O15 and O16 above. The owner, as the lead gave it: "Ok fold this all into the orchestrator plan". The
proposal is the creative development brief, and
[track 15's coverage table](../ARCHITECTURE.md#where-each-candidate-goes-track-15) gives each of its
labels a module and a work package. This module holds WP119 and WP120; the twenty-seven later 3D starters,
cameras, workflow trials and proving scenes (formerly named here as WP121 to WP147) moved on 22 December
2026 to [`GAME-SDK-3D`](../GAME-SDK-3D/DESIGN.md) (`WP1` to `WP27`).

### The tool's command table (WP119)

`PLAY-REVIEW`, `PLAYTEST`, `BENCHMARKS` and `LIGHT-BAKING` each add commands to `thrum` and tools to
`thrum mcp`. Four builders editing the tool's argument parser, dispatch and tool list would collide on
every landing, and this module owns those files. So the tool's commands and MCP tools come from one
**command table**: each entry has a name, its arguments, its help text, its MCP schema where it has one,
and the function that runs it. `thrum help` and `tools/list` are produced from the table. Each of the four
modules has a folder of the tool's source (`review`, `playtest`, `bench` and `bake`) that gives the table
its list, empty until that module fills it, and the table names the four folders once. A module then adds a
command by editing only its own folder, under [ruling 4 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15).

Cargo and Git find a subcommand the same way: from one list, with a clash of names refused. Nothing an
existing command or MCP tool does changes, and `thrum help` and `tools/list` print what they printed.
A second entry with a taken name is refused when the tool starts.

**For WP119's builder.** It stands ahead of the demo games' requests, because `PLAY-REVIEW` WP1 waits for it
and the owner asked for that workflow "as FAST as possible". `args.rs`, `lib.rs`, `mcp.rs` and
`mcp/schemas.rs` hold today's dispatch and tool list, and `tests/named_commands.rs` holds the commands'
present behaviour, which does not change. The four folders start empty: their modules fill them.

### What Thrum can cook and inspect (WP120)

The brief's C1, from [the vision's sixth step](../VISION.md#creative-development-after-v1): "A finished
model must work without any generator or catalogue service." An agent asks the tool, by a command and by
`thrum mcp`, what the installed cooker takes and makes, and inspects a local file before it cooks it: a
static model, a rig with a clip, a list of instances. The report reads the cooker's own list of sources,
so the two cannot disagree. A format the cooker does not take, and an input a file names that is missing,
are each named with what would be accepted. An inspection changes nothing in the project. It needs no
network, no generator and no other repository. What each device accepts is WP75's, which adds to this
report when it is built.

**For WP120's builder.** `thrum-cook` already knows what it takes (`crates/thrum-cook/src/cooker.rs`), so the
report reads that list and does not keep a second one. WP75's discovery of what each target accepts is not
built yet: this report covers sources and local files, and WP75 adds device limits to it. The fixtures are
small local files in the tool's test folder, and the rig is the clearing's.

### Rigid bodies in 3D, and what they drive

[`DYNAMICS-3D` WP2](../DYNAMICS-3D/DESIGN.md#through-the-sdk-wp2-wp6-and-wp9) tried the 3D rigid-body
calls in two small programs, and `DYNAMICS-3D` WP6 and WP8 build the settled names in
`crates/thrum/src/physics3d.rs` under [ruling 3 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15):
pre-registered `Collider3d` (`sphere`, `capsule`, `cuboid`, `compound(&[ShapePart3d])` up to eight inline
parts, `.offset`, `.turned`, `.on`, `.sensor`), `Body3d` (`dynamic`, `kinematic`, `fixed`, with
`.upright()`, `.lock_rotation()`, `.fast()` and inline `applied_forces()`), `Physics3d` with
`scene.physics3d(..)` and `physics3d::step`, `Contact3d` (reusing `ContactKind`), and `Joint3d` /
`JointBroken` (five joint kinds using signed degrees `Num` for angles and world units `Num` for slider
offsets), reusing `T0241`, `T0250` and `T0251` in `docs/sdk/errors.md`. Every rule of
[rigid bodies in 2D](#rigid-bodies-in-2d) carries over: the SDK keeps no body state of its own, a body
moves its entity's `Transform3d`, a scene that names no step does no body work, and in a match taking
`Body3d` in a control function without `.unpredicted()` is refused (`T0241`). Once `Level3d` lands in
`WP16` (sequenced after `DYNAMICS-3D:WP6`), `Space3d` and `Level3d` reuse `Collider3d` and pass
`Level3d`'s `FixedLevel` and stable `LevelPiece` IDs into `physics3d::step` so `Body3d` meets `Level3d`
fixed collision (`Contact3d { b: None }`) and wakes when `LevelMut3d::remove` removes a supporting piece.
`DEFORMABLES` and `ANIMATION` likewise add their own names to `crates/thrum` in their own work packages
under ruling 3 and change no name the SDK has.

<a id="the-later-work-packages-wp121-to-wp147"></a>

### The later work packages, moved to `GAME-SDK-3D`

Asked whether WP121 to WP147 (3D starters, cameras and the five proving scenes) should go into a second
module or stay in `GAME-SDK`'s queue, the owner answered on 22 December 2026: `"Second module"`. All
twenty-seven now live in [`GAME-SDK-3D`](../GAME-SDK-3D/DESIGN.md#work-package-map-former-game-sdk-wp121-to-wp147)
as `WP1` to `WP27` (its plan). Numbers `WP121` to `WP147` remain retired in
`GAME-SDK` (after `WP148`, the next number here is `WP149`) so earlier log entries never collide.

Because builders in `GAME-SDK` and `GAME-SDK-3D` work concurrently on `crates/thrum`, `tools/thrum-cli`
and `docs/sdk/`, both follow [the ownership table and five collision rules](../GAME-SDK-3D/DESIGN.md#ownership-and-how-builders-in-game-sdk-and-game-sdk-3d-work-at-once)
([seam ruling 9 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15)): `GAME-SDK` owns the core
runtime, 2D/UI/multiplayer, external terrain (`WP57`–`WP96`), first-release 3D foundations (`WP4`, `WP14`,
`WP16`, `WP17`), game-AI base (`WP35`–`WP41`, `WP44`), command table (`WP119`), cooker report (`WP120`) and
whole-book/showcase closing (`WP8`–`WP10`), while `GAME-SDK-3D` adds its capabilities in dedicated
submodules, test files (`mod <topic>;` inserted alphabetically in `tests/it.rs`), template folders and book
chapters, and both regenerate `docs/sdk/llms.txt` and `docs/sdk/llms-full.txt` via
`python3 scripts/sdk_book.py write` immediately before `./dev check` and after any rebase.

`WP81`, `WP82` and `WP94` to `WP96` stay parked here, with their reasons. [Track 15](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages)
maps the producers for WP94–WP96. WP81 and WP82 retain their own edit and invalidation gates.

<a id="the-unconfirmed-reload-hang-wp148"></a>

## Change-and-see tests stall at launch (WP148)

`thrum-cli::it change_and_see::an_unconfirmed_load_cannot_make_a_revert_look_fresh`
(`tools/thrum-cli/tests/change_and_see.rs`, added in WP92 and last touched in WP104) finishes in 1 to 3.4 s
when it passes, yet intermittently stops the main-branch check `workspace-tests`: at 10 s beside other tests
(`fcf334e3d`, `dc8b7adfd`, `df8b17c77` and `2978451d7`) and again at 30 s when retried alone on a quiet Mac
(`df8b17c77` and `2978451d7`, with 10 to 14 runnable threads on 14 processors), passing in 1.6 s and 3.4 s
on the next attempt of the same commit.

Across those same four `workspace-tests` logs, the stall acts before any load, reload or revert and is shared
by `thrum-cli` tests that never call `start`. In `df8b17c77` and `2978451d7`, 13 `change_and_see` tests stopped
at 10 s in the side-by-side pass, including `check_refuses_invalid_shader_before_any_game_compile`,
`arbitrary_root_expansion_is_checked_for_a_second_rules_module` and
`graph_is_reused_across_game_saves_and_revalidated_on_cargo_inputs`, which only call `check` and have no
`cpu_peer`, test host, dev link or reload; in `fcf334e3d` and `dc8b7adfd` those three took 7.2 to 9.7 s
(against 0.5 to 0.8 s alone). Outside `change_and_see`, the two `thrum-cli::it book::` tests (which spawn
`thrum docs` with no fixture compiler or host) took 9.7 and 9.9 s in `fcf334e3d`, 9.0 and 9.3 s in
`dc8b7adfd`, 5.0 and 5.1 s in `df8b17c77`, and 7.9 and 8.0 s in `2978451d7`. In-process tests in the same
binary and the same seconds (`change_and_see` and `code_reload_*` cases that spawn no child process) passed in
0.01 to 0.16 s. In the solo retries, the delay followed retry position as well as `cpu_peer`: in `df8b17c77`,
`an_unconfirmed_load_cannot_make_a_revert_look_fresh` ran first and stopped at 30 s while the next retry took
0.535 s; in `2978451d7`, `a_receipt_covers_lifted_art_but_ordinary_frame_edits_and_rust_layout_skip_clippy`
(check-only, no `cpu_peer`) ran first and took 12.7 s on a quiet Mac,
`an_unconfirmed_load_cannot_make_a_revert_look_fresh` ran second and stopped at 30 s after `cpu_peer` panicked
at 8 s (`the test host did not start`), and the third retry took 0.813 s.

WP148 measures where the wall time goes across steps and child processes and accounts for that whole pattern:
both the shared delay that hits process-spawning `thrum-cli` tests before or without `start`, and why
`an_unconfirmed_load_cannot_make_a_revert_look_fresh` missed `host-address` within 8 s and then stayed blocked
past 30 s instead of completing like the 12.7 s check-only retry before it. The measured contributors may lie in
the product path a game maker or agent runs (`tools/thrum-cli/src/` or `crates/thrum`), in the test harness and
stand-in executables (`tools/thrum-cli/tests/` and `tools/thrum-cli/tests/fixtures/bin/`), in a shared OS or
machine process-launch cost outside both (such as macOS first-launch scanning of newly linked or freshly written
executables, or process-launch contention), or in a combination of them.

Every contributor the measured diagnosis identifies is fixed in its owning place: in the product where a real
session can hit that diagnosed wait; in the test harness or stand-in where only the harness enters or amplifies
it, with the evidence citing the product mechanism that prevents any stand-in-only wait in real use; and, for a
shared OS or process-launch cost, by removing or bounding the affected `thrum-cli` tests' dependence on that
trigger. Proof matches each diagnosed contributor: where an order of events in the product or stand-in
contributes, a deterministic CPU test in `change_and_see` reproduces that measured wait without sleeping for
timing luck and fails or hangs with that fix reverted; where a shared process-launch cost contributes, paired
before-and-after timings under the condition that triggers the measured delay show the stall removed. Adding a
bound to an unrelated child wait, raising a time limit, adding a retry, or weakening test assertions is not a
fix.

**For WP148's builder.** The failure logs sit under the repository's shared Git directory in
`orchestrate/main-checks/workspace-tests/logs` (`$(git rev-parse --path-format=absolute --git-common-dir)/orchestrate/main-checks/workspace-tests/logs`).
Start from what all the slow tests share—spawning `CARGO_BIN_EXE_thrum` (`Agent::new()` in
`tools/thrum-cli/tests/change_and_see.rs`, `docs()` in `tools/thrum-cli/tests/book.rs`) and the stand-in
children under `tools/thrum-cli/tests/fixtures/bin/` (including `rustc` writing a fresh executable for
`rules-entry`), while in-process tests in the same binary take 0.01 to 0.16 s—alongside what separates a 12.7 s
check-only solo retry from a 30 s stop in `an_unconfirmed_load_cannot_make_a_revert_look_fresh`, where
`cpu_peer`'s 8 s clock starts before `start` is called and `test-host` sleeps without connecting to
`--thrum-dev-link` on its own. Measure step and child start-and-end times before choosing the fix, keep every
assertion of `an_unconfirmed_load_cannot_make_a_revert_look_fresh`, and register any new test in
`.config/device-tests.tsv`.
