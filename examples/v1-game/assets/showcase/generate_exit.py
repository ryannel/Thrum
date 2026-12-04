#!/usr/bin/env python3
"""Author the exit layout, cooked prop sources and sizing stand-ins."""
import argparse
import bisect
from collections import Counter, defaultdict
import json
import math
import random
import struct
import sys
import tempfile
from pathlib import Path

import generate
import standing_rock_albedo

GAME = Path(__file__).resolve().parents[2]
SOURCE = Path(__file__).resolve().parent
EXIT = GAME / 'assets/exit'
sys.path.insert(0, str(EXIT))
import exit_terrain
from solar_clearance import verify_sun
from rock_sections import cliff_mesh

ROUTE = GAME / 'routes/exit-flythrough.json'
COUNTS = (10_000, 1_500)
MESH_NAMES = ('exit-boulder', 'exit-scrub', 'exit-cactus', 'exit-standing-rock', 'exit-balloon')
SWEEP = ((8, 4), (16, 8), (32, 12))
LIGHTEST_TIER_TRIANGLES = 48
PROP_TRIANGLES = (48, 32, 48, 1248, 82)
STANDING_ROCK_ALBEDO = 'exit-standing-rock-albedo'


def read_mesh(source, name):
    doc = json.loads((source / 'terrain.gltf').read_text())
    mesh, = (mesh for mesh in doc['meshes'] if mesh['name'] == name)
    primitive, = mesh['primitives']
    buffers = [(source / buffer['uri']).read_bytes() for buffer in doc['buffers']]

    def read(index, fmt, component):
        accessor = doc['accessors'][index]
        view = doc['bufferViews'][accessor['bufferView']]
        assert accessor['componentType'] == component and 'byteStride' not in view
        start = view.get('byteOffset', 0) + accessor.get('byteOffset', 0)
        end = start + accessor['count'] * struct.calcsize(fmt)
        return list(struct.iter_unpack(fmt, buffers[view['buffer']][start:end]))

    positions = read(primitive['attributes']['POSITION'], '<3f', 5126)
    indices = read(primitive['indices'], '<H', 5123)
    triangles = [tuple(item[0] for item in indices[i:i + 3])
                 for i in range(0, len(indices), 3)]
    return positions, triangles


class Terrain:
    """Sample the actual position and index accessors of the shipped glTF."""

    def __init__(self, source=EXIT):
        self.positions, self.triangles = read_mesh(source, 'terrain')
        # Exit subdivisions are contained by the original grid cells.
        # Bin the actual indexed triangles for both height and sight-line queries.
        xs, zs = generate.terrain_axes()
        f32 = lambda v: struct.unpack('<f', struct.pack('<f', v))[0]
        self.xs = [f32(x) for x in xs]
        self.depths = [-f32(z) for z in zs]
        self.cells = [[] for _ in range((len(xs) - 1) * (len(zs) - 1))]
        for tri in self.triangles:
            a, b, c = (self.positions[index] for index in tri)
            i = bisect.bisect_right(self.xs, (a[0] + b[0] + c[0]) / 3) - 1
            j = bisect.bisect_right(self.depths, -(a[2] + b[2] + c[2]) / 3) - 1
            assert all(self.xs[i] <= p[0] <= self.xs[i + 1]
                       and self.depths[j] <= -p[2] <= self.depths[j + 1] for p in (a, b, c))
            self.cell(i, j).append(tri)
        assert all(self.cells)

    def cell(self, i, j):
        return self.cells[j * (len(self.xs) - 1) + i]

    def height(self, x, z):
        assert self.xs[0] <= x < self.xs[-1] and self.depths[0] <= -z < self.depths[-1]
        i = bisect.bisect_right(self.xs, x) - 1
        j = bisect.bisect_right(self.depths, -z) - 1
        for triangle in self.cell(i, j):
            a, b, c = (self.positions[index] for index in triangle)
            determinant = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2])
            u = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / determinant
            v = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / determinant
            if min(u, v, 1 - u - v) >= -1e-8:
                return u * a[1] + v * b[1] + (1 - u - v) * c[1]
        raise ValueError(f'point outside shipped terrain triangles at {(x, z)}')


def path_distance(x, z, keys):
    distance = math.hypot(x, z - 16)
    for a, b in zip(keys, keys[1:]):
        dx, dz = b[0] - a[0], b[2] - a[2]
        phase = ((x - a[0]) * dx + (z - a[2]) * dz) / (dx * dx + dz * dz)
        t = min(1, max(0, phase))
        distance = min(distance, math.hypot(x - a[0] - t * dx, z - a[2] - t * dz))
    return distance


def lookout_distance(x, z):
    west, east = generate.LOOKOUT_X_EDGES
    north, south = generate.LOOKOUT_Z_EDGES
    return math.hypot(max(west - x, x - east, 0), max(north - z, z - south, 0))


def clear_still_position(x, z, scale, keys):
    return (abs(x) <= 8000 and abs(z) <= 8000 and lookout_distance(x, z) >= 2 * scale
            and path_distance(x, z, keys) >= 10 + 2 * scale
            and not any(math.hypot(x - px, z - pz) < 3 + 2 * scale
                        for px, pz in [(-3.4, -5), (3.8, -7)]))


def route_eyes():
    return [key['eye'] for key in json.loads(ROUTE.read_text())['keys']]


def loop_position(center, extent, period, offset, tick):
    angle = math.tau * ((tick + offset) % period) / period
    return (center[0] + extent[0] * math.cos(angle),
            center[1] + extent[1] * math.sin(angle),
            center[2] + extent[2] * math.sin(angle))


# Coordinates are in the exit's world space. Use elongated patches down the
# slope, with breaks where the camera looks through to the valley floor.
NEAR_PATCHES = (
    (34, -72, 10), (46, -87, 12), (57, -101, 11), (76, -118, 14),
    (-48, -74, 10), (-55, -96, 13), (-64, -116, 10), (-72, -130, 9),
    (-74, -143, 12), (44, -163, 13), (-104, -218, 15), (3, -246, 17),
    (-189, -316, 17), (-58, -355, 14), (-215, -460, 16), (-91, -499, 18),
    (-251, -592, 17), (-121, -671, 18), (-58, -787, 21), (-160, -838, 22),
    (-85, -12, 9), (-110, 31, 11), (-165, -26, 13), (-213, 37, 17),
    (-279, -78, 20), (-360, 12, 22), (-451, -47, 21),
)

# One mixed pocket in the lee of two larger stones, a patch spreading
# across the opposing shoulder, and two outcrops on the valley spurs.
# Yaw opens the cacti's elbows from the lookout and from the cross-slope
# view on departure.
# x, z, mesh, scale, optional authored yaw
LOOKOUT_PROPS = (
    (-37.8, -49.3, 1, 1.99, -.82), (-35.5, -50.5, 2, 2.57, -.31),
    (-32.8, -49.4, 1, 2.05, .61), (-30.1, -49.0, 0, .62, -1.32),
    # A low fractured bed behind smaller detached talus. The talus does
    # not repeat the bed's scar, or hide the cactus when seen from the lane.
    (-39.9, -58.2, 3, 4.90, -.56), (-33.9, -54.0, 0, 1.23, 1.86),
    (31.0, -51.8, 3, 3.21, 2.11), (26.4, -49.2, 1, 1.95, .36),
    (33.4, -48.3, 0, 1.05, -1.0),
    (50.5, -50.2, 1, 2.15, .55), (47.4, -50.8, 0, 1.71, -.28),
    # Leave an unplanted break between these ledge stones and this
    # downslope pocket, including in the side-on view of the shoulder.
    (31.0, -68.5, 0, 2.40, -.72), (30.5, -62.2, 1, 2.26, -.61),
    (33.0, -63.5, 2, 1.98, -.32), (40.5, -70.3, 0, 2.53, -.44),
    (37.4, -67.7, 1, 2.07, 1.19), (34.0, -66.7, 2, 1.65, .35),
    (-538.0, -1234.0, 0, 12.52, -.51), (-516.0, -1248.0, 0, 8.19, -.44),
    (-505.0, -1230.0, 2, 4.29, -.47), (-553.0, -1226.0, 1, 3.19, 1.1),
    (594.0, -1425.0, 0, 13.93, .53), (617.0, -1439.0, 0, 9.97, -.73),
    (605.0, -1422.0, 2, 5.18, -.35),
)


# Keep readable anchors in the first patches that show above the rim during
# the central departure. Use positions from the seeded scatter and leave all
# the smaller neighbours, bare gaps and population counts in place.
DEPARTURE_ANCHORS = {
    (-204.7715, -456.5843): (2, 6.10, -0.25),
    (-206.4813, -450.9679): (2, 4.40, 0.41),
    (-206.8025, -465.8725): (1, 3.56, 0.61),
    (-200.5524, -465.6763): (0, 4.27, None),
    (-84.0939, -484.8579): (2, 6.55, -0.26),
    (-90.8872, -479.6249): (1, 3.26, None),
    (-79.6596, -475.4592): (0, 3.86, None),
    (-75.4847, -511.8918): (2, 3.58, 0.44),
    (88.6264, -484.3086): (1, 3.43, 0.68),
    (80.3403, -501.5552): (0, 6.25, None),
    (86.1313, -531.1971): (1, 4.70, 0.17),
    (-238.7872, -603.2432): (2, 6.90, -0.11),
    (-240.2443, -584.4175): (1, 3.69, None),
    (-238.9648, -596.7014): (0, 4.35, None),
    (179.7356, -691.1723): (2, 4.06, 0.31),
    (176.1971, -690.6397): (1, 3.28, None),
    (172.5013, -698.2162): (0, 4.41, None),
}

# Retain the populated Ground weather witnesses on the same boulder faces.
RAIN_BOULDERS = {
    3801: (-19.4358, -125.8275, 2.222451, 1.965, 3),
    7899: (-112.5905, -411.7874, -2.008691, 2.094, 1),
}

# A saguaro stand on the lower shoulder, a broken scrub apron and a
# stone fan. The centres progress along the valley rather than forming
# regularly spaced islands. The listed extents run across and down the fan.
DEPARTURE_PATCHES = (
    (-125., -287., 37., 55., {2: 15, 1: 8}),
    (10., -368., 47., 29., {1: 21, 2: 3}),
    (142., -490., 32., 66., {0: 19, 1: 9, 2: 4}),
)


def shape_departure_patches(entities, terrain, keys):
    """Rehome existing stills without changing row counts or the retained loops."""
    rng = random.Random(0xDAE573)
    cells = {}
    for i, prop in enumerate(entities[COUNTS[1]:], COUNTS[1]):
        _, _, x, _, z, _, _ = prop
        cells.setdefault((math.floor(x/16), math.floor(z/16)), []).append(i)
    # Draw from the broad east scatter well outside the ordinary departure,
    # leaving both the lookout and the existing planted pockets in place.
    pool = {0: [], 1: [], 2: []}
    for i in range(COUNTS[1]+680, len(entities)):
        mesh, _, x, _, z, _, _ = entities[i]
        if x > 620 and -850 < z < -50 and i not in RAIN_BOULDERS:
            pool[mesh].append(i)
    for px, pz, width, length, mix in DEPARTURE_PATCHES:
        for mesh, count in mix.items():
            for _ in range(count):
                i = pool[mesh].pop()
                old = entities[i]
                scale = round(rng.uniform(*((1.7, 4.7), (1.3, 3.8), (2.1, 5.7))[mesh]), 3)
                for _ in range(400):
                    u, v = rng.uniform(-1, 1), rng.uniform(-1, 1)
                    if u*u + v*v >= 1:
                        continue
                    x = round(px+width*u+.31*length*v, 4)
                    z = round(pz+length*v, 4)
                    if not clear_still_position(x, z, scale, keys):
                        continue
                    y = terrain.height(x, z)
                    if any(abs(terrain.height(x+dx, z+dz)-y) > 1.12*scale
                           for dx,dz in ((scale, 0), (-scale, 0), (0, scale), (0, -scale))):
                        continue
                    cx, cz = math.floor(x/16), math.floor(z/16)
                    neighbours = (entities[j] for ax in range(cx-1, cx+2)
                                  for az in range(cz-1, cz+2) for j in cells.get((ax, az), ()))
                    if any(math.hypot(x-a, z-b) < .91*(scale+size)
                           for _, _, a, _, b, _, size in neighbours):
                        continue
                    cells[math.floor(old[2]/16), math.floor(old[4]/16)].remove(i)
                    cells.setdefault((cx, cz), []).append(i)
                    entities[i] = [mesh, old[1], x, round(y, 4), z, old[5], scale]
                    break
                else:
                    raise ValueError(f'no departure patch footing for slot {i} near {(px, pz)}')


def balloon_flights(rng, terrain):
    # Near flights have individually readable baskets. More distant flights
    # occupy separate bearings and elevation bands, not a uniform sky field.
    # x, z, altitude, horizontal spread, count, starting phase
    near = (
        (-178, -485, 317, 61, 7, .23),
        (95, -705, 373, 78, 8, .18),
        (491, -1150, 353, 115, 11, .68),
        (-456, -1230, 442, 122, 12, .72),
        (-516, -194, 351, 62, 7, .04),
        (-820, 263, 385, 84, 8, .52),
        (-1450, -485, 418, 125, 12, .55),
    )
    count = sum(group[4] for group in near)
    flights = [(group, True) for group in near]
    while count < COUNTS[1]:
        angle, distance = rng.uniform(-math.pi, math.pi), rng.uniform(2300, 6300)
        size = min(COUNTS[1] - count, rng.randrange(13, 30))
        flights.append(((distance * math.sin(angle), min(2580, distance * math.cos(angle)),
                         rng.uniform(230, 585), rng.uniform(92, 163), size,
                         rng.random()), False))
        count += size
    for (x, z, altitude, spread, size, starting_phase), nearby in flights:
        extent_x = rng.uniform(32, 54)
        extent_z = rng.uniform(25, 55)
        period = rng.randrange(7600, 12400)
        # During the held take start near the broadside of the ellipse. The
        # shared phase keeps the members drifting together, with small offsets.
        phase = round(starting_phase * period)
        distance = math.hypot(x, z - 16)
        rx, rz = x / distance, (z - 16) / distance
        palette = rng.randrange(4)
        offsets = []
        for index in range(size):
            while True:
                u, v = rng.uniform(-1, 1), rng.uniform(-1, 1)
                separation = .44 if nearby else .24
                if u*u + v*v > 1 or any(math.hypot(u-a, v-b) < separation for a, b in offsets):
                    continue
                offsets.append((u, v))
                break
            if nearby:
                # Spread across the view from the lookout, not just on the
                # ground plane where the closest silhouettes would overlap.
                depth = rng.uniform(-.72, .72)
                px = x + spread * (-rz*u + rx*depth)
                pz = z + spread * (rx*u + rz*depth)
                height = altitude + spread * (.66*v + .14*u)
            else:
                px, pz = x + spread*u, z + spread*v
                height = altitude + rng.uniform(-.26, .26) * spread
            extent = (extent_x, rng.uniform(9, 17), extent_z)
            offset = (phase + rng.randrange(-125, 126)) % period
            scale = round(rng.uniform(7.5, 12.5) if nearby else rng.uniform(3.1, 7.5), 3)
            top = max(terrain.height(px + u, pz + v)
                      for u in (-extent[0], 0, extent[0]) for v in (-extent[2], 0, extent[2]))
            center = tuple(round(v, 4) for v in (px, max(top + 108, height), pz))
            extent = tuple(round(v, 3) for v in extent)
            authored = [center, extent, period, offset]
            color = palette if index % 3 == 0 else rng.randrange(4)
            position = (round(v, 4) for v in loop_position(*authored, 0))
            yield [4, color, *position, 0, scale], authored


def redistribute_far_scatter(entities, terrain, keys, first_broad_slot):
    """Break up distant lines where the lookout sees a terrain fold edge-on."""
    camera = json.loads((SOURCE / 'scene.json').read_text())['camera']
    eye = camera['position_m']
    focal = 360 / math.tan(math.radians(camera['vertical_fov_degrees'] / 2))
    ground_bins = defaultdict(set)
    view_bins = defaultdict(set)

    def ground_cell(x, z):
        return math.floor(x / 8), math.floor(z / 8)

    def lookout_pixel(x, y, z):
        # A level approximation of the 720-line lookout view is enough to
        # guard spacing. World positions and terrain heights stay authoritative.
        depth = eye[2] - z
        return 640 + focal * (x - eye[0]) / depth, 360 - focal * (y - eye[1]) / depth

    def view_cell(px, py):
        return math.floor(px / 5), math.floor(py / 5)

    def facing(x, y, z):
        dx = (terrain.height(x + 2, z) - terrain.height(x - 2, z)) / 4
        dz = (terrain.height(x, z + 2) - terrain.height(x, z - 2)) / 4
        normal = (-dx, 1, -dz)
        toward_eye = (eye[0] - x, eye[1] - y, eye[2] - z)
        return (sum(a * b for a, b in zip(normal, toward_eye, strict=True))
                / math.hypot(*normal) / math.hypot(*toward_eye))

    def view_clear(slot, pixel):
        px, py = pixel
        if not (0 <= px <= 1280 and 280 <= py <= 435):
            return True
        cx, cy = view_cell(px, py)
        for ix in range(cx - 1, cx + 2):
            for iy in range(cy - 1, cy + 2):
                for other in view_bins.get((ix, iy), ()):
                    if other != slot:
                        _, _, x, y, z, _, _ = entities[other]
                        if math.dist(pixel, lookout_pixel(x, y, z)) < 4.2:
                            return False
        return True

    def ground_clear(slot, x, y, z, scale):
        if not clear_still_position(x, z, scale, keys):
            return False
        cx, cz = ground_cell(x, z)
        for ix in range(cx - 4, cx + 5):
            for iz in range(cz - 4, cz + 5):
                for other in ground_bins.get((ix, iz), ()):
                    if other != slot:
                        _, _, ox, _, oz, _, other_scale = entities[other]
                        if math.hypot(x - ox, z - oz) < max(25, .91 * (scale + other_scale)):
                            return False
        return all(abs(terrain.height(x + dx, z + dz) - y) <= 1.12 * scale
                   for dx, dz in ((scale, 0), (-scale, 0), (0, scale), (0, -scale)))

    for slot, (_, _, x, y, z, _, _) in enumerate(entities[COUNTS[1]:], COUNTS[1]):
        ground_bins[ground_cell(x, z)].add(slot)
        if z < -1100:
            view_bins[view_cell(*lookout_pixel(x, y, z))].add(slot)

    for slot in range(first_broad_slot, len(entities)):
        mesh, color, x, y, z, yaw, scale = entities[slot]
        if z > -1400 or slot in RAIN_BOULDERS:
            continue
        # Give each slot its own stream so earlier placement retries do not
        # change the choices made for later props.
        rng = random.Random(0xB530000 + slot)
        keep = max(.02, min(1, (max(0, facing(x, y, z)) / .135) ** 2))
        if rng.random() < keep:
            continue
        for _ in range(220):
            nx = round(rng.uniform(-2450, 2080), 4)
            nz = round(rng.uniform(-3700, -1475), 4)
            ny = terrain.height(nx, nz)
            acceptance = min(1, .03 + .97 * (max(0, facing(nx, ny, nz)) / .13) ** 2)
            pixel = lookout_pixel(nx, ny, nz)
            if (rng.random() > acceptance or not view_clear(slot, pixel)
                    or not ground_clear(slot, nx, ny, nz, scale)):
                continue
            ground_bins[ground_cell(x, z)].remove(slot)
            ground_bins[ground_cell(nx, nz)].add(slot)
            view_bins[view_cell(*lookout_pixel(x, y, z))].remove(slot)
            view_bins[view_cell(*pixel)].add(slot)
            entities[slot] = [mesh, color, nx, round(ny, 4), nz, yaw, scale]
            break


def generate_layout(terrain, keys):
    rng = random.Random(0x76A11E7)
    entities, loops = map(list, zip(*balloon_flights(rng, terrain), strict=True))
    broad = [(rng.uniform(-1800, 1350), rng.uniform(-3000, 300),
              rng.uniform(23, 86)) for _ in range(118)]
    witnesses = [(row[0], row[1]) for row in RAIN_BOULDERS.values()]
    # Give close silhouettes room to read without a uniform minimum spacing
    # on the broader floor. Query adjacent bins only.
    occupied = {}
    for x, z, mesh, scale, yaw in LOOKOUT_PROPS:
        assert clear_still_position(x, z, scale, keys), (x, z, scale)
        occupied.setdefault((math.floor(x / 8), math.floor(z / 8)), []).append((x, z, scale))
        color = rng.randrange(4)
        sampled_yaw = round(rng.uniform(-math.pi, math.pi), 6)
        entities.append([mesh, color, x, round(terrain.height(x, z), 4), z,
                         sampled_yaw if yaw is None else yaw, scale])
    first_broad_slot = COUNTS[1] + 680
    for index in range(len(entities), COUNTS[0]):
        if index in RAIN_BOULDERS:
            x, z, yaw, scale, color = RAIN_BOULDERS[index]
            entities.append([0, color, x, round(terrain.height(x, z), 4), z, yaw, scale])
            continue
        close = index < first_broad_slot
        while True:
            if close:
                px, pz, radius = rng.choice(NEAR_PATCHES)
            elif rng.random() < .83:
                px, pz, radius = rng.choice(broad)
            else:
                px, pz, radius = rng.uniform(-2250, 1950), rng.uniform(-3520, 490), 90
            angle = rng.uniform(-math.pi, math.pi)
            r = radius * math.sqrt(rng.random())
            dx, dz = r*math.cos(angle), r*math.sin(angle)
            if close:
                # Skew the near drifts instead of dropping circular islands
                # onto the slope. The broad floor keeps its own distribution.
                dx, dz = .85*dx - .37*dz, 1.18*dz
            x, z = round(px + dx, 4), round(pz + dz, 4)
            mesh = rng.choices(range(4), weights=(27, 38, 22, 13))[0]
            if close:
                sizes = (2.85, 2.20, 2.30, 2.42)
            else:
                sizes = (2.25, 1.21, 1.44, 2.22)
            scale = round(sizes[mesh] * rng.uniform(.68, 1.63), 3)
            if (not clear_still_position(x, z, scale, keys)
                    or any(math.hypot(x-a, z-b) < 8 for a, b in witnesses)):
                continue
            # Avoid the near-vertical fractures. They are rock, not soil.
            y = terrain.height(x, z)
            if any(abs(terrain.height(x+dx, z+dz) - y) > 1.12 * scale
                   for dx, dz in ((scale, 0), (-scale, 0), (0, scale), (0, -scale))):
                continue
            cell_x, cell_z = math.floor(x / 8), math.floor(z / 8)
            if any(math.hypot(x-a, z-b) < .91 * (scale + other)
                   for ix in range(cell_x-1, cell_x+2) for iz in range(cell_z-1, cell_z+2)
                   for a, b, other in occupied.get((ix, iz), ())):
                continue
            occupied.setdefault((cell_x, cell_z), []).append((x, z, scale))
            # Only the authored outcrops need stone relief at player distance.
            # Keep the distribution, sizes and RNG sequence for the small stones.
            row = 0 if mesh == 3 else mesh
            entities.append([row, rng.randrange(4), x, round(y, 4), z,
                             round(rng.uniform(-math.pi, math.pi), 6), scale])
            break
    anchors = DEPARTURE_ANCHORS.copy()
    for prop in entities[COUNTS[1]:]:
        mesh, _, x, y, z, _, _ = prop
        anchor = anchors.pop((x, z), None)
        if anchor is None:
            continue
        row, scale, yaw = anchor
        assert mesh == row and clear_still_position(x, z, scale, keys), (x, z, anchor)
        prop[-1] = scale
        if yaw is not None:
            prop[-2] = yaw
    assert not anchors, anchors
    shape_departure_patches(entities, terrain, keys)
    redistribute_far_scatter(entities, terrain, keys, first_broad_slot)
    return {'entities': entities, 'loops': loops}


def layout_bytes(layout):
    return ('{"entities":[\n' + ',\n'.join(json.dumps(row, separators=(',', ':'))
                                           for row in layout['entities'])
            + '\n],"loops":[\n' + ',\n'.join(json.dumps(row, separators=(',', ':'))
                                             for row in layout['loops']) + '\n]}\n').encode()


def verify_layout(layout, terrain, keys):
    entities, loops = layout['entities'], layout['loops']
    assert (len(entities), len(loops)) == COUNTS
    def slope(triangle):
        a, b, c = (terrain.positions[index] for index in triangle)
        normal = generate.cross(generate.sub(b, a), generate.sub(c, a))
        return math.hypot(normal[0], normal[2]) / abs(normal[1])

    cols = len(terrain.xs) - 1
    slopes = [max(map(slope, cell)) for cell in terrain.cells]

    def footprint_slope(center, extent):
        x0, x1 = (bisect.bisect_right(terrain.xs, center[0] + sign * extent[0]) - 1
                  for sign in (-1, 1))
        z0, z1 = (bisect.bisect_right(terrain.depths, -center[2] + sign * extent[2]) - 1
                  for sign in (-1, 1))
        return max(max(slopes[row * cols + x0:row * cols + x1 + 1])
                   for row in range(z0, z1 + 1))

    min_sampled, min_guaranteed = math.inf, math.inf
    for index, (mesh, _, x, y, z, _, scale) in enumerate(entities):
        if index < len(loops):
            assert mesh == 4
            authored = loops[index]
            center, extent, _, _ = authored
            assert abs(center[0]) + extent[0] < 7000
            assert -7000 < center[2] - extent[2] and center[2] + extent[2] < 3200
            # Bound height and surface variation from a sample to the midpoint
            # of its one-degree interval. Every intervening point lies
            # within the loop's footprint. Steep slopes elsewhere are irrelevant.
            max_slope = footprint_slope(center, extent)
            variation = math.pi / 360 * (extent[1] + max_slope * math.hypot(extent[0], extent[2]))
            assert math.dist((x, y, z), loop_position(*authored, 0)) < .0001
            for step in range(360):
                position = loop_position(*authored, step * authored[2] / 360)
                px, py, pz = position
                assert -7000 < px < 7000 and -7000 < pz < 3200
                clearance = py - scale * 2 - terrain.height(px, pz)
                min_sampled = min(min_sampled, clearance)
                min_guaranteed = min(min_guaranteed, clearance - variation)
                assert clearance - variation > 12, (index, step, clearance)
        else:
            assert mesh < 4 and abs(y - terrain.height(x, z)) <= .000051
            assert clear_still_position(x, z, scale, keys), (index, x, z, scale)
    triangles = sum(PROP_TRIANGLES[entity[0]] for entity in entities)
    assert triangles <= len(entities) * LIGHTEST_TIER_TRIANGLES, triangles
    print(f'{triangles} prop triangles before culling (lightest tier: '
          f'{len(entities) * LIGHTEST_TIER_TRIANGLES})')
    return min_sampled, min_guaranteed


def verify_standing_rock_binding(layout):
    rows = json.loads((EXIT / 'entity-rows.json').read_text())
    assert tuple(row['mesh'] for row in rows) == MESH_NAMES, 'unexpected exit mesh row order'
    textured_slots = {
        slot for slot, entity in enumerate(layout['entities'])
        if rows[entity[0]].get('base_colour') == STANDING_ROCK_ALBEDO
    }
    expected = {1504, 1506}
    extra, missing = sorted(textured_slots - expected), sorted(expected - textured_slots)
    assert not (extra or missing), (
        f'{STANDING_ROCK_ALBEDO} slot mismatch: {len(extra)} unexpected slots '
        f'(first five: {extra[:5]}), missing {missing}')
    print(f'{STANDING_ROCK_ALBEDO} resolves to slots {sorted(textured_slots)} only')


def write_stand_ins(output, tier):
    generate.ROOT = output
    output.mkdir(parents=True, exist_ok=True)
    segments, rings = SWEEP[tier]
    points, normals, uv, triangles = generate.round_mesh(segments, rings)
    material = {'baseColorFactor': [1, 1, 1, 1], 'metallicFactor': 0, 'roughnessFactor': .9}
    for mesh, name in enumerate(MESH_NAMES):
        # Stand-ins have the same local envelope across all sweep tiers.
        # The rocks and vegetation are rooted. The balloon is centred on its path.
        shaped = [(x, y if mesh == 4 else (y + 1) * .5, z) for x, y, z in points]
        shaped_normals = [generate.unit((x, y * (1 if mesh == 4 else 2), z)) for x, y, z in normals]
        generate.write_mesh(name, (shaped, shaped_normals, uv, triangles), material)
    print(f'{len(triangles)} triangles per prop at tier {tier}')


def lobe(segments, rings, deform, rock=False):
    points, _, uv, faces = generate.round_mesh(segments, rings, rock)
    return [deform(x, y, z) for x, y, z in points], uv, faces


def assemble(parts):
    """Keep the normals of touching shapes independent at their silhouettes."""
    points, uv, faces = [], [], []
    for part_points, part_uv, part_faces in parts:
        faces.extend(tuple(i + len(points) for i in triangle) for triangle in part_faces)
        points.extend(part_points)
        uv.extend(part_uv)
    return points, generate.normals_from_faces(points, faces), uv, faces


def scrub():
    # Open brush has thin forked stems, not lobes. Two intersecting sprays
    # keep the forks in silhouette from oblique views as well as head-on.
    parts = []
    for angle, turn in ((.22, 1.), (1.84, -1.)):
        cs, sn = math.cos(angle), math.sin(angle)
        # A tapered ribbon from each base to its tip, fanning out and
        # splitting again above the lip. Keep the larger forks and omit the
        # shortest secondary twigs to reserve detail for exposed stone faces.
        # Widths are for the widest section of each stem, not the spread of the brush.
        branches = (
            ((-.05, -.24), (.23, 1.43), .12),
            ((.01, .38), (-1.13, 1.09), .16),
            ((.06, .48), (1.18, 1.14), .14),
            ((-.44, .74), (-.78, 1.52), .18),
            ((-.62, .83), (-1.24, .91), .13),
            ((.44, .75), (.61, 1.48), .15),
            ((.60, .87), (1.24, 1.03), .11),
            ((.13, 1.02), (-.25, 1.35), .15),
        )
        for i, ((x0, y0), (x1, y1), width) in enumerate(branches):
            dx, dy = x1-x0, y1-y0
            offset = (-1)**i * (width + .045) / math.hypot(dx, dy)
            station = .42 if y1-y0 < .65 else .25
            mx, my = x0+station*dx, y0+station*dy
            verts = [(x0, y0), (mx-dy*offset, my+dx*offset), (x1, y1)]
            twig = [(cs*x*turn, y*(.97 if turn < 0 else 1.), sn*x*turn) for x, y in verts]
            # Duplicate vertices so opposite normals never cancel.
            parts.append((twig+twig, [(0., 0.)]*6, [(0, 1, 2), (3, 5, 4)]))
    return parts


def cactus():
    def trunk(x, y, z):
        # A long upright with a short rounded cap rather than a pointed fan.
        height = -.22 if y < -.75 else .10 if y < 0 else 2.70 if y < .75 else 2.83
        taper = .86 if y > 0 else 1.
        # Turn the section so the route sees the rounded shoulder rather
        # than looking square onto a trunk face.
        return taper*.24*(x-z), height, taper*.22*(x+z)

    def arm(sign, up, bend):
        def branch(x, y, z):
            if y < -.75:
                stem, height = .14, 1.26
            elif y < 0:
                stem, height = bend, 1.51
            elif y < .75:
                stem, height = bend+.04, 2.17
            else:
                stem, height = bend+.04, 2.27
            taper = .85 if y > 0 else 1.
            return sign*stem + taper*.18*x, height+up, taper*.20*z
        return lobe(4, 3, branch)

    return [lobe(4, 3, trunk), arm(-1, .0, .70), arm(1, .24, .58)]


def balloon():
    # Keep meridians aligned from crown to throat. Changing the number of
    # sides at the shoulder creates a kink even with smooth vertex normals.
    # The profile curve, not a change of azimuth, now shapes the silhouette.
    envelope = [(0., 1.32, 0.)]
    profile = ((1.27, .33), (1.11, .61), (.86, .81), (.55, .91), (.12, .82), (-.37, .52))
    sides = 6
    for height, radius in profile:
        envelope.extend((radius*math.cos(math.tau*i/sides), height,
                         radius*math.sin(math.tau*i/sides)) for i in range(sides))
    throat = len(envelope)
    envelope.append((0., -.76, 0.))
    faces = []
    for i in range(sides):
        j = (i+1)%sides
        faces.append((0, 1+j, 1+i))
        for ring in range(len(profile)-1):
            a = 1+ring*sides
            b = a+sides
            faces.extend(((a+i, a+j, b+i), (a+j, b+j, b+i)))
        a = throat-sides
        faces.append((throat, a+i, a+j))

    basket = [(-.18, -.95, .12), (.18, -.95, .12), (0., -.95, -.22),
              (-.15, -1.18, .10), (.15, -1.18, .10), (0., -1.18, -.18)]
    sides = [(0,3,1), (1,3,4), (1,4,2), (2,4,5), (2,5,0), (0,5,3)]
    # Two short straps run from the throat to the rim. They lie on the
    # basket sides rather than filling the opening with a solid block.
    straps = []
    for sign in (-1, 1):
        x = sign * .15
        straps.append(([(x-.035, -.98, .10), (x+.035, -.98, .10),
                        (x*.39+.035, -.68, .06), (x*.39-.035, -.68, .06)],
                       [(0., 0.)] * 4, [(0, 1, 2), (0, 2, 3)]))
    return [(envelope, [(0., 0.)] * len(envelope), faces),
            (basket, [(0., 0.)] * len(basket), sides), *straps]


def standing_rock():
    # A few authored outcrops fill a substantial part of the frame on the
    # lookout departure. Spend geometry on their shoulders and eroded bedding,
    # not on the distant stones that project to a few pixels.
    sides = 26
    # Uneven cross sections join a broad sloping foot to an oblique fracture
    # across the crown. Each entry is height, radius and lateral offset.
    profile = (
        (-.69, .50, .00), (-.43, .73, .00), (-.21, .94, .00),
        (-.02, .94, -.05), (.13, .99, -.05), (.23, 1.03, -.06),
        (.31, .99, -.07), (.40, .93, -.10), (.49, .96, -.10),
        (.57, 1.01, -.10), (.64, 1.02, -.10), (.71, .98, -.13),
        (.78, .92, -.17), (.87, .92, -.18), (.93, .97, -.18),
        (1.01, .94, -.20), (1.10, .89, -.21), (1.20, .84, -.23),
        (1.31, .77, -.23), (1.40, .64, -.26), (1.47, .50, -.26),
        (1.51, .38, -.28), (1.54, .24, -.25), (1.55, .11, -.22),
    )
    points = []
    for ring, (height, radius, shift) in enumerate(profile):
        for i in range(sides):
            theta = math.tau*i/sides
            c, s = math.cos(theta), math.sin(theta)
            corner = .12*math.cos(3*theta+.6) + .065*math.sin(5*theta+height)
            # A sheared shoulder above an off-centre break. The deep beds
            # peter out along it, so they do not form stripes around a lump.
            split = max(0., math.cos(theta-.88))**12
            edge = radius*(1+corner) - split*min(.15, radius*.18)*max(0., height)
            # One shoulder is a sloping broken face rather than a vertical
            # round wall. The other retains the steeper broken beds.
            rake = max(0., math.cos(theta-.60))**6
            cut_face = .28*max(0., 1-abs(height-.39)/.56)
            cut_face -= .38*max(0., 1-abs(height-1.11)/.44)
            edge += rake*cut_face
            # Where the departure looks across the shaded face, make the
            # rock break in staggered beds. Wide, upward-facing treads
            # separate the fractured fronts even in grazing light. The
            # back of the same mesh keeps its steeper eroded shoulder.
            face = max(0., math.cos(theta-.53))**4
            tread = (
                0., 0., .05, -.13, -.09, .11, -.08, -.04,
                .06, .23, .03, -.09, -.12, .02, .19, -.04,
                -.09, .08, .16, .01, -.02, 0., 0., 0.,
            )[ring]
            fracture = .72 + .28*math.sin(4*theta + 6*height)
            edge += face * (tread * fracture - .49*max(0., height-.45))
            # The widest face is the exposed top of a slanted bed. Its
            # broken edge interrupts the shoulder rather than forming a
            # uniform ring around the outcrop.
            fissure = max(0., 1-abs(math.remainder(theta-.36-.40*height, math.tau))/.42)
            edge -= .16 * fissure * max(0., 1-abs(height-.92)/.60)
            edge = max(edge, .38*radius)
            x, z = edge*c+shift, .78*edge*s
            # Cut an oblique, folded bedding plane into the shoulder.
            # Its strata have different break lines along the face rather
            # than all being cut on one radial seam.
            normal_x, normal_z = .92, .392
            along = normal_x*z-normal_z*x
            cut = (
                .95, .95, .92, .87, .83, .91, .73, .67,
                .66, .75, .59, .54, .52, .48, .57, .41,
                .36, .34, .41, .32, .35, .37, .42, .47,
            )[ring]
            cut += .24*along + .08*math.sin(5.5*along+1.6*height)
            trim = max(0., normal_x*x + normal_z*z - cut)
            x -= normal_x*trim
            z -= normal_z*trim
            worn = generate.noise(4.5+x+.27*z, height+.56*z-2.1, .10)
            broken = generate.noise(x+.65*z-1.8, 1.4*height-.35*x, .33)
            # Stepped beds terminate at joints instead of sweeping the full
            # circumference. Their outer lips break at different bearings.
            joint = max(0., 1 - abs(math.remainder(theta - .54 - .36*height, math.tau)) / .36)
            bed_cut = max(0., .37 + .42*math.cos(3*theta + .9*height) + .25*broken)
            bedding = (.076*math.sin(19*height+.74*math.sin(2*theta)) * bed_cut -
                       .154*joint*max(0., min(1., 1.55-height)))
            relief = min(1., radius*3)
            displacement = relief*(.061*worn+.077*broken+bedding*(.5+.5*math.sin(2*theta+.5)))
            x += c*displacement
            z += s*displacement
            y = height+relief*(.15*x-.10*z+(.053-.024*face)*worn+(.073-.027*face)*broken)
            points.append((x, y, z-.12*max(0.,height)))
    sole = len(points)
    crown = sole+1
    points.extend(((0., -.74, 0.), (-.24, 1.54, -.18)))
    top = (len(profile)-1)*sides
    faces = []
    for i in range(sides):
        j = (i+1) % sides
        faces.extend(((sole, i, j), (crown, top+j, top+i)))
        for ring in range(len(profile)-1):
            a, b = ring*sides, (ring+1)*sides
            if ring % 2:
                faces.extend(((a+i, b+i, b+j), (a+i, b+j, a+j)))
            else:
                faces.extend(((a+i, b+i, a+j), (a+j, b+i, b+j)))
    return standing_rock_albedo.unwrap(points, faces, sides, len(profile))


def write_props(output):
    generate.ROOT = output
    output.mkdir(parents=True, exist_ok=True)
    meshes = (
        assemble([lobe(8, 4, lambda x, y, z: (.86*x + .13*y, (y+.82)*.63-.055, .77*z), rock=True)]),
        assemble(scrub()),
        assemble(cactus()),
        standing_rock(),
        assemble(balloon()),
    )
    material = {'baseColorFactor': [1, 1, 1, 1], 'metallicFactor': 0, 'roughnessFactor': .9}
    for name, mesh, triangles in zip(MESH_NAMES, meshes, PROP_TRIANGLES, strict=True):
        assert len(mesh[-1]) == triangles
        result = generate.write_mesh(name, mesh, material)
        print(f'{name}: {result["triangles"]} triangles')
        if name == 'exit-standing-rock':
            standing_rock_albedo.bake(mesh, EXIT / 'authored/cliff-side-diffuse-512.rgb.zlib',
                                     output / (STANDING_ROCK_ALBEDO + '.png'))


def verify_footing(entities, terrain):
    meshes = []
    for name in MESH_NAMES[:-1]:
        doc = json.loads((EXIT / f'{name}.gltf').read_text())
        primitive = doc['meshes'][0]['primitives'][0]
        accessor = doc['accessors'][primitive['attributes']['POSITION']]
        view = doc['bufferViews'][accessor['bufferView']]
        assert accessor['componentType'] == 5126 and 'byteStride' not in view
        start = view.get('byteOffset', 0) + accessor.get('byteOffset', 0)
        pixels = (EXIT / doc['buffers'][view['buffer']]['uri']).read_bytes()
        meshes.append(list(struct.iter_unpack('<3f', pixels[start:start + 12 * accessor['count']])))
    for index, (mesh, _, x, y, z, turn, scale) in enumerate(entities[COUNTS[1]:], COUNTS[1]):
        angle, scale = struct.unpack('<ff', struct.pack('<ff', turn, scale))
        sin, cos = math.sin(angle), math.cos(angle)
        vertices = meshes[mesh]
        clearance = []
        for vx, vy, vz in vertices:
            gx = x + scale * (cos * vx + sin * vz)
            gz = z + scale * (cos * vz - sin * vx)
            clearance.append(y + scale * vy - terrain.height(gx, gz))
        assert min(clearance) <= .0002, (index, 'mesh above the terrain')
        assert max(clearance) >= .5 * scale * max(v[1] for v in vertices), (index, 'mesh buried')


def append_cliff(output):
    # The V1 host binds the existing terrain cook key. Keep the cliff in
    # a distinct named glTF mesh and buffer so geometry checks can prove
    # footing and the rock's full 3D surfaces independently. Both nodes
    # are part of the one cook product the host already draws.
    terrain_path = output / 'terrain.gltf'
    cliff_path = output / 'exit-cliff.gltf'
    terrain = json.loads(terrain_path.read_text())
    cliff = json.loads(cliff_path.read_text())
    primitive, = cliff['meshes'][0]['primitives']
    assert len(terrain['buffers']) == len(cliff['buffers']) == 1
    attribute_base = len(terrain['accessors'])
    view_base = len(terrain['bufferViews'])
    for view in cliff['bufferViews']:
        view['buffer'] += 1
    for accessor in cliff['accessors']:
        accessor['bufferView'] += view_base
    primitive['attributes'] = {name: index + attribute_base for name, index in primitive['attributes'].items()}
    primitive['indices'] += attribute_base
    terrain['buffers'].extend(cliff['buffers'])
    terrain['bufferViews'].extend(cliff['bufferViews'])
    terrain['accessors'].extend(cliff['accessors'])
    terrain['nodes'].append({'mesh': len(terrain['meshes'])})
    terrain['scenes'][0]['nodes'].append(len(terrain['nodes']) - 1)
    terrain['meshes'].extend(cliff['meshes'])
    terrain_path.write_text(json.dumps(terrain, separators=(',', ':')) + '\n')
    cliff_path.unlink()


def write_terrain(output):
    material = json.loads((SOURCE / 'terrain.gltf').read_text())['materials'][0]['pbrMetallicRoughness']
    root = generate.ROOT
    try:
        generate.ROOT = output
        report = generate.write_mesh('terrain', exit_terrain.mesh(), material)
        cliff = generate.write_mesh('exit-cliff', cliff_mesh(generate, exit_terrain.north_edge), material)
        assert cliff['vertices'] <= 65536
        append_cliff(output)
    finally:
        generate.ROOT = root
    print(f'exit terrain: {report["vertices"]} vertices, {report["triangles"]} triangles')
    print(f'exit cliff: {cliff["vertices"]} vertices, {cliff["triangles"]} triangles')


def verify_terrain(write):
    names = ('terrain.gltf', 'terrain.bin', 'exit-cliff.bin')
    if write:
        write_terrain(EXIT)
    with tempfile.TemporaryDirectory(prefix='exit-terrain-', dir=Path.cwd() / 'tmp') as scratch:
        path = Path(scratch)
        write_terrain(path)
        for name in names:
            assert (path / name).read_bytes() == (EXIT / name).read_bytes(), (
                f'exit {name} does not regenerate byte for byte')



def verify_cliff(entities, loops, keys):
    points, indices = read_mesh(EXIT, 'exit-cliff')
    faces = [tuple(points[i] for i in tri) for tri in indices]
    edges = Counter(tuple(sorted((a, b))) for face in faces
                    for a, b in zip(face, (*face[1:], face[0])))
    assert all(incidence == 2 for incidence in edges.values()), 'cliff surface is not closed'
    # The protected region is a union of half-planes, so all of each
    # triangle stays out if all its vertices are on the unprotected side.
    assert not any(exit_terrain.protected(x, z) for x, _, z in points)
    # A horizontal enclosing disc bounds all of each triangle, not
    # just its vertices. Its separation holds along the whole route.
    minimum_path = math.inf
    for face in faces:
        horizontal = [(x, z) for x, _, z in face]
        center = tuple(sum(axis) / 3 for axis in zip(*horizontal))
        radius = max(math.dist(center, point) for point in horizontal)
        minimum_path = min(minimum_path, path_distance(*center, keys) - radius)
    assert minimum_path > 10., minimum_path
    # Bound each rock separately, from the connected shipped triangles.
    # Comparing a loop against one box around the whole valley would
    # incorrectly impose the lookout's height in the lower wash.
    neighbors = {}
    for a, b in edges:
        neighbors.setdefault(a, []).append(b)
        neighbors.setdefault(b, []).append(a)
    remaining = set(neighbors)
    bounds = []
    while remaining:
        start = remaining.pop()
        component, pending = [start], [start]
        while pending:
            for vertex in neighbors[pending.pop()]:
                if vertex in remaining:
                    remaining.remove(vertex)
                    component.append(vertex)
                    pending.append(vertex)
        bounds.append(tuple((min(axis), max(axis)) for axis in zip(*component)))

    def loop_clearance(center, extent, radius, bounds):
        result = math.inf
        for box in bounds:
            if any(center[i] + extent[i] + radius < box[i][0]
                   or center[i] - extent[i] - radius > box[i][1] for i in (0, 2)):
                continue
            result = min(result, center[1] - extent[1] - radius - box[1][1])
        return result

    clearance = min(loop_clearance(center, extent, 2 * entity[-1], bounds)
                    for entity, (center, extent, _, _) in zip(entities, loops))
    assert clearance > 12., clearance
    # A loop that starts on a cliff triangle may not pass the bound.
    target = tuple(sum(axis) / 3 for axis in zip(*faces[0]))
    extent = (1., 1., 1.)
    start = loop_position((0., 0., 0.), extent, 100, 0, 0)
    center = tuple(position - delta for position, delta in zip(target, start))
    assert math.dist(target, loop_position(center, extent, 100, 0, 0)) < 1e-8
    assert loop_clearance(center, extent, 2., bounds) < 0.
    print(f'Cliff mesh: {len(indices)} triangles in {len(bounds)} rocks; continuous path '
          f'clearance {minimum_path:.2f} m; balloon clearance {clearance:.2f} m; intersecting loop refused')
    return faces


def verify_terrain_edges(terrain):
    # The source splits normals at creases. Compare positions, not indices:
    # each non-boundary edge must still join exactly two faces in space.
    incidence = Counter()
    for tri in terrain.triangles:
        for a, b in zip(tri, (*tri[1:], tri[0])):
            incidence[tuple(sorted((terrain.positions[a], terrain.positions[b])))] += 1
    xs, depths = terrain.xs, terrain.depths
    for (a, b), count in incidence.items():
        border = (a[0] == b[0] and a[0] in (xs[0], xs[-1])
                  or a[2] == b[2] and -a[2] in (depths[0], depths[-1]))
        assert count == (1 if border else 2), (a, b, count)
    print(f'Exit terrain: {len(incidence)} spatial edges stitched, including source creases')


def verify_protected_ground(terrain, valley):
    # An intersection with the protected half-planes has at least one
    # protected vertex. Each such face may only subdivide its source plane.
    scene = json.loads((SOURCE / 'scene.json').read_text())
    eye = scene['camera']['position_m']
    assert eye[0] == 0 and eye[2] == 16
    fov = math.tan(math.radians(scene['camera']['vertical_fov_degrees']) / 2)
    width, height = json.loads(ROUTE.read_text())['render_extent']
    for stop in ('sunrise', 'noon', 'twilight', 'night-upslope'):
        pose = json.loads((GAME / 'params' / f'showcase-{stop}.params.json').read_text())
        assert pose['camera.yaw'] == 0
        pitch = abs(math.radians(pose['camera.pitch']))
        cone = (fov * width / height) / (math.cos(pitch) - fov * math.sin(pitch))
        assert cone <= exit_terrain.NORTH_CONE_SLOPE, (stop, cone)
    maximum = 0.
    compared = 0
    for j, depth in enumerate(terrain.depths[:-1]):
        for i, x in enumerate(terrain.xs[:-1]):
            if not any(exit_terrain.protected(px, -pz)
                       for px in (x, terrain.xs[i + 1])
                       for pz in (depth, terrain.depths[j + 1])):
                continue
            for tri in terrain.cell(i, j):
                a, b, c = (terrain.positions[k] for k in tri)
                if not any(exit_terrain.protected(px, z) for px, _, z in (a, b, c)):
                    continue
                # Compare vertices, edge midpoints and the interior against
                # the source surface, including strips crossing the old crease.
                for point in (a, b, c, *((tuple((u + v) / 2 for u, v in zip(p, q)))
                                       for p, q in ((a, b), (b, c), (c, a))),
                              tuple((u + v + w) / 3 for u, v, w in zip(a, b, c))):
                    px, y, z = point
                    if px == terrain.xs[-1] or -z == terrain.depths[-1]:
                        continue
                    maximum = max(maximum, abs(y - valley.height(px, z)))
                    compared += 1
    route = json.loads(ROUTE.read_text())['keys']
    witnesses = {712: None}
    for a, b in zip(route, route[1:]):
        for tick in range(a['tick'], b['tick'] + 1):
            t = (tick - a['tick']) / (b['tick'] - a['tick'])
            x, _, z = (u + (v - u) * t for u, v in zip(a['eye'], b['eye']))
            error = abs(terrain.height(x, z) - valley.height(x, z))
            assert error < .001, (tick, x, z, error)
            if tick in witnesses:
                witnesses[tick] = (x, z, error)
    x, z = -25.922714233398438, -25.688854217529297
    error = abs(terrain.height(x, z) - valley.height(x, z))
    assert maximum < .001 and error < .001, (maximum, error)
    print(f'Protected ground: {compared} triangle samples, max error {maximum:.6f} m; '
          f'sunrise witness {error:.6f} m, tick 712 {witnesses[712]}')


def surface_data(terrain, header):
    x0, z0, spacing, nx, nz = struct.unpack('<3f2I', header)
    for row in range(nz):
        for column in range(nx):
            yield terrain.height(x0 + column * spacing, z0 + row * spacing)


def verify_surface(terrain, valley, write):
    valley_bytes = (SOURCE / 'surface-field.bin').read_bytes()
    header = valley_bytes[:20]
    heights = tuple(surface_data(terrain, header))
    expected = header + struct.pack(f'<{len(heights)}f', *heights)
    field = EXIT / 'weather/surface-field.bin'
    if write:
        field.parent.mkdir(parents=True, exist_ok=True)
        field.write_bytes(expected)
    actual = field.read_bytes()
    assert actual == expected, 'exit surface field does not regenerate byte for byte'
    for label, blob, triangles in (('exit', actual, terrain), ('valley', valley_bytes, valley)):
        error = max(abs(h - y) for h, (y,) in zip(surface_data(triangles, header),
                    struct.iter_unpack('<f', blob[20:]), strict=True))
        assert error <= .01, (label, error)
        print(f'{label} surface field: {len(heights)} nodes, maximum triangle height error {error:.6f} m')
    for x, z in [(-300, 0), (-460, 300)]:
        print(f'Weather node ({x}, {z}): exit {terrain.height(x,z):.6f} m; '
              f'valley {valley.height(x,z):.6f} m')



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write-layout', action='store_true')
    parser.add_argument('--stand-ins', type=Path)
    parser.add_argument('--write-props', type=Path)
    parser.add_argument('--tier', type=int, choices=range(len(SWEEP)))
    parser.add_argument('--write-terrain', action='store_true')
    args = parser.parse_args()
    if args.write_props is not None:
        write_props(args.write_props)
        return
    if args.stand_ins is not None:
        if args.tier is None:
            parser.error('--stand-ins requires --tier')
        write_stand_ins(args.stand_ins, args.tier)
        return
    Path('tmp').mkdir(exist_ok=True)
    verify_terrain(args.write_terrain)
    terrain, keys = Terrain(), route_eyes()
    layout = generate_layout(terrain, keys)
    destination = EXIT / 'layout.json'
    if args.write_layout:
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(layout_bytes(layout))
    shipped_layout = json.loads(destination.read_bytes())
    verify_standing_rock_binding(shipped_layout)
    sampled, bounded = verify_layout(shipped_layout, terrain, keys)
    assert destination.read_bytes() == layout_bytes(layout), 'exit layout does not regenerate byte for byte'
    verify_footing(layout['entities'], terrain)
    with tempfile.TemporaryDirectory(prefix='exit-props-', dir=Path.cwd() / 'tmp') as scratch:
        path = Path(scratch)
        write_props(path)
        for asset in sorted(path.iterdir()):
            assert asset.read_bytes() == (EXIT / asset.name).read_bytes(), (
                f'{asset.name} does not regenerate byte for byte')
    valley = Terrain(SOURCE)
    verify_terrain_edges(terrain)
    verify_protected_ground(terrain, valley)
    verify_surface(terrain, valley, args.write_terrain)
    eye = json.loads((SOURCE / 'scene.json').read_text())['camera']['position_m']
    landforms = verify_cliff(layout['entities'], layout['loops'], keys)
    verify_sun(terrain, valley, eye, landforms)
    print(f'{COUNTS[0]} entities, {COUNTS[1]} loops, minimum sampled terrain clearance {sampled:.2f} m, '
          f'continuous lower bound {bounded:.2f} m')
    print(f'{COUNTS[0] - COUNTS[1]} still props intersect the terrain below their exposed tops')


if __name__ == '__main__':
    main()
