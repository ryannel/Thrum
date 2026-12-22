# GAME-SDK plan

[Design](DESIGN.md), [integration checks](DESIGN.md#sdk-integration-checks), [items](DONE.json), [log](LOG.md),
[modules](../ARCHITECTURE.md#track-7-the-game-sdk)

## Open for the user

- Assumption: One to four repeating layers per surface plus independent wetness covers the first valley.
- Assumption: the release package is `thrum-engine` (imported as `thrum`); publishing, licensing, app signing and hosting stay the owner's, and the checkout keeps `cargo play` until WP10.
- Assumption: `SIM-3D` and `AUDIO` back 3D space and sound; terrain draws and collides from one source, solid-shape edits apply on restart and appearance edits live, and pads run on Mac and Chrome, touch on phones.
- Assumption: contract-launched `thrum serve` hosts keep saves in memory only, invite links need a configured game page (typed codes wait for text fields), [code reload](DESIGN.md#code-that-reloads) keeps or re-enters solo worlds by compatibility, Mac exports are unsigned and `--ios` exports target the simulator.
- Assumption: a game's rules may use no atomics, locks, lazy statics, thread-locals or unsafe code, as `SIM-2D` WP4 refuses them for engine rule packages.
- Assumption: WP51 changes every save, recording and join-image identity once; none made before it loads.
- Assumption: rules can read the solved water sample. A plant’s unsigned variation seed selects an entry in the family’s declared order by remainder.
- Assumption: local ground starts with disjoint rectangular patches at twice or four times base resolution, feathered to base heights at the perimeter.
- Assumption: dev `.ron` edits keep the world unless solid level geometry changed.
- Assumption: frame inspection ships for today's 2D scene first; the tool prints its book offline.
- Assumption: demo-game work is ordered as below, bugs first; the other choices of batches [one](DESIGN.md#choices-the-owner-can-overturn), [two](DESIGN.md#what-the-owner-can-overturn-in-the-second-batch) and [three](DESIGN.md#what-the-owner-can-overturn-in-the-third-batch) stand.

## WP1 Scenes, phases and rules in Rust: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP1-review.md)

## WP11 Prefabs and variants: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP11-review.md)

## WP20 Reliable rules checks: done

[Checks](../../../.orchestrate/evidence/GAME-SDK/WP20/check-fixed-items.json)

## WP2 Identical 10,000-agent simulation: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP2-review.md)

## WP21 Fast linked game fixtures: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP21-review.md)

## WP12 Headless platformer with level file: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP12-review.md)

## WP22 Compile-error fixtures keep reporting: done

[Design](DESIGN.md#compiler-arguments-for-compile-error-fixtures-wp22)

## WP3 One-command 2D game and capture: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP3-review.md)

## WP23 Template game in its own repository: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP23-review.md)

## WP33 Screen clicks and paused choices: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP33-review.md)

## WP6 Status display and menus: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP6-review.md)

## WP28 External game inspection and edits: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP28-review.md)

## WP29 In-game tools shortcut: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP29-review.md)

## WP32 Game control through `thrum mcp`: done

[Checks](../../../.orchestrate/evidence/GAME-SDK/WP32/index.md)

## WP24 `thrum` ready to publish: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP24-review.md)

## WP34 Linux and Windows checks: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP34-review.md)

## WP13 Saves and replays: done

[Checks](../../../.orchestrate/evidence/GAME-SDK/WP13/portable-replay-proof.md)

## WP5 Mac-hosted crowd with guests: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP5-review.md)

## WP31 Tools work in a match: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP31-review.md)

## WP7 Touch on the iPhone simulator: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP7-review.md)

## WP15 Gamepads: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP15-review.md)

## WP43 Guest panel test passes: done

[Items](DONE.json)

## WP42 Sound type-checks cross-platform: done

[Items](DONE.json)

## WP18 Sound and layered music: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP18-review.md)

## WP45 Second `thrum run` compiles nothing: done
[Checks](../../../.orchestrate/evidence/GAME-SDK/WP45/README.md)

## WP46 Checks reject persistent rule state: done

[Design](DESIGN.md#the-rules-check-refuses-process-local-state-and-each-refusal-is-tested-wp46)

## WP30 Code reloads keep the world: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP30-review.md)

## WP90 Agents see edits in seconds: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP90-review.md)

## WP91 Replays trace one input: done

[Checks](../../../.orchestrate/evidence/GAME-SDK/WP91/README.md)

## WP92 Input traces with pixel diffs: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP92-review.md)

## WP26 Invite codes: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP26-review.md)

## WP27 Exports: done

[Checks](../../../.orchestrate/evidence/GAME-SDK/WP27/check.py)

## WP25 Guides match today's SDK: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP25-review.md)

## WP97 The book's website plays Rockfall and Skylark

## WP85 An agent reads what one 2D frame cost

[Design](DESIGN.md#what-a-frame-cost-wp85)

## WP103 Follow camera in every picture

[Design](DESIGN.md#what-the-three-demo-games-asked-for-wp103-to-wp113) for WP103–WP113;
[WP99–WP102](DESIGN.md#what-the-story-led-2d-game-asked-for-wp99-to-wp102);
[WP114–WP116](DESIGN.md#what-the-swarm-game-asked-next-wp114-to-wp116).

## WP117 Traces keep a recorded camera

[Design](DESIGN.md#a-camera-that-follows-in-every-picture-wp103)

## WP114 Modal pause holds

## WP104 Whole-game recordings trace

## WP105 Three traps fixed

## WP115 Stepped picture clock

## WP119 Modules add their own `thrum` commands

[Design](DESIGN.md#the-tools-command-table-wp119)

## WP120 `thrum` reports what it cooks and inspects

[Design](DESIGN.md#what-thrum-can-cook-and-inspect-wp120)

## WP148 Unconfirmed-reload hang fixed

[Design](DESIGN.md#the-unconfirmed-reload-hang-wp148)

## WP106 Screen numbers and colours

## WP99 A 2D camera keeps to its level

## WP100 Any number of sprite sheets

## WP56 Tiles cost by view

[Design](DESIGN.md#a-level-draws-every-tile-it-has-within-a-limit-the-scene-sets-wp56)

## WP79 An agent sees what drew each pixel of a 2D frame

## WP80 An agent follows a 2D pixel to what was authored

## WP47 Structural edits cannot alias components in the next rule

[Design](DESIGN.md#the-code-reviews-engine-fixes-wp47-to-wp56) for WP47–WP55.

## WP101 A fade over the whole screen

## WP102 Backdrop layers behind the level

## WP116 Dressed lobby

## WP107 Frame parameters

## WP108 Shared rules code; `thrum cook`

## WP109 Many-tick trace pictures

## WP110 Keys; pointer in world

## WP111 Content enums

## WP112 Local seats trial

## WP113 Local seats

Items follow WP112.

## WP98 A watched game started with the display asleep still draws

[Handoff](DESIGN.md#docking-experiment-handoff-for-game-sdk)

## WP48 Unreadable saves survive startup and players see a warning

## WP49 Games tolerate broken settings and iPhone keeps bindings

## WP50 Disk writes never stall ticks or frames

## WP51 Documentation, visibility and binding edits preserve compatibility

## WP52 A misspelt or unsupported key in `#[bind]` is a compile error

## WP53 Invalid peer headings and world images are refused

## WP54 Failed hosting preserves solo play and reconnects restore seats

## WP55 Swept shots test only nearby bodies

## WP86 Two outside projects try painting and sampling ground

[Design](DESIGN.md#authoring-surface-layers)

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

## WP74 Two outside agents try the inspection and edit commands

[Design](DESIGN.md#inspect-replay-and-change-an-external-scene). Extend WP57’s driver.

## WP75 A clean project discovers what each target accepts

## WP76 A maker previews a cook and finds what a material changes

## WP4 A 3D game runs with sky, moving models and sliders on Mac and Chrome

Reuse WP62–WP65.

## WP14 Mac hosts a responsive 3D match with Chrome

## WP16 A headless character climbs steps and stops at walls

Extend WP60.

## WP17 A third-person character stands on the rendered terrain on Mac and Chrome

Reuse WP59.

## WP87 An outside game paints ground and samples its own surface layers

[Design](DESIGN.md#authoring-surface-layers)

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

## WP96 A maker sees which valley systems cost time and memory

[Why WP94–WP96 wait](DESIGN.md#what-the-3d-observations-wait-for-wp94-to-wp96)

## WP78 A maker previews a change by ID, family or region

## WP83 A project cooks finer ground across a tile edge

[Local ground](DESIGN.md#local-ground-after-the-uniform-grid-proof) governs WP83–WP84.

## WP84 A walk returns to the same refined bank after eviction

## WP88 Paint stays anchored when a refined bank leaves memory and returns

[Design](DESIGN.md#authoring-surface-layers)

## WP89 A game reads grounded pieces after a refined bank returns

[Design](DESIGN.md#grounded-instances-on-return)

## WP94 An agent inspects the layers of a 3D frame

## WP95 An agent follows a valley pixel to its source

## WP81 A game applies and reverses one committed change

## WP82 An agent measures a cut, returns to the site and restores the tree

## WP35 Three games demonstrate navigation, herd movement and foot planting

[Design](DESIGN.md#the-work-packages) for WP35–WP41, WP44.

## WP36 Three games demonstrate decisions, memory, turn-taking and distant sleep

## WP37 Spawned solids block movement until despawn

## WP38 AI rivals share player controls, resolve together and yield to late joiners

## WP39 Saves restore pursuit, decisions, perception and claims

## WP40 A character takes advice from outside the tick, replayed exactly

## WP41 A two-legged character moves by motion matching, waves and reaches

## WP44 Games support double and triple speed and a day clock

## WP8 A newcomer builds 2D, 3D and online games from the book

Ask the lead to commission three fresh readers.

## WP93 Foreground Mac window and panel reload sitting

Preflight WP93.1 access before taking the GPU lock.

## WP19 The owner evaluates 2D and 3D games with gamepad and sound

## WP9 The SDK showcase passes V1 exit from the games repository

## WP10 The SDK replaces the old kit and guides

## WP118 Camera effects and graphics settings

[What it waits for](DESIGN.md#lighting-and-the-camera-in-the-sdk-wp118-a-heading)
