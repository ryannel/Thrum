"""The exit's west lookout and basin, on the dry valley's terrain grid."""

import math
from functools import lru_cache
import struct

import generate as valley
from rock_sections import rock_sections

NORTH_CONE_SLOPE = .81


def smooth(a, b, x):
    t = min(1., max(0., (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def lerp(a, b, t):
    return a + (b - a) * t


def lookout_rock(x, z, base):
    """Eroded back edge of the original cap, not a translated ramp."""
    end = smooth(-60, -35, z) * (1 - smooth(61, 108, z))
    opening = smooth(-5., 8., z) * (1 - smooth(23., 38., z))
    recede = (17. - 10. * opening
              + 3.5 * math.exp(-((z - 38.) / 6.)**2)
              - 3.6 * math.exp(-((z - 46.) / 4.5)**2)
              + 3.7 * valley.noise(18, z, 11))
    joint = valley.noise(x + .38 * z, z, 5.7)
    d = -x - recede
    # Scarps at unequal setbacks. Each lies on a short bench; their
    # offsets vary separately so the edge does not turn into parallel ribs.
    bed_end = smooth(-.30, .30, valley.noise(40, z, 13))
    cap = (8. + 7. * bed_end + 13. * opening) * smooth(
        -1., 2.3 + 2.6 * bed_end, d + 2.9 * valley.noise(70, z, 6.5))
    cap += (16. - 7. * bed_end) * smooth(6.2, 11.5, d + 4.9 * valley.noise(110, z, 9.))
    bench = 28. * smooth(16., 22.8, d + 5.9 * valley.noise(150, z, 14.))
    shoulder = 38. * smooth(28., 39., d + 5.4 * valley.noise(190, z, 20.))
    apron = 76. * smooth(41., 87., d + 6.2 * valley.noise(230, z, 28.))
    rough = (smooth(-3., 2., d) * (1 - smooth(33., 66., d))
             * (2.65 * joint + .54 * valley.noise(x, z, 2.7)))
    # Cross-cut the exposed face with staggered recesses. Fade the
    # slots before they reach the tread or run into the loose apron.
    for depth, strike, scale, centre, recess in (
        (0.5, -.60, 2.3, 31.7, 3.8), (2., .45, 2.6, 36., 6.5),
        (9., .33, 3.5, 41., 5.1), (18., -.28, 4.1, 49., 6.6),
        (4., -.55, 2.4, 1., 5.4), (11., .37, 3.6, -7., 6.4),
        (19., -.40, 4.5, -17., 5.3),
    ):
        seam = (z - centre + strike * (d - depth)) / scale + .47 * joint
        rough -= recess * math.exp(-seam**2 - ((d - depth) / 5.8)**2)
    cut = 240. - (cap + bench + shoulder + apron) + rough
    # Retain low ground below the cap and blend back to the untouched floor.
    # The cone taper is applied separately to the final triangle vertices.
    fade = smooth(-145., -95., x) * (1 - smooth(-12., -8., x))
    return lerp(base, min(base + 1.8, cut), end * fade)


def cut_bank(r, along, across, grain, *, south):
    """Asymmetric hard benches above talus, with erosion slots across strike."""
    if south:
        tiers = ((.38, .08, .27), (.64, .12, .26), (.90, .14, .25))
        strike, phase = .21, -.19
        troughs = ((-.30, .30, .13, .20), (.48, -.51, .15, .20))
    else:
        tiers = ((.35, .11, .16), (.56, .10, .30), (.81, .14, .29))
        strike, phase = -.17, .23
        troughs = ((-.46, .16, .12, .18), (.23, -.44, .17, .24))
    rise = 0.
    for i, (edge, wall, share) in enumerate(tiers):
        seam = r + strike * across * (i % 2 - .40) + .07 * grain
        seam += .073 * math.sin((4.1 + i * 1.9) * (along + across + phase) + i * 2.3)
        rise += share * (1 - smooth(edge, edge + wall, seam))
    foot = .22 * (1 - smooth(.68, 1.33, r))
    for intercept, slope, gap, depth in troughs:
        seam = across + along * slope - intercept + .15 * grain
        rise -= depth * math.exp(-(seam / gap)**2) * smooth(.24, .45, r) * (1 - smooth(.87, 1.13, r))
    # The outer beds have thinner recesses as well as the large slots.
    strata = 0.
    for datum, bend, width, scale in ((.46, -.09, .05, .047), (.73, .13, .06, .058),
                                       (.98, -.11, .06, .044)):
        seam = r - datum + bend * along + .11 * grain
        strata += scale * math.exp(-(seam / width)**2) * (.38 + .62 * smooth(-.75, .1, across))
    return max(0., foot + rise - strata) * (.97 + .08 * grain)


def elevation(x, z):
    base = valley.ground(x, z)
    if x >= -8 or x <= -6900:
        return base

    rim = lookout_rock(x, z, base)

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
                # Broad caprock breaks into lobes down the face. Two
                # oblique erosion cuts disrupt both the cap and the slope.
                grain = valley.noise(x + .22 * z + cx, z, 29)
                notch = smooth(.04, .36, across + .43 * along + .19 * grain)
                talus = math.exp(-max(0., math.hypot(along, across) + rough)**1.55)
                bands = ((-.23, -.43, .14, .26), (.41, .31, .12, .17)) if cx > -200 else (
                    (-.46, .22, .18, .16), (.05, -.59, .15, .29), (.57, .15, .12, .22))
                cut = 0.
                for intercept, slope, gap, depth in bands:
                    seam = across + along * slope - intercept + .20 * grain
                    cut += depth * math.exp(-(seam / gap)**2)
                if cx > -200:
                    profile = lerp(profile, talus, .24 + .38 * notch)
                else:
                    profile = lerp(profile, talus, .43 - .29 * notch)
                profile *= .93 + .23 * grain - cut
                profile = lerp(profile, cut_bank(r, along, across, grain, south=cx > -200), .58)
            elif cx in (-445, -758):
                grain = valley.noise(x + cz, z - cx, 57)
                profile = cut_bank(r, along, across, grain, south=cx == -445)
            elif cx > -1100:
                fault = valley.noise(x + cz, z - cx, 53)
                profile *= .95 + .11 * fault
                profile -= .085 * bench * math.exp(-((across - along * .52 + fault * .26) / .16)**2)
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
        (2820, 1000, 270, 78, 195, -.35),
        (3680, 1290, 310, 97, 250, .25),
        (4100, -1020, 282, 64, 190, -.12),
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
    # Long oblique dunes extend across the open western flank before the
    # original skyline. This broad relief uses the original coarse cells.
    flank = 0.
    for depth, centre, span, rise, length, angle in (
        (1910, 2030, 360, 56, 220, .28),
        (2440, 3010, 425, 76, 268, .38),
        (3300, 2330, 480, 122, 330, -.31),
        (4400, 3240, 620, 143, 385, .29),
        (5070, 1330, 550, 108, 410, -.25),
        (5640, 2520, 700, 131, 430, .34),
        (5670, -1170, 490, 97, 355, -.30),
    ):
        along = -x - depth
        side = (z - centre - angle * along) / span
        if abs(side) >= 1:
            continue
        crest = along + .68 * length * side**2
        width = length * (.74 if crest < 0 else 1.3)
        flank += rise * (1 - smooth(0, width, abs(crest))) * (1 - side**2)**1.11
    return rim + basin * (land + dunes) + flank


def protected(x, z):
    # All four authored views face north. Preserve their entire horizontal
    # cone, including the raised night view, and the flythrough inside it.
    return x >= -8 or x >= north_edge(z)


def north_edge(z):
    # The worst authored horizontal cone already includes camera pitch
    # and is strictly inside this bound. The frozen triangles themselves
    # supply the geometric margin at the edge.
    return -NORTH_CONE_SLOPE * max(0., 16 - z)


def split_rim_faces(points, triangles, refine_edge, midpoint):
    """Refine the near rock in both directions and stitch adjoining strips."""
    def edges(tri):
        return [tuple(sorted((a, b))) for a, b in zip(tri, (*tri[1:], tri[0]))]

    def location(edge):
        # Source normals split at the lookout crease. Its coincident
        # edge copies must still cut both sides at exactly the same place.
        return tuple(sorted(points[k] for k in edge))

    split = {location(edge) for tri in triangles for edge in edges(tri)
             if refine_edge(edge)}
    result = []
    for tri in triangles:
        mids = [midpoint(*edge) if location(edge) in split else None for edge in edges(tri)]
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

    def near(i, j):
        return -90 <= xs[i] < -8 and zs[j + 1] < 59 and zs[j] > -48

    @lru_cache(maxsize=None)
    def active(i, j):
        if not (0 <= i < nx - 1 and 0 <= j < nz - 1):
            return False
        unprotected = [not protected(x, z) for x in xs[i:i + 2] for z in zs[j:j + 2]]
        return (xs[i + 1] > -4800 and zs[j + 1] < 1900
                and (any if near(i, j) else all)(unprotected))

    triangles = []
    cuts = {}
    base_normals = normals.copy()

    def edge_at(a, b, step, count):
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
        return k

    for j in range(nz - 1):
        for i in range(nx - 1):
            first = 2 * (j * (nx - 1) + i)
            on = active(i, j)
            spacing = 1.65 if -90 <= xs[i] < -8 else 9 if -900 <= xs[i] < -90 else 72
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
                edge = [edge_at(a, b, t, count) for t in steps]
                if not on:
                    triangles.extend((u, v, c) for u, v in zip(edge, edge[1:]))
                    continue
                lone = start if points[c][0] == points[a][0] else count - start
                longer = b if lone == start else a
                diagonal = [edge_at(c, longer, t, count) for t in steps]
                for u, v, w, q in zip(edge, edge[1:], diagonal[1:], diagonal):
                    if u != q:
                        triangles.append((u, v, q))
                    if v != w:
                        triangles.append((v, w, q))

    def close(edge):
        a, b = (points[k] for k in edge)
        x, _, z = tuple((u + v) * .5 for u, v in zip(a, b))
        return -90 < x < -8 and -46 < z < 57 and not protected(x, z)

    def long_across_face(edge):
        a, b = (points[k] for k in edge)
        x, _, z = tuple((u + v) * .5 for u, v in zip(a, b))
        if -87 < x < -8 and -36 < z < 57:
            return (not protected(x, z) and abs(a[2] - b[2]) > 1.85)
        # Anisotropic source quads originally stretch down the two
        # visible mesa faces. Shorten only their long cross-strike edges.
        return (-805 < x < -345 and 87 < abs(z) < 310 and abs(a[2] - b[2]) > 9.)

    def midpoint(a, b):
        return edge_at(a, b, 1, 2)

    # Midpoints of already split edges cannot share the coarse strip cache:
    # some of those edges already have a cut indexed by the same step.
    cuts.clear()
    triangles = split_rim_faces(points, triangles, close, midpoint)
    cuts.clear()
    triangles = split_rim_faces(points, triangles, long_across_face, midpoint)

    # Transport the original shading normals by the change in each face
    # gradient. Untouched rock keeps the original shading, including creases.
    base = [struct.unpack('<3f', struct.pack('<3f', *p)) for p in points]
    # Freeze by the final triangles, not by entire coarse source cells.
    # Otherwise the diagonal north-view boundary leaves a staircase of
    # untouched shelf rows when viewed obliquely from the west.
    frozen = {(base[k][0], base[k][2]) for tri in triangles
              if any(protected(base[v][0], base[v][2]) for v in tri) for k in tri}
    offsets = []
    for x, _, z in base:
        if (x, z) in frozen or not (-6900 < x < -8 and -2000 < z < 5000):
            offsets.append(0.)
            continue
        north_clearance = north_edge(z) - x
        cone_width = lerp(26., 15., smooth(-30., -6., z) * (1 - smooth(2., 11., z)))
        fade = lerp(smooth(2, cone_width, north_clearance), 1., smooth(0, 9, z))
        original_y = valley.ground(x, z)
        shaped = lerp(original_y, elevation(x, z), fade)
        # Cross-section blocks have their own bounded falloff at the
        # preserved cone. No vertex of a protected triangle is moved.
        detailed = rock_sections(x, z, shaped, north_clearance)
        # Soften the ends of the carved panels at a smaller scale
        # than their structural joints. The weathering follows the cut
        # and goes to zero at the limits of each carved patch.
        if x > -68. and abs(detailed - shaped) > .05:
            grain = .47 * valley.noise(x + .37 * z, z, 2.8) + .19 * valley.noise(x, z, 1.65)
            detailed += smooth(.05, 2.1, abs(detailed - shaped)) * grain
        shaped = lerp(shaped, detailed, smooth(.6, 4.1, north_clearance)
                      * (1 - smooth(-11., -8., x)))
        offsets.append(shaped - original_y)
    points = [struct.unpack('<3f', struct.pack('<3f', x, y + d, z))
              for (x, y, z), d in zip(base, offsets)]
    # The valley's UVs are projected from above. On the sculpted walls
    # that projection stretches grains to the full height of a riser.
    # An oblique projection brings in metres along the modified rock faces.
    # The unmodified, protected and far surfaces keep their original UVs.
    for k, ((x, _, z), offset) in enumerate(zip(base, offsets)):
        if not offset:
            continue
        close_rock = smooth(-120., -57., x) * (1 - smooth(-12., -8., x))
        close_rock *= smooth(-34., -19., z) * (1 - smooth(48., 66., z))
        bank = smooth(-825., -650., x) * (1 - smooth(-340., -300., x))
        bank *= smooth(60., 105., abs(z)) * (1 - smooth(266., 350., abs(z)))
        if close_rock > 0. or bank > 0.:
            metres = offset * (.64 * close_rock - .44 * bank)
            u0, v0 = valley.ground_uv(x, z)
            u, v = valley.ground_uv(x + metres, z + .46 * metres)
            uv[k] = uv[k][0] + u - u0, uv[k][1] + v - v0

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
