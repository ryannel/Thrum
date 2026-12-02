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

    # Fractured shelves step around the opening rather than tracing one
    # smooth arc. One blunt tongue overhangs the low apron on each side.
    rim_window = smooth(-47, -24, z) * (1 - smooth(61, 110, z))
    retreat = (33 + 10 * math.exp(-((z - 15) / 8)**2)
               - 17 * math.exp(-((z - 6) / 3.5)**2)
               - 7 * math.exp(-((z + 2) / 2.5)**2)
               - 12 * math.exp(-((z + 11) / 5)**2)
               - 14 * math.exp(-((z - 36) / 8)**2)
               + 5.5 * valley.noise(34, z, 8)
               + 2.8 * valley.noise(11, z, 3.8))
    shift = retreat * rim_window * smooth(-140, -76, x) * (1 - smooth(-19, -8, x))
    rim = valley.ground(x - shift, z) if shift else base
    rim_fraction = (x - shift + 55) / 9
    # Break the lip height as well as its setback. Neither the relief nor
    # the abrupt steps run back onto the shelf where the camera travels.
    rim += rim_window * math.exp(-rim_fraction**2) * (
        3.4 * valley.noise(x + 70, z, 7.5) + 2.0 * valley.noise(x - 9, z, 3.1)
        + 2.5 * valley.noise(x, z, 17))

    # Leave an open wash through the notch. The lower shoulders frame it
    # asymmetrically, and the higher, eroded mesas overlap behind them.
    land = 0.
    for cx, cz, rx, rz, rise, rock in (
        (-166, 112, 82, 91, 109, False),
        (-291, -118, 127, 92, 123, False),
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
            profile *= .94 + .06 * valley.noise(x + cx, z, 63)
        else:
            profile = math.exp(-max(0., math.hypot(along, across) + rough)**1.75)
        land += rise * profile

    # Curved dunes cross the opening at increasingly high sight angles.
    # Their short lee faces turn toward the lookout. In ridge shadow the
    # bright shoulder, dark face, and hazier silhouette still separate.
    dunes = 0.
    for depth, centre, span, rise, bend, turn in (
        (1130, 88, 470, 55, 190, -.24),
        (1690, -89, 625, 89, -225, .20),
        (2260, 225, 900, 119, 310, -.15),
        (2950, -173, 1010, 139, -320, .12),
        (3690, 267, 1150, 146, 340, -.16),
    ):
        side = (z - centre) / span
        crest = depth + bend * (1 - math.exp(-3.2 * side**2)) + turn * (z - centre)
        offset = -x - crest + 39 * valley.noise(depth, z, 250)
        dunes += rise * math.exp(-.88 * side**2 - (offset / (92 if offset < 0 else 244))**2)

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
