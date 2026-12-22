"""Independent second evaluator for the animated head (ANIMATION WP14).

Reads `head.face.gltf` with the Python standard library alone and works out where glTF 2.0 puts
every vertex: morph targets first, then the skin, from each joint's whole chain of nodes. Shares no
code with the generator (`head.py`), `thrum-cook` or `thrum-animation`.

Writes `head-samples.json`, which WP14's CPU tests compare the cooked head with.
"""
import base64
import json
import math
import struct
from pathlib import Path

ROOT = Path(__file__).parent
# Jaw turned 20 degrees about its own X axis.
JAW_TURN = [math.sin(math.radians(10)), 0.0, 0.0, math.cos(math.radians(10))]
MOMENTS = [
    {"name": "neutral"},
    {"name": "blink half closed", "weights": {"eyeBlinkLeft": 0.5}},
    {"name": "smile and open jaw", "weights": {"smile": 0.8, "jawOpen": 0.7}},
    {"name": "jaw joint turned", "rotations": {"jaw": JAW_TURN}},
    {"name": "clip early", "clip": "turn", "time": 0.45},
    {"name": "clip held", "clip": "turn", "time": 0.45, "weights": {"eyeBlinkLeft": 0.9}},
    {"name": "clip late", "clip": "turn", "time": 1.2},
    {"name": "clip late held", "clip": "turn", "time": 1.2, "weights": {"smile": 0.25}},
]


class Source:
    def __init__(self, path):
        self.g = json.loads(path.read_text())
        self.bin = base64.b64decode(self.g["buffers"][0]["uri"].split(",", 1)[1])

    def raw(self, view, offset, kind, count, width):
        view = self.g["bufferViews"][view]
        fmt = {5121: "B", 5123: "H", 5126: "f"}[kind]
        stride = view.get("byteStride", struct.calcsize(fmt) * width)
        start = view.get("byteOffset", 0) + offset
        return [list(struct.unpack_from(f"<{width}{fmt}", self.bin, start + i * stride))
                for i in range(count)]

    def read(self, index):
        a = self.g["accessors"][index]
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]
        if "bufferView" in a:
            rows = self.raw(a["bufferView"], a.get("byteOffset", 0), a["componentType"], a["count"], width)
        else:
            rows = [[0.0] * width for _ in range(a["count"])]
        if "sparse" in a:
            s = a["sparse"]
            at = self.raw(s["indices"]["bufferView"], s["indices"].get("byteOffset", 0),
                          s["indices"]["componentType"], s["count"], 1)
            to = self.raw(s["values"]["bufferView"], s["values"].get("byteOffset", 0),
                          a["componentType"], s["count"], width)
            for (i,), row in zip(at, to):
                rows[i] = row
        return rows


def matmul(a, b):
    return [[sum(a[r][k] * b[k][c] for k in range(4)) for c in range(4)] for r in range(4)]


def local(node):
    x, y, z, w = node.get("rotation", [0, 0, 0, 1])
    n = math.sqrt(x * x + y * y + z * z + w * w)
    x, y, z, w = x / n, y / n, z / n, w / n
    s, t = node.get("scale", [1, 1, 1]), node.get("translation", [0, 0, 0])
    r = [[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
         [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
         [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]
    return [[r[i][j] * s[j] for j in range(3)] + [t[i]] for i in range(3)] + [[0, 0, 0, 1]]


def slerp(a, b, t):
    dot = sum(p * q for p, q in zip(a, b))
    sign, dot = (-1, -dot) if dot < 0 else (1, dot)
    angle = math.acos(min(1.0, dot))
    if angle < 1e-9:
        return a
    return [(math.sin((1 - t) * angle) * p + sign * math.sin(t * angle) * q) / math.sin(angle)
            for p, q in zip(a, b)]


def between(times, keys, time, path, step):
    if time <= times[0]:
        return keys[0]
    for i in range(len(times) - 1):
        if time < times[i + 1]:
            if step:
                return keys[i]
            t = (time - times[i]) / (times[i + 1] - times[i])
            if path == "rotation":
                return slerp(keys[i], keys[i + 1], t)
            return [p + (q - p) * t for p, q in zip(keys[i], keys[i + 1])]
    return keys[-1]


def moment(source, spec):
    g = source.g
    nodes = [dict(node) for node in g["nodes"]]
    mesh_node = next(n for n in nodes if "mesh" in n)
    mesh, skin = g["meshes"][mesh_node["mesh"]], g["skins"][mesh_node["skin"]]
    names = mesh["extras"]["targetNames"]
    weights = list(mesh_node.get("weights", mesh.get("weights", [0] * len(names))))
    if "clip" in spec:
        clip = next(a for a in g["animations"] if a["name"] == spec["clip"])
        for channel in clip["channels"]:
            sampler, target = clip["samplers"][channel["sampler"]], channel["target"]
            times = [row[0] for row in source.read(sampler["input"])]
            keys = source.read(sampler["output"])
            if target["path"] == "weights":
                flat = [row[0] for row in keys]
                keys = [flat[i:i + len(names)] for i in range(0, len(flat), len(names))]
            value = between(times, keys, spec["time"], target["path"],
                            sampler.get("interpolation", "LINEAR") == "STEP")
            if target["path"] == "weights":
                weights = list(value)
            else:
                nodes[target["node"]][target["path"]] = value
    for name, rotation in spec.get("rotations", {}).items():
        next(n for n in nodes if n.get("name") == name)["rotation"] = rotation
    for name, value in spec.get("weights", {}).items():
        weights[names.index(name)] = value
    for corrective in mesh["extras"]["correctives"]:
        weights[names.index(corrective["shape"])] = math.prod(
            weights[names.index(driver)] for driver in corrective["drivers"])

    parent = {child: i for i, node in enumerate(nodes) for child in node.get("children", [])}
    skinning = []
    for joint, bind in zip(skin["joints"], source.read(skin["inverseBindMatrices"])):
        matrix = [[bind[c * 4 + r] for c in range(4)] for r in range(4)]
        at = joint
        while at is not None:
            matrix = matmul(local(nodes[at]), matrix)
            at = parent.get(at)
        skinning.append(matrix)

    out = []
    for primitive in mesh["primitives"]:
        attributes = primitive["attributes"]
        points = source.read(attributes["POSITION"])
        for weight, target in zip(weights, primitive["targets"]):
            for point, offset in zip(points, source.read(target["POSITION"])):
                for axis in range(3):
                    point[axis] += weight * offset[axis]
        for point, joints, shares in zip(points, source.read(attributes["JOINTS_0"]),
                                         source.read(attributes["WEIGHTS_0"])):
            p = [*point, 1.0]
            out.append([round(sum(share * sum(skinning[j][r][c] * p[c] for c in range(4))
                                  for j, share in zip(joints, shares)), 7) for r in range(3)])
    return {**spec, "resolved": [round(w, 7) for w in weights], "positions": out}


def evaluate(root=ROOT):
    source = Source(root / "head.face.gltf")
    samples = {"moments": [moment(source, spec) for spec in MOMENTS]}
    (root / "head-samples.json").write_text(json.dumps(samples, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    evaluate()
