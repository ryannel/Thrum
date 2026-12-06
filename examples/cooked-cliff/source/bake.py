"""Bake the cooked cliff's glTF tiles and periodic linear RGB detail (stdlib only)."""
from pathlib import Path
from functools import lru_cache
import hashlib
import json
import math
import random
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


@lru_cache(maxsize=16384)
def slab_site(column, row, seed):
    rng = random.Random((column * 73856093) ^ (row * 19349663) ^ seed)
    return (rng.uniform(.10, .90), rng.uniform(.12, .88),
            rng.uniform(.40, 1.0), rng.uniform(-.45, .45), rng.uniform(-.45, .45))


def fractured_beds(u, v, seed, period=None):
    """Bedded plates with offset joints, bevels and individually inclined faces."""
    column, row = math.floor(u), math.floor(v)
    first, second = math.inf, math.inf
    face = 0.0
    for y in range(row - 2, row + 3):
        for x in range(column - 2, column + 3):
            i, j = (x, y) if period is None else (x % period[0], y % period[1])
            ox, oy, height, pitch, dip = slab_site(i, j, seed)
            dx, dy = u - x - ox, v - y - oy
            distance = dx * dx + dy * dy
            if distance < first:
                second, first = first, distance
                face = height + pitch * dx + dip * dy
            elif distance < second:
                second = distance
    edge = min(1.0, (second - first) / .56)
    # The joint is continuous, with a steep chipped shoulder and a broader face.
    return face * edge * (1.45 - .45 * edge)


def normal_map():
    def relief(i, j):
        u, v = i / SIZE, j / SIZE
        # Vary the strike and spacing of the joints without a straight line or a phase break.
        bend_u = .65 * math.sin(TAU * v + .8 * math.cos(TAU * u))
        bend_v = .48 * math.sin(TAU * u + .9 * math.sin(TAU * v))
        plates = fractured_beds(4 * u + bend_u, 7 * v + bend_v, 173, (4, 7))
        chips = fractured_beds(9 * u + .7 * math.sin(TAU * (u + 2 * v)),
                               13 * v + .8 * math.cos(TAU * (2 * u - v)), 751, (9, 13))
        scan = scan_height(u + v + .11 * math.sin(3 * TAU * v),
                           v - u + .12 * math.sin(2 * TAU * u))
        return .035 * plates + .006 * chips + .018 * scan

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
    # Break the tilted beds at different positions and depths on every rib.
    bedding = y - .12 * x + .08 * math.sin(x * 1.25 + .7 * y)
    slabs = fractured_beds(x / 1.34 + .30 * y, bedding / .57, 259)
    joints = fractured_beds(x / .53 - .41 * y, (y + .24 * x) / .36, 1441)
    ribs = (.30 * math.sin(1.37 * x + .09 * y)
            + .20 * math.sin(2.46 * x - .24 * y)
            + .10 * math.tanh(2.1 * math.sin(3.41 * x + .14 * y)))
    chips = .19 * scan_height(x / 4.7 + .13 + .055 * y, y / 3.35 + .09 * x)
    macro = ribs + .49 * slabs + .16 * joints + chips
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
    mesh('shoulder', -7., 0., 72, 92, -7.)
    mesh('cliff', 0., 7., 72, 92)
