# GAME-SDK log

- 2026-11-25 Owner: "What I would like you to plan is a high end, intuitive, expressive, readable, SDK that game
  developers can use to build new games. this should be what V1 uses ideally and what we will use to build the
  swarm game. It's VITAL that we get this right as it's the entire interface that developers and coding agents
  will use to build a variety of games. It's the front of the product we're building. So it needs to be as
  intuitive, well documented and easy to use as possible."
- 2026-11-25 Owner, on the lead's three questions: "V1 first, Rust only, I'll approve the design." So the V1 exit
  does not wait for this module, games are written in Rust with no scripting layer, and no builder starts until
  the owner approves the design.
- 2026-11-25 Planned from the lead's task, as row 37 and track 7 of the module list. The vision and scope
  document did not carry the request when this was planned, so the design quotes the owner from the task.
- 2026-11-25 Planner's choices, each with its reason in the design's research section: plain-data components and
  rule functions over the registered simulation, not a node tree with scripts; rules run in the order written,
  with no schedule graph; rules and frame functions told apart by type; looks as components; the profile's
  numbers for every game; actions as typed constants and derives only where hand-writing is long; an interface
  described each frame and kept by the engine. Read for it: Bevy 0.19 and 0.20, Godot 4.6, Unity, Unreal's
  gameplay framework, Fyrox 1.0, macroquad, lightyear and bevy_ggrs.
- 2026-11-25 Read before the design was written: `thrum-app`'s game contract, the starter, the crowd view, the
  reference crowd's rules, `thrum-core`'s registered systems, the session guide and the creator guide. The design
  is not a blind study. One engine fact set a rule of the API: structural edits resolve when a tick ends, so
  spawns and despawns land there.
- 2026-11-25 Left for the owner: whether physics, animation and audio are in the first release. The plan assumes
  2D queries and sprite animation are, and rigid bodies, skeletal animation and audio are not.
- 2026-11-25 Ten work packages named, WP1 and WP2 with items. `SWARM`'s work packages gained edges to WP3, WP5,
  WP6 and WP7; its design is still written against the engine's own API and is re-planned onto the SDK once the
  owner has approved this design.
- 2026-11-25 Design review 1 asked for changes, with 15 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)); each is settled, and
  [what changed for each](../../../.orchestrate/evidence/GAME-SDK/design-review-1-changes.md) is on record.
- 2026-11-25 Review 1, findings 1 to 5: the world's component list and `scene.component` (mechanism 2), `Attach`
  and declared actions; `PlayerJoined` at a scene's first tick and scenes with no camera; a per-player rule as
  the whole movement step; a rule's contract with file and socket refusals (ruling 1); a game's own rule
  crate, new item WP2.10 (ruling 5).
- 2026-11-25 Review 1, findings 6 to 10: the SDK-only guard keyed on naming `thrum`, so the showcase meets it
  in WP9; shared and local settings; what a command guarantees; frame functions on the pair the draw uses,
  with an event cursor; turning and scaled models in WP4 (new ruling 8).
- 2026-11-25 Review 1, findings 11 to 15: one space index for each layer; what WP1 compiles; a panic by
  target; witnesses beside digests in WP1.2 and WP2.5 to WP2.8; no lock on WP2.6 and WP2.7.
- 2026-11-25 Suggestions, all three taken: WP1.5 asks about the loop inside a rule and allows one call for each
  rule through the engine's callback; mechanism 11 gives a repeated control a key; WP4 writes the kit games on
  the SDK and WP10 removes the old route (ruling 6).
- 2026-11-25 Owner, asked whether the first release should keep the planner's default (2D queries and sprite
  animation in; rigid bodies, skeletal animation and audio out) or add physics and audio: "Planner's default".
  Written into the design and the plan as decided, and taken off the list of what is left for the owner
  (owner decision 38 in the module list).
- 2026-11-25 Design review 2 asked for changes, with 5 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). It was the second in a row, so no
  review reads these fixes before the owner does.
- 2026-11-25 Review 2, finding 1 (the cooked rock's draw): mechanism 7 and ruling 8 now name the one path an
  entity's `Model` is drawn by, the 3D scene's entity rows with `CONTENT-LOOP`'s cooked mesh rows, so the
  rock turns through the rows WP4 changes. The cooked placement stays as built and draws `Scenery`, a new
  scene-level textured mesh that stands still (example C's valley). An entity's `Model` has no texture in the
  first release, because entity rows' materials take none. WP4 is judged on the cooked rock.
- 2026-11-25 Review 2, finding 2 (the predictor's tick): the controller's state carries the tick number, so a
  predicted or replayed step hands the per-player function the tick the host commits it at, from a baseline
  at any tick, with `SESSION` unchanged (mechanisms 3 and 12). WP2.1 proves the function is handed the tick
  the other rules see.
- 2026-11-25 Review 2, finding 3 (reaching round `thrum`): the guard covers every package of a game, a kit
  game or a template by where it is, whatever it names, across path, git and registry dependencies, with a
  registry list of packages on the engine's own API (mechanism 1, ruling 5). The showcase is listed until
  WP9 and the proving ground for good.
- 2026-11-25 Review 2, finding 4 (a dropped picture): frame functions run once for each encoded picture and
  are never run again for a dropped one, so everything they do happens once. A `burst` is kept by the SDK and
  shown in the next submitted picture (mechanism 4). Moving the cursor at submission was turned down: it runs
  game code twice on the same events.
- 2026-11-25 Review 2, finding 5 (a late upgrade): the glance table gives mechanism 6's guarantee, and
  example D's choice names the wave it answers, which `take_choices` checks.
- 2026-11-25 Review 2's suggestions, both taken: the plan's `scene.component` assumption gives the multiplayer
  exception, and the panic table names `Game::test()` by target.
- 2026-11-26 Owner, after an industry review of the design
  ([the review](../../../.orchestrate/evidence/GAME-SDK/owner-review-2026-11-26.md)): "Yes I agree" to all ten
  recommendations and all four owner decisions. They are the design's decisions D1 to D4 and R1 to R10.
- 2026-11-26 Three agents each wrote a whole game against the design as the review amended it (an online 3D
  arena shooter, a 2D platformer, a 3D exploration game; reports in the main checkout under
  `tmp/sdk-dogfood/`). All three said "not yet" and praised the same core: written rule order, the typed wall
  between rules and the screen, phases and windowless tests.
- 2026-11-26 Owner, asking for this rewrite: "We're looking for something that's readable, expressive,
  intuitive and powerful. Don't optimise at all for reducing the amount of re-work needed. Let's just find the
  best possible design."
- 2026-11-26 Design rewritten whole. Planner's choices beyond the owner's decisions, each for the owner to
  overturn: a scene is a type whose fields are its arguments; one written order for a scene, with phases and
  control lines in it; action maps read as plain fields with default bindings on the map; a control function
  may read anything, and a match runs ahead a named list; one package with a `rules` module checked by being
  built alone; `Screen<T>` for `Local<T>` and `Outbox` for `Send`; no tick is stepped while paused.
- 2026-11-26 The earlier design's rule that spawns land when a tick ends is gone (R2). Ruling 2 of the module
  list now asks core for a barrier after each registered system, and WP1.1 proves it first.
- 2026-11-26 Scope left to the owner as ten one-line questions in the design: 3D collision and character move,
  gamepads, audio, predicted projectiles, rewound hits, 3D multiplayer, a host with no window, skeletal
  animation, text fields, levels from an editor's file. The first-release scope of 25 November stands meanwhile.
- 2026-11-26 Work packages: WP1 and WP2 rewritten, WP11 (prefabs and the tree) added between them, WP12 (level
  collision and content) and WP13 (saves and recordings) named. WP3, WP5, WP6 and WP7 keep the outcomes
  `SWARM` waits on; WP6 gains commands and offers, so the swarm game's upgrade choice still arrives with it.
- 2026-11-26 `SWARM`'s design is still to be re-planned onto the SDK once the owner approves this design, as
  before. Nothing of `SWARM`'s was changed here.
- 2026-11-26 Design review of the rewrite asked for changes, with 18 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). Each is settled below, in the
  design and the items. `SESSION` is used as built throughout, and no other module's file changed.
- 2026-11-26 Finding 1 (the roster in a frame function): `Players` only looks and `PlayersMut` changes, as
  `Phase` and `PhaseMut` do. Frame functions, spawn functions, conditions and captures take read-only
  parameters by type (mechanisms 3, 6, 10, 16). WP2.4 holds the compile error for a spawn function, and WP3
  carries the one for a frame function.
- 2026-11-26 Finding 2 (the factory outside the check): mechanism 1 lists every route by which a game
  registers code that makes or changes the world, the spawn function among them, and all must be in the
  `rules` module. Starting values are part of the rule-set identity. WP2.10 refuses each route in an outside
  game.
- 2026-11-26 Finding 3 (a reader beside a writer): two parameters conflict over a component when both name
  it, either writes it and one entity matches both, a control function's character included. It is tested on
  each new set of components when the rule that made it ends (mechanism 3). WP1.4, WP11.3 and WP2.4 cover
  writer with writer, writer with reader, and a change of membership.
- 2026-11-26 Finding 4 (a phase against a scene): a tick makes one transition, the first request stands
  whatever its kind, and a request made by an enter or exit function is the next tick's first (mechanism 4,
  the tick walk). Example D's dead hero records no clear, and example E's `next_wave` says when it lands.
  WP1.2 (4) and (5).
- 2026-11-26 Finding 5 (a gate closed during play): the world holds the level's recipe, the tile map by
  identity and each shape a rule added, so it is in the digest, a baseline and a rewind, and the collision of
  each recent recipe is kept by identity (mechanism 8). Carried into WP12 and WP5.
- 2026-11-26 Finding 6 (what is reconciled): the predicted controller's whole state, with the resources, the
  phase, the level, the pause and the input state the step reads, is compared with the host's, so a changed
  setting corrects a hero that stands still. Every rule parameter has a row in the control table, `Events<E>`
  among those not run ahead. A predicted event is shown once, by tick (mechanisms 6, 10, 15). WP5's carried
  proof now asks for a correction and equality afterwards.
- 2026-11-26 Finding 7 (bots and joins): seats are the SDK's, in world state. A person takes a free seat,
  and where bots hold them all takes a bot's: the bot leaves, the person joins fresh. A rule answers an offer
  for a bot with `Offers::pending` and `answer_for` (mechanisms 6, 7, 15, example F). WP2.1, and carried into
  WP6 and WP5.
- 2026-11-26 Finding 8 (the lobby and a paused match): the lobby is an ordinary scene on the match's clock,
  started when hosting starts, so a ready mark, a host's panel choice and *Start* are input at a tick, and
  `starts_with` carries the choice into the scene. A paused match keeps committing ticks in which no rule
  runs and the game's tick stands, so any allowed player can end the pause and nothing is caught up
  (mechanisms 4, 15). The proposal to `SESSION` to stop committing is withdrawn.
- 2026-11-26 Finding 9 (button edges): a button travels as its held state and a running count, with a bit
  that says the frame was sampled. A repeated frame presses nothing, a neutral frame keeps the last count,
  and `Button::presses` gives two taps between frames (mechanism 6). WP2.1.
- 2026-11-26 Finding 10 (what a save brings in): a restore is admitted input, the save's bytes in pieces
  that fit an action, gathered in world state under a 64 KiB default limit, and lands whole or not at all. A
  saved resource's starting value is part of how a run starts, held by a recording. Every save request names
  its type (mechanism 12). Carried into WP13 and WP5.
- 2026-11-26 Finding 11 (a prefab a rule picks later): names are declared in a `prefabs!` block and each
  knows its block, so the SDK knows every name of a block the description touches and refuses an undefined
  one at startup. Only a block the description never names is first checked at use (mechanism 5, the
  examples). WP11.3 holds both.
- 2026-11-26 Finding 12 (`keep_world`): it holds where the place can be written as a local transform, and
  is refused with a typed error and nothing changed under a zero-scale parent or shear (mechanism 5).
  WP11.2 proves it exactly under quarter turns, WP2.3 under another angle, WP11.3 the refusal.
- 2026-11-26 Finding 13 (starting a test): `test()` returns a result. Fixtures are given on `test_setup()`
  and installed before the checks and the first scene's entry. The lookups' return types are in a table, and
  `character` tells a waiting join from a missing character (mechanism 17). Every example's test now takes
  the result.
- 2026-11-26 Finding 14 (the starters): Rockfall's `crash` asks every player's ship and the ships stand side
  by side. Example B gives each player a ball to roll round the rock, which stays WP4's reference.
- 2026-11-26 Finding 15 (input contexts): `InputContext`, `#[context(..)]` on a map, `Screen<InputContext>`
  to choose one, and a rule for a key held across a change, which a modal follows too (mechanisms 6, 14).
  Carried into WP3. Proposed in the glossary.
- 2026-11-26 Finding 16 (proofs before their interface): each carried proof now sits with the first work
  package that has what it uses. WP12 gains shared settings as a game resource. WP3 keeps what needs no
  command and no `Ui`. Commands in a dropped picture and the pause menu move to WP6, and reconnects to WP5.
  Example D has a second coyote test, for a press after the window, and its window is six ticks so the
  first test's press is inside it.
- 2026-11-26 Finding 17 (a hit on the level): `Level2d::ray` returns `SweptLevel`, whose hit names a layer.
  A `Space2d` hit keeps its entity (mechanism 8, the reserved 3D shape alike).
- 2026-11-26 Finding 18 (content): a record's field types are listed, a raw float is a compile error, and
  the validator is the function `#[content(validate = ..)]` names, with an invalid record shown failing
  before play (mechanism 12). Carried into WP12.
- 2026-11-26 The review's suggestions, all three taken: bounds are written on `SceneType`, `PhaseType` and
  `ContentType`, which the derives implement; the numbers table says an integer past 16,777,216 is rounded
  once, and WP2.3 holds it; WP2.2 says the set of hits is `thrum-sim2d`'s and the order is the SDK's.
- 2026-11-26 Planner's choices in this revision, each for the owner to overturn, are in the plan's
  assumptions. Left open for builders: how a game of fewer than four players keeps `SESSION`'s other slots
  closed, and the width of a button's count.
- 2026-11-26 Second design review of the rewrite asked for changes, with 10 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). It was the second in a row, so no
  review reads these fixes before the owner does; each was checked against its finding. `SESSION` is still
  used as built, and no other module's file changed.
- 2026-11-26 Finding 1 (a restore and the host's frame): the pieces of a save are budgeted against the host's
  whole 920-byte frame, after that tick's commands and answers, about 850 bytes a tick, so 64 KiB takes about
  80 ticks. A failed restore is undone and the tick stepped again inside the SDK's one world step, so
  `SESSION` sees no error (mechanisms 7 and 12, the tick walk). WP5's carried proof restores a save near the
  limit while the host sends commands.
- 2026-11-26 Finding 2 (the clock a control function reads): the predicted controller's state carries the
  ticks the scene and the phase were entered at, beside the game's tick, so `in_scene()`, `in_phase()` and
  `Phase::time()` are run ahead from a baseline at any tick. Equality with the host is promised for a step
  whose frame the host admitted and whose dependencies had not changed (mechanisms 6 and 15, WP5's proof).
- 2026-11-26 Finding 3 (one effect, seen once): an emission is named by control line, tick, event type and
  ordinal. The SDK keeps how many of each it has shown for each recent tick, so a confirmed tick that sends
  one more than prediction did shows only that one. Predicted emissions leave the step through a note in the
  `Rules` value the SDK gives the controller, and confirmed ones through the ring (mechanism 10).
- 2026-11-26 Finding 4 (accesses inside one parameter): the conflict is defined on accesses, between two
  parameters and inside one. A component named twice in one `Query`, or twice by a control function, with a
  writer, is refused at startup. A control function's query is tested against the character its player has,
  after `possess` too (mechanisms 3, 6 and 16). WP1.4 and WP2.4.
- 2026-11-26 Finding 5 (the seat limit): the SDK keeps it over `SESSION`'s four slots. It hands `SESSION` no
  link while people hold every seat and none is away, and a newcomer admitted while an away player's seat is
  kept gets no seat, is told full and leaves. `TestGame::join`, `test_match` and `TestMatch::join` return
  results, as example F writes them (mechanisms 6, 15 and 17). WP2.1, and WP5's proof. The open question on
  closing `SESSION`'s other slots is settled and removed.
  Superseded on 5 December by SESSION WP9 after the [two-seat probe](../../../.orchestrate/evidence/GAME-SDK/WP5/session-seat-cap-probe.log)
  showed a third player already playing before the SDK could refuse them.
- 2026-11-26 Finding 6 (a boss nobody defined): every `prefabs!` block registers itself with the built
  program at link time, so the SDK knows every declared name before play with no line of the game rooting a
  block. No authored reference is first checked at use (mechanism 5, the mistakes table, risk 10). WP11.3
  holds the block the description never names, and WP2.5 to WP2.7 carry a witness on the three targets.
- 2026-11-26 Finding 7 (two floors in one record): each tile map in cooked content has an identity of its
  own, its record and the path of fields to it, which the recipe holds and the built collision is kept under
  (mechanisms 8 and 12). Rule-added shapes stay in the recipe. Carried into WP12.
- 2026-11-26 Finding 8 (a phase asked for by a leaving scene): a held phase request stands only if its scene
  is running once the landing ends. From an exit function of a scene being left it returns `false`, holds
  nothing and does not reserve the next tick. Scene requests are held as before (mechanism 4). WP1.2 (5).
- 2026-11-26 Finding 9 (a tap during a pause): the presser's machine keeps pause and play apart. It counts no
  press while its own screen shows the pause, and the world reads no input in a paused tick. A press made in
  play that reaches a paused match is read when the pause ends (mechanisms 4 and 6). Carried into WP3 and WP5.
- 2026-11-26 Finding 10 (exact reparenting): `keep_world` promises a bound, one part in 2^17, and exactness
  only where every number composes exactly. It is refused under a parent scaled to zero or outside 1/10,000
  to 10,000, for shear, and past the bound (mechanism 5). WP11.2 uses whole-number children and proves the
  bound at x = 1/10, WP11.3 the refusals, WP11.4 asks whether the bound is tested on every call.
- 2026-11-26 The review's suggestions, both taken: the sentence that says a press is never lost carries the
  count's bound; and the query reference gives overlaps distance order and sweeps contact order.
- 2026-11-26 Planner's choices in this revision, each for the owner to overturn, are three new assumptions in
  the plan: what counts as a press during a pause, how a small match is kept to its seats, and the bound on
  `keep_world`.
- 2026-11-27 Four agents each wrote a whole game against the rewritten design, with scope questions 1 to 3
  taken as yes: a 2D platformer (would choose Godot, 7 out of 10), a 3D exploration game (no, 5), an online 2D
  swarm survivor (yes, 7) and an online 3D arena game (Unreal, 2, because the first release could not put a
  3D game online). Reports and source are in the main checkout under `tmp/sdk-dogfood-2/`.
- 2026-11-27 Owner, on those reports: "Let's just be clear on the dog fooding. It seems like it's complaining
  about missing features, that's fine. But what we should be very confident in is our approach and shape of
  our core SDK design. If we're missing features, that's fine, as long as we know how we would add them in a
  delightful way. So let's flesh the plan out enough so that's clear. And let's bring multiplayer back into
  scope. Out goal is to lock in the shape of the SDK, not design every feature."
- 2026-11-27 That is a scope decision, the design's O5 and O6: the shape is what is locked, and multiplayer is
  in the first release for 3D games as well as 2D. Scope question 6 is answered yes. Questions 1 to 3 (3D
  queries and a kinematic move, gamepads, audio) stay the owner's, and so do 4 and 5 (predicted projectiles
  and contact; hits judged as the shooter saw them), each with a recommendation of no for the first release.
- 2026-11-27 Design revised for that. The nineteen mechanisms became a core of fourteen sections, each with
  what always holds and the names a game touches. The reserved shapes became an extension map: eight
  extension points, thirteen entries with game code and eleven smaller ones in a table, each adding names and
  changing none. Example C was cut to a slice, and the design went from 3,518 lines to about 3,250 with the
  map and the names added.
- 2026-11-27 Core changes, each from a round-2 report that showed the core fighting a genre, and each for the
  owner to overturn: a pause is one thing alone and in a match, with ticks committing while the game's clock
  stands, commands, answers, requests and saves admitted, and `.even_when_paused()` on a rule (the
  exploration game's talk box could never close); `PhaseMut::resume` for a save; rays, sweeps and moves asked
  of a space meet the level, with one `Hit` and one `move_shape` given the character's own collider; a
  `Player` names one stay in a seat; `spawn` returns its `Entity`; a frame function takes `Tick` and the
  level; `#[derive(Params)]`; a player's offers queue and the interface takes no direction input outside a
  modal; `Camera2d::exactly`; the lobby is the scene `Lobby`.
- 2026-11-27 3D matches: nothing in a match knew 2D from 3D, so the change is to what is proved. WP5
  carries a rehearsed 3D match with no window and the new WP14 hosts the 3D starter on the Mac and joins it
  from Chrome. Predicting more than the character is a declaration on a control line (`.predicts`,
  `.against`) and judging a hit as the shooter saw it is one method on a space over a remembered layer; both
  use `SESSION` as built and are in the extension map.
- 2026-11-27 New scope question 11, from the swarm survivor's one gap it could not work round: saved progress
  for every player, on each player's own machine. Recommended yes. Sheets, clips and tiles cooked from source
  images are planned into WP3, because sprites are in the owner's scope and nothing said how art got in.
- 2026-11-27 Items changed to match: WP1.1 (the handle `spawn` returns, `Params`, `game.run`), WP1.2
  (`resume`, `lasts` from a function), WP1.4 (a conflict through a `Params` field), WP1.7 and WP2.3 (the
  design's section numbers), WP11.2 (attaching what a rule just spawned, `.under`, `detach(..).at`), WP2.1 (a
  `Player` as one stay, a bot's button) and WP2.4 (an action set that must fit the input frame). No check
  command changed. No other module's file changed; the module list's track 7 names WP14 and the decision.
- 2026-11-27 The vision and scope document does not yet carry the owner's words of 27 November. Adding them is
  the lead's.
- 2026-11-27 Design review of the revision asked for changes, with 17 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). Each is settled below. Shape
  questions are fixed in the core, and findings on features the first release does not build are settled in
  their entries of the extension map, in the fewest words that keep the shape sound. `SESSION` is used as
  built, and no other module's file changed.
- 2026-11-27 Finding 1 (replay from a one-file game): a game with no `rules` module is offered nothing that
  rests on the check. `--record`, `--replay` and `play_recording` refuse it as `Game::multiplayer` does, each
  naming the one step, so every recording has checked rules behind it and D1 stands as the owner wrote it
  (sections 1, 13 and 14, the mistakes table). Carried into WP13.
- 2026-11-27 Finding 2 (a phase's length, and old saves): the checked routes are every function that runs in a
  tick or whose answer enters the world, and now name the function given to `lasts` and a save's capture. A
  `Save` type and its chain of older types are in the `rules` module, because every machine runs the
  conversion when a restore lands and the derive calls it (sections 1, 4 and 10; extension point 5). WP2.10
  refuses a `lasts` function outside the module, and WP13 carries the capture and the conversion.
- 2026-11-27 Finding 3 (two accesses to one resource): a resource has no entity to tell them apart, so two
  accesses with a writer are refused at startup, through a `Params` struct too, and each of the SDK's writing
  parameters is taken once (section 3, the mistakes table). WP1.4 holds three cases and a control.
- 2026-11-27 Finding 4 (which character): a player has one character at a time, as world state. `character`,
  `Me::character`, `of_player`, the following camera, `respawn` and prediction all mean it. A scene has one
  `players().spawn`, further control lines only `.during` other phases, and a drone is an ordinary entity
  that `possess` can make the character (section 5). WP2.1 and WP2.4.
- 2026-11-27 Finding 5 (two players' dust in one tick): a predicted emission is named by its player, tick,
  type and ordinal in that player's step (section 9, the state table). Carried into WP5.
- 2026-11-27 Finding 6 (predicted contact): a move is told who is moving, with `.except(me)` on `Move2d`, in
  the core. In the entry, `.against` names every layer of colliders the function may ask, the level needs no
  naming, and another layer refuses the tick on the host. The example excludes its own craft. Carried into
  WP12 for the core's part.
- 2026-11-27 Finding 7 (an existing firing rule): stated plainly. Depth 2 predicts what the control function
  launches and nothing else, so a separate firing rule moves into it, and no rule that judges a hit changes
  (section 11's depths, the entry).
- 2026-11-27 Finding 8 (which picture a shot is judged against): input carries the view, a tick and how far
  between the pair, as a latest-value action. The world keeps each seat's view as a lag behind the present,
  so it moves on through a held frame, and a player who has left is given the present (the entry).
- 2026-11-27 Finding 9 (skipped paused ticks): a paused tick changes the world only by the input it admits. A
  rule marked `.even_when_paused()` runs in a paused tick that admits input and in no other, and the digest
  counts the game's ticks, so skipping an empty one is the same world alone, in a test and in a match
  (section 4, cost). Carried into WP3 and WP5.
- 2026-11-27 Finding 10 (a second phase machine): a scene has one, and a second `scene.phases` is refused at
  startup. The entry is now a mode kept in a resource or a component, in the core already (section 4, the
  smaller entries). WP1.4.
- 2026-11-27 Finding 11 (authored IDs and pack variants): an ID written in Rust is declared in an `ids!`
  block that registers itself as a `prefabs!` block does, and `Id::new` is gone, so startup knows every one.
  A pack adds records and declares no prefab name: a new kind is a record that names a declared base
  (section 10, example D, the data packs entry, risk 10). Carried into WP12.
- 2026-11-27 Finding 12 (a guest's progress on a bad link): its pieces travel as the guest's ordered commands,
  which `SESSION` admits in sequence, and a stalled transfer ends by the seat's grace (the entry).
- 2026-11-27 Finding 13 (the save example): `ValeSave::placed` is a `List<Id<RelicDef>, 32>`.
- 2026-11-27 Finding 14 (3D or planar): example B's online page gives the ball a hop that leaves the ground
  and tilts, and WP5's rehearsed match and WP14 are proved on it, with height and rotation read back.
- 2026-11-27 Finding 15 (the renderer's turn): WP4 is judged on the rock turned by the rule `turn`, between
  two different tick turns, with the decorative turn proved apart.
- 2026-11-27 Finding 16 (proofs before their surface): WP2.10 no longer speaks of a frame function. WP3
  carries a registered frame function with float arithmetic in an outside game and a 2D rig's damping, and
  WP4 the orbiting rig's distance.
- 2026-11-27 Finding 17 (the type a caller receives): every type a game is handed is defined in `thrum` or its
  derive crate, judged as it resolves. WP1.5 says so and adds controls the surface check must fail, and its
  check command runs them (section 1).
- 2026-11-27 Suggestions. Taken: `TestGame::offer`'s return type, `Setup` as the game's own type, and
  `host().start()` pressing the real *Start* (K10); a glossary entry for pause, proposed. Not taken: splitting
  WP1.1 and WP2.1, which are already grouped by labelled outcome and would prove nothing more split.
- 2026-11-27 Items changed: WP1.4, WP1.5 (and its check command), WP2.1, WP2.4 and WP2.10. Planner's choices
  in this revision, each for the owner to overturn, are the plan's four new assumptions and the three it
  extended.
- 2026-11-27 Design review of the second revision asked for changes, with 7 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). It is the second in a row, so no
  reviewer reads these fixes before the owner does. Each is settled below, and checked against its finding.
  No other module's file changed, and `SESSION` is used as built.
- 2026-11-27 Finding 1 (the committed tick in pause and replay proofs): two counts are named. The committed
  tick is the engine's, counts every commit and is in the digest. The game's tick is what `Tick` gives and
  stands through a pause. An empty paused tick moves only the committed tick, so how many are committed
  stays the driver's, and a recording holds each input at the committed tick that admitted it, which keeps
  the count and which inputs shared a tick. Runs are compared at the same committed tick: a replay equals
  its run at every one, and two live runs under different drivers are compared value by value (section 4,
  section 13, cost). Carried into WP3, WP13 and WP5, whose proofs no longer ask one digest of two different
  committed ticks. The glossary gains "game's tick", proposed.
- 2026-11-27 Finding 2 (the first solo game's replay): there is no unchecked way to play. A one-file game
  keeps its rules in a `mod rules { .. }` block of that file, which the check lifts out and builds alone,
  so examples A and B record, replay and go online as written. A game with no `rules` module is a sketch a
  test steps, and `run()` and every `cargo play` command refuse it with the step to take, so D1 holds for
  every game played (sections 1, 12, 13 and 14, examples A and B). WP2.10 gains the one-file layout and the
  sketch, WP3 carries `run()`'s refusal, and WP13 carries example A recorded on the Mac and replayed in
  Chrome. The plan's assumption is rewritten to match.
- 2026-11-27 Finding 3 (two players and one entity): an entity is one player's character at most, and the
  `Player` component, which the SDK alone gives and takes, says whose. `possess` returns whether this call
  made the entity the player's character: false, with nothing changed, for another player's character, the
  player's own or a despawned entity (section 5, the mistakes table). WP2.1 observes both players'
  characters, components and control after a refused `possess`, and WP2.4 holds the compile errors for a
  `Player` component a game writes. In the extension map a launched thing no longer carries the SDK's
  `Player` component, so the rule holds there too.
- 2026-11-27 Finding 4 (the bound on WP1.5): the guard refuses a type of any crate but `thrum`, its derive
  crate and Rust's standard library, wherever it stands in a public signature and inside a standard
  container, and allows Rust's own types and a generic parameter for the game's own. WP1.5 is written again
  with seven controls: five the check must fail, an `Option` of an engine type among them, and two it must
  pass, `Option<Entity>` and a generic `&T` (section 1, proof). Its check command is unchanged.
- 2026-11-27 Finding 5 (a recovered press and the shooter's view): a button marked `#[seen]` sends the view
  at its newest press with the set's latest values, standing until the next press as its count does, so a
  press read from a later frame comes with its own picture. `space.as_seen_at_press(player, ACTION)` gives a
  rule that view (the entry, depth 3's row in section 11).
- 2026-11-27 Finding 6 (a teleport in a remembered layer): the memory marks each cut, and a collider whose
  newer remembered tick is a cut stands at its new place whatever the fraction, as the picture showed it
  (the entry).
- 2026-11-27 Finding 7 (room for a loading seat's save commands): the set's `Heading` and `#[sent]` values
  travel in one action, so a sampled frame always leaves seven slots for commands (section 5), and a seat
  still loading sends idle frames with no action, so all eight take pieces (the entry).
- 2026-11-27 Suggestions, both taken because each example would otherwise teach a mistake: the bolt keeps who
  fired it and leaves that hull out of its sweep, with the depth sentence corrected to say depth 3 is asked
  for in the hit rule; and the lobby's `Setup` has a written `Default` that names a declared arena.
- 2026-11-27 Items changed: WP1.5, WP2.1, WP2.4 and WP2.10. No check command changed. Planner's choices in
  this revision, each for the owner to overturn: a sketch is refused by `run()`, a refused `possess` returns
  false and does not refuse the tick, a game cannot write the `Player` component, and presses read in one
  tick share the newest one's view.
- 2026-11-27 Round 3: four agents each wrote a whole game and judged the core and the extension map apart
  (reports and source in the main checkout under `tmp/sdk-dogfood-3/`). Three would lock the core in
  (confidence 7, 8 and 7). The online swarm game's author would not (7), because no save was a guest's to
  keep. The lead asked for the core frictions they rank to be fixed at shape depth, and for one reference
  place for every public type's methods, keeping the owner's aim of 27 November, quoted above: "Out goal is
  to lock in the shape of the SDK, not design every feature."
- 2026-11-27 **Round 3 read the design of 26 November, not the rewrite of 27 November**: the main checkout
  the four worked in had not been brought up to it. So each ranked friction was checked against the rewrite
  first, and part was answered there already
  ([the notes](../../../.orchestrate/evidence/GAME-SDK/round-3-revision.md)). The next round should read the
  design from a checkout that has it.
- 2026-11-27 The reference: the Names blocks of the core's sections are gathered into one chapter with an
  index, every public type once with its methods, and each section points at it. K10 now points at it.
- 2026-11-27 Core changes from the five items the lead named, each for the owner to overturn: every save has
  an owner, the match's or a player's profile; a frame function reads the tick's clock through `Tick` and
  `Frame`; what a tile map places is made by a spawn function; a launched thing's function has the control
  function's contract; and a capture needs no tick. Whether the first release builds a profile stays scope
  question 11.
- 2026-11-27 Further core changes, each from a report that showed the core fighting a genre: `then_run`, the
  `Disabled` filter, `pair_mut`, a lobby setup that stays a resource, `face`, the pointer following the input
  context, an offer with no expiry, and example D with dying kept on the hero. The notes list each with its
  report, and what was left as a missing feature.
- 2026-11-27 Items changed to match: WP1.1 (`pair_mut`), WP1.2 (`then_run`, and `left`, `fraction` and
  `ready_after`), WP1.7 (it now names the reference's group R3) and WP11.2 (the `Disabled` filter and what
  `disable` returns). No check command changed. The proofs later work packages carry are extended in the
  design for WP12, WP3, WP4, WP6, WP13 and WP5. No other module's file changed, and nothing new is asked of
  one. The glossary gains "profile", proposed.
- 2026-11-27 Design review of the round-3 revision asked for changes, with 11 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). Each is settled below. No other
  module's file changed, `SESSION` is used as built, and no decision of the owner's is touched.
- 2026-11-27 Finding 1 (a guest's unlock after a reconnect): a machine keeps its own slot equal to what the
  world confirms for its own player, comparing after every tick it commits and every baseline it installs,
  so a best committed while its link was down is written when the baseline arrives. "Its own player" is the
  `Player`, seat and count of joins: a return within the grace is the same one and is reconciled, and after
  the grace a later holder of the seat is another, never written (section 10, the entry, state and owners).
- 2026-11-27 Finding 2 (rules run unchecked through `run()`): the check records each pass against the rule
  sources' digest, the built program carries the digest it was compiled from, and `run()` refuses before the
  first tick without a pass for it. `cargo play` builds the record in, and a build Cargo made alone looks in
  the build folder (sections 1, 8, 12 and 14, risk 13, the open question). WP3 carries the proof: the same
  game runs through `run()` after a pass and is refused after a file read is put in its `rules` module.
- 2026-11-27 Finding 3 (a resumed timer's progress): a `Timer` and a `Cooldown` in a save keep the whole wait
  and the time left, so `left` and `fraction` both come back (sections 4 and 10, R2). WP13 carries the
  reviewer's two timers, with fractions of one half and three quarters, and a cooldown's ring.
- 2026-11-27 Finding 4 (a phase's deadline on resume): a phase's clock is world state fixed on entry, read as
  `Phase::clock()` and kept in a save as a `PhaseClock`. `resume(phase, clock)` carries on with it and asks
  no `lasts` function and no `then_run` already run again (section 4, R2, R3, example G). WP1.2's clause 8
  is written again on a length that came from a function whose answer has since changed, and on `then_run`
  before and after its time; WP13 carries the same through a save.
- 2026-11-27 Finding 5 (the platformer's screen with two heroes): example D's `animate_hero` walks every
  hero and shows a dying one its own clip. The same mistake is taken out of two entries of the extension
  map, skeletal animation and camera rigs, which asked for a `Single` that a second player breaks.
- 2026-11-27 Finding 6 (a bolt whose shooter loses their character): each seat has a turn on the control
  line, the control function where the player has a character and then the function of each thing launched
  from that seat. A thing in flight is stepped in every tick that is not paused, with its launcher's
  character gone, its launcher away or gone, and in a phase the line is not `.during`. The predicting
  machine goes on running its own things ahead by the same rule (the entry).
- 2026-11-27 Finding 7 (the shot a recovered press aimed): a `#[seen]` press carries its view, the tick it
  was sampled for and the set's `Heading` and `#[sent]` values. `space.at_press(player, ACTION)` gives a
  rule the picture, the place the world had the shooter's craft at that tick and the aim, and the rail
  example fires from them. It replaces `as_seen_at_press`. Presses read in one tick still share the newest
  one's (the entry).
- 2026-11-27 Finding 8 (a tile sheet a rule chose): the sheet a load named is in the level's recipe with its
  map, so it is digested, rewound and sent to a late joiner. Built collision is kept by what is solid, so
  two recipes that differ only in a sheet share one (section 7, state and owners, cost). Carried into WP12,
  WP3 and WP5.
- 2026-11-27 Finding 9 (the reference and the starter games): R1 lists what `#[bind(..)]` takes, with
  `Touch::drag_x()`, and a slider's `step` and `unit`; R3 says what `Spawn` and `Bundle` are, and examples A
  and B return `impl Spawn` as every spawn function does; R5 has `SunAngle` and how a frame function sets
  it, and `bar(..).mine(..)`. Every call of examples A to F was then looked up in the reference again.
- 2026-11-27 Finding 10 (a modal in WP3): WP3 proves the pointer's capture and release by switching the
  input context, and the modal that frees and returns it is WP6's.
- 2026-11-27 Finding 11 (a tile's smaller shape): a new smaller entry. The shape is said on the glyph's line
  of the scene's `Tileset`, is the rules' and never the sheet's, and is met by the same move and queries.
- 2026-11-27 Suggestions, both taken: a recording holds the profile a lone player or a host started with
  (section 13), which costs a sentence and closes a real ambiguity; and WP11.2's clause 6 says once which
  queries visit a disabled entity.
- 2026-11-27 Items changed: WP1.2 and WP11.2. No check command changed. Planner's choices in this revision,
  each for the owner to overturn: a game built by Cargo alone runs only after a passed check; a guest who
  returns after the grace keeps what their machine last heard; a launched thing flies on with no launcher;
  and a tile's smaller shape belongs to the scene's tile line. The reference gains `PhaseClock`, `SunAngle`,
  `Spawn`, `Bundle` and the binding sources, each a spelling a builder may change.
- 2026-11-27 Second design review of that revision asked for changes, with 3 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). Each is settled below. This is the
  last round, so each fix was read against its finding's own case. No other module's file changed,
  [ruling 1](../ARCHITECTURE.md#seam-rulings-for-game-sdk) stands as written, `SESSION` is used as built, and
  no decision of the owner's is touched.
- 2026-11-27 Finding 1 (a pass that certifies another Cargo configuration): feature-dependent rule selection
  is refused. The game check refuses `#[cfg(..)]`, `#[cfg_attr(..)]` and `cfg!(..)` in the `rules` module's
  sources, on or off, so the same sources compile to the same rules under every feature and a pass still
  applies after a change of one (sections 1, 8, 11 and 12). Ruling 1 is unchanged. WP2.10 gains two refused
  cases and WP3's handoff a run with a feature turned on
  ([the notes](../../../.orchestrate/evidence/GAME-SDK/round-4-revision.md)).
- 2026-11-27 Finding 2 (the rail's origin between two ticks): a `#[seen]` press now carries a fourth thing,
  its own character as the screen was drawing it: the entity, and the pair of ticks it was drawn between
  with how far. The space's memory keeps whose character each remembered collider was.
  `press.character()` is that entity where the memory has it as that player's, and goes on naming it after
  a respawn. `press.place()` is rebuilt by the world between its own two places for that character, with
  `as_seen_by`'s limits for a cut and the memory's edge, the last remembered place for one despawned, and
  the world's places winning over a wrong prediction. They replace `press.place_of(entity)`. The reviewer's
  craft, moving from x = 0 to x = 1 and fired at 0.5, fires from 0.5 (the entry and its rail example).
- 2026-11-27 Finding 3 (a launched thing's action map once its player has gone): its function reads its
  launcher's map while that player is here, what their character is given while they are away, and
  `A::idle()` in every tick once that stay has ended, with every value at zero. A newcomer in the seat
  steers only their own character and shots (the entry; R1 says what `idle()` holds).
- 2026-11-27 Suggestion, taken: WP13's handoff compares the cooldown's ring in a picture at the committed
  tick on both sides, because a picture between two ticks can differ rightly and WP3 already proves that
  movement. It costs a clause.
- 2026-11-27 Item changed: WP2.10, by two cases in its list of refusals. No check command changed. Planner's
  choices in this revision, each for the owner to overturn: no `#[cfg]` in a `rules` module, `#[cfg(test)]`
  included; a press names the craft it was made with, and the game says whether a craft since lost still
  fires; and a launched thing whose player has gone flies under idle input.
- 2026-11-27 Owner, asked "Approve the core and take the recommended scope answers?" after dogfood round 4,
  in which all four games' authors would lock the core in (confidence 7, 7, 8 and 8 out of 10): "I approve
  the sdk plan." Recorded as O7. O3 is met, and builders start with WP1.
- 2026-11-27 The scope questions are answered with the planner's recommendation on each, as approved (O8):
  1 yes, 3D collision queries and a kinematic move, no rigid bodies; 2 yes, gamepads; 3 yes, audio in its
  small form; 4 no, first in the release after; 5 no, after 4; 6 already yes; 7 yes, a host with no window;
  8 skeletal animation stays out and is the first engine module after; 9 no; 10 after the first release;
  11 yes, a profile for every player.
- 2026-11-27 The plan's assumptions as they stood were part of what the owner approved. Each stands as the
  design states it, so its line is deleted from the plan. One is kept, because it is about builders and not
  the design: SDK work packages never take a builder V1 is waiting for.
- 2026-11-27 What the yeses add: WP15 (gamepads), WP16 and WP17 (3D space, with no window and on screen, with
  camera pitch), WP18 (audio) and WP19 (the owner's one sitting with a pad and the sound on); WP13 gains a
  profile for a game played alone, and WP5 a guest's profile and a host with no window. They come after WP7,
  so nothing `SWARM` waits on waits for a module not yet planned. Two engine modules are named in the module
  list, `SIM-3D` (row 38) and `AUDIO` (row 39), with what each owns and what the SDK asks of it. They are not
  planned here: a planner limited to this module may not write another module's folder.
- 2026-11-27 Round 4's four frictions are in the core as additions, with no name or invariant changed
  ([the table](DESIGN.md#what-round-4-found)): a save keeps entities, `Kept<N>`, filled by `Keep` and brought
  back by `entities.respawn(save)`; a spawn's own `.child(..)`, `CharacterSpawned` and `query.under(parent)`;
  `PerPlayer::departed(player)`; and `mover_position` and `remaining_motion` on a `Hit`.
- 2026-11-27 Smaller additions of the same kind taken from round 4's other notes: `LevelPiece` and `remove`;
  `.choices_with(f)` on an offer; `WithDisabled`, tuples of filters, `Option<&T>` and `.disabled()`;
  `.during(phases)` on a rule; a validator that reads other content; a `List` in a scene's fields; what keys a
  `Random` draw; a `teleport` starting a new path; the lobby's `continues`; and harness and reference lines.
  Not taken, as changes of shape: a `List` in a component, a second way into a phase, and a test's scene
  registered from test code. Three went to the map: a character's children run ahead, events from
  `par_each`, and a lobby with the game's own rules.
- 2026-11-27 Entries of the map sharpened from round 4: 3D space (one terrain drawn and stood on, `place`,
  what a contact's surface is, `ground_height`, marks), gamepads (a trigger, `invert_y`), audio (asset
  kinds, volume and pitch, the listener, a pause), navigation, predicted projectiles (`end_at`) and the
  player panel's signature. Example G keeps its relics and wardens with `Kept`.
- 2026-11-27 Items added: WP11.5, WP2.11 and WP2.12. No existing item's statement or check changed, and WP1
  is as it was. Planner's choices in this change, each for the owner to overturn: camera pitch comes with
  3D space; a pad is the Mac's and Chrome's, not the phone's; the owner judges pad and sound once, in WP19;
  kept entities come back under kept parents; and one terrain is drawn and stood on from one source.
- 2026-11-27 Left as they are, because they are other modules' files: `GAME-UI`'s plan still assumes no
  gamepad and `SWARM`'s no sound and no gamepad. The vision and scope document does not carry the approval.
- 2026-11-27 The design review after the approval asked for changes, with 12 Must Fix findings
  ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). Each is settled below. Every
  change adds names or says what an existing name does in a case it left open; no name and no invariant of
  the core changes, no decision of the owner's is touched, and no other module's file changed.
- 2026-11-27 Finding 1 (a wall slide loses the path the stomp needs): a written position is a straight path,
  and `at.follow(&moved)` gives the entity the move's own legs for the tick, each with the share of the tick
  the move spent on it. `motion_of(entity).sweep()` sweeps those legs, so the courier that slid from (1, 1)
  to (1, 3) meets the watch at (1, 2). The path is the tick's working memory and in no digest (section 7,
  R2, R3, cost, risk 19). The examples move a body with `follow`. Carried into WP12 with the review's numbers.
- 2026-11-27 Finding 2 (an overlapping sweep has two positions): a `Hit` gains `depth`. A path meets a thing
  on the way, begins touching it or begins inside it, and each has one `fraction`, `mover_position`, `depth`
  and `remaining_motion` (the table in section 7). `mover_position` is always where the mover stood, and
  `mover_position + normal * depth` always touches without overlapping. A move that begins inside something
  is not pushed out and goes no deeper. WP2.12 proves the three against a collider and WP12 against the level.
- 2026-11-27 Finding 3 (a kept prefab missing what its spawn must bring): `keep.all` of a `Prefab<N>`
  compiles only into a `Kept` that lists its `N`, and a file that names a prefab its field cannot spawn is
  `Loaded::Failed` (section 10, R2, R3, the mistakes table, risk 18). WP13 proves two rocks with their own
  speeds.
- 2026-11-27 Finding 4 (a reloaded map duplicates or resurrects kept entities): a `Kept` holds the prefab
  names it was filled from, and `respawn` first takes out what stands of those prefabs, so the load places
  the level and the save decides those things, with the load called first (sections 7 and 10).
  `Kept::none()` is for a conversion. WP13 proves the review's two coins.
- 2026-11-27 Finding 5 (the lobby cannot choose the scene a save names): `.continues_with(slot, f)`, where
  `f` is a read-only function of the save that returns the scene, asked on every machine at the tick the
  save lands (section 11, R1). `host().continue_saved()` presses it in a test. Carried into WP5.
- 2026-11-27 Finding 6 (a host with no window has no screen to read its save from): its process reads the
  slot its lobby continues from before the first tick and the world it seeds holds the bytes, so *Continue*
  is shown from world state to the lowest seat, whose press carries no bytes. The world lets them go when
  the lobby is left. `SESSION` is used as built: its host with no window has no slot to send input from. A
  frame function's save and a game's own `restoring` stay with a host that has a screen (sections 10 and 11,
  the entry, the state table). Carried into WP5, with `start_match_with_no_window()`.
- 2026-11-27 Finding 7 (WP11.2 against WP11.5): WP11.2's clause 6 now speaks of an ordinary query, one with
  neither filter, and of the `Disabled` filter. WP11.5 judges `WithDisabled`.
- 2026-11-27 Finding 8 (a terrain with no layer): `LevelMut3d::load(&terrain, LAYER)`. Every solid thing in
  a level is on the layer the rule that put it there named, the recipe keeps it, and `ground_height` takes
  layers. The ray example, example G's `load_the_valley` and what the SDK asks of `SIM-3D` say the same.
  The module list's row for `SIM-3D` points at that text and is unchanged. Carried into WP16.
- 2026-11-27 Finding 9 (a live mesh edit parts the drawn surface from its collision): a running game keeps
  the pair it started with. An edit that changes the cooked collision waits for the next start and is named
  on the console and the panel; one that leaves it as it was is redrawn at once; a test, a replay and every
  machine of a match use the pair they started with (section 10, the 3D entry). Carried into WP17.
- 2026-11-27 Finding 10 (`invert_y` on a `Heading`): `invert_y` takes an `Aim` and nothing else. WP15 proves
  `sensitivity` and `invert_x` on a `Heading`, and WP17 builds and proves `invert_y` with the `Aim`.
- 2026-11-27 Finding 11 (starts counted where voices are bounded): `.limit(n)` bounds the voices of one sound
  playing at once and never how many start. WP18 proves both of the review's cases: forty plays of a
  one-second sound and of a 10 ms one.
- 2026-11-27 Finding 12 (the bolt example threw its contact away): `fly_bolt` ends at the pier with
  `end_at(hit)` and ends a spent fuse with `end()`, and the entry says what each leaves for later rules.
- 2026-11-27 Suggestion, taken: assets are what a screen shows and plays, in section 10 and in the
  glossary's `Content` entry, which is this planner's proposal. It costs a sentence and audio is in the
  first release.
- 2026-11-27 Items changed: WP11.2 and WP2.12, each by its statement. No check command changed. Planner's
  choices in this revision, each for the owner to overturn: a body's bent path is kept only where the game
  says `follow`; `respawn` replaces what stands of the prefabs a save names; a shape's edit waits for the
  next start in a 3D game; and a host with no window continues a run only through the standard lobby.
- 2026-11-28 Design review 10 asked for five changes to the motion contract, all settled in this revision,
  the last before building. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md).
- 2026-11-28 Finding 1 (a straight move stopped early loses when it arrived): a leg takes the share of the
  tick it took of the step, and a stopped body rests for the remainder, so a followed path keeps each leg's
  times. What keeps nothing is now a path of one straight leg over the whole tick from the tick's start,
  in section 7, the cost table and the open question. WP12's handoff gains the step of (4, 0) stopped at
  (1, 0), told from the same end written by hand by a `fraction` of one eighth against one half.
- 2026-11-28 Finding 2 (a second followed move erased a ferry's carry): a move followed from where the
  entity stands adds to the path it has, the two over the one tick, so a carry and a step come to the
  straight line between the ends and a rider carried through a coin meets it. A move followed from another
  place still begins a new path. Section 7 has the two lines a rider writes, and WP12's handoff the proof.
- 2026-11-28 Finding 3 (`remaining_motion.dot(normal)` misread a moving target): a `Hit` has
  `approach_speed`, the speed the two were closing at along the normal, from the leg each was on. Section
  7, R3, and WP2.12's clause 7 with the review's hero and watch.
- 2026-11-28 Finding 4 (exact tangency cannot be held on a diagonal): touching means within the contact
  tolerance, either side, and `depth` is exactly zero inside it. In 2D it is a fraction of the numbers
  compared, at most 2⁻¹⁶, which WP2's builder measures and sets and `thrum-sim2d` holds; in 3D it is
  `SIM-3D`'s own constant. Overlap queries keep their exact test. WP2.12's clause 5 is the review's two
  circles at (0, 0) and (1, 1). The glossary gains the name.
- 2026-11-28 Finding 5 (the bolt gave `end_at` a ray's hit): `fly_bolt` sweeps the bolt's own sphere, and
  `end_at` keeps the hit's `fraction` as the moment the path ends, so a hull that crosses the bolt's last
  place later in the tick is not hit. The entry stays after the first release.
- 2026-11-28 Suggestion, taken: `.continues_with(..)` is in section 1's list of functions checked as rules,
  because section 11 and WP5 already refuse one defined outside the rules module.
- 2026-11-28 Item changed: WP2.12, by its statement, written again whole. No check command changed.
  Planner's choices in this revision, each for the owner to overturn: two moves followed in one tick run
  together and are not taken one after the other; `approach_speed` is in units a second; and the overlap
  queries do not use the tolerance.

## WP1 build

- Implemented the headless SDK over the registered simulation. The opt-in rule boundary applies staged
  structural edits within the engine transaction. The legacy schedule retains its tick-end edit timing.
  The SDK uses the runtime's revision, digest and history for rules, scene values, phases and their clocks.
- Mac verification covered written order, access diagnostics, transition requests, clock resume, allocation
  reuse, replay, and both returned errors and unwinding panics. The Rockfall and Swarm headless examples are
  compiled in the SDK integration tests. The public-surface guard uses resolved Rustdoc signatures and seven
  controls, and the repository check runs the guard and SDK doc tests.
- The worked examples' headless substitutes are tuples, a plain `Position`, and integer constructors for
  portable positions and speeds. Rockfall's headless finish rule uses a dodged rock in place of the later
  collision query. Its cadence and score transfer retain the design's form. The phase methods remain
  chainable after `then`, as in Swarm. Integration tests spell parameter lifetimes as `'_` for the workspace
  lint. `TestSetup::seed` provides the seeded harness path in R6 for the WP1 replay check.
- The evidence is under [WP1](../../../.orchestrate/evidence/GAME-SDK/WP1/). The allocation probe covers two
  small warmed CPU fixtures. Crowd-scale cost and cross-target rule parity are scheduled for WP2.

### WP1 review fixes

- Manual rules now refuse their edits on error and keep retained ticks after a read. Landing
  requests wait for the next scheduled tick. A phase clock captured at the deadline keeps its due
  expiry, and registered callbacks reject mutable captures. Named rules and conditions have independent
  random streams.
- Queries lend values from the registered columns. Scoped column access relies on projection
  disjointness and keeps first-write preimages even when a rule unwinds. The runtime admits the
  complete resource aggregate and reuses scene payload and resource storage. The Mac probes measured
  zero allocations during warmed component updates, entity replacement and alternating scene entries.
- The guards now match each compiler message to its source declaration and follow callable types
  returned from private modules. Public harness and scene methods have examples of their own calls.
  Components derive `Copy`, and fixed arrays and tuples round-trip through the portable data encoding.
- The headless Swarm fixture seeds enemies and a hero with tuples, uses two waves and checks the winning
  result after the last wave with its existing wave number. Rockfall constructs the original half-width
  from integers. The fixtures use `*entity` for the reference's entity-valued `Single`.
  [Mac evidence](../../../.orchestrate/evidence/GAME-SDK/WP1/)

### WP1 follow-up review fixes

- Component undo and manual resource admission compare the exact encoded field representation, including
  the sign of zero. Leaving a scene retires its held phase request before enter functions of the next
  scene can queue their own. Harness event reads retain the collector's capacity.
- A function pointer gets a stream on first registration or manual use. Replay uses the same
  registration order without using addresses as seeds. The optimized Mac probe observed Rust folding
  identical bodies into one pointer value. Named functions passed directly and distinct pointer values
  kept independent streams.
- Derived component schemas now include resolved field schemas. A Mac build with a four-byte alias and
  one with an eight-byte alias reported different fingerprints and empty-world digests. The Mac probes
  also confirmed exact rollback and replay and zero calling-thread allocations during warmed event ticks
  with a harness read after each step. SDK documentation examples exercise their own items. The seven public derive
  examples run from the SDK's re-exports, where game authors use the derives.
  [Mac proofs](../../../.orchestrate/evidence/GAME-SDK/WP1/)

## WP1 diagnosis

- 2026-11-28 WP1 diagnosed after three failed reviews
  ([1](../../../.orchestrate/evidence/GAME-SDK/WP1-review-1.md),
  [2](../../../.orchestrate/evidence/GAME-SDK/WP1-review-2.md),
  [3](../../../.orchestrate/evidence/GAME-SDK/WP1-review.md)). The plan was at fault, in two places the
  design left open. The builder fixed every case each review named, 14 then 7 then 5 findings, and WP1.4,
  WP1.5 and WP1.7 pass. No finding went beyond its item, and the work package is not too big.
- 2026-11-28 Fault 1: the design keyed a draw by "the rule that asks" and never said what a rule's identity
  is. The builder gave it a new source each round: the schedule slot; then the Rust type name; then a
  table filled in the order pointers and closures were first registered or run, keyed by address; and in
  the uncommitted fourth attempt a `TypeId` table with a library hasher. Each fixed the case a review
  named and left another route with a different stream, a shared one, or one that a rewind did not restore.
- 2026-11-28 Decision: a rule's identity is its function's name, the path Rust gives a named function,
  and none of it is state (section 3). A draw is keyed by seed, game's tick, that name and the count of
  that function's runs at the tick. A test's `game.run` draws as the first run and is not counted. A
  closure or a function pointer that takes `Random` is refused. Measured on this Mac with rustc 1.99.1:
  two closures in one function share one type name, two pointers of one type share theirs, and an
  optimised build gave two functions with one body one address.
- 2026-11-28 Rejected: the place in the written order as the identity, because a rule added to a scene
  would change every later rule's draws and a function `game.run` runs has no place; a count of manual
  calls, because a read-only call would then change what later calls draw; a name given by the game,
  because it adds a word to learn where a named function already has one.
- 2026-11-28 Fault 2: the design said a phase's clock is how long the phase has run, and did not say that
  a rule's interval counts on it or in what unit it is kept. So a resumed phase restarted its `every`
  rules, and a clock kept as rounded times read a nanosecond short after a restore at 60 Hz.
- 2026-11-28 Decision: a phase's clock counts whole ticks, and `phase.time()`, `Tick::in_phase()`, the
  `lasts` and the interval of each `every` rule in the phase's block all read it. A resumed phase carries
  on tick for tick, and `resume` restores nothing else. One rule each way between ticks and times: a
  count reads as the nearest `Seconds`, and a length is the fewest ticks whose time reads at least it
  (section 4).
- 2026-11-28 Items changed, each by its statement or its question, with no check command changed. WP1.1:
  clause 7 says what an interval counts on. WP1.2: clause 3 ties `phase.time()` to the tick a `lasts`
  runs out, and clause 8 is written again whole around the tick-for-tick claim, with review 3's two cases
  and a clock made by hand. WP1.3: clause 3 is written again whole as seven closed claims, among them the
  routes that must give one function the same draws, review 3's rewind case and the refusal. WP1.6:
  question 1 also asks whether a draw or a clock rests on anything a build or a call order could change.
  WP1.4, WP1.5 and WP1.7 are unchanged.
- 2026-11-28 Planner's choices in this revision, each for the owner to overturn: only a named function
  draws from `Random`; two `game.run` calls of one function at one tick draw the same; a resumed scene's
  own time starts again; a control function's draws are keyed by its player.

### WP1 phase-clock and rule-identity review fixes

- Resuming a phase keeps the elapsed tick fraction and the exact deadline. Its cadence continues from
  the saved elapsed time. The Mac tests compare each tick against an uninterrupted phase through the
  next cadence and expiry, including the 60 Hz one-second threshold and replay.
- Scheduled random streams are fixed when the scene program is built. The harness looks up those same
  streams and derives harness-only streams from the callable's type in the current build. Calling a
  rule on a discarded tick leaves no registration to affect later draws.
- A function coerced to a Rust `fn` pointer can share an address with a different function. Callers
  passing a rule that takes `Random` use the named function directly or a concrete closure, the
  existing rule forms. The SDK reports `T0204` at startup or harness admission for erased callables
  taking `Random`, including as a field of `Params`. Function pointers remain usable for rules
  without `Random`. [Mac proofs](../../../.orchestrate/evidence/GAME-SDK/WP1/)

## Design review of 28 November

- 2026-11-28 [The design review](../../../.orchestrate/evidence/GAME-SDK/design-review.md) asked for seven
  changes, all in the two contracts the diagnosis settled. Each is fixed in the design and the items.
  WP1.2, WP1.3, WP1.6 and WP2.10 changed; WP1.1, WP1.4, WP1.5 and WP1.7 did not.
- 2026-11-28 Finding 1, two functions with one path. Section 3 now refuses the pair where both take
  `Random`: at startup before either runs, and from `game.run`, by asking whether the two have one Rust
  type, with nothing of the type in a key. The promise is one version of the compiler, in section 3,
  WP1.6's question and risk 20 alike. WP1.3(h) proves the refusal, and WP1.3(i) holds draws as literals
  that pass in a debug build and in a release build, which its check now runs. Risk 21 is new.
  Rejected: a name the game writes for each rule, because it adds a word to learn; an identity from the
  Rust type, because it differs between a debug and a release build.
- 2026-11-28 Finding 2, a function pointer has no origin to check. Section 1 says where a pointer is a
  rule: in a sketch and in a test's `game.run`. A game with a `rules` module refuses one at startup,
  wherever its function is defined. WP1.3(g) keeps the sketch's outcome and WP2.10 has the checked game's.
- 2026-11-28 Finding 3, a clock taken on phase entry. Section 4 sets the clock before the phase's enter
  functions run, and asks a `lasts` function then: after the exit functions and a scene's enter functions,
  before the phase's own. WP1.2 clause 3 proves the order and what an enter function reads, and clause 8
  resumes from that clock, for a written length and a computed one.
- 2026-11-28 Finding 4, a time that is up with its action still to come. The clock is two counts, and
  `left()` is zero only inside the tick the time is up, until what follows has happened, and `None` after.
  A clock resumed with zero left has what follows happen once in the first tick; one with `None` never.
  Section 4, `PhaseClock` in R2 and `PhaseMut` in R3 now say the same. WP1.2 clause 8 tells the two
  captures apart, for `then_run` and for `then`.
- 2026-11-28 Finding 5, a save menu's read. Section 3 counts only a run inside a tick. A capture and its
  condition, like a test's `game.run`, draw as the function's first run and count nothing, so repeated
  reads of one committed world change no later draw. Section 10, `Random` in R3 and the state table say
  so, and WP13's proof list has the case.
- 2026-11-28 Finding 6, a rule asked to return an array. WP1.3 clause 3 is written again: `loot` and
  `weather` return nothing and record their draws in the world, and (c) lists the one function by every
  route with no wrapper.
- 2026-11-28 Finding 7, the wrong tick rewound. WP1.3(f) now steps, runs `weather` at the new tick and
  rewinds past that call, as `replay.rs` already does.
- 2026-11-28 Suggestion taken: a clock made by hand holds the times it was given and takes its tick rate
  when `resume` receives it (section 4 and R2), because a builder would otherwise have to guess what
  `time()` returns before a game exists.
- 2026-11-28 Planner's choices in this revision, each for the owner to overturn: two functions that take
  `Random` may not share a name; a draw is the same across builds by one version of the compiler; a
  checked game refuses a function pointer as a rule; a phase's length is fixed before its enter functions
  run; a `lasts` is never less than one tick.
- 2026-11-28 Notes for WP1's builder, moved here from the plan file to keep it short. The sources of a
  random stream the earlier rounds tried were the schedule slot, a table filled as functions were
  registered or run, the pointer's address, and `RuleStreams` keyed by `TypeId` with a `DefaultHasher`.
  A named function's type has no size and its type name is its path; a function pointer's type always
  has a size, in every build profile. The two new refusals are proved under WP1.3, and each code is
  documented as every other message's is.

## Second design review of 28 November

- 2026-11-28 [The design review](../../../.orchestrate/evidence/GAME-SDK/design-review.md) at 67838a7b5
  asked for four changes. It was the second in a row to ask, so the design left here is the one builders
  start from. WP1.2, WP1.3 and WP2.10 changed; WP1.1 and WP1.4 to WP1.7 did not.
  [What changed, what was rejected and why](../../../.orchestrate/evidence/GAME-SDK/round-12-revision.md).
- 2026-11-28 Finding 1, a function in the body of a root `fn rules()` has the module's path. The name
  `rules` at a game's crate root is now the module's alone: the check refuses anything else of that name,
  asking the compiler. Section 1, section 8, risk 21 and WP2.10's three games.
- 2026-11-28 Left out of finding 1, as an assumption for the owner: `test()` and a program Cargo built
  alone do not ask the compiler, so they are held to the name when the check next runs.
- 2026-11-28 Finding 2, a committed world with no time left and what follows still to come. A scene
  resumed with such a clock stands committed with it until its first tick, and a save taken there keeps
  it. Section 4, `PhaseClock` in R2, WP1.2 clause 8 and WP13's proof list.
- 2026-11-28 Finding 3, WP1.3(f) changed the world before its rewind. The call on the discarded tick is
  now a read-only named function, and section 13 states when a rewind reaches past a test's call.
- 2026-11-28 Finding 4, WP1.3(i) could pass through the registered stream. Its `game.run` half, and (c)'s,
  use a game whose description lists `loot` nowhere.
- 2026-11-28 Suggestion taken: WP13's pause-menu save has a capture that takes `Random`.
- 2026-11-28 Notes for builders, kept out of the plan file. WP1.3(c) and (i) are where the `DefaultHasher`
  fallback in `rule.rs` shows. For WP2.10, one way to ask the compiler is a copy of the package with one
  more root item named `rules`, which compiles only where the name was free.

### WP1 clock, random and parallel review fixes

- A phase owns two counts, elapsed and optionally remaining ticks. The new phase's length is resolved
  after the former phase and scene hooks and before its own enter functions. A captured clock carries
  the counts directly, including a zero awaiting expiry. A clock made by hand converts its durations to
  ticks at resume. Time reads round once, and phase cadence follows the elapsed count.
- A random key uses the named function's qualified path, the seed, tick and count of its prior runs in
  that tick. The registered world journals that count. Harness calls use the first-run draw and keep a
  separate note solely for rejecting two distinct functions with the same path. `T0204` refuses closures
  and pointers that take `Random`. `T0206` names both registrations of a duplicated random function path.
- The SDK's parallel query traversal uses bounded, reusable native worker mailboxes. Small queries,
  contended calls and the browser use caller traversal. Native workers receive disjoint stack-borrowed
  chunks and finish before the query releases its loans, including on panic. This narrow unsafe
  transfer avoids the recurring queue allocation observed with Rayon submission. Existing core callers
  keep their executor behavior. [Mac proofs](../../../.orchestrate/evidence/GAME-SDK/WP1/)

### WP1 full random seeds and unchanged harness edits

- The SDK mixes the full seed, qualified function name, tick and run count into the Philox counter
  origin and advances the counter per draw. The seed-17 reference draws reflect the new sequence.
  Debug and release replay guards cover the former collision between seeds 1 and 4294967296 and
  check that successive ticks do not swap the first two draws.
- A queued component replacement compares the incoming and stored encodings before staging an edit.
  An identical value keeps rewind history through both `TestGame::set` and `game.run`. A different
  encoding, including a change of sign on zero, starts a new history.
  [Mac replay and rewind proof](../../../.orchestrate/evidence/GAME-SDK/WP1/review5-WP1.3.log)

- 2026-11-28 WP11 built linked prefab declarations and startup resolution, including variants defined
  before their bases. The engine retains prefab origin and applies ownership, visibility and placement
  through the existing rule barrier. The Mac proofs cover declarations missing from the game description,
  required spawn inputs, attachment order, the numerical bound, failed-tick rollback and rewind/replay.
  The allocation guard covers repeated plain and customized prefab spawns after warming the edit queue.
  Proofs and source inspection are in [the work package record](../../../.orchestrate/evidence/GAME-SDK/WP11/index.md).
- WP11 spelling and fixture notes. Example E's prefab function, BAT, ELITE_BAT, GEM, and SHOT keep their
  spawn and definition calls. The fixture uses Appearance in place of the sprite and replaces asset,
  collision and action inputs with ordinary data. Example G's part lookup, child check and attach/detach
  calls are the same, with a Tick-driven fixture selecting the item. For the three-coordinate prefab
  placement in R2, use `.at_point(vec3(x, y, z))`. Rust methods have one arity and the two-coordinate
  `.at(x, y)` spelling stays available. Free-angle cross-target proof is scheduled in WP2.3.
- WP11 SDK-surface follow-up. Every new public item has a runnable example. The `prefabs!` example runs
  as a standalone doctest so its declarations stay in that linked game. Prefab registration uses SDK
  constructors and a private declaration list, keeping the link-time registration types off the public API.
- 2026-11-28 WP11 review fixes. The rule barrier resolves keep-world edits against the transforms that
  commit, applies retirement in structural order, and refuses attachments to retired lives. Prefab
  placement participates in ordered overrides, and startup checks account for inherited disabling.
  The Mac guards exercise both transform dimensions, diagnostics and rollback, ordered retirement,
  direct ownership lookups, and full-capacity prefab bursts. [Review repair proofs](../../../.orchestrate/evidence/GAME-SDK/WP11/review-repair.md)
- 2026-11-28 WP11 second review fixes. Spawn placement modifiers preserve the effective transform and
  placement can precede the required input. Transform replacement and removal follow attachment order.
  Detachment copies the world transform at the root, including signed zeros. Disable and enable use
  pending retirement, and tuple-part diagnostics name the owning prefab.
- Transform queries use their existing per-row scratch for the pending value, so family lookups can
  still read the rule-entry transform. Query preparation uses cached sparse hierarchy positions and
  visits unrelated rows as ordinary ranges. [Mac proofs](../../../.orchestrate/evidence/GAME-SDK/WP11/round3.md)

- 2026-11-28 WP11 third review fixes. A point changes only the position of the effective authored or
  overridden transform. Required inputs can appear in any order, across spawn overrides or in the same
  tuple, and a later value for the same component replaces its earlier value. The compiler diagnoses an
  empty or mismatched single input during type checking. Tuple and chain validation runs during code
  generation, so the guard builds game binaries for those cases.
- Both family parameters share the candidate's existing ordered live directory. They release it before
  structural edits can update its buffer. The Mac prefab-free probe measures zero directory-sized
  allocations for either parameter or the control at 32, 128 and 256 roots.
  [Proofs and source inspection](../../../.orchestrate/evidence/GAME-SDK/WP11/round4.md)

- 2026-11-28 WP1 and WP11 passed review. WP1 established rule order at the tick barrier, named random
  streams and the phase clock. WP11 established prefab registration, placement and the prefab identity
  WP13 reads when it saves an entity. [WP1 review](../../../.orchestrate/evidence/GAME-SDK/WP1-review.md)
  · [WP11 review](../../../.orchestrate/evidence/GAME-SDK/WP11-review.md)

### WP2 handoff design review of 28 November

1. Section 1, R1 and the playable Rockfall, 3D starter, Skylark and Swarm entries now use
   `.add(rules_module!(crate::rules))`. WP2.10 checks that adding that line alone repairs a game whose
   rules are already in the block. The plan's pointer assumption now applies to a checked game.
2. Section 1 binds a pass to the sources the entry point declares. WP2.10 pairs a clean marked dependency
   with a declared local module whose registered rule uses raw-float arithmetic. The check must report
   the violation or the conflicting selections and leave the game without a pass. We took the review's
   suggestion to name the shared profile and registration cases for both layouts. Only a local module
   shares its crate root with the game's other items.
3. WP2.1, WP2.4 and WP2.11 each use an anchored nextest filter for their own test module and fail on
   an empty selection. This also keeps the input guard from counting the input-mistake tests.
   In this checkout all three selected zero tests and exited 4 with `no tests to run`.

- 2026-11-28 Final WP2 handoff design review, Must Fix 1. Section 1 now gives the missing declaration
  using the rules path the game can name. WP2.10 checks the marked-package fixture with no local rules
  module. Omitting the declaration must produce a rules-check error naming `arena_rules::score` and
  showing `.add(rules_module!(arena_rules))`. Adding that line alone must pass the check and let
  `test()` start the checked game. The one-file fixture still exercises the `crate::rules` repair.
## WP2 build checkpoint

- Implemented the numbers API and additive rules profile controls, plus Space2d layer queries and straight-path sweeps. The [Mac checks](../../../.orchestrate/evidence/GAME-SDK/WP2/) passed WP2.2, WP2.3 and WP2.12, with the tested commits in their logs. The 102 rotation words also matched in Chrome and on the iPhone simulator.
- The contact tolerance is 2⁻²⁰. The diagonal unit-circle separation leaves a residual of about 3.4 × 10⁻⁸ after the rule applies the reported depth and normal. Coincident circles use positive y. The calculation and case tests are in the evidence folder.
- The external source check uses rustdoc's expanded root items to identify a root value named `rules`, including one a macro writes, and Clippy on the isolated rules sources. A source-free test startup still needs a way to know a rules module exists when none of its functions were registered. The [handoff](../../../.orchestrate/evidence/GAME-SDK/WP2-handoff.md) records the compiler probe and open work.

### WP2 portable crowd and player controls

- Action maps pack axes and button counts into the three frame axes and carry the latest headings
  and sent values in the shared action. The harness retains the admitted frames and roster changes.
  Player identity lasts one stay in a seat. Character edits and the events that describe them use
  the rule barrier and replay with the tick.
- The checked game declares its rules module at the entry point. The external source suite tests
  template, inline and separate-package layouts, source-free startup and registration refusals.
- The 10,000-body SDK crowd matched the retained fold `be13a737a8817b55` on Mac, Chrome and the
  iPhone simulator. The 64-body CPU guard compares all 40 ticks of its retained slice.
- The 256-slot default uses the 128, 256 and 512 slot calibration. Both paired release takes tripped
  the time and allocation thresholds. A process sample shows the most rule-dispatch samples in
  projectile sweeps. [WP2 evidence](../../../.orchestrate/evidence/GAME-SDK/WP2/index.md),
  [cost investigation](../../../.orchestrate/evidence/GAME-SDK/WP2/WP2.8-investigation.md).

- 2026-11-28 Design review, Must Fix 1. Section 1 resolves the game's Cargo dependency name to the
  defining library target at build time and keeps the local name in diagnostics. WP2.10 now uses
  `combat::score` from `arena-rules` and checks that adding the suggested `.add(rules_module!(combat))`
  alone passes the rules check and starts the checked game.
- 2026-11-28 Design review, Must Fix 2. Section 7 and R3 scale the existing 2⁻²⁰ factor at the two
  positions where separation is read. WP2.12 checks initial contact at the starts and the radius-0.05
  catch-up at the reported fraction, using both world positions there. WP12 inherits that rule for moves.

- 2026-11-28 Final design review, Must Fix 1. Section 1 and WP2.10 keep the one-line declaration for
  `combat`. If the separate rules library and the game target have the same Rust crate name, the
  source check and a direct Cargo test build identify both targets and give the target-name repair.
  A scratch Cargo library test printed `arena_rules::score` for both functions. Setting the game’s
  `[lib]` name to `arena_game` changed only the local function’s path to `arena_game::score`.
- 2026-11-28 Final design review, Must Fix 2. Section 7, R3 and WP2.12 bound the error at a later hit
  using the world positions and the combined distance travelled across one binary32 fraction interval.
  Initial depth uses the starting geometry. At both fractions bracketing first contact, the catch-up
  error was at most 0.00000153 against a bound of 0.00006260. With the queried circle stationary at
  the origin and the other arriving from −64, it was at most 0.00000229 against 0.00006485.

### WP2 approved rules and contact revisions

- The declaration for a separate rules package follows the game's Cargo alias to its linked library
  target. The Mac external-game guard passed with `combat`, refused the duplicate `arena_rules`
  target in the source check and direct Cargo test, and passed after the game library was renamed.
- The Mac contact guard passed the catch-up and approach-to-origin cases with the combined spatial
  and fraction tolerance. It checks the reported contact, remaining motion and exact replay.
- The Mac, Chrome and iPhone simulator runs reproduced `be13a737a8817b55` with the required witnesses.
  The paired release takes flagged tick time at 3.90–4.22 times the reference and recorded allocations
  in 26 of 72 SDK ticks per take. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP2/index.md).
- In the Example E comparison, the recorded crowd uses explicit `num(..)` factors and `.iter()` on
  spatial results. The headless arena drives a fixed population and scripted respawns with the same
  control, steering, motion sweep and pickup ordering. [Source inspection](../../../.orchestrate/evidence/GAME-SDK/WP2/revision-WP2.9-example-review.md).

### WP2 review fixes

- Mac guards passed composed player tables through seat reuse, retained both values for two departures from one seat, and observed a respawn between phase expiry rules. Activating a phase with a conflicting control refuses the change and preserves the committed world.
- Spatial queries preserve the committed pose across a refused rebuild and retry. Touching excludes its subject and the explicitly excluded neighbour. Both tick-start query routes consider only the selected layer's rows, and inverse direction runs in the portable number profile.
- The rules checker reads the declaration from the `Game` returned by the compiled entry point. The Mac external suite passed with library and single-file binary targets and refused declarations attached only to a test or a discarded game.
- All three targets again matched the retained 10,000-body fold `be13a737a8817b55`. The paired Mac cost check recorded both tripwires under load. The alternating comparison with the reviewed executable showed substantial timing variation. [Item evidence](../../../.orchestrate/evidence/GAME-SDK/WP2/index.md).

### WP2 second review fixes

- Harness input and simulated frame loss follow the previewed player identity through seat reuse. The Mac guard checks that a stale identity leaves the successor's held button, press count and scheduled losses intact.
- Mixed-shape grids deliver candidates to the exact shape predicate. The Mac guard compares closed rectangle corners and a near miss in both spatial views.
- Scene entry runs hooks and the player spawn in their written order. Lifecycle rules land roster changes before the next rule, and the Mac guards read arrivals at entry and through the scene's first tick without delivering the same event twice to the harness.
- The one-file entry probe reuses Cargo's rustc arguments and environment. The Mac external-game suite covers package metadata and an asset generated by its build script while still checking rules in isolation. [Item evidence](../../../.orchestrate/evidence/GAME-SDK/WP2/index.md).
- 2026-11-29 WP20 planned before WP2's next round. `workspace-tests` on main fails in the 2D profile guard and
  `scripts/test_game_rules.py` because `scripts/game_rules.py` gives the declaration probe ten seconds
  (`rules-entry` timed out after 10 seconds), which builders' load overruns; the same failure on the bisect's good
  commit `b2fbc38ac` shows no commit in the range caused it. The limit came in `90157b0ba`. The suite also took
  200 to 725 s of every merge's check from a cold build of `thrum` per run. WP20 removes the check's own time limits
  and makes warm runs rebuild only what each run writes fresh. WP2 keeps its items, findings and progress.

### WP20 rules check under load

- The declaration probe waits for the game to return. On the Mac the new fixture passed with an 11-second
  delay, the eight original cases passed with their assertions intact, and all 18 profile entries passed.
  [WP20.1 evidence](../../../.orchestrate/evidence/GAME-SDK/WP20/WP20.1.md).
- The external suite keeps Cargo's intermediate builds in the checkout and deletes each run's scratch
  games and final outputs. Rustdoc uses a build directory per bootstrap crate to preserve ordinary Cargo
  fingerprints. A first merge check exposed shared Cargo artifacts between concurrent fixtures. The slow
  fixture now has its own build and output directories, and suite runs in one checkout take turns with
  their shared cache. On successive Mac runs the suite took 36.58 and 35.81 seconds and the 2D profile
  guard took 4.57 and 4.58 seconds. Neither command rebuilt an engine dependency on either measured run.
  [WP20.2 compilation and load record](../../../.orchestrate/evidence/GAME-SDK/WP20/WP20.2-warm-rerun.json).

### WP2 queued admissions

- Between-tick roster edits skip seats reserved for the next tick. The Mac input guard shows the joining person keeps their identity, character and one queued press through admission and replay. An immediate bot takes the highest unreserved free seat.
- After WP20 landed, all eleven runnable WP2 items passed again, and the Example E source inspection passed on the Mac. All three targets matched the retained 10,000-body fold. The paired Mac costs flagged both the tick-time gap and warmed allocations. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP2/index.md#verification-after-wp20).

- 2026-11-29 WP12 builds typed RON content, fixed level recipes and the timed paths of followed 2D moves.
  Skylark runs its platforming rules with the SDK's default features off. The
  [Mac record](../../../.orchestrate/evidence/GAME-SDK/WP12/index.md) verifies all ten items, including the
  16-byte transform, sparse path lifetimes, sheet-independent collision reuse and replay.
  The [level guide](../../sdk/levels.md) shows the tile-map load's `.piece()` accessor and the Rust 2024
  owned return syntax for a glyph spawn that borrows rule parameters.
  The merge gate timed out when one existing prefab startup test compiled and linked four games in
  sequence. Each case now runs independently with the same fixture and diagnostic assertions.

- 2026-11-29 WP12 review fixes keep solid tile contacts on the exterior of each layer and compose
  exceptional child paths into world space. Glyph callbacks register their action maps, fixture IDs in
  initial values are resolved before play, nested records run their validators, and content accepts
  arrays, tuples and `Side`. A resource can hold and rewind a `Mark`. All ten item checks passed on the
  Mac. [Review-fix evidence](../../../.orchestrate/evidence/GAME-SDK/WP12/review-fixes.md)

- 2026-11-29 WP12's glyph and content checks timed out before their linked fixtures could run on the
  Mac. The test helper now strips symbols from disposable executables, and the content check uses
  one executable for all startup refusals. The raw-float diagnostic runs separately with metadata
  only. The unchanged Nextest commands passed in 0.477 s for
  [WP12.2](../../../.orchestrate/evidence/GAME-SDK/WP12/WP12.2-launch-fix.log) and 0.503 s for
  [WP12.3](../../../.orchestrate/evidence/GAME-SDK/WP12/WP12.3-launch-fix.log), excluding the Cargo build.

- 2026-11-30 WP12's second review fixes make rays enter a tiled wall at row and map joins, with
  tangential travel along an exterior face still clear. Startup checks fixture IDs in compiled prefab
  defaults and nested parts before any consuming rule. RON accepts quoted marks, layers, parts and
  bounded text. Misspelled enum values now suggest the nearest declared variant. WP12.3 and WP12.6
  passed their original commands on the Mac. [Second review evidence](../../../.orchestrate/evidence/GAME-SDK/WP12/second-review.md)

- 2026-11-30 WP12's third review fixes select an exposed tile face for rays that start at a row join
  or enter it diagonally. The Mac guard compares both ray APIs with an equivalent rectangle, including
  contact fraction, normal, approach speed and an actor behind the wall. A RON checkpoint also supplies a
  `TickNumber` and a `Rot3` to a rule. All ten windowless item checks passed on the Mac.
  [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP12/index.md#third-review)

- 2026-11-30 The WP12.3 startup guard reuses the Cargo-built test executable in a fresh process.
  It checks the same refused RON prefab, untaken ID, and valid and invalid prefab values without
  compiling or linking a game inside Nextest's per-test limit. The standalone `ids!` doctest checks
  that an untaken ID registers automatically and is refused during startup.
  [Mac evidence](../../../.orchestrate/evidence/GAME-SDK/WP12/index.md#startup-timeout)

### 2026-11-30 · WP12 diagnosis after four reviews

- In [review 1](../../../.orchestrate/evidence/GAME-SDK/WP12-review-1.md), a row's lower
  edge stopped a box climbing the wall (WP12.6), and an internal row face gave a circle too little
  penetration depth (WP12.7). WP12.3 omitted the nearest field name. The other defects concerned a
  scaled child's teleport, the sole action reader in a glyph, startup fixture IDs, nested validation,
  content field types and storing a mark. All nine original probes passed on the second build.
- [Review 2](../../../.orchestrate/evidence/GAME-SDK/WP12-review-2.md) found a ray missing the wall at a join,
  a fixture ID missed in prefab defaults and a missing spelling suggestion for an enum value.
  In [review 3](../../../.orchestrate/evidence/GAME-SDK/WP12-review-3.md), the outside ray worked,
  but starting at the face still missed. A diagonal arrival also inherited a row normal and the wrong
  approach speed. The prefab and enum probes passed. Each content repair admitted the last reported types.
- In [review 4](../../../.orchestrate/evidence/GAME-SDK/WP12-review.md), both earlier ray defects
  were fixed. The reviewer's comparison of 200 rays and sweeps differed only at two optional corner grazes. Nine items
  passed, including the platformer. The outstanding one-way failure has a separate cause. Four adjacent
  one-way cells already compile to a single top face. At x = 34 the y-only starting scale in
  `Segment::fixed_contact` rejects the returned centre y = 1.4999981 as below it.
  `Moved2d::on_floor` reads a fresh resting query, so both that query and the next downward move lose it.
  The diagnosis reran the third review's rays and the fourth review's ledge and Time-row probes on this checkout.
- **WP12.6** previously checked a one-way arrival at an exactly representable height. It now follows
  the reported endpoint through resting contact and a second downward step for both mover shapes. The
  original fixed and mixed query suite stays in the item.
- **WP12.11** adds the missing proof that splitting a solid into tiles preserves its exterior.
  `Built::map` coalesces horizontally. `Level2d::hits` gets candidate contacts per run before
  `Region` reconstructs the exterior, which left separate decisions for a box, a point ray at zero
  and a later arrival. Section 7 puts exposed spans in the built collision and retains per-cell
  overlap identity. A bounded seeded comparison uses one rectangle as an independent reference for
  the partitioned wall. WP12.7's passing depth and concave-corner guards remain applicable.
- **WP12.12** brings the repeated outside finding into WP12. Sections 2 and 10 already promise the
  field types, and WP12 delivers the public content reader. Review 1 found the array, tuple and `Side`.
  Review 2 found `Mark`, `Layer` and bounded text. Review 3 found `TickNumber` and `Rot3`. Review 4
  found `PhaseClock`, `Timer` and `Cooldown`. The field readers were added independently after each review. The new item reads
  the repaired families and the complete Time row, including the three current T0601 refusals.
  WP12.3 keeps its original startup and refusal proof. WP8's reference check accounts for the full
  field table once later SDK types exist.
- Example D and the approved SDK design already require a hero to stand on the landed face and a rule
  to read typed content. The new proofs use the existing headless SDK and the fixed-collision work
  authorised by GAME-SDK seam ruling 1. They add no prerequisite in another module.

- 2026-11-30 WP20 closed on its [item checks](../../../.orchestrate/evidence/GAME-SDK/WP20/check-fixed-items.json).
  The [WP2 review](../../../.orchestrate/evidence/GAME-SDK/WP2-review.md) passed after WP20 landed.
  WP12 uses the contact tolerance established by WP2.12 for both initial and reported contact.

- 2026-11-30 WP12 compiles the exposed solid tile spans and convex corners into the fixed sweep
  index. Compilation visits neighbouring runs for four faces per run, joins collinear spans and
  retains one entry per exposed feature. The run index still resolves initial penetration and
  preserves authored cells for overlaps. On the Mac, the seeded rectangle comparison matched all
  three layouts across 32 paths each for rays, boxes and circles.
- Both shapes stayed supported after landing on the one-way platform and from the near-contact
  start. An SDK rule read the full Time row and the reviewed field types from RON and a fixture.
  All twelve item commands passed. [Mac evidence](../../../.orchestrate/evidence/GAME-SDK/WP12/index.md#twelve-item-revision)

- 2026-11-30 WP12's finite face sweep checks the later crossing when initial contact misses the span.
  Fixed impacts use the surface to place a resting endpoint. A convex corner uses the representable
  contact position for its normal, and rounding in a projected tangent no longer cuts the remaining
  travel short. Mac guards cover one-way edge entries and misses, long solid-floor drops, and mirrored
  circle slides on a whole map, split maps and an authored rectangle.
  [Target results](../../../.orchestrate/evidence/GAME-SDK/WP12/index.md#fixed-contact-and-corner-travel)

- 2026-11-30 Ten runtime fixture cases timed out while linking under load and passed on the serial retry. WP21 takes their per-test compile cost out of the fast path before WP12 resumes.
  WP12's split at `0003c3417` and stripping at `4c00d3c30` still leave a fresh link inside each
  timed case.

- 2026-11-30 WP21 design review, Must Fix 1. The first-attempt guard now covers all fifteen
  linked games identified across the two workspace runs. It adds the next-rule child visibility
  case and the four T0210 startup cases for a defined sibling, an unused block, a base and a part.
  The design and WP21.1 retain their existing assertions and isolate incompatible prefab declarations.

- 2026-11-30 WP21 moves the linked game builds ahead of Nextest while keeping the fifteen
  `thrum::it` cases and process-wide declarations isolated. All fifteen passed on their first
  attempt on the Mac under builder load. After moving the executable sources beside the integration
  test directory, all fifteen still passed and the slowest took 3.507 seconds.
  [Mac evidence and assertion review](../../../.orchestrate/evidence/GAME-SDK/WP21/index.md)

- 2026-11-30 WP12's two-sided segment rays keep the normal of the face they cross.
  Character movement compares the speed retained by each feasible projection, so a nearly
  perpendicular landing still travels along the face. Public SDK regressions verify both
  segment endpoint orders and the analytic landing endpoint and velocity on the rectangle,
  whole map and split maps. All twelve item checks passed on the Mac.
  [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP12/index.md#entered-segment-faces-and-near-perpendicular-landings)

- 2026-11-30 WP12 resolves every approaching contact at the first impact fraction using the
  same incoming leg. At a simultaneous floor and wall arrival, the move reports both contacts
  and removes both inward velocity components, including at tick end. The public SDK guard and
  the reviewer's standalone probe passed for both shapes and both recipe orders. All twelve
  item commands passed on the Mac.
  [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP12/index.md#simultaneous-floor-and-wall-impacts)

- 2026-11-30 GAME-SDK WP3 reached `4d46734eea74` on `build/game-sdk` with its nine executable item
  checks passing. Skylark styled the hero through a single-pose frame row. WP3.10 needs the cooked
  hero on the GPU's paired-pose path, which depends on RENDER-2D WP7.
  [Handoff and target evidence](../../../.orchestrate/evidence/GAME-SDK/WP3-handoff.md)

- 2026-11-30 [Design review](../../../.orchestrate/evidence/GAME-SDK/design-review.md), finding 1.
  WP3.10 now follows an opaque black marking through a dropped flash start, a lit submission and expiry,
  with one-picture scale and offset on the moving sprite. RENDER-2D WP7 supplies all four values on the
  retained draw and treats a transformable row as near across its layer for ordering. Section 9 describes
  the SDK's side. The WP3 design table now names WP7 to match the scheduled dependency.
- 2026-11-30 Finding 2. Section 9 uses tree setters for value edits and permits a replacement tree for
  sibling changes. WP6.6 checks selection by key after reordering. WP6.7 follows the live router's focus
  on B through insertion, discard and submission to the award for B.
- 2026-11-30 Finding 3. Example A opens the result as a modal with Play again as its only button.
  WP6.8 and WP6.9 require Enter from initial focus to take a scored run back to play at zero.
- 2026-11-30 Finding 4. WP4.4 and WP4.5 compare the lit granite and its cast-shadow outline at two
  decorative turns with fixed camera, Sun and world transform in the existing Mac and Chrome sequences.
### WP3 checked rules and 2D play

- Rockfall and Skylark share the SDK launch path. The external fixture used Cargo alone
  to build two variants of the same checked rules and observed 11 and 21 at the first tick.
  A build containing a file read refused startup even after the source was restored.
  The fixture pins Thrum's vendored wgpu crates in .cargo/config.toml because the upstream
  crates lack the Metal hooks linked by thrum-render.
  [Checked play](../../../.orchestrate/evidence/GAME-SDK/WP3/checked-play.log)
- The attributed Rockfall shot retained SDR bytes from Metal submission 44 at tick 45.
  The PNG decodes to the same bytes. Skylark's entered Level contains foundry.
  The warmed allocation comparison ran 120 ticks and 120 submissions per path on an M3 Max.
  Both tick paths made 2,427 allocation calls. The SDK frame path made 23,321 and the
  engine frame path made 23,322.
  [Shot](../../../.orchestrate/evidence/GAME-SDK/WP3/offscreen-proof.md)
- Proposal for the RENDER-2D interface. The world-sprite writer accepts both poses but
  runs when a publication changes. The sampled frame callback has the host's actual
  alpha and varies a cooked sprite's clip, tint and visibility on each picture. Its
  frame rows accept a single pose. Give 2D frame preparation an additive way to apply
  picture-local appearance to retained sprite rows. The SDK can then supply the poses
  through the existing extraction path and apply the picture's appearance after frame
  callbacks. Keep the stable sort and submitted-output contract.
- RENDER-2D WP7 now carries Skylark's cooked hero in a retained row with both published poses.
  The SDK submits each picture's clip, tint, flip, visibility, flash, scale and offset at the
  alpha the frame function read. Adjacent publications reuse unchanged row conversions, and
  unchanged level recipes reuse tile rows.
- The Apple M3 Max Metal fixture discarded the picture that started the flash. Its next
  T2 submission showed a white marking on an 80 × 80 px silhouette with a shifted pivot.
  At 0.31 s the following submission showed the black marking and the base 40 × 40 px
  geometry at the newly interpolated pivot.
  [WP3.10 proof](../../../.orchestrate/evidence/GAME-SDK/WP3/sprite-appearance-proof.md)
- Refreshed Metal and Chrome gameplay captures through the public SDK launchers. The Mac live input
  check records actual pointer transitions, and the fixed take records the live sheet edit. The
  Chrome resize captures return to the same checkpoint at both extents.
  [Metal play](../../../.orchestrate/evidence/GAME-SDK/WP3/metal-proof.md)
  · [Chrome play](../../../.orchestrate/evidence/GAME-SDK/WP3/chrome-proof.md)

### WP22 compile-error fixtures

- 2026-12-01 The fixture compiler passes dependency paths through a response file created for each invocation.
  WP22.1 passed on the Apple M3 Max with a test-owned Cargo build tree. All six diagnostic cases passed before
  and after adding 6,363 stale directories. The 16 rustc launches used 9 or 10 arguments and 532 to 548 raw
  argument bytes in both runs. The full argument vectors matched after normalizing scratch filenames.
  [Mac proof](../../../.orchestrate/evidence/GAME-SDK/WP22/fixture-arguments.log)

### WP3 review follow-up

- Rules receipts refuse source-selecting module attributes in bare Cargo. Scene entry synchronizes the input context before sampling. Frame queries read published components and sampled 2D poses. Hosted event delivery keeps a bounded ring, handles replacement ticks after rewind, and includes the initial arrival once. The empty-sheet transition refreshes the generated catalog. [Screen checks](../../../.orchestrate/evidence/GAME-SDK/WP3/screen-proof.md) · [Rules receipt](../../../.orchestrate/evidence/GAME-SDK/WP3/checked-play.log) · [Catalog](../../../.orchestrate/evidence/GAME-SDK/WP3/check-catalog.log)
- Skylark dresses the hero from published floor contact, velocity and facing. Metal and Chrome captures show the airborne clip through descent and a separate landing pose. A Chrome launch selected Foundry at startup. [Metal](../../../.orchestrate/evidence/GAME-SDK/WP3/metal-proof.md) · [Chrome](../../../.orchestrate/evidence/GAME-SDK/WP3/chrome-proof.md)
- Metal proved the retained flash and a sparse update with one moving slot, two stationary neighbours and two loaded tile layers. The engine comparison ran the actual Rockfall starter and a separate direct engine scene with equivalent motion. Extra tick allocations were concentrated in spawn and despawn. The proof records the workload, load and counts. [Retained sprite](../../../.orchestrate/evidence/GAME-SDK/WP3/sprite-appearance-proof.md) · [Offscreen and allocations](../../../.orchestrate/evidence/GAME-SDK/WP3/offscreen-proof.md)

### WP3 pause and event review follow-up

- Screen input now follows the restored pause before it samples another key. The hosted clock applies the restored pause at the current observation, and the host republishes the restored tick for drawing. Headless checks cover both pause directions and replay. Metal submitted the restored endpoint in both directions. Held steering continued from playing tick 17, and paused tick 40 held until Escape. [Input](../../../.orchestrate/evidence/GAME-SDK/WP3/round3-input-proof.md) · [Metal rewind](../../../.orchestrate/evidence/GAME-SDK/WP3/round3-rewind-proof.md)
- The incoming frame receives the events from its own scene entry, including both current character identities when a player joins on the transition tick. The cursor saves the restored event totals before replacement ticks can overrun the ring. At 4 Hz a replacement branch delivered four events with three missed. [Frame events](../../../.orchestrate/evidence/GAME-SDK/WP3/round3-events-proof.md)

- WP3.7 now drives Skylark's scripted Tab taps from acknowledged cursor transitions inside the Mac window. The verifier needs only window activation. The configured Metal check recorded both games presenting, Skylark acquiring, releasing and reacquiring the real pointer, and both T2 capture modes passing. [Mac proof](../../../.orchestrate/evidence/GAME-SDK/WP3/window-local-metal-proof.md)

### WP3 checkpoint, pointer gesture and catalog review follow-up

- The following rig now holds its view while the seat has no character and cuts to the replacement at its first submission. The frame query keeps cut notification separate from interpolation and tells every frame function once, including across a multi-commit gap. Metal verified the empty view, centred replacement and resumed damping. The public harness verified both callbacks and the rewind/replay seam. [Review fixes](../../../.orchestrate/evidence/GAME-SDK/WP3/review5-must-fixes.md)
- The refreshed Chrome proof brings the native window forward before a gesture and awaits the real pointer-lock acknowledgement. Both games passed the current Chrome run and the Metal captures were refreshed. [Chrome](../../../.orchestrate/evidence/GAME-SDK/WP3/review5-chrome-proof.md) · [Metal](../../../.orchestrate/evidence/GAME-SDK/WP3/review5-metal-proof.md)

- A following camera now retains teleports through intervening commits and discarded pictures until a picture submits. Metal and Chrome submitted the cut after three commits with the newest tick's cut flag clear, then resumed damping. [Metal](../../../.orchestrate/evidence/GAME-SDK/WP3/review4-metal-proof.md) · [Chrome](../../../.orchestrate/evidence/GAME-SDK/WP3/review4-chrome-proof.md)
- The browser reads the current context from the screen when a gesture arrives. A click in Skylark's menu before the first grab delivered both edges and made no lock request. The catalog CLI now points to the exact invalid frame-list entry, even when its spelling names a valid clip earlier in the file. [Pointer](../../../.orchestrate/evidence/GAME-SDK/WP3/review4-pointer-proof.md) · [Catalog](../../../.orchestrate/evidence/GAME-SDK/WP3/review4-catalog-proof.md)
- The clean Chrome verifier found that a full damping step could miss the cut pose by one `f32` step. A cut now assigns the sampled centre directly. Chrome passed the unchanged exact check at both viewport sizes. Both targets submitted the camera cut after three commits and resumed damping on subsequent movement. [Metal](../../../.orchestrate/evidence/GAME-SDK/WP3/verifier-fix-metal-proof.md) · [Chrome](../../../.orchestrate/evidence/GAME-SDK/WP3/verifier-fix-chrome-proof.md)

### The first outside game's requirements (2 December 2026)

- 2026-12-02 User, as the swarm-survival game's session relayed it: "when we miss something we'd expect a mature trend leading game engine to provide then we give that as a requirement to thrum to support. We're going to build out and harden thrum through this work. It's a dog fooding exercise." And: "We want thrum to have an amazing developer experience for people building games. how should thrum be packaged for them in 2026 if we look towards trend modern leading game engines as examples." And, of co-op: "let's get this hosted". They are decisions O9 to O11.
- 2026-12-02 Planned the game's nine requirements, R1 to R9, from its `ENGINE-FEEDBACK.md` at its commit `78d7bf6`, which read the engine at `6231b5423`. The design carries them in [what the first outside game asked for](DESIGN.md#what-the-first-outside-game-asked-for). R1 to R5 and R7 to R9 are this module's, with R9's mix in `AUDIO` WP5. R6 is a new module, [`MATCH-HOSTING`](../MATCH-HOSTING/DESIGN.md).
- 2026-12-02 New work packages WP23 to WP30, with items for WP23 and WP24. One item added to WP6, WP6.10, for the `ui` feature, the `top-down` template and the book's chapter. WP3's items are untouched.
- 2026-12-02 Reordered for that game: the tool, the crate made ready to publish, the interface, saves, the match, the simulator, hosted play, export, the book, sound, the dev link and its tools, pads, then the 3D work packages. WP4 is parked with its items as approved, because it waits for `RAY-TRACING` WP6 and `MESH-SHADING` WP3, which have not started, and work packages run in order.
- 2026-12-02 Planner's findings. `thrum` on crates.io is another project's crate (a terminal mail client, 0.0.6), so the library keeps the name and the package's name is a setting. The engine builds against patched copies of two wgpu crates through a `[patch]` that no dependency can pass on, so a published `thrum` must build on the released crates, with the pinned backend an opt-in the templates carry. The workspace has no licence file and `publish` is off: both stay so, and publishing is the owner's.
- 2026-12-02 Planner's decisions. The command is `thrum`, one installed tool with no engine checkout and no Python, and `cargo play` stays an alias for the same code until WP10. Code reloads by a rebuild and a restart that hands the new program the old world's image. One dev link serves the tools page, `thrum mcp` and the reload, and what it changes in the world enters as input at a tick. The tools open as a page beside the game. An invite code arrives by a link, a paste or a launch argument.

### Design review at `276f10e16f2c`: twelve Must Fix findings (2 December 2026)

- 2026-12-02 Review asked for changes. Each finding is settled in the design and the items. WP23.2 to WP23.5, WP24.2, WP24.3 and WP6.10 are rewritten, and no Done or started work package changes. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Finding 1, a `cargo play` remedy passing WP23.5. [The tool](DESIGN.md#the-tool) now judges a command by whether a maker outside the checkout can run it. WP23.5 fails any mention of `cargo play` in the SDK's messages, the templates, `docs/sdk/` and `docs/SPRITE-SHEETS.md`, with a planted control, and names T0613's remedy.
- 2026-12-02 Finding 2, a registry tool that writes an unusable game. WP24.2 installs `thrum-cli` from the local registry, makes the game with it, and reads Cargo's sources for the engine line the template wrote. The template's line for a tool built from a packaged release is in [the tool](DESIGN.md#the-tool).
- 2026-12-02 Finding 3, two proofs ahead of their features. WP27 no longer proves sound, and WP18 proves the web export heard. Local settings, with `Screen<T>` and their storage, are built in WP18 for `Mix`, and WP28 keeps the panel's side and the admitted edit. WP27's check for dev-link code in an export moved to WP28, for the same reason.
- 2026-12-02 Finding 4, a rule-only component the inspector cannot read. [The dev link](DESIGN.md#the-dev-link) reads by a committed read, between ticks from the world as last committed, as a save's capture does, and no longer from published pages. Nothing is copied with no request standing. WP28's readback uses a cooldown no frame function names.
- 2026-12-02 Finding 5, a reload into the wrong phase. The shape a reload compares now holds every name the image keeps as a number: scenes, each scene's phases, and prefabs with their variants. A changed order restarts in the scene. WP30's proof inserts a phase before the running one, and changes a rule's body inside it.
- 2026-12-02 Finding 6, two owners for a setting over the dev link. A local setting stays its screen's and is in no recording. A shared setting goes from the machine whose screen may send one, the lowest seat's under a host with no window, by the panel's path. WP28's proof covers both, and a dev edit refused under that host.
- 2026-12-02 Finding 7, no source for a windowless picture. `thrum mcp` with no window is the offscreen game `thrum shot` starts, kept running and stepped by the link, and not `game().test()`. A picture's reply names its committed tick. WP28's proof ties the picture to the entity read at that tick.
- 2026-12-02 Finding 8, a game that links the interface whenever it draws. WP6.10 reads the closure under three feature sets, with `play` on and `ui` off among them, and its check builds that set.
- 2026-12-02 Finding 9, a restart that always returns to the launch scene. A game the tool started tells it each scene entered and its value, and the restart uses the latest. WP23.2 and WP23.3 save a rule after play has left the launch level. WP7's proof adds the simulator's restart and WP30's adds its reload.
- 2026-12-02 Finding 10, no start for the recording after a reload. That recording holds the image whole, with its shape, in place of the seed, scene and starting values. [Section 13](DESIGN.md#13-tests-without-a-window-recordings-and-pictures) says so. WP30's proof replays it alone under the rebuilt rules through a later input.
- 2026-12-02 Finding 11, a version check not wired to the commands. WP23.4 runs `run`, `run --web`, `check` and `shot` through the tool's entry point, and asserts the refusal before any cook, write or build, with a control that proceeds.
- 2026-12-02 Finding 12, a pinned backend that selects the portable path. WP24.2 reads the running game's capability record: `metal-shader-passthrough` and `metal-pipeline-archive` admitted with the pin, neither without.
- 2026-12-02 Assumptions added to the plan: a reload keeps the world only while scenes, phases and prefabs keep their order; a session with no window is drawn offscreen and needs the GPU; a host with no window takes no dev edit.
- 2026-12-02 Glossary: proposed "committed read", and the dev link's entry now says it reads by one.

### Design review at `9eaf1825f0f6`: six Must Fix findings (2 December 2026)

- 2026-12-02 Review asked for changes a second time, so this revision is approved as left and no reviewer reads it before building. Each finding is settled in the design and the items, and checked against its finding by the planner. WP23.2, WP23.3 and WP24.3 are rewritten, and no Done or started work package changes. The review had no Suggestions. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Finding 1, a restart that loses a scene value `--scene` cannot write. [The tool](DESIGN.md#the-tool) now carries the scene's value in the portable `Data` encoding the world holds it in, and no longer as RON. WP23.2 and WP23.3 restart into a scene whose fields hold a game's own `Data` enum and read it back. WP7's and WP30's proofs do the same.
- 2026-12-02 Finding 2, a paused session asked to show an edit before a tick admits it. [The dev link](DESIGN.md#the-dev-link) says a change is in the world once its admitting tick commits: a paused game steps one paused tick for it, and the reply names that committed tick. A picture's reply now gives the submission, the two committed ticks the frame lies between and the fraction. A session with no window draws at its newer tick. WP28's proof reads the edit at its committing tick, and compares a windowed frame by the fraction.
- 2026-12-02 Finding 3, a second recording the rebuilt game must refuse. [Code that reloads](DESIGN.md#code-that-reloads) starts the new recording from what the rebuilt game entered: the image where it was installed, and a recording from the start of the scene entered where it was refused. [Section 13](DESIGN.md#13-tests-without-a-window-recordings-and-pictures) agrees. WP30's proof replays the second kind through an input after the restart.
- 2026-12-02 Finding 4, a restart into a scene the edit removed. The rebuilt game enters the scene it was handed only where it has that name with those fields. Otherwise it enters the scene it declares first, and the tool prints one line with a code saying which scene it could not return to and why. WP23.2 renames the scene and adds a field to it, and WP30's proof renames it.
- 2026-12-02 Finding 5, a phase proof that failed a correct restart. The claim is bounded to the handoff: the same shape resumes the phase with its clock, and a changed one reports the mismatch and enters the declared starting phase with a fresh clock. WP30's proof reads the new program before it steps a tick, then plays on into the added phase.
- 2026-12-02 Finding 6, Chrome proved only with the Mac's opt-in. [One crate](DESIGN.md#one-crate-with-versions-and-features) says the pin is the Mac's alone and the web commands ask nothing of it. WP24.3 runs the registry tool's game in Chrome as the template wrote it and again with one engine line and no `[patch]`.
- 2026-12-02 The reload's shape now includes each scene's field layout, because the image holds the running scene's value.
- 2026-12-02 The plan's reload assumption now also names each scene's fields, and says a restart whose scene the edit took away starts in the first scene and says why. A dev edit to a paused game being admitted in one paused tick is the design's, in [the dev link](DESIGN.md#the-dev-link), and is not a plan assumption.
- 2026-12-02 `AUDIO`'s WP5 design review, Must Fix 5 and 3, reached [layers and saved sounds](DESIGN.md#layers-and-saved-sounds). Agreed with `AUDIO`: a layer's constant is its place in the `Music(..)` list and its name is the recording's file name; a save that keeps the list of names is heard in the running game with each layer's volume kept; a save that changes the list is a saved catalog, so the game is built and restarted and the old music plays until then, and `AUDIO` refuses such a replace beneath. A volume said again every frame restarts no fade. WP18's proofs gain both. No item changed: WP18 has none yet. [Review](../../../.orchestrate/evidence/AUDIO/design-review.md)

### The same review, read again before its next reviewer (2 December 2026)

- 2026-12-02 The round limit approved the revision above unread, and `AUDIO`'s revision then changed this design, so it waits for a design review again. Each of the six findings was checked against the files as they stand and is settled where the entries above say. This turn closes what those fixes left open beside them. WP23.2 is rewritten, and no Done or started work package changes. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Findings 1 and 4, a value the restart could still misread. [The tool](DESIGN.md#the-tool) now says a layout reaches to the bottom of a type, as the schema identity every `Data` type has does, so an enum that gained a variant is a changed scene. The rebuilt game returns to a scene only where its name, that layout and every content record its value names still stand, and otherwise starts in its first scene with a line naming which of the three failed.
- 2026-12-02 WP23.2's restart edits are now four: a rule's constant, a variant written in ahead of the one the value holds, the level's content file renamed, and the scene renamed. A top-level field added is dropped, because a reader that compares only the scene's own lines refuses it too.
- 2026-12-02 Finding 5, a handoff nothing could read. WP30's proof read the new program "before it steps a tick", and nothing holds a windowed game there. [Code that reloads](DESIGN.md#code-that-reloads) now says the link stays up across the handoff, and the proof compares a watch's answers from the old program and the new by the game's tick, which holds at whatever tick the first answer comes.
- 2026-12-02 Finding 2. [The dev link](DESIGN.md#the-dev-link) said a moved thing is drawn at neither read's place, which is false at a fraction of one. It now says the newer place only at one, and that a dev edit to a place marks no `teleport`, so WP28's windowed comparison has one answer.
- 2026-12-02 The note WP23 starts from still said the restart was proved between the template's two levels. It now says the proof adds the scene WP23.2 names. The plan's reload assumption says the first scene is entered wherever the edit left no way back.

### Design review at `7cfdf60a4`: seven Must Fix findings (2 December 2026)

- 2026-12-02 Review asked for changes. Its first five findings are the five of the review at `d954d11e4`, which the revision before this one did not answer, because it answered the six-finding review before that. All seven are settled here in the design and the items. WP23.2, WP23.3 and WP24.3 are rewritten and WP23.7 is new, and no Done or started work package changes. The review had no Suggestions. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md) · [The five, as first written](../../../.orchestrate/evidence/GAME-SDK/design-review-27.md)
- 2026-12-02 Finding 1, a dead handle given a new referent. [Section 2](DESIGN.md#2-the-world-entities-components-resources-and-prefabs) now says a world gives each handle once. [The tool](DESIGN.md#the-tool) is told a fourth thing at each scene entry: the world's two counts as they stood there, entity handles given and scenes entered. The rebuilt game starts its world from them, so a carried `Entity` or `OfferId` names nothing and no spawn is given its number. [Section 13](DESIGN.md#13-tests-without-a-window-recordings-and-pictures) puts the counts in a recording from the start, so WP30's second recording replays the same handles. WP23.7 and WP23.3 carry the first handle the run gave and read it dead after the returned scene spawns. WP30's proof reads the same in the rebuilt game and in the replay.
- 2026-12-02 Finding 2, a prefab the scene's value names, renamed. The restart's third condition is now that the value reads whole with every name in it standing: a `Prefab<N>` the game no longer declares fails it as a missing record does, and the game starts in its first scene with a line that names the field. WP23.7's fourth edit renames the prefab.
- 2026-12-02 Finding 3, an image installed with a removed record's ID. [Code that reloads](DESIGN.md#code-that-reloads) now visits every content ID the image holds before installing it, as startup visits starting data. One with no record refuses the whole image, the tool names the record and what held its ID, and the game restarts by the restart's own checks. The recording is of the second kind, from the scene entered. WP30's proof keeps a record's ID in a resource and renames the record.
- 2026-12-02 Finding 4, a fresh clock promised to a scene that resumes one. The reload no longer says what phase a refused image leaves. The entry is an ordinary scene entry and section 4 alone says what it does, a `PhaseMut::resume` in an enter function included. WP30's proof keeps the three-phase scene, whose entry resumes nothing, and adds a scene that resumes a phase and a clock from its value.
- 2026-12-02 Finding 5, two committed worlds for one paused edit. [The dev link](DESIGN.md#the-dev-link) no longer says every other value stays where it stood. The paused tick commits the edit, landed before the tick's first rule, together with what the marked rules did. Game time stands still. Reads, pictures, the recording and its replay give that one world. WP28's proof reads the counter one higher, with the game's tick and a timer unmoved, and replays it.
- 2026-12-02 Finding 6, a music proof that ended before the new catalog was used. [Layers and saved sounds](DESIGN.md#layers-and-saved-sounds) gives the SDK the check when a track is added to a mix: the catalog's layer names against the names `AUDIO` reads back in order, refused at startup on a difference. WP18's proof goes on in the rebuilt game's output with three recordings told apart by pitch, raises the inserted one and then boss through its new constant, and plants the old two-layer track as the control. `AUDIO`'s files are unchanged.
- 2026-12-02 Finding 7, a source check that refused the generated game. WP24.3 now applies the restriction to every package the game depends on and names the game as the graph's one local package. The design's three sentences that said "no path" of the whole graph say the same.
- 2026-12-02 WP23.2 held the Mac's first run and the whole restart proof in one statement. The restart proof is now WP23.7, written from what it claims, with its own check argument, `restart`. WP23.2 keeps the first run and the `2d` game's plain restart.
- 2026-12-02 Assumptions in the plan: a reload keeps the world only while every record it names still exists; a restart returns to a scene only where every record and prefab its value names exists. A carried handle staying dead, and a dev edit under a pause running the marked rules once, are the design's, in [the tool](DESIGN.md#the-tool) and [the dev link](DESIGN.md#the-dev-link), and are not plan assumptions.

### Design review at `2bf2ee5f0814`: two Must Fix findings (2 December 2026)

- 2026-12-02 Review asked for changes a second time running, so this revision is approved as left and no reviewer reads it before building. Both findings are settled in the design and the items, and each fix was checked against its finding by the planner. WP23.3 and WP23.7 are rewritten, and no Done or started work package changes. The review had no Suggestions. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Finding 1, an image admitted with a map or a typed prefab the rebuilt game cannot rebuild. [Code that reloads](DESIGN.md#code-that-reloads) no longer admits an image on its shape and its record IDs alone. Before it installs anything the new program reads the image whole with its own readers and builds the level from the image's recipe. Three kinds of name must come through: a content record's ID, a map the recipe names by its record and field, and a `Prefab<N>` with what it asks of its spawn. One that does not refuses the whole image, the tool's line names it and what held it, and the game restarts by the restart's own checks with a recording from that entry. An image that comes through whole is installed.
- 2026-12-02 Finding 1, the same reader at a restart. [The tool](DESIGN.md#the-tool) says a `Prefab<N>` in a scene's value stops the reader where the game declares that name asking something else, as where the name is gone.
- 2026-12-02 Finding 1, WP30's proof. It gains a level record of three maps with the last taken out, and a resource of type `Option<Prefab<()>>` whose prefab comes to ask for a registered component. Each gives no image, a line naming what is gone and its holder, a playable ordinary entry and a recording of the second kind that replays. The first reload, of a rule's constant, now runs with two maps loaded and a resource holding a record's ID and a prefab, and keeps them: it is the control.
- 2026-12-02 Finding 2, a carried `LevelPiece` or `Player` given a new referent. [Section 2](DESIGN.md#2-the-world-entities-components-resources-and-prefabs) now says a world gives each name it counts out once, and names the four: `Entity`, `LevelPiece`, `OfferId` and `Player`. The tool is told all their counts at each scene entry, level pieces given and each seat's joins beside the two it had, and the rebuilt game starts from them. [Section 13](DESIGN.md#13-tests-without-a-window-recordings-and-pictures) puts the same counts in a recording from the start, so its replay gives the same names. Sections 5 and 7 say a seat's count and a piece's name are never given again.
- 2026-12-02 Finding 2, who is seated after a restart. The rebuilt game seats the person at this machine in the first seat as the stay that seat's count already names, so their `Player` is still `Here`. Every other seat starts empty with its count kept, so a bot or a guest the old run seated is `Gone` and whoever takes the seat is a later stay. The review asked only that a departed player stay gone. Keeping the person playing is the planner's choice, and is an assumption in the plan.
- 2026-12-02 Finding 2, the proofs. The scene WP23.7 adds now carries six fields: the `LevelPiece` of the first thing the run added to its level and the `Player` of the first bot the run added and removed, beside the four it had. By the end of its first tick it has added a rectangle and a bot. After the restart `remove` given the carried piece returns `false` with the rectangle standing, the carried player reads `Gone` with the scene's bot under another `Player`, and the person playing is the `Player` they were. WP23.3 reads the same in Chrome. WP30's proof reads the same in the rebuilt game and again in the replay of its second recording.
- 2026-12-02 Assumptions in the plan: a reload keeps the world only while every record, level map and prefab it names is there as named; a prefab that asks something else of its spawn counts as gone at a restart; the person playing keeps their `Player` through a restart and everyone else the old run seated is gone.
- 2026-12-02 From the design review of `MATCH-HOSTING` (review 1, findings 1, 3, 4 and 9), design only, no item changed. [Hosted play](DESIGN.md#hosted-play-and-invite-codes): a create carries the rule-set identity and nothing else, and the seat count is `Multiplayer::players`, built into the host, which admits or refuses as full; the service's refusals are listed with the lobby's line for each. `thrum serve` keeps the whole launch contract: it binds the address and port it is given, starts by itself, ends when empty or at the longest time, counts a seat kept for an away player as held, and ends its match with the stopped reason when its standard input closes. [`thrum export --server`](DESIGN.md#export) writes the `host/` folder of `MATCH-HOSTING`'s operator's package, and the image file is the package's. WP26's proof gains a two-seat game beside a four-seat one, each refusal's line, and the contract's cases; WP27's puts the export in the package.

### Design review at `6a77639ef`: five Must Fix findings (2 December 2026)

- 2026-12-02 Review asked for changes, with five Must Fix findings and one Suggestion, in hosted play and code reload. Each is settled in the design by the minimal outcome the finding named. No item in the done-when file changed, so WP3, WP23, WP24 and WP6 keep their items: WP26, WP27 and WP30 have no items yet, and their proofs in the design's work-package list carry the new cases. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Finding 1, one hosted match inheriting another group's save. [Hosted play](DESIGN.md#hosted-play-and-invite-codes) now says a host started under the launch contract reads no slot and uses no file: saved resources start at their defaults, its lobby offers *Start* alone, and what the match saves is held in that host's process and ends with it, keyed by no port, code or slot name. `thrum serve` run by hand keeps its disk and its *Continue*. Sections 10 and 11 point there, and `MATCH-HOSTING`'s launch contract asks the same of every host. WP26's proof starts three hosts under the contract in a folder a hand-run host already saved in, one of them on a port an earlier one held, and reads the file back unchanged.
- 2026-12-02 Finding 2, the Mac lobby had no website address for its link. The game's line gains `.page(url)`: the whole public address its web build is served at, path included. The invite link is that address with the code as its fragment, made from that one line on every target, Chrome included. A game with a service and no page copies the code, and `invite.link()` is `None`. WP26's proof serves the Chrome build at another address than the service and opens, as it stands, the link the Mac lobby copied. WP27's does the same from the exported app, with the web folder under a path that is not the root.
- 2026-12-02 Finding 3, a capacity edit outside WP30's outcomes. [Code that reloads](DESIGN.md#code-that-reloads) puts the world's capacity in the shape, since the image's reader in `thrum-core` takes an image only into a world of exactly that capacity. `max_entities` changed, up or down, refuses the image, the tool names the capacity with both numbers, and the game takes the existing fresh-entry path with a recording from that entry. The design also says the reader has the last word: an image is installed only when the new program's reader takes it whole, and a refusal the comparison did not foresee takes the same path with the reader's reason. "A constant" in the kept-world list now reads "a rule's constant".
- 2026-12-02 Finding 4, a queued hand whose function is gone. An offer whose choices are not yet drawn holds which function will deal it by the function's name ([section 6](DESIGN.md#6-commands-offers-and-requests)). It is the fourth kind of name an image must bring through: the rebuilt game looks it up among its own `choices_with` functions and must find one that deals that offer's type. Found, the hand is dealt by that function at the tick the offer reaches the front, never at the handoff, so it still follows the award before it. Not found, the image is refused, the tool names the function and the offer's type, and the game enters afresh. A replay that starts from an installed image admits it the same way and deals the hand by its own function. WP30's proof has both cases and the kept case's recording.
- 2026-12-02 Finding 5, WP26 passing a host that ignores its longest time. The design says the longest time is the host's own to keep: it ends the match with `SESSION`'s stopped reason, whoever is seated and with its input open, and exits within five seconds. WP26's proof holds the host's input open with one peer connected throughout, and reads the stopped reason no earlier than the longest time and the exit after it. That is neither empty expiry nor the launcher's stop.
- 2026-12-02 Suggestion taken, because it costs one paragraph and closes WP26's "each refusal": the lobby's refusals are the service's own list of nine words, with too large, too slow to arrive and not understood added to the six the design named, and a line for each.
- 2026-12-02 Names proposed: "invite link". Assumptions added in [the plan](PLAN.md#open-for-the-user): a changed entity limit restarts the scene on a reload; a hosted match begins with no save and keeps none; a game says its own page address, and a game with none copies the code alone.
- 2026-12-02 Plan file kept under 1,500 words: the new assumptions are folded into the lines on the windowless host, the invite code and the reload, and WP4's "parked until" sentence is dropped, since the done-when file's park reason holds it.

### Design review at `857a77e4c`: two Must Fix findings (2 December 2026)

- 2026-12-02 Review asked for changes, with two Must Fix findings and no Suggestion, both on the function an offer opened with `.choices_with` waits for across a code reload. This is the second review in a row to ask for changes, so no reviewer reads this revision before building. Each fix was read back against its finding. WP6 was not started, and its item WP6.3 is rewritten and WP6.11 added. WP30 has no items yet, and its proof in the design's work-package list carries the new cases. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Finding 1, a saved function name that can select the wrong function, and no table to look it up in before the opening rule runs. [Section 6](DESIGN.md#6-commands-offers-and-requests) gains a line of the scene's description, `scene.deals(..)`, which lists the functions that scene's offers may be dealt by, and `.choices_with(f)` takes only a function the running scene lists. So startup holds every such function, callable, for each scene, before any rule runs, and the rebuilt game and a replay look a held name up there. Only a named function is listed: `deals` refuses a closure or a function pointer at startup. Startup also refuses two listed functions of one name that are not one function, by the same same-type question the `Random` rule asks, so the two block-local `deal` functions of the review's probe are refused. `.choices_with` given a function the scene does not list, or a closure written in the rule, refuses the tick with the world unchanged. So no world holds a name that finds two functions or none. Section 1's list of checked routes, [the mistakes table](DESIGN.md#12-mistakes-that-explain-themselves), R1, R3 and round 4's table say the same.
- 2026-12-02 Finding 2, an open offer that needs its function after every current hand is drawn. Section 6 now says how long the name is held: an offer put to one player until that hand is drawn, and an offer put to each player until the offer ends, because a player who joins is dealt a hand of their own. [Code that reloads](DESIGN.md#code-that-reloads) admits an image by every open offer that holds a name, whether or not a hand is undrawn, and a replay from an installed image admits it the same way and deals a joining player's hand by the listed function.
- 2026-12-02 The proofs. WP6.3 keeps the queue and loses its startup refusal to WP6.11, which is new: two listed functions each dealing their own offer of one type, a joiner dealt their own hand with the first player's cards unchanged, the three startup refusals (outside the `rules` module, a closure, two of one name) and the two refused ticks. WP30's queued hands are now opened by a phase's enter function that never runs again, the third by a second function, `shield_hand`: after a constant edit each is dealt by its own function at its tick, and deleting `shield_hand` alone refuses the image by name. WP30 gains the offer put to each player with no hand undrawn: with the function kept a bot added after the reload is dealt its own hand, and with it deleted the image is refused. Each kept case has a recording that replays alone and is refused by a program built without the function.
- 2026-12-02 Assumptions in [the plan](PLAN.md#open-for-the-user): a scene lists the functions that deal its offers, each a named function, and two of one name are refused, folded into the two lines on `Random`; the reload line reads "open offer's function". No name proposed.
- 2026-12-02 From design review 2 of `MATCH-HOSTING` (findings 2 and 3), design only, no item changed ([the review](../../../.orchestrate/evidence/MATCH-HOSTING/design-review.md)). Finding 3: [hosted play](DESIGN.md#hosted-play-and-invite-codes) gains a tenth outcome of a request to the match service, no readable answer, with one lobby line on every target that says to try again shortly. In Chrome a busy service shows as that line, because a page cannot read a refusal made before the service reads who asks, or any refused preflight; the Mac and the simulator still show the busy line. Finding 2: `thrum serve` finishes its stop when nothing reads what it prints. WP26's proof in the work-package list gains the three cases: a service that gives no readable answer, a host stopped with its output closed first, and the Chrome lobby at a busy service. WP26 has no items yet.

### A game for one player first (2 December 2026)

- 2026-12-02 User, as the swarm-survival game's session relayed it: "Let's just do local only for now. Make your best swarm survival game. Send any SDK work to thrum delivery lead and ask it to priorise it as you're working on the next milestone which is a working game." The session's reading of it, which the lead gave the planner: after WP3 come R2 (WP23, with the SDK's messages that name `cargo play` fixed), R1 for a status display, a level-up choice and start and result pages (WP6), R3 as a guide that stands alone for each, and R5 (WP29, with WP28); hosting, co-op and the rest follow; WP24 goes after WP6 unless WP23 needs it; bars stay. The design carries it as [O12](DESIGN.md#decisions).
- 2026-12-02 Reordered. After WP3: WP23, WP6, WP28, WP29, WP24, WP13, WP5, WP31, WP7, WP26, WP27, WP25, WP18, WP30, WP15, then the 3D work packages as before. WP3's items are untouched. WP23 does not need WP24: its outside games name `thrum` by a git source with the two patch lines, which is what the swarm game does. WP24 is placed after the tools page, since publishing readiness is not one of the milestone's four needs.
- 2026-12-02 WP28 and WP29 are given their items, for a game played alone. WP28 keeps `thrum mcp`: the tools page is built on the same link, the session with no window is how the link is proved without a screen, and the game is built by an agent. WP4.2 moved to WP28 as WP28.1, statement and check unchanged, as the design said it would when WP28 was given items.
- 2026-12-02 What moved with the order, because the dev link now comes before the match, recordings, the simulator, export and sound. A new work package, WP31, after WP5, holds the link's side of a match: authority, each setting's owner across machines, network conditions, `thrum mcp`'s network tool and the page's network part. WP5 holds the link to reading in a match until then. A recording that holds a dev edit is WP13's proof, an export free of the link's code is WP27's, and the simulator's game on the link is WP7's. Local settings are built in WP28 with the rest of settings, and WP18 registers `Mix` over them. None of those work packages has items yet, so the design's work-package list carries each proof.
- 2026-12-02 R3. No new docs work package. WP23.6 and WP6.10 are rewritten to say what their chapters teach: for WP23, the manifest of a game in its own repository and a sheet of the maker's own; for WP6, a status display, a pause menu, a choice of cards, and a title and a result page. They take from WP25 the opening lines of `docs/SPRITE-SCENES.md` and `docs/GAME-INTERFACE.md` and the README's line for a game maker. WP23's guard reads every page under `docs/sdk/`, so WP28.8 and WP29.4 are held by it. A fresh reader was not moved forward from WP25: the swarm game's session is that reader now, on the real milestone, and a commissioned one would cost a lead's session to learn the same.
- 2026-12-02 WP23.2 runs the game by `thrum run --mac` as well as plain `thrum run`, because the owner's words and the game's R2 both write `run --mac`. The tool's table says it is the default.
- 2026-12-02 Not changed: the vision and scope document, which does not carry these words yet, and no other module's files. In [the module list](../ARCHITECTURE.md#track-8-what-the-first-outside-game-asked-for) only this module's own work-package numbers and order changed: the two waits tables, what the game can use in order, and the work package named in rulings 13 and 15 and decisions 51 and 52. Assumptions added in [the plan](PLAN.md#open-for-the-user): WP24 follows the tools page, and a guide stands alone by its guard. No name proposed. Plan file kept under 1,500 words by dropping its one-line description, WP24's "publish nothing", which the design says, and the per-package "read what it starts from" lines, which the opening paragraph now says once.

### Design review at `baf0a131e`: four Must Fix findings (2 December 2026)

- 2026-12-02 Review of the reordered plan asked for changes, with four Must Fix findings and one Suggestion, all on the dev link, `thrum mcp` and the tools page. WP28 and WP29 had not started. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Finding 1, the local inspector waits for the full MCP client. `thrum mcp` leaves WP28 for a new work package, WP32, placed after WP29 and before WP24. WP28.5 to WP28.8 are WP32.1 to WP32.4 with their statements and checks as approved, but for the script's name and its folder. WP28 keeps WP28.1 to WP28.4, all CPU tests on a game with no window, and is renamed for what it now gives. The link's picture, the session drawn offscreen and the chapter that lists the link's messages go with WP32. The game in the Mac window and in the Chrome page is attached to the link in WP29, whose two target proofs are the first to use it. The design says so in [the dev link](DESIGN.md#the-dev-link), [an agent's connection](DESIGN.md#an-agents-connection), [the work packages](DESIGN.md#the-work-packages) with its table, the proof list and [what each work package starts from](DESIGN.md#what-the-next-work-packages-start-from). WP13 and WP31 now wait for WP32 as well, for the session with no window and the network tool. [The module list](../ARCHITECTURE.md#track-8-what-the-first-outside-game-asked-for) gains WP32 in its waits table and in what the game can use in order.
- 2026-12-02 Finding 2, a picture that rightly shows the enemy between its old and edited places. WP29.2 and WP29.3 no longer ask the next picture to draw the enemy at the new place. The committed read at the tick the page names gives exactly the new place, and every T2 capture taken after that commit draws the enemy where the capture's own fraction puts it between the committed reads at its two ticks, with one capture wholly at or after the edit's tick. The record sets each capture beside its two ticks, its fraction and those reads. The link's picture rule in the design gains the worked case, x = 0 to x = 100 drawn at x = 50, and says a T2 capture beside the game is judged the same way.
- 2026-12-02 Finding 3, no control that finds one unusual value in a crowd. [The tools page](DESIGN.md#the-tools-page)'s entities part opens a group as a table, a row for each entity and a column for each chosen field, and a column sorts the rows. The table is one committed read of the whole group and the page sorts it, so no outlier hides beyond the rows on screen and the game sorts nothing. The link's read carries the named components' fields beside each entity listed, which WP28.2 now proves. WP29's fixture is 2,000 enemies of one prefab with the same components, whose health varies, with one at ten times what the prefab gives and nothing but that value to mark it. The script finds it as the first row of the health column sorted from the highest, and the Mac reviewer is told only that one enemy's health is wrong.
- 2026-12-02 Finding 4, a profiler that works every tick and throws the result away. The design's tick profile now says that nothing means the work is not done, before the first request and after the last. A `dev` build counts its profiling work where it does it: each clock read made to time a rule and each count taken of a prefab's entities. WP28.4 holds that count at zero from startup to the first profile request, rising while a request stands, and still from the tick after the last request ends, beside the allocation counts it already compared. The cost table says the same.
- 2026-12-02 Suggestions, all taken, since each is wording that keeps a builder and a reviewer aligned and adds no test. The link between WP5 and WP31 is called read-only. The Chrome lobby shows the busy line where the page can read the word, as after a preflight the service answered. WP6.11 names the refused pair as two different functions to which Rust gives one full path.
- 2026-12-02 Assumption changed in [the plan](PLAN.md#open-for-the-user): `thrum mcp` (WP32), then WP24, follow the tools page. No name proposed. Plan file kept at 1,500 words by shortening its opening links. The vision and scope document and other modules' files are unchanged.

### WP3 headless dependency guard review follow-up

- WP3.4 now resolves Skylark alone with default features disabled and checks the target-specific normal dependency graph in the repository guard that runs on every `./dev check`. The standalone frame proof uses the same assertion, and still builds the real headless game and checks the compiler refusals. [Mac build, frame tests and manifest control](../../../.orchestrate/evidence/GAME-SDK/WP3/review6-frame-proof.md)

## WP23 standalone authoring and scene restart

- 2026-12-02 The installed Rust tool and the checkout alias share the cooker, catalog and checked-game pipeline. The outside templates build and test at the pinned Git revision with no Python on the path. All seven item commands passed, including live sheet edits on Mac Metal and Chrome WebGPU, restored scene values, and the four typed Mac fallbacks. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP23/README.md)
- The lead ruled that WP23 may reopen the Mac window after a successful rebuild if the scene and its value come back. The target runs show that restart and show that a sheet edit or a refused source edit keeps the game running. [The tool design](DESIGN.md#the-tool) records the ruling and assigns the persistent AppKit window to [WP30](DESIGN.md#code-that-reloads), which WP23 does not implement.

### Design review at `9fe265a3b`: one Must Fix finding (2 December 2026)

- 2026-12-02 Review asked for changes, with one Must Fix finding and no Suggestion: WP30 promised the Mac's original window and named no process that keeps it. Settled in the design and in WP30's proof in the work-package list. No item changed, since WP30 has no items yet. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Who holds the window. [Code that reloads](DESIGN.md#code-that-reloads) gains a point: on the Mac the process `thrum run --mac` started is never ended by a reload. It holds the engine, loaded once as a shared library with the shell, the AppKit window, its surface, the device and the renderer, and the game, a library built against that engine and loaded again at each reload, beside the old one. The rebuilt game starts there as a program starts, takes the image or enters its scene afresh, and the SDK runs it in the old game's place between two ticks. It draws through the renderer and surface that were running and is steered by the same window's events. Nothing is patched or unloaded, and the shell is not changed.
- 2026-12-02 Why this and not a separate window process: a game that drew into another process's window would leave the presentation path an exported game has. That course is [risk 29](DESIGN.md#risks)'s fallback, for the lead, if the engine cannot stay loaded once under a reloaded game.
- 2026-12-02 Where the window cannot be kept. Two edits, both named: one that changes how the engine itself is built, and one that changes what the shell read once to open the window's surface. The tool says which, and the game starts in a new process and window by the restart's checks, with no image.
- 2026-12-02 The proof. WP30's constant edit on the Mac now reads the system's window list before and after: the same window number, owning process and frame, and no second window. The game answering over the dev link is that process, the system's own picture of that window shows the rebuilt game, and a key the system delivers to that window is answered with the new constant. The component edit that refuses the image keeps the same window. A feature of `thrum` turned on in the manifest gives the tool's line and a window of another number, which the next reload keeps.
- 2026-12-02 Also in the design: the crowd's tick and frame times under `thrum run --mac`, built in two parts and as one program, are recorded as a tripwire. The work-package table's row for WP30 names the window.
- 2026-12-02 Assumption changed in [the plan](PLAN.md#open-for-the-user): on the Mac a reload happens inside the window's process, beside a shared engine, and an edit that rebuilds the engine restarts the scene in a new window. No name proposed. Plan file kept at 1,500 words. The vision and scope document, the module list and other modules' files are unchanged.

### Design review at `0c396f9ad`: five Must Fix findings (2 December 2026)

- 2026-12-02 Review asked for changes, with five Must Fix findings and no Suggestion, all on WP30's reload inside the Mac's process. The second review in a row to ask, so the script approves what this entry leaves. Settled in [code that reloads](DESIGN.md#code-that-reloads) and WP30's proof in [the work-package list](DESIGN.md#the-work-packages). No item changed, since WP30 has no items yet. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Finding 1, both builds' `prefabs!` and `ids!` blocks in one list. New point, "each build's declarations are its own": the engine keeps what constructors register by the library that registered it, in a set the loader opens before a load and closes after it. Registration adds to the open set, startup compiles prefabs and checks IDs from its own game's set, and a reader carries the set of the game that reads, so a `Prefab<N>` is looked up there alone. The proof's constant edit now declares a prefab and an ID in both builds and is refused nothing; the renamed record's `ids!` line and the changed prefab's old declaration are named as still loaded on the Mac.
- 2026-12-02 Finding 2, a scene prepared for 128 entities drawing a game of 256. New point: at every handoff the SDK prepares a scene whole from the rebuilt game, and the frame host takes it between two frames on the device it has, by the path it takes a scene prepared for a replacement device. The capacity case now spawns 200 shapes where it spawned 100, and the system's picture of the same window shows a shape at each of the 200 places.
- 2026-12-02 Finding 3, a panel built once from the first game's declarations. New point: the SDK replaces the controls model's declarations whole at every handoff, and the panel builds its controls again inside the panel it has. `thrum-controls`' side is in [CREATOR's design](../CREATOR/DESIGN.md#declarations-replaced-whole). A second new point says what a control shows afterwards: its owner's value, and a value outside the new range brought to the nearer end as an edit, with the tool's line. The proof gains "a setting's control changed": a label and a wider range used from the panel by the system's pointer, then a narrower range.
- 2026-12-02 Finding 4, a count of windows that the controls panel fails. The design says the process has the same windows after a reload as before, the game's and the panel's. The proof asks the system's list for the same windows, number for number, with none new, and names the panel as no second game window.
- 2026-12-02 Finding 5, a system picture held to a committed place while the entity moves. The proof holds the system's picture only to entities at rest, where committed reads a second apart agree, before and after the save, and says no picture of an entity in motion is held to a committed place. [The dev link](DESIGN.md#the-dev-link)'s picture rule says why: a system picture carries neither its ticks nor its fraction.
- 2026-12-02 Between modules: [ruling 18](../ARCHITECTURE.md#seam-rulings-for-track-8) is added to the module list, so that WP30's builder builds the frame host's and the controls model's additions in `thrum-render` and `thrum-controls`. The design no longer says the shell needs no change. `CREATOR` gains no work package.
- 2026-12-02 Assumption changed in [the plan](PLAN.md#open-for-the-user): a setting's value outside its control's new range moves to the nearer end. No name proposed. The vision and scope document and every `DONE.json` are unchanged.

### Design review at `5658263198c5`: one Must Fix finding (2 December 2026)

- 2026-12-02 Review found the five earlier findings resolved and asked for one change, with one Suggestion. The second review in a row to ask, so the script approves what this entry leaves. Settled in [code that reloads](DESIGN.md#code-that-reloads) and WP30's proof in [the work-package list](DESIGN.md#the-work-packages). No item changed, since WP30 has no items yet. [Review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)
- 2026-12-02 Must Fix 1, a narrower range that a handoff could meet by writing 12 into the world. The point on a control's value now says the command is the only thing that changes the world: the image is installed with the old value, the handoff writes nothing into the installed world, the recording that starts at the reload holds the image with the old value and the command at the rebuilt game's first tick, and its replay works out no value of its own. WP30's 20-to-12 case gains that recording: the image with 20, the command to 12 at the first rebuilt tick and no other edit of the setting, replayed in a test to the run's digest at that tick and after, ending at 12.
- 2026-12-02 Suggestion taken, in the design only: the same point now keeps apart how the handoff works the value out, which is the range's nearer end exactly, whatever the step, and how it enters, which is by the owner's path and the model's checked setter and never a view's pointer edit. Its example is `4.0..=14.0` with `step = 3.0`, where 20 becomes 14 and a drag gives 13. No proof case added for it.
- 2026-12-02 Wording made exact: the world, the panel and the tools page hold no value the control cannot declare from the rebuilt game's first committed tick, since the installed image holds the old value until that tick's command lands.
- 2026-12-02 No assumption added or changed, no name proposed. The plan file, the vision and scope document, the module list, `CREATOR`'s design and every `DONE.json` are unchanged.

### WP23.4 clean-checkout follow-up

- The unchanged version-match check timed out in the clean main checkout and again with a stripped environment. A process sample found the test's newly written Cargo stand-in waiting in the macOS loader. Reuse checked-in tool stand-ins and keep all dispatches through the installed binary. The stand-ins still record attempted builds and provide only the supplied metadata. [Target check](../../../.orchestrate/evidence/GAME-SDK/WP23/version-match-stable-fixtures.log)

### WP23 first review repairs

- Both entry points now reject a macro-generated `rules` root collision and conditional compilation inside a rules macro. The command parser accepts both JSON spellings and forwards the fixed and realtime capture plan unchanged. The shared watcher follows the selected local rules package on Mac and Chrome, and a stale lockfile is resolved in scratch before a mismatched tool can write in the game. The command guard judges both T0211 instructions and rejects a planted invalid second instruction.
- The native proof retains the live launches and checks each edited generation again under a twelve-sample Metal schedule from its recorded scene entry. The Chrome proof advances only at declared sample times, including after reload. It waits for the cooked publication and GPU readback without advancing that clock. [Review repair evidence](../../../.orchestrate/evidence/GAME-SDK/WP23/review1-index.md)

### WP23 second review repairs

- Scene restart now looks up the full Rust type path before checking the layout and entry value. Both targets restored the added `bonus::Level` beside the unrelated `rules::Level`. Chrome launched the game only once per navigation, and a genuine schema change printed one warning. Metal also proved the record, prefab and scene rename fallbacks.
- Scratch resolution retains the parent Cargo workspace and its lockfile without writing to the original workspace or target directory. A real nested workspace checks all four refusals against stale and absent locks. Source reload refreshes the typed asset catalog before checking rules, without taking cooking from the running watcher. A saved rule rendered a newly published sheet on Metal in the same tool session. All seven item checks passed. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP23/review2-index.md)

### WP23 third review repairs

- Scratch Cargo resolution now keeps the relative paths to sibling packages outside the workspace without updating the real lockfile. All four dispatches name the correct pin and install command with a stale or absent lock, and the workspace, rules package and build files remain byte-for-byte unchanged.
- The live cooker watches even when a game starts with no sheets. Rebuilds wait for the required sheet products to be published, and each browser edition connects only when its catalog has sheets. The first sheet rendered and steering worked in the same tool session on Metal and Chrome WebGPU. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP23/review3-index.md)

### WP23 fourth review repair

- Native and web source reloads resolve the current SDK before refreshing the catalog. They use that graph for the isolated rules check, check it again before the build, and require the expected SDK in Cargo's build artifacts. The watcher follows the workspace lockfile and refreshes the selected local rules package after an accepted manifest edit.
- Verified all seven WP23 items. Real alternate pins and lockfiles were refused on Metal and Chrome WebGPU before a replacement build. The last good edition still steered, and restoring the matching revision allowed the changed rule to appear. The repository check passed. [Evidence index](../../../.orchestrate/evidence/GAME-SDK/WP23/review4-index.md)

### WP23.4 readiness timeout follow-up

- The matching control ran four installed-tool dispatches under one ten-second deadline. Each command now has its own test in the same binary, with the same matching, mismatching and lockfile assertions. The old-store test seeds the unsupported HEAD directly and checks that one dispatch publishes the portable sheet and drops the stale file.
- The unchanged item command passed three times in a clean Mac checkout with a stripped environment. All 15 cases passed on each run. WP23.5 also passed. [Clean-checkout evidence](../../../.orchestrate/evidence/GAME-SDK/WP23/version-match-per-command-final.log)

### WP23 live asset cook review repair

- The installed tool now admits each live cook against the current SDK. A refused cook leaves the existing store and server serving the last accepted generation, and reconciliation retries the pending art when the SDK matches again. Idle sweeps do not ask Cargo to resolve the game.
- All seven item checks passed. On Metal and Chrome WebGPU, both stale and Cargo-generated alternate locks kept steering and retained the accepted sprite and HEAD after an art save. Chrome kept the same asset generation and page. Restoring the matching resolution published and displayed the pending art on both targets. [Target and CPU evidence](../../../.orchestrate/evidence/GAME-SDK/WP23/asset-admission-index.md)

### WP23 clean-checkout installation follow-up

- The readiness checkout reused a cooker compiled before the SDK admission API, even though its pinned source exported that API. The outside-game proof now scopes its Cargo artifacts to the pinned revision and builds the installed tool outside the checkout.
- The Mac repin fixture no longer fixes the deliberately refused rule before selecting the alternate SDK. It repairs the rule during recovery, after observing both refused lock states. The proof still checks the staged artifacts, the store and steering. [Clean-checkout evidence](../../../.orchestrate/evidence/GAME-SDK/WP23/clean-install-index.md)

### WP6 game interface and choices

- Added tick-admitted screen commands, player offers with deterministic queued hands, scene requests, frame parameter bundles and a retained interface. The `ui` feature is independent from `play`. TestScreen evaluates the same descriptions without either live dependency.
- Verified windowless admission, rewind, device feature closures, the generated top-down template and the interface guide. Live proof follows Rockfall's score and focused restart, Skylark's pause clock, and the keyed card's stable focus and single award. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP6/index.md)

### WP6 first review repairs

- Commands now wait for a fresh sender frame, and a waiting command warns once if no rule reads it under pause. TestScreen preserves discarded pictures, submits ordinary screen-clock pictures, and matches live modal edge navigation. Camera easing interpolates visible fit as well as centre.
- Chrome now routes hover and held-pointer motion. Verified hover then Enter awards Bloom once, dragging away cancels the press, and touch and pointer lock still work. The native HUD read both physical cursor positions, and shot captured a modal that paused at tick one without changing the ordinary shot tick. [Repair evidence](../../../.orchestrate/evidence/GAME-SDK/WP6/review1/index.md)

### WP6 second review repairs

- A scene entry has one pending screen request. Repeated activations before admission keep the first request, and the next scene cannot inherit it. Verified the pausing-menu guards and the two-Enter Metal trace through further ticks in Room 17.
- Ordinary TestScreen queries redraw frame-local state without arming picture effects or replacing an explicitly discarded observation. Camera easing blends the visible views resolved for the viewport. The Metal framing replay retained the edge actor in all 68 pixel-identical submissions, and the height zoom still passed through intermediate sizes. [Repair evidence](../../../.orchestrate/evidence/GAME-SDK/WP6/review2/index.md)

### WP6 third review repairs

- Waiting commands now survive a paused scene request until the ordinary rules can read them. A committed scene-entry identity resets the screen even when the same scene type re-enters at the same game tick.
- TestScreen resolves and consumes a named action in one picture. Verified delivery and rewind in the windowless game, and replayed the two scene-transition cases and equivalent camera framing on Metal. [Repair evidence](../../../.orchestrate/evidence/GAME-SDK/WP6/review3/index.md)

### 2026-12-03 · WP6 diagnosis after four reviews

- Reviews [1](../../../.orchestrate/evidence/GAME-SDK/WP6-review-1.md), [2](../../../.orchestrate/evidence/GAME-SDK/WP6-review-2.md), [3](../../../.orchestrate/evidence/GAME-SDK/WP6-review-3.md) and [4](../../../.orchestrate/evidence/GAME-SDK/WP6-review.md) found 8, 3, 3 and 2 faults. Every fault passed its own probe at the next review, so the fixes held. Nine of the eleven items passed the fourth review, and both live inspections have passed three times running. The findings were within what a review may fail, each a broken promise of the design on ordinary input.
- The plan was at fault, in the design, in two places. Eight of the sixteen findings are in them, four of the last five among them, and every review found a new one.
- **Fault 1, how `TestScreen` gives a click to a control.** Section 13 and R6 said one thing: each call is one picture, which then acts. A click's control can be known only from a whole picture, and a press can be taken only while a picture is being described, so one picture cannot do both. The builder gave it three mechanisms. The first read the last submitted picture and was stale (reviews 1 and 2). The second ran a picture to look and another to press, and review 3 failed it against "one picture", because the press reached whatever stood there. The third presses the first control that matches while the picture is described, so a control behind a modal described later takes it, and what its handler wrote stays after the call fails (review 4). The direction keys that wrapped in review 1 are the same fault: a second router with no stated rules.
- **Decision.** A question is one picture. A click or a choice is two: the control is found in a whole picture, with a modal's controls alone in reach, and the next picture presses that control by identity where its label or key still matches. `Ok` means it was pressed once, and an error means nothing ran. The routing rules `TestScreen` holds are a closed list, and the rest are `GAME-UI`'s, proved through the window. The path after an explicitly discarded picture already works this way in `TestScreen::activate`, so this was read from the code and not built.
- **Rejected.** One picture with the screen's state put back after a failed press, because a game's `Screen` values need not be copyable and the picture has already consumed its events. `GAME-UI`'s router in the windowless build, because WP6.10 holds that build to no interface crate.
- **Fault 2, what waits for a pause's end.** Section 4 said a waiting answer is read once at the pause's end, and nothing said what a deadline in between does. `Book::admit` judges a reply and `Offers::accept` judges it again against the offers still open, so an expiry on the first tick after the pause drops it (review 4). Reviews 1 and 3 found the same class for a waiting command: no report of it, then its loss when a scene request ended the pause.
- **Decision.** An answer is judged once, when it is admitted, and holds that player's part in its offer open until it is read. A deadline or a phase's end in between waits for the read. A rule's `close`, the scene's end and the player's leaving still end the offer and the answer with it.
- **WP33 is new and is built before WP6**, on WP6's merged code, with no window. WP33.1 is seven cases of a click or a choice by name, with a question on the mechanism. WP33.2 is the answer that waits across its deadline and across its phase's end. WP6 keeps its eleven items as written, so no item's history changes. It was too big to take them: eleven items, and two live inspections run again at every review.
- The plan file is held to its size. WP3 and WP23 are Done and shrink to a heading and a review link, and WP3's resume note goes. Assumptions on one subject share a line: pads, a windowless host, the `rules` name, a restart, and a draw. None changed in content. The two decisions above are choices the user has not made, and stand here and in the design, not as lines of the plan file.

- 2026-12-03 [Design review](../../../.orchestrate/evidence/GAME-SDK/design-review.md) of WP33 asked for three changes. All three are settled in [section 6](DESIGN.md#6-commands-offers-and-requests), [section 12](DESIGN.md#12-mistakes-that-explain-themselves), [section 13](DESIGN.md#13-tests-without-a-window-recordings-and-pictures) and WP33's two items. No other work package's items changed.
- 2026-12-03 Must Fix 1, a reader in a phase's block. Section 6 now says when an answer is due: in the first tick, from the one that admitted it, that is not paused, to the first `accept` that runs there. The hold lasts until that tick ends and no longer, as a waiting command's does. A boundary can fall under a pause only where a marked rule changed the phase, and then a rule in the old phase's block does not run: the part closes as that tick ends, the answer goes with it, and section 12 reports the loss once with the two fixes. Example E says why its reader may stay in the intermission's block. WP33.2 cases 3 and 4 judge a reader in every phase and one in the ended phase only.
- 2026-12-03 Rejected for Must Fix 1: holding the offer open until the reader's phase comes round, because the cards would stand over the next phase as Sending, which is the hang the swarm game reported; and ending the offer whole at a boundary under a pause, because the review's second finding asks for the answered hand to stay.
- 2026-12-03 Must Fix 2, whose hand stays open. Section 6 says the hold is one player's alone, that `Offers::pending`, `MyOffer::open` and `status()` keep giving that player the offer, its cards and Sending, and that every other part closes when the boundary falls. WP33.2 case 2 puts the offer to two players and reads both hands before the pause ends.
- 2026-12-03 Must Fix 3, a pending key and a failed click. Section 13 and R6 scope `Ok` and the error to the named press, say the found control takes that press as the second picture describes it, and say that what a pending input did stands whichever way the call ends. WP33.1 gains case 8, Enter then `click("Missing")`, and its question is rewritten as three with a yes or no each, judged by the named press alone.
- 2026-12-03 Assumption added in [the plan](PLAN.md#open-for-the-user): an answer a pause delays outlasts its offer's end by one tick, and unread then, it is reported lost. The plan file's opening links are shortened to keep it at 1,500 words. WP33's checks are unchanged in command, so none was run again. No name proposed. The vision and scope document, the module list and other modules' files are unchanged.

### 2026-12-03 · WP33 final design review

- Must Fix 1. Sections 4 and 6 tie delivery to the first eligible reader that calls `accept`. Section 12 explains how phase blocks, `during`, `every` and `when` affect a marked reader too. WP33.2 checks the unfiltered scene reader in case 3, the loss diagnostic in case 4 and a scene reader filtered to Intermission in case 6.
- Must Fix 2. Section 6 and WP33.2 cases 4 and 5 follow the same reply past the same missed reader tick. A phase-bound hand closes and reports the loss once. A default-duration hand stays pending and awards its original choice once when Intermission returns, without another reply.
- Must Fix 3. Section 6 applies the hold when the phase actually ends. WP33.2 case 6 observes Wave and the answered hand after the paused tick lands a request held from Intermission's entry function. Case 2 retains the two-player observations for a transition requested by a marked rule.

### 2026-12-03 · WP33 builder proof

- Named presses now resolve from the last complete observation and reach only the matching control in the next picture. Pending physical input runs separately.
- An admitted answer holds only its player's hand through the due tick. Expired and phase-bound unread hands close with one diagnostic. Open default-duration hands retain the original answer.
- Verified WP33.1 and WP33.2 without a window on the Apple M3 Max. The [builder evidence](../../../.orchestrate/evidence/GAME-SDK/WP33/index.md) includes the 16 passing tests and the three answers on named-press routing. No live-window or performance claim.

### 2026-12-03 · WP33 review fixes

- Paused readers now see only replies admitted in that tick, and only if marked and eligible. Unmarked phase entry still runs without consuming answers. Wait notices follow actual consumption rather than rule registration.
- The unread front closes after the last reader and before dealing, so its successor is visible in the same picture. Commands and named-press routing keep their previous behavior.
- Both original items and all four independent reviewer reproductions passed on the windowless Mac target. [Fresh evidence](../../../.orchestrate/evidence/GAME-SDK/WP33/fix-1/index.md) includes five new guards for the findings and a mixed fresh/older admission.

### 2026-12-03 · WP33 modal lookup review fix

- A windowless named press now distinguishes a blocked control from an absent one. It looks behind the modal only to explain a refusal. Disabled or ambiguous matches within reach keep their own errors.
- Both original items passed on the windowless Mac target. The new label and key checks, both the blocked and absent cases in the independent probe, and the previous offer regressions also passed. [Fresh evidence](../../../.orchestrate/evidence/GAME-SDK/WP33/fix-2/index.md)

### WP6 revalidation after WP33

- The original WP6.4 deadline case admitted at paused tick 0, awarded once at resumed tick 1 and did not repeat at tick 2. The original WP6.6 modal case opened Settings successfully, blocked the backdrop and delivered only the modal Confirm.
- All eight WP6 commands passed on the WP33 checkout. WP6.7–WP6.9 retain the passing Metal and Chrome evidence under the approved resume scope. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP6/wp33-revalidation/index.md)

### WP6 fifth review repairs

- Offer IDs now use the scene-entry count restored by the tool. A live Mac source save rebuilt Results with the same carried ID and a distinct current ID. Separate attempts awarded zero for the carried ID and 41 once for the current ID.
- An offer opened at or after its deadline cannot create or block a hand. A future deadline still accepts a bot on the opening tick, and a reply already admitted during pause still arrives once on resume. The first-entry digest kept the retained crowd trace unchanged. [WP6.2 target evidence](../../../.orchestrate/evidence/GAME-SDK/WP6/review5/WP6.2.md)

## WP28 Windowless dev link and typed settings

- Built the tool and game ends of the loopback link. Committed reads use registered values, and the same tick input path admits shared settings and dev edits into the rewindable world. Local settings use the typed controls model and a machine settings file.
- Passed all four item commands on the Mac windowless target. The allocation counter read 21 in all three warmed cases. Profile work rose only while a request was active. [Target logs and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/index.md)
- The Mac window and browser attachment remain WP29. This run made no visual or GPU performance claim.

### WP28 review repairs

- Bound each control key to its registered settings owner. Local readouts reopen with machine settings, integer readouts display through the panel, and the public `Settings::validate` call remains available from the prelude.
- Added typed entity field projections, indexed list reads and edits, and construction of optional values. The link keeps ordered button edges until sampling, refuses out-of-range seats, and labels profiles for rules registered with `.during(..)`.
- All four items passed on the windowless Apple M3 Max, including the reviewer’s independent loopback probe. The warmed tick counted 23 allocations with `dev` off, attached and idle, and after the subscriptions ended. [Target evidence and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/review-fix/index.md)

### WP28 second review repairs

- Device and dev-link edges use the presser screen's pause eligibility. A down during pause stays blocked until release, while an edge made in play before pause is retained once.
- Bounded reads use spawn order after slot reuse. The link projects occupied per-player values without exposing roster edits, admits whole arrays, tuples and tagged enum values, and constructs durations in options and lists. Catalog discovery returns registered names without a census.
- All four items passed on the windowless Apple M3 Max. The warmed allocation count was 25 in each of the three configurations. [Target checks and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/review-2-fix/index.md)

### WP28 third review repairs

- Linked controls now obey the same input context and pause eligibility as keys. The loopback guard compares typed snapshots and digests before and after context changes, on explicit paused steps and after resume.
- Committed resource reads include the active scene entry and the departure-tick player identity and value. Prefab names round-trip through plain, optional and bounded-list fields. Registered world names and referenced content IDs are covered by admission and replay guards.
- Transition profiles retain the outgoing and incoming rule rows, in each scene's written order and phase. The native CPU guards compare both sides on a live tick and its replay, and measure equal allocation counts across the three warmed cases. [Target evidence and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/review-3-fix/index.md)

### WP28 fourth review repairs

- Releasing a linked control restores its sampled device field without discarding linked press edges or counting physical edges twice. The windowless loopback guard compares rule-visible edges and committed digests with two physical bindings, including each release order.
- The shared asset-handle decoder round-trips the stable identity shown by committed reads. The guard copies a sprite frame and clip into plain, optional and bounded-list fields, checks malformed edits are refused without admission, and verifies the typed values and digests on rewind, retained replay and resending.
- All four check commands passed on the windowless Apple M3 Max, including the feature closure and equal warmed allocation counts. No visual or device timing claim. [Target evidence and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/review-4-fix/index.md)

### WP28 fifth review repairs

- Bound action types distinguish a centered axis or stick from a heading of zero turns. A linked heading stays at the requested angle until another heading or an explicit release. Captured mouse movement samples without a prior key.
- The windowless loopback guard starts at 90°, compares negative zero, zero and one turn with a mouse turn back to 0°, and checks the rule values and committed digest through rewind, replay, persistence and hand-back to the mouse. All four Mac item checks passed. [Target evidence and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/review-5-fix/index.md)

### WP28 sixth review repairs

- Heading samples are absolute angles, not held directions. An obsolete heading cannot latch through an input-context change. A heading given in the active context while paused reaches the next eligible tick, like a captured mouse angle. Button and axis re-arm behavior is unchanged.
- The paired guard and the reviewer's independent client matched rule values and committed digests when returning from the shop, on the first resumed tick and on the next fresh turn. All four windowless Mac item checks passed. [Target evidence and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/review-6-fix/index.md)

### WP28 seventh review repairs

- The dev link now saves the latest absolute heading from the active input context even while the map samples as idle. Returning to the context samples the saved angle without a new turn. An explicit release clears it, and an out-of-context turn does not replace it.
- The windowless Mac guard and the independent review client send pointer motion only to the mouse-driven game. Both games now match on the first active tick after the shop, including the committed digest. The guard also covers a turn queued during pause before a context switch, release while inactive, and replay. [Target evidence and admission audit](../../../.orchestrate/evidence/GAME-SDK/WP28/review-7-fix/index.md)

## WP29 Game tools beside the running game

- Attached Entities, Profile and Settings to the native and WebGPU development games. The loopback page opens from the game shortcut or from `thrum tools`. Its frame timing is requested only while a profile is being observed.
- Proved the outside top-down crowd on Mac Metal and Chrome WebGPU. The two runs found the health outlier and the slow rule, matched submitted output to committed reads after a dev edit, and matched shared and local settings to the game's own controls. The Mac CLI guard and SDK guide checks passed.
- The captures and profile-on/off tripwires do not measure display cadence. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP29/index.md)

### WP29 first review repairs

- Entities shows the latest committed values even with an untouched field focused. A draft has its own displayed committed value, and the tick chooser retains consecutive reads without freezing the running game.
- Settings takes its displayed values from the game even when a widget has focus, and continuous sliders retain fractional values. The native shortcut accepts mouse bindings as well as keyboard bindings. The book has a checked outside-game example that finds the slow rule and health outlier.
- The named Mac Metal and Chrome WebGPU proofs passed, including the two-way settings checks and fixed T2 submissions. Both debugger runs found the outlier and the slow rule in under a second. No display-cadence claim. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP29/index.md#first-review-repairs)

### WP29 second review repair

- Tools sends slider input while the thumb is held. A slider keeps one outstanding edit and the newest unsent value, while its readout still shows the game's committed value. Releasing the pointer does not resend the setting.
- The 2,000-enemy proofs on Mac Metal and Chrome WebGPU held one press through speeds 3 and 7. Both values reached the rule on their admitting ticks and appeared in both settings panels before release. Fixed T2 position captures and the profile-on/off checks still passed. This run did not measure physical display cadence. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP29/index.md#second-review-repair)

## WP32 An agent drives a running game

- Added `thrum mcp` as a stdio client of the dev link. It opens the game offscreen, in a Mac window or in Chrome, then reads or edits the committed world, drives input and time, and reports diagnostics, profiles and submitted pictures. An explicitly timed action can be queued while paused for the game ticks that will consume it.
- Proved the installed tool on offscreen Mac Metal, the Mac Metal window and Chrome WebGPU with one outside `2d` game. The windowed runs matched moving pictures to their committed endpoints and fractional samples. The paused offscreen edit changed the marked rule's count and ship position while the unmarked rule and timer stood still. Guide compilation, template generation and the dev-link message guard passed.
- The proof covers game behavior and submitted pixels, not visual quality or device timing. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP32/index.md)

- 2026-12-04 “local split screen on Xbox controllers” (owner direction relayed in chat). SPLIT-SCREEN consumes the planned pad, sound and 3D SDK foundations. The outline places them ahead of held hosting and gives the exported sound proof to the export. WP24 and the parked WP4 keep their items.

## WP24 Versioned SDK packages

- Cargo built the 13 release crates from their archives. A registry-installed tool generated the first game, and the same registry served its SDK dependencies for both manifests on Mac and Chrome.
- Both manifests steered the ship in T2 submissions. Only the pinned Mac run admitted the two Metal capabilities. The pin and manifest guards, the Mac and wasm references, and the reference doctests passed. [All six target checks and their evidence](../../../.orchestrate/evidence/GAME-SDK/WP24/index.md)
- The Cargo package selector is now `thrum-engine`. Rust code still imports `thrum`. Retained plan checks that use `-p thrum` need the release selector when the planner next revises them.
- The merged verifier's checkout sits inside the shared Git directory. WP24.2 and WP24.3 could not start Cargo because the checkout denial also covered their isolated PATH. The maker and its build directory now live outside the checkout so Cargo cannot discover engine configuration when compiling the generated rules crate. The sandbox denies file contents in the checkout and Git store, except for the independent shallow pin mirror. [Sandbox controls](../../../.orchestrate/evidence/GAME-SDK/WP24/verifier-layout-sandbox.log)

## 4 December 2026 design review

- Must Fix, shared emitter settings. The audio contract gives the selected listener's screen control of volume and pitch for each shared entity loop. SPLIT-SCREEN WP3.1 compares the output tap in both viewport orders with that screen playing the loop alone.
- Adopted the build-order suggestion. The first outside game's requirements now link to the current work-package table so its dependency order has one source.

### WP24 first review repairs

- Internal package notices now ship on the registry front pages. The manifest guard checks versioned dev edges and retains all three exact wgpu pins. The release name comes from the SDK manifest, with a checked copy inside the standalone tool.
- Mac checks explain how to restore the pin without deleting an existing portable lockfile. The web rules probe uses the portable backend even when the game keeps the Metal feature. The package's Mac reference builds without a target C compiler in docs.rs mode.
- Rebuilt all 13 archives and passed all six named target checks. The extra Chrome run steered with the feature and no patches. A scratch release under a different package name kept the `thrum` Rust import. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP24/review-fix.md)

### WP24 second review repair

- Backend reporting and Metal patch admission now use the selected game's Cargo features, not the workspace's merged feature list. Patch validation follows the renderer's resolved dependencies.
- The registry-installed tool passed the mixed-workspace Mac controls. An unrelated or test-only Metal request left the game portable. A normal dependency carrying the same request required both patches. In the patched workspace, the portable Mac window admitted neither pinned capability and steered.
- All six target checks passed, including the repeated Chrome run with the Metal feature and no patches. No display-cadence or template-art claim. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP24/workspace-fix.md)

- 2026-12-04 Planned WP34 before WP13. The cross-target log for `5696989aeb75` shows the Windows compiler rejecting `sha2-asm 0.6.4`. WP24 commit `efdd452dcd48` enabled that dependency through the default qualification-compression feature. WP34 checks the resolved targets, the full cross-target script and WP24’s packaged release paths. The next two packages now have items in their existing order, WP13 for saves and recordings and WP5 for the ticketed match.

- 2026-12-04 WP29 delivered the tools page, followed by WP32’s MCP client and WP24’s versioned packages. Before WP24, outside games selected the SDK by Git revision.

- 2026-12-04 Revised WP13’s save and replay cases, WP5’s match cases and WP34’s Mac capture guard.
  Clarified emitter and play request counts in the shared audio output. [Changes for all eight review findings](../../../.orchestrate/evidence/GAME-SDK/design-revision-88511e9f2dd3.md)

### WP34 cross-target and packaged SDK

- Decoupled qualification spool compression from SHA-2 assembly. Default Mac builds retain multithreaded zstd, and the assembly request stays on the iOS dependency only.
- Verified all workspace targets with the scheduled Linux and Windows type-check. The SDK rebuilt from Cargo archives, its packaged reference and doctests passed, and the outside ship steered on Mac and Chrome in the pinned and portable configurations. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP34/proof.md)

### WP13 solo saves and recordings

- Added typed run saves, saved resources, personal profiles, and replay of admitted input at its committed tick. A refused restore leaves the previous scene running, and replay uses the recorded starting values without touching live slots.
- The 13 windowless regression cases passed on Mac. The kept-entity fixture encoded 1,000 entities in 31,095 bytes, including the header, against a 65,536-byte payload limit.
- The installed tool's Rockfall recording reached the same tick, position and digest on Mac Metal, Chrome WebGPU and in its own test. The offscreen dev-link recording replayed its paused edit and setting and was refused without dev. A fresh Chrome page read its best before the first tick and continued its checkpoint. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP13/index.md)
- Fixed the save and recording examples to import the headless harness from the public crate. The outside-game proof keeps its Git cache, candidate mirror, and build products in its disposable run directory. Registry dependencies can still use the machine's shared registry cache.

- 2026-12-05 GAME-SDK design review, Must Fix 1. WP5.4 and its design proof now trace the game's two-player limit from SESSION's `Refusal::Full` at Hello through the `TestMatch::join` error and the joining player's lobby, both with the guest present and with their seat held through grace. The token return checks the same seat, character and open offer. Took the review suggestion to name the loading error in the `my_player()` row and clarify that a seated player keeps their identity between characters.
- 2026-12-05 WP5 builder unblock at `152d30ef68ab`. R6 takes the game factory for both match starts so each world registers its own mutable callbacks, as the checkpoint's seat rehearsal does. WP5.10–WP5.12 now name a driver to track under `scripts/`. The shared evidence directory holds its output.

- 2026-12-05 WP5 now depends on SESSION WP10 for the complete owned controller snapshot used by both the live guest and TestMatch. WP5.13 approves main-tier admission for the multiplayer/dev library tests and the corresponding guard version change. The named CPU rehearsals and the three-process acceptance proofs keep their existing entry points.

- 2026-12-06 [MATCH-HOSTING design review](../../../.orchestrate/evidence/MATCH-HOSTING/design-review.md), Must Fix 3. The hosted lobby design identifies the proxy’s readable per-client refusal as `busy` and the service’s unreadable early refusal as the unreachable-service message. MATCH-HOSTING WP6.1 checks the headers on the configured proxy.
- 2026-12-06 WP5 resumed from `822a45ebe4143` on top of SESSION WP10. The windowed and
  windowless launches use the same crowd rules as solo play. TestMatch registers fresh frame
  callbacks through the game factory. Replicas share one prediction-enabled SESSION client
  and invoke the registered controller on an isolated local character. Its retained state
  compares declared values exactly. Only the local picture uses the predicted pose and emits
  speculative events, which reconcile by tick, player, invocation, type and ordinal.
- The Mac rehearsal measured the two-second unlock against the host's scene entry. It observed
  separate corrections for a held frame, a stationary setting edit and re-entry to the same phase.
  The delayed guest displayed its 3D hop while tick 83 was confirmed and input tick 101 was not.
  A midair correction eased height and rotation before the worlds reached the same confirmed state.
  [WP5 target records](../../../.orchestrate/evidence/GAME-SDK/WP5/index.md)
- Admitted only the planned `thrum-engine features=multiplayer,dev lib` line and advanced the
  main-tier guard to version 13. The existing named CLI binary exercises CPU rehearsals in
  simulated time, including the deliberate zero-versus-700-enemy traffic comparison.
- The merge check caught a solo compile error in sprite extraction. The local predicted
  sprite lookup now compiles only with multiplayer enabled. Solo extraction still uses the
  same clip and dressing rows. This does not change match rules or prediction.
  [Feature-boundary checks](../../../.orchestrate/evidence/GAME-SDK/WP5/solo-feature-boundary.log)

### WP5 review repair

- Match identity includes the effective scene rule schedule. The two-seat cap covers bots and people. Table-wide edits land at one confirmed tick, and a reconnecting live guest recovers the same stay and its pending offer. The public Session screen receives refusal and termination state, and a closed Outbox cannot queue a command.
- The standard Mac lobby hosts and joins by ticket. The crowd uses the same combat and upgrade rules alone and together. On the Mac host, Chrome and a second Mac, the guest's choice applied once and both T2 pictures were submitted at confirmed tick 8828. The installed Mac development links read the upgraded Hero and refused a resource edit.
- The windowless host passed the valid, empty and newer save journeys using `--port`. The fresh outside template supplied a cooked ship sprite and passed its build and tests without a copied lockfile. [Target evidence](../../../.orchestrate/evidence/GAME-SDK/WP5/review-repair.md)

### WP5 second review repair

- Hello now compares effective phase selection, scene gameplay declarations and the tileset's collision and glyph recipe rather than just callback names. The original public reproduction was refused for mismatched rules and still agreed on the wall for a matching declaration. [Mac admission evidence](../../../.orchestrate/evidence/GAME-SDK/WP5/second-review-identity.md)
- The standard lobby shows the seat limit and copies the full ticket. The generated crowd ends when its last hero falls, through the same rule in solo and matches. Mac and Chrome submitted fixed combat pictures, and three live endpoints matched at combat tick 1903 and at Defeat. The installed windowless host also passed all three save variants. [Windowed proof](../../../.orchestrate/evidence/GAME-SDK/WP5/second-review-windowed/proof.md) · [Windowless receipt](../../../.orchestrate/evidence/GAME-SDK/WP5/serve/pass.json)

### WP5 third review repair

- Hello derives its identity from the resolved prefab catalog and the typed content the world actually loaded. Each prefab entry covers starting component values, inherited variants and ordered children with named parts. Each content source identifies the registered type and folder. Its records carry the bytes read at startup, without a second file read. TestMatch loads each real catalog independently unless it needs to share explicit test fixtures.
- On the Mac, SESSION refused changes to inherited health, child health, a child part name, the registered content folder and the selected record bytes before installing a baseline. With matching catalogs both peers read health 10, spawned parent and child health 12 and 4, and agreed at confirmed ticks. The named admission check passed all 12 cases and the SDK library run passed all 65. [Admission evidence](../../../.orchestrate/evidence/GAME-SDK/WP5/third-review-identity.md)
- 2026-12-07 WP5 fourth-review repair: Hello now includes the package-local simulation build and the
  compiled action wire. TestMatch supplies only shared authored fixtures, and each boot loads and checks its
  own file-backed content. On Mac, two collision builds of the same game disagreed on a rule-visible normal.
  SESSION refused the other build before admission, and the matching build agreed on 20 advancing confirmed
  ticks. The lobby setup edit and changed-file fixture control also passed.
  [Admission evidence](../../../.orchestrate/evidence/GAME-SDK/WP5/build-admission/proof.md)
- 2026-12-07 Rebuilt the installed crowd after the admission change. Both Macs and Chrome matched
  at tick 1901 in Wave 4 and again at defeat. The paired Metal and WebGPU submissions use that tick.
  The renderer-free host's valid checkpoint, empty slot and newer-version slot each reached matching
  confirmed play on all three processes. [Windowed](../../../.orchestrate/evidence/GAME-SDK/WP5/build-admission/windowed/proof.md) ·
  [Windowless](../../../.orchestrate/evidence/GAME-SDK/WP5/build-admission/serve/proof.md)
- 2026-12-08 Added `PLATFORM-RUNTIME-MAC:WP7` to `WP5`'s `depends_on` so `scripts/background_launch.py`
  succeeds under `Screen Sharing Virtual Display` when `WP5.10` and `WP5.11` exit after passing their match
  proofs. [Handoff](../../../.orchestrate/evidence/GAME-SDK/WP5-handoff.md)
- 2026-12-08 Reran `WP5.10` (`sdk_crowd_match.py windowed`) and `WP5.11` (`sdk_crowd_match.py serve`) on
  `ea7b18377` after `PLATFORM-RUNTIME-MAC:WP7` landed. Both exited 0 with clean virtual-display release under
  Screen Sharing: `WP5.10` matched all three processes at tick 1857 (digest `8f21ef7a89d3f6fd`) with matching
  Mac Metal and Chrome WebGPU captures, and `WP5.11` matched all three endpoints across the valid checkpoint
  (tick 8643, `c2b52c3e3d8f4bc9`), empty slot (tick 721, `61e299777c614785`) and newer save version (tick 536,
  `94dce121a28beae0`). No SDK, simulation, network or CLI files changed since `5f3738ab7`, so the remaining
  WP5 proofs hold. [Windowed](../../../.orchestrate/evidence/GAME-SDK/WP5/windowed/proof.md) ·
  [Windowless](../../../.orchestrate/evidence/GAME-SDK/WP5/serve/proof.md)
- 2026-12-08 WP5 fifth-review repair (`WP5.1`): match identity (`thrum-sdk-match-7`) now hashes
  `Description::captures` (save kind, `SaveType::LAYOUT`, byte limit, reader and condition callback names),
  `SaveType::LAYOUT` and byte limit on `Lobby::continues`, and the final compiled `Program` tables
  (`save_decoders`, `columns`, `image_readers`, `profiles`). Verified on Mac with the outside Rust 2024
  public probe (missing, reordered, and extra-column save decoders all refused at Hello with `T0802`;
  matching ordered decoders restored `CheckpointA(42)` into `Arena` with matching digests), 16/16
  `thrum-cli::it match_world::` rehearsals, and 69/69 `thrum-engine` `multiplayer,dev` library tests.
  [Save-wire proof](../../../.orchestrate/evidence/GAME-SDK/WP5/save-wire/proof.md)
- 2026-12-08 Widened Chrome's `Ended` defeat-screen trace window in `scripts/sdk_recording_browser.mjs`
  from 12 frames to at least 90 frames or a 120-tick span so the three-process `WP5.10` check reliably
  retains common committed defeat ticks when native processes step multiple ticks per frame under load.
  Reran `WP5.10` (`sdk_crowd_match.py windowed`) on `2ea18ec37` under the `chrome` lock: passed with
  23 common committed defeat ticks and matching confirmed play at tick 1899 (`0897dc0d49503583`).
  [Windowed proof](../../../.orchestrate/evidence/GAME-SDK/WP5/windowed/proof.md)
- 2026-12-08 Planned the remaining stretch of `GAME-SDK` from `WP31` through `WP10` (`WP31`, `WP7`,
  `WP15`, `WP18`, `WP4`, `WP14`, `WP16`, `WP17`, `WP26`, `WP27`, `WP25`, `WP30`, `WP8`, `WP19`, `WP9`,
  `WP10`) in `DONE.json` and `PLAN.md` against the approved design and owner decisions O1–O12.
  Reopened `WP4` in its planned slot after `WP18`, updated its Cargo selectors from `-p thrum` to
  `-p thrum-engine`, added `WP4.6` for the `3d` template and chapter, and aligned `WP15` and `WP18`
  test module names (`pad_input`, `sound_mix`) with `SPLIT-SCREEN` (`local_pads`, `local_audio`).
- 2026-12-08 Revised `DONE.json`, `PLAN.md` and `DESIGN.md` after
  [design review](../../../.orchestrate/evidence/GAME-SDK/design-review.md): scoped `WP10.2` script cleanup without
  `--zero .`, split `WP18.4` (`simulator` lock) and `WP30.6` (`needs: access`), moved full `WP4.6`/`WP27.1` builds
  out of 10 s `nextest` checks, added iPhone shell exemptions in `WP8.1`/`WP9.1`, and applied Suggestions 1–3.
  [Details](../../../.orchestrate/evidence/GAME-SDK/design-review-52-changes.md)
- 2026-12-09 Built and proved `WP31` on `d6455a7a8`: lifted the match read-only dev-link hold with host/guest and
  windowless lowest-seat authority (held in match recordings), kept local settings screen-local without stepping ticks,
  added `thrum-transport`'s `conditioner`-gated `ConditionedLink` (under `thrum-engine/dev`, Seam Ruling 13), added
  `thrum mcp`'s `network` tool, and added the tools page's fourth `Network` tab and Settings ownership badges.
  Verified `WP31.1` (3/3), `WP31.2` (3/3), and `WP31.3` (live Mac host + Chrome guest match, `+177.2 ms` RTT, equal digests).
  [WP31.3 summary](../../../.orchestrate/evidence/GAME-SDK/WP31/WP31.3-summary.md)
- 2026-12-09 Fixed all four `WP31` review Must Fixes on `d7c4348a2`: staged one host dev edit per tick with exact
  per-order FIFO reply correlation and commit-time error replies (`WP31.1`, now 5/5), polled `status` live in
  `tools.js` across lobby join/leave/seating transitions and cleared match dev state on lobby return (`WP31.3`),
  kept MCP `host`/`join` launches unpaused with `"ticket"` surfaced and exempted `mcp-attach-*` from `Broker`'s
  3 s lease (`WP31.2`), and reset `ConditionedLink` loss counters on `recondition` without double-counting native packets.
  [WP31.3 summary](../../../.orchestrate/evidence/GAME-SDK/WP31/WP31.3-summary.md)
- 2026-12-09 Fixed round-2 `WP31` review Must Fixes on `a1193a2bf`: ignored unauthoritative shared-setting drags on
  in-game panels (`Hosted::apply` via `panel_edit_from_screen`) without failing the guest frame while keeping dev-link
  and `TestScreen` refusals, capped `screen_orders` to `MAX_ACTIONS` so >8 host setting bursts stage across ticks
  (`WP31.1`, 6/6), suppressed pipelined `network` errors on match exit in `tools.js`, and drove authoritative host
  speed updates under delay in `WP31.3` with strict `corrections >` (`0 -> 2`, RTT `0.0 -> 180.1 ms`, equal digests).
  [WP31.3 summary](../../../.orchestrate/evidence/GAME-SDK/WP31/WP31.3-summary.md)
- 2026-12-09 [Track 10](../ARCHITECTURE.md#track-10-game-ai), game AI, names WP35 as a heading in the plan: the SDK's words for navigation, non-player characters and motion-driven animation, with three small games written on them. No item, no design text and no building work package changed. Its items and the design's new section wait for the owner's approval of track 10.
- 2026-12-09 [Track 10's seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-10), after NAVIGATION's design review: the navigation overlay is drawn by NAVIGATION's crate `thrum-nav-overlay`, which WP35 takes behind the SDK's rendered feature, while `thrum` built without drawing depends on `thrum-nav` alone. Only WP35's note in the plan changed. No item, no design text and no building work package changed.
- 2026-12-09 Built and proved `WP7`: virtual touch bindings (`Touch::stick`, `stick_x`, `drag_x`, `button`, `tap`,
  `look_x`) with safe-area clamping and `TestScreen` scripting (`WP7.1`, 4/4 CPU tests), `thrum-ui` touch overlay
  rendering, `thrum run --ios` + `SdkMobile` host with UIKit safe areas, portrait/landscape rotation, scene-restart
  relaunch, and loopback tools page (`WP7.2`), and Chrome touch viewport controls (`WP7.3`).
  [WP7 evidence](../../../.orchestrate/evidence/GAME-SDK/WP7/WP7-evidence.md)
- 2026-12-09 Review 1 fixes for `WP7`. Verified on `ios-sim`: iOS now commits each submitted picture through the
  same `Source::commit_submission` as Mac and web, so a pausing modal pauses play and resumes from its own
  button, and `ui_text` reads back; `thrum run --ios` prints the app's `T0311` fallback line, which the app
  writes to a file the tool reads; `WP7.2`'s check asserts the restart, fallback and tools-edit readbacks instead
  of recording literals. A second finger on the stick's half no longer turns the heading (new `WP7.1` test).
  Inferred, not observed on the simulator: burst lifetimes and camera damping, set by the same commit call.
  [Fixes and evidence](../../../.orchestrate/evidence/GAME-SDK/WP7/WP7.2-review-fixes.md)
- 2026-12-09 Owner, as the lead's brief for the game AI dogfood round quotes: "we don't need to plan every feature, but we need to have the right base design and know how to expand it cleanly to fill in the features we know we will need later". And the lead's task: dogfood the game AI plan across several kinds of game "so the SDK base design is solid and expands cleanly, without planning every feature".
- 2026-12-09 Design revised from six dogfood games written against this design and the NAVIGATION, NPC and ANIMATION designs (`tmp/sdk-dogfood-ai/` in the main checkout). [What the game AI round found](DESIGN.md#what-the-game-ai-round-found) names the finding each change answers. The SDK's game AI names are chosen, so WP35 no longer chooses them: the extension map's navigation and skeletal animation entries were rewritten and non-player characters, driven characters with moves resolved together, and solid entities are new entries, with two rows in the smaller entries (a save that keeps entity references and the engine's AI state, and `Random::for_entity` in any rule). A world keeps four seats: an AI rival is a driven character and not a seat. No name or invariant of the core changes. WP35 was renamed and WP36 to WP39 are new headings, all without items until the owner approves track 10. No item of any work package changed, WP7's included. The design's hash changed, so it is owed a design review.
- 2026-12-10 Built `WP15`: gamepad play on the Mac (GameController through `thrum-app`'s `gamepad` feature) and in
  Chrome (`navigator.getGamepads`, `dual-rumble`). Verified on `mac-metal`:
  - The headless pad, modal, remap, heading and closure tests pass.
  - A Mac fixed capture (first run and restart) shows the `Space`→`A` prompt swap, D-pad and stick focus through the
    pause menu with the hero held still, the listening remap with `Y` kept across a restart, and a 30° stick turn
    becoming −42° under 1.4 inverted.
  - Rumble pulses reach the pad sink.

  Verified on `chrome-webgpu`: the same script gives the same values, the settings are kept across a reload, and a
  jump with no pad sends no rumble.

  Inferred, not shown: the Mac realtime capture checks only the coarse route (prompt, jumps, throttle, menu, rumble),
  because real pacing decouples pad reads from drawn pictures. A real controller's haptics were not felt; the proof
  pads are scripted. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP15/WP15.2-inspect.md)
- 2026-12-10 User, as the lead gave it: "the game-AI plan must become a modern, intuitive and expressive SDK for 2026; replan, then another review and dogfood round", and "make the SDK feel small: the GAME-SDK design is 7,200 lines; the AI surface a game maker meets should read as a handful of concepts with one clear example per game shape. Do not plan every feature; settle the base shape and the named expansion points."
  The design gained [what the owner's four gaps changed](DESIGN.md#what-the-owners-four-gaps-changed), with each change against its gap: `Routine` and `Step` (gap 1), `npc::standard()` with its two halves and a startup check of pass order (gap 2), a motion database, `Gesture` and `ReachFor` on a rig (gap 3), and a new entry, advice from outside the tick (gap 4).
  [Characters at a glance](DESIGN.md#characters-at-a-glance) is the small surface: five words, four more when needed, and one example for each of the six game shapes. WP40 and WP41 are new headings. No work package with items changed, and WP18's items are as they were. The new names have not been through a dogfood round.
- 2026-12-10 [ANIMATION's design review](../../../.orchestrate/evidence/ANIMATION/design-review.md) found that no module produced the wanted path motion matching reads, and that the SDK's entry said a game writes nothing more. Settled with ANIMATION, which builds the path from a wanted motion. [The entry](DESIGN.md#skeletal-animation) now says that wanted motion is `Intent`: the engine writes it for a character with `Steer` and `npc::avoid` adds the stop ahead, a player's control function or another character's rule writes it in one line, and a motion-matched prefab with neither is refused at startup. `Intent` is therefore no longer written by the engine alone, only for a character that has `Steer`. WP41's row and one row of the mistakes table say the same. WP41 is still a heading with no items, and no work package with items changed.
- 2026-12-10 [NPC's design review](../../../.orchestrate/evidence/NPC/design-review.md) found two places where this design and NPC's disagreed or shared a gap, and both designs changed together. A spot `use_spot` claimed and reached is held by the routine until `leave_spot()` or the routine's end, however it ends. The neighbour pass is `npc::neighbours`, second in `npc::standard()` and `npc::minds()` and in the each-pass list, a scene with a group needs it, and WP35's row gains it. "The eight passes" is nine. No item changed.
- 2026-12-10 Built `WP18`: sound on a screen through AUDIO's mix, with `Audio`, an entity's `Sound`, layered
  `Screen<Music>` and the `Mix` local setting; the tool cooks `.wav`, `.ogg` and `Music(..)` files. Verified on
  `mac-metal` (`WP18.1`, `WP18.2`, `WP18.5`), live on the Mac and in Chrome (`WP18.3`) and on the simulator
  (`WP18.4`) through each shell's silenced tap. Inferred, not heard: the audible output path, proved in AUDIO WP4.
  [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP18/WP18-evidence.md)
- 2026-12-10 Planned WP42 before WP18. The cross-target check fails on `1da1c5b9dc98` (last pass `10f91fd6942f`) with E0432 and E0433 on both targets: WP18's `sound/output/store.rs` imports `thrum_asset`, a dependency only macOS, iOS and wasm32 have, but is compiled on every target except wasm32. WP42 gates the store and its layer check to those targets and guards WP18's Mac tests. WP18's items are as they were.
- 2026-12-10 Planned WP43 before WP42. The long-tests check fails on `3c8efc12d10b` (last pass `77281026a381`, first failing commit `44775c8737ca`, WP31's review fix) at `dev_authority.rs:616`: after a guest's in-game panel edit of `feel.speed` the test expects 4, and the value is the setting's default, 2. The test is wrong and the code is right: `panel_edit_from_screen` ignores the guest's edit as the fix intended, and with the literal set to 2 all six `dev_authority` tests pass with `play` on (tried in the planner's worktree, then reverted). The merge missed it because the assertion is `#[cfg(feature = "play")]` and WP31's rehearsals build `thrum-engine` with `--no-default-features`, so only long-tests, which builds with default features, runs it. No other work package's items changed.
- 2026-12-10 WP43: corrected the `play`-only assertion in `dev_authority.rs` from 4 to `Feel.speed`'s default of 2; `panel_edit_from_screen` is unchanged. Verified on mac-metal at base `c241bd52d`: WP43.1's check passes, six `dev_authority` tests with `multiplayer,dev` on top of the default features (`play` included) and WP31's six `match_dev_authority` rehearsals (log `.orchestrate/evidence/GAME-SDK/WP43/check.log`). Not rerun: the full scheduled long-tests check, which this assertion alone had been failing.
- 2026-12-10 Built `WP42`: `sound/output/store.rs`, `Assets::verify_music`'s store reading and `other_layers` are now
  compiled only on macOS and iOS, the native targets that have `thrum-asset`; on Linux and Windows the layer check
  passes without reading a store and a live screen gets no sound output. The dependency table is unchanged.
  Verified: `scripts/check_cross_target.sh` passes for both targets (`WP42.1`), and the sound catalog, feature closure
  and `sound_mix` tests pass with wasm32 and iOS-simulator type-checks of `thrum-engine` (`WP42.2`). Not rerun: WP18's
  live Mac, Chrome and simulator sound captures; their code paths are untouched.
  [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP42/)
- 2026-12-10 Second game AI dogfood round folded into the design, at the lead's task: "Fold the second game-AI dogfood round into the NAVIGATION, NPC, ANIMATION and GAME-SDK designs and plans, so the owner can approve the game AI base and the parked work can reopen." The owner's instruction, as the lead gave it: "Take what makes the base right and small; reject or defer the rest, with a sentence why. Settle the base-type decisions now, because they are cheap now and breaking later. Keep the common case small: a default character should still be one line." [What the second game AI round found](DESIGN.md#what-the-second-game-ai-round-found) lists the SDK's words for each change, and [the module list](../ARCHITECTURE.md#the-second-dogfood-round) what was left and why. Changed: characters at a glance (an overlay as a fifth word met when needed, a rule beside a pass, the six examples), and the entries for navigation, non-player characters, skeletal animation, advice, driven characters and two smaller entries, with three rows of the mistakes table. WP35, WP36, WP38, WP39 and WP40 gain scope as headings, and WP36 now also needs NPC WP11 and WP12. No item, and no work package with items, changed: WP18 and the rest of the first release are as they were. Not game AI and left for this module's own planning: a crowd that holds a predicted hero, a rule's local value, a formatted text, game speed, a box room for tests and a word for streaming.
- 2026-12-10 WP18 after review 1 (Must Fix `live-check-flaky-measurements`): the live sound proof's measures, not
  the product, were wrong. Levels are now read per 0.1 s window, and each load is judged against the same run's
  quiet gaps instead of a fixed 250 ms. Verified: `check.py live-audio-mac-web` passed twice and `live-audio-ios`
  once on `ec1a0d643`. Limit: on a machine this busy, a load stall shorter than its own quiet gaps shows only in
  the receive time. Figures are in the [evidence](../../../.orchestrate/evidence/GAME-SDK/WP18/WP18-evidence.md).
- 2026-12-10 Third game AI dogfood round folded into the design, at the lead's task: "Fold the third game-AI dogfood round into the NAVIGATION, NPC, ANIMATION and GAME-SDK designs and plans." The owner's words, as the lead gave them: "fold this round in, then approve the game AI base and unpark its work." And for the fold: "Judge each finding on its merits for the best system in 2026. Take what makes the base right and small; reject or defer the rest, with a sentence why. Keep the common case small: a default character should still be one line." [The design](DESIGN.md#what-the-third-game-ai-round-found) has the SDK's words for what was taken, and [the module list](../ARCHITECTURE.md#the-third-dogfood-round) the whole round on one page. Taken: `StepView` and the shapes of every step function; `RoutineEnded`'s fields, a despawn as an ending and `routines.start` answering `Started` or `Refused`; `Step::forget_target()`; a routine value; `::from(f)` on any argument; `.hurried(..)`; `Step::claim_spot`; `SteerAnswer`, `Step::hold` and a routine on a player's character; a door as `.solid().gate(Gate::of(KIND))` with `GateKind` and `NavKey` apart; `Sense::of(..).test(f)`; `CourseTrim` and the racing line's source; `Events<Lapsed<B>>`; two startup warnings; and a new entry, game speed and a day clock. The town example in characters at a glance now keeps its people Far and tells the time by the day clock. Left to this module's own planning, as before: a crowd that holds a predicted hero, other players' craft shown late, light and ground dressing a rule can read, and a second control function. Plan: WP35 to WP40 gain scope as headings, and WP44 is a new heading for game speed and the day clock. No work package with items was touched.
- 2026-12-10 Plan file trimmed to the present. Moved here from WP10's note: Delete `scripts/check_starter_browser.mjs`, `scripts/check_starter_live_reload.py` (and their `.config/device-test-paths.tsv` rows), `scripts/check_sdk_fixture_arguments.py` and uncalled `GAME-SDK` record scripts while preserving other modules' `.config/shape-baseline.json` `script-caller` entries; name any remaining `thrum_app::sky` or `./dev scene` engine-proof callers in `LOG.md`.
- 2026-12-13 WP45 added before WP4, at the lead's task: PLATFORM-RUNTIME-MAC WP9 is Blocked because `thrum run` rebuilds `proc-macro2` and what is built on it on every run (the rules check's `cargo rustdoc` step sets `RUSTC_BOOTSTRAP` in the game's shared target folder). The measurement is in WP9's [handoff](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP9-handoff.md); the rule is in [the design](DESIGN.md#a-repeat-run-builds-on-the-last-one-wp45). WP9 lists `GAME-SDK:WP45` in `depends_on`.
- 2026-12-13 Plan file trimmed to the present: WP43, WP42 and WP18 are Done, so their builder notes moved here. WP43: In `crates/thrum/src/game/multiplayer/tests/dev_authority.rs` the `play`-only assertion expects 4 where `Feel.speed`'s default is 2; correct the test, not `panel_edit_from_screen`. WP42: Gate `sound/output/store.rs` and its caller `verify_music` to the targets `crates/thrum/Cargo.toml` gives `thrum-asset`; don't widen the dependency table. WP18: Enable `sound` by default while keeping `Audio`, `Sound`, `Music` and `TestScreen` without it; use test module `sound_mix` (`SPLIT-SCREEN` WP3 reserves `local_audio`); run Mac/Chrome (`WP18.3`, `chrome` lock) and simulator (`WP18.4`, `simulator` lock) sound-output checks separately.
- 2026-12-13 Built `WP45`: a repeat `thrum check`, `run` or `serve` of an unchanged game compiles nothing. Rustdoc gets
  `RUSTC_BOOTSTRAP` through a stand-in rustdoc, not Cargo's environment, and keeps the HTML index Cargo's doc record
  needs; the web probe has its own target folder; a bin-only probe uses a stable marker; the rules crate is rewritten
  only when it changes. Verified on mac-metal at `b1a205985` (WP45.1, `scripts/sdk_repeat_run.py`): every second run
  compiled 0 units (2.0–5.1 s, was 121.7 s for multiplayer check) and the root-name refusal is unchanged. By hand
  only: a bin-only game repeats fresh. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP45/README.md)
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Planned WP46 ahead of WP4, after `SIM-2D` WP4, for finding T2-2 and the medium T2-3 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)):
  `thrum check` refuses process-local state in a game's rules, and each refusal is tested through the shipped
  checker. `GATE-TIME` WP44 and WP45 will lint the SDK's Chrome code and run the `multiplayer,dev` tests in this
  module's merges. Not planned here: this module's fourteen engine findings, grouped in the track's second round
  for this module's planner. One assumption added.
- 2026-12-13 The plan file was over its 1,500 words. WP45 is Done and now shows as done, the headings of the Done
  WP1, WP2, WP23 and WP24 are shortened in the plan only (their names in `DONE.json` are unchanged), and WP46's
  note moved to the design.
- 2026-12-13 Design review of WP46 at `3fb713397`: DESIGN CHANGES, one Must Fix: WP46.1's check skipped the lint
  cases the item lets be long tests. The check now runs the merge-tier `rules_refusal` cases under Nextest, then
  the ignored ones as `./dev long-tests` runs them; the item and the design section say so. Suggestions 1, 2, 4,
  5 and 6 taken, 3 not. [Revision](../../../.orchestrate/evidence/GAME-SDK/design-revision-wp46-check.md)
- 2026-12-13 From the lead, round two of the code review of 12 December (`038917660`): "Plan work packages that fix this module's must-fix findings, placed ahead of its unfinished feature work. Bring in a medium finding only where it shares the fix or the root cause with a must-fix." Planned WP47 to WP56 with items, after WP46 and ahead of WP4 ([design](DESIGN.md#the-code-reviews-engine-fixes-wp47-to-wp56)).
  All nineteen findings stand on `a24cb27b9`. Three parts are not fixed, with reasons in the design, and one
  assumption is added. [Grouping and reasons](../../../.orchestrate/evidence/GAME-SDK/plan-code-review-round-two.md)
- 2026-12-13 Design review of WP47 to WP56: one Must Fix, on WP56 (a fix that grew only the extraction pool passed WP56.1 while the sprite world, whose capacity is fixed when the scene is prepared, still dropped the rows). Changed: the design now gives the mechanism, a tile limit each scene declares (`scene.level_tiles(n)`, 16,384 by default) that sizes the tile pool and the tile share of the sprite pass's world capacity from one number, with a level over it refused at `load`, `add_tiles` and a world image, and a limit the device cannot hold refused at start-up by the renderer's own `row_storage` check. WP56.1 is rewritten to assert the declared world capacity and that every pool slot is below it, and gains an ask on that path. Storage that grows was not chosen, because it changes `RENDER-2D`'s sprite pass; it is an assumption in the plan. Suggestion 4 taken (a note under WP51); 1, 2 and 3 not.
- 2026-12-13 Owner: "Its requirements on Thrum's SDK and capabilities come first; plan them ahead of other unstarted GAME-SDK feature work, but behind the round-one guardrail fixes already planned." "A creative edit to the valley must not need a new engine pin, or any change to Thrum or to v1-game."
  Kept the review fixes together (WP46 is round one, WP47–WP56 are round-two fixes). Inserted [WP57–WP73](DESIGN.md#external-terrain-and-capture) before WP4. V01–V03 reach Mac in WP64 and bare ground reaches Chrome in WP65. V04–V08 follow. "Thrum owns the public engine boundary. The valley's authoring and conversion are theirs."
- 2026-12-13 Valley team answered in the handoff during planning. Applied the fine triangle interpolation and tolerances, held camera and lighting controls, independent edits, trial hydraulics and measurement intervals. The trial bed and family deliveries remain external.
- 2026-12-13 Design review of WP57–WP73, Must Fix 1. WP60–WP61 bind the loaded grid and rule-readable
  planes to rule-set identity. WP61 tests handshake refusal for independent height, class, planting weight
  and relief edits under the same key, with matching cross-target and cosmetic controls. WP67 applies
  the same rule to the solved chart and checks a changed current against matching target cooks.
- 2026-12-13 Must Fix 2. WP71 selects the family variant by seed modulo count and checks bound mesh and
  material by stable ID across placement reorder and a seed-only edit. WP72 checks the submitted products
  at both distances on Mac and Chrome. Took all three suggestions to document supported plant inputs,
  reproducible probes and measured intervals, and distinguish camera marks and river reaches.
- 2026-12-13 Lead relaying the valley request: “Their loop is agent-first: inspect a scene or cook by machine, capture with pixel-to-source identity, make a small reversible change and replay it measured, with no editor clicks.” “Keep procedural biology, art decisions and content tooling on the valley's side; the engine provides state, queries, invalidation and rendering.”
  WP74–WP76 follow WP65. WP77–WP82 build on WP66–WP73. [Provider requests](DESIGN.md#inspect-replay-and-change-an-external-scene) gate WP79–WP82. Questions appended to the shared valley handoff. No change to approved items or provider interfaces.
- 2026-12-13 GAME-SDK design review at `78c4209f987d`, Must Fix 1. WP79–WP80 use submitted visible
  water coverage to pair the surface point with V04's frozen reach key and source hash. WP80.1 and
  WP80.2 check the public pick over a submerged cell and on exposed gravel on Mac and Chrome.
- 2026-12-13 Lead relaying the owner’s priority, “its needs come first among feature work, behind round one”.
  “Fold what's missing into the V11–V13 work packages, or into the capture ones.” WP74 and WP80 cover the
  grazing join. VEGETATION and Sun capture requests remain with the lead. The gap was in content.
- 2026-12-13 “Keep the agreed base field and the V1 checks unchanged.” Proposed separate absolute height
  patches in sdk-questions.md. WP83–WP84 cook and follow the common surface after the first terrain proof.
- 2026-12-13 “They are provisional authoring values for the valley scene, not engine requirements.”
  V11–V13 trial inputs settle visible-first picks, root selection, protected skips and persistence through
  eviction. The stump keeps elder’s ID. WP74–WP82 use independent data and leave the earlier snapshot alone.
- 2026-12-13 External valley request, relayed by the lead, “a supported way for a game or an agent to see which systems dominate a frame” and “per-frame resident geometry, texture and terrain bytes, and cull counts.”
  WP85 follows WP73 and WP77 in V11–V13 after round one. Link the provider requests before release.

- 2026-12-13 WP46.1. The CLI and derive now use the engine's deterministic rules profile. The syntax
  check catches direct declarations and unsafe code. Clippy resolves aliases. Both report alternatives.
  On mac-metal the two fast tests passed, and the checkout checker accepted both controls and refused
  all 18 additions with advice on stderr. The long test builds the game probe and catches missed lints
  and lost advice. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP46/README.md)
- 2026-12-14 WP46.1 after review. The visitor had rejected game types by their last name.
  It now checks absolute synchronization paths early and leaves ambiguous names to Clippy.
  The Mac accepted all five controls and refused 21 additions. Seven identical declarations
  passed with local types and failed with standard types. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP46/revision-1/README.md)

- 2026-12-14 User via the lead, “The goal: a developer authoring a valley gets ground that holds up both at 50 cm and across the whole valley, within the same residency budget.” “Put it ahead of other unstarted feature work, behind round one.”
  [Shared order](../ARCHITECTURE.md#walking-scale-terrain-materials). WP86 Two outside projects try painting and sampling ground · WP87 An outside game paints ground and samples its own surface layers · WP88 Paint stays anchored when a refined bank leaves memory and returns.

- 2026-12-14 User via the lead, “Small repeated objects must stay on the ground across banks and page seams.” “The game and its art keep their owners.”
  WP89 repeats contact through actual refined page admission. Existing CONTENT-LOOP products suffice. [Order and owners](../ARCHITECTURE.md#ground-contact-for-shared-instances).

- 2026-12-15 Owner: "plan two changes learned from another engine built for AI agents (Talos). 1. An agent's change-and-see loop... an agent changes game code, shaders, scenes or assets and sees the result in the running game, or in a run without a window, in seconds with a warm cache, on the Mac and in Chrome... 2. Tracing one input through the game... which handler or UI element consumed it, what the game's rules did with it, and what changed on screen, at a chosen tick of a replay."
  `GAME-SDK` owns both (O13), reusing `CONTENT-LOOP`, `CREATOR`, `COOKED-DRAW` and `T2-CAPTURE` as built, leaving `GATE-TIME` to merge/main tiers, and taking [seam rulings 18 and 19](../ARCHITECTURE.md#seam-rulings-for-track-8) (`Offscreen` `FrameHost` scene swap, optional 2D `SpritePass` WGSL `shade_sprite` hook, and read-only `Router` disposition witness).
  Moved unattended WP30 (`WP30.1`–`WP30.5`) ahead of `WATERS`-gated WP86 and split its attended foreground OS-window check (`WP30.6`) to WP93 (`WP93.1`) ahead of WP19.
  Added [WP90](DESIGN.md#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93) (warm Rust/shader-hook/`.ron`/cooked-asset loop in `thrum run` and windowless/windowed `thrum mcp`) and [WP91–WP92](DESIGN.md#tracing-one-input-through-a-replay-wp91-and-wp92) (Stage 1–3 replay input tracing, `thrum trace` and `thrum mcp` `trace_input` with T2 pixel diffs) immediately after WP30, with zero touch to water or running builders.
- 2026-12-15 GAME-SDK design review at `f17e3fde5571`, 3 Must Fix findings ([review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)).
  - Must Fix 1 (3D proofs ahead of 3D scenes/levels): scoped `WP90` (`WP90.1`–`WP90.3`) and `WP91` (`WP91.2`) at indices 27–28 to the built 2D/UI/core SDK surface (`shade_sprite` on `SpritePass`, `LevelMut2d`, `Camera2d`, sprites, 2D shapes, tiles, UI, audio/rumble), added `WP4.7`–`WP4.9` in `WP4` to wire and prove 3D `Scene::shader` -> `COOKED-DRAW`'s `MaterialReload` (`cooked_surface`) live reload on Mac and Chrome plus 3D `Camera3d`/`Model` Stage 3 input-trace presentation diffs, and added `WP16.5` in `WP16` to wire and prove `LevelMut3d` piece edits in Stage 2/3 input-trace diffs.
  - Must Fix 2 (`-p thrum` Cargo package name): replaced `-p thrum` with `-p thrum-engine` in `WP91.1`, `WP91.2` and `DESIGN.md`, and noted in `DESIGN.md` that adding `#[cfg(feature = "dev")]` test modules to `crates/thrum/tests/it.rs` appends `it` to line 61 of `.config/long-tests.txt` (`thrum-engine features=multiplayer,dev lib it`) so `check_feature_tests` covers `it` without adding a new main-tier line.
  - Must Fix 3 (`disarmed_scope` unreachable from SDK `Ui::modal`): split `thrum_ui::Router`'s direct disposition witness check (including `disarmed_scope` over `Router::open(..., armed_at)` and `exclusive_scope`) to `-p thrum-ui` in `WP91.1`, scoped `thrum-engine::it` (and `WP92.2`) to dispositions reachable through `crates/thrum`'s public `Ui`/`Modal` API (`disabled_control`, `exclusive_modal_scrim`, `slid_off_control`, `suspended_contact`), and noted `Display`'s mapping from `Router`'s `exclusive_scope` to `exclusive_modal_scrim` (also settling Suggestion 6's witness-naming point; left approved `WP89` untouched).
  - Took Suggestions 4 and 5: aligned `rules::digest` and `rules_sources::fingerprint` token hashing, `(rules_digest, local_art_tokens)` receipt keying for lifted `src/art.rs`, and `launch/web.rs` browser `dev` receipt handoff in `WP90`; and documented `screen_events` continuity across `1..T - 1` plus counterfactual `--input` digest verification in `WP91`.

- 2026-12-16 WP30 built and proved across all five items: per-library `prefabs!`/`ids!` declaration isolation, portable solo world-image handoff (`WorldShape`, `ReloadHandoff`, `Game::start_for_reload`, slider range clamping with first-tick shared setting commands, image-rooted and scene-entry-fallback recordings), `thrum-controls` whole-declaration replacement in the same macOS `NSPanel`, `FrameHost::replace_sprite_scene`, and the two-part macOS reload host (`libthrum.dylib` + cached `host-<fp>` + `game-genN.dylib`) plus Web (`/handoff`) and iOS (`--thrum-reload-handoff`) reload handoffs. Verified `WP30.1` (7/7), `WP30.2` (4/4), `WP30.3` (unattended Mac window-list receipts keeping PID 34691 / game window 15204 / controls panel 15205 across all 6 in-place reloads, `Cargo.toml` feature restart opening PID 47771 / windows 15207 & 15208 kept across subsequent edit, T2 capture of 200 shapes, starter reload 10.35s, 10k crowd reload 9.61s, two-part 29.31 ms/tick vs single-binary 16.10 ms/tick at loadavg ~31), `WP30.4` (Chrome WebGPU reload preserving ticks 9->2255, slider widen/narrow clamp 20->12, and `Option<Prefab<()>>` fallback diagnostic), and `WP30.5` (iOS simulator reload preserving tick 18->707 and entity position with new constant active).

- 2026-12-17 WP91 records screen observations alongside Format 1 admissions. The query reconstructs screen-local state, observes one D1 commit at its rule barriers and returns projected changes. The image-rooted replay guard covers a query after a kept reload. CPU logs and the cost comparison are in `.orchestrate/evidence/GAME-SDK/WP91/`.

- 2026-12-17 WP90 built the warm edit loop on WP30. Explicit MCP reloads and the thrum run watchers proved rule, frame UI, schema, chart, shader and PNG changes on offscreen and leased Metal and in hardware Chrome WebGPU. The first submitted picture after an art change must match the drawn manifest. Incompatible layouts name the affected declaration and re-enter the scene. The guard checks refusal recovery, exact tick retention and 2× UI scale. See .orchestrate/evidence/GAME-SDK/WP90/README.md for the CPU, device, timing and visual records. The attended window sitting belongs to WP93.

- 2026-12-17 WP92 traces saved recordings and retained live ticks through `thrum trace` and MCP. An owned session lends its last accepted program and content to an independent renderer, even with a rejected save still on disk. A Mac abort in the forked child before Cargo exec led to selecting the same toolchain executable by absolute path. Metal and hardware Chrome WebGPU agree on the routing, rule effects and digests for all twelve queries and on all twenty-four submitted pictures per target. An additional leased Mac run exposed a 2× UI mismatch. Capturing the draw metrics and submitted paint rows preserved the button bounds and focus tint. A touch on the scrim can hide that tint without moving logical focus or the ship. The report now shows the highlighted node and pixel rectangle. The two recording rotations, CPU checks and paired frames are in `.orchestrate/evidence/GAME-SDK/WP92/`.

- 2026-12-17 WP30.3 after review. The crowd tripwire had recorded the 30 Hz tick period as the two-part tick cost and set it beside a headless `cargo test`. The engine's frames report now gives simulation CPU per committed update (over the frames that ran updates) and each frame's drive wall, render CPU and extract CPU. The check runs the same 10,000-body crowd under `thrum run --mac` twice, built in two parts (`host-*`) and as one program (`game-0`), closes the window and records both reports with machine load. A Cargo/engine change now also prints a readable `code reload:` line, and the receipt's game and panel windows are no longer swapped. Verified: the mechanism and the recorded numbers ([receipt](../../../.orchestrate/evidence/GAME-SDK/WP30/mac-window-reload.json), [notes](../../../.orchestrate/evidence/GAME-SDK/WP30/WP30.3-revision.md)). Not established: whether the two-part host costs the crowd more per tick; at load ≈ 30–40 the two loaded pairs disagree on which build is faster, and a quiet pair could not start.

- 2026-12-18 Owner via the lead: "Let's get everything moving that we can, like the export."
  Reordered the open work packages so that none which can start queues behind one that waits ([the order and its reasons](DESIGN.md#the-work-packages)). No item, bar or `depends_on` changed. Export leads: WP26, then WP27, whose WP27.4 joins by WP26's invite link. Then WP47–WP56, WP86, WP57–WP65, WP74–WP76 and WP25. Then WP4, WP14, WP16 and WP17 (`RAY-TRACING:WP6`) and WP87 (`TERRAIN:WP4`). Then WP66–WP73, WP77, WP78, WP83, WP84, WP88 and WP89, which draw and judge the river, cloud and mist of the held `RIVERS`, `WATERS`, `CLOUDS` and `ATMOSPHERE`. WP8, WP93, WP19, WP9 and WP10 stay last.
  Checked at `da28a26ad`: `MATCH-HOSTING` WP1 and WP2 are Done by review, and both are needed (WP26.3 and WP26.4 run against WP1's match service; WP27.4 places the exported host in WP2's operator package under its Linux recipe). `CLOUDS:WP48` is Done, so WP86 waits only on `WATERS:WP41`.
  WP16 stays behind WP4, because WP16.5 extends WP4's 3D screen diff. WP74–WP76 need only WP65, so they no longer queue behind WP87 and `TERRAIN:WP4`, which supersedes "before WP74" in [the module list](../ARCHITECTURE.md#walking-scale-terrain-materials).
  The lead's note for 3D: "the owner says 3D games already use the SDK, in the valley built in the thrum-environments repository; don't add 3D work from this task." None was added.

- 2026-12-18 WP26 built invite codes on `MATCH-HOSTING`'s service: Host yields a code and a `<page>#<code>` link, with lobby lines for every refusal, `thrum serve` under the launch contract and `thrum run --ios --join`, proved by `scripts/sdk_invite_match.py`. Three engine defects fixed on the way: a dev guest's datagrams expiring on the app's clock, a reloaded tab refused as "match full", and lobby text cut to one line.
  - Not established: why one early run showed a single one-tick iOS mismatch, which no later run repeated.
  - Proposals for the SDK: `thrum new` could set `opt-level = 3` for dependencies, and a contract host whose standard input is closed at start exits before it reports. Native HTTPS was added in the review round.
  - [The full entry](../../../.orchestrate/evidence/GAME-SDK/WP26/build-log.md).

- 2026-12-19 WP26 after review. Four Must Fixes:
  - **Reloading a Chrome tab mid-match lost it.** The cause is established; the match was not part of it. A lobby page with no match, and even with no frames stepped, lost its renderer when reloaded after six minutes, and reloaded fine after one. `play.html` POSTed every dev-link exchange, about 47 a second and all empty when no tool is connected. Chrome keeps every POST's resource until the page closes: about 17,000 after six minutes. A forced garbage collection freed none. Every POST form tried accumulated (fetch, `no-store`, XHR, any path); GETs did not. Empty exchanges now poll by GET carrying the page's own `X-Thrum-Dev: poll` header, which another site cannot send without a preflight the dev server never answers. POSTs still require the page's `Origin`. After this change, 17,584 exchanges over 6.5 minutes left resources at 190–413, and the reload returned. Not established: what inside Chrome ends the renderer at that count, why it keeps POST resources, and why the first pass (before WP92's `play.html` change) did not fail. A tool-connected dev session still POSTs each non-empty report. Records: `.orchestrate/evidence/GAME-SDK/WP26/reload-cause/`.
  - **The reload proof could read the old page's row.** The driver now tags rows with their document. It drops a row whose step began before the reload, waits for that step, and waits for the new page's own seat to read Here. The check requires the new document's restarted page clock. The first fresh run on the merged tip passed under the earlier driver, but on an old page's row (0.016 s "to seat"), so it was rejected and rerun. Its new page had in fact reseated, in 1.4 s, with the same hero and damage.
  - Every service line now names a next step. The lobby offers a retry only where one can help: none for another version, another protocol, an oversized request, a request the service could not read, or an untrusted certificate.
  - Mac and iOS reach an `https` service through rustls and the platform verifier. This supersedes the 18 Dec proposal that native HTTPS was unsupported. An untrusted certificate shows its own line. The courier tries every address a name resolves to (`localhost` resolved to `::1` first). A probe against public sites reads example.com and apple.com, and refuses expired and self-signed certificates as untrusted.
  Suggestions taken: a `thrum serve` environment-to-option test, the busy-log and roster-wait checks, an ellipsis and full stop, a strict ancestor check, and `MATCH-HOSTING` notes on `thrum serve` start-up time and on two tabs sharing a seat. The larger code style was not taken.

- 2026-12-19 WP27 built `thrum export --mac`, `--web`, `--ios` and `--server`: release builds without `dev`, each with its own cooked store and no checkout path, proved by `scripts/sdk_export.py` on copies with the game's folder out of reach. Two defects fixed on the way: stripping the iOS archive broke the app, and the exported host now starts through a std-only launcher so the engine reads no environment.
  - Not established: the Linux host outside Docker Desktop's arm64 VM, an amd64 host, and the Xcode project on a device.
  - Proposals for the SDK: the multiplayer template could bind `Touch::stick()`, and an exported web page could declare an icon.
  - [The full entry](../../../.orchestrate/evidence/GAME-SDK/WP27/build-log.md), with the Docker Desktop settings changed on this Mac.

- 2026-12-19 WP47 fixed review findings GAP4-1 and G2b-2 from the SDK's side; `thrum-core` is unchanged.
  - **Overlap after a family-only edit.** The candidate now records whether a world edit is staged at the current rule boundary (`staged_world_edits`, set wherever the SDK pushes an edit and cleared by `after_rule_edits` and `reset_candidate`). A rule's call that leaves changed entities with no world edit staged runs `validate_queries` over them at its end, and each dispatched step ends with the same check, so admissions outside a rule are covered. When a world edit is staged the runtime's barrier checks the same entities against the edited world, as before; a rule that changes nothing pays nothing. Prediction is untouched because `validate_prediction` refuses `Entities` and `Query` in a predicted rule.
  - **Refused glyph callback.** `invoke` returns the entity directory after `place_glyphs` on every way out, so a refused tick steps again with its own error.
  Verified: the six cases of WP47.1 and their controls, an extra case where the enabling rule ends the tick, and both WP47.2 cases pass; with the source change reverted, all nine tests fail (rule B ran with overlapping queries; `directory loans ended`). A glyph callback cannot return `Err` itself, so the error case uses a `Single` that matches nothing (`T0304`), the callback's own refusal.
  Read in the code, not tested: a match's host registers the same `dispatch` systems (`match_runtime_parts`), and a replay steps the same runtime, so both get the check; a replica's prediction cannot hold `Entities` or `Query`.
  Evidence is in `.orchestrate/evidence/GAME-SDK/WP47/`.

- 2026-12-19 (a later planning run the same day, entered above the entry below so that both merge) Owner via the lead, in the lead's words: "The owner wants the maturity ledger, docs/design/maturity.json, brought up to date with what has shipped ... Compare the ledger with the records of Done work packages and the code on main ... claim nothing that a record does not prove. Where a capability's status can only be settled by a measurement or a sitting, plan that as a work package in the owning module instead of guessing."
  - The ledger's `game_sdk_experiments` entry still read "Natural wake on the corrected revision remains unmeasured", and no work package owned it. WP98 (new, after WP47, items of WP47 untouched) takes that one observation as a tracked record and waits for `PLATFORM-RUNTIME-MAC` WP21, which makes a lease wake a sleeping panel before its command starts.
  - The ledger gained this module's Done work packages that no entry named (WP1, WP7, WP15, WP18, WP20 to WP22, WP26, WP27, WP30 to WP32, WP34, WP42, WP43, WP45, WP46, WP91) under `work_package_records`, derived from the done-when and record files. Invite codes (WP26) and export (WP27) are among them.
- 2026-12-19 Owner via the lead, in the lead's words: "The owner wants two things in GAME-SDK moving now, placed straight after WP27 (export) ... (1) Docs for AI developers: bring WP25 ... forward so it builds next ... (2) Frame inspection for agents: WP79 ..., WP80 ... and WP85 ... Find which of those deliveries have already landed, link the work packages to the real remaining dependencies and unpark them, or cut them to what can ship now ... don't promise inspection of producers that don't exist yet."
  - Order after WP27: WP25, WP97, WP85, WP79, WP80, then WP47 onward untouched. WP25 gained the missing chapters, the drift guard and the tool's docs command, and WP97 (new) took the site.
  - WP85, WP79 and WP80 were cut to the 2D scene an SDK game draws today and unparked. Their valley items moved unchanged to WP96, WP94 and WP95, parked on deliveries no module has planned ([the table](DESIGN.md#what-the-3d-observations-wait-for-wp94-to-wp96)).
  - `RENDER-2D`'s sprite essentials were planned the same morning (its WP8 to WP10, seam ruling 4). Drawn sprites are not built, so WP79 and WP80 promise nothing of them: a row with no recorded author says so. Once WP25 is Done its guard makes `RENDER-2D:WP9` name its new calls in the sprites chapter in the same merge. That planner's proposal to put the calls' names in this design's reference is not answered here; `RENDER-2D:WP9` uses its own names meanwhile.
  - [The quoted request in full, what was checked in the code and the reasons](../../../.orchestrate/evidence/GAME-SDK/plan-agents-2026-12-19.md).
- 2026-12-19 From `MATCH-HOSTING` WP3, a finding for this module, nothing of its code changed there. In an exported
  Mac app seated in a service-started match, the proof window's `down D` held for 20 seconds left the player's
  hero at its spawn (30 captures, commit ticks 1135 to 1550), though `H`, `J`, `Y`, `F` and `paste` worked in
  the lobby. The proof window's input also names only D, A, F, C, H, J, Y and B
  (`crates/thrum/src/game/play/scene_entry.rs`). WP3 steered and pressed its game's own keys from Chrome
  instead. Not investigated further: whether a real key held in the Mac app steers in a match.

- 2026-12-19 WP25 built the book: `docs/sdk/` holds 22 chapters in making order, generated `llms.txt` and `llms-full.txt`, and `thrum docs [<chapter>|--full]` prints them from text compiled into the tool. `scripts/test_sdk_guides.py` guards that the book teaches every public name, compiles and stands alone.
  - Verified on the merged tip `03d373f15cb9`: WP25.1 to WP25.3, each with its planted controls. Fixed on the way: `thrum serve` no longer lists `--record`, which the windowless host refused.
  - Ten proposals for the SDK, read in the code and not run, are in [the full entry](../../../.orchestrate/evidence/GAME-SDK/log-detail-2026-12-19.md#wp25-built-the-book).
  - WP25.4 waits for the lead to commission a fresh agent ([handoff](../../../.orchestrate/evidence/GAME-SDK/WP25-handoff.md)). [The build log](../../../.orchestrate/evidence/GAME-SDK/WP25/build-log.md).

- 2026-12-19 WP25.4 judged from the lead's fresh-agent run (Opus 5.5 medium, tool installed at `0eea265`):
  the agent made Drift Arena with `thrum new --template top-down`, then added the requested shot.
  - First passing `thrum check` at 2 min 43 s, first picture at 4 min 31 s, finished change at 8 min 37 s. It read no engine source.
  - Four errors came from the book as written, each fixed in `57798378a`. Verified: the builder reran both stages, and the agent's original test passes against the fixed engine.
  - [The record](../../../.orchestrate/evidence/GAME-SDK/WP25/wp25.4-record.md), [the full entry](../../../.orchestrate/evidence/GAME-SDK/log-detail-2026-12-19.md#wp254-first-fresh-agent-run).

- 2026-12-19 WP25 rework after the review.
  - WP25.1: the coverage guard counted `thrum::Filter` as taught from the verb "Filter" in prose. A public name now counts only where a chapter writes it as code, rules.md teaches `Filter`, and a planted control refuses a prose-only name.
  - WP25.4 stays open. It needs a lead-commissioned fresh run on a tool built at or after this merge
    ([handoff](../../../.orchestrate/evidence/GAME-SDK/WP25-handoff.md)). [The full entry](../../../.orchestrate/evidence/GAME-SDK/log-detail-2026-12-19.md#wp25-rework-after-the-review).

- 2026-12-19 WP25.4 from the second fresh-agent run (Flapper, then a shield power-up, tool at `8fabeca33`).
  - Verified from the transcripts and file-access log: no read of engine source, and no refusal or compile error came from the book as written. The retained game reruns at both stages.
  - Book gap fixed: testing.md now shows `use thrum::TestGame` in a shared test helper.
  - Proposal: a public `Num::to_f32` for frame functions, taught in numbers.md. Left out of WP25.
  - [The record](../../../.orchestrate/evidence/GAME-SDK/WP25/wp25.4-record-2.md), [the full entry](../../../.orchestrate/evidence/GAME-SDK/log-detail-2026-12-19.md#wp254-second-fresh-agent-run).

- 2026-12-19 WP97 the book's website, with Rockfall and Skylark playable in their chapters.
  - `scripts/sdk_site.py --out <folder>` builds one static folder: the contents, each chapter as a page, `llms.txt` and `llms-full.txt`, the SDK's rustdoc under `reference/` and both kit games' web exports under `games/`.
  - Verified at `bbc2804a4` and on the merged tip `7d0d4a2c4`: 815 files, 609 pages, 103,230 internal links all arriving, and both games play in headless Chrome 159 at 1440 and 390 px.
    [Site](../../../.orchestrate/evidence/GAME-SDK/WP97/site/pass.json),
    [playable book](../../../.orchestrate/evidence/GAME-SDK/WP97/playable-book/pass.json), [the full entry](../../../.orchestrate/evidence/GAME-SDK/log-detail-2026-12-19.md#wp97-the-books-website).

- 2026-12-19 (a planning run after the WP85 entry below, entered above it so that both merge) WP85 unblocked: the proposal below is taken as [seam ruling 20 of track 8](../ARCHITECTURE.md#seam-rulings-for-track-8).
  - Checked in `thrum-render`'s timing collection: it reads each pass's begin and end counters and the span's first begin when a batch is collected and keeps only their difference, so the endpoints cost two numbers a pass and no GPU work. APPLE-TILE and CREATOR have no open work package, and APPLE-PRESENTATION's three (WP17, U2, U3) are not started.
  - WP85.2's sum is restated on the true shape: each pass's begin and end, and the span split into time one pass covers, time several share and time none covers. WP85.1 gains six CPU cases of the split and WP85.3 the same sums in Chrome. WP85.2 gains a reviewer question on the ruling's limits, so a reviewer reads WP85.
  - Not taken: the bounded uncovered part the report gives today. It holds on overlapping passes but tells an agent only that passes overlap, not which or for how long.
  - WP96 no longer waits on begin and end times, only on a system owner for each pass.
- 2026-12-19 Owner, of the demo games' engine requests, as the lead gave it: "be careful to assess each feature request and test to see if it belongs in the Thrum engine. Test this against whether it belongs in the game or in the engine, use leading game engines as your reference for how to decide and lean on a planner to help you make the call." The story-led 2D game's first five entries were judged by Godot, Unity, Unreal and Bevy ([the calls](DESIGN.md#what-the-story-led-2d-game-asked-for-wp99-to-wp102)). Four are this module's, all engine work with a part left to the game: WP99 the camera rig (bounds, dead zone, lead, shake), WP100 packed sheets with `thrum check`'s report, WP101 a whole-screen fill, WP102 backdrop layers. WP99 and WP100 stand after WP85, WP101 and WP102 after WP47. The reference gains the names of `RENDER-2D`'s lights and shader values. Entries 6 to 12 were not in the task. No item of another work package changed.
- 2026-12-19 WP85 an agent reads what one pictured frame of a 2D game cost.
  - `picture` with `costs`, `frame_costs` by session and submission, and `thrum trace … --costs` return `thrum.frame_costs/1`, joined by the picture's T2 session and submission. No other module changed.
  - Verified at `a395274ce` on offscreen Metal and hardware Chrome: WP85.1's 9 tests and every known change of WP85.2 and WP85.3. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP85/README.md).
  - Against WP85.2 as written: Metal's pass times add to 2.2 to 2.5 times the timed span, so the report bounds the uncovered part. Proposal for the frame runtime: `SceneGpuTimings` gives each timed pass its begin and end offsets in the span. WP85.2 waits on it.
  - [The full entry](../../../.orchestrate/evidence/GAME-SDK/log-detail-2026-12-19.md#wp85-what-one-2d-frame-cost).
  - Probably true, not shown: Metal's overlap is tile-based pipelining of neighbouring passes;
    Chrome's quantized 65.5 us timestamps make its per-pass numbers coarse.

- 2026-12-19 WP85 the timed span split at recorded pass endpoints (seam ruling 20); all three items pass.
  - `thrum-render`: `SceneGpuTimings::pass_endpoints` gives each timed pass's begin and end from the counters its duration comes from; no new query, readback or per-frame allocation.
  - The report sweeps them into alone, shared (passes named) and uncovered time, replacing the bounds.
  - Verified at `6f56b26b9` (`./dev check` at `242bf5d05`): 13 SDK and 2 CLI tests, offscreen Metal (177.0 us span = 47.1 alone + 129.9 shared) and hardware Chrome, each within 1 ns of check.py's own sweep. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP85/README.md).
- 2026-12-20 (a planning run after the two batches' entries below, entered above them so that a builder's entry at the end still merges) Owner, in chat, asked whether to bring 2D rigid bodies into scope now: "Yes, build them". Recorded as decision O14.
  - Changed in [the design](DESIGN.md#decisions): O4 says the owner changed it again for 2D; O8's item 1 says it is about 3D and stands; the first-release list, the "Not in the first release" list, [the physics row](DESIGN.md#physics-animation-and-audio), "Colliders detect and never push" in section 7, the state and owners table, the extension map's "Rigid bodies" row and row W1 of [engine or game](DESIGN.md#engine-or-game) now say rigid bodies are in for 2D and out for 3D.
  - Built in `SIM-2D`, [WP10 to WP13](../SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13). WP10 to WP12 are Not Started. WP13, which names the calls in `crates/thrum`, stays parked until WP10's trial is Done and a planner for `SIM-2D` and `GAME-SDK` together has settled the names. The line of the second batch's entry below that says "parked under O4" is history.
  - No work package, item or dependency of this module changed, and nothing of the running WP114. Rigid bodies in 3D and skeletal animation stay out.
- 2026-12-20 (a planning run after the second batch's entry below, entered above it so that a builder's entry at the end still merges) Third batch of the demo games' engine requests: the swarm game's E15 to E17, on the owner's words of 19 December (above) as the lead gave the task: decide "engine or game" for each "against how leading engines (Godot, Unity, Unreal, Bevy) handle it", and "E16 is a bug and comes first". [The calls](DESIGN.md#what-the-swarm-game-asked-next-wp114-to-wp116).
  - E16, engine and a bug: WP114, straight after the running WP103. The world keeps who holds the pause: a pausing modal is its player's hold, and `Pause::on()` and `off()` work one switch. Read in the code: a second player's request under a pause is dropped, so the first modal to close resumes the match under the other's cards. The freeze itself was not reproduced by the planner; the builder reproduces it first.
  - E15, engine: WP115, after WP105. With no window the screen's clock is the ticks run, and frame functions run once for each.
  - E17, engine for the composition and a bug for the silence: WP116, after WP102. A game's one description of `Scene<Lobby>` is merged into the standard lobby's, screen lines only, with `Lobby::standard().title(..)`; a second description of any scene type is refused at startup. Rules in the lobby stay after the first release.
  - Sections 4, 11 and 14 and R1 and R4 point at the new rules. No item of another work package changed, and WP103's are as they were.
  - Checks: the documentation check passed, and the script tried the five new item checks (`check --items-only`).
- 2026-12-20 Second batch of the demo games' engine requests, from all three games (story 2's addendum and 6 to 17, systems 1 to 11, swarm E1 to E14), on the owner's words of 19 December (above). Each was judged by Godot, Unity, Unreal and Bevy ([the calls](DESIGN.md#what-the-three-demo-games-asked-for-wp103-to-wp113)).
  - Bugs, first in the queue: WP103 (a following camera is not settled by the test screen or a trace's picture), WP104 (the tool's fixed 15-second wait on a replay; a test's `go_to` is not in its recording; the cook store's lock), WP105 (a test's controls after it uses the screen; `Music` loops with no `loop_from`; `thrum shot`'s path).
  - Engine: WP106 (`.f32()`, vector operators, `powi`, `Color::srgb` and `hex`), WP99.4 (zoom, offset), WP56 rewritten before it was built (a level's tiles reach a picture as frame rows for the cells in view; no `thrum-render` change) and moved after WP100, WP107 (`Phase`, `Params` and `Me` in a frame function), WP109 (one replay, many pictures), WP110 (keys, the pointer in the world), WP111 (enums in content), WP112 and WP113 (several players on one machine: a trial, then a build with items after it).
  - A docs fix and clearer refusals, WP108: the rules module already takes `src/rules/` and everything under it, beside the catalog; the book said only `src/rules.rs`. `thrum cook` is new.
  - Not planned, each with its reason: `exp` and `powf` on `Num`, recordings with checkpoints, sheets with frames of mixed sizes, a replay under `thrum run`, a world-point action.
  - Built in other modules under seam rulings: text, images and fonts (`GAME-UI` WP7 to WP9), shapes and particle effects (`RENDER-2D` WP16 and WP17), 2D rigid bodies (`SIM-2D` WP10 to WP13, parked under O4).
  - WP52's example of a key the SDK lacks changed from `Key::Shift` to `Key::Hyper`. E15 to E17 of the swarm game's file were not in the task and are not weighed. No other item changed.
  - Checks: the documentation check passed. The script tried every new and changed item check of the four modules (`check --items-only`): each runs and fails for want of its tests or its record script, as it should before the work exists, and none is an error in how it is written.
- 2026-12-20 (a planning run after WP103's entry below, entered above it so that a builder's entry at the end still merges) Main's `workspace-tests` check failed twice on `ea706ce3b` (it passed on `dc8b7adfd`): `input_trace_rules::the_camera_keeps_a_cut_until_the_first_submission_after_a_dropped_picture`, a guard of WP91.2, reads the shape after the tick at 280 pixels where it asserts 320. The lead asked which change broke it and whether the test or the code is right. New: WP117, before the running WP114.
  - The change is WP103's `930c39fd6`, which made the one settle land the rig in every picture with no screen time (`dt <= 0.0`). The picture a trace takes after its tick has none, so the camera jumped onto the character and the shape read as standing still. Shown on `125bdefdf`, which has `RENDER-2D` WP13: the test fails as on main; with that commit's source change reversed it passes, with all eight `camera_follow` tests. WP13's rig work is not involved. WP103's first commit, `e0b7709ff`, kept the rig for a recording with pictures.
  - The test is right and the code is wrong. WP103's design lands a picture "with no picture before it in its run", and this recording has three. In a recorded window run a damped camera trails its character; landing it in the trace's last picture would report a camera move no picture of the run showed, and move every sprite's bounds with it. [The design](DESIGN.md#a-camera-that-follows-in-every-picture-wp103) now says so in one new bullet, and its bullet on first pictures names the trace it means: one of a recording that holds no picture.
  - WP117.1 is that test as it was at `dc8b7adfd` with WP103.1's parts; WP117.2 is WP103.2 again on the outside game, because only it proves the shot and the MCP picture the same commit landed. No item of WP103, WP114 or any other work package changed.
  - Why the merge did not catch it: the test needs the `dev` and `ui` features, and the merge of WP103 ran `camera_follow` with them but not `input_trace_rules`. That selection is `GATE-TIME`'s, and is not changed here.
  - Checks: the documentation check passed; the script tried both new item checks (`check --items-only`): WP117.1's runs and fails on the one test, and WP117.2's fails for want of its record script, as each should before the work exists.
- 2026-12-20 WP103 a following camera shows what it follows in every picture; both items pass.
  - One settle, `crates/thrum/src/game/camera.rs` `settle`, called by `TestGame::draw_sample` before the frame functions, so the test screen, a window, `thrum shot`, an MCP picture and both pictures of a trace settle the rig alike and `Screen<Camera2d>::centre()` read in a frame function is this picture's. A frame function that chooses a new followed thing settles it again, landed, in the same picture. `play/hosted/camera.rs` and the trace's own copy are gone.
  - A picture lands on its target with no ease when it is the scene's first, after a teleport or a replaced character, when it has no screen time of its own (a test's `picture`, a paused session's, a trace's), and for `thrum shot`'s captured picture.
  - Verified at `8f30d6636`: `camera_follow` (7 tests; with `dev` and `ui` an eighth traces the test's recording at tick 200), and the outside platformer with its level at (300, 0) and damping 0.3: the shot, an MCP picture after 200 paused steps and both trace pictures put the figure's pivot 0.24 px from the centre. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP103/README.md).
  - Against WP103.1 as written: its check builds without `dev`/`ui`, where `trace_input` does not exist, so part (6) is shown there by replaying the recording either side of tick 200; the trace itself is the `dev`-built test.
  - Probably true, not shown: Chrome and iOS take the same path (`draw_sample` is shared); only offscreen Metal and the windowless tests ran.
- 2026-12-20 WP117 a trace of a run that drew pictures keeps the camera its last picture left; both items pass.
  - Fix (`b17f7a9eb`): the trace sets `ScreenState::keep_camera` before its own picture when the recording replayed pictures of its own, and `settle` then skips only WP103's no-screen-time landing (`dt <= 0.0`). Cuts, a replaced character, a scene's first picture, shots, paused MCP pictures and traces of picture-less recordings still land the rig; the settle is still the one function every picture calls.
  - Verified at `b17f7a9eb`: WP117.1's check (19 `input_trace_rules` and `camera_follow` tests with `multiplayer,dev`, the guard unchanged since `dc8b7adfd`; 7 `camera_follow` with no default features); WP117.2's outside platformer on offscreen Metal: shot, MCP picture after 200 paused steps and both trace pictures put the figure's pivot 0.24 px from the centre. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP117/README.md).
  - Probably true, not tested: a window run's recording traced through `thrum trace` behaves as the test's recording does, since both replay through the same trace screen.
- 2026-12-20 Planner, on the lead's task to return `SIM-2D` WP13 to the build queue: the 2D rigid body names are settled from `SIM-2D` WP10's trial and written into the design as [an entry of the extension map the first release builds](DESIGN.md#rigid-bodies-in-2d): `Body2d`, `Collider2d::polygon`, `Physics2d` with `scene.physics2d(..)`, `Contact2d` with `ContactKind`, and `physics::step`. [The control table](DESIGN.md#5-players-actions-and-control) gains a row: a control function that takes its character's `Body2d` is not run ahead, under the startup refusal it already has. The errors table gains the refusals of a body with no collider and of a bad polygon. `SIM-2D` WP13 builds all of it in `crates/thrum` under seam ruling 5. No work package or item of this module changed. The trial's three findings that are not body calls stay for triage: the compile error for an optional resource says "Take Ui or Outbox in a frame function"; `Collider2d` does not say its size back; and `T0301` and `T0302` are found only at run time.
- 2026-12-20 WP114 a match stays paused while any player's pausing modal is open, and plays on when the last one closes.
  - What made the swarm game's match stand still, reproduced at `08d8d3124` from a copy of its `tests/coop.rs` with the gift modal always `.pausing()` (hands 1, kills 22 in 90 s): the host's hold was admitted at tick 1337 and the guest's at 1342 was dropped because the match was already paused; then neither screen sent its resume, because the test's bot draws a screen only while that player's offer is open, and a screen sent its pause only when a picture showed a change. Nothing ever asked to resume. With windowed screens that draw every frame the first close would instead have resumed the match under the other player's open cards. `TestGame::unpause` on both machines did wake it in this reproduction (the test passes), so E16's report that it did not was not reproduced. [Repro log](../../../.orchestrate/evidence/GAME-SDK/WP114/e16-repro.log).
  - The world's pause record keeps the switch (`by`) and the modal holds in the order taken; paused while either stands. Requests travel as their sender's own part (switch on or off, hold or let go), are applied to the record as it stands in the order admitted, and none is compared with whether the game is paused. A screen asks for its hold whenever its modal's state differs from the world's record of its player's hold, at once on a change and again every 20 committed ticks, so a request lost to a reset or reconnect is made good. A hold ends when its player leaves, is away or is replaced, and on a scene change.
  - Older recordings read their one `pause` as the switch; a record with no hold digests and saves byte for byte as before (image tag 1; tag 2 adds holds). The match identity hashes `pause holds`, so a build from before this does not join one after. Proposed glossary term: pause hold.
  - Verified: `pause_holds` (12 tests: scenarios (1) to (11)) pass here; at the base `5a8e2bbb3` 9 of them fail ([log](../../../.orchestrate/evidence/GAME-SDK/WP114/base-revision-5a8e2bbb3-pause-holds.log)), and the kept recording and world image were written there (RENDER-2D WP13 had changed `Sprite`'s layout, so ones kept from before it no longer load).
  - Against (11) as written: a game's `Save` value holds no pause, so "a save" is the world image a code reload hands over, the one kept form of the pause record.
  - For the swarm game: a test screen that stops drawing after its player chooses keeps its modal's hold, as before; its bot must keep drawing the screen.
- 2026-12-20 User, in chat: "I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum." Planner: the engine side is `LIGHTING` and `POST-PROCESS` ([track 14](../ARCHITECTURE.md#track-14-lighting-and-the-camera-as-one-design)). WP118, a game's camera effects and a player's graphics settings in the SDK, is a heading with no items until `LIGHTING` WP1 and `POST-PROCESS` WP1 land; its names are the owner's to approve. No work package or item of this module changed.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan". [Track 15](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) applies decisions 10 to 13 of the vision and scope document. O15: rigid bodies in 3D are in, in the owner's words, "we need to build for 3d as a first class citizen and do it now", built by `DYNAMICS-3D`, which adds their names here as `SIM-2D` WP13 added the 2D ones. O16: kept turns, markers, trials and timings are built by `PLAY-REVIEW`, `PLAYTEST` and `BENCHMARKS` on this module's experiment and tool. WP119 (the tool's command table) and WP120 (what Thrum can cook and inspect, the brief's C1) have items and stand after WP115, ahead of WP106. WP121 to WP147, the brief's remaining SDK work, are named in [the design's table](DESIGN.md#the-later-work-packages-wp121-to-wp147) and have no heading in the plan file, which is at its size limit. The plan's notes for WP89, WP119 and WP120 moved to the design. WP81, WP82 and WP94 to WP96 stay parked. No existing item changed, WP105's included.
- 2026-12-20 WP104 a whole game's recording replays and traces at any tick, past its scene changes, however long the replay takes, and after a test's own change; all three items pass.
  - A test's change between ticks (`go_to`, `go_to_phase`, `spawn`, `despawn`, `set`, `set_resource`, a `run` that changed the world, a `rewind` before the first tick) starts its recording again from a world image of the changed world; `Recording::first_tick` says where. `restore` and a `run` that changed nothing keep it. `start_recording` after a change starts from an image.
  - A trace of a tick outside the recording is refused with its first and last tick (T0901); one made under other rules is refused naming both identities (T0902), by the SDK and before the build by the tool. The tool compares the rules' source identity, which a game records, not `thrum check`'s token digest; the two differ, which the outside game showed.
  - The tool waits on a replay's progress (the game reports the tick reached every 250 ms) and gives up only after 15 s of silence, naming the tick reached and the tick asked for. A second trace of one game waits for the cook store and says so on one line; the store's holder is named in `store/OWNER`, and a lock no live process holds is taken. A waiter gives the new holder up to a second to name itself before printing its line (the first merge check caught it reading the file before the holder wrote it).
  - Verified at `354a83303`: WP104.1's check (4 replay tests) and the same tests with `dev` (7, the three traces among them); WP104.2's 5 tool tests; WP104.3's outside platformer on offscreen Metal: traces at 300, 6,000 and 11,900 commit the recorded digests, the hero is on each act's course in every picture, two traces started together both pass and one prints one wait line; about 2,256 replayed ticks a second. `./dev check`'s only failure on the way was the book's bare `thrum trace`, fixed and rerun (`named_commands`, `book`); its last full run did not finish before the session ended. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP104/README.md).
  - Against WP104.1 as written: its check builds without `dev`/`ui`, where `trace_input` does not exist, so the three trace tests run only with `--features dev`; the planner may add it to the check.
  - Probably true, not shown: a Chrome trace's progress messages wait for the frame to return, so a very long replay there may still reach the silence deadline; only offscreen Metal and the windowless tests ran.
- 2026-12-20 WP105 a test's controls work after it uses the screen, a track with no `loop_from` plays once, and `thrum shot` writes where it is told; both items pass.
  - A test's `hold`, `press`, `release` and `steer` now also write a separate copy of the controls, which `poll_devices` adds to each screen sample as one more device bound to every action (button held while either holds, axis and stick summed and clamped, a steered heading replaces the screen's). Before, a screen sample overwrote them.
  - A `Music` record with no `loop_from` cooks with no loop point; `loop_from: 0.0` loops the whole track. No template or kit game holds a Music record.
  - `thrum shot PATH` resolves the path against the folder the command ran in, makes the folders it needs, and on failure names the absolute path with the system's reason.
  - Verified at `11a505491`: WP105.1's check (3 `demo_traps`, 3 `music_plays_once`; 2 of the `demo_traps` fail with the input fix reverted); WP105.2's outside platformer on offscreen Metal (shot written at `target/shots/a.png`, a path under a file refused with "Not a directory") and the book's guard. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP105/README.md).
  - Not done here: the story game's ENGINE-FEEDBACK entries 13 and 14 and the swarm game's E10 live in those games' repositories, outside this one.
  - Repeated both item checks and the changed GPU test. The full local check passed at `8ba93aa12` on retry (911 tests).

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). Mapped the future producers for WP94–WP96 and inputs for WP135–WP136. WP81–WP82 and WP94–WP96 stay parked. No change to WP105 or any done-when entry.

- 2026-12-20 WP115.1. In an offscreen solo session each game tick gives the screen one tick of time. The SDK draws intervening ticks before their events can be lost and leaves the final tick to the host. A repeated picture has zero elapsed screen time. The agent chapter explains the difference from a window.
  - Verified at `58fbf0563` through the installed tool on offscreen Metal. Both ships and bursts covered ticks 286–300, then 287–301 with picture step 1, then 594–609 after resume and pause, within the one-tick tolerance. The repeated picture matched every pixel. The book guard and `./dev check` passed. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP115/README.md).

- 2026-12-21 WP119.1. Unified `thrum` CLI subcommands and `thrum mcp` tools under one command table (`tools/thrum-cli/src/command_table.rs`).
  - Added the four empty module folders (`src/review/commands.rs`, `src/playtest/commands.rs`, `src/bench/commands.rs`, `src/bake/commands.rs`, wired through `src/{review,playtest,bench,bake}.rs`) so `PLAY-REVIEW`, `PLAYTEST`, `BENCHMARKS` and `LIGHT-BAKING` add CLI commands and MCP tools by editing only files in their own folder.
  - `thrum help`, `tools/list`, `surface()`, CLI flag validation, CLI dispatch, and MCP `tools/call` all read from the single table; duplicate names are refused at tool startup naming both owners.
  - Verified: `command_table` (4 CPU tests) and `named_commands` (2 CPU tests) pass, `cargo clippy --locked --offline -p thrum-cli --all-targets -- -D warnings` passes, and `thrum help` (746 bytes) and `tools/list` (9,092 bytes) match pre-WP119 output byte for byte. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP119/README.md).

- 2026-12-21 WP119 review fix (Must Fix 1 + Suggestions 3 and 4).
  - Fixed `tools/thrum-cli/tests/command_table.rs` so its merge-tier guards do not fail when `PLAY-REVIEW`, `PLAYTEST`, `BENCHMARKS` or `LIGHT-BAKING` add CLI commands or MCP tools in their own folders: `CommandTable::builtin_table()` is checked byte for byte against `BUILTIN_HELP` (746 bytes) and `BUILTIN_TOOLS_LIST` (22 tools, 9,092 bytes), while `CommandTable::default_table()`, `thrum help` and `thrum mcp` (`tools/list`) are checked against the built-in baseline plus any entries returned by `review`, `playtest`, `bench` and `bake` in table order (which equals the pre-WP119 outputs byte for byte while all four folders are empty, and continues passing untouched when any folder adds entries).
  - Also dropped `WP119` planning IDs from test/fixture names (`builtin_tools_list.json`, `BUILTIN_HELP`, `BUILTIN_TOOLS_LIST`, updated `.config/device-tests.tsv`) and marked `pub mod command_table` `#[doc(hidden)]`.
  - Verified: `command_table` + `named_commands` (6/6) and `cargo clippy --locked --offline -p thrum-cli --all-targets -- -D warnings` pass with all four module folders empty, and a temporary probe adding a CLI command (`review-probe`) and MCP tool (`review_probe`) in `tools/thrum-cli/src/review/commands.rs` alone also passed 6/6 tests in 0.476 s before restoring `review/commands.rs` to empty. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP119/README.md).
  - Note for planner/lead (reviewer Suggestion 2): `scripts/test_sdk_guides.py` checks `thrum_cli::surface()` against `docs/sdk/` in `./dev check`, so Track 15 Ruling 4 should clarify `docs/sdk/` (and `docs/sdk/llms-full.txt` / `reference-only.toml`) ownership before `PLAY-REVIEW` WP1 and `BENCHMARKS` WP2 add new surface entries.

- 2026-12-21 WP120.1. Added cooker capability reporting and read-only local content inspection through `thrum inspect [<file>] [--message-format text|json]` and `thrum mcp`'s `inspect` tool.
  - `thrum-cook` now exposes its canonical source list (`supported_sources`, `cooker_capabilities`, `classify_source`) shared directly with `Cooker::plan` and `classify`, plus read-only local inspectors (`thrum_cook::inspect::capabilities`, `inspect_path`) for static models (`.gltf`/`.glb`), animation rigs with clips (`.thanim`), and local instance lists (`*.instances.json`).
  - Unsupported formats report the rejected format alongside the cooker's supported patterns and inspectable patterns; models with missing textures or external buffers name the missing inputs; failed inspections write nothing to disk.
  - Verified: `content_report` (3 CPU tests running the `thrum` binary with `PATH` containing only `thrum`, `env_clear()`, and unreachable proxy settings, inspecting a local static model, the clearing's `walker.thanim` rig, and a local `*.instances.json` patch, plus unsupported `.fbx`, missing texture, and byte-for-byte source/store immutability followed by valid inspection and recook), `command_table` + `named_commands` (6/6), `cargo clippy --locked --offline -p thrum-cook -p thrum-cli --all-targets -- -D warnings`, and full `THRUM_MERGE_VERIFY=1 ./dev check` (456 selected workspace CPU tests + all script suites and guards) all pass. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP120/README.md).

- 2026-12-22 Lead, on `workspace-tests`: "Plan one small work package, ahead of GAME-SDK's other waiting work, that finds and fixes an intermittent hang behind the test `thrum-cli::it change_and_see::an_unconfirmed_load_cannot_make_a_revert_look_fresh` ... If the product can hang, the fix belongs in the product, with a test that reproduces the order of events every time. Raising the time limit or retrying is not a fix."
  - Planned [WP148](DESIGN.md#the-unconfirmed-reload-hang-wp148) ahead of WP106 (WP121–WP147 are reserved by track 15); WP106 and every other work package and item are unchanged.
  - Across the `workspace-tests` timeouts (`fcf334e3d`, `dc8b7adfd`, `df8b17c77` and `2978451d7`, including both 30 s solo retries on a quiet Mac), `cpu_peer` panicked at 8 s (`the test host did not start`) while `start` stayed blocked through 30 s; WP148 establishes why `host-address` was late and why `start` never returned, fixes the product or stand-in cause, and adds a deterministic `change_and_see::hang` guard.

- 2026-12-22 [WP148](DESIGN.md#change-and-see-tests-stall-at-launch-wp148) design review revision ([review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)).
  - Must Fix 1: widened WP148's design and WP148.1's `statement`, `check` and `ask` so the diagnosis rests on measured step and child-process timings and accounts for the whole logged pattern across `fcf334e3d`, `dc8b7adfd`, `df8b17c77` and `2978451d7` (including the 5 to 12.7 s waits in check-only `change_and_see` tests and `book::` tests that never call `start`, the 0.01 to 0.16 s in-process tests, the position-dependent solo retries, and why `an_unconfirmed_load_cannot_make_a_revert_look_fresh` missed `host-address` at 8 s and blocked past 30 s); allowed a shared OS or process-launch contributor outside both product and stand-in alongside or instead of an order-of-events contributor, proved by paired before-and-after timings under its triggering condition; required the deterministic `change_and_see` test where an order-of-events contributor is diagnosed and tied every fix and proof to the measured cause so adding a bound to an unrelated child wait cannot pass.
  - Suggestions 2 and 3 (both taken): added the sibling check-only, `book::`, in-process and retry-position log evidence to WP148's builder note in `DESIGN.md`, and renamed WP148 in `DESIGN.md`, `PLAN.md` and `DONE.json` from "unconfirmed-reload hang" to launch stall so builders do not start in the reload code.

- 2026-12-22 WP148.1. Diagnosed and fixed the launch stalls and 30 s hang in `thrum-cli::it` (`change_and_see` and `book`).
  - Measured diagnosis: (1) On macOS APFS, every `cargo test --no-run` (including each `workspace-rerun` solo retry) uplifts `target/debug/thrum` to a brand-new inode even with no recompile (`877449059 -> 877454223 -> 877455895`), sending the first `execve` into macOS `syspolicyd`'s machine-wide serialized scan queue (measured frozen at `_dyld_start + 0` for `16.435 s` vs `0.054 s` warm), alongside first-launch scans of `tools/thrum-cli/tests/fixtures/bin/*` and per-test newly written `rules-entry` scripts (`4.277 s` vs `0.012 s` for a symlink to a warmed script); this accounts for the 5–12.7 s waits in check-only `change_and_see` and `book::` tests, the 0.01–0.16 s in-process tests, and the position-dependent solo retry times across `dc8b7adfd`, `fcf334e3d`, `df8b17c77`, and `2978451d7`. (2) In `change_and_see`, `Agent::new()` returned before `thrum mcp` cleared startup, so `cpu_peer`'s 8 s timer could expire and panic before `test-host` wrote `host-address`; `test-host` then ran `exec /bin/sleep 120` without connecting, leaving `AgentGame::wait_for_link()` blocked for 45 s (stopped at 30 s). Real sessions do not hit this stand-in hang because the real game host connects synchronously on startup (`crates/thrum/src/game/play/mac.rs:214-215`, `ios.rs:381-384`) and exits on failure, which `wait_for_link()` detects via `self.exited()?`.
  - Fixes: added Nextest setup script `thrum-cli-warm-launch` (`tools/thrum-cli/tests/warm_cli_launch.py` in `.config/nextest.toml`) to warm `target/debug/thrum` and the static `tests/fixtures/bin/*` scripts before `thrum-cli::it` case timers start; extracted tracked `tools/thrum-cli/tests/fixtures/bin/rules-entry` and symlinked it from `fixtures/bin/rustc`; made `Agent::new()` wait for a JSON-RPC `ping` reply; added `peer-gone`/`peer-connected` handoff between `cpu_peer` and `test-host` so `test-host` exits with status 54 if its peer died; added deterministic guard `change_and_see::start_fails_promptly_when_the_cpu_peer_exits_before_the_host_launches` (registered in `.config/device-tests.tsv`).
  - Verified: paired before/after under 12-copy `syspolicyd` contention (`a_receipt_covers_lifted_art` `TIMEOUT 10.002 s` -> `PASS 0.148 s`; `book::refuses_an_unknown_chapter` `1.812 s` -> `0.123 s`; `an_unconfirmed_load` `1.539 s` -> `0.602 s`), revert check of the deterministic test (`TIMEOUT 10.009 s` reverted vs `PASS 0.304 s` restored), WP148.1 check (`20/20` `change_and_see|book` + `26/26` `thrum-cli --lib`), and `25/25` sibling `thrum-cli::it` tests. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP148/README.md).
  - Probably true, not tested here: non-macOS hosts skip `warm_cli_launch.py` cleanly (`sys.platform != "darwin"` returns 0 immediately).
- 2026-12-22 WP106. Added `Num::f32()`, `Vec2::f32()`, `Vec3::f32()`, `Num::powi(i32)`, `-=` / `*=` / `/=` on `Vec2` and `Vec3`, and `const` `Color::srgb(r, g, b)` and `Color::hex(0xRRGGBB)` (IEC 61966-2-1 sRGB to linear via `const` Newton 5th-root in `f64`), with `Color::rgb` documented as linear light.
  - Enforced `.f32()` refusal in rules both immediately in `thrum check`'s syntax pass (reporting file, line and that a rule keeps a `Num`) and via Clippy `disallowed-methods` (`thrum::Num::f32`, `thrum::Vec2::f32`, `thrum::Vec3::f32`) synced across `.config/sim2d-profile/clippy.toml`, `tools/thrum-cli/support/portable-profile.toml`, `crates/thrum-derive/support/portable-profile.toml` and rule packages.
  - Updated `docs/sdk/numbers.md` (teaching `.f32()` in a frame function, `powi`, and vector compound assignments) and `docs/sdk/prefabs.md` (first colour in code written with `Color::hex` beside a line stating `Color::rgb` takes linear light values), and regenerated `docs/sdk/llms.txt` and `docs/sdk/llms-full.txt`.
  - Verified at `e5fa14bbe`: `screen_numbers::` (4 CPU tests), `rules_refusal::screen_float_is_refused_in_rules` (1 CLI test), doctests + `sdk_surface.py check`, `test_sdk_guides.py` (13 tests), and WP106.2's outside-game Metal proof (`Color::hex(0x808080)` background pixel `[128, 128, 128]`, `Color::rgb(0.5, 0.5, 0.5)` background pixel `[188, 188, 188]`). [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP106/README.md).

- 2026-12-22 User, asked whether WP121 to WP147 should go into a second module or stay in `GAME-SDK`'s queue: "Second module".
  - Moved WP121–WP147 and their design text to [`GAME-SDK-3D`](../GAME-SDK-3D/DESIGN.md) (`WP1`–`WP27`), keeping numbers `WP121`–`WP147` retired here and defining shared `crates/thrum`, `tools/thrum-cli` and `docs/sdk/` ownership and collision rules ([ruling 9](../ARCHITECTURE.md#seam-rulings-for-track-15)).
  - Added items `WP35.1`–`WP35.7` to WP35 in place after WP82, including `Shown<Model>`'s clip-mark words (`ClipMark`, report with entity, mark, `moment` and `at`, plus `missed() -> u32`) that `ANIMATION` WP7 waits on; WP106, WP99 and all other work packages and items are untouched.
- 2026-12-22 WP99. Added 2D camera rig bounds (`.inside(rect)`, `.inside_level()` with startup refusal `T0214` when a scene has no level), `.dead_zone(w, h)`, `.look_ahead(time)`, `camera.shake(amount)` (edge-turning inside bounds, deterministic from screen clock, decaying over `shake_time`), `camera.cut()`, `camera.view()`, `.zoom(z)` (clamped to `0.01..=100.0` with non-finite values taking the nearer end, no ease), `.offset(x, y)` (before bounds and shake), `TestScreen::window(w, h)`, and the `platformer` template's camera rig and landing shake.
  - Integrated with WP103's pre-frame settle (`crates/thrum/src/game/camera.rs`): `settle_before_frame` settles the unshaken rig before frame functions so `camera.centre()` and `camera.view()` read in a frame function are this picture's before shake; `finish_after_frame` re-settles when a frame function edits `rig()`, cuts or retargets, then applies shake to `shown` and `view`. Stored `view_half: Option<[f32; 2]>` to keep `Camera2d` under 256 bytes.
  - Updated `docs/sdk/levels.md`, `docs/sdk/errors.md`, `docs/sdk/llms.txt`, `docs/sdk/llms-full.txt`, `.config/device-tests.tsv`, and `tools/thrum-cli/templates/platformer/`.
  - Verified at `ee86db79095b`: `camera_rig::` (10 CPU tests), `camera_zoom::` (6 CPU tests), `camera_follow::` (8 CPU tests), `frame::camera::tests::` (6 unit tests), `outside_game.py camera` + `thrum-cli` `templates::` + `test_sdk_guides.py` (13 tests), full `./dev check` (651 workspace tests, 1,642 doc tests, all guards and script suites), and WP99.3's 1920×1080 realtime Metal capture (1,251 frames at 59.6 FPS: 0 floor-tile pixels moved during jumps in place, 3 distinct landing shakes of 23–24 frames returning pixel-exact to rest, no frame outside level bounds). [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP99/README.md).
- 2026-12-22 Reconciled `WP16` with [`DYNAMICS-3D`'s design review](../../../.orchestrate/evidence/DYNAMICS-3D/design-review.md) (Must Fix 1 and Must Fix 2), leaving running `WP100` and all other work packages untouched.
  - Added `"DYNAMICS-3D:WP6"` to `WP16`'s `depends_on` (which already waits behind `WP60` and `WP4`), specified in `DESIGN.md` (§7 "3D space and a kinematic character", §5 control-prediction table, and "Rigid bodies in 3D, and what they drive") and `PLAN.md` that `WP16` reuses `DYNAMICS-3D` WP6's pre-registered `Collider3d` (exact placed part indexing for `.turned(Rot3)` and `Collider3d::compound` in `Space3d`, `.sensor()` skipped in `Space3d::move_shape`, `T0310` refusal for `::compound` or `.sensor()` movers in `move_shape`), and wired `Level3d`'s `FixedLevel` and stable `LevelPiece` IDs into `physics3d::step` with selective sleeping-island wake on `LevelMut3d::remove`, proved in rewritten `WP16.1`.

- 2026-12-22 WP100. Packed SDK sprite sheets by sampling `kind` and `unit` into shared cooked sheet products (`crates/thrum-cook/src/sheet/sdk.rs`, `sheet/pages.rs`, `cooker.rs`, `cooker/identity.rs`) while keeping each sheet's folder, `origin`, gutter, tile marks and `src/art.rs` constants unchanged, and splitting groups that exceed the cooker's page-byte limit into additional slots of the same `kind` and `unit`. Added pre-launch slot-fill reporting to `thrum check` (text and `--message-format json`, plus MCP `check`) and `T0618` refusal before launch across `thrum check`, `thrum run`, `thrum shot` and `thrum export` when sheets exceed the 7 scene slots. Left `crates/thrum-render` (8 slots and pass), `crates/thrum-asset` (sheet product format) and all Done fixtures untouched. Updated `docs/sdk/sprites.md`, `docs/sdk/errors.md`, `docs/sdk/llms-full.txt`, and `.config/device-tests.tsv`.
  - Verified at `b5eca77589a3`: WP100.1 CPU tests (`5/5` `thrum-cook` `sheet_groups` + `3/3` `thrum-cli` `sheet_groups_cli` in 0.87s), `scripts/test_sdk_guides.py` (`13/13`), `scripts/repo_check.py`, WP100.2 outside game on offscreen Metal (`1 of 7 scene slots` for 24 sheets, texel-exact `thrum shot` at 960×540, live PNG edit under `thrum mcp` reloaded in `207.35 ms` — `cook_ms: 145.75 ms`, `handoff_ms: 58.00 ms` — under load `[22.53, 45.85, 44.79]` with `s00` updated and 23 others unchanged), and WP100.3 outside game on hardware Chrome WebGPU (all 24 sheets matched source texels within 1/255). [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP100/README.md).
  - Probably true, not tested here: multi-chunk splits on GPU (`>512 MiB` packed pages) were verified on CPU in `thrum-cook` (`sheet_groups_default_512_mib_limit_splits_large_sheets_into_two` and `sheet_groups_page_limit_splits_into_two_products_of_one_kind_and_unit`) rather than uploaded to Metal/WebGPU.
- 2026-12-23 The outside-game install no longer holds Cargo's package cache lock while it copies the engine (lead's request, outside WP100's items; `scripts/sdk_outside_game.py`).
  - `installed()` mirrors only the commit it installs, on a branch of its own, and `fetch_engine` copies it into the run's private Cargo home under that home's own locks before the shared registry and its locks are linked in. The two proofs that repin a game to the parent commit add that commit to the mirror first.
  - Verified: `cargo install` held the lock for 418 s before (297 s of processor time, 893 MB copied) and 7.5 s after (2.1 s, 116 MB, at a load of 150). A repin held it for 8.3 s. The installed tool names its revision and holds no checkout path, and both repin cases pass on the real functions. [Evidence](../../../.orchestrate/evidence/GAME-SDK/package-cache-lock/after.json).
  - `sdk_repeat_run.py` calls `installed()`, so it has the fix. `sdk_publish_ready.py` already mirrors one commit, but its Cargo home is the shared one, so its first fetch still copies about 116 MB under the shared lock; left as it is. `iteration_bench.py` pins its games to the whole repository and was not changed.
- 2026-12-22 WP100.3's check timeout, fixed in its driver; no engine or tool code changed.
  - Verified cause: in the script's run the command held the `chrome` lock for 26 of its 30 minutes before Chrome was asked for (18 min 27 s installing `thrum` from nothing, 7 min 31 s building a native game for a picture that WP100.3 doesn't use), at a load above 100. The browser build had just begun when the lock ran out.
  - `outside_game.py` now keeps one build folder outside every checkout (`$TMPDIR/thrum-wp100-builds`). A run at the revision it holds reuses the installed tool, so WP100.3 uses WP100.2's; another revision installs again over the same third-party crates. The game, its cooked store and its pictures are made afresh each run. The Chrome run no longer builds the native game, and a stopped or failed run now closes its browser, which it used to leave running.
  - Verified at `d269e7d18`: `outside_game.py sheets chrome-webgpu` passed in 3 min 53 s with the tool already installed and the browser build cold, at a load of about 50. [Evidence](../../../.orchestrate/evidence/GAME-SDK/WP100/README.md).
- 2026-12-23 Planner, for [River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun), which spent about 20 of its first 46 minutes compiling the engine and queueing: WP149 is a heading, for after the first release. The tool keeps one
  build folder for each engine revision, compiler and profile, outside every game. WP100's `outside_game.py` shows it works. Prebuilt engine libraries stay unplanned. No item changed.
