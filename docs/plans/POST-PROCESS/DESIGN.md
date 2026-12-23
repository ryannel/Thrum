# Post-process: what the camera does to the picture

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-14-lighting-and-the-camera-as-one-design) ·
[the decision](../../design/decisions/LIGHTING-AND-CAMERA.md), which holds the comparison with Unreal, Unity,
Godot and Bevy for every request and what a game builds itself.
C04, C06, C07 and C08 in [CONTRACTS](../../design/CONTRACTS.md),
[the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md),
[the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design) and
[the owner's bar](../../../ORCHESTRATE.md#what-is-proved-and-how-hard) govern.

## The request

The owner, 20 December 2026, in chat:

> I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum. Please
> look at each of these feature requests holistically. Assess what fits in a modern powerful game engine,
> compare it to how unreal and unity or other major engines implement it and build in a cohesive design.
> Rejecting a feature as something the game will need to develop is a viable answer.

Two of the five requests are this module's: HDR lens bloom, a 3D colour-grading LUT with an identity path,
photographic depth of field, object and camera motion blur, and subtle optional chromatic aberration and
vignette; and scene-luminance eye adaptation for interior and exterior changes, beside the incident-light
meter.

**Decided: one new module, the camera chain.** The seven effects share one input, one place in the frame and
one set of values a game gives for each picture. `APPLE-PRESENTATION` owns reconstruction, the exposure sample
and the governor and keeps them; its design is the frame contract's, and nothing here changes that contract. The
display curve's text is this module's from [WP7](#one-curve-for-every-display-wp7) on. The chain sits between its reconstruction and its display.

## Purpose and scope

| User | Needs | What that requires |
|---|---|---|
| A game's camera | A bright thing glows, a subject is sharp against a soft background, fast things streak, the picture has the game's colour | Camera effects set for each picture, as numbers |
| A game with rooms and caves | The picture adapts walking in and out, as an eye does | A meter that reads the picture |
| A person choosing quality for a machine | Cheaper blur on a weak machine | Quality settings and presets |
| A scene that asks for none of it | The frame it has | No pass, texture or shader text |

**Commissioned**, on `mac-metal` and `chrome-webgpu`:

1. The chain's place in the frame, and bloom (WP1).
2. Depth of field (WP2).
3. Motion blur (WP3).
4. The scene-luminance meter (WP4).
5. The grade, vignette and chromatic aberration (WP5).
6. Quality settings, presets, the cost record and the public documentation (WP6).
7. One display curve for every display, if its trial picks one, and the first release's picture changes judged together (WP7).
8. An effect drawn before tone in the same frame as bloom (WP8), then a game's own stage, a bent lens and grain (WP9).

**Not built**, with the reason:

- **What is in focus.** A game sets the focus distance. The engine reads no depth back to choose it.
- **Where a look applies.** One set of camera effects for each picture; a game blends its own values between
  places. Unreal's and Unity's volumes are not built.
- **Exposure from aperture and shutter.** The lens values shape blur and never brightness.
- **Lens dirt, flares, sharpening and bokeh shapes.** Nobody asked. River Gun asked for a lens that bends, grain and a
  stage of its own on 22 December 2026, and [WP9](#what-a-game-draws-in-the-chain-wp8-and-wp9) takes them.
- **Local tone mapping.** Not asked, and [WP7](#one-curve-for-every-display-wp7) says why it stays out of the first release.
- **Camera effects on a 2D scene.** A 2D view publishes no depth or motion (C07), so it could take bloom, the
  grade and the lens stage only. `RENDER-2D`'s design already waits for a game to ask, and plans it on this
  chain when one does.
- **Authored LUT files through the cooker.** A game gives a table or the named controls. A cooked `.cube`
  product is `CONTENT-LOOP`'s when a game asks.

## Cues

- **Bloom.** The Sun's glitter on water, a lamp at dusk and a hot highlight spread a soft glow in their own
  colour. A white wall in daylight does not glow, and the picture does not turn milky.
- **Focus.** The subject is sharp. What is far behind it is soft, with bright points opening into discs. What
  is close in front is soft over the subject, and its edge does not cut a sharp outline.
- **Motion.** A thing crossing the view streaks along its path while a thing the camera follows stays sharp
  against a streaked background. A still picture is untouched.
- **Adaptation.** Walking from sunlight into a room, the room is dark at first and comes up over a second or
  two. Walking out, the daylight is blinding at first and settles faster. Standing still, nothing drifts.
- **The grade.** The picture takes the game's colour. With no grade it is the picture it was, to the byte.
- **Steady.** Nothing flickers, crawls or pumps, in motion or at rest.

Range: the lighting example and the proving ground's valley and exit scene; noon to night; SDR and EDR output;
output extents from 1280 × 720 to the full screen; MetalFX and TAAU reconstruction on the Mac and TAAU in
Chrome; frame rates from 30 to 120 Hz.

## Research and selection

| Need | Selected | Weighed and left |
|---|---|---|
| Where the chain runs | After reconstruction, at output extent, in scene-linear colour. Unreal runs motion blur and bloom after its temporal upscaler; HDRP runs depth of field after TAA and its upscale before motion blur; DLSS, FSR and MetalFX all ask for blur after them | Before reconstruction, at render extent: cheaper, but blur feeds a temporal history pixels whose motion vectors are wrong for them, and each reconstruction provider would treat it differently |
| Bloom | A chain of downsamples and upsamples with wide filters and no threshold, mixed back by a small weight (Jimenez 2014, and every engine in the comparison) | A bright-pass threshold and Gaussian blurs: flickers on small highlights and loses energy |
| Depth of field | Circle of confusion from a thin lens (focal length, f-number, focus distance), a gather at half extent with near and far layers kept apart (Jimenez 2014; Unreal and HDRP are the same family) | A separable Gaussian: cheap, with no discs from bright points and haloes at the focus edge. Scattered sprites: sharper discs for a cost nobody asked for |
| Motion blur | A reconstruction filter over tiles of the largest motion, weighted by depth (McGuire and others 2012, Jimenez 2014), from the frame contract's motion vectors, so objects and the camera blur alike | Camera-only blur from the depth buffer: movers stay sharp. Accumulating frames: needs several frames for each picture |
| Eye adaptation | A histogram of log luminance with the darkest and brightest shares cut off, weighted to the centre, adapted at separate rates up and down (Unreal's default, HDRP's histogram mode, Bevy's) | The mean luminance alone: one lamp or one window drags it |
| The grade | One scene-referred 3D LUT, in a fixed log encoding, ahead of the tone response, baked from named controls or supplied as a table (Unreal and Unity bake every grade control into one LUT) | A display-referred LUT after the tone response: simplest to author, and wrong for EDR output, which has no fixed white |

## Mechanisms

### The chain and its order

```text
reconstruction (MetalFX or TAAU)  ->  scene-linear image at output extent, pre-exposed
  0. effects drawn before tone (a contribution's pre-tone passes) land on that image
  1. depth of field       reads depth
  2. motion blur          reads motion vectors and depth
  3. bloom                reads the image the blurs left
  [a game's own stage goes here, WP9]
  4. the display pass:  chromatic aberration -> mix in bloom -> vignette -> grade -> tone response -> encode
     (WP9 adds the lens's bend with chromatic aberration, and grain after the grade)
```

The scene-luminance meter reads the image after step 0 and before step 1, and writes the next frame's exposure. An effect drawn before
tone is therefore metered as part of the picture. The cut of the brightest share and the adaptation rates keep a short flash from dipping it.

- **The order's reasons.** Blur before bloom, so a defocused or streaked highlight glows as it appears. The
  grade after everything that adds light, so the game's colour applies to the whole picture. Vignette and the
  grade in scene-linear colour, so SDR and EDR share them. The tone response and encoding last and unchanged.
- **One image, handed on.** Each selected stage reads the image the stage before left and writes the next. A
  stage that is not selected is not in the graph, and the next reads what the one before it wrote. With no
  stage selected the display pass reads the reconstructed image through the binding it has today and the
  frame is the bytes it was.
- **No history.** The chain writes to no temporal history and nothing upstream reads its output. A camera cut
  resets nothing here but the meter's adaptation.
- **Inputs from the frame contract.** Depth and motion are the render-extent targets the view already
  publishes (C07), read at output extent. The chain adds nothing to the contract and no guide buffer.
- **Each presented view has its own chain.** A secondary view has none, as it has no exposure of its own.

### Camera effects, and who sets them

A game gives one **camera effects** value for each view with each picture, as it gives the camera: plain
numbers, so a game blends them itself. All are off at their defaults.

| Effect | Values |
|---|---|
| Bloom | Intensity |
| Depth of field | Focus distance, f-number; the focal length comes from the camera's field of view and a named sensor height |
| Motion blur | Shutter angle |
| Vignette | Strength |
| Chromatic aberration | Strength |
| Grade | Named controls (exposure offset, temperature and tint, contrast, saturation, lift, gamma, gain), or a table |

Which stages exist is fixed when the scene is prepared, by a request beside the others (C04): a scene asks for
the stages it will use, and a value for a stage it did not ask for is refused when set. Values change freely
between pictures and re-prepare nothing. A stage whose value is at its off default may be skipped for that
picture.

### Bloom (WP1)

The image is filtered down through a chain of halving levels and back up, each upsample adding the level
below it with an equal share, so the glow is strongest beside a highlight and falls off with distance. Each pixel then trades the light the chain took from it for
the light the chain brings back, scaled by the intensity: an intensity of zero is the picture, and at every intensity the frame's summed
light is the input's, so a uniform image comes through unchanged. What one texel can give the chain is rolled off toward a limit far above
white before anything is averaged, so the Sun's disc does not become a solid plate and a highlight a few texels wide does not pulse. No
threshold: energy spreads, and a surface at ordinary brightness gains a glow too faint to see. The filters are
the 13-tap downsample and the tent upsample of Jimenez 2014. Bloom is mixed in pre-exposed scene-linear
colour, so it follows exposure and EDR headroom with no rule of its own.

WP1 also puts the chain in the frame: the images the stages hand on, the request and its resolution, and the
display pass reading the chain's last image. WP1 mixes bloom in a pass of its own. WP5 may move that mix into
the lens stage's text in the display pass if its record shows a pass saved.

### Depth of field (WP2)

Each pixel's circle of confusion comes from its depth and the lens values by the thin-lens relation, signed
for near and far. The gather runs at half extent on a prefiltered image with far and near layers kept apart,
so the far field does not bleed over a sharp subject and the near field spreads over it, and is laid back
over the full-extent picture by the circle's size. The depth it reads is jittered at render extent, so the
circle is taken conservatively across a pixel's neighbours and steadied over frames by the builder's choice.
Levels change the gather's sample count.

### Motion blur (WP3)

Motion vectors are reduced to the largest in each tile and each tile's neighbourhood. Each pixel gathers along
the neighbourhood's largest motion, weighting each sample by whether it is in front and by its own motion, so
a sharp thing in front of a streaking background keeps its edge. The streak's length is the motion between
frames times the shutter angle over 360, so it is the same share of a frame's travel at 30 and at 120 Hz. One
picture at 120 Hz therefore shows half the streak that one at 60 Hz shows for the same mover, and the eye sums
twice as many of them to the same smear. Nothing scales the streak by frame time to make single pictures
match. A view whose
frame contract marks a cut or an invalid motion sample blurs nothing that frame. Levels change the sample
count.

### The scene-luminance meter (WP4)

A third meter beside fixed gain and the incident meter, selected by the camera's exposure request (C07).

- **Reading.** A compute pass builds a histogram of log luminance from the reconstructed image, undoing the
  storage scale, weighted toward the centre of the picture. The darkest and brightest shares are cut off and
  the mean of the rest is the scene's key.
- **Deciding.** The target exposure puts that key at middle grey, plus the request's compensation, inside the
  request's bounds. A request may give the bounds as stops about the incident meter's answer instead of
  absolute values. That is the form for outdoor games: with a lower bound of zero the scene meter never
  closes below the incident answer, so snow stays white, and it opens up only as far as the upper bound
  allows when the camera goes into shade or indoors.
- **Adapting.** The exposure moves toward the target at one rate when the scene brightens and a slower one
  when it darkens, by the frame's presented time. The adapted value is kept with the view's exposure sample
  and resets with it: after a cut the first frame takes the target at once.
- **Writing.** The result goes into the same exposure sample the other meters write, in the exposure resolve,
  with no readback, and the next frame uses it as today. An invalid reading uses the prepared fixed fallback
  and flags it, as C07 says.

The weather's overcast adaptation is the incident meter's and does not change.

**In the forest (WP4.5)** the pair is the same walk on the incident meter alone. A fault as plain there, such as bare earth between tufts,
is named with its owner and doesn't fail the meter. Shade too dark to read is the fault this meter is for, so it is never excused that way.
WP4.4 proves the meter in Chrome, in the lighting example.

### The grade, vignette and chromatic aberration (WP5)

These are text composed into the display pass ahead of its tone response, in this order: chromatic aberration
reads the incoming image at three offsets along the line from the centre; bloom is mixed in if WP5 moved it
here; vignette multiplies by a falloff from the centre; the grade maps the colour through the LUT.

- **The grade's space.** The LUT is indexed by scene-linear colour in a fixed log encoding and returns
  scene-linear colour, so the tone response, SDR and EDR all follow it unchanged. The identity table is the
  encoding's own inverse.
- **Where the table comes from.** The engine bakes it on the CPU from the named controls when they change, or
  takes a table a game supplies. Either is uploaded outside the frame's passes.
- **Identity is absence.** A scene that asks for no grade composes no LUT text and binds no table. A scene
  that asks and sets the identity draws within the tolerance its test states of the ungraded picture.
- **A display pass with none of the three composed is today's shader, byte for byte**, whichever tone response
  is selected.

### What a game draws in the chain (WP8 and WP9)

Added 23 December 2026 for [River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun), a shotgun demo built on Thrum. Both
packages are later than the first release.

**WP8, a defect.** A contribution's pre-tone pass and bloom each work alone. Together the first frame fails with
`GraphPassMismatch`. The graph declares the pre-tone pass on the reconstructed image, and then bloom replaces that image as the
display pass's input. `SceneContext::after_opaque` draws the pre-tone pass on the display pass's input, so with bloom named it asks
for an image the pass never declared. Any game's effect hits this, and so do water's field overlay and the cloud field overlay when shown.

- **The rule.** An effect drawn before tone lands on the reconstructed image, before the chain's first stage, whatever stages
  are named. Every stage then treats it as part of the picture, so a bright flash blooms. It is drawn on the image it was
  declared on, which stops being the display pass's input once a stage is named.
- **Why there.** Drawn after bloom, an effect would sit on the picture like the interface, and WP2 and WP3 would each move it.
- **A second pass with the same fault.** The traced reflection view, a diagnostic, is declared on the reconstructed image and drawn on the
  display pass's input too (`raytrace/hit_radiance.rs`, read and not run). The rule covers it too, so its fix belongs with the first.
- **What it gives up.** Such an effect has no depth or motion of its own. Depth of field and motion blur use what lies behind it.

**WP9, a heading.** Unity ships a lens that bends, film grain and a full-screen pass of a game's own. Unreal ships grain and
post-process materials, Godot compositor effects, and Bevy
[bend, vignette and fringing](https://bevy.org/examples/3d-rendering/post-processing/). River Gun had to patch the display shader for
bend, fringing, vignette and grain, because nothing after reconstruction can sample the picture. WP5 has fringing and the vignette. WP9
adds the rest, and these choices hold:

- **A game's own stage** is one full-screen shader with a block of the game's values. It is named when the scene is prepared, reads the picture
  bloom left and writes the one the display pass reads. It is in scene-linear, pre-exposed colour, so SDR and EDR share it.
- **Bend** is part of the lens stage. Chromatic aberration becomes the same bend at three strengths. The picture's corners map to
  themselves, so no read falls outside it. The interface is not bent.
- **Aim follows the bend.** The engine gives the mapping from a point on the screen to the camera's ray, bend included, so a
  shot or a pointer lands where the picture shows it.
- **Grain** scales scene-linear brightness after the grade and ahead of the tone response. Its pattern comes from the presented frame's number,
  so a held or captured frame repeats exactly.

### Quality settings and presets (WP6)

Three [quality settings](../GLOSSARY.md#quality-setting): Bloom (off, on), Depth of field (off, low, high) and
Motion blur (off, low, high). A level is fixed when the scene is prepared, as `LIGHTING`'s are, because a
level of off removes a stage and stages are fixed then: a level changed while a game runs takes effect when
the scene is next prepared. A level of off overrides what a game asked for, so a person can turn blur off. A
[quality preset](../GLOSSARY.md#quality-preset) sets the three. The grade, vignette, chromatic aberration and
the meter are the game's picture and have no quality level. No level changes what a query returns to a game.

## The system as it runs

**State and owners.**

| State | Owner |
|---|---|
| The chain's request, its stages and their intermediate images | `POST-PROCESS` |
| A view's camera effects values for a picture | The game, through the host |
| The histogram and the adapted exposure | `POST-PROCESS`, kept with the exposure sample |
| The exposure sample, its retention and reset | `APPLE-PRESENTATION` |
| The grade's table | `POST-PROCESS` |
| The display pass and encoding | `APPLE-TILE`; `POST-PROCESS` composes the lens stage's text ahead of the tone response by ruling 5 |
| The headroom the display reports | `APPLE-PRESENTATION` |
| The display curve's text | `POST-PROCESS` from WP7 on, by [ruling 3 for the first release](../ARCHITECTURE.md#rulings-for-the-first-release) |
| The frame contract's depth and motion | `APPLE-PRESENTATION` |

**Lifecycle.** A resize, an output scale change or a generation transition rebuilds the chain's images with the
display's. A replaced device rebuilds the chain and re-uploads the grade before the first ready frame. A
discarded frame commits no adaptation. While a game is paused the meter holds.

## One curve for every display (WP7)

Added 22 December 2026 from the [22 December review](../NORTH-STAR.md#where-the-additions-come-from), item 6. Today there are two responses. The filmic one shows a sunlit white wall at sRGB
164 and is dropped when the display has a stop or more of headroom. The neutral one has no contrast and squeezes everything from 3 to
10 stops above grey into 236 to 243. A review of SDR captures therefore never sees what the built-in panel shows.

- **The family.** One curve with the headroom as an input. At a headroom of 1 its toe and middle follow today's filmic curve
  and its shoulder reaches further, so sunlit white lands near sRGB 225 to 240, judged by eye. With more headroom only the
  shoulder moves up. The shoulder starts no lower than one stop above middle grey, so up to there every display shows the same picture.
- **One rule decides.** The trial puts today's two curves and three candidates over the four retained frames, offline. Each frame's five pictures are
  ranked whole and unlabelled, and a curve's place is the sum of its four ranks. A candidate is picked if its place is better than both of
  today's, it holds the bright cloud and the Sun's edge in the crossing at least as well as the better of those two, and it
  puts the white patch near sRGB 225 to 240. If several qualify, the best place wins, and between two that share it, the one ranked
  higher on the lake crossing. A candidate that only equals the better of today's two does not qualify. If none qualifies, the curve is dropped.

  | Outcome | What `main` holds | What is judged together |
  |---|---|---|
  | Picked | The new curve, today's two by name, and the guard | Every one of the four changes that landed, on the Mac and in Chrome |
  | Dropped | Today's two curves, each scene's default as it was, and the guard | The other changes, if at least two landed. One alone was judged by its own work package |

  Both finish the work package, by [ruling 6](../ARCHITECTURE.md#rulings-for-the-first-release).
- **What the trial's frames are.** The image the display pass reads, kept with the exposure it was drawn with. A capture of the brighter output already has
  today's curve in it and can't be used. The four scenes have no white wall, so each frame carries a flat patch at the brightness
  of a surface of 0.8 that faces the metered light, which today's two curves show at 164 and 193. Those figures would tell a ranker which
  curve is which, so the patch is cropped out of the pictures that are ranked, and read afterwards.
- **The guard.** The `display_curve` cases hold today's filmic and neutral responses, and the new curve if it lands, to the same few
  properties, on the processor and through the display pass: a grey ramp that never turns, middle grey in one place, and nothing above the display's limit. Today's two
  have all three by their formulas. They are worth having after a drop too, because no test draws the filmic response on the
  brighter output, where it blends into the neutral one. The guard isn't thrown away, so it may land before or after the trial.
- **Who gets it.** If it is picked, every new 3D scene. Today's two stay selectable by name, and the registered exact scenes name theirs.
- **Ownership.** `APPLE-TILE` keeps the display pass and `APPLE-PRESENTATION` the headroom it reports. This module owns the curve's
  text from WP7 on, by [the ruling](../ARCHITECTURE.md#rulings-for-the-first-release).
- **The joint judgement.** Four changes move the balance of light and contrast: this one, `LIGHTING` WP19, and `ATMOSPHERE` WP33's two.
  Each can look right alone and wrong together, so WP7.4 shows those that landed together at 1440p and each one alone off, and WP7.5 looks in Chrome. A change that
  spoils the set returns to its owner before this work package closes. If that is the curve, it is taken out, which is a drop.
- **What fails it, on a pick and on a drop.** A fault the landed changes cause or make plainer than it is with all of them off. Each scene is
  still looked at whole first, beside Red Dead Redemption 2, so older faults are seen. One that is as plain with all off is named with
  the module that owns it and fails nothing here. The forest walk has two known ones: bare earth between its tufts, which is content,
  and near-black shade under an open sky, which is WP4's to fix.
- **What the changes are meant to do**, and so is no loss: ground and leaves toward the Sun are darker where their sheen is gone and
  show more of their own colour (`LIGHTING` WP19), shade is tinted by the ground, and far land is paler in the air the trial chose (`ATMOSPHERE` WP33).
  A loss is a scene gone flat, a milky veil over near things, or shade that no longer shows detail it had.
- **The scenes, and the hours each can show.**

  | Scene | What draws it | Hours |
  |---|---|---|
  | The forest walk | The walk of `VEGETATION` WP20 | Noon, low Sun and dusk |
  | The river bend | The river walk of `BENCHMARKS` WP9 | Noon, low Sun and dusk |
  | The lake at first light | The `crossing` passage with its weather off, the one view here that shows a new scene's air over kilometres | Its own: early morning, the Sun 16° up |
  | The launches in mist, "the crossing" | `crossing.pair` | The same |
  | The launches in rain | `tower.pair` | Its own: mid-afternoon, the Sun 31° up |

- **Compared.** Unreal's ACES-derived output transforms and Unity's neutral and ACES modes switch curve by display. Gran Turismo's published
  curve takes the peak as a parameter, which is the shape wanted here. Local tone mapping was rejected for this release: it can hide
  the lighting errors the other three changes fix.
- **What the release needs of the older packages.** WP1 (bloom, in review) and WP4 (the meter). The meter matters because the
  incident meter reads the open sky and leaves a forest nearly black. WP2, WP3, WP5 and WP6 are later.

## Shared files and exact baselines

`synthetic/display.rs`, `synthetic_display.wgsl`, `synthetic/exposure.wgsl` and `crates/thrum-app/src/sky.rs`
are shared with `APPLE-PRESENTATION`, `ATMOSPHERE` and the Codex session working on water, air and weather,
whose filmic response is in the merge queue on 20 December 2026 and whose weather work reads the exposure
resolve. So:

- WP1 to WP3 add passes ahead of the display pass and change only which image it reads. They build on a `main`
  that has the filmic response.
- **WP4's hold ended on 22 December 2026.** The session's filmic response and weather exposure are on `main`, and its open
  branch touches neither the display nor the exposure files. WP7 changes the display shader, then WP4 the exposure
  resolve. WP5 and WP6 are parked as later than the first release.

No registered exact baseline moves: every registered scene asks for no camera effect and, if WP7's curve lands, names its response, and each work package's
absent test compares bytes.

## Cost account

| Stage | Where it is paid | First estimate, or what its record shows |
|---|---|---|
| Bloom | A chain of halving levels: a third more pixels than the output in total, at 36 reads in the first pass and 13 and 9 in the rest | About 1 to 2 ms at 1920 × 1080 and 2 to 5 ms at the full screen, in WP1's record under load |
| Depth of field | A half-extent gather of tens of reads a pixel, and a full-extent lay-back | The largest stage; the level sets it |
| Motion blur | A tile reduction and a full-extent gather of about ten reads a pixel | Second largest |
| The meter | One reduction and a 64-bin histogram a frame | Negligible |
| The lens stage | A few reads in a pass that already runs | Negligible; chromatic aberration triples the pass's scene read |
| Images | One or two output-extent `Rgba16Float` images handed between stages | 33 MB each at the full screen; transient on the Apple tile recipe |

Each work package records its cost under load as a tripwire. No budget is invented here.

## Risks

- **Depth and motion at render extent under a sharper picture.** Circle and streak edges can shimmer at the
  jitter's rate. WP2's and WP3's lists ask at rest and in motion, on MetalFX and on TAAU.
- **The meter pumping.** A bright thing crossing the centre moves the exposure. The percentile cuts, the centre
  weight and the slow rate bound it, and WP4's list asks with a mover crossing.
- **The meter and the incident meter disagreeing outdoors.** The bounds about the incident answer are the
  remedy, and the default form in the sky kit.
- **A grade that clips.** The log encoding has a range. A value outside it clamps and is counted, as storage
  clamps are (C08).

## Proof and builder handoff

- [The lighting example](../LIGHTING/DESIGN.md#proof-and-builder-handoff) is shared: its room and courtyard
  give the meter an inside and an outside, its metal sphere gives bloom a highlight and its mover gives motion
  blur a subject. It has no lamp and no posts, so WP1 adds a lamp for bloom at dusk and WP2 a row of three
  posts, near, middle and far, for focus. `LIGHTING` WP1 creates it, so WP1 here waits for that work package
  and for nothing else of that module. `LIGHTING`'s later work packages add to the example while these build
  beside them, so each addition here is a new object that moves nothing the example has.
- Records set the stages and their values through the sky kit's requests, which each work package adds for
  its own stage by [ruling 6](../ARCHITECTURE.md#seam-rulings-for-track-14), and never through values fixed in
  an example.
- The proving ground gives the whole look and the cost.
- A visual work package takes one capture pass after its last merge, with T2 engine capture in the modes its
  items name. Motion blur and adaptation are judged from `realtime` captures.
- The first reviewer answer in every list is the whole look.

## Open questions

- Whether the showcase turns any of this on is the game's choice and the owner's, after WP6's record.
