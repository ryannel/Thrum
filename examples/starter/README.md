# Thrum starter

A small ruined place under a physically based sky: a stone wall with a doorway, paving, earth, rocks, a lamp and a
copper pot, with a camera, two Sun sliders, an exposure-zones toggle and a reloadable material hook. It sets no
rendering option, so the picture is [what any new scene gets](#the-look). It is 76 lines of game code ([src/main.rs](src/main.rs), counting non-blank, non-comment lines). The game names no
engine game types: it uses the sky kit in `thrum_app::sky`, which brings the typed controls, cooked meshes, the
ground, the material hook and the window.

## Run it

On a Mac, from the repository root:

```sh
./dev starter
```

If this is a fresh checkout, first run `rustup run stable cargo fetch --locked` once (see
[CONTRIBUTING](../../CONTRIBUTING.md)). `./dev starter` is `./dev scene examples/starter`, which:

1. builds `thrum-starter` and the `thrum-cook` cooker in release mode;
2. cooks [assets/](assets) into a store at `target/scenes/thrum-starter/store`;
3. starts `thrum-cook watch` on the same folders, so saved asset edits are cooked again;
4. opens the window with `THRUM_ASSET_STORE` set to that store, `THRUM_PARAMS` set to
   [starter.params.json](starter.params.json) and `THRUM_MATERIAL` set to [material.wgsl](material.wgsl);
5. stops the watcher when you close the window, or if the scene fails.

The panel beside the window holds the Sun's elevation and azimuth. Set `THRUM_REPORT=1` to print a frames report
(frame times and counters) when the window closes.

The first build links the cooker and prints a linker warning, `ld: no platform load command found in
'.../libintel_tex_2...', assuming: macOS`. It is harmless: the cooker's prebuilt texture-compression kernels carry no
platform tag, and macOS is the right assumption.

## Change it while it runs

- **Assets.** Save a change to `assets/meshes/rock.gltf` or `assets/textures/white.png` (any PNG of
  the same name). The watcher cooks a new generation, and the window logs
  `content generation N drawn` when it appears. A change it cannot draw, such as renaming the mesh
  away from the name `src/main.rs` places, logs `content generation N kept: <reason>` and the last
  drawn generation stays on screen. To experiment on a copy instead, set
  `THRUM_SCENE_ASSETS=/path/to/copy` before `./dev starter`.
- **Parameters.** Edit [starter.params.json](starter.params.json) (display values, in degrees) and
  save it. Unknown keys and out-of-range values are refused by name.
- **Material.** Edit [material.wgsl](material.wgsl), the scene's material hook, and save it. Its
  `cooked_surface` function returns the base colour, roughness, metalness and emission to shade
  with, and can use the fragment's `uv`, world position and normal; the file's comments list the
  fields and a moss example. One hook runs on every mesh placement, and it is not told which placement it is
  shading, so give different meshes different looks by world position. `emissive` is added radiance on the same
  scale as the sky's light, and exposure follows the sky: a lantern in a fresh scene needed about 60 to read as lit
  at dusk, and more in daylight. Bloom spreads a glow around whatever is much brighter than its surroundings. The new material draws once it compiles, which takes about a second,
  while the old one keeps drawing. A mistake is printed with its line and column, such as
  `material.wgsl:17:21: no definition in scope for identifier`, and the previous material keeps
  drawing.
- **The engine's own shaders.** Edit any `.wgsl` file under `crates/` or `examples/` and save it. The running scene
  compiles the change and draws it, and the world, camera and controls stay as they are. The terminal says what was
  compiled and how long each stage took. A mistake is printed with its file, line and column, such as
  ``crates/thrum-render/src/atmosphere/sky_draw.wgsl:20:53: invalid type for constructor component (in `atmosphere sky`)``,
  and the last good picture stays until a save compiles.
- **Code.** Edit `src/main.rs`, close the window and run `./dev starter` again.

Everything reloads when you save. The window checks the parameter file and the material every tenth of a second and
reloads one about a quarter of a second after its bytes stop changing, so an editor's burst of writes is one reload
and a save that changes nothing is none. Saving the parameter file never recompiles the material. A file that goes
missing for longer than half a second is reported, and the scene keeps its last values. `L` still reloads both at
once.

The window needs an awake, unlocked screen. On a locked or sleeping screen the display never asks for a frame, so
the window draws nothing and a `THRUM_FRAMES` run ends with `presented=0` and a note saying so. The command exits
nonzero even when build and cook succeeded: no presented frame means the window run did not succeed. Review frames with
the [offscreen capture](#review-a-frame-without-a-window) instead.

## Make your own scene

Run these steps from the engine repository root. The current scene command builds workspace packages, so keep
your scene in this checkout; a standalone project outside the workspace is not supported yet. The two root
configuration edits below register your package, without requiring any engine source. For a disposable exercise,
use a scratch clone of the repository if your working checkout must stay unchanged.

1. **Copy** this folder: `cp -R examples/starter examples/<name>`.
2. **Name** the package in `examples/<name>/Cargo.toml`: `name = "thrum-<name>"` (the binary has the same name).
   Rename `starter.params.json` to `<name>.params.json`; `./dev scene` passes the file named after the folder.
   Rewrite the copied `README.md`, the `description` in `Cargo.toml` and the doc comment at the top of
   `src/main.rs` for your scene.
3. **Join the workspace:** in the root `Cargo.toml`, find `[workspace]` and its `members = [...]` list.
   Insert `, "examples/<name>"` just before that list's closing `]`; keep every existing member. The list may
   occupy one long line. For example, a list ending in `"examples/water"]` becomes
   `"examples/water", "examples/<name>"]`.
4. **Register it** by appending this complete section to `.config/architecture.toml`:

   ```toml
   [packages.thrum-<name>]
   manifest = "examples/<name>/Cargo.toml"
   allowed_workspace_dependencies = ["thrum-app"]
   ```

5. **Run** `./dev scene examples/<name>`. The first run adds the new package to `Cargo.lock` (offline, nothing is
   downloaded) and says so; commit that change with the scene. Every later run cooks, watches and hot-reloads your
   `assets/` exactly as the starter does, and reuses the starter's build.

After that first run, rebuild, format and lint without opening a window (before it, `--locked` refuses, because the
package is not in `Cargo.lock` yet):

```sh
rustup run stable cargo build --locked --release -p thrum-<name>
rustup run stable cargo fmt -p thrum-<name>
rustup run stable cargo clippy --locked -p thrum-<name> --all-targets -- -D warnings
```

Count your lines after formatting, since rustfmt can add some.

When replacing the starter's meshes with your own, delete the copied files in `assets/meshes/` and `generate.py` once
your placements name the replacements. Update the copied `material.wgsl` comments to describe your mesh too.

Keep the shape of [src/main.rs](src/main.rs): one ordinary `main` calling `thrum_app::sky::run`
and a `scene` module containing `build`. The kit selects the Mac window or the Chrome runner;
do not guard your scene with `#[cfg(target_os = "macos")]`, since that removes it from the Wasm build.

## Write your scene

`thrum_app::sky::run(thrum_app::Config::new(name, title), build)` opens the window. `Config` lives at
`thrum_app::Config`; the scene types below live under `thrum_app::sky`. `build` returns
`Result<SkyGame, SkyBuildError>` from `thrum_app::sky`. Use `?` for control declarations and cooked setup.
Match `SkyBuildError::Control` or `SkyBuildError::Cooked` to distinguish them. A `SkyGame` is built from:

- `Controls`: the sliders and toggles shown in the panel and set by parameter files. `.slider(key, label, range)`
  takes `.default`, `.step` and `.display(Display::plain(decimals, unit))`, then `.add()?`; read it with
  `controls.get(slider)`. `.toggle(key, label, default)?` adds a checkbox; read it with `controls.is_on(toggle)`.
  Controls drive the sky, the Sun and the camera through the update closure. The material hook and the ground do not
  read them yet: the material changes when you edit its file, and the ground's colour is set when the scene is built.
- `Camera::look_at(position, target, vertical_fov_degrees)`.
- An update closure, run before every frame, that maps controls onto the `Sky`: `sun_elevation_degrees`,
  `sun_azimuth_degrees` and `camera`, a `Camera` (`sky.camera = Camera::look_at(...)`). A value the renderer cannot draw (for example a camera below the ground) is
  explained on standard error and the previous sky is kept.
- `sky.exposure_zones`: when true, the frame shows exposure in one-stop false-colour bands instead of the picture.
  Grey is a mid-grey card lit at the metered light, the blues and purples are 1–6 stops under, and lime, yellow,
  orange, red and pink are 1–5 stops over. White is 6 or more stops over. Use it to see whether a dim lantern or a
  bright sky is the problem before reaching for a light's intensity.
- `.with_meshes(placements)?`: cooked meshes from your `assets/`, drawn and hot-reloaded from the store
  `./dev scene` sets.
- `.with_ground(Some(colour))` or `.with_ground(None)`; see [The ground](#the-ground).

- `.with_local_lights(vec![PointLight { .. }])`: lamps, by position, reach in metres and linear RGB intensity in
  candela. A candle lantern is about 15; the Sun drowns it, and it lights a wall at night.

World units are metres with +Y up and the ground at Y = 0. North is -Z and east is +X; the Sun's azimuth runs
clockwise from north. Exposure follows a camera meter, so twilight reads dim rather than grey. `sky.toward_sun()` is
the unit vector from the scene toward the Sun, `[cos(e)·sin(a), sin(e), −cos(e)·cos(a)]` for elevation `e` and
azimuth `a`. To face the Sun at the horizon, let `t = sky.toward_sun()` and aim the camera at
`[position[0] + t[0], position[1], position[2] + t[2]]`.

`Config::new(name, title)` gives a 1600×900 window titled `title`, diagnostics prefixed with `name`, and
`THRUM_FRAMES=<n>` to close the window after `n` frames in scripted runs. Its fields are public: for example
`Config { window_size: [1280, 720], ..Config::new("thrum-x", "X") }`.

## The look

A `Look` holds every rendering choice that is not content. `SkyGame::new` starts from `Look::standard()`:

| Part | Standard |
|---|---|
| Sampling | the device's best temporal reconstruction: MetalFX on the Apple recipe, the portable resolve elsewhere |
| Occlusion | screen-space, 2 m |
| Bounced light | probes traced with hardware rays, or the screen-space bounce where the device has none |
| Reflections | screen-space |
| Camera | bloom at 0.05 |
| Display curve | `SdrToneMap::Standard`: a metered grey card near sRGB 118, a sunlit white near 235 |
| Exposure | an incident meter that also reads surfaces facing a low Sun |
| Air and land | `Aerosol::ORDINARY` (60 km of visual range) over brown earth that lights the scene from below |

Change one part with its own call, such as `.with_reflections(ReflectionsRequest::Off)`, `.with_air(Aerosol::HAZY)`,
`.with_land_colour([0.6, 0.5, 0.35])` or `.with_sdr_tone_map(SdrToneMap::NeutralHighlights)`, or pass a whole look with
`.with_look(Look { .. })`. `Look::reference()` is the bare picture for exact comparisons and for measuring one feature
at a time. What each request became on the device, and why it fell back, is printed when the scene is prepared and with
every capture, and `game.observe_look()` returns it:

```
thrum-starter: reconstruction MetalFX, occlusion screen-space, bounced light probes, reflections screen-space, bloom on; AppleTile recipe
```

Probes need hardware rays, which Chrome does not offer yet. On a Mac they also need every part of the scene to give
the rays its geometry: cooked meshes, water and clouds do, while a custom contribution such as the mirror pool in
`examples/clearing` does not unless it implements `supports_candidate_preparation`. The printed line then names the
reason, as in `bounced light screen-space (no probes: RayStructure(UnsupportedContribution))`.

At night the sky is black unless the scene asks for `.with_nightglow()`, which opens the exposure to starlight and
so over-exposes anything a lamp lights.

## Place meshes

A `MeshPlacement` names a cooked model by its path under `assets/` without the extension, and says where it
stands. `MeshPlacement::model` draws it as its author made it, with the materials and images in its own glTF file:

```rust
MeshPlacement::model("meshes/crate").at([2.0, 0.0, 1.0]).on_ground()
```

`MeshPlacement::new` dresses the mesh in one base-colour texture and factors that you name instead:

```rust
MeshPlacement::new("meshes/rock", "textures/white")
    .rotate_degrees([0.0, 0.0, 1.0], 90.0) // turn about a world axis (right-hand rule)
    .yaw_degrees(30.0)                     // turn clockwise seen from above, like the Sun's azimuth
    .scale(1.5)                            // uniform only
    .at([4.0, 0.0, -2.0])                  // where its origin goes, in metres
    .on_ground()                           // rest its lowest point at that height instead
    .material(CookedMaterial { base_colour: [0.4, 0.38, 0.34, 1.0], roughness: 0.9, metalness: 0.0 })
```

Turns apply in call order; `scale` and `at` can come anywhere. `on_ground` uses the cooked mesh's own vertices, so
you need not know its bounds, and it follows edits to the asset. A mesh placed with `new` starts from the texture's
own colour, roughness 0.55 and metalness 0, and `.material(...)` or the hook replaces those. On a `model`,
`.material(...)` multiplies the factors of each of its own materials, and the hook does not run.
`base_colour` is linear RGB and alpha, each 0–1.

**Placements are rigid with one uniform scale.** Normals and culling and shadow bounds are transformed by the
placement, so a stretched, sheared or mirrored transform would draw wrongly. The builder only turns, scales
uniformly and moves, so it cannot stretch or shear, but its result is still checked when the scene starts: a zero or
negative scale, a scale or origin out of the range below, and a turn that names no rotation (a zero or non-finite
axis, or a non-finite angle, say one computed from a bad input) are refused by name, as `mesh placement 0
("meshes/rock") turns NaN° about the axis [0.0, 1.0, 0.0], which names no rotation; ...`. A `transform` written by
hand is refused the same way, naming the placement, the cause and the fix, for example `mesh placement 2 ("meshes/rock") scales its axes unevenly (X 1, Y 3, Z 1); ...`. To stretch a mesh,
reshape it in its source file. The scale must lie within 0.0001–10000 and the origin within 1,000 km of the world
origin on each axis. That is the kit's conservative supported range, not where `f32` overflows; a transform without a
finite inverse is refused as well. A model's own normal maps want it nearer: seen close up they are clean 20 km from
the world origin and streaked at 100 km, so move the world to the player before that.

The starter's rock spans X −1.54 to 1.36 m, Y −0.83 to 1.00 m and Z −1.06 to 0.94 m around its origin, so it is
widest along X. `on_ground` rests it whichever way you turn it.

## Bring your own mesh

Put a `.glb` file, or a `.gltf` with its `.bin` and images, under `assets/meshes/` and place it by its path. The
cooker reads:
- triangle primitives, from every node, with each node's transform applied (other primitive modes are skipped);
- `POSITION`, which is required, in metres with +Y up;
- `NORMAL`, which is optional: without it, smooth normals are computed;
- `TEXCOORD_0`, which is optional and lays on every texture you name with `MeshPlacement::new`;
- the one other set, if any, that a material's own textures use;
- indices, which are optional, in any glTF index type;
- each primitive's metallic-roughness material: base colour, metalness, roughness, normal map and scale, occlusion and
  strength, emission, opaque or cut-out alpha and double-sidedness, with PNG or JPEG images that repeat, mirror or clamp
  and keep hard texels up close when their sampler asks. An emission of 1 shows as white at any exposure. A texture
  drawn smaller than its size is always smoothed, whatever its sampler says.

The cook prints a note for each thing a material asks for that Thrum does not draw, such as blended alpha, and for an
image it cannot find or read: the model then draws without that image. If the image has cooked before, a broken save of
it counts as a failure instead, and the last good one keeps drawing. Triangles wind counter-clockwise seen from outside,
as glTF specifies; back faces are drawn only where the material is double-sided. Skins and animations are ignored. The
starter's wall, paving, earth, lamp and pot are written by [generate.py](generate.py), standard-library Python that is a
usable template for generating your own.

## The ground

The kit draws a flat ground at Y = 0, about 8 km across: a rough, dry-earth surface lit by the Sun and the sky and
receiving the Sun's shadows from your meshes. `.with_ground(Some([r, g, b]))` changes its linear base colour (each
0–1; the default is `thrum_app::sky::DEFAULT_GROUND`). `.with_ground(None)` removes it, leaving only the sky's own
distant planet surface below the horizon, which takes no shadows.

## Review a frame without a window

`THRUM_CAPTURE_PNG=<file>` renders offscreen at the window size and writes a PNG,
after applying `THRUM_PARAMS`, waiting for the cooked meshes to draw and drawing `THRUM_MATERIAL` if it is set
(a hook that does not compile refuses the capture):

```sh
THRUM_ASSET_STORE=target/scenes/thrum-starter/store THRUM_PARAMS=examples/starter/starter.params.json \
  THRUM_CAPTURE_PNG=tmp/starter.png target/release/thrum-starter
```

Anti-aliasing, occlusion, bounced light and reflections build up over frames, so a scene that uses any of them is
drawn on a held clock until it settles, and the capture says so: `wrote tmp/starter.png (1600x900, settled for 80
frames)`. Each still starts from no history, so a still scene gives the same bytes however long it took to load.
`THRUM_CAPTURE_SETTLE=<n>` chooses the number, and `THRUM_CAPTURE_SETTLE=0` writes one exact frame with no
history, for a byte comparison.

Run `./dev starter` (or `./dev scene` for your scene) once first, so the binary and the store exist. The PNG is
written uncompressed, so every capture at one size has the same file size; compare contents, not sizes. Judge sky
gradients in a 1:1 crop: a scaled-down view can show banding that is not in the pixels. A parameter file with a
refused entry refuses the capture, so a picture never silently shows a default in place of your value. The window
has no capture key, so review frames with this offscreen capture. It draws the same scene from the same inputs.

## When something is missing

The kit names the problem and the next step. Without `THRUM_ASSET_STORE`, or with a store that was never cooked,
it asks you to run `./dev scene`. A refused control declaration or mesh placement names the control or placement
and the fix. Cook failures are printed by `thrum-cook`, and the previous generation keeps drawing.

## Asset provenance

[generate.py](generate.py) writes every mesh but the rock; run it after an edit and it rewrites the same bytes from
the same source. `assets/meshes/rock.gltf`, `rock.bin` and `assets/textures/white.png` are byte-for-byte copies of
`examples/v1-game/assets/showcase/`. They were generated in this repository by its stdlib Python
recipe `examples/v1-game/assets/showcase/generate.py` (commit `a5f29b7`), with no third-party
content. They are covered by the repository's own terms; Thrum has no distribution licence yet.

## Run in Chrome

Run `./dev starter --web`, then open the printed `SCENE_URL` in Chrome with hardware WebGPU.
For a copied scene use `./dev scene <folder> --web`. The command builds the same game file for
Wasm, cooks and watches `assets/`, and serves the page and asset store on loopback until Ctrl-C.
Install the matching tools first, from the repository root:

```sh
rustup target add --toolchain stable wasm32-unknown-unknown
rustup run stable cargo install wasm-bindgen-cli --version 0.2.129 --locked
```

Keep the scene command running while the page is open; Ctrl-C stops both servers and the watcher.
Stop a scene's Mac command before starting its web command, or stop the web command before
starting the Mac command. Both watch the same cooked store; a second watcher refuses it as
locked by another cooker. The direct offscreen recipe above can read an already cooked store
while its web watcher runs.
The Sun controls come from the same model as the Mac panel. Save a mesh or texture to see it
re-cooked without reloading the page. A refused edit keeps the last drawn generation and reports
the asset to fix. Append `?params=starter.params.json` to apply a parameter file. Each refused
key is reported, while valid keys apply. The web form adds zero game lines.

The command copies every `<folder>/*.params.json` into the served page folder at startup.
For a copied scene, use `?params=<name>.params.json`. After editing that file, restart the web
command and reopen the URL to apply the new copy. Page control edits are temporary and do not
write the source parameter file. The page draws the `material.wgsl` built into the binary and has no
material reload; restart the web command after editing it.

## See where frame time goes

Every kit scene automatically includes **Frame profiler** in both the Mac panel and the Chrome
page. Switch it on to see the median of up to 120 recent completed frames, refreshed every
250 ms. No scene code is needed. Its stable keys are `profiler.enabled` (toggle) and
`profiler.rows` (read-only table); reserve these names when declaring your own controls.
For example, add `"profiler.enabled": true` to the parameter JSON beside `"sun.elevation"`,
`"sun.azimuth"` and the optional `"display.exposure_zones": true`.

The table shows callback interval, total present calls and missed callbacks, CPU World tick,
Extract, Upload and Encode + submit, followed by named GPU passes. A static kit scene has no
world tick. Callback interval measures when the shell was asked to render; it does not measure
display cadence. A GPU value shows its observed browser step in Chrome, or a reason such as
no timestamp queries. Off, waiting, stale and faulted rows show reasons instead of old numbers.
Turning the profiler on after an edit lets you compare the affected pass; turning it off clears
the window and stops timestamp work once in-flight frames drain. `THRUM_REPORT=1` keeps timing
enabled even with the table off, so that a requested frames report remains complete.

## Host your game on the Mac, in Chrome and on the iPhone simulator

The [Crowd status display](../crowd-2d-status/src/lib.rs) shows the same 2D scene in all three
shells. Its Rust package owns the world, scene, cooked font and interface. Its
[iPhone app package](../crowd-2d-status-ios) owns the bundle and process entry point.

- In a Mac binary, pass your game builder and a title to `thrum_app::run_until_closed`.
  Implement `Game` with your frame host, controls and edits. Implement the interface hooks if
  your game uses the output extent, density, safe area or first-chance input. Add your package
  to the workspace and to `.config/architecture.toml`. With one window binary and an `assets/`
  folder, `./dev scene examples/my-game` builds the game, cooks its assets and opens the window.
- For Chrome, export an async `create_game_scene(canvas, store)` from the same binary on Wasm. Use
  `thrum_app::web::PageGame` and `export_page_methods!` with the same `Game` and an
  `InlineWorld`. Your facade provides `title()` and `report()`. For an interface, use the
  canvas interface methods in the [Crowd page](../crowd-2d-status/src/browser.rs).
  Run `./dev scene examples/my-game --web` and open its `SCENE_URL`.

### Give your game an iPhone app

1. Add an app package to the workspace and the architecture registry. Declare
   `[lib]` with `crate-type = ["staticlib", "rlib"]`. Depend on your game and on
   `thrum-app` for `cfg(target_os = "ios")`. Enable `thrum-app/interface` if the game uses it.
2. Implement `thrum_app::ios::MobileGame` in your game package. In `prepare`, reuse the
   frame-host builder used by the window and page. Return the host and your game-owned input
   and presentation state in `MobilePrepared`. An inline world can use `()` for its
   `Controls` and return its clock from `inline_world` so the shell drains accepted ticks
   and restarts it after foregrounding or an overload. A resident world hands back
   `MobileControls` exposing its `WorldLink` and uses the supplied wake callback after commits.
   Set `output_metrics` to receive safe-area geometry before encoding. Route touches in
   `event`, and in `submitted` retain the layout that actually reached the screen.
   The [Crowd mobile adapter](../crowd-2d-status/src/mobile.rs) shows these hooks together.
3. Export `thrum_mobile_start` from your app's Rust library and call the shared shell:

   ```rust
   #[cfg(target_os = "ios")]
   #[unsafe(no_mangle)]
   pub extern "C" fn thrum_mobile_start() {
       let game = my_game::MobileGame::new();
       if let Err(error) = thrum_app::ios::run(
           game,
           thrum_app::ios::MobileOptions {
               title: "My Game",
               render_thread: "my-game-render",
               witness: None,
           },
       ) {
           eprintln!("{error}");
       }
   }
   ```

4. Add `ios/Info.plist` with your own bundle ID and executable name. Set
   `UISceneDelegateClassName` to `ThrumSceneDelegate` under the Window Application scene role,
   and declare your supported orientations. Use the
   [Crowd Info.plist](../crowd-2d-status-ios/ios/Info.plist) as a template. Add
   `ios/application.swift` with the Swift call to your Rust entry point. Read launch settings
   here and pass them into your Rust entry point if your game needs them. Implement optional
   URL handlers on the same type if your game opens URLs.

   ```swift
   @_silgen_name("thrum_mobile_start")
   private func startGame()

   struct MobileApplication: ThrumMobileApplication {
       static func start() { startGame() }
   }
   ```
5. With Xcode and a booted iPhone simulator, build and install the app. Replace the package,
   paths, executable and bundle ID with your own values.

   ```sh
   rustup target add --toolchain stable aarch64-apple-ios-sim
   crates/thrum-app/ios/build-simulator.sh my-game-ios examples/my-game-ios/ios target/my-game-ios-sim
   xcrun simctl install booted target/my-game-ios-sim/MyGame.app
   xcrun simctl launch booted org.example.my-game
   ```

   If your game reads a cooked store, make it available before launching. For the Crowd app,
   cook `examples/crowd-2d-status/assets` with `target/release/thrum-cook cook`, get the
   installed data directory with `xcrun simctl get_app_container booted org.thrum.crowd data`,
   and copy the store into its `Documents/crowd-store`. Use your game's chosen store location
   for your own app.

UIKit lifecycle, drawable leases, orientation and graphics device replacement are handled in
`thrum-app`. The iPhone simulator proves app function. Physical iPhone behaviour and
performance still need device verification.
