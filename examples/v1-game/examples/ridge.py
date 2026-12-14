"""Cook a common height grid for the low Sun comparison. Run from repository root."""
import json
import math
from pathlib import Path
import random
import shutil
import struct
import subprocess

root = Path("tmp/ridge")
assets = root / "assets"
assets.mkdir(parents=True, exist_ok=True)
source = Path("examples/clearing/assets")
for name in ["white.png", "soil.png"]:
    shutil.copyfile(source / name, assets / name)


def height(x, z):
    crest = 33 + 4 * math.sin(x / 32) - 25 * math.exp(-((x - 76) / 22)**2)
    return crest * math.exp(-((z + 305) / 69)**2) + 1.1 * math.sin(x / 32) + 0.6 * math.sin(z / 21)


vertices, indices, uv = [], [], []
n = 129
for j in range(n):
    for i in range(n):
        x, z = 5 * i - 320, 5 * j - 500
        vertices.append((x, height(x, z), z))
        uv.append((i / 8, j / 8))
        if i and j:
            k = j * n + i
            indices.extend([k-n-1, k-1, k, k-n-1, k, k-n])
def mesh_file(name, positions, faces, coords):
    mesh = json.loads((source / "floor.gltf").read_text())
    raw = bytearray()
    for view, accessor, data, fmt in zip(mesh["bufferViews"], mesh["accessors"],
                                        [positions, faces, coords], ["3f", "I", "2f"], strict=True):
        block = b"".join(struct.pack("<"+fmt, *(v if isinstance(v, tuple) else (v,))) for v in data)
        view.update(byteOffset=len(raw), byteLength=len(block))
        accessor["count"] = len(data)
        raw.extend(block)
    mesh["accessors"][0].update(min=list(map(min, zip(*positions))), max=list(map(max, zip(*positions))))
    mesh["buffers"][0].update(uri=name+".bin", byteLength=len(raw))
    (assets / (name+".bin")).write_bytes(raw)
    (assets / (name+".gltf")).write_text(json.dumps(mesh))


def pine():
    """Tapered trunk with uneven whorls of hanging boughs and upturned tips."""
    rng = random.Random(378)
    points, faces = [], []

    def shoot(start, end, width, thickness):
        x, y, z = start
        dx, dy, dz = (b-a for a, b in zip(start, end))
        angle = math.atan2(dz, dx)
        tx, tz = -math.sin(angle), math.cos(angle)
        cx, cy, cz = x+dx*0.42, y+dy*0.42, z+dz*0.42
        k = len(points)
        points.extend([start, end, (cx+width*tx, cy, cz+width*tz),
                       (cx, cy+thickness, cz), (cx-width*tx, cy, cz-width*tz),
                       (cx, cy-thickness, cz)])
        for i in range(4):
            a, b = k+2+i, k+2+(i+1)%4
            faces.extend([k, a, b, k+1, b, a])

    for level, radius in [(0, 0.06), (3.99, 0.009)]:
        for i in range(8):
            angle = i*math.tau/8
            points.append((math.cos(angle)*radius, level, math.sin(angle)*radius))
    for i in range(8):
        j = (i+1)%8
        faces.extend([i, i+8, j, j, i+8, j+8])

    for i in range(132):
        t = i/132
        angle = i*2.39996 + rng.uniform(-0.2, 0.2)
        y = 0.87 + t*3.23 + rng.uniform(-0.06, 0.06)
        length = (1-t)**0.7 * rng.uniform(0.52, 1.05)
        slope = (t-0.64)*0.45
        def point(u, lateral=0, lift=0):
            x, z = math.cos(angle), math.sin(angle)
            return (length*(x*u-z*lateral), y+length*(slope*u+lift), length*(z*u+x*lateral))
        shoot(point(0), point(1, 0, 0.08), length*0.105, length*0.07)
        for j in range(6):
            u = 0.1+j*0.115
            spread = (1-u)*rng.uniform(0.21, 0.43)*(-1 if j%2 else 1)
            shoot(point(u), point(u+0.32, spread, rng.uniform(-0.21, 0.07)),
                  length*0.08, length*0.09)
    mesh_file("pine", points, faces, [(x, y) for x, y, _ in points])


pine()
mesh_file("ridge", vertices, indices, uv)
(root / "heights.json").write_text(json.dumps([v[1] for v in vertices]))
subprocess.run(["cargo", "run", "--locked", "--offline", "-p", "thrum-cook", "--", "cook",
                assets, root / "store"], check=True)
