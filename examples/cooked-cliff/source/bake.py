"""Bake the cooked cliff's glTF tiles and periodic linear RGB detail (stdlib only)."""
from pathlib import Path
import hashlib
import json
import math
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'assets'
TAU = math.tau
SIZE = 256


def png(path, width, height, rgb):
    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))

    path.parent.mkdir(parents=True, exist_ok=True)
    lines = b''.join(b'\0' + rgb[j * width * 3:(j + 1) * width * 3] for j in range(height))
    path.write_bytes(b'\x89PNG\r\n\x1a\n'
                     + chunk(b'IHDR', struct.pack('>2I5B', width, height, 8, 2, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(lines, 9)) + chunk(b'IEND', b''))


def read_scan():
    raw = (ROOT / 'source/rock-face-front.i16.zlib').read_bytes()
    print('scan residual SHA-256', hashlib.sha256(raw).hexdigest())
    return struct.unpack('<4225h', zlib.decompress(raw))


SCAN = read_scan()


def scan_height(u, v):
    # Reflect the cropped scan so neither height nor slope jumps at a repeat boundary.
    def mirrored(t):
        return 6 + 52 * (0.5 - 0.5 * math.cos(t * TAU))
    x, y = mirrored(u), mirrored(v)
    a, b = int(x), int(y)
    f, g = x - a, y - b
    lo, hi = a + 65 * b, a + 65 * (b + 1)
    return ((1 - g) * ((1 - f) * SCAN[lo] + f * SCAN[lo + 1])
            + g * ((1 - f) * SCAN[hi] + f * SCAN[hi + 1])) / 2048


def normal_map():
    def relief(i, j):
        u, v = i / SIZE, j / SIZE
        ru = TAU * u
        phase = TAU * (v + .048 * math.sin(ru) + .015 * math.sin(3 * ru + 1.1))
        strata = math.sin(phase) + .38 * math.sin(3 * phase + .6)
        broken = .65 + .22 * math.sin(3 * ru + .8 * math.sin(phase)) + .13 * math.sin(7 * ru - 2 * phase)
        ledge = broken * (.035 * math.tanh(2.4 * strata) + .011 * math.sin(8 * phase + 1.5 * math.sin(2 * ru)))
        fracture = .003 * math.tanh(3.2 * math.sin(2 * ru + 2.4 * math.sin(TAU * v)))
        grit = .0015 * math.sin(19 * ru + 7 * TAU * v) * math.sin(13 * ru - 11 * TAU * v)
        return ledge + fracture + grit + .032 * scan_height(u, v) + .012 * scan_height(v + .24, u - .11)

    heights = [[relief(i, j) for i in range(SIZE)] for j in range(SIZE)]
    rgb = bytearray()
    for j in range(SIZE):
        for i in range(SIZE):
            # Height in metres at the witness's reference size of two metres per chart cycle.
            dx = (heights[j][(i + 1) % SIZE] - heights[j][(i - 1) % SIZE]) * SIZE / 4
            dy = (heights[(j + 1) % SIZE][i] - heights[(j - 1) % SIZE][i]) * SIZE / 4
            n = math.sqrt(1 + dx * dx + dy * dy)
            rgb.extend(round(128 + 127 * x / n) for x in (-dx, -dy, 1))
    png(OUT / 'textures/strata.linear.png', SIZE, SIZE, rgb)


def point(x, t):
    # A shoulder slopes on the left, while near-vertical ribs break the right half.
    slope = .56 - .47 * (0.5 + 0.5 * math.tanh(x * .5))
    crown = 5.3 + .62 * math.sin(.49 * x) + .24 * math.sin(1.33 * x + .4)
    y = t * crown
    # Short, staggered shelves fracture a thicker stack of buttresses. A few disappear into
    # joints rather than cutting across the whole wall at one elevation.
    rock = 0.0
    for i, elevation in enumerate((.27, .61, .98, 1.48, 1.76, 2.26, 2.65, 3.11, 3.42, 3.85,
                                   4.12, 4.53, 4.83, 5.18, 5.48, 5.83)):
        height = (elevation + .084 * x + .10 * math.sin(.9 * x + i * .76)
                  + .043 * math.sin(3.1 * x + i * 1.38))
        d = y - height
        # The lower edge is steep. The visible upper tread eases back into the hill.
        width = .12 + .05 * (.5 + .5 * math.sin(i * 2.31 + x))
        shelf = math.exp(-((d - .06) / width)**2) * (.5 + .5 * math.tanh(d / .045))
        breakage = .22 + .78 * (.5 + .5 * math.sin(x * 1.6 + i * .81 + .31 * math.sin(x * 1.9)))**.6
        rock += (.15 + .22 * (.5 + .5 * math.sin(i * 2.41))) * shelf * breakage
    ribs = (.27 * math.sin(1.37 * x + .09 * y)
            + .19 * math.sin(2.46 * x - .24 * y)
            + .11 * math.tanh(2.1 * math.sin(3.41 * x + .14 * y))
            + .043 * math.sin(8.7 * x - 1.45 * y))
    # Give the intervening face actual broken stone between the broad shelves and the normal map.
    # This geometry uses the same world coordinates on both sides of the tile join.
    chunks = .53 * scan_height(x / 4.7 + .13 + .055 * y, y / 3.35 + .09 * x)
    splits = .22 * scan_height(.35 - y / 3.35 + .045 * x, x / 5.2 + .05 * y)
    macro = (rock + ribs + chunks + splits) * min(1., 5 * t)
    # Ease backwards after the upper break so the witness reads as a cut in rising ground.
    reach = max(0., t - .85)
    return (x, y, macro - y * slope - 44 * reach * reach)


def sub(a, b):
    return [x - y for x, y in zip(a, b, strict=True)]


def normal(x, t):
    a = sub(point(x + .005, t), point(x - .005, t))
    b = sub(point(x, t + .001), point(x, t - .001))
    n = (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
    length = math.hypot(*n)
    return [v / length for v in n]


def mesh(name, x0, x1, columns, rows, origin=0):
    positions, normals, uv, indices = [], [], [], []
    for j in range(rows + 1):
        t = j / rows
        for i in range(columns + 1):
            x = x0 + (x1 - x0) * i / columns
            px, py, pz = point(x, t)
            positions.append([px - origin, py, pz])
            normals.append(normal(x, t))
            uv.append([x * .25, t])
    for j in range(rows):
        for i in range(columns):
            a = j * (columns + 1) + i
            b = a + columns + 1
            indices.extend([[a], [a + 1], [b], [a + 1], [b + 1], [b]])
    data, views, accessors = bytearray(), [], []
    for kind, width, values in [('f', 3, positions), ('f', 3, normals), ('f', 2, uv), ('I', 1, indices)]:
        packed = b''.join(struct.pack('<' + kind * width, *record) for record in values)
        views.append(dict(buffer=0, byteOffset=len(data), byteLength=len(packed)))
        data.extend(packed)
        acc = dict(bufferView=len(accessors), componentType=5126 if kind == 'f' else 5125,
                   count=len(values), type=['SCALAR', 'VEC2', 'VEC3'][width-1])
        if values is positions:
            acc.update(min=list(map(min, zip(*values))), max=list(map(max, zip(*values))))
        accessors.append(acc)
    directory = OUT / 'meshes'
    directory.mkdir(parents=True, exist_ok=True)
    (directory / (name + '.bin')).write_bytes(data)
    doc = dict(asset=dict(version='2.0'), scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0)],
               meshes=[dict(primitives=[dict(attributes={'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2},
                                              indices=3)])],
               buffers=[dict(uri=name + '.bin', byteLength=len(data))],
               bufferViews=views, accessors=accessors)
    (directory / (name + '.gltf')).write_text(json.dumps(doc, separators=(',', ':')) + '\n')


if __name__ == '__main__':
    normal_map()
    png(OUT / 'textures/stone.png', 1, 1, bytes([255] * 3))
    mesh('shoulder', -7., 0., 72, 92, -7.)
    mesh('cliff', 0., 7., 72, 92)
    mesh('neutral', 0., 4., 42, 92)
