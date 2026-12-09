#!/usr/bin/env python3
"""Materialize the bounded terrain source. Pass a new scratch output directory."""

import argparse
import hashlib
import json
import struct
import zlib
from math import atan2, ceil, degrees, floor, sqrt
from pathlib import Path

from shape import (
    COLS,
    GROUND_EARTH,
    GROUND_NEEDLES,
    GROUND_ROCK,
    GROUND_SCREE,
    LANDMARKS,
    NX,
    NZ,
    ROUTES,
    ROWS,
    STEP,
    TILE,
    X0,
    Z0,
    channel,
    elevation,
    ground_fields,
    noise,
    smooth,
)

BANK_KIT_FILES = (
    "floor-colour.jpg",
    "floor-normal.linear.jpg",
    "bank-rock.gltf",
    "bank-rock.bin",
    "rock-colour.jpg",
    "rock-normal.linear.jpg",
    "bank-deadwood.gltf",
    "bank-deadwood.bin",
    "deadwood-colour.png",
    "deadwood-normal.linear.png",
)
DELIVERY_JSON = Path(__file__).resolve().parents[1] / "riverbank-kit-source/delivery.json"

# World-space bounds for the walking-distance dressed east bank & soil slope.
# Covers every walking-distance cell from the channel centreline up onto the soil slope
# so no 2 m mesh-partition corner ever sits underfoot in the foreground; surface.wgsl
# blends smoothly from pine-needle forest floor into a stony cobble margin at the
# waterline and matches the adjoining terrain tile's exact linear albedo on every edge.
BANK_FLOOR_X = (-26.0, 20.0)
BANK_FLOOR_Z = (-48.0, 32.0)
BANK_FLOOR_MIN_CHANNEL_DIST = 0.0


def is_dressed_bank_cell(wx, wz):
    """True when all four corners of the 2 m cell lie inside the dressed east-bank envelope."""
    for dx in (0.0, STEP):
        for dz in (0.0, STEP):
            x, z = wx + dx, wz + dz
            if not (BANK_FLOOR_X[0] <= x <= BANK_FLOOR_X[1] and BANK_FLOOR_Z[0] <= z <= BANK_FLOOR_Z[1]):
                return False
            if (x - channel(z)) < BANK_FLOOR_MIN_CHANNEL_DIST:
                return False
    return True

STRIDES = (1, 2, 8)
ROCK_SIZE = 128
ROCK_PATH = Path(__file__).with_name("rock-face-detail.gray.zlib")
ROCK = zlib.decompress(ROCK_PATH.read_bytes())
# The rock-relief shading normal baked by detail.py, drawn through COOKED-DRAW WP2's
# slope-aligned charts and pinned at its scale and strength.
DETAIL_PATH = Path(__file__).with_name("rock-relief.linear.png")
DETAIL_NAME = "rock-relief"
DETAIL_METRES_PER_REPEAT = 4.6
DETAIL_STRENGTH = 1.55
if len(ROCK) != ROCK_SIZE * ROCK_SIZE:
    raise ValueError("Rock face source disagrees with its raster dimensions")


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


def indices_for(stride, index, fine_bank, skip_cell=None):
    for z in range(0, TILE, stride):
        for x in range(0, TILE, stride):
            step = 1 if fine_bank(x, z, stride) else stride
            for j in range(z, z + stride, step):
                for i in range(x, x + stride, step):
                    if step == 1 and skip_cell is not None and skip_cell(i, j):
                        continue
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
    earth = (98 + 24 * grain, 82 + 18 * grain, 63 + 14 * grain)
    needles = (74 + 16 * grain, 72 + 18 * grain, 47 + 12 * grain)
    scree = (146 + 40 * joint, 139 + 36 * joint, 127 + 30 * joint)
    granite = (120 + 34 * joint, 125 + 35 * joint, 129 + 36 * joint)
    alluvium = (118 + 30 * grain, 112 + 28 * grain, 100 + 25 * grain)
    snow_line = y + 62 * fold - 31 * joint
    snow = smooth(310, 402, snow_line) * (1 - smooth(0.87, 1.77, rise))
    near_colour = [
        ((e + (g - e) * cover * (1 - alpine) + (r - e) * alpine * (1 - stone))
         * (1 - stone) + q * stone) * (1 - gravel_margin)
        + a * gravel_margin + snow * white
        for e, g, q, r, a, white in zip(earth, needles, granite, scree, alluvium, (80, 84, 87))
    ]
    # Lithology follows the authored spans of the ridges. Keep high local
    # contrast on the warm foreground rock and limit it on the farther rock.
    # The light transport still supplies view-dependent aerial perspective.
    slate = smooth(450, 640, -z) * (1 - smooth(820, 1010, -z))
    slate *= smooth(26, 83, y) * (1 - smooth(-94, 64, x))
    granite_range = smooth(883, 1160, -z)
    skyline = smooth(1440, 1700, -z)
    # Above the hanging snowline the headwall holds snow in cirques and
    # gulleys. Exposed steeper ribs break up the lower snow boundary.
    drift = noise(x + .24 * z, y * 1.8, 41)
    snowfield = smooth(227, 392, y + 95 * drift + 33 * joint)
    snowfield *= 1 - .88 * smooth(0.78, 1.67, rise)
    snow = snow * (1 - skyline) + skyline * max(snow, snowfield)
    result = []
    for c, middle, back, far, frost in zip(
        near_colour, (92, 63, 48), (47, 60, 79), (111, 139, 173), (229, 239, 249)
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
            # In the near/mid valley (-z < 480 m), keep the 16.7 cm/texel tile albedo
            # free of high-frequency blotches so close slopes (2–15 m) and steep faces
            # (50–65 m) do not magnify blurry texel blobs. Pixel-resolution 3D rock,
            # fracture, and scree relief lives in surface.wgsl + rock-relief.linear.png.
            # Scale near macro albedo up for headroom so surface.wgsl's [0, 1] multiplier
            # can brighten rock shelves and scree highlights without clipping at 1.0.
            far_detail = smooth(280, 480, -z)
            near_headroom = 1.0 + 0.38 * (1.0 - smooth(420, 620, -z))
            detail = ((m & 255) / 255 - .5) * (3 + 4 * far_detail)
            detail += 4 * noise(x + z * .61, z, 9.5) * (1 - far_detail)
            detail += 6 * noise(x + z * .61, z, 2.6) * far_detail
            if resolution >= 192 and far_detail > 0:
                detail += ground_detail(x, y, z, rise) * far_detail * (1 - smooth(200, 470, -z))
            detail = detail * (1 - .94 * smooth(640, 1540, -z)) + rock_detail(x, y, z, dx, dz, rise) * far_detail
            rows.extend(min(255, max(0, round((c + detail) * near_headroom))) for c in color)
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

def write_surface_fields(root, surface):
    """Pack per-vertex ground class, planting weight and surface relief for C05 consumers."""
    words = []
    for j in range(NZ):
        z = Z0 + j * STEP
        for i in range(NX):
            x = X0 + i * STEP
            idx = i + NX * j
            y = surface.heights[idx]
            rise = surface.rise[idx]
            cls, weight, relief_m = ground_fields(x, y, z, rise)
            w_u8 = min(255, max(0, round(weight * 255.0)))
            r_u16 = min(65535, max(0, round(relief_m * 10000.0)))
            words.append((cls & 0xFF) | (w_u8 << 8) | (r_u16 << 16))
    payload = struct.pack("<Iii4f", 1, NX, NZ, STEP, X0, 0, Z0)
    payload += struct.pack(f"<{len(words)}I", *words)
    (root / "surface.bin").write_bytes(payload)
    return hashlib.sha256(payload).hexdigest()


def write_dressed_bank_floor(products, surface):
    """Emit the walking-distance forest-floor mesh on exact fine terrain triangles."""
    ix0 = max(0, int((BANK_FLOOR_X[0] - X0) // STEP))
    ix1 = min(NX - 1, int((BANK_FLOOR_X[1] - X0) // STEP))
    iz0 = max(0, int((BANK_FLOOR_Z[0] - Z0) // STEP))
    iz1 = min(NZ - 1, int((BANK_FLOOR_Z[1] - Z0) // STEP))
    w = ix1 - ix0 + 1
    grid = []
    for j in range(iz0, iz1 + 1):
        z = Z0 + j * STEP
        for i in range(ix0, ix1 + 1):
            x = X0 + i * STEP
            idx = i + NX * j
            dx, dz = surface.gradients[idx]
            # Exact 2.0 m x 2.0 m world repeat matching FOREST-ASSETS WP1 floor-colour.
            grid.append((x, surface.heights[idx], z, *unit(-dx, 2 * STEP, -dz), x / 2.0, z / 2.0))
    triangles = []
    for j in range(iz0, iz1):
        wz = Z0 + j * STEP
        for i in range(ix0, ix1):
            wx = X0 + i * STEP
            if not is_dressed_bank_cell(wx, wz):
                continue
            li, lj = i - ix0, j - iz0
            a = li + w * lj
            b = li + w * (lj + 1)
            c = (li + 1) + w * (lj + 1)
            d = (li + 1) + w * lj
            # Match SIM-3D's 00-11 diagonal exactly.
            triangles.append((a, b, c))
            triangles.append((a, c, d))
    write_mesh(products, "dressed-bank-floor", grid, triangles)
    return len(triangles)


def stage_bank_kit(products, bank_kit_dir, surface):
    """Copy hash-verified FOREST-ASSETS WP1 sources and emit unit-scale bank placements."""
    delivery = json.loads(DELIVERY_JSON.read_text())
    candidates = [
        bank_kit_dir / "source",
        bank_kit_dir / "deliveries" / delivery["cooked"]["root"] / "source",
        bank_kit_dir,
    ]
    source_dir = next((c for c in candidates if (c / BANK_KIT_FILES[0]).is_file()), bank_kit_dir)
    source_hashes = {}
    for filename in BANK_KIT_FILES:
        src = source_dir / filename
        if not src.is_file():
            raise FileNotFoundError(f"Missing FOREST-ASSETS WP1 source {src}")
        data = src.read_bytes()
        expected = delivery["source"][filename]
        actual_sha = hashlib.sha256(data).hexdigest()
        if len(data) != expected["bytes"] or actual_sha != expected["sha256"]:
            raise ValueError(f"FOREST-ASSETS WP1 source mismatch for {filename}")
        (products / filename).write_bytes(data)
        source_hashes[filename] = expected
    floor_triangles = write_dressed_bank_floor(products, surface)
    # Unit-scale props seated at local y = 0 directly on the fine triangle surface.
    placements = [
        dict(
            role="forest_floor",
            mesh="dressed-bank-floor",
            texture="floor-colour",
            detail_normal="floor-normal",
            detail_metres_per_repeat=2.0,
            detail_strength=1.0,
            translation_m=[0.0, 0.0, 0.0],
            yaw_degrees=0.0,
            scale=[1.0, 1.0, 1.0],
            base_colour=[0.86, 0.81, 0.74, 1.0],
            roughness=0.8849,
            triangles=floor_triangles,
        ),
    ]
    rock_tris = delivery["geometry"]["rock"]["triangles"]
    for x, z, yaw in [
        (-13.8, -19.0, 112.0),
        (-14.6, -7.5, 22.0),
        (-16.2, 1.5, 185.0),
        (-10.8, 3.8, 58.0),
        (-3.2, 1.8, 142.0),
        (-26.5, -16.0, 240.0),
        (-30.5, 4.0, 310.0),
        # Mid-distance soil slope boulder clusters so the slope reads as rocky mountain forest.
        (0.8, -3.2, 34.0),
        (3.4, -1.5, 208.0),
        (-1.4, 8.8, 86.0),
        (4.6, 6.2, 275.0),
        (-7.6, -11.8, 164.0),
    ]:
        y = surface.sample(x, z)[0]
        placements.append(dict(
            role="granite",
            mesh="bank-rock",
            texture="rock-colour",
            detail_normal="rock-normal",
            detail_metres_per_repeat=1.0,
            detail_strength=1.0,
            translation_m=[x, y, z],
            yaw_degrees=yaw,
            scale=[1.0, 1.0, 1.0],
            base_colour=[1.0, 1.0, 1.0, 1.0],
            roughness=0.8471,
            triangles=rock_tris,
        ))
    wood_tris = delivery["geometry"]["deadwood"]["triangles"]
    for x, z in [
        (-9.8, -1.5),
        (-7.4, -16.5),
        (-5.2, 4.0),
        (1.6, 4.8),
        (-3.6, -7.8),
    ]:
        y, _, dx, dz = surface.sample(x, z)
        # Align each 4 m unit-scale deadwood log along the local level contour
        # so both ends rest flush against the forest floor with local y = 0.
        contour_yaw = degrees(atan2(dx, -dz))
        placements.append(dict(
            role="deadwood",
            mesh="bank-deadwood",
            texture="deadwood-colour",
            detail_normal="deadwood-normal",
            detail_metres_per_repeat=1.0,
            detail_strength=1.0,
            translation_m=[x, y, z],
            yaw_degrees=contour_yaw,
            scale=[1.0, 1.0, 1.0],
            base_colour=[1.0, 1.0, 1.0, 1.0],
            roughness=0.771,
            triangles=wood_tris,
        ))
    return dict(
        delivery_root=delivery["cooked"]["root"],
        source_dependencies=source_hashes,
        placements=placements,
    )


def generate(root, bank_kit=None):
    root.mkdir(parents=True, exist_ok=False)
    products = root / "assets"
    products.mkdir()
    heights = [elevation(X0 + i * STEP, Z0 + j * STEP) for j in range(NZ) for i in range(NX)]
    ground = struct.pack("<Iii4f", 1, NX, NZ, STEP, X0, 0, Z0)
    ground += struct.pack(f"<{len(heights)}f", *heights)
    (root / "ground.bin").write_bytes(ground)
    surface = Surface(struct.unpack_from(f"<{len(heights)}f", ground, 28))
    surface_sha256 = write_surface_fields(root, surface)
    (products / f"{DETAIL_NAME}.linear.png").write_bytes(DETAIL_PATH.read_bytes())
    dressed = bank_kit is not None
    tiles = []
    for row in range(ROWS):
        for col in range(COLS):
            tiles.append(write_tile(products, row, col, surface, dressed=dressed))
    manifest = dict(
        schema=1,
        material_detail_sha256=hashlib.sha256(
            Path(__file__).with_name("surface.wgsl").read_bytes()
        ).hexdigest(),
        source_revision=hashlib.sha256(
            Path(__file__).read_bytes() + Path(__file__).with_name("shape.py").read_bytes()
            + Path(__file__).with_name("survey-relief.u16.zlib").read_bytes()
            + Path(__file__).with_name("surface.wgsl").read_bytes()
            + ROCK_PATH.read_bytes() + DETAIL_PATH.read_bytes()
        ).hexdigest(),
        detail_normal=dict(
            texture=DETAIL_NAME,
            sha256=hashlib.sha256(DETAIL_PATH.read_bytes()).hexdigest(),
            metres_per_repeat=DETAIL_METRES_PER_REPEAT,
            strength=DETAIL_STRENGTH,
        ),
        ground_sha256=hashlib.sha256(ground).hexdigest(),
        fine_ground="ground.bin",
        surface_sha256=surface_sha256,
        surface_fields="surface.bin",
        landmarks=LANDMARKS,
        origin_m=[X0, 0, Z0], spacing_m=STEP,
        dimensions=[NX, NZ], tiles=tiles, routes=route_positions(surface))
    if bank_kit is not None:
        manifest["bank_kit"] = stage_bank_kit(products, bank_kit, surface)
    write_json(root / "valley-source.json", manifest)


def write_tile(products, row, col, surface, *, dressed=False):
    def height(i, j):
        return surface.vertex(col * TILE + i, row * TILE + j)

    origin_x, origin_z = X0 + STEP * col * TILE, Z0 + STEP * row * TILE
    on_walk = row >= ROWS - 2 and col in (3, 4)
    visible_flank = row >= ROWS - 4 and 1 <= col <= 6
    resolution = 768 if on_walk else 256 if visible_flank else 96
    texture = f"stone-{col:02}-{row:02}"
    write_material(products / f"{texture}.png", origin_x, origin_z, resolution, surface)

    def fine_bank(i, j, stride):
        if not (0 <= i < TILE and 0 <= j < TILE):
            return False
        # Every macro cell containing any bank sample or dressed forest-floor cell
        # retains its exact fine triangles. The fringe of the next macro cell uses its fine edge.
        lo = origin_x + STEP * i
        hi = lo + STEP * stride
        zlo = origin_z + STEP * j
        zhi = zlo + STEP * stride
        if dressed and lo < BANK_FLOOR_X[1] and hi > BANK_FLOOR_X[0] and zlo < BANK_FLOOR_Z[1] and zhi > BANK_FLOOR_Z[0]:
            return True
        for dz in range(stride + 1):
            river = channel(origin_z + STEP * (j + dz))
            if lo <= river + 19 and hi >= river - 19:
                return True
        return False

    skip_cell = None
    if dressed:
        skip_cell = lambda i, j: is_dressed_bank_cell(origin_x + STEP * i, origin_z + STEP * j)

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
        triangles = list(indices_for(stride, lambda i, j: i + (TILE + 1) * j, fine_bank, skip_cell))
        write_mesh(products, name, grid, triangles)
        lods.append(dict(mesh=name, error_m=error, triangles=len(triangles)))
    return dict(patch=[col, row], texture=texture, min=limits[0], max=limits[1], lods=lods)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--bank-kit", type=Path, help="restored FOREST-ASSETS WP1 delivery folder")
    args = parser.parse_args()
    generate(args.output, bank_kit=args.bank_kit)
