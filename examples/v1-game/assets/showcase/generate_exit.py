#!/usr/bin/env python3
"""Author the exit layout, cooked prop sources and sizing stand-ins."""
import argparse
import bisect
from collections import Counter
import json
import math
import random
import struct
import sys
import tempfile
from pathlib import Path

import generate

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
TRIANGLE_CAP = 48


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
    return (abs(x) <= 8000 and abs(z) <= 8000 and path_distance(x, z, keys) >= 10 + 2 * scale
            and not any(math.hypot(x - px, z - pz) < 3 + 2 * scale
                        for px, pz in [(-3.4, -5), (3.8, -7)]))


def route_eyes():
    return [key['eye'] for key in json.loads(ROUTE.read_text())['keys']]


def loop_position(center, extent, period, offset, tick):
    angle = math.tau * ((tick + offset) % period) / period
    return (center[0] + extent[0] * math.cos(angle),
            center[1] + extent[1] * math.sin(angle),
            center[2] + extent[2] * math.sin(angle))


def generate_layout(terrain, keys):
    rng = random.Random(0x76A11E7)
    uniform = rng.uniform
    entities, loops = [], []
    for _ in range(COUNTS[1]):
        # Broad, uneven altitude bands with a smaller group over each near slope.
        x = rng.gauss(0, 1390)
        z = rng.gauss(-2280, 1390)
        if rng.random() < .2:
            x, z = rng.gauss(-320, 260), rng.gauss(-650, 310)
        x, z = min(6700, max(-6700, x)), min(2800, max(-6700, z))
        extent = tuple(round(value, 3) for value in (uniform(15, 80), uniform(6, 18), uniform(15, 80)))
        period, offset = rng.randrange(16_000, 36_000), rng.randrange(36_000)
        scale = round(uniform(3.5, 10), 3)
        top = max(terrain.height(x + dx, z + dz)
                  for dx in (-extent[0], 0, extent[0]) for dz in (-extent[2], 0, extent[2]))
        center = tuple(round(value, 4) for value in (x, top + uniform(65, 295), z))
        loops.append([center, extent, period, offset])
        position = loop_position(center, extent, period, offset, 0)
        entities.append([4, rng.randrange(4), *map(lambda v: round(v, 4), position), 0, scale])
    for _ in range(COUNTS[0] - COUNTS[1]):
        # Smooth falloff around the lookout and route. Patch weights give the small
        # scrub and cacti different scatter from the much wider rock distribution.
        while True:
            mesh = rng.choices(range(4), weights=(26, 43, 20, 11))[0]
            reach = (1200, 125, 240, 1800)[mesh]
            scale = round(uniform(.56, 1.8) * (2.4, .55, .85, 2.1)[mesh], 3)
            key = rng.choice(keys)
            sigma = reach * uniform(.35, 1.1)
            x = round(rng.gauss(key[0], sigma), 4)
            z = round(rng.gauss(key[2], sigma), 4)
            if not clear_still_position(x, z, scale, keys):
                continue
            if rng.random() < .48 + .46 * generate.noise(x, z, reach * .28):
                break
        y = round(terrain.height(x, z), 4)
        entities.append([mesh, rng.randrange(4), x, y, z, round(uniform(-math.pi, math.pi), 6), scale])

    # Relocate the candidates on the lookout without changing the identity,
    # appearance or positions of the rest of the measured population.
    relocation = random.Random(0xC1EA2)
    for prop in entities[COUNTS[1]:]:
        mesh, _, x, _, z, _, scale = prop
        if lookout_distance(x, z) >= 2 * scale:
            continue
        spacing = 2 * scale + relocation.uniform(1, 17)
        reach = (1200, 125, 240, 1800)[mesh]
        while True:
            key = relocation.choice(keys)
            sigma = reach * relocation.uniform(.35, 1.1)
            x = round(relocation.gauss(key[0], sigma), 4)
            z = round(relocation.gauss(key[2], sigma), 4)
            if (lookout_distance(x, z) >= spacing and clear_still_position(x, z, scale, keys)
                    and relocation.random() < .48 + .46 * generate.noise(x, z, reach * .28)):
                prop[2:5] = x, round(terrain.height(x, z), 4), z
                break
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
            assert path_distance(x, z, keys) >= 10 + 2 * scale
            assert lookout_distance(x, z) >= 2 * scale
    return min_sampled, min_guaranteed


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
    stems = []
    for index in range(5):
        angle = index * 2.399963229728653
        dx, dz = math.cos(angle), math.sin(angle)
        height = (.88, .71, .54)[index % 3]
        lean = (.58, .75, .9)[index % 3]

        def stem(x, y, z):
            t = (y + 1) * .5
            return .23 * x + dx * (lean * t + .055), height * t - .078, .23 * z + dz * (lean * t + .055)

        stems.append(lobe(4, 2, stem))
    # A broad root crown intersects the triangle at the anchor, so the
    # individual angled stems appear joined even in grazing light.
    stems.append(lobe(4, 2, lambda x, y, z: (.33*x, .20*y + .04, .30*z)))
    return stems


def cactus():
    def trunk(x, y, z):
        # Move the lower ring down to grade. The buried cap gives the upright
        # trunk a wide, clearly cut silhouette at the ground.
        height = 1.18*y + .68 if y > -.5 else .42*(y+.5) + .09
        return .26*x, height, .25*z

    return [
        lobe(4, 3, trunk),
        lobe(4, 3, lambda x, y, z: (.15*x - .42*math.sqrt((y+1)*.5), .54*y + .93, .14*z)),
        lobe(4, 3, lambda x, y, z: (.14*x + .40*math.sqrt((y+1)*.5), .45*y + 1.09, .15*z)),
    ]


def balloon():
    def envelope(x, y, z):
        radius = .77 + .36 * y
        return radius*x, .91*y + .34, radius*z

    basket = [
        (-.13,-.87,-.11), (.13,-.87,-.11), (.13,-.87,.11), (-.13,-.87,.11),
        (-.15,-.67,-.13), (.15,-.67,-.13), (.15,-.67,.13), (-.15,-.67,.13),
    ]
    sides = [(0,1,2),(0,2,3),(4,6,5),(4,7,6), (0,4,5),(0,5,1),
             (1,5,6),(1,6,2),(2,6,7),(2,7,3),(3,7,4),(3,4,0)]
    neck = [(-.044,-.72,-.026), (.044,-.72,-.026), (0,-.72,.05), (0,-.54,0)]
    return [
        lobe(8, 3, envelope),
        (basket, [(0., 0.)] * len(basket), sides),
        (neck, [(0., 0.)] * len(neck), [(0,1,2),(0,3,1),(1,3,2),(2,3,0)]),
    ]


def standing_rock(x, y, z):
    # Widen the section just below grade so the standing face continues
    # through the terrain instead of resting on a narrow point.
    height = .53*y + .21 if y < 0 else 1.51*y + .21
    return .55*x + .19*max(y, 0), height, .56*z


def write_props(output):
    generate.ROOT = output
    output.mkdir(parents=True, exist_ok=True)
    parts = (
        [lobe(8, 4, lambda x, y, z: (.86*x + .13*y, (y+.82)*.63-.055, .77*z), rock=True)],
        scrub(),
        cactus(),
        [lobe(8, 4, standing_rock, rock=True)],
        balloon(),
    )
    material = {'baseColorFactor': [1, 1, 1, 1], 'metallicFactor': 0, 'roughnessFactor': .9}
    for name, components in zip(MESH_NAMES, parts, strict=True):
        mesh = assemble(components)
        assert len(mesh[-1]) <= TRIANGLE_CAP
        result = generate.write_mesh(name, mesh, material)
        print(f'{name}: {result["triangles"]} triangles')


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
    sampled, bounded = verify_layout(json.loads(destination.read_bytes()), terrain, keys)
    assert destination.read_bytes() == layout_bytes(layout), 'exit layout does not regenerate byte for byte'
    verify_footing(layout['entities'], terrain)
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
