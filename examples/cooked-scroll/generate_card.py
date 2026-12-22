"""Generate the scroll cards and foliage textures for WP5 and WP6.

- `meshes/card`: 1.6 m x 2.4 m upright grid facing +Z, V increasing downward (WP5 rigid & control).
- `meshes/plant_card`: 1.2 m x 2.4 m upright grid facing +Z, V increasing downward (WP6 foliage).
- `textures/cutout.png`: 64x64 white RGBA8 texture with a solid centre (u in [14/64, 50/64)) and
  notched cutout holes along both vertical edges (even 8-row bands alpha=0, odd bands alpha=255).
- `textures/still.linear.png`: 4x4 zero linear wind mask (R=G=0, no wind displacement).
"""

import json
from pathlib import Path
import struct
import zlib

COLUMNS, ROWS = 8, 32
WIDTH, HEIGHT = 1.6, 2.4
PLANT_WIDTH = 1.2


def grid(width, height):
    positions, uvs = [], []
    for j in range(ROWS + 1):
        for i in range(COLUMNS + 1):
            u, v = i / COLUMNS, j / ROWS
            positions.append(((u - 0.5) * width, (1 - v) * height, 0.0))
            uvs.append((u, v))
    indices = []
    for j in range(ROWS):
        for i in range(COLUMNS):
            a = j * (COLUMNS + 1) + i
            b, c, d = a + 1, a + COLUMNS + 1, a + COLUMNS + 2
            # Counter-clockwise seen from +Z.
            indices.extend([a, c, b, b, c, d])
    return positions, [(0.0, 0.0, 1.0)] * len(positions), uvs, indices


def write_png(path, width, height, rows):
    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = b"".join(b"\x00" + bytes(row) for row in rows)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )
    path.write_bytes(png)


def main():
    write("card", *grid(WIDTH, HEIGHT))
    write("plant_card", *grid(PLANT_WIDTH, HEIGHT))
    textures = Path(__file__).parent / "assets" / "textures"
    cutout_rows = []
    for y in range(64):
        row = bytearray()
        for x in range(64):
            edge = x < 14 or x >= 50
            hole = edge and ((y // 8) % 2 == 0)
            row.extend((255, 255, 255, 0 if hole else 255))
        cutout_rows.append(row)
    write_png(textures / "cutout.png", 64, 64, cutout_rows)
    still_rows = [bytes([0, 0, 0, 255] * 4) for _ in range(4)]
    write_png(textures / "still.linear.png", 4, 4, still_rows)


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
