# GAME-SDK-3D: 3D starters, cameras, workflow trials and proving scenes

[Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[Game SDK core design](../GAME-SDK/DESIGN.md) ·
[creative development brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md)

## Purpose and scope

On 20 December 2026 [track 15](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics)
assigned twenty-seven later game-facing SDK work packages (`WP121` to `WP147` in
[`GAME-SDK`'s design](../GAME-SDK/DESIGN.md#the-later-work-packages-wp121-to-wp147)) behind `GAME-SDK`'s
sixty-package queue, with no headings in `GAME-SDK/PLAN.md` because that file was at its word limit.
Asked whether `WP121` to `WP147` (3D starters, cameras and the five proving scenes) should go into a
second module or stay in `GAME-SDK`'s queue, the owner answered: `"Second module"`.

`GAME-SDK-3D` is that module (`WP1` to `WP27`, and `WP28` and `WP29`, added on 23 December for
[River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun)). It makes the 3D starters, follow and sequenced cameras,
local patch and path edits, save migration and controller trials, event-fired effects and speech, ragdoll
recovery, broken-wall routing, hybrid-baked scenes and the five end-to-end proving scenes visible and
schedulable in their own queue alongside `GAME-SDK`, without moving any 3D work ahead of the V1 game or
reordering `GAME-SDK`.

### Decisions from [VISION.md](../VISION.md#decisions) and [ORCHESTRATE.md](../../../ORCHESTRATE.md)

- **Decision 9 (post-V1 breadth and cohesive design).** Every public call added here fits one cohesive
  Rust SDK (`thrum`), judged against Unreal, Unity and Godot; genre-specific mechanics belong in the
  starter or proving scene, never in an engine crate.
- **Decision 10 (designers and agents iterate on the same game).** Every starter and proving scene runs
  through the public `thrum` crate, `thrum` CLI and `thrum mcp`, supports `PLAY-REVIEW` takes and
  plain-text markers, and keeps authoring and dev controls out of shipped exports.
- **Decision 11 (first-class 3D physics).** Dynamic bodies, contacts, joints, vehicles, ragdoll
  transitions, deformables and destruction (`DYNAMICS-3D`, `DEFORMABLES`, `SIM-3D`, `ANIMATION`) are
  consumed through the public SDK with identical authoritative simulation in headless tests, play and
  replay.
- **Decision 12 (dynamic lighting by default, optional bakes that nothing waits for).** Starters and
  proving scenes run dynamic lighting out of the box; settlement and village bakes (`WP21`, `WP22`) are
  opt-in optimisations whose edits never stall or display stale lighting.
- **Decision 13 (engine first, engine fixtures only).** Every check runs offline with
  `thrum-characters`, `thrum-environments` and `thrum-assets` absent and no external generator or
  network service installed ([track 15 ruling 7](../ARCHITECTURE.md#seam-rulings-for-track-15)).
- **Must not change.** [Contracts](../../design/CONTRACTS.md) C01–C13 except with their producers and
  consumers; no GPL or share-alike code or data; Broadsides is never modified; the V1 game still comes
  first.

## Ownership and how builders in `GAME-SDK` and `GAME-SDK-3D` work at once

Both modules write to `crates/thrum` (package `thrum-engine`), `tools/thrum-cli` and `docs/sdk/`.
To let one builder in `GAME-SDK` and one builder in `GAME-SDK-3D` build and merge concurrently without
stepping on each other's work, ownership is split by capability and shared files follow five collision
rules ([seam ruling 9 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15)).

### Who owns what

| Area | `GAME-SDK` owns | `GAME-SDK-3D` owns |
|---|---|---|
| `crates/thrum/src/` | Core runtime, world, rules profile, queries, prefabs, scenes/phases, input/pads/touch, 2D looks/cameras/backdrops, UI, saves/recordings/input-trace/off-tick-writer base (`WP13`, `WP48`, `WP50`, `WP91`, `WP104`, `WP109`), multiplayer/lobby (`WP5`, `WP26`, `WP114`, `WP116`), external terrain/river/valley sequence (`WP57`–`WP96`), first-release 3D base (`WP4`, `WP14`, `WP16`, `WP17`: `Model`, orbiting/pitching `Camera3d`, `Collider3d`/`Space3d`/`Level3d`/`Move3d`, `Aim`), game-AI base (`WP35`–`WP41`, `WP44`), camera effects (`WP118`) | Additive submodules for its own implementation bodies (`src/save/rename.rs` in `WP2`, `src/frame/camera3d_follow.rs` in `WP3`–`WP4`, `src/frame/camera3d_sequence.rs` in `WP5`, patch/path helpers in `WP8`/`WP10`, speech captions, preset selection, traversal, event-once effects and ragdoll recovery in `WP13`–`WP20`), plus narrow, non-breaking integration hooks in `src/save.rs` and `src/content.rs` (only after `GAME-SDK:WP13`, `WP48` and `WP50` are `Done`) and in `Camera3d` / hosted view-cut settlement under `src/frame/` and `src/game/` (only after `GAME-SDK:WP17` is `Done`) |
| `tools/thrum-cli/` | Shared CLI parser, command table (`WP119`), cooker inspection (`WP120`), launch/reload/dev-link/MCP core (`WP23`, `WP28`–`WP32`, `WP90`, `WP92`, `WP148`), exports (`WP27`), `2d`, `platformer`, `top-down`, `multiplayer` and `3d` (`WP4`) templates | Genre starter templates in dedicated folders under `tools/thrum-cli/templates/<starter>/` (`first-person`, `architecture`, `strategy`, `outdoor`, `open-world`, `vehicle`, `third-person`) and narrow additive `NAMES` and `create` dispatch arms in `tools/thrum-cli/src/template.rs` (only after `GAME-SDK:WP4` is `Done`) |
| `docs/sdk/` | Book structure, guard (`scripts/test_sdk_guides.py`), site (`WP97`), whole-book audit (`WP8`), and chapters for `GAME-SDK`'s surface | Dedicated 3D/starter/camera chapters (`first-person.md`, `cameras-3d.md`, and later starter chapters) appended to `docs/sdk/README.md`, plus targeted additive sections in an existing chapter (`saves.md` in `WP2`) only when extending that chapter's own topic |
| `examples/` and scratch fixtures | `crowd-sdk`, kit migrations (`WP4`), and sibling `v1-game` migration (`WP9`, `WP10`) | Standalone scratch proof games in `tmp/` or `.orchestrate/evidence/GAME-SDK-3D/` pinned to the local checkout, and tracked proving scenes (`WP23`–`WP27`) in dedicated `examples/` folders only when a work package delivers one |

### Where the two modules could collide, and the five rules

1. **Shared SDK and CLI files (`crates/thrum/src/`, `Cargo.toml` and `tools/thrum-cli/src/template.rs`).**
   `GAME-SDK-3D` places new implementation bodies in its own submodule files and template directories,
   and edits `crates/thrum/src/lib.rs`, `pub mod prelude` and `crates/thrum/Cargo.toml` with narrow,
   additive `mod` and `pub use` lines only — never renaming, removing or altering any signature
   `GAME-SDK` owns or reformatting unrelated exports. Where an extension requires a narrow, non-breaking
   integration hook in an existing file, `GAME-SDK-3D` touches that file **only after the `GAME-SDK`
   work package that settles it is `Done`**: `crates/thrum/src/save.rs` (`SlotBytes::read_at` and the
   native writer fault-injection seam) and `crates/thrum/src/content.rs` (a pure, `Mutex`-free retired
   `Id<T>` remap hook usable inside `src/rules.rs`) after `GAME-SDK:WP13`, `WP48` and `WP50`;
   `Camera3d` and hosted view/cut settlement (`crates/thrum/src/frame/` and `crates/thrum/src/game/`)
   after `GAME-SDK:WP17` (and `GAME-SDK:WP62` for `WP5`); and `tools/thrum-cli/src/template.rs`
   (`NAMES` and `create` dispatch arms) after `GAME-SDK:WP4`. Every new public item carries a runnable
   doctest and exposes only `core`/`alloc`/`std` (and `thrum_derive`) types so
   `scripts/sdk_surface.py check` passes on both `--no-default-features` and default features.
2. **`crates/thrum/tests/it.rs`, `tools/thrum-cli/tests/it.rs` and `.config/device-tests.tsv`.** Both
   modules add integration tests to the single `it` binary per package (`ORCHESTRATE.md` forbids
   unplanned test binaries). Each `GAME-SDK-3D` work package puts its tests in its own file
   (`crates/thrum/tests/<topic>.rs`), inserts `mod <topic>;` in alphabetical order in `tests/it.rs` (not
   appended at the bottom where two merges collide), and records CPU test cases in
   `.config/device-tests.tsv` if touched by device-test inventory checks. When a test requires
   `--features dev`, `it` is already covered on `thrum-engine`'s feature line in `.config/long-tests.txt`.
3. **The SDK book (`docs/sdk/README.md`, `docs/sdk/reference-only.toml`, `docs/sdk/llms.txt` and
   `docs/sdk/llms-full.txt`).** `scripts/test_sdk_guides.py` fails any merge touching `crates/thrum`,
   `tools/thrum-cli` or `docs/sdk/` if a public name, command, flag, MCP argument, feature or template is
   untaught or if `llms.txt` / `llms-full.txt` are stale. **Because `llms-full.txt` concatenates every
   chapter and the rendered rustdoc reference, `llms.txt` and `llms-full.txt` are the primary merge
   collision point between concurrent `GAME-SDK` and `GAME-SDK-3D` builders.** Rules:
   - Teach new public names and templates in `GAME-SDK-3D`'s own chapters in the same landing (never hide
     game-maker APIs in `docs/sdk/reference-only.toml`), and append new numbered chapter entries at the
     end of `docs/sdk/README.md` without rewriting `GAME-SDK`'s core-template count prose in
     `docs/sdk/README.md` or `docs/sdk/new.md` (if `new.md` is updated for genre starters, add a separate
     "Genre starters" table below the core templates).
   - Never edit `docs/sdk/llms.txt` or `docs/sdk/llms-full.txt` by hand; always regenerate them with
     `python3 scripts/sdk_book.py write` immediately before `./dev check`, and rerun
     `python3 scripts/sdk_book.py write` after rebasing onto `main` whenever `GAME-SDK` landed meanwhile.
4. **Shared CLI dispatch and other modules' crates.** `GAME-SDK-3D` never edits shared CLI argument
   parsing or `mcp.rs` dispatch (`GAME-SDK` WP119 owns the command table; `PLAY-REVIEW`, `PLAYTEST`,
   `BENCHMARKS` and `LIGHT-BAKING` own `src/{review,playtest,bench,bake}/`), and never edits
   `examples/bodies-sdk` (`SIM-2D` conformance), `examples/helm-course` (`PLAYTEST`) or
   `crates/thrum-review` (`PLAY-REVIEW`).
5. **Root `Cargo.toml` and `.config/architecture.toml`.** Starter trials and proof games build in
   isolated scratch directories (`THRUM_SOURCE_URL` pointing at the local checkout, `--locked --offline`
   where workspace caches apply) rather than registering temporary packages in the workspace root. Only a
   permanent engine dependency edge or a tracked proving scene updates `Cargo.toml` and
   `.config/architecture.toml`.

## Mechanisms

### 1. Replaying a marked 2D physics failure with changed friction (WP1, brief H1)

`SIM-2D` WP13 delivered deterministic 2D rigid bodies (`Body2d`, `Physics2d`, `Contact2d`, `physics::step`)
and the stack/shot showcase (`examples/bodies-sdk`), and `PLAY-REVIEW` WP1–WP2 deliver content-addressed
retained takes and 160-character plain-text markers (`thrum-review` and `tools/thrum-cli/src/review/`).
Before 3D starters land, `WP1` closes the physics-and-review loop on a small SDK 2D stack and fast-shot
fixture (staged outside `examples/bodies-sdk` so `SIM-2D`'s retained conformance vectors stay untouched):

- Under low floor and crate friction, a lateral impact slides and topples the stack past an authored
  support threshold at a deterministic failure tick `T_fail` (emitting `Contact2d`
  `ContactKind::Began` and `ContactKind::Pressed` events); the session retains the take
  (`PLAY-REVIEW` WP1), captures committed-tick stills and a paused step-by-step T2 `fixed` sequence
  through `thrum mcp` (`experiment` / `picture`, without waiting on `PLAY-REVIEW` WP3's `thrum takes`),
  and copies a plain-text marker (`PLAY-REVIEW` WP2) for `T_fail`.
- A fresh process resolves the marker offline to its exact take, capture session, submission, tick pair,
  fraction, drawn publication and view, and replays the retained `Recording` under the original rules
  (`Game::play_recording` / `thrum run --replay`) with every tick digest matching bit for bit.
- Changing friction in the game's rules changes the rule-set identity, following `GAME-SDK`'s replay
  split: strict original-rule replay and inspection (`thrum run --replay`, `Game::trace_input` /
  `thrum trace`, and `PLAY-REVIEW` take restore) refuse the mismatched `rule_set` up front by naming
  both rule-set identities (`T0902`), while `Game::play_recording` / `Game::play_run` replays the
  compatible recorded inputs at their committed ticks under the higher-friction rules without enforcing
  the baseline's digests — keeping the stack standing, comparing per-tick world digests against
  `Recording::digests()` (and a paired higher-friction take) to report the exact first tick `<= T_fail`
  of digest divergence, and retaining matched stills and `fixed` sequences for side-by-side inspection
  on `mac-metal` and `chrome-webgpu`.

### 2. Save migration across an asset rename and unreadable-save safety (WP2, brief U3)

`GAME-SDK` WP13 built `#[derive(Save)]` with `#[save(version = n, from = Prior)]` and `Kept::renamed`,
`GAME-SDK` WP48 preserves corrupt, unreadable and `Loaded::Newer` slot bytes with `SaveStatus::Failed`
(keeping `Loaded::Newer` and unreadable slots untouched in place with writes refused, and setting damaged
slot bytes aside into a sibling backup copy before the next committed write), and `GAME-SDK` WP50 moves
native slot writes (`temp` file, `sync_all`, atomic `rename`) onto an off-tick background writer. One gap
remains when a game renames an asset, a content record or a kept prefab between releases:
`SlotBytes::read_at` currently validates content `Id`s while decoding the old version's bytes
(`DataReader::checking`), before `From<Prior>` can map the retired name to the current one.

- **Decode old layout first, validate converted current value after `From`.** Decoding a prior save
  version checks structural bounds and checksums on the stored bytes, runs the chain of `From`
  conversions into the current `SaveType` (giving `From<Prior>` a pure, `Mutex`-free retired content
  `Id<T>` and asset-name remap helper usable inside `src/rules.rs` under `sim2d_profile.py` without
  registering a startup `T0602` catalog check, alongside `Kept::renamed`), and then runs `__validate()`
  and `SaveCheck` against the receiving game's live content and prefab catalogs. Thus a v1 save
  referencing a renamed asset, content ID or prefab migrates cleanly to v2 when mapped, while an
  unmapped retired ID in the converted v2 value is still refused by `SaveCheck`.
- **Interrupted writes and corrupt/newer slots.** On `WP50`'s background native writer, slot writes
  write to a sibling temporary file, sync and atomically rename; if a write fails mid-flight before
  rename, the previous valid `.save` bytes remain byte-for-byte intact and a retry completes cleanly.
  `Loaded::Newer` slots refuse writes and keep their live slot bytes untouched, while corrupt/damaged
  slots preserve their exact original bytes (untouched while unwritten, or in `WP48`'s sibling set-aside
  backup copy when an auto-persisted slot next writes), both surfacing an actionable reason naming the
  slot and cause on Mac and Chrome storage.
- **Replay compatibility stays distinct from save migration.** Save migration converts persisted `Save`
  slots (`SlotBytes`) across game versions. Strict original-rule replay and inspection
  (`thrum run --replay`, `Game::trace_input` / `thrum trace`, and `PLAY-REVIEW` take restore) remain
  pinned to the recording's `rule_set` identity and refuse mismatches up front by naming both rule-set
  identities (`T0902`), while permissive changed-rule `Game::play_recording` / `Game::play_run` decodes
  non-save scene entries, commands and settings through `restart::decode` against live catalogs without
  running `Save` migrations (refusing a retired content `Id` directly in recorded inputs, while
  `Backend::Replay` never writes live save slots).

### 3. 3D starters from the public book alone (WP3, WP6, WP7, WP9, WP11, WP12, WP17; briefs G1–G7)

Each starter is a small, complete game template or example written solely against `thrum`, taught in
`docs/sdk/` and runnable outside the engine checkout without internal helpers:

- **First-person walk (`WP3`, `G1`).** Builds on `GAME-SDK` WP4 (`Model`, `Camera3d`, `3d` template),
  WP16 (`Collider3d`, `Space3d`, `Level3d`, `Move3d`) and WP17 (`Terrain`, `Aim`, `invert_y`). Adds
  first-person eye framing on `Camera3d` (eye offset on the controlled character with pitch clamping, no
  third-person boom pullback, and an eye-forward ray query helper so look and interaction share one eye
  ray), plus the `first-person` template and chapter. Proved by a fresh subagent given only the installed
  `thrum` tool (`thrum docs`) and an empty directory outside the checkout, walking over ground and steps,
  interacting with a prop in reach, passing a headless `cargo test` checkpoint and running on `mac-metal`
  and `chrome-webgpu`. Once `WP4` (`K1`) lands, third-person framing is one camera rig choice away.
- **Architecture (`WP6`, `G5`).** Exterior daylight (`ATMOSPHERE`), an interior room lit through its
  openings (`LIGHTING` WP2 and WP5), and live material swapping on a selected placement without altering
  sibling instances sharing the mesh.
- **Strategy (`WP7`, `G7`).** Overhead camera, box/click group selection, `GAME-SDK` WP35 routes and
  group steering (`NAVIGATION` WP7, `NPC` WP2) round an obstacle, clear blocked-order reporting, and
  identical headless replay under competing orders.
- **Outdoor (`WP9`, `G2`).** Combines physical sky, Sun, moving clouds, river reach, rain and ground
  wetness (`GAME-SDK` WP70, `ENVIRONMENT` WP1–WP2) with a one-line SDK weather control, verified across
  dawn, noon, sunset and night in motion.
- **Open world (`WP11`, `G3`).** Turns `WP8`'s local patch into an explorable starter where a cut tree is
  restored (`GAME-SDK` WP78, WP81, WP82) and collision/navigation overlays explain a blocked walk.
- **Physical vehicle (`WP12`, `G6`).** Drives `DYNAMICS-3D` WP6 and WP11's sprung, tyre-grip vehicle round
  a short course under two game-owned steering laws, keeping handling rules in the game.
- **Third-person (`WP17`, `G4`).** Combines `WP3`, `WP4` (`K1`) and `ANIMATION` WP20 (`A2`) for climbing,
  reaching, obstructed turns and a book-only rig/action swap.

### 4. Follow and sequenced 3D cameras (WP4 and WP5; briefs K1 and K2)

- **Obstructed follow camera (`WP4`, `K1`).** Extends `GAME-SDK` WP17's pitching boom into a full
  third-person follow rig: left/right over-shoulder framing on slopes, doorway traversal and wall
  pull-in using swept sphere/whisker clearance against `Level3d` so the near plane never clips inside
  walls or hillsides, smooth damped recovery once clear, explicit camera-cut history reset (`C07`,
  staying latched across any dropped/unsubmitted picture and clearing on the first submitted picture),
  and view-local trauma/shake in `Screen<Camera3d>` that cannot steer the player or perturb authoritative
  `Transform3d` or `Moved3d` contacts.
- **Programmatic camera sequencing (`WP5`, `K2`).** Extends `GAME-SDK` WP62's named views and `WP4`'s rig
  with code-driven camera shots: a spline/keyed rail, look target, depth-of-field/focus handoff, hard cut
  (resetting temporal reconstruction and motion-blur history), deterministic forward and backward seek to
  matched views, and clean blend/cut return to player control — with no UI timeline editor.

- **A first-person game with something in its hands (`WP28`, a heading).** [River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun), a shotgun demo, had to patch the
  engine's camera for this. `WP3`'s eye position is enough for walking and not for holding. The renderer already takes any up direction and near
  plane, so this is work on `Camera3d` and on one drawn layer. These choices hold:
  - **The camera can roll** about its line of sight, as it can in Unreal, Unity, Godot and Bevy. Roll is screen state, like shake: it tilts the picture and
    never changes where the rules aim. At zero the horizon is exactly level.
  - **The near plane is a number on the camera,** 0.1 m unless set, and everything that reads it follows: culling, depth
    reconstruction, the water lens and named views.
  - **A held model is an ordinary model marked as held.** It is drawn in the same scene, light and shadow, with its own field of view and a depth
    scaled toward the eye, so a wall can't cut it. [Unreal](https://dev.epicgames.com/documentation/unreal-engine/first-person-rendering) and
    [Godot](https://docs.godotengine.org/en/latest/classes/class_basematerial3d.html) do this. A second camera, as Unity's camera stack uses, is not taken: it would
    need its own light, shadow and motion.
  - **The engine answers where a held point is in the world,** so a shot, its smoke and its flash leave from where the picture shows the muzzle.
  - **A muzzle flash is a `PARTICLES` WP3 flash** at that point. That package builds the light that lives for two frames, and this one hands it to an SDK game. Shadows from it
    are `LIGHTING` WP8's.
  - **Recoil is the game's.** The `first-person` starter gains one held thing with a kick on a spring, as an example to copy. No engine crate gains a gun.
- **One model in the game's own light (`WP29`, a heading).** River Gun's gloves looked right in Blender and like bare skin at River Bend's dusk. Unreal,
  Unity and Godot show an asset under a chosen light without running the game. The tool puts one cooked model at a named view (`GAME-SDK`
  WP62) in a scene of the project, under that scene's sky and exposure, and returns stills from several sides. It draws with the game's
  own renderer and settings, never a studio light of its own, because a second look is what misled River Gun.

### 5. Local world patches and spline path edits (WP8 and WP10; briefs W1 and W4)

- **Patch from instances, placement rule and raw geometry (`WP8`, `W1`).** On `GAME-SDK` WP57–WP59 and
  WP71, an agent builds a local patch from a fixed instance list, a custom Rust placement rule and raw
  mesh geometry, modifies a constraint through public calls without generator internals, and verifies
  stable IDs, ground height, collision and exclusion queries, feeding any API friction back before later
  starters build on it.
- **Spline path and spur across a tile border (`WP10`, `W4`).** On `WP8`, `GAME-SDK` WP87 and `TERRAIN`
  WP5, cuts a path and spur across a tile seam, repaints a bank, varies slope/moisture/spacing, reads
  back surface material, walkable width, support and collision, and undoes one edit without moving a held
  specimen tree. `CONTENT-LOOP` WP29 (`W5`) consumes this for long-walk streaming eviction.

### 6. Speech, controllers and device presets (WP13, WP14, WP15; briefs S5, U2, U7)

- **Localised speech and captions (`WP13`, `S5`).** On `AUDIO` WP7's named buses and `GAME-UI` WP10's
  localised layout, plays a spoken line with timed captions in the chosen language, falls back cleanly to
  captions when a recording is missing, seeks/resumes across interruption and guarantees one playback per
  event.
- **Controller rebinding and seat handoff (`WP14`, `U2`).** On `GAME-UI` WP10 and `GAME-SDK` WP15 and
  WP49, rebinds a pad, disconnects mid-modal, reconnects on another seat, updates button prompts and
  keyboard/touch fallbacks, and reports per-platform controller and accessibility coverage.
- **Affordable graphics preset (`WP15`, `U7`).** On `BENCHMARKS` WP6 and `GAME-SDK` WP27, selects a
  graphics preset from the capability record and memory budget, shows and persists the choice, and
  recovers cleanly from an unsupported saved preset.

### 7. Traversal, reactive events, physics recovery and hybrid bakes (WP16, WP18–WP22; briefs A4, E5, H14, H25, I14, I16)

- **Ladder and swim traversal (`WP16`, `A4`).** On `ANIMATION` WP20, `SIM-3D` WP4 and `NAVIGATION` WP4,
  drives a fixture adventurer up a ladder, through water and onto a ledge with support transitions, hand
  targets and blocked-exit handling in game rules.
- **One-shot footfall, hit and explosion effects (`WP18`, `E5`).** Connects `GAME-SDK` WP35 and
  `ANIMATION` WP7 clip marks plus `DYNAMICS-3D` contact/break events to `PARTICLES` and
  `AUDIO`, proving each committed event fires its burst and sound once across correction, replay and
  dropped pictures. Use [WP3 and WP4](../PARTICLES/DESIGN.md#who-supplies-the-hit) for the visual
  hit and blast, forwarding the committed identity and geometry unchanged. The rule already applied the
  impulse. The full SDK package still waits on E3 and E4. The battery uses the engine path directly.
- **Ragdoll get-up (`WP19`, `H14`) and broken-wall routing (`WP20`, `H25`).** On `ANIMATION` WP16,
  `SIM-3D` WP8 and `DYNAMICS-3D` WP6 and WP12: face-up and face-down recovery gated on support and
  overhead clearance (blocked under a low beam until moved), and breaking a wall so a character walks
  through the breach, routes round fallen rubble and reloads a save with identical blockage.
  `CONTENT-LOOP` WP31 (`H28`) consumes `WP19`.
- **Hybrid-baked settlement (`WP21`, `I14`) and broken wall under pending bake (`WP22`, `I16`).** On
  `LIGHT-BAKING` WP6, `BENCHMARKS` WP7, `DYNAMICS-3D` WP12 and `CONTENT-LOOP` WP17: bakes fixed
  settlement structures while trees, sky and weather stay live (invalidating stale jobs when instances
  move), and breaks a wall in a streamed village while a bake is pending so daylight enters on the next
  frame and stale shadows never reappear across eviction or rollback.

### 8. The five proving scenes (WP23 to WP27; briefs Q1 to Q5)

Each proving scene is an integration trial built solely on the public SDK by a fresh agent and judged in
motion on `mac-metal` and `chrome-webgpu` against shipped high-end references, with markers, replays and
cost records ([VISION.md](../VISION.md#creative-development-after-v1) step 7):

1. **The Journey (`WP23`, `Q1`)** — forest river to exposed ridge and back through changing weather,
   local tree/path edits, eviction and return (`WP9`, `WP11`, `CONTENT-LOOP` WP29, `PLAY-REVIEW` WP8).
2. **The Tavern (`WP24`, `Q2`)** — in from rain, shutting a door past firelight, cloth, wet wood, glass,
   indoor mist and occluded room audio (`WP6`, `LIGHTING` WP8/WP16/WP17, `ATMOSPHERE` WP32,
   `COOKED-DRAW` WP11, `AUDIO` WP8, held `PARTICLES` E1).
3. **The Adventurer (`WP25`, `Q3`)** — climb, reach, swim, ragdoll fall down steps, doorway stand-up and
   sequenced camera (`WP17`, `WP16`, `WP5`, `PLAY-REVIEW` WP8, `WP19`).
4. **The Workshop (`WP26`, `Q4`)** — carried crate on a hung platform, load swung on a rope through a
   breakable wall, fast ball at the stack and marker reopen with edited joint limit (`DYNAMICS-3D`
   WP8/WP9, `DEFORMABLES` WP2, `WP20`, `PLAYTEST` WP9).
5. **The Battlefield (`WP27`, `Q5`)** — hundreds of non-player characters through a choke point under
   fire with a delayed peer, knocked barricade, ragdolls, priority voices and confirmed physical
   correction (`WP7`, `PLAYTEST` WP7, `WP18`, `AUDIO` WP10, `NPC` WP6, `GAME-SDK` WP14, `ANIMATION`
   WP16, `WP20`, `SESSION` WP11).

## Work package map (former `GAME-SDK` `WP121` to `WP147`)

Ordered so work whose prerequisites are ready or actively building stands at the head of the queue,
every within-module dependency points earlier in the list, and the five proving scenes close the module.

| `GAME-SDK-3D` | Brief | Former `GAME-SDK` | Outcome | Prerequisites |
|---|---|---|---|---|
| `WP1` | H1 | `WP124` | A marked failure of the 2D stack is replayed with the friction changed | `SIM-2D:WP13`, `PLAY-REVIEW:WP2` |
| `WP2` | U3 | `WP137` | An old save loads after an asset was renamed, and a save that cannot load is kept | `GAME-SDK:WP13`, `GAME-SDK:WP48`, `GAME-SDK:WP50` |
| `WP3` | G1 | `WP122` | An agent starts a first-person walk from the public docs alone | `GAME-SDK:WP4`, `GAME-SDK:WP16`, `GAME-SDK:WP17` |
| `WP4` | K1 | `WP127` | A follow camera gets through a doorway, shortens at a wall and recovers | `GAME-SDK:WP17`, `SIM-3D:WP4` |
| `WP28` | none | none | A first-person game holds something close to the eye, tilts its view with a kick and lights the place with a flash | `WP3`, `PARTICLES:WP3` |
| `WP29` | none | none | An agent sees one model in the game's own light without building the game around it | `GAME-SDK:WP4`, `GAME-SDK:WP62` |
| `WP5` | K2 | `WP128` | A game sequences a camera rail, a focus change, a cut and the return to the player | `WP4`, `GAME-SDK:WP62` |
| `WP6` | G5 | `WP130` | An architecture starter has daylight outside, a room inside and materials to swap | `WP3`, `LIGHTING:WP2`, `LIGHTING:WP5` |
| `WP7` | G7 | `WP132` | A strategy starter selects a group, sends it round an obstacle and reports a blocked order | `GAME-SDK:WP4`, `GAME-SDK:WP35`, `NAVIGATION:WP7`, `NPC:WP2` |
| `WP8` | W1 | `WP121` | A fresh agent builds a patch from an instance list, a placement rule of its own and raw geometry | `GAME-SDK:WP57`, `GAME-SDK:WP58`, `GAME-SDK:WP59`, `GAME-SDK:WP71` |
| `WP9` | G2 | `WP123` | The outdoor starter has sky, Sun, moving cloud, a river, rain and wet ground, and a game changes the weather in a line | `WP3`, `GAME-SDK:WP70`, `ENVIRONMENT:WP1`, `ENVIRONMENT:WP2` |
| `WP10` | W4 | `WP125` | A path and a spur are cut across a tile border, a bank is repainted, and one change is undone | `WP8`, `GAME-SDK:WP87`, `TERRAIN:WP5` |
| `WP11` | G3 | `WP126` | The patch becomes an open-world starter: a cut tree is put back and a failed walk is explained | `WP3`, `WP8`, `GAME-SDK:WP78`, `GAME-SDK:WP81`, `GAME-SDK:WP82` |
| `WP12` | G6 | `WP131` | A physical car is driven round a short course under two steering laws | `DYNAMICS-3D:WP6`, `DYNAMICS-3D:WP11` |
| `WP13` | S5 | `WP135` | A line is spoken with captions in the chosen language, and a missing recording falls back to text | `AUDIO:WP7`, `GAME-UI:WP10` |
| `WP14` | U2 | `WP136` | A controller is rebound, pulled out mid-choice and plugged back in on another seat | `GAME-UI:WP10`, `GAME-SDK:WP15`, `GAME-SDK:WP49` |
| `WP15` | U7 | `WP138` | A game picks a graphics preset the device can afford and shows the choice | `BENCHMARKS:WP6`, `GAME-SDK:WP27` |
| `WP16` | A4 | `WP133` | An adventurer climbs a ladder, swims and gets back onto a ledge | `ANIMATION:WP20`, `SIM-3D:WP4`, `NAVIGATION:WP4` |
| `WP17` | G4 | `WP129` | A third-person starter climbs, reaches and turns in a tight place | `WP4`, `WP3`, `ANIMATION:WP20` |
| `WP18` | E5 | `WP134` | A footfall, a hit and an explosion each fire their effect and sound once | `PARTICLES:WP3`, `PARTICLES:WP4`, later E3 and E4, `ANIMATION:WP7`, `GAME-SDK:WP35` |
| `WP19` | H14 | `WP139` | A fallen character gets up, face up or face down, once it has room | `ANIMATION:WP16`, `SIM-3D:WP8`, `DYNAMICS-3D:WP6` |
| `WP20` | H25 | `WP140` | A character walks through a broken wall and round its rubble, and a reloaded save blocks the same way | `DYNAMICS-3D:WP12`, `DYNAMICS-3D:WP6` |
| `WP21` | I14 | `WP141` | The fixed parts of a small settlement are baked while its trees, sky and weather stay live | `LIGHT-BAKING:WP6`, `BENCHMARKS:WP7`, `WP8` |
| `WP22` | I16 | `WP142` | A wall broken in a streamed village lets light in at once while a bake is pending | `BENCHMARKS:WP7`, `DYNAMICS-3D:WP12`, `CONTENT-LOOP:WP17` |
| `WP23` | Q1 | `WP143` | The Journey: a walk from a forest river to a ridge and back through changed weather | `WP9`, `WP11`, `CONTENT-LOOP:WP29`, `PLAY-REVIEW:WP8` |
| `WP24` | Q2 | `WP144` | The Tavern: in from the rain, a door shut, past fire, cloth, wet wood and glass | `WP6`, `LIGHTING:WP8`, `ATMOSPHERE:WP32`, `COOKED-DRAW:WP11`, `LIGHTING:WP16`, `LIGHTING:WP17`, `AUDIO:WP8`, held `PARTICLES` E1 |
| `WP25` | Q3 | `WP145` | The Adventurer: a climb, a reach, a swim, a fall down steps and getting up in a doorway | `WP17`, `WP16`, `WP5`, `PLAY-REVIEW:WP8`, `WP19` |
| `WP26` | Q4 | `WP146` | The Workshop: a crate on a hung platform, a load swung through a wall and a fast ball at the stack | `DYNAMICS-3D:WP9`, `DYNAMICS-3D:WP8`, `DEFORMABLES:WP2`, `WP20`, `PLAYTEST:WP9` |
| `WP27` | Q5 | `WP147` | The Battlefield: hundreds through a choke point under fire, with a delayed peer | `WP7`, `PLAYTEST:WP7`, `WP18`, `AUDIO:WP10`, `NPC:WP6`, `GAME-SDK:WP14`, `ANIMATION:WP16`, `WP20`, `SESSION:WP11` |
