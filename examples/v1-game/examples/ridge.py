"""Cook a common height grid for the low Sun comparison. Run from repository root."""
import json
import math
from pathlib import Path
import shutil
import struct
import subprocess

root = Path("tmp/ridge")
assets = root / "assets"
assets.mkdir(parents=True, exist_ok=True)
source = Path("examples/clearing/assets")
for name in ["pine.bin", "pine.gltf", "white.png", "soil.png"]:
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
mesh = json.loads((source / "floor.gltf").read_text())
raw = bytearray()
for view, accessor, data, fmt in zip(mesh["bufferViews"], mesh["accessors"],
                                    [vertices, indices, uv], ["3f", "I", "2f"], strict=True):
    block = b"".join(struct.pack("<"+fmt, *(v if isinstance(v, tuple) else (v,))) for v in data)
    view.update(byteOffset=len(raw), byteLength=len(block))
    accessor["count"] = len(data)
    raw.extend(block)
mesh["accessors"][0].update(min=list(map(min, zip(*vertices))), max=list(map(max, zip(*vertices))))
mesh["buffers"][0].update(uri="ridge.bin", byteLength=len(raw))
(assets / "ridge.bin").write_bytes(raw)
(assets / "ridge.gltf").write_text(json.dumps(mesh))
(root / "heights.json").write_text(json.dumps([v[1] for v in vertices]))
subprocess.run(["cargo", "run", "--locked", "--offline", "-p", "thrum-cook", "--", "cook",
                assets, root / "store"], check=True)
