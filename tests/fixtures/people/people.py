#!/usr/bin/env python3
"""Write people with the traits of common free packs, for the tests of `Figure`.

No file of either pack is here. The bones' names, their axes, the poses they rest in, the names of
the clips and the way the files are split are those that the packs' pages and public projects that
use them show. The shapes and the motion are this script's own. `docs/provenance/ANIMATION.md` says
what only the real files can still show.

- `brawler/`: like KayKit's adventurers. A short person with a large head whose bones lie along
  their own +y, resting with the arms out. The character has no clip. Two files of motion hold them,
  on the same skeleton without a shape.
- `mannequin.glb`: like Quaternius's universal library. A tall person of 67 joints with fingers and
  helper bones, resting with the arms halfway down, with captured-looking clips in one file. It
  crouches, goes wounded, and aims and loads a rifle.
- `reacher.glb`: bones called as Mixamo calls them, with long arms on short legs, resting with the
  arms out.

Run `python3 tests/fixtures/people/people.py`. It needs Python 3 and nothing else.
"""

import importlib.util
import json
import math
import struct
from pathlib import Path

HERE = Path(__file__).resolve().parent
TEMPLATE = HERE.parents[2] / "tools/thrum-cli/templates/3d/assets/person.py"


def anatomy(name, thigh, shin, ankle, heel, ball, places):
    """The template's own motion, for a body of other lengths. A pose is the hips' place and each
    bone's turn in the model's space, from a stance with straight legs and hanging arms."""
    spec = importlib.util.spec_from_file_location(name, TEMPLATE)
    made = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(made)
    made.THIGH, made.SHIN, made.ANKLE, made.HEEL, made.BALL = thigh, shin, ankle, heel, ball
    for bone, place in places.items():
        made.BONES[bone] = (made.BONES[bone][0], place)
    for side in "lr":
        made.BONES[f"shin_{side}"] = (f"thigh_{side}", (0, -thigh, 0))
        made.BONES[f"foot_{side}"] = (f"shin_{side}", (0, -shin, 0))
        made.BONES[f"toe_{side}"] = (f"foot_{side}", (0, 0.03 - ankle, ball))

    def whole(turns, hips):
        for bone, (parent, _) in made.BONES.items():
            turns.setdefault(bone, turns[parent] if parent else made.STILL)
        return hips, turns

    made.pose_of = whole
    return made


M = anatomy("maths", 0.42, 0.41, 0.085, -0.055, 0.125, {})
add, sub, scale, cross, unit = M.add, M.sub, M.scale, M.cross, M.unit
turn, times, back, rotate, wave = M.turn, M.times, M.back, M.rotate, M.wave
X, Y, Z, STILL = M.X, M.Y, M.Z, M.STILL


def along(way, roll=Z):
    """The turn of a bone whose +y lies along `way`, with its z near `roll`."""
    y = unit(way)
    z = unit(sub(roll, scale(y, sum(a * b for a, b in zip(roll, y)))))
    # `frame` takes the bone's x and its -y.
    return M.frame(scale(cross(y, z), -1), scale(y, -1))


class Rig:
    """Bones with a rest pose of their own. `moves` names the template's bone that each follows."""

    def __init__(self):
        self.bones = {}  # name: (parent, place, turn at rest, turn in the stance, follows)

    def bone(self, name, parent, place, way, stands=None, moves=None):
        rest = way if len(way) == 4 else along(way)
        stance = rest if stands is None else along(stands)
        self.bones[name] = (parent, place, rest, stance, moves)

    def locals_at_rest(self):
        out = {}
        for name, (parent, place, rest, _, _) in self.bones.items():
            if parent is None:
                out[name] = (place, rest)
            else:
                _, above, turned, _, _ = self.bones[parent]
                out[name] = (rotate(back(turned), sub(place, above)), times(back(turned), rest))
        return out

    def pose(self, hips, turns, carrier, hips_at):
        """Each bone's turn below its parent, and where the bone that carries the body is."""
        world = {}
        for name, (parent, _, rest, stance, moves) in self.bones.items():
            if moves is None and parent in world:
                # What nobody moves goes with the bone it hangs from.
                own = times(back(self.bones[parent][2]), rest)
                world[name] = times(world[parent], own)
            else:
                world[name] = times(turns[moves], stance) if moves else rest
        local = {name: times(back(world[parent]), world[name]) if parent else world[name]
                 for name, (parent, *_) in self.bones.items()}
        parent, place, *_ = self.bones[carrier]
        moved = add(place, sub(hips, hips_at))
        if parent:
            moved = rotate(back(self.bones[parent][2]), sub(moved, self.bones[parent][1]))
        return moved, local


class Shape:
    """Rounded limbs, each on one bone."""

    def __init__(self, rig):
        self.rig = rig
        self.spots, self.normals, self.owners, self.faces = [], [], [], []

    def limb(self, bone, start, end, wide, deep=None, around=8, rows=4):
        """An egg from `start` to `end`, in the bone's own axes as it rests."""
        deep = wide if deep is None else deep
        middle, half = scale(add(start, end), 0.5), scale(sub(end, start), 0.5)
        length = math.sqrt(sum(x * x for x in half))
        axis = unit(half)
        side = unit(cross(axis, Z if abs(axis[2]) < 0.9 else X))
        front = cross(side, axis)
        first = len(self.spots)
        _, place, rest, _, _ = self.rig.bones[bone]
        for row in range(rows + 1):
            down = math.pi * (row / rows - 0.5)
            # Fuller than an egg, so that limbs look like limbs.
            out = math.cos(down) ** 0.6 if row not in (0, rows) else 0.0
            for step in range(around):
                turned = math.tau * step / around
                way = (math.cos(turned) * out, math.sin(down), math.sin(turned) * out)
                at = add(add(scale(side, way[0] * wide), scale(axis, way[1] * length)),
                         scale(front, way[2] * deep))
                normal = unit(add(add(scale(side, way[0] / wide), scale(axis, way[1] / length)),
                                  scale(front, way[2] / deep)))
                self.spots.append(add(place, rotate(rest, add(middle, at))))
                self.normals.append(rotate(rest, normal))
                self.owners.append(bone)
        for row in range(rows):
            for step in range(around):
                a = first + row * around + step
                b = first + row * around + (step + 1) % around
                self.faces += [(a, b + around, b), (a, a + around, b + around)]

    def foot(self, bone, toes, heel, bend, front, wide, high):
        """A sole that is flat below, from `heel` to `front` ahead of the ankle."""
        _, ankle, _, _, _ = self.rig.bones[bone]
        around = 10
        spans = [(heel, 0.6), (heel + 0.02, 0.9), (0.0, 1.0), (bend, 1.05), (front - 0.03, 0.8),
                 (front, 0.45)]
        first = len(self.spots)
        for ahead, share in spans:
            for step in range(around):
                turned = math.tau * step / around
                up = max(0.0, math.sin(turned))
                tall = high * (1.0 if ahead <= 0 else 1 - 0.55 * ahead / front)
                self.spots.append((ankle[0] + wide * share * math.cos(turned), tall * up,
                                   ankle[2] + ahead))
                self.normals.append(unit((math.cos(turned), math.sin(turned), 0.0)))
                self.owners.append(toes if ahead > bend + 1e-6 else bone)
        for ring in range(len(spans) - 1):
            for step in range(around):
                a = first + ring * around + step
                b = first + ring * around + (step + 1) % around
                self.faces += [(a, b, b + around), (a, b + around, a + around)]


class File:
    """A binary glTF, written whole."""

    def __init__(self):
        self.data, self.views, self.accessors = bytearray(), [], []

    def store(self, values, kind, form="f", bounds=False):
        while len(self.data) % 4:
            self.data.append(0)
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}[kind]
        flat = [x for value in values for x in (value if width > 1 else (value,))]
        self.views.append({"buffer": 0, "byteOffset": len(self.data),
                           "byteLength": len(flat) * struct.calcsize(form)})
        self.data.extend(struct.pack(f"<{len(flat)}{form}", *flat))
        accessor = {"bufferView": len(self.views) - 1, "count": len(values), "type": kind,
                    "componentType": {"f": 5126, "h": 5122, "B": 5121, "H": 5123}[form]}
        if form == "h":
            accessor["normalized"] = True
        if bounds:
            columns = [flat[axis::width] for axis in range(width)]
            accessor["min"] = [min(column) for column in columns]
            accessor["max"] = [max(column) for column in columns]
        self.accessors.append(accessor)
        return len(self.accessors) - 1

    def turns(self, values):
        """Quaternions in 16 bits, as packs that care for size have them."""
        near = lambda x: round(max(-1.0, min(1.0, x)) * 32767)
        return self.store([tuple(near(x) for x in value) for value in values], "VEC4", "h")

    def write(self, path, document):
        while len(self.data) % 4:
            self.data.append(0)
        document = {"asset": {"version": "2.0", "generator": "people.py"}, "scene": 0, **document,
                    "accessors": self.accessors, "bufferViews": self.views,
                    "buffers": [{"byteLength": len(self.data)}]}
        text = json.dumps(document, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        size = 12 + 8 + len(text) + 8 + len(self.data)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(struct.pack("<4sII", b"glTF", 2, size)
                         + struct.pack("<I4s", len(text), b"JSON") + text
                         + struct.pack("<I4s", len(self.data), b"BIN\0") + bytes(self.data))


def write(path, rig, armature, shape, color, clips, carrier, hips_at, keys=30):
    """A file with the bones of `rig`, a shape on them when there is one, and clips."""
    file = File()
    names = list(rig.bones)
    # The first node is the armature that the exporter puts over the bones.
    nodes = [{"name": armature, "children": [1 + names.index(name) for name in names
                                             if rig.bones[name][0] is None]}]
    for name, (place, turned) in rig.locals_at_rest().items():
        nodes.append({"name": name, "translation": place, "rotation": turned})
        children = [1 + names.index(child) for child in names if rig.bones[child][0] == name]
        if children:
            nodes[-1]["children"] = children
    document = {"nodes": nodes, "scenes": [{"nodes": [0]}]}
    if shape:
        unbound = []
        for name in names:
            _, place, rest, _, _ = rig.bones[name]
            inverse = back(rest)
            columns = [rotate(inverse, axis) for axis in (X, Y, Z)]
            moved = rotate(inverse, scale(place, -1))
            unbound.append(tuple(x for column in columns for x in (*column, 0)) + (*moved, 1))
        nodes.append({"name": "Mesh", "mesh": 0, "skin": 0})
        nodes[0]["children"].append(len(nodes) - 1)
        corners = [corner for face in shape.faces for corner in face]
        document["meshes"] = [{"primitives": [{"material": 0, "attributes": {
            "POSITION": file.store(shape.spots, "VEC3", bounds=True),
            "NORMAL": file.store(shape.normals, "VEC3"),
            "JOINTS_0": file.store([(names.index(owner), 0, 0, 0) for owner in shape.owners],
                                   "VEC4", "B"),
            "WEIGHTS_0": file.store([(1, 0, 0, 0)] * len(shape.spots), "VEC4"),
        }, "indices": file.store(corners, "SCALAR", "H")}]}]
        document["materials"] = [{"name": "body", "pbrMetallicRoughness": {
            "baseColorFactor": [*color, 1], "metallicFactor": 0, "roughnessFactor": 0.7}}]
        document["skins"] = [{"joints": [1 + index for index in range(len(names))],
                              "inverseBindMatrices": file.store(unbound, "MAT4")}]
    animations = []
    for name, seconds, pose in clips:
        count = round(seconds * keys)
        poses = [rig.pose(*pose(step / count), carrier, hips_at) for step in range(count + 1)]
        times_at = file.store([seconds * step / count for step in range(count + 1)], "SCALAR",
                              bounds=True)
        ends = file.store([0.0, seconds], "SCALAR", bounds=True)
        samplers = [{"input": times_at, "output": file.store([at for at, _ in poses], "VEC3")}]
        channels = [{"sampler": 0, "target": {"node": 1 + names.index(carrier),
                                              "path": "translation"}}]
        for node, bone in enumerate(names):
            turned = [local[bone] for _, local in poses]
            still = all(abs(sum(a * b for a, b in zip(turned[0], other))) > 0.999999
                        for other in turned)
            output = [turned[0], turned[0]] if still else turned
            samplers.append({"input": ends if still else times_at, "output": file.turns(output)})
            channels.append({"sampler": len(samplers) - 1,
                             "target": {"node": 1 + node, "path": "rotation"}})
        animations.append({"name": name, "samplers": samplers, "channels": channels})
    if animations:
        document["animations"] = animations
    file.write(path, document)


def arm(rig, side, shoulder, bones, lengths, rests):
    """An arm of three bones that rests along `rests` and hangs in the stance."""
    sign = 1 if side == "l" else -1
    place, parent = shoulder[1], shoulder[0]
    follows = [f"upperarm_{side}", f"forearm_{side}", f"hand_{side}"]
    for bone, length, moves in zip(bones, lengths, follows):
        way = (sign * rests[0], rests[1], 0)
        rig.bone(bone, parent, place, way, (0, -1, 0), moves)
        parent, place = bone, add(place, scale(unit(way), length))
    return parent, place


# ---------------------------------------------------------------------------------- like KayKit's
def brawler():
    thigh, shin, ankle, ball, heel = 0.215, 0.205, 0.10, 0.13, -0.08
    top = thigh + shin + ankle
    body = anatomy("brawler", thigh, shin, ankle, heel, ball, {
        "hips": (0, top + 0.005, 0), "spine": (0, 0.10, 0),
        "chest": (0, 0.20, 0), "neck": (0, 0.24, 0), "head": (0, 0.02, 0),
        "thigh_l": (0.13, 0, 0), "thigh_r": (-0.13, 0, 0),
    })
    body.STOOD = top - 0.012
    rig = Rig()
    hips = (0, top, 0)
    rig.bone("root", None, (0, 0, 0), STILL)
    rig.bone("hips", "root", hips, Y, Y, "hips")
    rig.bone("spine", "hips", add(hips, (0, 0.10, 0)), Y, Y, "spine")
    rig.bone("chest", "spine", add(hips, (0, 0.30, 0)), Y, Y, "chest")
    rig.bone("head", "chest", add(hips, (0, 0.56, 0)), Y, Y, "head")
    for side, sign in (("l", 1), ("r", -1)):
        shoulder = ("chest", add(hips, (sign * 0.23, 0.46, 0)))
        names = [f"upperarm.{side}", f"lowerarm.{side}", f"wrist.{side}"]
        arm(rig, side, shoulder, names, (0.20, 0.18, 0.02), (1, 0))
        end = add(shoulder[1], (sign * 0.40, 0, 0))
        rig.bone(f"hand.{side}", f"wrist.{side}", end, (sign, 0, 0))
        rig.bone(f"handslot.{side}", f"hand.{side}", add(end, (sign * 0.09, 0, 0)), Z)
        place = (sign * 0.13, top, 0)
        rig.bone(f"upperleg.{side}", "hips", place, (0, -1, 0), (0, -1, 0), f"thigh_{side}")
        place = sub(place, (0, thigh, 0))
        rig.bone(f"lowerleg.{side}", f"upperleg.{side}", place, (0, -1, 0), (0, -1, 0),
                 f"shin_{side}")
        place = sub(place, (0, shin, 0))
        ahead = (0, 0.03 - ankle, ball)
        rig.bone(f"foot.{side}", f"lowerleg.{side}", place, along(ahead, Y), None, f"foot_{side}")
        rig.bones[f"foot.{side}"] = (*rig.bones[f"foot.{side}"][:3], along(ahead, Y),
                                     f"foot_{side}")
        rig.bone(f"toes.{side}", f"foot.{side}", add(place, ahead), along(Z, Y), None, f"toe_{side}")
    shape = Shape(rig)
    shape.limb("hips", (0, -0.06, 0), (0, 0.16, 0), 0.20, 0.15)
    shape.limb("spine", (0, -0.04, 0), (0, 0.24, 0), 0.20, 0.15)
    shape.limb("chest", (0, -0.10, 0), (0, 0.27, 0), 0.23, 0.17)
    shape.limb("head", (0, -0.03, 0), (0, 0.56, 0), 0.29, 0.27, around=14, rows=8)
    shape.limb("head", (0, 0.22, 0.24), (0, 0.22, 0.33), 0.035)
    for side in "lr":
        shape.limb(f"upperarm.{side}", (0, -0.03, 0), (0, 0.22, 0), 0.075)
        shape.limb(f"lowerarm.{side}", (0, -0.02, 0), (0, 0.20, 0), 0.07)
        shape.limb(f"hand.{side}", (0, -0.04, 0), (0, 0.13, 0), 0.07, 0.08)
        shape.limb(f"upperleg.{side}", (0, -0.05, 0), (0, thigh + 0.02, 0), 0.105)
        shape.limb(f"lowerleg.{side}", (0, -0.03, 0), (0, shin + 0.03, 0), 0.09)
        shape.foot(f"foot.{side}", f"toes.{side}", heel - 0.02, ball, 0.22, 0.095, 0.15)
    walk = body.Gait(seconds=1.067, stride=1.05, on_ground=0.60, lift=0.09, lean=4, arm_swing=30,
                     bounce=0.022, toe_off=42, heel=14)
    run = body.Gait(seconds=0.6, stride=1.9, on_ground=0.36, lift=0.17, lean=14, arm_swing=52,
                    elbow=88, bounce=0.035, toe_off=46, heel=4)
    folder = HERE / "brawler"
    at = (rig, "Rig_Medium")
    middle = ("hips", hips)
    write(folder / "Brawler.glb", *at, shape, (0.62, 0.36, 0.16), [], *middle)

    def idle(share):
        placed, turns = body.idling(share)
        for side, sign in (("l", 1), ("r", -1)):
            reach = (sign * 0.14 + placed[0], ankle, 0.0)
            low = (placed[0], top - 0.014 + placed[1] - 0.9215, placed[2])
            body.bend_leg(turns, low, side, reach, 0, 0, sign * 12)
        return low, turns

    def back_off(share):
        # Its own steps, shorter and flatter, from the last to the first.
        return body.going(body.Gait(seconds=1.2, stride=0.7, on_ground=0.62, lift=0.07, lean=-3,
                                    arm_swing=14, bounce=0.016, toe_off=20, heel=4), 1 - share)

    write(folder / "Rig_Medium_General.glb", *at, None, None, [
        ("Idle_A", 2.0, idle), ("Interact", 0.9, lambda share: body.falling(share)),
    ], *middle)
    write(folder / "Rig_Medium_MovementBasic.glb", *at, None, None, [
        ("Walking_A", walk.seconds, lambda share: body.going(walk, share)),
        ("Running_A", run.seconds, lambda share: body.going(run, share)),
        ("Walking_Backwards", 1.2, back_off),
        ("Jump_Start", 0.6, crouched(body, body.STOOD, 0.45)),
        ("Jump_Idle", 1.0, body.falling),
        ("Jump_Land", 0.6, dropped(body, body.STOOD, 0.2)),
    ], *middle)


def crouched(body, stood, leaves):
    """A jump that crouches first, as a pack's does, and leaves the ground at a share of it."""
    def pose(share):
        if share < leaves:
            low = 0.12 * body.THIGH / 0.42 * math.sin(math.pi * min(1, share / leaves * 1.15) ** 1.4)
            body.STOOD = stood
            return low_pose(body, stood, max(0.0, low))
        return body.leaping((share - leaves) / (1 - leaves))
    return pose


def dropped(body, stood, touches):
    """A landing that falls first."""
    def pose(share):
        if share < touches:
            return body.falling(0.5 * share)
        share = (share - touches) / (1 - touches)
        return low_pose(body, stood, 0.13 * body.THIGH / 0.42 * math.sin(math.pi * share**0.5) ** 2)
    return pose


def low_pose(body, stood, low):
    """Standing with the hips this much lower."""
    lean = 90 * low
    hips = (0, stood - low, -0.3 * low)
    turns = {"hips": turn(X, lean), "spine": turn(X, 1.4 * lean), "chest": turn(X, 2 + 1.6 * lean)}
    turns["neck"], turns["head"] = turn(X, lean), turn(X, 0)
    for side, sign in (("l", 1), ("r", -1)):
        out = abs(body.BONES[f"thigh_{side}"][1][0])
        body.bend_leg(turns, hips, side, (sign * out * 1.05, body.ANKLE, 0.0), 0, 0, sign * 9)
        turns[f"upperarm_{side}"] = times(turn(Z, sign * (9 + 120 * low)), turn(X, 220 * low))
        turns[f"forearm_{side}"] = times(turns[f"upperarm_{side}"], turn(X, -20 - 200 * low))
    return body.pose_of(turns, hips)


# Both hands on a rifle: the right one at its grip by the chest, the left one under its barrel.
AIM = {"left": (-0.17, -0.05, 0.41), "right": (-0.09, -0.11, 0.24),
       "left_elbow": (0.3, -1, -0.2), "right_elbow": (0.8, -0.8, -0.4),
       "left_hand": (10, 60), "right_hand": (0, 10), "lean": 4, "nod": 4}
# The left hand goes down for what it loads, and back up with it.
RELOAD = [(0.0, AIM), (0.3, {"left": (0.0, -0.40, 0.14), "nod": 18, "lean": 8}),
          (0.5, {}), (0.75, {"left": (-0.12, -0.16, 0.33)}), (1.0, AIM)]
# One hand on the belly.
WOUNDED = {"left": (-0.13, -0.40, 0.18), "left_elbow": (1, -0.4, -0.4), "lean": 14, "nod": 6,
           "low": 0.03}


def limping(body, gait):
    """A gait with a hand on the belly."""
    def pose(share):
        placed, turns = body.going(gait, share)
        body.arms_to(turns, {**body.REST, **WOUNDED})
        return placed, turns
    return pose


# ------------------------------------------------------------------------------ like Quaternius's
def mannequin():
    thigh, shin, ankle, ball, heel = 0.44, 0.43, 0.09, 0.14, -0.05
    top = thigh + shin + ankle
    body = anatomy("mannequin", thigh, shin, ankle, heel, ball, {
        "hips": (0, top + 0.005, 0), "spine": (0, 0.11, 0), "chest": (0, 0.20, 0),
        "neck": (0, 0.26, 0), "head": (0, 0.10, 0.01),
        "thigh_l": (0.095, 0, 0), "thigh_r": (-0.095, 0, 0),
        "forearm_l": (0, -0.28, 0), "forearm_r": (0, -0.28, 0),
        "hand_l": (0, -0.26, 0), "hand_r": (0, -0.26, 0),
    })
    body.STOOD = top - 0.006
    rig = Rig()
    hips = (0, top, 0)
    rig.bone("root", None, (0, 0, 0), STILL)
    rig.bone("pelvis", "root", hips, Y, Y, "hips")
    rig.bone("spine_01", "pelvis", add(hips, (0, 0.08, 0)), Y, Y, "spine")
    rig.bone("spine_02", "spine_01", add(hips, (0, 0.20, 0)), Y, Y, "chest")
    rig.bone("spine_03", "spine_02", add(hips, (0, 0.34, 0)), Y, Y, "chest")
    rig.bone("neck_01", "spine_03", add(hips, (0, 0.55, 0)), Y, Y, "neck")
    rig.bone("Head", "neck_01", add(hips, (0, 0.65, 0.01)), Y, Y, "head")
    rig.bone("Head_leaf", "Head", add(hips, (0, 0.85, 0.01)), Y)
    halfway = (math.cos(math.radians(48)), -math.sin(math.radians(48)))
    for side, sign in (("l", 1), ("r", -1)):
        neck = add(hips, (sign * 0.03, 0.50, 0))
        rig.bone(f"clavicle_{side}", "spine_03", neck, (sign, 0, 0), (sign, 0, 0), "chest")
        shoulder = (f"clavicle_{side}", add(neck, (sign * 0.15, 0, 0)))
        names = [f"upperarm_{side}", f"lowerarm_{side}", f"hand_{side}"]
        _, palm = arm(rig, side, shoulder, names, (0.28, 0.26, 0.09), halfway)
        way = (sign * halfway[0], halfway[1], 0)
        for finger, ahead in (("index", 0.03), ("middle", 0.01), ("ring", -0.01), ("pinky", -0.03)):
            above, place = f"hand_{side}", add(palm, (0, 0, ahead))
            for joint in ("01", "02", "03", "04_leaf"):
                rig.bone(f"{finger}_{joint}_{side}", above, place, way)
                above, place = f"{finger}_{joint}_{side}", add(place, scale(way, 0.025))
        above, place = f"hand_{side}", sub(palm, scale(way, 0.05))
        out = unit(add(way, (0, 0, 1.2)))
        for joint in ("01", "02", "03", "04_leaf"):
            place = add(place, scale(out, 0.025))
            rig.bone(f"thumb_{joint}_{side}", above, place, out)
            above = f"thumb_{joint}_{side}"
        place = (sign * 0.095, top, 0)
        rig.bone(f"thigh_{side}", "pelvis", place, (0, -1, 0), (0, -1, 0), f"thigh_{side}")
        place = sub(place, (0, thigh, 0))
        rig.bone(f"calf_{side}", f"thigh_{side}", place, (0, -1, 0), (0, -1, 0), f"shin_{side}")
        place = sub(place, (0, shin, 0))
        ahead = (0, 0.03 - ankle, ball)
        rig.bone(f"foot_{side}", f"calf_{side}", place, along(ahead, Y), None, f"foot_{side}")
        toes = add(place, ahead)
        rig.bone(f"ball_{side}", f"foot_{side}", toes, along(Z, Y), None, f"toe_{side}")
        rig.bone(f"ball_leaf_{side}", f"ball_{side}", add(toes, (0, 0, 0.08)), along(Z, Y))
    shape = Shape(rig)
    shape.limb("pelvis", (0, -0.09, 0), (0, 0.13, 0), 0.155, 0.11)
    shape.limb("spine_01", (0, -0.05, 0), (0, 0.18, 0), 0.135, 0.095)
    shape.limb("spine_02", (0, -0.05, 0), (0, 0.20, 0), 0.145, 0.10)
    shape.limb("spine_03", (0, -0.06, 0), (0, 0.24, 0), 0.165, 0.11)
    shape.limb("neck_01", (0, -0.04, 0), (0, 0.12, 0), 0.05)
    shape.limb("Head", (0, -0.02, 0.01), (0, 0.24, 0.01), 0.085, 0.105, around=12, rows=8)
    shape.limb("Head", (0, 0.09, 0.10), (0, 0.09, 0.135), 0.014)
    for side in "lr":
        shape.limb(f"upperarm_{side}", (0, -0.04, 0), (0, 0.30, 0), 0.048)
        shape.limb(f"lowerarm_{side}", (0, -0.02, 0), (0, 0.27, 0), 0.04)
        shape.limb(f"hand_{side}", (0, -0.01, 0), (0, 0.10, 0), 0.022, 0.045)
        for finger in ("index", "middle", "ring", "pinky", "thumb"):
            shape.limb(f"{finger}_01_{side}", (0, 0, 0), (0, 0.075, 0), 0.009, around=6, rows=2)
        shape.limb(f"thigh_{side}", (0, -0.05, 0), (0, thigh + 0.02, 0), 0.075)
        shape.limb(f"calf_{side}", (0, -0.03, 0), (0, shin + 0.02, 0), 0.055)
        shape.foot(f"foot_{side}", f"ball_{side}", heel - 0.02, ball, 0.225, 0.05, 0.11)
    walk = body.Gait(seconds=1.1, stride=1.5, on_ground=0.62, lift=0.085, lean=2, arm_swing=22,
                     bounce=0.028, toe_off=50, heel=20)
    jog = body.Gait(seconds=0.72, stride=2.45, on_ground=0.38, lift=0.24, lean=7, arm_swing=36,
                    elbow=80, bounce=0.04, toe_off=50, heel=10)
    sprint = body.Gait(seconds=0.53, stride=3.6, on_ground=0.27, lift=0.36, lean=16, arm_swing=58,
                       elbow=92, bounce=0.045, toe_off=48, heel=2)

    def captured(gait, off, floor, seed):
        """A gait as a person walked it: the feet creep and tremble by millimetres, one leg is not
        the other's mirror, and the floor of the take is not where the file's is."""
        whole = body.foot_at

        def foot(gait, at):
            z, y, pitch, toe = whole(gait, at)
            on = gait.on_ground
            late = 0.0 if at < on else 1.0
            z += off * (wave(1.3 * at + seed) + 0.4 * wave(5 * at + 2 * seed))
            y += 0.004 * (1 - late) * (0.5 + 0.5 * wave(3 * at + seed))
            return z, y, pitch + 1.5 * wave(4 * at + seed), toe

        def pose(share):
            body.foot_at = foot
            # A take is a loop only because somebody made it one.
            placed, turns = body.going(gait, share)
            body.foot_at = whole
            tremble = 0.002 * wave(7 * share + seed)
            return (placed[0] + tremble, placed[1] + floor, placed[2] + 0.006 * wave(2 * share)), turns
        return pose

    def idle(share):
        placed, turns = body.idling(share)
        low = (placed[0], top - 0.010 + placed[1] - 0.9215, placed[2])
        for side, sign in (("l", 1), ("r", -1)):
            reach = (sign * 0.12, ankle + 0.001 * wave(share), 0.03 * sign)
            body.bend_leg(turns, low, side, reach, 0, 0, sign * 11)
        return low, turns

    write(HERE / "mannequin.glb", rig, "Armature", shape, (0.55, 0.57, 0.62), [
        ("Idle_Loop", 2.5, idle),
        ("Walk_Loop", walk.seconds, captured(walk, 0.006, 0.012, 0.2)),
        ("Jog_Fwd_Loop", jog.seconds, captured(jog, 0.008, 0.008, 0.45)),
        ("Sprint_Loop", sprint.seconds, captured(sprint, 0.008, 0.008, 0.7)),
        ("Jump_Start", 0.7, crouched(body, body.STOOD, 0.4)),
        ("Jump_Loop", 1.2, body.falling),
        ("Jump_Land", 0.7, dropped(body, body.STOOD, 0.15)),
        ("Dance_Loop", 1.0, lambda share: body.falling(2 * share)),
        ("Crouch_Idle_Loop", 2.0, body.doing(body.CROUCHED, breath=1)),
        ("Crouch_Fwd_Loop", 1.1, lambda share: body.going(body.CROUCH, share)),
        ("Wounded_Idle", 2.0, body.doing([(0.0, WOUNDED)], breath=1)),
        ("Wounded_Walk", 1.3, limping(body, body.Gait(
            seconds=1.3, stride=0.9, on_ground=0.68, lift=0.06, lean=14, arm_swing=8,
            bounce=0.03, toe_off=30, heel=8))),
        ("Rifle_Aim", 0.1, body.doing([(0.0, AIM)])),
        ("Rifle_Reload", 1.6, body.doing(RELOAD)),
    ], "pelvis", hips)


# ---------------------------------------------------------------------------------- like Mixamo's
def reacher():
    thigh, shin, ankle, ball, heel = 0.36, 0.34, 0.085, 0.13, -0.06
    top = thigh + shin + ankle
    upper, fore = 0.36, 0.34
    body = anatomy("reacher", thigh, shin, ankle, heel, ball, {
        "hips": (0, top + 0.005, 0), "spine": (0, 0.10, 0), "chest": (0, 0.22, 0),
        "neck": (0, 0.25, 0), "head": (0, 0.09, 0.01),
        "thigh_l": (0.10, 0, 0), "thigh_r": (-0.10, 0, 0),
        "forearm_l": (0, -upper, 0), "forearm_r": (0, -upper, 0),
        "hand_l": (0, -fore, 0), "hand_r": (0, -fore, 0),
    })
    body.STOOD = top - 0.006
    rig = Rig()
    hips = (0, top, 0)

    def bone(name, parent, place, way, stands=None, moves=None):
        rig.bone(f"mixamorig:{name}", parent and f"mixamorig:{parent}", place, way, stands, moves)

    bone("Hips", None, hips, Y, Y, "hips")
    bone("Spine", "Hips", add(hips, (0, 0.10, 0)), Y, Y, "spine")
    bone("Spine1", "Spine", add(hips, (0, 0.21, 0)), Y, Y, "chest")
    bone("Spine2", "Spine1", add(hips, (0, 0.32, 0)), Y, Y, "chest")
    bone("Neck", "Spine2", add(hips, (0, 0.55, 0)), Y, Y, "neck")
    bone("Head", "Neck", add(hips, (0, 0.64, 0.01)), Y, Y, "head")
    bone("HeadTop_End", "Head", add(hips, (0, 0.85, 0.01)), Y)
    for long, side, sign in (("Left", "l", 1), ("Right", "r", -1)):
        neck = add(hips, (sign * 0.04, 0.50, 0))
        bone(f"{long}Shoulder", "Spine2", neck, (sign, 0, 0), (sign, 0, 0), "chest")
        shoulder = (f"mixamorig:{long}Shoulder", add(neck, (sign * 0.14, 0, 0)))
        names = [f"mixamorig:{long}{part}" for part in ("Arm", "ForeArm", "Hand")]
        _, palm = arm(rig, side, shoulder, names, (upper, fore, 0.10), (1, 0))
        bone(f"{long}HandIndex1", f"{long}Hand", palm, (sign, 0, 0))
        bone(f"{long}HandThumb1", f"{long}Hand", add(palm, (-sign * 0.06, 0, 0.03)), (sign, 0, 1))
        place = (sign * 0.10, top, 0)
        bone(f"{long}UpLeg", "Hips", place, (0, -1, 0), (0, -1, 0), f"thigh_{side}")
        place = sub(place, (0, thigh, 0))
        bone(f"{long}Leg", f"{long}UpLeg", place, (0, -1, 0), (0, -1, 0), f"shin_{side}")
        place = sub(place, (0, shin, 0))
        ahead = (0, 0.03 - ankle, ball)
        bone(f"{long}Foot", f"{long}Leg", place, along(ahead, Y), None, f"foot_{side}")
        toes = add(place, ahead)
        bone(f"{long}ToeBase", f"{long}Foot", toes, along(Z, Y), None, f"toe_{side}")
        bone(f"{long}Toe_End", f"{long}ToeBase", add(toes, (0, 0, 0.08)), along(Z, Y))
    shape = Shape(rig)
    own = "mixamorig:"
    shape.limb(f"{own}Hips", (0, -0.09, 0), (0, 0.13, 0), 0.15, 0.11)
    shape.limb(f"{own}Spine", (0, -0.05, 0), (0, 0.17, 0), 0.13, 0.10)
    shape.limb(f"{own}Spine1", (0, -0.05, 0), (0, 0.18, 0), 0.15, 0.11)
    shape.limb(f"{own}Spine2", (0, -0.06, 0), (0, 0.24, 0), 0.18, 0.12)
    shape.limb(f"{own}Neck", (0, -0.04, 0), (0, 0.12, 0), 0.05)
    shape.limb(f"{own}Head", (0, -0.02, 0.01), (0, 0.23, 0.01), 0.09, 0.105, around=12, rows=8)
    shape.limb(f"{own}Head", (0, 0.09, 0.10), (0, 0.09, 0.135), 0.014)
    for long in ("Left", "Right"):
        shape.limb(f"{own}{long}Arm", (0, -0.04, 0), (0, upper + 0.02, 0), 0.05)
        shape.limb(f"{own}{long}ForeArm", (0, -0.02, 0), (0, fore + 0.01, 0), 0.042)
        shape.limb(f"{own}{long}Hand", (0, -0.01, 0), (0, 0.17, 0), 0.025, 0.05)
        shape.limb(f"{own}{long}UpLeg", (0, -0.05, 0), (0, thigh + 0.02, 0), 0.08)
        shape.limb(f"{own}{long}Leg", (0, -0.03, 0), (0, shin + 0.02, 0), 0.06)
        shape.foot(f"{own}{long}Foot", f"{own}{long}ToeBase", heel - 0.02, ball, 0.215, 0.05, 0.10)
    walk = body.Gait(seconds=1.05, stride=1.25, on_ground=0.62, lift=0.09, lean=5, arm_swing=24,
                     bounce=0.024, toe_off=46, heel=16)
    run = body.Gait(seconds=0.66, stride=2.2, on_ground=0.37, lift=0.2, lean=12, arm_swing=40,
                    elbow=80, bounce=0.036, toe_off=46, heel=6)

    def idle(share):
        placed, turns = body.idling(share)
        low = (placed[0], top - 0.010 + placed[1] - 0.9215, placed[2])
        for side, sign in (("l", 1), ("r", -1)):
            body.bend_leg(turns, low, side, (sign * 0.12, ankle, 0.0), 0, 0, sign * 10)
        return low, turns

    write(HERE / "reacher.glb", rig, "Armature", shape, (0.32, 0.48, 0.40), [
        ("Idle", 2.4, idle),
        ("Walking", walk.seconds, lambda share: body.going(walk, share)),
        ("Running", run.seconds, lambda share: body.going(run, share)),
        ("Waving", 1.7, body.doing(body.WAVE)),
        ("Holding", 0.1, body.doing(body.CARRY)),
    ], f"{own}Hips", hips)


if __name__ == "__main__":
    brawler()
    mannequin()
    reacher()
    (HERE / "brawler/Brawler.figure.ron").write_text(
        'Figure(motion: ["Rig_Medium_General.glb", "Rig_Medium_MovementBasic.glb"], '
        'clips: ["Interact"])\n')
