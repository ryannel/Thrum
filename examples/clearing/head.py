"""The clearing's small animated head, written as glTF (ANIMATION WP14).

An egg with two eyeballs, drawn from formulas: no scan, portrait or likeness. It is laid out the
way an exporter lays out a face, to cover what a real one brings: the joints are authored in
centimetres under a scaled and turned rig node, the skin lists them out of order, the blinks are
sparse accessors, and the eyeballs are a second primitive that no target moves.

The jaw and eyes are joints. `extras.targetNames` names the shapes and `extras.correctives` says
which weights drive `smileJawOpen`. `eval_head.py` works out where the vertices should be.
"""
import base64
import json
import math
import struct
from pathlib import Path

ROOT = Path(__file__).parent
SHAPES = ["eyeBlinkLeft", "eyeBlinkRight", "smile", "jawOpen", "smileJawOpen"]
FLOAT, U8, U16 = 5126, 5121, 5123
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
CODE = {FLOAT: "f", U8: "B", U16: "H"}
# The rig node: where the head stands, turned a little and in centimetres.
RIG = {"translation": [0.1, 1.5, -0.05], "yaw": 0.2, "scale": 0.01}
# Joint places in the head's own space, in centimetres.
HEAD, JAW, EYE = (0, 0, 0), (0, -2, 1), (3.2, 2.5, 7)


def turn(axis, angle):
    s = math.sin(angle / 2)
    return [axis[0] * s, axis[1] * s, axis[2] * s, math.cos(angle / 2)]


def smooth(a, b, x):
    t = max(0.0, min(1.0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def bump(p, centre, radius):
    d = math.dist(p, centre) / radius
    return (1 - d * d) ** 2 if d < 1 else 0.0


def to_world(p):
    """From the head's own centimetres to the metres the vertices are written in."""
    c, s = math.cos(RIG["yaw"]), math.sin(RIG["yaw"])
    x, y, z = (v * RIG["scale"] for v in p)
    t = RIG["translation"]
    return [c * x + s * z + t[0], y + t[1], c * z - s * x + t[2]]


def direction(p):
    """As `to_world` for an offset or a normal, without the move or the scale."""
    c, s = math.cos(RIG["yaw"]), math.sin(RIG["yaw"])
    return [c * p[0] + s * p[2], p[1], c * p[2] - s * p[0]]


def ball(centre, radii, rings, sides):
    points, normals, triangles = [], [], []
    for ring in range(rings + 1):
        for side in range(sides):
            a, b = math.pi * ring / rings, 2 * math.pi * side / sides
            unit = (math.sin(a) * math.sin(b), math.cos(a), math.sin(a) * math.cos(b))
            points.append([c + r * u for c, r, u in zip(centre, radii, unit)])
            n = [u / r for r, u in zip(radii, unit)]
            length = math.hypot(*n)
            normals.append([v / length for v in n])
            if ring < rings:
                here, along = ring * sides + side, ring * sides + (side + 1) % sides
                triangles += [here, here + sides, along, along, here + sides, along + sides]
    return points, normals, triangles


def shape_offset(name, p):
    """How far, in centimetres, a shape moves the egg's surface point `p`."""
    x, y, z = p
    if name.startswith("eyeBlink"):
        side = 1 if name.endswith("Left") else -1
        return [0, -1.8 * bump(p, (side * 3.2, 4, 8), 3.5), 0.3 * bump(p, (side * 3.2, 4, 8), 3.5)]
    corner = bump(p, (math.copysign(3, x), -4, 8), 4.5)
    if name == "smile":
        return [math.copysign(1.1, x) * corner, 0.9 * corner, -0.4 * corner]
    if name == "jawOpen":
        lip = bump(p, (0, -6, 8), 5)
        return [0, -1.6 * lip, -0.5 * lip]
    return [math.copysign(0.5, x) * -corner, -0.6 * corner, 0.3 * corner]


class Buffer:
    def __init__(self):
        self.data, self.views, self.accessors = bytearray(), [], []

    def view(self, values, kind):
        self.data += b"\0" * (-len(self.data) % 4)
        start = len(self.data)
        self.data += struct.pack(f"<{len(values)}{CODE[kind]}", *values)
        self.views.append({"buffer": 0, "byteOffset": start, "byteLength": len(self.data) - start})
        return len(self.views) - 1

    def add(self, values, shape, kind=FLOAT, bounds=False):
        """An accessor over rows, or over plain numbers for a scalar."""
        rows = [v if isinstance(v, (list, tuple)) else [v] for v in values]
        accessor = {"bufferView": self.view([v for row in rows for v in row], kind),
                    "componentType": kind, "count": len(rows), "type": shape}
        if bounds:
            packed = [[struct.unpack("<f", struct.pack("<f", v))[0] for v in row] for row in rows]
            accessor["min"] = [min(c) for c in zip(*packed)]
            accessor["max"] = [max(c) for c in zip(*packed)]
        self.accessors.append(accessor)
        return len(self.accessors) - 1

    def sparse(self, rows):
        moved = [i for i, row in enumerate(rows) if any(row)]
        lo, hi = ([f(c) for c in zip(*rows)] for f in (min, max))
        self.accessors.append({"componentType": FLOAT, "count": len(rows), "type": "VEC3",
            "min": lo, "max": hi, "sparse": {"count": len(moved),
            "indices": {"bufferView": self.view(moved, U16), "componentType": U16},
            "values": {"bufferView": self.view([v for i in moved for v in rows[i]], FLOAT)}}})
        return len(self.accessors) - 1


def head():
    buffer = Buffer()
    # The skin's joint list, out of parent-first order on purpose.
    slots = ["eyeLeft", "jaw", "head", "eyeRight"]
    places = {"head": HEAD, "jaw": JAW, "eyeLeft": EYE, "eyeRight": (-EYE[0], EYE[1], EYE[2])}

    egg, normals, triangles = ball((0, 0, 0), (7.5, 11, 9), 12, 16)
    influences = []
    for x, y, z in egg:
        jaw = smooth(-2, -6, y) * smooth(-3, 3, z)
        influences.append([1 - jaw, jaw, 0, 0])
    targets = []
    for name in SHAPES:
        rows = [direction([v * RIG["scale"] for v in shape_offset(name, p)]) for p in egg]
        bend = [[v * 20 for v in row] for row in rows]
        blink = name.startswith("eyeBlink")
        targets.append({"POSITION": buffer.sparse(rows) if blink else buffer.add(rows, "VEC3", bounds=True),
                        "NORMAL": buffer.sparse(bend) if blink else buffer.add(bend, "VEC3")})
    skull = {"attributes": {
        "POSITION": buffer.add([to_world(p) for p in egg], "VEC3", bounds=True),
        "NORMAL": buffer.add([direction(n) for n in normals], "VEC3"),
        "JOINTS_0": buffer.add([[slots.index("head"), slots.index("jaw"), 0, 0]] * len(egg), "VEC4", U8),
        "WEIGHTS_0": buffer.add(influences, "VEC4")},
        "indices": buffer.add(triangles, "SCALAR", U16), "targets": targets}

    eyes, eye_normals, eye_triangles, eye_slots = [], [], [], []
    for joint in ("eyeLeft", "eyeRight"):
        points, unit, corners = ball(places[joint], (1.6, 1.6, 1.6), 5, 8)
        eye_triangles += [i + len(eyes) for i in corners]
        eyes += points
        eye_normals += unit
        eye_slots += [[slots.index(joint), 0, 0, 0]] * len(points)
    still = buffer.add([[0, 0, 0]] * len(eyes), "VEC3", bounds=True)
    eyeballs = {"attributes": {
        "POSITION": buffer.add([to_world(p) for p in eyes], "VEC3", bounds=True),
        "NORMAL": buffer.add([direction(n) for n in eye_normals], "VEC3"),
        "JOINTS_0": buffer.add(eye_slots, "VEC4", U8),
        "WEIGHTS_0": buffer.add([[1, 0, 0, 0]] * len(eyes), "VEC4")},
        "indices": buffer.add(eye_triangles, "SCALAR", U16),
        "targets": [{"POSITION": still, "NORMAL": still} for _ in SHAPES]}

    # Column-major inverse of rig node times joint place: both joints and rig rest unturned but
    # for the rig's own yaw.
    c, s, k = math.cos(RIG["yaw"]), math.sin(RIG["yaw"]), 1 / RIG["scale"]
    binds = []
    for joint in slots:
        x, y, z = to_world(places[joint])
        binds.append([k * c, 0, k * s, 0, 0, k, 0, 0, -k * s, 0, k * c, 0,
                      k * (s * z - c * x), -k * y, -k * (s * x + c * z), 1])

    nodes = [
        {"name": "rig", "children": [1], "translation": RIG["translation"],
         "rotation": turn((0, 1, 0), RIG["yaw"]), "scale": [RIG["scale"]] * 3},
        {"name": "head", "children": [2, 3, 4], "translation": places["head"]},
        {"name": "jaw", "translation": places["jaw"]},
        {"name": "eyeLeft", "translation": places["eyeLeft"]},
        {"name": "eyeRight", "translation": places["eyeRight"]},
        # glTF gives a skinned mesh's own node no say in where it is drawn.
        {"name": "face", "mesh": 0, "skin": 0, "translation": [5, 5, 5]},
    ]
    named = {node["name"]: i for i, node in enumerate(nodes)}

    deg = math.radians
    turns = [(0, 0, 0), (0.6, 35, -6), (1.4, -25, 8), (2, 0, 0)]
    head_turn = []
    for _, yaw, pitch in turns:
        (_, ys, _, yc), (xs, _, _, xc) = turn((0, 1, 0), deg(yaw)), turn((1, 0, 0), deg(pitch))
        head_turn.append([yc * xs, ys * xc, -ys * xs, yc * xc])
    # Rows are left blink, right blink, smile and open jaw. The corrective's column is baked, as
    # an exporter bakes it.
    acting = [(0, 0, 0, 0, 0), (0.5, 0.2, 0.2, 0.6, 0.1), (0.8, 1, 1, 0.8, 0.5),
              (1.3, 0, 0.1, 0.4, 0.9), (2, 0, 0, 0, 0)]
    tracks = [
        ("head", "rotation", "LINEAR", [t[0] for t in turns], head_turn, "VEC4"),
        ("head", "translation", "LINEAR", [0, 1, 2], [[0, 0, 0], [0.8, 0.5, 0], [0, 0, 0]], "VEC3"),
        ("jaw", "rotation", "LINEAR", [0.3, 1, 1.8],
         [turn((1, 0, 0), deg(a)) for a in (0, 14, 0)], "VEC4"),
        ("eyeLeft", "rotation", "STEP", [0, 0.4, 1.1],
         [turn((0, 1, 0), deg(a)) for a in (0, 20, -15)], "VEC4"),
        ("eyeRight", "rotation", "STEP", [0, 0.4, 1.1],
         [turn((0, 1, 0), deg(a)) for a in (0, 20, -15)], "VEC4"),
        ("face", "weights", "LINEAR", [row[0] for row in acting],
         [w for _, *row in acting for w in (*row, row[2] * row[3])], "SCALAR"),
    ]
    samplers, channels = [], []
    for joint, path, interpolation, times, values, shape in tracks:
        channels.append({"sampler": len(samplers), "target": {"node": named[joint], "path": path}})
        samplers.append({"input": buffer.add(times, "SCALAR", bounds=True),
                         "output": buffer.add(values, shape), "interpolation": interpolation})

    bind = buffer.add(binds, "MAT4")
    uri = "data:application/octet-stream;base64," + base64.b64encode(buffer.data).decode()
    return {
        "asset": {"version": "2.0", "generator": "Thrum examples/clearing/head.py"},
        "scene": 0, "scenes": [{"nodes": [0, 5]}], "nodes": nodes,
        "meshes": [{"name": "face", "primitives": [skull, eyeballs], "weights": [0] * len(SHAPES),
                    "extras": {"targetNames": SHAPES, "correctives": [
                        {"shape": "smileJawOpen", "drivers": ["smile", "jawOpen"]}]}}],
        "skins": [{"joints": [named[j] for j in slots], "skeleton": 1,
                   "inverseBindMatrices": bind}],
        "animations": [{"name": "turn", "channels": channels, "samplers": samplers}],
        "accessors": buffer.accessors, "bufferViews": buffer.views,
        "buffers": [{"byteLength": len(buffer.data), "uri": uri}],
    }


def write(root=ROOT):
    text = json.dumps(head(), separators=(",", ":"))
    (root / "head.face.gltf").write_text(text + "\n")


if __name__ == "__main__":
    write()
