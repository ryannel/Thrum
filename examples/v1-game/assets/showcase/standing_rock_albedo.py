"""Unwrap and bake the close sandstone row in object space, without baked light."""

import math
import zlib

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
                      if generate.dot(directions[face], directions[i]) >= .70)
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


def sandstone_sampler(source):
    """Project a de-lit sandstone diffuse image around the beds at two repeats."""
    size = 512
    pixels = zlib.decompress(source.read_bytes())
    assert len(pixels) == size * size * 3

    def sandstone(x, y, z):
        angle = math.atan2(z + .11*max(0., y), x + .13*y)
        u = .26 + angle / math.pi + .028*math.sin(4*y)
        bed = y + .17*x - .10*z
        v = .66 - .29*bed + .026*math.sin(2*angle)
        # Fill the little top island with a planar sample that fades into
        # the cylindrical projection at the crown rather than pinching.
        radial = math.hypot(x + .24, z + .18)
        crown = max(0., 1-radial/.34) * min(1., max(0., (y-1.42)*10))
        colour = sample(u,v) if not crown else tuple(
            round((1-crown)*a + crown*b) for a,b in zip(sample(u,v),sample(.63 + .62*x,.24 + .62*z)))
        # Broken pale mineral beds and darker iron-rich layers on the raked
        # face. Interrupt the bands at the joints and leave the photo grain
        # in both materials. These are colour changes, not baked light.
        shoulder = max(0., math.cos(angle-.56))**3
        across = y - .12*x + .07*z + .036*math.sin(15*z)
        vein = max(
            max(0., 1-abs(across-centre-.045*math.sin(7*z+phase))/width)
            * (.5+.5*math.sin(4*z+phase)**2)
            for centre, phase, width in ((.28, 1.2, .07), (.63, .3, .11), (.97, 2.4, .09), (1.29, 2.8, .055))
        )
        # Put the contrast in the mineral breaks, so the blue cast of
        # skylight does not flatten the bedding into a single dark colour.
        joint = max(0., 1-abs(across-(.76+.06*math.sin(5*z)))/.05)
        colour = tuple(min(255, a + shoulder * (b-34*joint))
                       for a, b in zip(colour, (16, 8, 0)))
        return tuple(round(a+(b-a)*shoulder*vein*.89) for a,b in zip(colour,(255,239,210)))

    def sample(u, v):
        ix, iy = u*size, v*size
        x, y = math.floor(ix), math.floor(iy)
        fx, fy = ix-x, iy-y
        values = [3*((b % size)*size+(a % size)) for b in (y,y+1) for a in (x,x+1)]
        levels = [sum(pixels[i+c]*w for i,w in zip(
            values, ((1-fx)*(1-fy), fx*(1-fy), (1-fx)*fy, fx*fy))) for c in range(3)]
        # Regrade the scan for a shaded face occupying only a few dozen pixels
        # on departure. Keep broad mineral contrast and narrow dark joints.
        luminance = .21*levels[0]+.72*levels[1]+.07*levels[2]
        contrast = 180 + 71*math.tanh((luminance - 111) / 26)
        return tuple(round(max(0,min(255,contrast+.39*(c-luminance)))) for c in levels)

    return sandstone


def bake(mesh, source, destination):
    """Interpolate surface positions from UV triangles and pad each chart for mips."""
    points, _, coords, faces = mesh
    atlas = [None] * (WIDTH * HEIGHT)
    sandstone = sandstone_sampler(source)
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
