# ANIMATION asset provenance

**No file of a motion pack is in the repository.** The people that walk here are our own work and covered by the repository licence:

| Files | Written by |
|---|---|
| `tools/thrum-cli/templates/3d/assets/person.glb` | `person.py` beside it |
| `tests/fixtures/people/`: `mannequin.glb`, `reacher.glb`, `brawler/*.glb` and `Brawler.figure.ron` | [people.py](../../tests/fixtures/people/people.py) |

The two people in `tests/fixtures/people` stand in for two common free packs. They have the traits that the packs' own pages and public projects
that use them show: the bones' names, their axes, the pose they rest in, the clips' names and the way the files are split. Their shapes and their motion are the
script's.

| Stands in for | Traits |
|---|---|
| KayKit's characters | A short person with a large head and 24 joints. The character's file has no clip, and two files of motion on the same skeleton hold them. |
| Quaternius's Universal Animation Library | A person of 67 joints with fingers and helper bones. Feet that creep and tremble by millimetres, a floor that is not at zero and legs that are not each other's mirror. |

The third, `reacher.glb`, stands in for no pack. It has long arms, short legs and bones named as Mixamo names them, for whatever must work on a body
of other proportions.

## What only the real files can show

- Whether every name of a clip and a bone is as the listings give it, in the files of the day.
- Whether KayKit's characters rest in the pose of its motion files, within the 5 degrees that borrowing allows.
- How captured steps look when they are held: a real heel strike is noisier than the script's, and a real sprint has a time with no foot down.
- What the packs' own jumps look like when the game's jump is longer or shorter than the clip.
- Whether their skins put the lowest vertices of a foot where its heel and ball are. A long shoe or a bare foot may not.

A file of a pack that a test uses needs a row here, with its page, its terms and the day it was fetched.
