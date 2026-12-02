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
    for rock in OUTCROPS:
        height = rock.above(x, z, height)
    # Part of the left bank has shed its upper bed into the wash. Its
    # fracture crosses the face obliquely and dies out in the talus.
    slit = z - 222. + .43 * (x + 394.)
    fall = exp(-(slit / 10.5)**2 - ((x + 387.) / 31.)**2)
    notch = exp(-((z - 209. + .24 * (x + 405.)) / 12.5)**2 - ((x + 406.) / 43.)**2)
    saddle = exp(-((z - 245. - .45 * (x + 366.)) / 17.)**2 - ((x + 369.) / 30.)**2)
    return height - (17.5 * fall + 21. * notch + 15. * saddle)


def cliff_mesh(valley, north_edge):
    """Fit the retained scan to separate fractured rock masses."""
    source = Path(__file__).with_name('authored') / 'namaqualand-boulder-05.json'
    scan = json.loads(source.read_text())
    points, uv, indices = [], [], []
    for x, y, z, width, height, depth, yaw in (
        (-28.0, 208., -8.5, 18., 32.9, 14., -.55),
        (-37.0, 193., -21., 24., 47.6, 21., 1.41),
        (-21.0, 220., 2.8, 15., 20., 12., 2.43),
        (-23.4, 205., 34.2, 21., 35.6, 18., .42),
        (-42.8, 179., 47.0, 32., 48.5, 23., -2.05),
        (-399.0, 132., 210.0, 102., 66., 84., 1.14),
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

    # Weathered transitions shade smoothly. Retain the bedding breaks
    # where that smoothed vector does not point out of the triangle.
    normals = valley.normals_from_faces(points, indices)
    for i, triangle in enumerate(indices):
        a, b, c = (points[k] for k in triangle)
        normal = valley.unit(valley.cross(valley.sub(b, a), valley.sub(c, a)))
        average = tuple(sum(normals[k][axis] for k in triangle) for axis in range(3))
        if valley.dot(normal, valley.unit(average)) > .26:
            continue
        indices[i] = tuple(range(len(points), len(points) + 3))
        for k in triangle:
            points.append(points[k])
            uv.append(uv[k])
            normals.append(normal)
    return points, normals, uv, indices
