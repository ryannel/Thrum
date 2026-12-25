# People seen close
A person near the camera speaks, blinks, looks with the eyes, and has skin, hair and clothes that bear it. The character
work in [thrum-characters](https://github.com/ryannel/thrum-characters) asks for it in issues 6 to 12. Part 1 is what the
book will say. Part 2 is for the builder.

# Part 1. What the pages add
## Bring a person with a face
One `.glb` holds the whole person: a skeleton with its clips, and as many meshes on it as you like, such as a body, teeth,
a tongue, eyes, hair and clothes. The shape keys of any mesh come along under the names they have in Blender. A shape that
only mends others, such as a smile with an open mouth, is listed in the mesh's `extras`:
```json
{"targetNames": ["smile", "jawOpen", "smileJawOpen", "shoulderUp"],
 "correctives": [{"shape": "smileJawOpen", "drivers": ["smile", "jawOpen"]},
                 {"shape": "shoulderUp", "joint": {"name": "upperarm_l", "swing": [0.6, 1.9]}}]}
```
The second follows a joint: nothing at 0.6 radians from where it was bound, all of it at 1.9. With `drivers` beside
`joint` the two are multiplied. You never set a corrective.

## Let them speak
A clip that moves shapes is a constant like any other clip. `say` plays it on the face, over whatever the body does:
```rust
fn greet(mut people: Query<&mut Figure, With<Host>>, arrivals: Events<Arrived>, tick: Tick) {
    for arrived in arrivals.read() {
        if let Some(figure) = people.get_mut(arrived.host) {
            figure.say(person::GOOD_EVENING, tick);
        }
    }
}
```
A frame function may set a shape for this screen alone, with `shown.shape(host, person::SMILE, 0.4)`.

**The eyes look first.** With joints for the eyes, `look_at` turns them at once and the head after them. **They blink by
themselves** where the file has shapes for the lids and no clip closes them.

## Give them eyes, skin and hair
| In the file | It becomes |
|---|---|
| `KHR_materials_clearcoat` | A wet layer over an eye, a lip or a gum, with a highlight of its own |
| Alpha that blends, on hair | Soft tips, with a sheen along the strand |
| A material named for skin in `person.figure.ron` | Skin that lets light in: soft edges of shade, red ears against the Sun |

# Part 2. Build notes
## What each issue asks, and what it gets
Checked against the code on 25 December 2026.

| Issue | True today | What is built |
|---|---|---|
| [6](https://github.com/ryannel/Thrum/issues/6) One person from one file | Many skinned meshes, meshes hung on a joint, materials and clips already cook into one skin (`thrum-cook/src/rig.rs`). Shapes are dropped with a note. Only `*.face.glb` wants one mesh | `rig.rs` writes the shapes too, bound to the skin that it welds |
| [7](https://github.com/ryannel/Thrum/issues/7) Shapes on the graphics processor | Nothing draws them. A figure's skin moves in the vertex stage (`thrum-asset-gpu/src/instances/`), and the compute path that the issue names serves no game | Shapes for the copies that games draw |
| [8](https://github.com/ryannel/Thrum/issues/8) Shapes that follow a joint | Correctives multiply shapes only | One angle with a range, times shapes |
| [9](https://github.com/ryannel/Thrum/issues/9) Skin, eyes, hair, wrinkles | A blend is cut at half alpha, a clear coat is left out with a note | Four slices, eyes first |
| [10](https://github.com/ryannel/Thrum/issues/10) Clothes in layers | One layer, cloaks and capes only | [Cloth](cloth.md#slices), slices 2 and 10 |
| [11](https://github.com/ryannel/Thrum/issues/11) Read a pose, cameras of one's own | `rig::posed` has joints and vertices of any clip on the processor, and no command writes them | `thrum inspect --clip --time`, then `thrum view --cameras` |
| [12](https://github.com/ryannel/Thrum/issues/12) Bounds and large meshes | Both hold: a copy's box covers every clip and joint turn in every pass, and indices have 32 bits from the cook to the picture | Two tests that keep it so, and shapes in the box |

## Decisions
- **Offsets are gathered by vertex, not scattered by shape.** The cook sorts them so that a compute pass adds up what
  touches each vertex. That needs no atomic numbers, gives the same bits on every device and runs in Chrome. It writes one
  buffer of offsets for each near person, read by the colour, shadow and motion passes, and the last picture's is kept for
  motion. A copy with no shape at work has the pipeline and the buffers it has today.
- **Only near people have a face.** Past the near tier the weights rest.
- **Weights keep the keys of the file.** Other clips are sampled 30 times a second, and lips close for less than that.
- **A joint's shape reads the pose that is drawn,** after feet, look, arms and falls. It is worked out on the processor,
  and `q` and `-q` give one angle.
- **The cook works out the box.** It grows by the furthest that all shapes together can push. A manifest of bounds beside
  the file would be a second owner of that, and would miss a look, an aim and a fall.
- **Rules know which line is spoken and since when.** Weights belong to the screen, so matches and replays carry nothing
  new.
- **Everything is drawn at one sample.** So alpha to coverage can't be had. Hair is a dithered cut that the reconstruction
  settles, and is judged in motion.
- **Skin scatters in the light step,** by a curvature that the cook writes and normals blurred by colour, with thin parts
  lit through by the leaves' lobe. It needs no pass of its own and is the same in Chrome.
- **A garment's stuff has the words of [`Fabric`](cloth.md#choose-the-stuff-it-is-made-of).** Stiffness, weight and
  friction in a file's `extras` are read into them. A net stays 3 to 6 cm wide: at 1 cm a square metre is 10,000 points, and
  227 cost 0.19 ms a tick. Finer folds are drawn, not simulated.
- **No hook for learned correctives.** Nothing would use or test it. Whoever has weights sets the shapes.

## Slices
Judged on the Mac and in Chrome, in motion, by somebody who did not build it.
1. **Read a pose.** `thrum inspect person.glb --clip Walk --time 0.4 --out pose/` writes the joints as JSON and the
   vertices as `f32`, in the order of the file: the cook welds and sorts its own, so each vertex of the file is looked up.
   No picture and no window. *Proof:* a file with two clips against an independent reader of glTF, joints within 0.01 mm
   and vertices within 0.05, at the times the cook samples and between them.
2. **A face.** Issues 6 and 7, `say`, `shape`, the eyes and the blink. *Proof:* a person says a line and blinks a metre
   from the camera, at rest and walking, with teeth and eyes in place; the drawn vertices are within 0.05 mm of the
   processor's; the shadow's mouth opens; a crowd without shapes costs what it did; one speaking person and a room of
   twenty are timed.
3. **Shapes that follow a joint.** *Proof:* an arm raised keeps its shoulder, in a clip and in a fall.
4. **Eyes.** The clear coat, and with the [glass of the roadmap](../ROADMAP.md#2-what-an-ambitious-3d-game-misses) a cornea
   that bends what is under it. *Proof:* a highlight that stays sharp over a rough iris, at noon and by a candle.
5. **Skin,** then **hair,** then **wrinkles** that a shape brings with it. *Proof:* for each, an inspection list written
   first, noon, low Sun and a lamp, what it costs one person who fills the picture, and a copy on a device that lacks it.
6. **Cameras of one's own.** `thrum view person.glb --cameras cameras.json` draws a picture for each, with its lens in the
   middle. *Proof:* the corners of a known box within half a pixel of the numbers.

Two tests come first and alone: a figure sent to a far pose is drawn in its first picture and casts its shadow, and a skin
of 70,000 triangles is drawn whole.

## What it must not break
- **What a crowd costs.** Two hundred people who act take 6.2 ms of the processor and 7.0 of graphics in a picture of an
  M3 Max. With no shape at work they still do.
- **`*.face.glb` heads** cook and evaluate as they do, until slice 2 gives them the same path.
- **Vertex order.** The cook joins equal vertices, and only those whose offsets are equal too.
