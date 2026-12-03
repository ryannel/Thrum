"""Section drawings for the rock at the exit lookout and above its wash.

The close crowns have opposing faces and undercuts and are placed as one
cliff mesh. The distant shoulders can still be projected into the heightfield.
"""

import json
from math import cos, exp, sin
from pathlib import Path


class Outcrop:
    def __init__(self, x, z, outline, beds):
        rings = [
            [(x + dx * width + shift_x, height + dx * dip_x + dz * dip_z,
              z + dz * width + shift_z) for dx, dz in outline]
            for width, shift_x, shift_z, height, dip_x, dip_z in beds
        ]
        self.rings = rings
        crown = rings[0]
        self.faces = [(crown[0], crown[i], crown[i + 1]) for i in range(1, len(crown) - 1)]
        for inner, outer in zip(rings, rings[1:]):
            for i in range(len(outline)):
                j = (i + 1) % len(outline)
                self.faces.extend(((inner[i], outer[i], outer[j]), (inner[i], outer[j], inner[j])))
        self.x0 = min(p[0] for ring in rings for p in ring)
        self.x1 = max(p[0] for ring in rings for p in ring)
        self.z0 = min(p[2] for ring in rings for p in ring)
        self.z1 = max(p[2] for ring in rings for p in ring)

    def above(self, x, z, height):
        if not (self.x0 <= x <= self.x1 and self.z0 <= z <= self.z1):
            return height
        # The top of each section is a set of independently sloping
        # panels. Keep the highest panel over this point if two overlap.
        for (ax, ay, az), (bx, by, bz), (cx, cy, cz) in self.faces:
            det = (bx - ax) * (cz - az) - (bz - az) * (cx - ax)
            if abs(det) < 1e-8:
                continue
            u = ((x - ax) * (cz - az) - (z - az) * (cx - ax)) / det
            v = ((bx - ax) * (z - az) - (bz - az) * (x - ax)) / det
            if min(u, v, 1. - u - v) >= -1e-9:
                height = max(height, ay + u * (by - ay) + v * (cy - ay))
        return height


# For each outcrop, the ordered outline defines its horizontal joints in
# metres from the anchor. A bed gives width, X/Z drift, altitude and dip.
OUTCROPS = (
    Outcrop(-18.5, 33.5,
            ((-6.1, -1.5), (-3.7, -4.5), (1.3, -3.4), (5.8, -1.4),
             (4.4, 3.2), (-.8, 4.7), (-5.1, 2.8)),
            ((.66, .3, -.35, 238.5, -.11, .33), (.58, -.35, -.2, 237.4, .06, -.23),
             (.71, -.8, .15, 235.7, .29, -.25),
             (.88, -.5, .2, 233.6, .29, -.17), (1.25, -2.7, .9, 223.1, -.21, .29),
             (1.55, -2.2, 1.1, 189., 0., 0.))),
    Outcrop(-27.6, 40.3,
            ((-7.3, -1.1), (-5.8, -5.0), (.0, -4.1), (6.6, -2.6), (7.5, 2.1),
             (2.1, 5.2), (-2.4, 4.7)),
            ((.51, 1.4, .4, 236.2, .15, -.31), (.82, -.4, -.9, 230.1, -.10, .17),
             (.93, -.8, -.3, 224.7, -.52, .33), (1.27, -2.4, -.8, 219.3, .11, -.16),
             (1.52, -2.3, .2, 181., 0., 0.))),
    Outcrop(-38.4, 47.4,
            ((-9.3, -3.7), (-.3, -5.3), (6.9, -2.9), (8.2, 1.7), (4.1, 5.2),
             (-4.2, 5.5), (-7.0, 3.0)),
            ((.52, .5, -.8, 224.8, -.08, -.34), (.77, -1.7, -.6, 216.2, -.22, .43),
             (1.04, -2.4, -.3, 209.7, .14, .14), (1.38, -1.8, .8, 165., 0., 0.))),
    Outcrop(-20.1, 1.0,
            ((-5.8, -1.2), (-2.1, -4.0), (3.4, -2.6), (4.3, .3), (2.3, 2.7),
             (-.5, 4.2), (-5.5, 1.6)),
            ((.67, .1, .4, 237.65, -.31, .23), (.50, -.9, .25, 236.72, -.12, .23),
             (.85, -1.0, -.5, 234.55, .26, -.12),
             (.94, -1.6, -.3, 230.7, .36, .12), (1.26, -1.2, .5, 214.1, -.36, .32),
             (1.61, -2.1, .5, 189., 0., 0.))),
    Outcrop(-29.5, -8.0,
            ((-7.9, -.3), (-4.1, -4.8), (.2, -4.9), (5.7, -2.3), (6.4, 1.05),
             (2.8, 4.4), (-3.4, 3.8)),
            ((.56, 1.1, -.9, 235.8, -.04, .38), (.83, -.6, .2, 230.8, -.32, -.16),
             (1.01, -1.9, .4, 225., .45, -.21), (1.32, -1.3, .5, 201.4, .11, 0.),
             (1.62, -1.7, .9, 178., 0., 0.))),
    Outcrop(-38.9, -15.7,
            ((-10.4, -1.4), (-5.4, -4.8), (1.7, -5.7), (7.4, -2.4), (6.9, 1.3),
             (1.4, 4.9), (-6.7, 3.4)),
            ((.61, .8, -.2, 231.5, .15, -.09), (.85, -.3, 1.7, 219.8, -.05, .32),
             (1.11, -1.1, 1.2, 213.1, .32, .16), (1.65, -2.9, .0, 171., 0., 0.))),
    Outcrop(-386., 206.,
            ((-42., -9.), (-15., -29.), (27., -26.), (54., -1.), (31., 20.), (-12., 27.),
             (-38., 12.)),
            ((.55, 1., -2., 187., -.14, .18), (.70, 5., -4., 176., .23, -.28),
             (.90, 8., -3., 164., -.08, .15), (1.42, 3., 4., 111., .19, -.19),
             (1.68, 6., 8., 69., 0., 0.))),
    Outcrop(-425., 163.,
            ((-46., -7.), (-13., -24.), (30., -20.), (55., 11.), (27., 25.),
             (-24., 26.), (-40., 11.)),
            ((.45, -2., 5., 168., .09, .27), (.71, 2., .0, 156., .22, -.04),
             (.93, 5., -4., 142., .18, .32), (1.38, 6., 3., 75., 0., 0.))),
    Outcrop(-602., -191.,
            ((-44., -3.), (-31., -21.), (6., -28.), (53., -8.), (44., 13.),
             (10., 28.), (-38., 18.)),
            ((.51, .0, 2., 169., .01, -.29), (.75, 4., 1., 156., -.14, .11),
             (.96, 7., 4., 146., -.18, .32), (1.55, 16., 1., 76., 0., 0.))),
)


# Remnants of the north tread. These are attached at different setbacks
# and turn their broad faces in different directions across the apron.
FRINGE = (
    Outcrop(-34.4, -18.3,
            ((-9., -1.2), (-4.2, -5.9), (3.4, -4.7), (6.2, -1.8),
             (8.5, 1.8), (1.7, 5.2), (-4.5, 3.8)),
            ((.58, 1.2, -.8, 240.2, .19, -.22), (.49, -.8, -.3, 237.8, .26, -.17),
             (.79, -1.2, .5, 232.8, -.27, .33), (1.10, -2.3, .0, 226.9, .18, .16),
             (1.45, -2.6, .2, 175., 0., 0.))),
    Outcrop(-19.1, 3.2,
            ((-6.1, -.5), (-3.3, -3.9), (1.3, -3.2), (5.5, -2.1),
             (4.8, 1.1), (1.5, 3.1), (-2.9, 3.3)),
            ((.64, .3, -.5, 239.2, -.19, -.31), (.69, -.2, -.2, 236.2, .19, -.21),
             (.89, -1.3, .7, 234.1, .21, .22), (1.17, -3.2, .3, 216.5, -.15, .12),
             (1.31, -4.9, .6, 178., 0., 0.))),
)


def rock_sections(x, z, height, north_clearance):
    # Recess the connecting apron so protruding blocks have visible
    # flanks. Keep the new work clear of the north-facing ground.
    southern_notch = exp(-((x + 23) / 11)**2 - ((z - 37) / 11)**2)
    northern_notch = exp(-((north_clearance - 7) / 4.6)**2 - ((z + 5.1) / 13)**2)
    # Two clefts retreat toward different joints in the safe wedge of
    # rock beyond the frozen camera cone. The outer tread stays intact.
    north_clefts = 0.
    for centre, along, depth, shear in (
        (-15.3, 5.5, 14., -.15), (-4.2, 4.4, 17., .30), (2.9, 3.1, 10., -.38),
    ):
        seam = north_clearance - 3.8 + shear * (z - centre)
        north_clefts += depth * exp(-((z - centre) / along)**2 - (seam / 3.1)**2)
    height -= 9.0 * southern_notch + 12. * northern_notch + north_clefts
    for rock in OUTCROPS[6:]:
        height = rock.above(x, z, height)
    # Part of the left bank has shed its upper bed into the wash. Its
    # fracture crosses the face obliquely and dies out in the talus.
    slit = z - 222. + .43 * (x + 394.)
    fall = exp(-(slit / 10.5)**2 - ((x + 387.) / 31.)**2)
    notch = exp(-((z - 209. + .24 * (x + 405.)) / 12.5)**2 - ((x + 406.) / 43.)**2)
    saddle = exp(-((z - 245. - .45 * (x + 366.)) / 17.)**2 - ((x + 369.) / 30.)**2)
    # The left crest has shed a larger panel, leaving a broad,
    # slanted cleft through the upper wall instead of parallel treads.
    slide = exp(-((z - 219. + .57 * (x + 409.)) / 21.)**2 - ((x + 414.) / 52.)**2)
    return height - (15. * fall + 10. * notch + 15. * saddle + 30. * slide)


def cliff_mesh(valley, north_edge):
    """Sculpt each exposed bedding plane before assigning its normals."""
    points, uv, indices = [], [], []
    subdivisions = 3

    def sculpt(x, y, z):
        # The medium variation breaks the continuous panels. A smaller
        # component rounds and chips their corners, coherent across seams.
        fault = valley.noise(x + .37 * y, z - .29 * y, 3.8)
        erosion = valley.noise(x - .21 * z, y + .42 * z, 2.45)
        fines = valley.noise(z + .19 * y, x + .24 * y, 1.1)
        sx = x + .82 * fault + .19 * fines
        sz = z + .53 * erosion + .16 * fines
        sy = y + .95 * fault + .51 * erosion + .25 * fines
        return min(sx, -8.3, north_edge(sz) - .22), sy, sz

    for rock in (*OUTCROPS[:6], *FRINGE):
        toe = rock.rings[-1]
        assert all(point[1] == toe[0][1] for point in toe)
        # X/Z rings are counter-clockwise. Reverse the upper shell in Y-up.
        faces = [(a, c, b) for a, b, c in rock.faces]
        faces.extend((toe[0], toe[i], toe[i + 1]) for i in range(1, len(toe) - 1))
        vertices = {}

        def vertex(a, b, c, i, j):
            weights = subdivisions - i - j, i, j
            # Welding the unsculpted surface keeps the joints manifold.
            position = tuple(round(sum(value * weight for value, weight in zip(v, weights))
                                   / subdivisions, 8) for v in zip(a, b, c))
            k = vertices.get(position)
            if k is None:
                x, y, z = sculpt(*position)
                k = vertices[position] = len(points)
                points.append((x, y, z))
                uv.append(valley.ground_uv(x + .72 * (y - 232.), z + .37 * (y - 232.)))
            return k

        for a, b, c in faces:
            grid = {(i, j): vertex(a, b, c, i, j) for i in range(subdivisions + 1)
                    for j in range(subdivisions - i + 1)}
            for i in range(subdivisions):
                for j in range(subdivisions - i):
                    indices.append((grid[i, j], grid[i + 1, j], grid[i, j + 1]))
                    if i + j < subdivisions - 1:
                        indices.append((grid[i + 1, j], grid[i + 1, j + 1], grid[i, j + 1]))

    source = Path(__file__).with_name('authored') / 'namaqualand-boulder-05.json'
    scan = json.loads(source.read_text())
    for x, y, z, width, height, depth, yaw in (
        (-20.7, 222.5, -2.0, 10.1, 18.4, 10.8, 2.45),
        (-397., 159., 218., 69., 39., 53., -.62),
    ):
        base = len(points)
        for u, v, w in scan['points']:
            along, across = u * width, w * depth
            px = x + along * cos(yaw) - across * sin(yaw)
            pz = z + along * sin(yaw) + across * cos(yaw)
            py = y + v * height
            px = min(px, -14.8, north_edge(pz) - .32)
            points.append((px, py, pz))
            uv.append(valley.ground_uv(px + .63 * (py - y), pz + .34 * (py - y)))
        indices.extend(tuple(base + v for v in tri) for tri in scan['triangles'])

    return weathered_mesh(valley, points, uv, indices)


def weathered_mesh(geometry, points, uv, indices):
    """Preserve creases where a smooth normal would turn into a fracture face."""
    # Weathered transitions shade smoothly. Retain the bedding breaks
    # where that smoothed vector does not point out of the triangle.
    normals = geometry.normals_from_faces(points, indices)
    for i, triangle in enumerate(indices):
        a, b, c = (points[k] for k in triangle)
        normal = geometry.unit(geometry.cross(geometry.sub(b, a), geometry.sub(c, a)))
        average = tuple(sum(normals[k][axis] for k in triangle) for axis in range(3))
        if geometry.dot(normal, geometry.unit(average)) > .26:
            continue
        indices[i] = tuple(range(len(points), len(points) + 3))
        for k in triangle:
            points.append(points[k])
            uv.append(uv[k])
            normals.append(normal)
    return points, normals, uv, indices
