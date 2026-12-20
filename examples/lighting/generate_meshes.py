"""Generate the lighting example's boxes and ground with the standard library.

Each box sits on its own base (y = 0) and is centred in x and z. A placement
scales uniformly, so each wall size is a mesh of its own.
"""

import json
from pathlib import Path
import struct

# name: (width x, height y, depth z) in metres.
BOXES = {
    "west-wall": (0.4, 3.6, 24.4),
    "east-wall": (0.4, 3.0, 9.0),
    "room-side": (0.4, 3.0, 6.0),
    "room-back": (8.8, 3.0, 0.4),
    "door-side": (3.4, 3.0, 0.2),
    "lintel": (1.2, 0.8, 0.2),
    "roof": (8.8, 0.2, 8.6),
    "crate": (0.8, 0.8, 0.8),
}


def box(name, size):
    x, y, z = size[0] / 2, size[1], size[2] / 2
    faces = [
        ((0, 0, 1), [(-x, 0, z), (x, 0, z), (x, y, z), (-x, y, z)]),
        ((0, 0, -1), [(x, 0, -z), (-x, 0, -z), (-x, y, -z), (x, y, -z)]),
        ((1, 0, 0), [(x, 0, z), (x, 0, -z), (x, y, -z), (x, y, z)]),
        ((-1, 0, 0), [(-x, 0, -z), (-x, 0, z), (-x, y, z), (-x, y, -z)]),
        ((0, 1, 0), [(-x, y, z), (x, y, z), (x, y, -z), (-x, y, -z)]),
        ((0, -1, 0), [(-x, 0, -z), (x, 0, -z), (x, 0, z), (-x, 0, z)]),
    ]
    positions = [point for _, corners in faces for point in corners]
    normals = [normal for normal, corners in faces for _ in corners]
    uvs = [(0, 0), (1, 0), (1, 1), (0, 1)] * len(faces)
    indices = [4 * i + j for i in range(len(faces)) for j in [0, 1, 2, 0, 2, 3]]
    write(name, positions, normals, uvs, indices)


def main():
    for name, size in BOXES.items():
        box(name, size)
    write("ground", [(-400, 0, 400), (400, 0, 400), (400, 0, -400), (-400, 0, -400)],
          [(0, 1, 0)] * 4, [(0, 0), (1, 0), (1, 1), (0, 1)], [0, 1, 2, 0, 2, 3])


def write(name, positions, normals, uvs, indices):
    binary = bytearray()
    views = []
    accessors = []
    for rows, fmt, kind, component, target in [
        (positions, "3f", "VEC3", 5126, 34962),
        (normals, "3f", "VEC3", 5126, 34962),
        (uvs, "2f", "VEC2", 5126, 34962),
        ([(i,) for i in indices], "H", "SCALAR", 5123, 34963),
    ]:
        data = b"".join(struct.pack("<" + fmt, *row) for row in rows)
        accessors.append(dict(bufferView=len(views), componentType=component, count=len(rows), type=kind))
        views.append(dict(buffer=0, byteOffset=len(binary), byteLength=len(data), target=target))
        binary.extend(data)
    accessors[0].update(min=[min(axis) for axis in zip(*positions)],
                        max=[max(axis) for axis in zip(*positions)])
    gltf = dict(
        asset=dict(version="2.0", generator="lighting example mesh recipe"),
        scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0, name=name)],
        meshes=[dict(primitives=[dict(attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2), indices=3)])],
        buffers=[dict(uri=f"{name}.bin", byteLength=len(binary))],
        bufferViews=views, accessors=accessors,
    )
    output = Path(__file__).parent / "assets" / "meshes"
    output.mkdir(parents=True, exist_ok=True)
    (output / f"{name}.bin").write_bytes(binary)
    (output / f"{name}.gltf").write_text(json.dumps(gltf, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
