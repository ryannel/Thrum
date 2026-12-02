"""The exit's west lookout and basin, on the dry valley's terrain grid."""

import math
from functools import lru_cache
import struct

import generate as valley

NORTH_CONE_SLOPE = .81


def smooth(a, b, x):
    t = min(1., max(0., (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def lerp(a, b, t):
    return a + (b - a) * t


def elevation(x, z):
    base = valley.ground(x, z)
    if x >= -8 or x <= -4800:
        return base

    # The edge retreats into the wash in two unequal cuts. Give the
    # exposed rock benches and short risers, not one continuous ramp.
    rim_window = smooth(-43, -15, z) * (1 - smooth(61, 110, z))
    retreat = (32 + 11 * math.exp(-((z - 17) / 14)**2)
               - 15 * math.exp(-((z + 11) / 6)**2)
               - 11 * math.exp(-((z - 38) / 7)**2)
               + 5.0 * valley.noise(34, z, 8)
               + 2.4 * valley.noise(11, z, 3.8))
    fracture = (2.9 * valley.noise(34, z, 4.7) + 1.1 * valley.noise(11, z, 2.3)
                - 2.1 * math.exp(-((z - 11.5) / 2.4)**2)
                + 2.5 * math.exp(-((z - 19.8) / 2.9)**2))
    shift = retreat * smooth(-140, -76, x) * (1 - smooth(-19 + fracture, -8, x))
    rim_x = x - shift
    rim = valley.ground(rim_x, z)
    scarp = math.exp(-((rim_x + 61) / 19)**2)
    joints = valley.noise(x + .47 * z, z, 5.3) + .36 * valley.noise(x, z, 2.2)
    seam = rim_x + .48 * z + 7.0 * valley.noise(110, z, 9.0)
    beds = sum(rise * (smooth(edge, edge + 1.8, seam) - smooth(edge + 6, edge + 13, seam))
               for edge, rise in ((-86, 5.0), (-72, 6.0), (-59, 3.5), (-46, 2.5)))
    # Cut the beds into the face. Adding them on top of the shelf can
    # produce a second foreground ridge that closes the view into the wash.
    apron = math.exp(-((z - 19) / 16)**2) * math.exp(-((rim_x + 57) / 11)**2)
    # Local notches extend back onto the tip of the lip, not across the
    # lookout. Their different depths break the remaining central sill.
    chips = sum(depth * math.exp(-((z - centre) / width)**2
                                 - ((x - setback) / reach)**2)
                for centre, width, setback, reach, depth in (
                    (8.5, 2.6, -16, 5, 3.3), (14.4, 1.7, -13, 5, 2.3),
                    (20.6, 3.5, -17, 7, 4.5), (28.2, 2.8, -20, 7, 2.5)))
    # The low lip is not one seam. Two weathered slabs project from
    # the edge with different grain, tilt and setback, leaving the wash
    # mouth open between their ends.
    slabs = 0.
    for cx, cz, width, reach, height, grain in (
        (-15.5, 9.0, 3.6, 6.0, 2.45, .45),
        (-18.0, 27.1, 4.9, 7.3, 3.20, -.32),
        (-21.0, 33.6, 5.2, 4.6, 1.65, .26),
    ):
        across = (z - cz) / width
        along = (x - cx + grain * (z - cz)) / reach
        face = max(abs(along), abs(across)) + .16 * valley.noise(x + 27, z, 2.7)
        slabs += height * (1 - smooth(.34, 1.04, face)) * (1 + .24 * along)
    # Fracture the surviving edge where it joins the north shelf.
    # Detached setbacks break each exposed bed before it can read as a
    # straight tread, and the troughs spend their depth into the scarp.
    ribs = 0.
    for cx, cz, across, reach, relief, shear in (
        (-30., -3., 4.4, 10., 8.5, .76),
        (-40., -10., 5.3, 10., 7.4, -.34),
        (-50., -17., 4.8, 13., 10.1, .53),
        (-56., -26., 6.7, 11., 6.1, -.62),
    ):
        u, v = (z - cz) / across, (x - cx + shear * (z - cz)) / reach
        ribs += relief * (1 - smooth(.15, 1.18, math.hypot(u, v)
                                   + .28 * valley.noise(x + 7, z, 4.2)))
    # Remnants on both treads tilt away from the cuts, exposing caps
    # at staggered heights instead of the intact shelf's single plane.
    spurs = 0.
    for cx, cz, across, reach, height, shear in (
        (-36., -5., 5.2, 9.0, 5.1, .5),
        (-46., -13., 3.8, 11., 6.4, -.4),
        (-58., -22., 6.1, 13., 5.6, .35),
        (-63., 51., 8.3, 11., 4.1, -.33),
        (-52., 40., 4.3, 10., 4.6, .59),
    ):
        u, v = (z - cz) / across, (x - cx + shear * (z - cz)) / reach
        crown = max(abs(u), abs(v)) + .24 * valley.noise(x - cz, z, 3.7)
        spurs += height * (1 - smooth(.12, 1.07, crown)) * (1 + .35 * v)
    grain = (valley.noise(x + 1.1 * z, z, 4.3) * 2.4
             + valley.noise(x, z, 2.0) * 1.1)
    rubble = (smooth(-77, -69, x) * (1 - smooth(-22, -13, x))
              * smooth(-38, -28, z) * (1 - smooth(2, 14, z)))
    rim = base + rim_window * (
        rim - base - scarp * (beds + abs(joints) * 2.8) - apron * 7 - chips + slabs
        + rubble * grain - ribs + spurs)


    # Leave an open wash through the notch. The lower shoulders frame it
    # asymmetrically, and the higher, eroded mesas overlap behind them.
    land = 0.
    for cx, cz, rx, rz, rise, rock in (
        (-160, 93, 88, 71, 79, True),
        (-296, -130, 153, 99, 82, True),
        (-445, 247, 158, 118, 140, True),
        (-758, -248, 238, 127, 151, True),
        (-1053, 257, 227, 159, 153, True),
        (-1340, 407, 80, 99, 123, True),
        (-1640, -684, 194, 273, 141, True),
        (-1830, 750, 321, 386, 132, False),
    ):
        dx, dz = x - cx, z - cz
        rough = .22 * valley.noise(x, z, 67) + .09 * valley.noise(x, z, 26)
        along, across = (dx + .34 * dz) / rx, dz / rz
        if rock:
            # Angular, partly collapsed caps with a bench and talus below.
            r = max(0., .45 * max(abs(along), abs(across))
                    + .55 * math.hypot(along, across) + rough)
            profile = (.31 * (1 - smooth(.48, .68, r))
                       + .30 * (1 - smooth(.61, .97, r))
                       + .39 * (1 - smooth(.85, 1.40, r)))
            # Fracture the cap and interrupt the talus with diagonal benches.
            rock_joint = abs(valley.noise(x + .64 * z, z, 19))
            bench = (smooth(.50, .58, r) - smooth(.71, .86, r))
            profile *= .97 + .05 * valley.noise(x + cx, z, 41)
            profile += bench * (.12 * rock_joint - .04)
            if cx > -340:
                # The close banks are not matching pedestals. On the south
                # bank one portion of the cap is missing. The north bank
                # exposes a longer, slanted face under a surviving ledge.
                erosion = valley.noise(x + .22 * z + cx, z, 27)
                notch = smooth(.04, .36, across + .43 * along + .19 * erosion)
                talus = math.exp(-max(0., math.hypot(along, across) + rough)**1.55)
                if cx > -200:
                    profile = lerp(profile, talus, .24 + .38 * notch)
                else:
                    profile = lerp(profile, talus, .43 - .29 * notch)
                profile *= .94 + .11 * erosion
        else:
            profile = math.exp(-max(0., math.hypot(along, across) + rough)**1.75)
        land += rise * profile

    # Separate barchans, with visible gaps between the crescents. Their
    # compact, convex backs turn away from the lookout; the steeper lee
    # faces and tapered horns face the wash.
    dunes = 0.
    for depth, centre, span, rise, length, angle in (
        (790, 106, 113, 69, 108, -.35),
        (1130, -75, 186, 98, 170, .27),
        (1515, 245, 245, 120, 194, -.22),
        (1950, -245, 311, 135, 250, .25),
        (2500, 40, 390, 142, 290, -.15),
        (3230, 405, 380, 133, 304, -.26),
        (3710, -435, 400, 139, 336, .30),
    ):
        along = -x - depth
        across = z - centre
        side = (across - angle * along) / span
        if abs(side) >= 1:
            continue
        crest = along + .88 * length * side**2 + angle * across
        width = length * (.41 if crest < 0 else 1.24) * (1 - .50 * side**2)
        profile = (1 - smooth(0, width, abs(crest))) * (1 - side**2)**1.17
        dunes += rise * profile

    basin = smooth(-4800, -4000, x) * (1 - smooth(-200, -92, x))
    basin *= smooth(-1930, -1020, z) * (1 - smooth(1080, 1900, z))
    return rim + basin * (land + dunes)


def protected(x, z):
    # All four authored views face north. Preserve their entire horizontal
    # cone, including the raised night view, and the flythrough inside it.
    return x >= -8 or x >= north_edge(z)


def north_edge(z):
    return -NORTH_CONE_SLOPE * max(0., 16 - z) - 2


def split_rim_faces(points, triangles, face_cells, refine, midpoint):
    """Refine the near rock in both directions and stitch adjoining strips."""
    def edges(tri):
        return [tuple(sorted((a, b))) for a, b in zip(tri, (*tri[1:], tri[0]))]

    def location(edge):
        # Source normals split at the lookout crease. Its coincident
        # edge copies must still cut both sides at exactly the same place.
        return tuple(sorted(points[k] for k in edge))

    split = {location(edge) for tri, cell in zip(triangles, face_cells)
             if refine(*cell) for edge in edges(tri)}
    result = []
    for tri, cell in zip(triangles, face_cells):
        mids = [midpoint(*edge, *cell) if location(edge) in split else None for edge in edges(tri)]
        count = sum(m is not None for m in mids)
        if count == 0:
            result.append(tri)
        elif count == 3:
            a, b, c = tri
            u, v, w = mids
            result.extend(((a, u, w), (u, b, v), (w, v, c), (u, v, w)))
        elif count == 1:
            k = next(i for i, m in enumerate(mids) if m is not None)
            a, b, c = tri[k:] + tri[:k]
            m = mids[k]
            result.extend(((a, m, c), (m, b, c)))
        else:
            k = (mids.index(None) + 1) % 3
            a, b, c = tri[k:] + tri[:k]
            u, v, _ = mids[k:] + mids[:k]
            result.extend(((a, u, v), (a, v, c), (u, b, v)))
    return result


def mesh():
    points, normals, uv, original = valley.terrain()
    x_axis, z_axis = valley.terrain_axes()
    nx, nz = len(x_axis), len(z_axis)
    xs = [points[i][0] for i in range(nx)]
    zs = [points[j * nx][2] for j in range(nz)]
    base_count = len(points)

    @lru_cache(maxsize=None)
    def active(i, j):
        if not (0 <= i < nx - 1 and 0 <= j < nz - 1):
            return False
        return (xs[i + 1] > -4800 and zs[j + 1] < 1900
                and all(not protected(x, z) for x in xs[i:i + 2] for z in zs[j:j + 2]))

    def corner_weight(i, j):
        if not all(active(i + di, j + dj) for di in (-1, 0) for dj in (-1, 0)):
            return 0.
        x, z = xs[i], zs[j]
        north_clearance = north_edge(z) - x
        # A continuous fade ahead of the north-facing boundary stops the
        # row-by-row transition from cutting steps into the protected shelf.
        return lerp(smooth(4, 24, north_clearance), 1., smooth(0, 9, z))

    def corners(i, j):
        return tuple(corner_weight(k, l) for k, l in ((i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)))

    def delta(x, z, i, j, weights):
        a, b, c, d = weights
        u = (x - xs[i]) / (xs[i + 1] - xs[i])
        v = (z - zs[j]) / (zs[j + 1] - zs[j])
        weight = lerp(lerp(a, b, u), lerp(c, d, u), v)
        return weight * (elevation(x, z) - valley.ground(x, z)) if weight else 0.

    offsets = [0.] * base_count
    # Corner copies at authored creases must stay coincident.
    moves = {}
    weights_by_cell = {}
    for j in range(nz - 1):
        for i in range(nx - 1):
            if not active(i, j):
                continue
            weights = corners(i, j)
            weights_by_cell[i, j] = weights
            for weight, position in zip(weights, ((i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1))):
                if weight and position not in moves:
                    k, l = position
                    x, z = xs[k], zs[l]
                    moves[x, z] = weight * (elevation(x, z) - valley.ground(x, z))
    for k, (x, _, z) in enumerate(points):
        offsets[k] = moves.get((x, z), 0.)

    triangles = []
    face_cells = []
    cuts = {}
    base_normals = normals.copy()

    def edge_at(a, b, step, count, i, j):
        # Both adjoining triangles use the same point on the base edge.
        if points[a][0] > points[b][0]:
            a, b = b, a
        if step == 0:
            return a
        if step == count:
            return b
        key = a, b, step
        if key in cuts:
            return cuts[key]
        t = step / count
        x, y, z = (lerp(p, q, t) for p, q in zip(points[a], points[b]))
        k = cuts[key] = len(points)
        points.append((x, y, z))
        uv.append(tuple(lerp(p, q, t) for p, q in zip(uv[a], uv[b])))
        base_normals.append(tuple(lerp(p, q, t) for p, q in zip(base_normals[a], base_normals[b])))
        offsets.append(delta(x, z, i, j, weights_by_cell.get((i, j), (0.,) * 4)))
        return k

    for j in range(nz - 1):
        for i in range(nx - 1):
            emitted = len(triangles)
            first = 2 * (j * (nx - 1) + i)
            on = active(i, j)
            spacing = 1.1 if -90 <= xs[i] < -8 else 9 if -900 <= xs[i] < -90 else 65
            count = max(1, math.ceil((xs[i + 1] - xs[i]) / spacing))
            for tri in original[first:first + 2]:
                # Every source triangle has one constant-z edge. Strip
                # subdivision keeps its original diagonal as a mesh edge.
                a, b, c = next((tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]) for k in range(3)
                               if points[tri[k]][2] == points[tri[(k + 1) % 3]][2])
                row = j if points[a][2] == zs[j] else j + 1
                if count == 1 or not (on or active(i, row - 1) or active(i, row)):
                    triangles.append(tri)
                    continue
                start = 0 if points[a][0] < points[b][0] else count
                steps = range(start, count + 1) if start == 0 else range(count, -1, -1)
                edge = [edge_at(a, b, t, count, i, j) for t in steps]
                if not on:
                    triangles.extend((u, v, c) for u, v in zip(edge, edge[1:]))
                    continue
                lone = start if points[c][0] == points[a][0] else count - start
                longer = b if lone == start else a
                diagonal = [edge_at(c, longer, t, count, i, j) for t in steps]
                for u, v, w, q in zip(edge, edge[1:], diagonal[1:], diagonal):
                    if u != q:
                        triangles.append((u, v, q))
                    if v != w:
                        triangles.append((v, w, q))

            face_cells.extend([(i, j)] * (len(triangles) - emitted))

    def refine(i, j):
        return active(i, j) and -90 <= xs[i] < -8 and zs[j + 1] < 64 and zs[j] > -58

    @lru_cache(maxsize=None)
    def midpoint(a, b, i, j):
        return edge_at(a, b, 1, 2, i, j)

    # Midpoints of already split edges cannot share the coarse strip cache:
    # some of those edges already have a cut indexed by the same step.
    cuts.clear()
    triangles = split_rim_faces(points, triangles, face_cells, refine, midpoint)

    # Transport the original shading normals by the change in each face
    # gradient. Untouched rock keeps the original shading, including creases.
    base = [tuple(struct.unpack('<3f', struct.pack('<3f', *p))) for p in points]
    points = [struct.unpack('<3f', struct.pack('<3f', x, y + d, z))
              for (x, y, z), d in zip(points, offsets)]
    normals = [valley.unit(n) for n in base_normals]
    sums = [[0., 0., 0.] for _ in points]
    incident = [0] * len(points)
    for tri in triangles:
        if not any(offsets[k] for k in tri):
            continue
        def face(vertices):
            a, b, c = (vertices[k] for k in tri)
            return valley.cross(valley.sub(b, a), valley.sub(c, a))
        before, after = face(base), face(points)
        for k in tri:
            incident[k] += 1
            for lane in (0, 1, 2):
                sums[k][lane] += (after[lane] - before[lane]) / before[1]
    for k, change in enumerate(sums):
        if any(change):
            normals[k] = valley.unit(tuple(a + b / incident[k] for a, b in zip(normals[k], change)))
    # Break the shading at an abrupt riser rather than interpolating a
    # smooth normal that points behind its face.
    for index, (a, b, c) in enumerate(triangles):
        if not (incident[a] or incident[b] or incident[c]):
            continue
        face_normal = valley.unit(valley.cross(valley.sub(points[b], points[a]),
                                             valley.sub(points[c], points[a])))
        average = tuple(normals[a][j] + normals[b][j] + normals[c][j] for j in range(3))
        if valley.dot(face_normal, valley.unit(average)) > .10:
            continue
        triangles[index] = tuple(range(len(points), len(points) + 3))
        for vertex in (a, b, c):
            points.append(points[vertex])
            normals.append(face_normal)
            uv.append(uv[vertex])
    assert len(points) <= 65536, len(points)
    return points, normals, uv, triangles
