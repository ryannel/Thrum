"""Unwrap and bake the close sandstone row in object space, without baked light."""

import math
import random

import generate

WIDTH, HEIGHT = 1024, 512


def unwrap(points, faces, sides, levels):
    """Keep normals welded across UV cuts, but split them at sharp fractures."""
    face_normals = [generate.cross(generate.sub(points[b], points[a]),
                                   generate.sub(points[c], points[a])) for a, b, c in faces]
    directions = list(map(generate.unit, face_normals))
    incident = [[] for _ in points]
    for face, vertices in enumerate(faces):
        for index in vertices:
            incident[index].append(face)
    positions, normals, uv, indices, chart = [], [], [], [], {}

    def vertex(index, face, island, cut=False):
        # Area-weight shallow adjacencies, but let a chipped ledge keep a
        # discontinuity in shading instead of rounding across its break.
        group = tuple(i for i in incident[index]
                      if generate.dot(directions[face], directions[i]) >= .76)
        key = index, group, island, cut
        if key not in chart:
            x, y, z = points[index]
            angle = sides if cut else index % sides
            if island == 'side':
                # Vertical distances follow the actual beds instead of ring number.
                u, v = (16 + 992 * angle / sides), (16 + 352 * (1.7 - y) / 2.5)
            elif island == 'crown':
                u, v = 188 + 200 * (x + .22), 442 + 200 * (z + .18)
            else:
                u, v = 630 + 88 * x, 442 + 88 * z
            chart[key] = len(positions)
            positions.append(points[index])
            normals.append(generate.unit(tuple(sum(face_normals[i][axis] for i in group)
                                               for axis in range(3))))
            uv.append((u / WIDTH, v / HEIGHT))
        return chart[key]

    sole, crown = sides * levels, sides * levels + 1
    for face_index, face in enumerate(faces):
        if sole in face:
            indices.append(tuple(vertex(i, face_index, 'sole') for i in face))
        elif crown in face:
            indices.append(tuple(vertex(i, face_index, 'crown') for i in face))
        else:
            wrap = any(i % sides == sides - 1 for i in face)
            indices.append(tuple(vertex(i, face_index, 'side', wrap and i % sides == 0)
                                 for i in face))
    return positions, normals, uv, indices


_lattice = random.Random(431)
_VALUES = tuple(_lattice.uniform(-1, 1) for _ in range(4096))


def noise(x, y, z):
    i, j, k = math.floor(x), math.floor(y), math.floor(z)
    u, v, w = x - i, y - j, z - k
    u, v, w = (t*t*(3 - 2*t) for t in (u, v, w))

    def line(offset):
        a = _VALUES[(offset ^ (i * 1597334677)) & 4095]
        b = _VALUES[(offset ^ ((i + 1) * 1597334677)) & 4095]
        return a + u * (b - a)

    s, t = k * 83492791, (k + 1) * 83492791
    p, q = j * 2654435761, (j + 1) * 2654435761
    a, b, c, d = line(p ^ s), line(q ^ s), line(p ^ t), line(q ^ t)
    return (1 - w) * (a + v*(b - a)) + w * (c + v*(d - c))


def sandstone(x, y, z):
    # Beds shear along a joint and thin into discontinuous seams. The chip
    # mask breaks their edges, exposing fresher material beneath desert rind.
    weather = noise(2.4*x + 7, 2.8*y, 2.4*z)
    grain = noise(27*x, 32*y, 27*z)
    fleck = noise(85*x, 98*y, 85*z)
    joint = noise(7*x + 13, 4*y, 7*z)
    bed = y + .17*x - .11*z + .065*weather + .014*joint + .007*grain
    layer = noise(1.7*x, 13*bed, 1.7*z + 8)
    lamina = noise(2.1*x - 3, 43*bed, 2.1*z)
    # Fine, interrupted seams lie between thicker pale lenses. An angular
    # chip mask breaks the lenses rather than running stripes around the rock.
    seam = max(0., .37 - abs(math.sin(61*bed + 1.3*layer))) / .37
    seam *= min(1., max(0., .70 + .90*joint + .60*lamina))
    chip = min(1., max(0., (joint + .23*grain + .26*lamina - .15)*5.8))
    lens = min(1., max(0., (layer + .16*lamina - .14)*5.2))
    rind = min(1., max(0., (weather + .22*layer - .21)*3.2))
    dust = max(0., min(1., (.18 - y + .35*weather)*1.3))
    value = 190 + 25*layer + 16*lamina + 18*grain + 12*fleck
    value += 30*chip + 20*lens - 25*rind - 53*seam + 14*dust
    # Sandstone grains, iron-rich beds and dust are material colour, not occlusion.
    iron = 10 + 16*rind - 5*chip + 5*layer
    return tuple(round(max(0, min(255, v))) for v in
                 (value + iron, value, value - .85*iron))


def bake(mesh, destination):
    """Interpolate surface positions from UV triangles and pad each chart for mips."""
    points, _, coords, faces = mesh
    atlas = [None] * (WIDTH * HEIGHT)
    for i, j, k in faces:
        (ax, ay), (bx, by), (cx, cy) = (
            (coords[p][0] * WIDTH, coords[p][1] * HEIGHT) for p in (i, j, k))
        dx, dy, ex, ey = bx-ax, by-ay, cx-ax, cy-ay
        determinant = dx*ey - dy*ex
        assert abs(determinant) > 1e-5, (i, j, k)
        p, q, r = points[i], points[j], points[k]
        q = tuple(b-a for a, b in zip(p, q))
        r = tuple(b-a for a, b in zip(p, r))
        for row in range(math.floor(min(ay, by, cy)), math.ceil(max(ay, by, cy))):
            y = row + .5 - ay
            for col in range(math.floor(min(ax, bx, cx)), math.ceil(max(ax, bx, cx))):
                x = col + .5 - ax
                u = (x*ey - y*ex) / determinant
                v = (y*dx - x*dy) / determinant
                if min(u, v, 1-u-v) >= 0:
                    atlas[row * WIDTH + col] = sandstone(
                        *(a + u*b + v*c for a, b, c in zip(p, q, r)))
    # Copy the nearest valid chart texels outward. Mips accessed by the two
    # close rocks stay away from unrelated texels in the unwritten gutter.
    frontier = [i for i, rgb in enumerate(atlas) if rgb is not None and
                any(0 <= j < len(atlas) and atlas[j] is None
                    for j in (i-1, i+1, i-WIDTH, i+WIDTH))]
    for _ in range(12):
        next_frontier = []
        for i in frontier:
            for j in (i-1, i+1, i-WIDTH, i+WIDTH):
                if 0 <= j < len(atlas) and atlas[j] is None:
                    atlas[j] = atlas[i]
                    next_frontier.append(j)
        frontier = next_frontier
    rows = bytearray()
    for y in range(HEIGHT):
        rows.append(0)
        for rgb in atlas[y * WIDTH:(y+1) * WIDTH]:
            rows.extend((192, 181, 170) if rgb is None else rgb)
    destination.write_bytes(generate.png(WIDTH, HEIGHT, 2, rows, up=True))
