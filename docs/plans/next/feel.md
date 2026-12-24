# Game feel in 3D
Kicks, springs, `Me`, `Spot3d`, things held in first person, particles, drawn lights, tracers, trails and decals are built and taught in [the book](../../sdk/feel.md). This page is the rest. Part 1 is the book as it will read when this is built. Part 2 is for the builder. Paths and line numbers are those of commit `777a587cc`, under `crates/` unless they start with `docs/`. `kit3d`, `models3d`, `bodies3d` and `light3d` are the branches `vision/kit3d` and so on, which were being built when this was written.

# Part 1. The book: more of `docs/sdk/feel.md`, and a section for `sound.md`
Only the [hit stop](#stop-for-a-blow) is a rule's; all the rest belongs to one screen. [The last example](#a-whole-range) is a whole game, and the ones between use its names, such as `Walk`, `Gun`, `Shot` and `MUZZLE`.

## Throw empty cases
```rust
fn eject(shots: Events<Shot>, mut draw: Draw3d) {
    for shot in shots.read() {
        let case = Model::cylinder(0.006, 0.05).material(Material::metal(Color::GOLD));
        draw.model(case, Spot3d::on(shot.gun, [0.03, 0.03, 0.0])).thrown([1.8, 1.4, 0.3]).lasting(seconds(20));
    }
}
```
`draw.model(model, at)` draws a model that is no entity, for this picture; it takes `lasting`, `scale` and `material`. `.thrown([right, up, back])` tumbles it from its spot at that many metres a second, and it stays where it first meets the level. A screen keeps 64 of them, and the oldest gives way.

## Stop for a blow
A few still moments make a blow land. The rule that knows it landed asks for them:
```rust
#[derive(Component)] struct Hammer { landed: bool }
fn strike(hammer: &mut Hammer, mut stop: HitStop) {
    if std::mem::take(&mut hammer.landed) { stop.hold(seconds(0.06)); }
}
```
From the next tick the scene's rules wait, and everything they move stands still, with `frame.in_scene()` and every timer. The camera, particles, sound and interface go on. A button pressed meanwhile counts when the rules go on. The longest hold asked for wins, and none lasts more than half a second.

It is part of the world, so it stops everybody. That suits one player, or several at one machine. In an online match the others would get it a round trip late, as a jerk: there, use `flash` and `kick` on the two who fight. The game says so in the terminal if a match holds.

## Look through a lens
```rust
#[derive(Event)] struct Blast;
fn alley(scene: &mut Scene) {
    scene.lens(Lens::clean().vignette(0.4).grain(0.4).fringe(0.3).bend(0.4));
    scene.each_frame(dazzle);
}
fn dazzle(blasts: Events<Blast>, mut lens: Screen<Lens>) {
    for _ in blasts.read() { lens.flash(2.0, seconds(0.4)); }
}
```
| Part | At 1 | What it does |
| --- | --- | --- |
| `vignette` | The corners are black | Darkens toward the edges |
| `grain` | Heavy film grain | New in each picture |
| `fringe` | Colours part by 1% at the corners | Red and blue edges |
| `bend` | A door viewer | Straight lines bow outward, and `camera.ray` bends with them |
| `exposure` | One stop: twice as bright | −1 is half as bright |

Each is also a field, as `lens.vignette = 0.8`. `lens.flash(stops, time)` is an exposure that dies away, and flashes add up. The interface stays straight and clean. A scene without `scene.lens` pays nothing, and a frame function that takes `Screen<Lens>` in one is refused at startup with T0218: *`dazzle` changes the lens, and this scene has none. Add `scene.lens(Lens::clean())`.*

## Check it in a test
`screen().lens()` answers as `camera3d()` and `decals()` do.

## A whole range
```rust
use thrum::prelude::*;
const SOLID: Layer = Layer::new("solid");
const PEOPLE: Layer = Layer::new("people");
const SMOKE: EffectAsset = EffectAsset::new("effects/smoke"); // The smoke of the book.
const MUZZLE: [f32; 3] = [0.0, 0.02, -0.32]; // From the middle of the gun.
const HOLE: SpriteAsset = SpriteAsset::new("marks/hole");
const BANG: SoundAsset = SoundAsset::new("sounds/bang");
#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)] go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK)] look: Aim,
    #[bind(Mouse::LEFT, Pad::RIGHT_TRIGGER)] fire: Button,
}
#[derive(Component)] struct Gun { owner: Player }
#[derive(Event)] struct Shot { by: Player, gun: Entity, to: Vec3, wall: Option<Vec3>, hit: Option<Entity> }
fn range(scene: &mut Scene) {
    scene.ground(Ground::flat().on(SOLID));
    scene.camera(Camera3d::eyes_of_my_character().look(Walk::LOOK).height(1.6).fov(70.0));
    scene.acoustics(Acoustics::valley());
    scene.on_enter(build);
    scene.players().spawn(|| (Transform3d::at(0, 0, 6), Collider3d::capsule(0.35, 1.9).standing().on(PEOPLE))).control(walk);
    scene.rules(shoot);
    scene.each_frame(hold);
    scene.each_frame(fire);
}
fn build(mut level: LevelMut3d, mut entities: Entities) {
    level.add(Model::cuboid(8, 3, 0.3).standing(), vec3(0, 0, -12), SOLID);
    let gun = Model::cuboid(0.05, 0.09, 0.6).material(Material::metal(Color::GREY));
    entities.spawn((Transform3d::ORIGIN, gun, Gun { owner: Player::FIRST }));
}
fn walk(at: &mut Transform3d, shape: &Collider3d, walk: &Walk, level: Level3d, tick: Tick) {
    let step = walk.look.walk(walk.go) * (tick.dt() * 4);
    at.follow(&level.move_shape(at.position, shape, step).on(SOLID));
}
fn shoot(guns: Query<(Entity, &Gun)>, people: Query<&Transform3d>, input: Inputs<Walk>, space: Space3d, mut shots: Emit<Shot>) {
    for (gun, &Gun { owner: by }) in &guns {
        let (Some(at), walk) = (people.of_player(by), input.of(by)) else { continue };
        if !walk.fire.pressed { continue; }
        let eye = at.position + Vec3::UP * num(1.6);
        let far = eye + walk.look.direction() * 100;
        let hit = space.ray(eye, far).on(SOLID).first_hit();
        let (to, wall) = hit.map_or((far, None), |hit| (hit.point, Some(hit.normal)));
        shots.send(Shot { by, gun, to, wall, hit: hit.and_then(|hit| hit.entity) });
    }
}
fn hold(me: Me, guns: Query<(Entity, &Gun)>, mut shown: Shown<Model>) {
    for (entity, gun) in &guns {
        if gun.owner == me.player() { shown.of(entity).hold_at([0.14, -0.16, -0.45]); }
    }
}
fn fire(shots: Events<Shot>, me: Me, mut camera: Screen<Camera3d>, mut shown: Shown<Model>, mut draw: Draw3d, mut audio: Audio) {
    for shot in shots.read() {
        let muzzle = Spot3d::on(shot.gun, MUZZLE);
        draw.burst(SMOKE, muzzle);
        draw.light(Light3d::point(Color::rgb(1.0, 0.7, 0.4), 12).lumens(40_000), muzzle).lasting(seconds(0.05));
        draw.tracer(muzzle, shot.to);
        if let Some(wall) = shot.wall { draw.decal(HOLE, shot.to, wall).size(0.08).on(shot.hit); }
        audio.play(BANG).at(muzzle).radius(600.0);
        shown.of(shot.gun).kick(Kick::back(0.05).up(4.0));
        if shot.by == me.player() { camera.kick(Kick::up(1.5)); }
    }
}
```

# For `sound.md`: Hear a 3D scene
The book has this section without the echo, which slice 7 adds: `valley()`, `room()`, `hall()`, `cave()`, `.echo` and `.size`.
```rust
use thrum::prelude::*;
const CLIFF: SoundAsset = SoundAsset::new("sounds/shot_far");
const STEPS: [SoundAsset; 2] = [SoundAsset::new("sounds/step_1"), SoundAsset::new("sounds/step_2")];
const ROCK: Layer = Layer::new("rock");
#[derive(Event)] struct Step { at: Vec3 }
#[derive(Event)] struct Bang;
#[derive(Component)] struct Door { open: bool }
fn quarry(scene: &mut Scene) {
    scene.acoustics(Acoustics::valley().walls(ROCK));
    scene.each_frame(noises);
}
fn noises(steps: Events<Step>, bangs: Events<Bang>, doors: Query<(Entity, &Door)>, mut shown: Shown<Sound>, mut audio: Audio) {
    for step in steps.read() { audio.play_any(&STEPS).at(step.at).radius(15.0).pitch_between(0.95, 1.05); }
    // A cliff 120 metres off answers as if from twice as far, 0.7 seconds later.
    for _ in bangs.read() { audio.play(CLIFF).at([90.0, 10.0, -222.0]).radius(900.0).muffled(0.0).travels(); }
    // Each door has the `Sound` of the machine behind it.
    for (entity, door) in &doors { shown.of(entity).muffled(if door.open { 0.0 } else { 0.7 }); }
}
```
In a 3D scene `at` takes a `Spot3d`, and a `Sound` on an entity follows its `Transform3d`. The camera hears. Without a word from you a sound falls off with distance, comes from its side, loses treble as it gets farther away, and is muffled while the level stands in between.
- Every layer of the level muffles. `.walls(ROCK)` names the ones that do, so glass and hedges let sound through.
- `.muffled(0.7)`, on a play or a `Shown<Sound>`, takes the place of what the level says; 0 is clear. Use it for a door, a crate or anything else that is an entity, which the level does not know.
- `.travels()` makes a sound arrive late, as thunder does: 343 metres take a second. At most 128 wait at once.
- `play_any(&TAKES)` picks one of several recordings and never the same twice running.
- `Acoustics::valley()`, `room()`, `hall()` and `cave()` give the place its echo, and `open()` has none. `.echo(0.5)` makes it half as loud and `.size(metres)` moves the walls, up to 170. `Screen<Acoustics>` changes it as the player walks indoors. A scene that does not say `scene.acoustics` is open. For one known cliff, play its answer yourself, as above.

# Part 2. Build notes
## What exists
| Need | Today | Where |
| --- | --- | --- |
| Camera roll, near plane, `pitch`, `offset`, `shake` | Built. A shake is laid on after the frame functions; `ray` and `eye` come before it | `thrum/src/frame/camera3d.rs:69-130`, `:494`, `:578`, `:777`; `thrum/src/game/camera3d.rs:98-126` |
| A model moved for one picture | A placed row is not blended between ticks, and its motion runs from the last submitted picture of the same slot and generation | `thrum/src/frame/model.rs:229-287`; `thrum/src/game/play/hosted/solids.rs:355-420`; `thrum-render/src/synthetic/scene_apply.rs:258-314` |
| Children under their parent; glTF models and clips; lamps | Being built: `stood`; `ModelInstances`; `Light3d`, `ScreenLights3d::gather`, 64 shown unless `Look::lamps` says | `kit3d` `thrum/src/game/models.rs`; `models3d` `hosted/props.rs`; `light3d` `frame/light3d.rs` |
| Exposure in stops | `meter_daylight(view, compensation_ev, darkest)`; the SDK passes 0 | `thrum-app/src/device_picture.rs`; `solids.rs:462` |
| Placed sound | The mixer has 3D places and an oriented listener | `thrum-audio/src/spatial.rs`, `handle.rs:590-740` |
| Pause | Rules skip and `game_tick` stands still | `thrum/src/runtime.rs:567-583`; `thrum/src/scene/program.rs:1762-1865` |
| A spot, and a held thing | `Showing::spot` answers a `Spot3d` once the view is final, with the way a held thing is squeezed towards the eye | `thrum/src/frame/spot.rs`, `held.rs` |
| `Draw3d` | Settled on the CPU once the view is final, and drawn by one contribution, the last in the list | `thrum/src/frame/draw3d.rs`, `frame/particle/deep.rs`; `thrum/src/game/play/hosted/drawn3d.rs` |

Missing: drawn models, a lens, hit stop and echo.

**Pages.** `errors.md` gets T0218, free today, or the next free code. The compile check gives every block a module of its own (`scripts/test_sdk_guides.py:492`). Nest a block that has no `use thrum::prelude::*;` inside the module of its page's last whole block, with `use super::*;`: then it sees `Gun`, `Shot` and the rest, and may define its own `hold`.

What River Gun patched or wrote by hand, against this design:

| River Gun | Here |
| --- | --- |
| `engine/camera.patch`: roll, near plane 0.02 m | Built; `hold_at` lowers the near plane itself |
| `engine/lens.patch`: bend 0.105, fringe 0.0045, vignette 0.42, grain 0.045 | `Lens`, slice 6 |
| `src/fx`: smoke, flame, sparks, drops, rings, a muzzle light made from depth; hulls in `src/game.rs` | `Draw3d`, built, with a real lamp. The hulls are slice 9 |
| `src/gun.rs`, `rig.rs`: springs with damping 0.42 to 0.92 about the butt and the wrist | `Kick`, `Spring`, `bounce` and `.pivot`, built. Its slip and cheek weld are its own numbers in `hold_at` and `.turn` |
| `src/audio.rs`: delay queue, takes, distance and echo baked into recordings, returns from named slopes at 112 to 540 m | Slices 5 and 7; the slopes are `.at(..).travels()` |
| `src/hero`: its own model pass; `engine/fit-bridge.sh` | `models3d`; a game on the public crate has no bridge |
## Order of one picture
1. `settle_before_frame`, then the frame functions, as today.
2. `finish_after_frame`: re-settle if the rig changed, then nudges, kicks and shake about the view's own axes. The view is final.
3. The pose of each held model in view axes, from `hold_at`, `turn`, sway and its kicks about its pivot; its children follow through `stood`.
4. Every `Spot3d` is resolved against the final view and poses. So it is kept as data, `At([f32; 3])` or `On(Entity, [f32; 3])`, and no call answers with a place. For an entity that is gone, `EntityWriter::submit` (`thrum/src/entity.rs:842`), which still sees the row, adds its last world place to the tick's entry in `EventRing`, so the place lives as long as the events that can name it. A spot with no answer draws nothing and prints a notice once.
5. `Draw3d` settles. Its lights join `ScreenLights3d::gather`, and sound takes its places.
6. `frame`, `sample_rows` and `sample_local_lights` read the results, and the contribution's `encode_upload` copies the quads.
## Drawn models
They are instances in the list `models3d` writes each picture, or, for built-in shapes, 64 more rows in each of the pools of `Solids`. A thrown one finds its landing once, when thrown: eight level rays along its parabola. It then lies with its longest side along the surface.

`docs/plans/PARTICLES/DESIGN.md`, not started, stays the home of tens of thousands of particles on the GPU. Its rule is that of `Draw3d`, a function of birth and age, so it can take over behind these calls.
## Wide puffs at half resolution
4,096 wide puffs cost 24 ms or more of the GPU at 1920 by 1080 on an M3 Max, all of it in the pixels they cover. Draw what is wide on the screen at half the size in each direction, against the depth of the scene brought down with it, and lay it over the picture by its depth. Sparks and what is small stay at full size.
## Lens
`Lens` is a screen value like `Sky`. `scene.lens` puts it in the definition with a function that lends the shader text, which is why `Screen<Lens>` alone is refused. `Screen<Acoustics>` without `scene.acoustics` is refused in the same way, by the same code.
- `exposure` and `flash` go to `meter_daylight`'s compensation. A flash falls straight to 0 in stops. Neither needs the lens shader.
- `vignette`, `fringe`, `bend` and `grain` go into the display pass that already runs. Both texts at `thrum-render/src/synthetic/display.rs:78-90` call one function for the scene's colour in place of their `textureLoad`, in `sdr_pixel` and `edr_fragment`. With no lens it is today's load, and a test holds the composed text to today's bytes. The lens variant adds a filtering sampler and a 32-byte uniform.
- The bend is River Gun's `(1 + b·r²)/(1 + b)` about the middle, with `r` 1 at a corner, so corners stay corners and no black shows; `b` is a quarter of `bend`. Fringe scales red and blue by ±1% times `fringe`. Light is multiplied by `1 − vignette · smoothstep(0.16, 1.05, r²)` before the tone curve. Grain adds up to ±10% times `grain` after it, on cells of 1.25 pixels, seeded by the picture's number, so a held or replayed picture repeats.
- `View` carries the bend its picture began with. `Camera3d::ray` applies it, and `View::pixel` (`camera3d.rs:183`), which tells the tool where a thing is on the screen, applies its inverse by four Newton steps. They land together, and a test sends a grid of points through both.
## Hit stop
`PauseState` gains `still: u16`, the ticks left. `HitStop::hold` is a request, as a scene change is. The end of the tick makes the record if there is none and keeps the longest, at most half a second. Today's one question splits in two:
- `paused()` stays the switch and the modals. The tick clock, sounds on entities, menus and device sampling read it, `drive.rs:269` included.
- `rules_wait()` is `paused() || still > 0`. The places that skip rules read it: `scene/program.rs:1602`, `:1794`, `:1939`, `:2142`, `:2157`, `:2323`; `scene/program/prediction.rs:92`; `game/multiplayer/prediction.rs:178`, which counts `still` down too. So does `game/screen.rs:425`, where `adjacent` decides whether `Frame` counts part of a tick: left on `paused()`, `in_scene`, timers and the shaders' scene time would run on and jump back at every tick of the hold. The world's clips in `models3d` sample the tick and `alpha`, and must hold in the same way.

So ticks go on, and each one that is not paused counts `still` down before the early return at `scene/program.rs:1804`. A waiting tick samples the devices and does not call `state.input.admit`. `presses` is a running count of two bits (`input.rs:567`), so the first running tick sees the presses of the whole hold; only four in half a second would read as none. Commands already wait for the next running tick (`scene/program.rs:1909`). `still` goes into the state image as tags 3 and 4 of the pause record (`runtime/image.rs:172`, `:355`), so older saves read as before, and digest, save, rewind, replay and late joiners have it. `even_when_paused` rules wait too. A screen in an online match prints the notice once when it first sees `still`.
## Sound
- **Places.** `PlaySound::at` takes `impl Into<SoundSpot>`: `Vec2`, `Vec3`, `[f32; 3]` or `Spot3d`. `EntityVoice.place` and `Surroundings.listener` become `[f32; 3]`; 2D fills z with zero and keeps its gains. `PlayedSound` and `SoundingEntity` gain `at3d` and `muffle`. The 3D listener is the view's eye, right and forward before kicks and shakes.
- **One filter for each voice**, plays and loops: a one-pole low-pass and a gain, glided as gains are. First values: the corner is `20 kHz · 40/(40 + d)`, so 10 kHz at 40 m and 3.3 kHz at 200 m; a muffle `m` multiplies the gain by `1 − 0.78·m` and moves the corner toward 800 Hz. A voice with neither skips it, so 2D and the reference digest do not change.
- **Walls.** `finish_sound` casts `Level3d::ray` (`thrum/src/level3d.rs:593`), on the layers of `.walls`, from the eye to 0.3 m short of the place, and sets `m` to 0 or 1, softened over 0.15 s. It stops short because a ray also counts a surface up to 1/64 m past its end (`thrum-sim3d/src/ray.rs:31`), and a footstep or a ricochet lies on a surface. A hit on a model or box that contains the place is passed by; a terrain is not, since a hill does hide what stands behind it. Within 0.3 m, or for a held thing, `m` is 0. At most 8 rays a picture for new plays, beyond which one starts clear, and 8 for loops, in turn. Once rules leave the frame thread these rays read the published level, as `kit3d`'s orbiting camera does.
- **Echo.** One stereo line of a second gives six early returns, and a four-line feedback network the tail. Every placed voice feeds it, so a menu click stays dry. The send falls as the square root of the direct gain, so a far shot is mostly echo. A preset is a size, a loudness, a tail and a treble loss; the first return comes at `2·size/343` seconds. A change fades over half a second.
- **Delete** `thrum-audio/src/rooms.rs`, `mix/rooms.rs` and `RoomConfig` in the same change. They muffle loops only and have four fixed taps, and only the crate's own tests, web module and listening-room example use them.
- **The rest.** `travels` waits in the speaker on the screen clock and dies with the scene. `play_any` keeps the last take of each call site. The mixer's default of 16 loops (`thrum-audio/src/types.rs:41`) becomes 48 in 3D: River Gun places over 40. The SDK leaves the mixer's Doppler off.
## Who owns what
| State | Owner | Lives |
| --- | --- | --- |
| Hit stop | The world, in `PauseState` | Until it runs out; saved, replayed, sent to joiners |
| Camera kicks, sway, lens, acoustics; a maker's `Spring` | The screen's values | Until a scene entry, as `Camera3d` (`thrum/src/game/screen.rs:26-45`) |
| Kicks and drawn models | `Looks`, on the screen clock | Until they die or a scene entry |
| Echo lines and filters | The mix | Until the acoustics change |
## What it costs
Nothing was measured for this design. Where there is no record, the builder takes one when the slice lands. `evidence/` is `.orchestrate/evidence/` in the main checkout.

| Part | Time | Memory |
| --- | --- | --- |
| Lens | No record. One filtered read in a pass that already runs, three with fringe | 32 B |
| Sound | No record. The budget is a pull: 128 frames, 2.7 ms, in Chrome; 512, 10.7 ms, on the Mac (`evidence/AUDIO/planning-probe.md`) | Echo about 0.5 MB, only with acoustics |

All of it works on the Mac and in Chrome alike, on portable WebGPU. Chrome has the smaller pull and no EDR. Headless tests see every value. iPhone runs the same Metal path, unproved.
## What must not break
- **Digest and replay.** Only hit stop touches the world. A test runs one recording with and without this chapter's frame functions and compares digests.
- **Rewind.** Going back to an earlier tick clears drawn models as it does decals, trails, kicks and waiting sounds (`Drawings::rewind`). A match's correction clears nothing.
- **Matches.** Predicted events play once, as now. A match with a hit stop stays in step, though it does not look good.
- **2D and size.** The audio reference digest and the plain display shader stay as they are. A game that uses none of this ships none: look for the lens and echo code in a built starter's Wasm.
## Slices
Each lands alone with its pages, compiled examples, tests and one proof, looked at on the Mac and in Chrome.
1. **Held things and `Me`.** Built, and taught in [the book](../../sdk/feel.md#hold-something-in-first-person).
2. **Kicks.** Built, and taught in [the book](../../sdk/feel.md#kick-the-camera).
3. **Particles and drawn lights.** Built, and taught in [the book](../../sdk/feel.md#show-a-burst-a-stream-and-a-flash-of-light).
4. **Ribbons and decals.** Built, and taught in [the book](../../sdk/feel.md#draw-tracers-trails-and-bullet-holes).
5. **Placed 3D sound.** Built, and taught in [the book](../../sdk/sound.md#hear-a-3d-scene) without the echo.
6. **Lens.** *Proof:* a brick wall and a horizon with each part at 0.4; a click under a bent crosshair hits what it covers.
7. **Echo**, and `rooms` deleted. *Proof:* one shot in the open, a valley, a room and a cave, four plots side by side; the valley's first return is when `size` says.
8. **Hit stop.** *Proof:* a hammer blow filmed at 120 pictures a second: the world holds, the sparks fly. Tests: `in_scene` is the same in every picture of a hold; a jump pressed during one is one jump; a save, a rewind, a replay and a late joiner in the middle of one agree.
9. **Drawn models.** *Proof:* thirty cases thrown over a step and a slope lie on them, and the digest is that of a run without them.
10. **The range.** The last example grown into a first-person range in its own folder, from the public crate: a glTF gun with a reload clip, sights, a second weapon, recoil, smoke, holes, cases, valley echo, lens. *Proof:* its film beside River Gun's, and River Gun's table above ticked row by row with no engine patch.
## Considered and dropped
- **A second camera and a cleared depth for held things.** It costs another pass, motion and history, and the gun loses the scene's light. Squeezing its depth range spoils every effect that reads depth.
- **One `Hand` that holds everything**: two hands, or a cab and a gun, need their own sway and kick. **A world component for the first-person view**: where a thing floats in one player's view is that screen's business, and `Held` serves everyone else.
- **Springs stepped at a fixed rate**, as River Gun has them: the exact answer needs no steps. **Shakes that add up** run away under automatic fire.
- **Decals in the forward pass's light clusters** would suit wet and rough marks better, but add bindings near the portable limits and a cost to every pixel.
- **Particles that bounce** (what must bounce is a `Body3d`), **GPU particles now** (4,096 cover this chapter), **an echo traced from the level** (a preset, one ray and a cliff said by hand give most of it).
- **Hit stop smoothed over a network**: a held world cannot arrive before its round trip. **Slow motion** asks what every timer, sound and match should do.
- **Focus, motion blur and eye adaptation** stay with POST-PROCESS. River Gun ships without them. Focus becomes `lens.focus` when that module has it.
