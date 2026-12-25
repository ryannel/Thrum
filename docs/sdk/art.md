# Get art and sound

A game shows files from its `assets/` folder, and Thrum brings none of its own beyond simple shapes and six soils. This
chapter says where good ones are to be had for nothing, what fits without work, and how to make your own.

Write down where each file came from, its licence and the day, in a file such as `CREDITS.md` beside the game. It takes
a minute now and an afternoon the week before you ship.

## What a file must be

| For | Bring | Chapter |
|---|---|---|
| A thing or a building | `.glb`, or `.gltf` with its files, in metres, with PNG or JPEG textures and no mesh compression | [Show models from files](models.md#what-a-model-may-have) |
| A person or an animal that walks | A `.glb` with bones and clips named `Idle`, `Walk` and `Run` | [Make a person walk](figures.md#name-the-clips) |
| Ground | A folder under `assets/soils/` with a colour picture, and any of its normal, roughness, occlusion and height | [Hills with soils](worlds.md#bring-your-own-soils) |
| A sprite sheet | A PNG cut into equal cells, with a small text file beside it | [Add your first sprite](sprites.md#describe-a-sheet) |
| A sound or music | `.wav` or `.ogg` | [Give a game sound](sound.md#add-sounds-and-music) |
| Words on the screen | A TrueType or OpenType font | [Show a game's interface](interface.md#choose-how-it-all-looks) |

Look a model over before you build on it: `thrum view stump.glb` draws it as a game will and says what is wrong with it
([look at a model](view.md)). A pack in FBX or OBJ goes through Blender, which writes `.glb`.

## Where to get it for nothing

CC0 means that you may do anything with a file and owe nobody a credit. Read the licence on the file's own page all the
same, because collections mix them.

| Place | What it has | Licence |
|---|---|---|
| [Kenney](https://kenney.nl/assets) | Thousands of small, plain models, sprites, tiles, interface parts and sounds that match one another | CC0 |
| [KayKit](https://kaylousberg.itch.io) | Rounded people with clips, dungeons, towns and props | CC0 |
| [Quaternius](https://quaternius.com) | Low-poly people, animals, nature and buildings, and a library of motion | CC0 |
| [Poly Haven](https://polyhaven.com) | Scanned rocks, plants and furniture, and textures for walls and ground | CC0 |
| [ambientCG](https://ambientcg.com) | Ground, stone, wood and metal textures, named as `assets/soils/` wants them | CC0 |
| [BigSoundBank](https://bigsoundbank.com) | Recordings of birds, water, steps, doors and machines | CC0, stated on each sound's page |
| [The Free Firearm Sound Effects Library](https://archive.org/details/the-free-firearm-sound-effects-library-by-still-north-media) | Shots and handling of real guns | CC0 |
| [Freesound](https://freesound.org) | Nearly any sound. Filter the search by licence | Mixed: CC0, credit wanted, and no commerce |
| [Google Fonts](https://fonts.google.com) | Fonts for most scripts | Mostly the Open Font License, which lets a game carry them |

What is known of these in Thrum: recordings from BigSoundBank and the firearm library play in a game made with it. The
clip names of KayKit and Quaternius are ones that a [`Figure`](figures.md#name-the-clips) knows, and nobody has written
down yet how a file of theirs walks. A pack that keeps people and motion in separate files needs
[one line](figures.md#borrow-motion-from-another-file). The rest is untried here, so view a file first.

Beware of two things. A licence with *share alike* or *no commerce* in it binds your game too. And a site that lets anybody
upload cannot promise that a file was theirs to give.

## Thrum's own libraries

Three open repositories stand beside the engine. Each works without it.

**[Thrum Assets](https://github.com/ryannel/thrum-assets)** is source material for landscapes under the MIT licence, whose
notice goes with your game. Woodland and Cinder has 15 families in 32 pictures and a model, made for one another:

| What you want | What to take | How |
|---|---|---|
| Forest floor, moss, river gravel, sand bars, rock | `duff`, `moss`, `gravel`, `alluvial`, `shingle`, `gneiss`, `basalt` | Colour pictures 2,048 pixels wide that repeat. Copy one to a folder of its own and name it for a colour, as in `assets/soils/moss/moss_Color.png` |
| A broken tree stump, 73 cm high, of 25,344 triangles | `windbreak.glb` | Open it in Blender and write a new `.glb` to `assets/`: Thrum refuses the file as it is, for its [short numbers](models.md#what-a-model-may-have) |
| Leaves, boughs, ferns and flowers on a clear ground | `bough`, `fan`, `maple`, `salal`, `lupine`, `sedge` and others | Pictures to build plants from in Blender or by code. They are no models |

```sh
git clone https://github.com/ryannel/thrum-assets.git
cd thrum-assets
node scripts/catalogue.mjs find evergreen
node scripts/fetch.mjs
```

`moss` and the rewritten stump have been cooked into a new game this way. These commands need Node. `find` searches by what a thing does in a landscape, and `fetch` brings the full files.

**[Thrum Environments](https://github.com/ryannel/thrum-environments)** is a set of tools and agent skills that build a
whole landscape from those sources: ground, drainage, plants in families, collision and levels of detail. Its worlds load
in a game built on the engine's own crates, and in Godot. It has no way into a game made with this SDK yet. What
helps you today are its skills for making and reviewing an asset.

**[Valley Showcase](https://github.com/ryannel/valley-showcase)** is a valley built with both, to walk in and to read.

## Make your own

- **By code.** The `3d` template writes its whole person, body, bones and clips, with `assets/person.py`, which needs only
  Python. An agent does well at props, tiles and simple creatures this way, and each change is a line.
- **In Blender,** by hand or with `blender --background --python script.py`. It cleans up, unwraps, bakes and writes
  `.glb`.
- **From a sentence or a picture.** Tripo, Meshy and Rodin turn one into a textured mesh in minutes. They do props and
  statues well, and leaves, grass, fences and hands badly. Their meshes are dense, their size is arbitrary and light is
  often painted into the colour, so remesh, unwrap and set the scale in Blender. Image models paint concept art, sprites
  and textures, though none promises one that repeats without a seam. Lay it three by three before you accept it.
- **Sound: record it or take a recording.** Generated effects sound false next to real ones. Several takes of a step or a
  shot, chosen by [`play_any`](sound.md#play-a-sound-when-something-happens), matter more than their quality.

Prices, models and rights change every few weeks. Read the maker's own page on who owns what comes out, and on what a free
plan allows, before you ship it.

### Mistakes that give no error

- **Normals the wrong way up.** glTF and a soil want green pointing up. A file whose name says `dx` points down, and a
  soil turns that round.
- **Roughness or normals treated as colour,** or saved as a hard JPEG. They are data: keep them as PNG.
- **An upscaler on a normal or height picture.** It invents bumps. Enlarge the colour and make the others from it.
- **Fringes on cut-outs.** Spread the colour under the clear pixels.
- **A thing the wrong size.** `thrum view stump.glb` puts a person of 1.8 metres beside it.
- **A model with no lighter form.** Every copy is drawn whole at any distance, so a statue of a million triangles is
  one for the title page.

[Levels and character moves in 3D](levels3d.md)
