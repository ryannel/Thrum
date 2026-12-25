# Look at a model before a game has it

A model that looks right in the program it was made in can look wrong in a game: too small, inside out, with
its back to the player, or like bare skin at dusk. `thrum view` shows one file as the engine draws it. It needs
no game, no code and no window:

```sh
thrum view fox.glb
thrum view assets/people/fox.glb fox.png
```

The first command writes `fox.view.png` where you are, or in `target/view` inside a game's folder. The second
names the picture. Both then print what the file holds and what is wrong with it. The first look compiles the
viewer once for each version of Thrum, which takes about as long as a new game's first run. Every later one takes
some seconds from the save of the file to the picture, more of them for a model with many clips.

## Read the picture

From the top, a sheet has:

- the model from its front and a little to its side, at noon, under a low Sun, at dusk and at night by one warm
  lamp. Colours are judged here. A glove that reads as skin at dusk does so in the game too;
- its front, its two sides and its back in a row with a striped rule, and once more beside somebody of 1.80 metres;
- the model close to, and two pictures at true size, as far off as a player sees it 160 and 40 pixels high.
  What does not read there, nobody will see;
- the model in plain clay, where a dent or a line in the light is not hidden by its colours, with a ring and a
  number at each thing that was found;
- [what is solid](#see-what-is-solid): the surface that people and rays meet where it stands, and the hulls it is made of as a body;
- each clip as a row of eight poses, with its length and whether its end leads back to its start. A sheet has
  twelve clips at most, and the words list them all.

The model stands with its front to you, whichever way its file faces. One with legs stands where its file puts it, so
a foot that hovers is seen to hover. Anything else is put on the ground.

## Read the words

```text
person.glb: 1.80 m high, 74 cm wide and 52 cm deep. It faces +z, by the way its feet go: turn it with .turned_y(Angle::degrees(180)). A Figure turns it by itself.
8456 triangles, 8 draws, 8 materials, 19 bones, 7 clips.
```

After these lines come the materials, each with the mean colour that it shows, how rough and how metal it is, and
its pictures with how many texels lie along a metre of the model. Then come the bones and what they are taken for, and
the clips with what a [`Figure`](figures.md) uses each for.

Then it says how solid the model is and, for a level, what comes in with it.

What was found comes last. `wrong` will look wrong in any game. `look` may be meant. Each says what mends it, and
where a place can be named the clay has its number.

| It finds | What a player would see |
| --- | --- |
| `scale` | A model in centimetres, a hundred times too large or too small |
| `inside-out` | The inside of its far side, through its front, for all of it or for faces that were turned over |
| `no-normals`, `normals-turned` | Every edge round, or the light on the wrong side |
| `seam` | A line in the light where the surface goes on and its normals do not |
| `crack` | Sky through a gap between edges that were never joined |
| `hole` | Nothing behind an opening, and a shadow thinner than the model |
| `no-number`, `flat` | Triangles that are not there, or a model without a thickness |
| `sheet` | A leaf or a cloth that is gone from behind, and casts no shadow while the Sun is behind it |
| `off-the-ground` | Feet that hover or sink, or an origin over or under the model |
| `beside-its-origin` | A model that stands beside where the game puts it, and swings round that place when it turns |
| `coarse-picture`, `large-picture` | Square texels close to, or memory spent on what no screen shows |
| `no-uv`, `metal` | One colour where a picture should be, or a mirror where cloth should be |
| `does-not-loop` | A walk or an idle that jumps each time round |
| `cannot-walk`, `left-out` | What a `Figure` lacks, and what the file has that Thrum does not draw |
| `cut-out-solid` | A leaf that stops a shot where the picture shows a hole |

An opening is left alone where nobody can see into it: under a model that stands on it, or inside another part, as a
wrist is in its sleeve. The inner wall of a bowl is not inside out.

`scale` is found for what is over 30 metres or under 2 centimetres. A crate of 20 centimetres that was made in
centimetres is 20 metres wide and may be a house, so judge anything between by the picture beside somebody.

The files that a model names are found as a game finds them, in other folders too. In a game they lie in its `assets`,
and what lies outside is left out and told. A picture's name ends in `.png`, and `thrum view` never writes over the
model or a file that it is read from.

`--message-format json` gives all of it as one document, with the path of the picture as `picture`.
`thrum inspect fox.glb` gives the words alone, at once, and reports on pictures and sounds as well. In
`thrum mcp` the tool `inspect` does the same, and with `picture` set it shows the sheet too.

## See what is solid

```text
Solid
  one that stands: 1204 triangles for the 18,220 that it has, at most 4 mm from them
  a body that moves: 5 hulls, which fill hollows of up to 3 cm
```

The first line is what everybody meets of a copy that [stands in a level](models.md#say-how-solid-it-is): the model's own triangles,
fewer that lie as close as it says, or the shapes that the file marks. The second is what `.collider()` makes a body
of. The sheet draws both, with a colour for each hull. A hollow that the hulls fill is one that a ball would not
fall into.

## Look at a level

`thrum view assets/village.level.glb` takes a [level file](levelfiles.md) whole. The pictures show the place, and one more
shows what is solid in it from above, with its marks in green, its lamps in yellow and its cameras in violet. The words list
what the file brings in and give the line that brings it:

```text
A level: scene.level(art::VILLAGE, WALLS) brings in
  House  420 triangles  stands 14 times  solid by its own 420 triangles
  lamp "Lantern": 180 cd
  camera "Overview"
  marks "Post" (3), "Start"
  properties of "Chest.001": gold = 40, locked = true
```

What the file has and a game will not get is among what was found, as `left-out`, with the name of the object and what
to do about it.

## Turn it in a window

```sh
thrum view fox.glb --window
thrum view fox.glb --web
```

Drag to turn the model. Turn the wheel, pinch the trackpad or hold W and S to come nearer and go back. The list at the left sets the hour of the day,
lights a lamp, changes to plain clay, takes the person away and plays each clip at any speed. What was found
is written at the lower right.

The window follows the file. Export over it, and a second or two later the model changes where it stands, with the
hour and the clip you chose. An edit that changes the model's size or its clips builds the viewer again, which takes
a few seconds more and starts from noon. A file that cannot be read is named in the terminal, and the last good
model stays.

`--web` is the same on a page in Chrome, and there every save builds the page again, from noon. `--offscreen`
runs it with no window.

A model that is part of a running game changes [in that game](models.md#edit-while-the-game-runs) in the same way.
