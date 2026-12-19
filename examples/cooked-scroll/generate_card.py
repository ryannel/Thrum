"""Generate the scroll card: a 1.6 m x 2.4 m upright grid facing +Z, V increasing downward."""

import json
from pathlib import Path
import struct

COLUMNS, ROWS = 8, 32
WIDTH, HEIGHT = 1.6, 2.4


def main():
    positions, uvs = [], []
    for j in range(ROWS + 1):
        for i in range(COLUMNS + 1):
            u, v = i / COLUMNS, j / ROWS
            positions.append(((u - 0.5) * WIDTH, (1 - v) * HEIGHT, 0.0))
            uvs.append((u, v))
    indices = []
    for j in range(ROWS):
        for i in range(COLUMNS):
            a = j * (COLUMNS + 1) + i
            b, c, d = a + 1, a + COLUMNS + 1, a + COLUMNS + 2
            # Counter-clockwise seen from +Z.
            indices.extend([a, c, b, b, c, d])
    write("card", positions, [(0.0, 0.0, 1.0)] * len(positions), uvs, indices)


def write(name, positions, normals, uvs, indices):
    binary = bytearray()
    views, accessors = [], []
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
        asset=dict(version="2.0", generator="cooked scroll card recipe"),
        scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0, name=name)],
        meshes=[dict(primitives=[dict(attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2), indices=3)])],
        buffers=[dict(uri=f"{name}.bin", byteLength=len(binary))],
        bufferViews=views, accessors=accessors,
    )
    output = Path(__file__).parent / "assets" / "meshes"
    (output / f"{name}.bin").write_bytes(binary)
    (output / f"{name}.gltf").write_text(json.dumps(gltf, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
