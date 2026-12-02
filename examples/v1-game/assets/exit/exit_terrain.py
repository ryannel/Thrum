"""The exit's west lookout and basin, on the dry valley's terrain grid."""

import math
import struct

import generate as valley


def smooth(a, b, x):
    t = min(1., max(0., (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def elevation(x, z):
    base = valley.ground(x, z)
    if x >= -8 or x <= -4800:
        return base

    # A recessed notch between two rocky shoulders reveals the apron's upper
    # slope. Fade the cut out before the north and south sides of the shelf.
    rim_window = smooth(-48, -24, z) * (1 - smooth(58, 110, z))
    retreat = (18 + 19 * math.exp(-((z - 11) / 17)**2)
               + 5 * valley.noise(x * .08, z, 11)
               + 3 * valley.noise(11, z, 4))
    shift = retreat * rim_window * smooth(-186, -91, x) * (1 - smooth(-19, -8, x))
    rim = valley.ground(x - shift, z) if shift else base
    rim += rim_window * smooth(-70, -51, x) * (1 - smooth(-15, -8, x)) * (
        2.2 * valley.noise(x, z, 12) + .75 * valley.noise(x, z, 3.8))

    # Off-axis benches and steep-sided mesas overlap at distinct depths. The
    # lower west faces stay below the lookout's solar sight lines.
    land = 0.
    for cx, cz, rx, rz, rise, form in (
        (-178, 126, 106, 107, 118, 1.6),
        (-265, -126, 114, 105, 131, 2.2),
        (-470, 292, 153, 170, 143, 3.1),
        (-690, -194, 139, 175, 139, 3.4),
        (-1050, 204, 211, 251, 151, 3.8),
        (-1560, -690, 201, 309, 141, 2.8),
        (-1820, 754, 321, 365, 131, 2.6),
    ):
        dx, dz = x - cx, z - cz
        rough = .14 * valley.noise(x, z, 76)
        radius = math.hypot((dx + .20 * dz) / rx, dz / rz)
        r = max(0., radius + rough)
        if form >= 3:
            # Eroded caprock, then a short bench above a broader talus apron.
            profile = (.21 * (1 - smooth(.48, .70, r))
                       + .40 * (1 - smooth(.63, 1.06, r))
                       + .39 * (1 - smooth(.88, 1.55, r)))
            profile *= .95 + .05 * valley.noise(x + cx, z, 63)
        else:
            profile = math.exp(-r**form)
        land += rise * profile

    # Stagger the dune arms and bend their crests across the view. A narrow
    # slip face and a long upwind shoulder give coherent bands at low Sun.
    dunes = 0.
    for depth, centre, span, rise, bend in (
        (1610, 258, 660, 45, 154),
        (2090, -203, 890, 78, -231),
        (2580, 440, 1040, 101, 273),
        (3160, -501, 1120, 110, -265),
        (3810, 497, 1190, 104, 332),
    ):
        side = (z - centre) / span
        crest = depth + bend * (1 - math.exp(-2.2 * side**2)) + .10 * (z - centre)
        offset = -x - crest + 55 * valley.noise(depth, z, 380)
        dunes += rise * math.exp(-1.6 * side**2 - (offset / (240 if offset < 0 else 108))**2)

    basin = smooth(-4800, -4000, x) * (1 - smooth(-200, -92, x))
    basin *= smooth(-1930, -1020, z) * (1 - smooth(1080, 1900, z))
    return rim + basin * (land + dunes)


def mesh():
    xs, zs = valley.terrain_axes()
    # Add an even number of columns to each refined interval so the original
    # diagonal parity survives outside it, especially on the western skyline.
    refined = []
    for a, b in zip(xs, xs[1:]):
        refined.append(a)
        spacing = (1.3 if -85 <= a < -8 else 12 if -900 <= a < -85 else
                   65 if -4400 <= a < -900 else math.inf)
        added = 2 * int((b - a) / (2 * spacing)) if math.isfinite(spacing) else 0
        refined.extend(a + (b - a) * i / (added + 1) for i in range(1, added + 1))
    refined.append(xs[-1])
    refined = sorted(set(refined))
    # Round positions first, as the cooker reads the glTF float32 lanes.
    points = [struct.unpack('<3f', struct.pack('<3f', x, elevation(x, z), z))
              for z in zs for x in refined]
    nx, nz = len(refined), len(zs)
    assert len(points) < 65536
    normals = [valley.heightfield_normal(points, i, nx, nz) for i in range(len(points))]
    uv = [valley.ground_uv(x, z) for z in zs for x in refined]
    splits = {}

    def corner(i, j, ci, cj):
        k = j * nx + i
        x, _, z = points[k]
        x_side = (1 if i == ci else -1) if x == valley.LOOKOUT_X_EDGES[1] else 0
        z_side = (1 if j == cj else -1) if z in valley.LOOKOUT_Z_EDGES else 0
        if not (x_side or z_side):
            return k
        key = k, x_side, z_side
        if key not in splits:
            splits[key] = len(points)
            points.append(points[k])
            uv.append(uv[k])
            normals.append(valley.heightfield_normal(points, k, nx, nz, x_side, z_side))
        return splits[key]

    triangles = []
    for j in range(nz - 1):
        for i in range(nx - 1):
            a, b, c, d = (corner(i + di, j + dj, i, j)
                          for di, dj in ((0, 0), (1, 0), (0, 1), (1, 1)))
            if (i + j) % 2:
                triangles.extend(((a, b, c), (b, d, c)))
            else:
                triangles.extend(((a, b, d), (a, d, c)))
    assert len(points) <= 65536
    return points, normals, uv, triangles
