"""Twenty small glTF props that the models proof writes for itself, half of them moving.

Each is one `.glb`: rounds and boxes with their own materials and images, moved by nodes or bent by
a skin. Nothing here is read from outside the repository.
"""
import json
import math
from pathlib import Path
import struct
import zlib


def png(size, texel):
    """An RGBA image of `texel(x, y)`."""
    rows = b"".join(b"\0" + b"".join(bytes(texel(x, y)) for x in range(size)) for y in range(size))

    def chunk(kind, body):
        return (struct.pack(">I", len(body)) + kind + body
                + struct.pack(">I", zlib.crc32(kind + body)))
    head = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def stripes(a, b, width=4, size=32):
    return png(size, lambda x, y: (*(a if (y // width) % 2 else b), 255))


def checks(a, b, width=8, size=32):
    return png(size, lambda x, y: (*(a if (x // width + y // width) % 2 else b), 255))


def leaf(colour, size=32):
    """A round leaf, cut out of its card."""
    middle = size / 2 - 0.5
    return png(size, lambda x, y: (*colour, 255 if math.hypot(x - middle, y - middle) < size * 0.45 else 0))


def studs(size=32):
    """A normal map of round studs, eight texels apart."""
    def texel(x, y):
        dx, dy = (x % 8) - 3.5, (y % 8) - 3.5
        lean = (dx / 4, -dy / 4) if math.hypot(dx, dy) < 3.5 else (0, 0)
        up = math.sqrt(max(0.05, 1 - lean[0] ** 2 - lean[1] ** 2))
        return (*(int(128 + 127 * axis) for axis in (*lean, up)), 255)
    return png(size, texel)


def box(centre, half):
    corners = []
    for axis in range(3):
        for side in (1, -1):
            normal = [0.0] * 3
            normal[axis] = float(side)
            right = [0.0] * 3
            up = [0.0] * 3
            right[(axis + 1) % 3 if axis != 1 else 0] = 1.0
            up[(axis + 2) % 3 if axis != 1 else 2] = 1.0
            turn = sum(normal[i] * (right[(i + 1) % 3] * up[(i + 2) % 3] - right[(i + 2) % 3] * up[(i + 1) % 3])
                       for i in range(3))
            if turn < 0:
                right = [-r for r in right]
            for u, v in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                at = [centre[i] + half[i] * (normal[i] + right[i] * u + up[i] * v) for i in range(3)]
                corners.append((at, normal, ((u + 1) / 2, (1 - v) / 2)))
    faces = [i for face in range(6) for i in (face * 4 + k for k in (0, 1, 2, 0, 2, 3))]
    return corners, faces


def lathe(profile, sides=20, centre=(0, 0, 0)):
    """Turn (radius, height) pairs, from the bottom up, about the upright axis."""
    corners, faces = [], []
    for (r0, y0), (r1, y1) in zip(profile, profile[1:]):
        length = math.hypot(r1 - r0, y1 - y0) or 1.0
        out, up = (y1 - y0) / length, (r0 - r1) / length
        base = len(corners)
        for k in range(sides + 1):
            turn = 2 * math.pi * k / sides
            x, z = math.cos(turn), -math.sin(turn)
            for radius, height, v in ((r0, y0, 1.0), (r1, y1, 0.0)):
                corners.append(([centre[0] + x * radius, centre[1] + height, centre[2] + z * radius],
                                [x * out, up, z * out], (3 * k / sides, v)))
        for k in range(sides):
            a = base + 2 * k
            faces += [a, a + 2, a + 3, a, a + 3, a + 1]
    return corners, faces


def ball(radius, centre=(0, 0, 0)):
    rings = [(radius * math.cos(a), radius * math.sin(a))
             for a in (math.pi * (k / 8 - 0.5) for k in range(9))]
    return lathe(rings, 20, centre)


class Glb:
    def __init__(self):
        self.bytes = bytearray()
        self.doc = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": []}], "nodes": [],
                    "meshes": [], "materials": [], "buffers": [{}], "bufferViews": [], "accessors": []}

    def view(self, data):
        self.bytes += b"\0" * (-len(self.bytes) % 4)
        self.doc["bufferViews"].append({"buffer": 0, "byteOffset": len(self.bytes), "byteLength": len(data)})
        self.bytes += data
        return len(self.doc["bufferViews"]) - 1

    def accessor(self, rows, kind, component=5126, bounds=False):
        flat = [value for row in rows for value in (row if isinstance(row, (list, tuple)) else (row,))]
        code = {5126: "f", 5125: "I", 5121: "B"}[component]
        entry = {"bufferView": self.view(struct.pack(f"<{len(flat)}{code}", *flat)),
                 "componentType": component, "count": len(rows), "type": kind}
        if bounds:
            pack = lambda value: struct.unpack("<f", struct.pack("<f", value))[0]
            columns = list(zip(*rows)) if isinstance(rows[0], (list, tuple)) else [rows]
            entry["min"] = [pack(min(column)) for column in columns]
            entry["max"] = [pack(max(column)) for column in columns]
        self.doc["accessors"].append(entry)
        return len(self.doc["accessors"]) - 1

    def image(self, data):
        self.doc.setdefault("images", []).append({"bufferView": self.view(data), "mimeType": "image/png"})
        self.doc.setdefault("textures", []).append({"source": len(self.doc["images"]) - 1})
        return {"index": len(self.doc["textures"]) - 1}

    def material(self, colour=(1, 1, 1), rough=0.8, metal=0.0, image=None, **more):
        surface = {"baseColorFactor": [*colour, 1.0], "roughnessFactor": rough, "metallicFactor": metal}
        if image:
            surface["baseColorTexture"] = self.image(image)
        self.doc["materials"].append({"pbrMetallicRoughness": surface, **more})
        return len(self.doc["materials"]) - 1

    def node(self, name, parts=(), parent=None, at=(0, 0, 0), bones=None):
        """A node wearing `parts`, each a shape and its material. `bones` weighs a vertex's joints."""
        node = {"name": name, "translation": list(at)}
        index = len(self.doc["nodes"])
        if parts:
            primitives = []
            for (corners, faces), material in parts:
                attributes = {"POSITION": self.accessor([c[0] for c in corners], "VEC3", bounds=True),
                              "NORMAL": self.accessor([c[1] for c in corners], "VEC3"),
                              "TEXCOORD_0": self.accessor([c[2] for c in corners], "VEC2")}
                if bones:
                    weighed = [bones(c[0]) for c in corners]
                    attributes["JOINTS_0"] = self.accessor([joints for joints, _ in weighed], "VEC4", 5121)
                    attributes["WEIGHTS_0"] = self.accessor([weights for _, weights in weighed], "VEC4")
                primitives.append({"attributes": attributes, "material": material,
                                   "indices": self.accessor(faces, "SCALAR", 5125)})
            self.doc["meshes"].append({"primitives": primitives})
            node["mesh"] = len(self.doc["meshes"]) - 1
        self.doc["nodes"].append(node)
        if parent is None:
            self.doc["scenes"][0]["nodes"].append(index)
        else:
            self.doc["nodes"][parent].setdefault("children", []).append(index)
        return index

    def skin(self, node, joints, places):
        """Bend `node` by `joints`, which rest at `places` with no turn."""
        inverse = [[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -x, -y, -z, 1] for x, y, z in places]
        self.doc.setdefault("skins", []).append(
            {"joints": joints, "inverseBindMatrices": self.accessor([list(map(float, m)) for m in inverse], "MAT4")})
        self.doc["nodes"][node]["skin"] = len(self.doc["skins"]) - 1

    def animate(self, clip, node, path, times, values, interpolation="LINEAR"):
        animations = self.doc.setdefault("animations", [])
        entry = next((a for a in animations if a["name"] == clip), None)
        if entry is None:
            entry = {"name": clip, "samplers": [], "channels": []}
            animations.append(entry)
        entry["samplers"].append({"input": self.accessor([float(t) for t in times], "SCALAR", bounds=True),
                                  "output": self.accessor(values, "VEC4" if path == "rotation" else "VEC3"),
                                  "interpolation": interpolation})
        entry["channels"].append({"sampler": len(entry["samplers"]) - 1, "target": {"node": node, "path": path}})

    def write(self, path):
        self.bytes += b"\0" * (-len(self.bytes) % 4)
        self.doc["buffers"][0]["byteLength"] = len(self.bytes)
        doc = {key: value for key, value in self.doc.items() if value != []}
        text = json.dumps(doc, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        whole = 12 + 8 + len(text) + 8 + len(self.bytes)
        path = Path(path)
        path.parent.mkdir(parents=True, exist_ok=True)
        # A rename puts the whole file there at once, as an exporter does.
        fresh = path.with_suffix(".part")
        fresh.write_bytes(struct.pack("<4sII", b"glTF", 2, whole)
                          + struct.pack("<I4s", len(text), b"JSON") + text
                          + struct.pack("<I4s", len(self.bytes), b"BIN\0") + self.bytes)
        fresh.replace(path)


def about(axis, turns):
    half = math.pi * turns
    return [math.sin(half) * a for a in axis] + [math.cos(half)]


ROUND = [0, 0.25, 0.5, 0.75, 1.0]
WOOD, DARK = (150, 100, 55), (105, 65, 35)


def crate(paint=(WOOD, DARK), height=1.0):
    """The box the proof edits: its paint, then its height."""
    g = Glb()
    boards = g.material(image=stripes(*paint), rough=0.7)
    iron = g.material((0.35, 0.36, 0.4), 0.4, 1.0, normalTexture=g.image(studs()))
    half = height / 2
    g.node("crate", [(box((0, half, 0), (0.48, half - 0.02, 0.48)), boards),
                     (box((0, 0.08, 0), (0.5, 0.08, 0.5)), iron),
                     (box((0, height - 0.08, 0), (0.5, 0.08, 0.5)), iron)])
    return g


def barrel():
    g = Glb()
    staves = g.material(image=stripes((170, 60, 40), (120, 35, 25), 8), rough=0.6)
    g.node("barrel", [(lathe([(0, 0), (0.38, 0), (0.46, 0.3), (0.46, 0.8), (0.38, 1.1), (0, 1.1)]), staves)])
    return g


def lamp():
    g = Glb()
    iron, glass = g.material((0.05, 0.06, 0.07), 0.5, 1.0), g.material((0.9, 0.8, 0.5), emissiveFactor=[1, 0.75, 0.35])
    g.node("lamp", [(lathe([(0, 0), (0.2, 0), (0.2, 0.1), (0.05, 0.15), (0.05, 1.5), (0, 1.5)]), iron),
                    (ball(0.18, (0, 1.65, 0)), glass)])
    return g


def cone():
    g = Glb()
    paint, rubber = g.material(image=stripes((235, 95, 20), (240, 240, 235), 8)), g.material((0.03, 0.03, 0.03))
    g.node("cone", [(lathe([(0.32, 0.06), (0.05, 1.0), (0, 1.0)]), paint), (box((0, 0.03, 0), (0.4, 0.03, 0.4)), rubber)])
    return g


def vase():
    g = Glb()
    glaze = g.material((0.05, 0.25, 0.6), 0.12)
    g.node("vase", [(lathe([(0, 0), (0.2, 0), (0.42, 0.45), (0.15, 0.95), (0.25, 1.1), (0.2, 1.1), (0.1, 0.95)]), glaze)])
    return g


def cup():
    g = Glb()
    # Something that Thrum does not draw, for the tool to name.
    gold = g.material((1.0, 0.71, 0.29), 0.2, 1.0, extensions={"KHR_materials_clearcoat": {"clearcoatFactor": 1}})
    g.doc["extensionsUsed"] = ["KHR_materials_clearcoat"]
    g.node("cup", [(lathe([(0, 0), (0.3, 0), (0.28, 0.08), (0.06, 0.2), (0.06, 0.45), (0.4, 0.75), (0.42, 1.2), (0.36, 1.2),
                           (0.3, 0.75), (0, 0.6)]), gold)])
    return g


def shrub():
    g = Glb()
    card = g.material(image=leaf((70, 150, 50)), alphaMode="MASK", alphaCutoff=0.5, doubleSided=True)
    trunk = g.material((0.2, 0.12, 0.06))
    cards = [(box((0.25 * math.cos(k), 0.7 + 0.12 * (k % 3), 0.25 * math.sin(k)),
                  (0.35, 0.35, 0.002) if k % 2 else (0.002, 0.35, 0.35)), card) for k in range(7)]
    g.node("shrub", [*cards, (lathe([(0.06, 0), (0.04, 0.6), (0, 0.6)]), trunk)])
    return g


def pillar():
    g = Glb()
    stone = g.material(image=checks((200, 196, 185), (180, 176, 165)), rough=0.9)
    g.node("pillar", [(lathe([(0, 0), (0.4, 0), (0.4, 0.15), (0.28, 0.2), (0.25, 1.4), (0.4, 1.5), (0.4, 1.65), (0, 1.65)]), stone)])
    return g


def bench():
    g = Glb()
    wood = g.material(image=stripes(WOOD, DARK, 2), rough=0.7)
    g.node("bench", [(box((0, 0.45, 0), (0.8, 0.05, 0.25)), wood), (box((-0.6, 0.2, 0), (0.06, 0.2, 0.2)), wood),
                     (box((0.6, 0.2, 0), (0.06, 0.2, 0.2)), wood), (box((0, 0.8, -0.24), (0.8, 0.15, 0.03)), wood)])
    return g


def snowman():
    g = Glb()
    snow, nose, coal = g.material((0.9, 0.92, 0.95), 0.95), g.material((0.9, 0.3, 0.03)), g.material((0.02, 0.02, 0.02))
    g.node("snowman", [(ball(0.45, (0, 0.4, 0)), snow), (ball(0.3, (0, 1.02, 0)), snow), (ball(0.2, (0, 1.45, 0)), snow),
                       (box((0, 1.45, 0.25), (0.03, 0.03, 0.12)), nose), (ball(0.03, (0.08, 1.52, 0.18)), coal),
                       (ball(0.03, (-0.08, 1.52, 0.18)), coal)])
    return g


def mill():
    g = Glb()
    wall, sail = g.material(image=checks((225, 215, 195), (205, 190, 165))), g.material((0.7, 0.08, 0.05), doubleSided=True)
    tower = g.node("tower", [(lathe([(0.45, 0), (0.3, 1.3), (0, 1.6)]), wall)])
    hub = g.node("hub", [(box((0, 0, 0), (0.05, 0.05, 0.1)), sail),
                         *(((box((0.4 * c, 0.4 * s, 0.05), (0.3 * abs(c) + 0.08 * abs(s), 0.3 * abs(s) + 0.08 * abs(c), 0.01))), sail)
                           for c, s in ((1, 0), (0, 1), (-1, 0), (0, -1)))], tower, (0, 1.2, 0.42))
    g.animate("Turn", hub, "rotation", [t * 4 for t in ROUND], [about((0, 0, 1), t) for t in ROUND])
    return g


def lift():
    g = Glb()
    frame, deck = g.material((0.15, 0.17, 0.2), 0.5, 1.0), g.material((0.95, 0.7, 0.05))
    g.node("frame", [(box((x, 0.8, z), (0.04, 0.8, 0.04)), frame) for x in (-0.5, 0.5) for z in (-0.5, 0.5)])
    moving = g.node("deck", [(box((0, 0, 0), (0.46, 0.05, 0.46)), deck)], at=(0, 0.1, 0))
    g.animate("Ride", moving, "translation", [0, 1.5, 2, 3.5, 4], [(0, 0.1, 0), (0, 1.4, 0), (0, 1.4, 0), (0, 0.1, 0), (0, 0.1, 0)])
    return g


def pump():
    g = Glb()
    steel, red = g.material((0.6, 0.62, 0.65), 0.3, 1.0), g.material((0.6, 0.04, 0.03), 0.4)
    g.node("base", [(lathe([(0, 0), (0.4, 0), (0.4, 0.3), (0, 0.3)]), red)])
    rod = g.node("rod", [(lathe([(0.12, 0), (0.12, 1), (0, 1)]), steel)], at=(0, 0.3, 0))
    g.animate("Pump", rod, "scale", [0, 0.6, 1.2], [(1, 1, 1), (1.3, 0.4, 1.3), (1, 1, 1)])
    return g


def pendulum():
    g = Glb()
    wood, brass = g.material(image=stripes(WOOD, DARK)), g.material((0.9, 0.65, 0.2), 0.25, 1.0)
    g.node("stand", [(box((0, 1.55, 0), (0.5, 0.05, 0.08)), wood), (box((-0.45, 0.75, 0), (0.05, 0.75, 0.08)), wood),
                     (box((0.45, 0.75, 0), (0.05, 0.75, 0.08)), wood)])
    arm = g.node("arm", [(box((0, -0.5, 0), (0.02, 0.5, 0.02)), brass), (ball(0.15, (0, -1.05, 0)), brass)], at=(0, 1.5, 0))
    g.animate("Swing", arm, "rotation", [0, 0.5, 1, 1.5, 2],
              [about((0, 0, 1), t) for t in (0, 0.07, 0, -0.07, 0)])
    return g


def carousel():
    g = Glb()
    white, red, gold = g.material((0.85, 0.83, 0.8)), g.material((0.7, 0.05, 0.08)), g.material((1, 0.71, 0.29), 0.25, 1.0)
    turning = g.node("top", [(lathe([(0, 0.1), (0.6, 0.1), (0.6, 0.2), (0, 0.2)]), white), (lathe([(0.65, 1.1), (0, 1.5)]), red),
                             (lathe([(0.05, 0.2), (0.05, 1.2)]), gold)])
    for k in range(4):
        x, z = 0.45 * math.cos(k * math.pi / 2), 0.45 * math.sin(k * math.pi / 2)
        horse = g.node(f"horse {k}", [(box((0, 0, 0), (0.06, 0.1, 0.12)), red if k % 2 else gold)], turning, (x, 0.55, z))
        g.animate("Ride", horse, "translation", [0, 1, 2, 3, 4],
                  [(x, 0.55 + 0.15 * (-1) ** (k + t), z) for t in range(5)])
    g.animate("Ride", turning, "rotation", [t * 4 for t in ROUND], [about((0, 1, 0), t) for t in ROUND])
    return g


def door():
    g = Glb()
    stone, wood = g.material((0.5, 0.48, 0.45), 0.9), g.material(image=stripes(WOOD, DARK))
    g.node("frame", [(box((-0.5, 0.8, 0), (0.08, 0.8, 0.12)), stone), (box((0.5, 0.8, 0), (0.08, 0.8, 0.12)), stone),
                     (box((0, 1.65, 0), (0.58, 0.08, 0.12)), stone)])
    leaf_node = g.node("leaf", [(box((0.42, 0.78, 0), (0.42, 0.78, 0.04)), wood)], at=(-0.42, 0, 0))
    g.animate("Open", leaf_node, "rotation", [0, 1], [about((0, 1, 0), 0), about((0, 1, 0), 0.25)])
    g.animate("Close", leaf_node, "rotation", [0, 1], [about((0, 1, 0), 0.25), about((0, 1, 0), 0)])
    return g


def gears():
    g = Glb()
    brass, steel = g.material((0.85, 0.6, 0.2), 0.3, 1.0), g.material((0.5, 0.52, 0.56), 0.35, 1.0)
    for name, paint, at, turn in (("large", brass, (-0.25, 0.75, 0), 1), ("small", steel, (0.44, 0.75, 0), -1)):
        size = 0.42 if turn == 1 else 0.28
        teeth = [(box((size * math.cos(k * math.pi / 3), size * math.sin(k * math.pi / 3), 0), (0.07, 0.07, 0.06)), paint) for k in range(6)]
        wheel = g.node(name, [(box((0, 0, 0), (size * 0.7, size * 0.7, 0.05)), paint), *teeth], at=at)
        g.animate("Turn", wheel, "rotation", [t * 3 for t in ROUND], [about((0, 0, turn), t) for t in ROUND])
    return g


def radar():
    g = Glb()
    grey, dish = g.material((0.4, 0.42, 0.45), 0.6), g.material((0.85, 0.87, 0.9), 0.4, doubleSided=True)
    g.node("mast", [(lathe([(0.35, 0), (0.12, 0.25), (0.1, 1.0), (0, 1.0)]), grey)])
    head = g.node("head", [(box((0, 0.2, 0.05), (0.5, 0.2, 0.03)), dish), (box((0, 0.2, 0.3), (0.03, 0.03, 0.2)), grey)], at=(0, 1.0, 0))
    g.animate("Sweep", head, "rotation", [t * 5 for t in ROUND], [about((0, 1, 0), t) for t in ROUND])
    return g


def bent(g, name, shape, parts, along, places, axis, clips):
    """A shape bent by a chain of joints along one axis."""
    joints = []
    for k, place in enumerate(places):
        before = places[k - 1] if k else (0, 0, 0)
        joints.append(g.node(f"{name} {k}", (), joints[-1] if joints else None, [a - b for a, b in zip(place, before)]))
    ends = [place[along] for place in places]

    def bones(at):
        step = ends[1] - ends[0]
        where = max(0.0, min(len(ends) - 1.0, (at[along] - ends[0]) / step))
        low = min(int(where), len(ends) - 2)
        return [low, low + 1, 0, 0], [1 - (where - low), where - low, 0.0, 0.0]
    g.skin(g.node(name, [(shape, part) for part in parts], bones=bones), joints, places)
    for clip, seconds, sway in clips:
        for k, joint in enumerate(joints):
            keys = [sway * math.sin(2 * math.pi * (t - 0.22 * k)) for t in ROUND]
            g.animate(clip, joint, "rotation", [t * seconds for t in ROUND], [about(axis, key) for key in keys])


def ribbon(x0, x1, y0, y1, steps=16):
    corners = []
    for k in range(steps + 1):
        u = k / steps
        corners += [([x0 + (x1 - x0) * u, y, 0.0], [0.0, 0.0, 1.0], (u, v)) for y, v in ((y0, 1.0), (y1, 0.0))]
    return corners, [i for k in range(steps) for i in (2 * k, 2 * k + 2, 2 * k + 3, 2 * k, 2 * k + 3, 2 * k + 1)]


def flag():
    g = Glb()
    pole, cloth = g.material((0.7, 0.72, 0.75), 0.3, 1.0), g.material(image=stripes((30, 70, 170), (235, 235, 240), 8), doubleSided=True)
    g.node("pole", [(lathe([(0.03, 0), (0.03, 1.7), (0, 1.75)]), pole)])
    bent(g, "cloth", ribbon(0.03, 1.0, 1.05, 1.65), [cloth], 0, [(0.03 + 0.25 * k, 1.35, 0) for k in range(4)], (0, 1, 0),
         [("Wave", 1.6, 0.06)])
    return g


def worm():
    g = Glb()
    skin = g.material(image=stripes((120, 190, 70), (70, 130, 50), 4), rough=0.45)
    tube = [(0.0, 0.0), (0.2, 0.02), *((0.2, 0.1 * k) for k in range(1, 14)), (0.12, 1.42), (0, 1.48)]
    bent(g, "worm", lathe(tube, 16), [skin], 1, [(0, 0.35 * k, 0) for k in range(4)], (0, 0, 1),
         [("Idle", 2.0, 0.015), ("Dance", 1.0, 0.07)])
    return g


STILL = [crate, barrel, lamp, cone, vase, cup, shrub, pillar, bench, snowman]
MOVING = [mill, lift, pump, pendulum, carousel, door, gears, radar, flag, worm]


def write(folder):
    """Write every prop as `<folder>/<name>.glb`."""
    for make in STILL + MOVING:
        make().write(Path(folder) / f"{make.__name__}.glb")


if __name__ == "__main__":
    import sys
    write(sys.argv[1])
