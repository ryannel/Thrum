#!/usr/bin/env python3
"""Materialize the bounded terrain source. Pass a new scratch output directory."""

import argparse
import hashlib
import json
import struct
import zlib
from math import ceil, floor, sqrt
from pathlib import Path

from shape import COLS, NX, NZ, ROUTES, ROWS, STEP, TILE, X0, Z0, channel, elevation, noise, smooth

STRIDES = (1, 2, 8)
ROCK_SIZE = 128
ROCK_PATH = Path(__file__).with_name("rock-face-detail.gray.zlib")
ROCK = zlib.decompress(ROCK_PATH.read_bytes())
if len(ROCK) != ROCK_SIZE * ROCK_SIZE:
    raise ValueError("Rock face source disagrees with its raster dimensions")
FACE_SIZE = 256
FACE_PATH = Path(__file__).with_name("rock-face-colour.rgb.zlib")
FACE = zlib.decompress(FACE_PATH.read_bytes())
if len(FACE) != FACE_SIZE * FACE_SIZE * 3:
    raise ValueError("Rock face colour disagrees with its raster dimensions")


def write_json(path, value):
    path.write_text(json.dumps(value, separators=(",", ":"), allow_nan=False) + "\n")


def unit(x, y, z):
    length = sqrt(x * x + y * y + z * z)
    return x / length, y / length, z / length


def tile_border(a, b):
    return (a[0] == b[0] and a[0] in (0, TILE)) or (a[1] == b[1] and a[1] in (0, TILE))


def boundary_triangles(corners, diagonal, subdivided, stride):
    """Replace constrained edges with the full fine sample chain."""
    a, b = diagonal
    midpoint = ((a[0] + b[0]) // 2, (a[1] + b[1]) // 2)
    for u, v in zip(corners, (*corners[1:], corners[0])):
        if (u, v) in ((a, b), (b, a)):
            continue
        count = stride if frozenset((u, v)) in subdivided else 1
        edge = [(u[0] + (v[0] - u[0]) * i // count, u[1] + (v[1] - u[1]) * i // count)
                for i in range(count + 1)]
        yield from ((first, second, midpoint) for first, second in zip(edge, edge[1:]))


def cell_faces(x, z, stride, fine_bank):
    a, b, c, d = (x, z), (x, z + stride), (x + stride, z + stride), (x + stride, z)
    corners = [a, b, c, d]
    neighbors = [(x - stride, z), (x, z + stride), (x + stride, z), (x, z - stride)]
    subdivided = {frozenset((p, q))
                  for p, q, (nx, nz) in zip(corners, [b, c, d, a], neighbors)
                  if tile_border(p, q) or fine_bank(nx, nz, stride)}
    for tri in ((a, b, c), (a, c, d)):
        yield from boundary_triangles(tri, (a, c), subdivided, stride) if stride > 1 and subdivided else (tri,)


def indices_for(stride, index, fine_bank):
    for z in range(0, TILE, stride):
        for x in range(0, TILE, stride):
            step = 1 if fine_bank(x, z, stride) else stride
            for j in range(z, z + stride, step):
                for i in range(x, x + stride, step):
                    for tri in cell_faces(i, j, step, fine_bank):
                        yield tuple(index(*v) for v in tri)


def error_bound(stride, height, fine_bank):
    """An envelope of fine-vs-coarse vertical deviation, including boundary fans."""
    if stride == 1:
        return 0
    worst = 0
    for z in range(0, TILE, stride):
        for x in range(0, TILE, stride):
            if fine_bank(x, z, stride):
                continue
            a, b, c, d = (height(x, z), height(x, z + stride),
                          height(x + stride, z + stride), height(x + stride, z))
            for upper in (False, True):
                margins = [0]
                for j in range(stride + 1):
                    for i in range(stride + 1):
                        if (upper and j >= i) or (not upper and i >= j):
                            plane = a + ((c - b) * i + (b - a) * j if upper
                                         else (d - a) * i + (c - d) * j) / stride
                            margins.append(height(x + i, z + j) - plane)
                # The submitted fan sample heights all belong to this same
                # triangle's interval of deviations from its coarse plane.
                span = max(margins) - min(margins)
                worst = max(worst, span)
    return ceil((worst + 0.0001) * 1024) / 1024


def write_mesh(folder, name, grid, triangles):
    used = sorted({v for tri in triangles for v in tri})
    remap = {v: i for i, v in enumerate(used)}
    vertices = [grid[i] for i in used]
    flat = [remap[v] for tri in triangles for v in tri]
    sections = [
        b"".join(struct.pack("<3f", *v[:3]) for v in vertices),
        b"".join(struct.pack("<3f", *v[3:6]) for v in vertices),
        b"".join(struct.pack("<2f", *v[6:]) for v in vertices),
        struct.pack(f"<{len(flat)}I", *flat),
    ]
    limits = [[fn(v[a] for v in vertices) for a in range(3)] for fn in (min, max)]
    accessors = [
        dict(bufferView=n, componentType=5126 if n < 3 else 5125,
             count=len(vertices) if n < 3 else len(flat), type=kind)
        for n, kind in enumerate(("VEC3", "VEC3", "VEC2", "SCALAR"))
    ]
    accessors[0].update(min=limits[0], max=limits[1])
    write_json(folder / (name + ".gltf"), dict(
        asset={"version": "2.0"}, scene=0, scenes=[{"nodes": [0]}],
        nodes=[{"mesh": 0}],
        meshes=[{"primitives": [dict(attributes={"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2},
                                     indices=3)]}],
        accessors=accessors,
        buffers=[dict(uri=name + ".bin", byteLength=sum(map(len, sections)))],
        bufferViews=[dict(buffer=0, byteLength=len(s), byteOffset=sum(map(len, sections[:i])))
                     for i, s in enumerate(sections)],
    ))
    (folder / (name + ".bin")).write_bytes(b"".join(sections))


def png_chunk(tag, body):
    return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))


def pigment(x, y, z, rise):
    """Bare earth and stone tones. Material classes and dressed ground are later products."""
    fold = noise(x + 0.46 * z, z, 33)
    grain = (0.46 * noise(x, z, 44) + 0.29 * noise(x, z, 10.5)
             + 0.25 * noise(x + 0.6 * z, z, 4.8))
    # Exposed slabs follow gently folded bedding. Their occurrence still
    # follows local slope, so the bedding cannot stripe grass or the channel.
    joint = noise(x + z * 0.37, y * 1.9 + z * 0.18 + 5.3 * fold, 9.0)
    stone = smooth(0.35, 0.91, rise + 0.28 * fold)
    gravel_margin = 1 - smooth(4.5 + fold, 17.0 + 2.3 * fold, abs(x - channel(z)))
    alpine = smooth(90, 275, y)
    cover = smooth(-0.49, 0.23, grain + 0.26 * fold)
    earth = (108 + 28 * grain, 92 + 20 * grain, 72 + 16 * grain)
    grass = (71 + 17 * grain, 78 + 23 * grain, 52 + 14 * grain)
    scree = (151 + 44 * joint, 144 + 40 * joint, 131 + 32 * joint)
    granite = (123 + 35 * joint, 128 + 36 * joint, 132 + 38 * joint)
    alluvium = (149 + 42 * grain, 140 + 38 * grain, 122 + 35 * grain)
    snow_line = y + 78 * fold - 31 * joint
    snow = smooth(234, 376, snow_line) * (1 - .84 * smooth(0.94, 1.86, rise))
    snow *= smooth(1470, 1700, -z)
    near_colour = [
        ((e + (g - e) * cover * (1 - alpine) + (r - e) * alpine * (1 - stone))
         * (1 - stone) + q * stone) * (1 - gravel_margin)
        + a * gravel_margin + snow * white
        for e, g, q, r, a, white in zip(earth, grass, granite, scree, alluvium, (80, 84, 87))
    ]
    # Lithology follows the authored spans of the ridges. Keep high local
    # contrast on the warm foreground rock and limit it on the farther rock.
    # The light transport still supplies view-dependent aerial perspective.
    slate = smooth(450, 640, -z) * (1 - smooth(820, 1010, -z))
    slate *= smooth(26, 83, y) * (1 - smooth(-94, 64, x))
    granite_range = smooth(883, 1160, -z)
    skyline = smooth(1440, 1700, -z)
    result = []
    for c, middle, back, far, frost in zip(
        near_colour, (66, 66, 77), (69, 78, 99), (120, 146, 174), (230, 233, 239)
    ):
        c += .9 * slate * (middle + 19 * joint - c)
        c += .88 * granite_range * (back + 11 * joint - c)
        c += skyline * (far + 6 * joint - c)
        result.append(c + snow * (frost - c))
    return result


def rock_texel(u, v):
    u, v = u * ROCK_SIZE, v * ROCK_SIZE
    x, y = floor(u), floor(v)
    a, b = u - x, v - y
    first, second = (y % ROCK_SIZE) * ROCK_SIZE, ((y + 1) % ROCK_SIZE) * ROCK_SIZE
    i, j = x % ROCK_SIZE, (x + 1) % ROCK_SIZE
    return ((1 - b) * ((1 - a) * ROCK[first + i] + a * ROCK[first + j])
            + b * ((1 - a) * ROCK[second + i] + a * ROCK[second + j]) - 128)


def face_texel(u, v):
    """Linear footprint within the retained RGB rock chart, in chart coordinates."""
    u, v = u * FACE_SIZE, v * FACE_SIZE
    x, y = floor(u), floor(v)
    a, b = u - x, v - y
    p = [(i % FACE_SIZE + (j % FACE_SIZE) * FACE_SIZE) * 3
         for i, j in ((x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1))]
    w = ((1 - a) * (1 - b), a * (1 - b), (1 - a) * b, a * b)
    return tuple(sum(FACE[k + channel] * weight for k, weight in zip(p, w))
                 for channel in range(3))


def rock_face_albedo(x, y, z, dx, dz, rise, colour):
    """Expose the photographed stone itself, with slope-aligned charts on the flank."""
    band = 1 - smooth(184, 404, -z)
    face = smooth(.46, 1.30, rise + .22 * noise(x - .24 * z, y, 13))
    strength = .87 * band * face
    if strength <= 0:
        return colour
    ax, az = abs(dx) ** 4, abs(dz) ** 4
    if ax + az == 0:
        return colour
    # The 2.7 m scan represents a section of a larger weathered slab here.
    # Vary its bedding gently in world space so the image doesn't tile in rows.
    y = (y + .10 * z - .12 * x + 1.6 * noise(x, z, 17)) / 9.2
    facing_x = face_texel((z + .23 * x) / 10.1 + .26, y + .24)
    facing_z = face_texel((x - .21 * z) / 10.1, y)
    image = [(ax * a + az * b) / (ax + az) for a, b in zip(facing_x, facing_z)]
    return [c + strength * (a * balance - c)
            for c, a, balance in zip(colour, image, (.92, 1.04, 1.23))]


def rock_detail(x, y, z, dx, dz, rise):
    # Bake two side projections using the same continuous world coordinates
    # and interpolated slope on both sides of a tile. Longer macro fragments
    # survive the distant texture footprint without repeating close strata.
    strength = smooth(.27, 1.06, rise)
    if strength == 0:
        return 0
    ax, az = abs(dx), abs(dz)
    total = ax + az
    if total == 0:
        return 0
    fold = (y + 0.08 * x + 0.17 * z) / 22
    face_x = rock_texel((z + 0.13 * y) / 31 + .37, fold + .13)
    face_z = rock_texel((x - 0.13 * y) / 31, fold)
    face = (face_z * az + face_x * ax) / total
    close = (1 - smooth(34, 112, abs(x - 30))) * (1 - smooth(36, 102, abs(z - 7)))
    if close > 0:
        # Keep height as the vertical chart axis on cliff faces. In
        # particular, do not rotate both cliff directions into one chart.
        close_x = rock_texel((z + 0.16 * y) / 6.7 + .31, (y + .14 * z) / 5.4)
        close_z = rock_texel((x - 0.17 * y) / 6.7, (y - .21 * x) / 5.4)
        near = (close_z * az + close_x * ax) / total
        face += close * (.70 * near - .48 * face)
    # Compacted fines fill the crevices; a weathered rind on exposed plates
    # retains their contrast. Low amplitudes in the source stay in the flats.
    face += 16 * (smooth(12, 49, face) - smooth(-12, -48, face))
    return strength * face * (1.24 - 1.01 * smooth(700, 1600, -z))


def ground_detail(x, y, z, rise):
    """Dry outwash and exposed scree share the same world-space stone source."""
    rock = rock_texel((x + .14 * z) / 2.6, (z - .17 * x) / 2.6)
    aggregate = noise(x + .22 * z, z, 3.9)
    fines = smooth(-.29, .41, aggregate + .014 * rock)
    bed = 1 - smooth(5, 17, abs(x - channel(z)))
    scree = smooth(.23, .95, rise) * (1 - smooth(54, 100, y))
    coverage = (.24 + .76 * max(bed, scree)) * (1 - smooth(58, 103, y))
    return coverage * (rock * (.2 + .75 * fines) - 16 * (1 - fines))


def write_material(path, origin_x, origin_z, resolution, surface):
    # Two padded texels on either side give the adjoining page the same
    # bilinear interpolation along the shared world edge at the base mip.
    size = resolution + 4
    cell = TILE * STEP / resolution
    rows = bytearray()
    for j in range(-2, resolution + 2):
        rows.append(0)
        z = origin_z + (j + .5) * cell
        for i in range(-2, resolution + 2):
            x = origin_x + (i + .5) * cell
            m = ((int(x * 16) * 19349663) ^ (int(z * 16) * 73856093)) & 0xFFFFFFFF
            m = ((m ^ (m >> 16)) * 0x45D9F3B) & 0xFFFFFFFF
            y, rise, dx, dz = surface.sample(x, z)
            color = pigment(x, y, z, rise)
            color = rock_face_albedo(x, y, z, dx, dz, rise, color)
            detail = ((m & 255) / 255 - .5) * 7
            detail += 6 * noise(x + z * .61, z, 2.6)
            if resolution >= 192:
                # Limit photographed gravel to texel footprints that can
                # represent it. Distant texture pages hold macroscopic rock.
                detail += ground_detail(x, y, z, rise) * (1 - smooth(200, 470, -z))
            detail = detail * (1 - .94 * smooth(640, 1540, -z)) + rock_detail(x, y, z, dx, dz, rise)
            rows.extend(min(255, max(0, round(c + detail))) for c in color)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + png_chunk(
        b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)
    ) + png_chunk(b"IDAT", zlib.compress(rows, 5)) + png_chunk(b"IEND", b""))


class Surface:
    """One height packet and its shared vertex gradients."""

    def __init__(self, heights):
        self.heights = heights
        self.gradients = [
            (self.vertex(i + 1, j) - self.vertex(i - 1, j),
             self.vertex(i, j + 1) - self.vertex(i, j - 1))
            for j in range(NZ) for i in range(NX)
        ]
        self.rise = [sqrt(dx * dx + dz * dz) / (2 * STEP) for dx, dz in self.gradients]

    def vertex(self, i, j):
        if 0 <= i < NX and 0 <= j < NZ:
            return self.heights[i + NX * j]
        return elevation(X0 + i * STEP, Z0 + j * STEP)

    def sample(self, x, z):
        x = min(NX - 1, max(0, (x - X0) / STEP))
        z = min(NZ - 1, max(0, (z - Z0) / STEP))
        i, j = min(NX - 2, int(x)), min(NZ - 2, int(z))
        u, v = x - i, z - j
        a, c = i + NX * j, i + 1 + NX * (j + 1)
        if v >= u:
            b = a + NX
            weights = (1 - v, v - u, u)
        else:
            b = a + 1
            weights = (1 - u, u - v, v)
        w0, w1, w2 = weights
        h, r = self.heights, self.rise
        g = self.gradients
        return (w0 * h[a] + w1 * h[b] + w2 * h[c],
                w0 * r[a] + w1 * r[b] + w2 * r[c],
                w0 * g[a][0] + w1 * g[b][0] + w2 * g[c][0],
                w0 * g[a][1] + w1 * g[b][1] + w2 * g[c][1])


def route_positions(surface):
    return {name: [dict(position_m=[x, surface.sample(x, z)[0] + 1.65, z],
                        target_m=[a, surface.sample(a, b)[0] + h, b]) for x, z, a, b, h in route]
            for name, route in ROUTES.items()}

def generate(root):
    root.mkdir(parents=True, exist_ok=False)
    products = root / "assets"
    products.mkdir()
    heights = [elevation(X0 + i * STEP, Z0 + j * STEP) for j in range(NZ) for i in range(NX)]
    ground = struct.pack("<Iii4f", 1, NX, NZ, STEP, X0, 0, Z0)
    ground += struct.pack(f"<{len(heights)}f", *heights)
    (root / "ground.bin").write_bytes(ground)
    surface = Surface(struct.unpack_from(f"<{len(heights)}f", ground, 28))
    tiles = []
    for row in range(ROWS):
        for col in range(COLS):
            tiles.append(write_tile(products, row, col, surface))
    write_json(root / "valley-source.json", dict(
        schema=1,
        material_detail_sha256=hashlib.sha256(
            Path(__file__).with_name("surface.wgsl").read_bytes()
        ).hexdigest(),
        source_revision=hashlib.sha256(
            Path(__file__).read_bytes() + Path(__file__).with_name("shape.py").read_bytes()
            + Path(__file__).with_name("survey-relief.u16.zlib").read_bytes()
            + Path(__file__).with_name("surface.wgsl").read_bytes()
            + ROCK_PATH.read_bytes() + FACE_PATH.read_bytes()
        ).hexdigest(),
        ground_sha256=hashlib.sha256(ground).hexdigest(),
        fine_ground="ground.bin", origin_m=[X0, 0, Z0], spacing_m=STEP,
        dimensions=[NX, NZ], tiles=tiles, routes=route_positions(surface)))


def write_tile(products, row, col, surface):
    def height(i, j):
        return surface.vertex(col * TILE + i, row * TILE + j)

    origin_x, origin_z = X0 + STEP * col * TILE, Z0 + STEP * row * TILE
    on_walk = row >= ROWS - 2 and col in (3, 4)
    visible_flank = row >= ROWS - 4 and 1 <= col <= 6
    close_face = col == 4 and row >= ROWS - 2
    resolution = 1024 if close_face else 768 if on_walk else 256 if visible_flank else 96
    texture = f"stone-{col:02}-{row:02}"
    write_material(products / f"{texture}.png", origin_x, origin_z, resolution, surface)

    def fine_bank(i, j, stride):
        if not (0 <= i < TILE and 0 <= j < TILE):
            return False
        # Every macro cell containing any bank sample retains its exact fine
        # triangles. The fringe of the next macro cell uses its fine edge.
        for dz in range(stride + 1):
            river = channel(origin_z + STEP * (j + dz))
            lo = origin_x + STEP * i
            hi = lo + STEP * stride
            if lo <= river + 19 and hi >= river - 19:
                return True
        return False

    grid = []
    for j in range(TILE + 1):
        for i in range(TILE + 1):
            x, z = X0 + STEP * (col * TILE + i), Z0 + STEP * (row * TILE + j)
            dx, dz = surface.gradients[(col * TILE + i) + (row * TILE + j) * NX]
            uv = tuple((2 + resolution * k / TILE) / (resolution + 4) for k in (i, j))
            grid.append((x, height(i, j), z, *unit(-dx, 2 * STEP, -dz), *uv))
    limits = [[fn(v[k] for v in grid) for k in range(3)] for fn in (min, max)]
    lods, previous = [], 0
    for stride in STRIDES:
        error = error_bound(stride, height, fine_bank)
        if stride != 1:
            error = max(previous + 1 / 1024, error)
        previous = error
        name = f"ground-{col:02}-{row:02}-{stride}"
        triangles = list(indices_for(stride, lambda i, j: i + (TILE + 1) * j, fine_bank))
        write_mesh(products, name, grid, triangles)
        lods.append(dict(mesh=name, error_m=error, triangles=len(triangles)))
    return dict(patch=[col, row], texture=texture, min=limits[0], max=limits[1], lods=lods)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    generate(parser.parse_args().output)
