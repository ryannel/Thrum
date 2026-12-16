# GAME-SDK plan

[Design](DESIGN.md), [integration checks](DESIGN.md#sdk-integration-checks), [items](DONE.json), [log](LOG.md),
[modules](../ARCHITECTURE.md#track-7-the-game-sdk)

## Open for the user

- Assumption: One to four repeating layers per surface plus independent wetness covers the first valley.
- Assumption: the release package is `thrum-engine` (imported as `thrum`); publishing, licensing, app signing and hosting remain the owner's decisions, and the checkout keeps its `cargo play` alias until WP10.
- Assumption: `SIM-3D` and `AUDIO` back 3D space and sound; terrain shares one source for drawing and collision, solid-shape edits apply on restart while appearance edits redraw live, and pads run on Mac and Chrome while phones use touch.
- Assumption: contract-launched `thrum serve` hosts keep saves in memory only, invite links require a configured game page (typed code entry waits for text fields), [code reload](DESIGN.md#code-that-reloads) preserves or re-enters solo worlds by compatibility, Mac exports are unsigned, `--ios` exports target the simulator, and lead-commissioned fresh readers judge the built book in WP25 and WP8.
- Assumption: a game's rules may not use atomics, locks, lazy statics, thread-locals or unsafe code at all, as `SIM-2D` WP4 refuses them for the engine's rule packages.
- Assumption: WP51 changes every save, recording and join-image identity once; none made before it loads.
- Assumption: WP56 refuses a level over its scene's declared tile limit; tile storage does not grow.
- Assumption: rules can read the solved water sample. A plant’s unsigned variation seed selects an entry in the family’s declared order by remainder.
- Assumption: local ground starts with disjoint rectangular patches at twice or four times base resolution, feathered to base heights at the perimeter.
- Assumption: dev `.ron` edits keep the world unless solid level geometry changed; foreground Mac reload focus moves to WP93.

## WP1 Scenes, phases and rules in plain Rust against one crate: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP1-review.md)

## WP11 Prefabs, variants, attachment and despawn: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP11-review.md)

## WP20 Reliable rules checks and cached test builds: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP20/check-fixed-items.json)

## WP2 Identical 10,000-agent simulation on Mac, Chrome and iPhone simulator: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP2-review.md)

## WP21 Linked game fixtures run within the fast test budget: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP21-review.md)

## WP12 Headless platformer with a level file: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP12-review.md)

## WP22 Compile-error fixtures keep reporting as the build directory grows: done

[Design](DESIGN.md#compiler-arguments-for-compile-error-fixtures-wp22)

## WP3 One-command 2D game and capture on Mac and Chrome: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP3-review.md)

## WP23 A game in its own repository runs from a template: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP23-review.md)

## WP33 Screen clicks and paused choices: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP33-review.md)

## WP6 A status display, a menu and a modal choice: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP6-review.md)

## WP28 External game inspection and edits: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP28-review.md)

## WP29 In-game tools shortcut: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP29-review.md)

## WP32 Game control through `thrum mcp`: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP32/index.md)

## WP24 `thrum` is ready to publish: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP24-review.md)

## WP34 The workspace checks on Linux and Windows: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP34-review.md)

## WP13 Saves, resumes, player progress and replays: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP13/portable-replay-proof.md)

## WP5 Mac-hosted crowd with Chrome and Mac guests: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP5-review.md)

## WP31 A game's tools work in a match: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP31-review.md)

## WP7 Touch controls on the iPhone simulator: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP7-review.md)

## WP15 Gamepads on Mac and Chrome: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP15-review.md)

## WP43 The guest's in-game panel test passes: done

[Items](DONE.json)

## WP42 The workspace type-checks on Linux and Windows with sound: done

[Items](DONE.json)

## WP18 Sound on Mac and Chrome, with layered music: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP18-review.md)

## WP45 A second `thrum run` compiles nothing: done
[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP45/README.md)

## WP46 Checks reject persistent rule state and test each refusal: done

[Design](DESIGN.md#the-rules-check-refuses-process-local-state-and-each-refusal-is-tested-wp46)

## WP30 Code changes reload within seconds while preserving the world

## WP90 Agents see code, shader, content and asset edits in seconds

[Design](DESIGN.md#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93)

## WP91 Replays trace one input across UI, rules and screen state

[Design](DESIGN.md#tracing-one-input-through-a-replay-wp91-and-wp92)

## WP92 CLI and MCP trace inputs with submitted pixel diffs

[Design](DESIGN.md#tracing-one-input-through-a-replay-wp91-and-wp92)

## WP86 Two outside projects try painting and sampling ground

[Design](DESIGN.md#authoring-surface-layers)

## WP47 Structural edits cannot alias components in the next rule

WP47 to WP56: [the code review's fixes](DESIGN.md#the-code-reviews-engine-fixes-wp47-to-wp56).

## WP48 Unreadable saves survive startup and players see a warning

## WP49 Games tolerate broken settings and iPhone keeps bindings

## WP50 Disk writes never stall ticks or frames

## WP51 Documentation, visibility and binding edits preserve compatibility

## WP52 A misspelt or unsupported key in `#[bind]` is a compile error

## WP53 Invalid peer headings and world images are refused

## WP54 Failed hosting preserves solo play and reconnects restore seats

## WP55 Swept shots test only nearby bodies

## WP56 Levels draw every tile within the limit and reject overflow

## WP57 Two outside programs try the proposed terrain and camera API

[External terrain and capture](DESIGN.md#external-terrain-and-capture) governs WP57–WP73. Start the landscape proof driver.

## WP58 A project validates its own height grid and matching surface

## WP59 One cook produces adjoining ground tiles and collision

## WP60 A headless game reads the ground under a walk

## WP61 A project recooks changed inputs without changing the engine

## WP62 A scene restores named views and daylight at a held tick

## WP63 Offscreen Metal draws a project's tiled ground in daylight

## WP64 An outside project captures four camera marks and sees its edits on the same Mac pin

## WP65 Hardware Chrome captures the same bare ground and camera marks

## WP87 An outside game paints ground and samples its own surface layers

[Design](DESIGN.md#authoring-surface-layers)

## WP74 Two outside agents try the inspection and edit commands

[Inspect, replay and change an external scene](DESIGN.md#inspect-replay-and-change-an-external-scene) governs WP74–WP82. Extend WP57’s driver.

## WP75 A clean project discovers what each target accepts

## WP76 A maker previews a cook and finds what a material changes

## WP66 A survey cooks one bounded flowing river reach

## WP67 A game queries both banks of the cooked river

## WP68 Offscreen Metal shows the bend, dry gravel and running shallows

## WP69 Hardware Chrome follows the same river reach and views

## WP70 A game holds sunset and replays cloud and river mist edits

## WP71 A project binds plant families, rocks and deadwood by stable identity

## WP72 A planted tree stays rooted from the trail to the overlook

## WP73 A maker measures the same bank-to-overlook walk on both targets

## WP77 One unattended replay returns images and measured intervals

Reuse WP73’s walk and profiles.

## WP85 A maker sees which systems took time, held memory and culled work in one frame

Extend WP73 and WP77 in [V11–V13](DESIGN.md#inspect-replay-and-change-an-external-scene).
Link WP85’s providers before release.

## WP78 A maker previews a change by ID, family or region

## WP83 A project cooks finer ground across a tile edge

[Local ground](DESIGN.md#local-ground-after-the-uniform-grid-proof) governs WP83–WP84.

## WP84 A walk returns to the same refined bank after eviction

## WP88 Paint stays anchored when a refined bank leaves memory and returns

[Design](DESIGN.md#authoring-surface-layers)

## WP89 A game reads grounded pieces after a refined bank returns

Repeat [the crossing](DESIGN.md#grounded-instances-on-return) on real WP84 admission after WP88. Publish the installed examples and report the revision to the lead.

## WP79 An agent inspects the layers of a submitted frame

## WP80 An agent follows a pixel back to the authored instance

## WP81 A game applies and reverses one committed change

## WP82 An agent measures a cut, returns to the site and restores the tree

## WP4 A 3D game runs with sky, moving models and sliders on Mac and Chrome

Reuse WP62–WP65.

## WP14 Mac hosts a responsive 3D match with Chrome

## WP16 A headless character climbs steps and stops at walls

Extend WP60.

## WP17 A third-person character stands on the rendered terrain on Mac and Chrome

Reuse WP59.

## WP35 Three games demonstrate navigation, herd movement and foot planting

Gets items after the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). Needs NAVIGATION WP7,
NPC WP2 and ANIMATION WP2.

## WP36 Three games demonstrate decisions, memory, turn-taking and distant sleep

Gets items after track 10's approval. Needs NPC WP6,
WP11 and WP12 and ANIMATION WP8.

## WP37 Spawned solids block movement until despawn

## WP38 AI rivals share player controls, resolve together and yield to late joiners

## WP39 Saves restore pursuit, decisions, perception and claims

## WP40 A character takes advice from outside the tick, replayed exactly

## WP41 A two-legged character moves by motion matching, waves and reaches

## WP44 Games support double and triple speed and a day clock

Gets items after track 10's approval. Needs WP36 and NPC WP6.

## WP26 Friends join by invite code and reclaim dropped seats

## WP27 Export Mac, web, Xcode and Linux host builds

## WP25 A standalone SDK book includes playable games and llms.txt

Ask the lead to commission WP25.3’s fresh reader.

## WP8 A newcomer builds 2D, 3D and online games from the book

Ask the lead to commission three fresh readers.

## WP93 Foreground Mac window and panel reload sitting

Preflight WP93.1 access before taking the GPU lock.

## WP19 The owner evaluates 2D and 3D games with gamepad and sound

## WP9 The SDK showcase passes V1 exit from the games repository

## WP10 The SDK replaces the old kit and guides
