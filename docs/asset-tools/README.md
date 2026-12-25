# Making assets with AI tools

For an agent that has to make a model, a texture or a material. It says what the tools can do and where they let you down.
How you make the asset is your choice, and it is judged in the engine: at the game's camera, in its light, moving.

**This was read from vendors' pages on 11 December 2026 and never tried here.** Models, prices and terms change every few
weeks, so read the vendor's own page before you rely on a line below. Ask the owner before spending anything.

A generator's key lives in an environment variable of the shell that uses it, never in a file, a command line or a log.
Write down the task's id and the rights the vendor gives beside each asset you keep.

## What each kind of tool is good for

**Hosted 3D generators** (Tripo, Meshy, Rodin, Hunyuan) turn a picture or a sentence into a textured mesh in minutes. All
are driven by a REST API with a key, so they suit unattended work. Tripo's MCP does not: it signs in through a browser.

- They also remesh, cut a mesh into parts, unwrap, remove baked light and rig. Meshy rigs four-legged animals. Meshy can
  return a low-poly mesh with a normal map baked from the dense one.
- **They fail on thin and many-part things:** leaves, needles, branches, grass. Nobody reports success with a conifer. Model
  those in Blender, or by code.
- Topology is dense and untidy, unwrapping is poor, and the size is arbitrary. Light is often baked into the colour.
- Nothing keeps a set consistent in scale and style, except shared reference pictures and a fixed palette.
- No test was found of rocks, cliffs or plants. Try two generators on your own picture before choosing one.
- Results are deleted after some days (Tripo: seven), and the same request gives a different mesh next time. Download what
  you choose at once, and keep the file, not the prompt.

**Image models** (Google's Nano Banana, `gemini-nano-banana-3`, and others) make reference sheets, concept art, textures and
cut-outs with real transparency, and edit from up to 14 reference pictures.

- Nano Banana 3 also paints depth, surface normals and segmentation that line up with a picture. They come back as colours
  that you define in the prompt and decode yourself. Normals are relative to the camera, and depth is good for shape but
  not for metres.
- No model promises a texture that tiles, a true side view, or the same object from several sides.

**Material tools** turn a picture or a sentence into colour, normal, roughness and height maps. PATINA (hosted, on fal)
makes maps that tile and agree with each other. Material Maker (free, MIT) is a node graph for procedural ones and for
deriving one map from another. Substance Sampler converts pictures and removes baked light. Watch for repetition over large
areas, and for baked shadow in moss and litter.

**Blender**, run as `blender --background --python script.py`, does everything in between: cleaning up, remeshing,
unwrapping, baking, levels of detail, geometry nodes and glTF export. Version 5.2 changed how Python reads geometry-node
properties. Blender MCP servers need the open window, so don't plan an unattended run on one.

**glTF tools** (`gltf-transform`, `gltfpack` from meshoptimizer, Khronos's `glTF-Validator`) inspect, simplify and check a
file from the command line.

## Recordings of sounds

A game starts with [stand-ins](../sdk/sound.md#start-before-you-have-recordings) and ends with recordings. Synthesis and
sound generators do for menus and machines, and are heard at once in a step, a shot, an animal or a voice.

**This was written from memory on 25 December 2026 and no page was read.** Read the licence on the page of each sound.

- **Freesound** has the most. Every sound has its own licence: filter for Creative Commons 0. Attribution (CC BY) needs a
  credit in the game, and NonCommercial can't ship in anything sold.
- **Sonniss** gives away a large library from game sound designers each year, for commercial use without credit, under
  its own licence. It doesn't let you pass the files on by themselves, so keep them out of a public repository.
- **Kenney** and the CC0 part of **OpenGameArt** are small, clean and free of conditions. OpenGameArt also holds
  share-alike work, which this project doesn't take.
- **The BBC's sound effects** are free for personal and research use only. Shipping one needs a paid licence.
- **Your own phone** in a quiet room is enough for doors, steps, cloth and switches. Record close, and more takes than you
  need.

Take several takes of a thing that repeats, from the same recording, so that they belong together. Then
`thrum listen <file>` says whether it clips, starts late or leans to one side.

## A route that people report working

Make a reference picture. Generate the mesh from it and treat the result as a sculpt. Remesh it, unwrap it again, and bake
the detail of the dense one onto it. For a set, feed accepted results back in as references.

## Mistakes that give no error

- **A data map treated as colour.** Normals, roughness and height must be stored linear and lossless, never as JPEG.
- **Normals the wrong way up.** glTF wants green pointing up; DirectX textures point it down. Check with a lit sphere.
- **Generative upscaling of a data map.** It invents detail. Enlarge the colour, then derive the others again.
- **Baking before cleaning up,** and remeshing without unwrapping and baking again.
- **Dark or bright fringes on cut-outs.** Spread the colour under the transparent pixels, and look at it small.
- **Judging one tile.** Repeat it three by three, lit, before accepting it.

## Licences

Some tools may be used to compare and never to ship:

- **Research or non-commercial only:** Ubisoft CHORD, the larger Depth Anything 3 models, FLUX `dev`, and parts TRELLIS.2
  depends on.
- **Hunyuan's open weights** exclude the EU, the UK and South Korea.
- **Tripo** gives commercial rights on paid plans only. Meshy's and Rodin's terms were not read.

## Agent skills for these tools

Google's `google-gemini/gemini-skills` keeps an agent on current model names. `EL4CTEO/blender-skills` (MIT) is the most used
set that runs Blender without a window, and it is young. A skill runs code on this Mac: read it, copy the parts you want and
pin them, and do not run its installer.

## Keep what you choose

The owner's asset library, `/Users/ryannel/Workspace/asset-library`, holds the chosen masters and how they were made. Record
the tool, its version, the input and the licence beside each. [Where files go](../ASSET-LIFECYCLE.md) says what enters this
repository.
