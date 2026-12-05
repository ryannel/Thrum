"""Bake the editable walking crowns, using Blender's bundled Python and NumPy.

blender --background --factory-startup --threads 1 --python-exit-code 1 \
    --python bake.py -- /absolute/path/to/clean/staging
"""
from dataclasses import dataclass
import argparse
import json
import math
from pathlib import Path
import random
import struct
import sys
import zlib

import numpy as np

HERE = Path(__file__).resolve().parent
TILE = 256
COLS = 4
ROWS = 2
PADDING = 8
UP = (0., 1., 0.)


def add(a, b, t=1.):
    return tuple(x+t*y for x, y in zip(a, b))


def sub(a, b):
    return add(a, b, -1.)


def scale(a, s):
    return tuple(x*s for x in a)


def cross(a, b):
    return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])


def unit(a):
    return scale(a, 1/math.hypot(*a))


def dot(a, b):
    return sum(x*y for x, y in zip(a, b))


def write_json(path, value):
    path.write_text(json.dumps(value, separators=(',', ':'), allow_nan=False)+'\n')


def png(path, rgba):
    def chunk(tag, data):
        return struct.pack('>I', len(data))+tag+data+struct.pack('>I', zlib.crc32(tag+data))

    h, w, channels = rgba.shape
    assert channels == 4 and rgba.dtype == np.uint8
    raw = b''.join(b'\x00'+row.tobytes() for row in rgba)
    path.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
                     +chunk(b'IDAT', zlib.compress(raw, 9))+chunk(b'IEND', b''))


class Mesh:
    def __init__(self):
        self.rows = []
        self.lookup = {}
        self.indices = []

    def tri(self, points, uv, normals):
        for p, n, t in zip(points, normals, uv):
            key = tuple(round(v, 7) for v in (*p, *n, *t))
            if key not in self.lookup:
                self.lookup[key] = len(self.rows)
                self.rows.append(key)
            self.indices.append(self.lookup[key])

    def write(self, folder, name):
        rows = np.array(self.rows, dtype='<f4')
        data = [rows[:, :3].tobytes(), rows[:, 3:6].tobytes(), rows[:, 6:].tobytes(),
                np.array(self.indices, dtype='<u4').tobytes()]
        accessors = [
            {'bufferView': i, 'componentType': 5125 if i == 3 else 5126,
             'count': len(self.indices) if i == 3 else len(rows), 'type': kind}
            for i, kind in enumerate(('VEC3', 'VEC3', 'VEC2', 'SCALAR'))]
        accessors[0].update(min=rows[:, :3].min(axis=0).tolist(), max=rows[:, :3].max(axis=0).tolist())
        write_json(folder/f'{name}.gltf', {
            'asset': {'version': '2.0', 'generator': 'Thrum forest crown authoring'},
            'buffers': [{'uri': f'{name}.bin', 'byteLength': sum(map(len, data))}],
            'bufferViews': [{'buffer': 0, 'byteOffset': sum(map(len, data[:i])), 'byteLength': len(blob)}
                            for i, blob in enumerate(data)],
            'accessors': accessors,
            'meshes': [{'primitives': [{'attributes': {'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2},
                                        'indices': 3}]}],
            'nodes': [{'mesh': 0}], 'scenes': [{'nodes': [0]}], 'scene': 0,
        })
        (folder/f'{name}.bin').write_bytes(b''.join(data))
        return len(self.indices)//3


@dataclass
class Needle:
    corners: tuple
    normal: tuple
    shade: float


def needles(seed, hanging, variant, volume=None):
    """Make a bough component in axial/side/vertical coordinates.

    Axial and secondary shoots carry 3D needles with changing pitch, radial phase, age and value.
    The main shoot curves through the volume, and the older curtains hang below fresh extension.
    """
    rng = random.Random(seed+variant*973)
    pieces = []
    groups = []

    def shoot(a, b, pairs, size, phase, age, retain_cutout=False):
        first = len(pieces)
        forward = unit(sub(b, a))
        across = unit(cross(forward, (0., 0., 1.)))
        normal = cross(forward, across)
        for k in range(pairs):
            frac = (k+.2)/pairs
            at = add(a, sub(b, a), frac)
            angle = phase+k*2.399963+rng.uniform(-.17, .17)
            radial = add(scale(across, math.cos(angle)), normal, math.sin(angle))
            # Individual needles are short, thickest near the foot, and turn
            # with their growing shoot. The spray outline comes from the
            # smaller branchlets, not from making individual needles oversized.
            reach = size*(.72+.28*math.sin(math.pi*frac))*rng.uniform(.68, 1.17)
            end = add(add(at, radial, reach), forward, reach*.46)
            width = reach*rng.uniform(.10, .145)
            side = scale(unit(cross(radial, forward)), width)
            middle = add(at, sub(end, at), .42)
            art_normal = unit(add(radial, (0., 0., 1.), .32))
            random_tone = rng.random()
            if volume is None:
                shade = .34*random_tone+.18*frac+.15*int(math.sin(angle) > 0)+.27*age
            else:
                # The age and exposure of a whole offshoot are much more
                # visible at walking distance than noise on single needles.
                exposed = min(1., max(0., .54+2.7*at[2]))
                shade = .10*random_tone+.13*frac+.10*math.sin(angle)+.48*age+.23*exposed
            pieces.append(Needle((at, add(middle, side), end), art_normal, shade))
            pieces.append(Needle((at, end, sub(middle, side)), art_normal, shade))
        if retain_cutout:
            groups.append((a, b, tuple(pieces[first:])))

    def rachis(t):
        return t, (variant-1.5)*.043*t*t, -.12*t+.19*t*t

    if volume is not None:
        # A complete spruce bough. The staggered clusters grow around a
        # single woody axis, rather than overlaying scaled copies of a fan.
        # Each cluster contains three separate curved shoots. Offset their
        # attachments, droop, and terminal points, not just their card roll.
        for i, (t, direction, spread, drop) in enumerate(volume):
            root = rachis(t)
            sign = direction * (1 if variant % 2 == 0 else -1)
            lead = .16 + .14 * (1-t)
            centre = add(root, (lead, sign*spread, drop))
            for fork in range(3):
                a = rachis(t+.026*(fork-1))
                b = add(centre, (.085*(fork-1), sign*.052*(1-fork), .114*(fork-1)))
                b = add(b, tuple(rng.uniform(-.041, .041) for _ in range(3)))
                bend = add(add(a, sub(b, a), .44), (0., sign*.028, .062))
                shoot(a, bend, 21, .051, i+fork, .27, True)
                shoot(bend, b, 24, .047, i-fork, .68, True)
                for j, at in enumerate((.21, .46, .71, .91)):
                    join = add(bend, sub(b, bend), at)
                    side = (-1)**(j+fork+i)
                    terminal = add(join, (.079, side*(.093-.033*at),
                                         .061*math.cos(j+fork+side)-.035))
                    shoot(join, terminal, 15, .043, at+side+fork, .83, True)
        for k in range(7):
            a, b = rachis(.10+.126*k), rachis(.10+.126*(k+1))
            shoot(a, b, 21, .057, k*.82, .22+.091*k, True)
            for sign in (-1, 1):
                terminal = add(a, (.08, sign*(.14-.012*k), .082-.011*k))
                shoot(a, terminal, 18, .049, k-sign, .48+.047*k, True)
        return pieces, groups

    for j in range(13):
        t = .078+j*.069
        origin = rachis(t)
        for sign in (-1, 1):
            # Leave broad breaks between groups of short, crowded shoots.
            if (j*3+variant*2+sign) % 17 < 3:
                continue
            length = (.155+.255*math.sin(math.pi*t))*rng.uniform(.65, 1.21)
            lead = rng.uniform(.088, .174)*(1-.29*t)
            droop = hanging*length*rng.uniform(.46, 1.06)
            start_index = len(pieces)
            tip = add(origin, (lead, sign*length, -droop + .047*t))
            elbow = add(origin, sub(tip, origin), .48)
            shoot(origin, elbow, 16, .076, .4*j, .42)
            shoot(elbow, tip, 20, .068, .8*j, .84)
            for k, s in enumerate((.27, .48, .65, .81)):
                start = add(origin, sub(tip, origin), s)
                tiplet = add(start, (.074-.032*s, sign*.044, -droop*.23+.012*k))
                shoot(start, tiplet, 12, .056, t+k, .88-.39*s)
            groups.append((origin, tip, tuple(pieces[start_index:])))
    start_index = len(pieces)
    for k in range(6):
        shoot(rachis(.075+k*.148), rachis(.075+(k+1)*.148), 16, .071, .51*k, .16*k)
    groups.append((rachis(.075), rachis(.97), tuple(pieces[start_index:])))
    return pieces, groups


def shade_rgb(palette, shade):
    t = min(1., max(0., shade))
    return np.array([round(a+(b-a)*t) for a, b in zip(*palette)], dtype=np.uint8)


def bake_view(pieces, palette, angle, tile=TILE, padding=PADDING, volume=False):
    """Project the 3D component to one tile, z-testing unlit colour and occlusion.

    The two tilted projections carry different sides of each 3D curtain.
    RGB outside coverage is filled with the same middle value, never transparent black.
    """
    sin, cos = math.sin(angle), math.cos(angle)
    source = np.array([item.corners for item in pieces])
    s, side, up = (source[:, :, n] for n in range(3))
    # Two card faces straddle the downturned bough. A horizontal lower sheet
    # reads as a flat shelf against the sky from the walking-height camera.
    positions = np.stack((s, side*sin+up*cos, side*cos-up*sin), axis=2)
    lo = positions[:, :, :2].min(axis=(0, 1))
    hi = positions[:, :, :2].max(axis=(0, 1))
    ext = (hi-lo)*tile/(tile-2*padding)
    lo -= ext*padding/tile
    hi = lo+ext
    # Negative local up maps downward in a top-left texture.
    raster = (positions[:, :, :2]-[lo[0], hi[1]]) * [tile/ext[0], -tile/ext[1]]
    pixels = np.zeros((tile, tile, 4), dtype=np.uint8)
    pixels[:, :, :3] = shade_rgb(palette, .46)
    depth = np.full((tile, tile), -np.inf)
    thickness = np.zeros((tile, tile), dtype=np.uint16)
    for points, z, piece in zip(raster, positions[:, :, 2], pieces):
        (xa, ya), (xb, yb), (xc, yc) = points
        x0, y0 = np.floor(points.min(axis=0)).astype(int)
        x1, y1 = np.ceil(points.max(axis=0)).astype(int)
        yy, xx = np.ogrid[y0:y1, x0:x1]
        d = (yb-yc)*(xa-xc)+(xc-xb)*(ya-yc)
        if abs(d) < .001:
            continue
        a = ((yb-yc)*(xx+.5-xc)+(xc-xb)*(yy+.5-yc))/d
        b = ((yc-ya)*(xx+.5-xc)+(xa-xc)*(yy+.5-yc))/d
        c = 1-a-b
        front = a*z[0]+b*z[1]+c*z[2]
        window = depth[y0:y1, x0:x1]
        hits = (a >= 0) & (b >= 0) & (c >= 0)
        thickness[y0:y1, x0:x1] += hits
        keep = hits & (front > window)
        window[keep] = front[keep]
        value = piece.shade + (.16 if angle > 0 else -.015) + .20*piece.normal[2]
        pixels[y0:y1, x0:x1][keep] = (*shade_rgb(palette, value), 255)
    # Hold a cooler interior and warmer exposed needles on the same shoot.
    # This low-frequency occlusion survives filtering after individual needles
    # become subpixel. The renderer still supplies directional light.
    covered = pixels[:, :, 3] != 0
    accumulation = thickness.astype(np.float32)
    for dx, dy in ((2,0),(-2,0),(0,2),(0,-2),(3,3),(-3,-3)):
        accumulation += np.roll(thickness, (dy,dx), axis=(0,1))
    normalized = np.clip(accumulation/19, 0, 1)
    if volume:
        # A broader thickness estimate lets the dense body retain shade under
        # coarse mip filtering, with exposed needles outlining the lobes.
        for dx, dy in ((4, 0), (-4, 0), (0, 4), (0, -4)):
            accumulation += np.roll(thickness, (dy, dx), axis=(0, 1))
        occlusion = np.clip(accumulation/72, 0, 1)
        tint = np.stack((1.21-.31*occlusion, 1.17-.26*occlusion, 1.03-.15*occlusion), axis=2)
    else:
        tint = np.stack((1.08-.23*normalized, 1.06-.18*normalized, 1.01-.10*normalized), axis=2)
    pixels[covered, :3] = np.rint(pixels[covered, :3]*tint[covered]).astype(np.uint8)
    # When subpixel needles in a cluster lie half a texel apart, a binary
    # cutout can break the shoot into beads. Raster a conservative one-texel
    # support from its nearest 3D blade. Preserve the larger authored openings.
    covered = pixels[:, :, 3] != 0
    source = pixels.copy()
    for dy, dx in ((0,1),(1,0),(0,-1),(-1,0),(1,1),(1,-1),(-1,1),(-1,-1)):
        shifted = np.roll(source, (dy,dx), axis=(0,1))
        fill = (~covered) & (shifted[:, :, 3] == 255)
        pixels[fill] = shifted[fill]
        pixels[fill, :3] = np.rint(.93*pixels[fill, :3]).astype(np.uint8)
        covered[fill] = True
    return pixels, lo, hi


def lut(palette, bark=False):
    """Make a colour and paired linear wind texture with padded 16 x 16 weight slots."""
    y, x = np.indices((256, 256))
    image = np.zeros((256, 256, 4), dtype=np.uint8)
    mask = image.copy()
    mask[:, :, 0] = (x//16)*17
    mask[:, :, 1] = (y//16)*17
    mask[:, :, 3] = 255
    for i in range(16):
        for j in range(16):
            if bark:
                # Fine vertical bark plates with fissures and a subtle warmer cambium rim.
                u, v = x[:16, :16], y[:16, :16]
                plates = .68+.21*np.sin(u*1.41+np.sin(v*.34))**2 + .29*np.cos(u*.57+v*.08)**4
                image[j*16:j*16+16, i*16:i*16+16, :3] = plates[:, :, None]*[115, 93, 73]
            else:
                for t in range(16):
                    image[j*16:j*16+16, i*16+t, :3] = shade_rgb(palette, t/15)
    image[:, :, 3] = 255
    return image, mask


def slot(stem, tip, shade=.5, grain=.5):
    return ((round(15*stem)+(.18+.64*min(1., max(0., shade))))/16,
            (round(15*tip)+(.18+.64*grain))/16)

def bark_atlas():
    """Give the trunk continuous bark UVs and reserve the right half for small branches."""
    rgb, weights = lut(((0, 0, 0), (0, 0, 0)), bark=True)
    y, x = np.indices((256, 256), dtype=np.float64)
    v = y/255
    phase = x*math.tau/255
    u = x*19/255+.28*np.sin(3*phase+41*v)+.14*np.sin(7*phase-89*v)
    z = v*31+.16*np.sin(5*phase+103*v)
    rng = np.random.default_rng(42)
    centres = rng.uniform(.17, .83, (34, 19, 3))
    bx, bz = np.floor(u).astype(int), np.floor(z).astype(int)
    first = np.full(u.shape, np.inf)
    second = first.copy()
    pigment = np.zeros(u.shape)
    for dz in (-1, 0, 1):
        for dx in (-1, 0, 1):
            cx, cz = bx+dx, bz+dz
            ox, oz, stain = centres[cz % 34, cx % 19].transpose(2, 0, 1)
            distance = (u-cx-ox)**2+1.23*(z-cz-oz)**2
            closer = distance < first
            second = np.where(closer, first, np.minimum(distance, second))
            first = np.minimum(distance, first)
            pigment = np.where(closer, stain, pigment)
    crack = np.clip(8*(second-first), 0., 1.)
    grain = .18 * (rng.random(u.shape)-.5)
    grey = .40+.38*crack+.29*pigment+.08*np.sin(13*phase+v*39)+grain
    rgb[:, :, :3] = np.asarray([133, 110, 93])*grey[:, :, None]
    weights[:, :, 0] = np.rint(15*.88*np.clip((v-.035)/.93, 0., 1.)**1.3).astype(np.uint8)*17
    weights[:, :, 1] = 0
    branch_rgb, branch_weights = lut(((0, 0, 0), (0, 0, 0)), bark=True)
    return np.concatenate((rgb, branch_rgb), axis=1), np.concatenate((weights, branch_weights), axis=1)



def tube(mesh, path, radii, weights, sides, trunk_height=None):
    rings = []
    for i, (p, r, (wr, wg)) in enumerate(zip(path, radii, weights)):
        forward = unit(sub(path[min(i+1, len(path)-1)], path[max(0, i-1)]))
        u = unit(cross(forward, (1., 0., 0.) if abs(forward[0]) < .8 else UP))
        v = cross(forward, u)
        ring = []
        for j in range(sides):
            a = math.tau*j/sides
            n = add(scale(u, math.cos(a)), v, math.sin(a))
            rim = add(p, n, r*(1+.08*math.cos(7*a+.28*p[1])))
            if p[1] == 0. or rim[1] < 0.:
                rim = (rim[0], 0., rim[2])
            if trunk_height is None:
                tex_u, tex_v = slot(wr, wg, j/sides, .5+.36*math.sin(p[1]*2.37))
                uv = .5+.5*tex_u, tex_v
            else:
                uv = (.002+.496*j/sides, .032+.935*p[1]/trunk_height)
            ring.append((rim, n, uv))
        rings.append(ring)
    for lower, upper in zip(rings, rings[1:]):
        for j in range(sides):
            k = (j+1) % sides
            lower_k, upper_k = lower[k], upper[k]
            if trunk_height is not None and k == 0:
                lower_k, upper_k = [(p, n, (.498, uv[1])) for p, n, uv in (lower_k, upper_k)]
            for tri in ((lower[j], lower_k, upper[j]), (upper[j], lower_k, upper_k)):
                p, n, uv = zip(*tri)
                mesh.tri(p, uv, n)


def mini_packets(templates, palette, weights):
    """Derive two tightly cropped needle layers from each local 3D shoot group.

    Retaining the supporting shoot's axis, depth and roll avoids a whole
    bough flattening as an observer walks past. Each tile has its own padded
    projected bounds, which are also used to bake its axial wind weights.
    """
    tile = 48
    extent = 2048
    columns = extent//tile
    assert 2*sum(len(groups) for _, groups in templates) <= columns*columns
    atlas = np.zeros((extent, extent, 4), dtype=np.uint8)
    mask = atlas.copy()
    cards = [[] for _ in templates]
    index = 0
    for variant, (_, groups) in enumerate(templates):
        for j, (origin, tip, pieces) in enumerate(groups):
            u = unit(sub(tip, origin))
            v = unit(cross((0., 0., 1.), u))
            w = unit(cross(u, v))

            def local(p):
                relative = sub(p, origin)
                return (dot(relative, u), dot(relative, v), dot(relative, w))

            local_pieces = [Needle(tuple(local(p) for p in leaf.corners),
                                   tuple(dot(leaf.normal, axis) for axis in (u, v, w)), leaf.shade)
                            for leaf in pieces]
            signed_roll = (.15+.05*(j%5))*(-1 if j%2 else 1)
            for theta in (math.radians(42)+signed_roll, math.radians(-38)+signed_roll):
                pixels, lo, hi = bake_view(local_pieces, palette, theta, tile, 5, volume=True)
                left, top = tile*(index%columns), tile*(index//columns)
                index += 1
                atlas[top:top+tile, left:left+tile] = pixels
                sine, cosine = math.sin(theta), math.cos(theta)
                forward = add(scale(v, sine), w, cosine)
                depth = add(scale(v, cosine), w, -sine)
                centreline = np.median(np.asarray([p.corners for p in local_pieces]).reshape(-1, 3),
                                       axis=0)
                sway = dot(centreline, (0., cosine, -sine))

                def surface(x, y, p_origin=origin, p_axis=u, p_up=forward, p_depth=depth):
                    length = float(lo[0]+(hi[0]-lo[0])*x/tile)
                    q = float(hi[1]-(hi[1]-lo[1])*y/tile)
                    offset = sway-.25*abs(q)
                    return add(add(add(p_origin, p_axis, length), p_up, q), p_depth, offset)

                for y in range(tile):
                    for x in range(tile):
                        axial = surface(x+.5, y+.5)[0]
                        mask[top+y,left+x] = (*(round(v*255) for v in weights(variant, axial)), 0, 255)
                yy, xx = np.where(pixels[:, :, 3] != 0)
                a, b = max(0, int(xx.min())-3), min(tile-1, int(xx.max())+3)
                low, high = max(0, int(yy.min())-3), min(tile-1, int(yy.max())+3)
                corners = [(a,high), (b,high), (b,low), (a,low)]
                cards[variant].append(tuple((surface(x,y),
                                             ((left+x+.5)/extent, (top+y+.5)/extent))
                                            for x,y in corners))
    return atlas, mask, cards


def paint(folder, name, master):
    wood, full, cutout = Mesh(), Mesh(), Mesh()
    palette = master['palette']
    hanging = .96 if name == 'close-spruce' else .43
    volume = master.get('bough_clusters')
    templates = [needles(master['seed'], hanging, i, volume) for i in range(COLS)]
    rgba = np.zeros((TILE*ROWS, TILE*COLS, 4), dtype=np.uint8)
    wind = rgba.copy()
    views = {}
    textures = folder/'textures'
    angles = tuple(map(math.radians, (48., -53.) if name == 'close-spruce' else (57., -41.)))

    def weights(variant, s):
        # The same authored 16-step pair is stored by both representations. The
        # tender extension at the end of the bough shares its tip's weight.
        phase = min(1., max(0., s/.86))
        return (round(15*(.36+.42*phase))/15,
                round(15*(.42, .62, .76, .9)[variant]*(.24+.76*phase))/15)

    for v, (pieces, _) in enumerate(templates):
        for profile in range(ROWS) if name != 'close-spruce' else ():
            pixels, lo, hi = bake_view(pieces, palette, angles[profile])
            rgba[profile*TILE:(profile+1)*TILE, v*TILE:(v+1)*TILE] = pixels
            for x in range(TILE):
                s = lo[0]+(hi[0]-lo[0])*(x+.5)/TILE
                wind[profile*TILE:(profile+1)*TILE, v*TILE+x] = (
                    *(round(w*255) for w in weights(v, s)), 0, 255)
            views[v, profile] = (pixels, lo, hi)
    shoot_cards = None
    if name == 'close-spruce':
        rgba, wind, shoot_cards = mini_packets(templates, palette, weights)
    png(textures/f'{name}-cutout.cutout.png', rgba)
    png(textures/f'{name}-cutout-wind.linear.png', wind)
    rgb, weights_lut = lut(palette)
    png(textures/f'{name}-geometry.png', rgb)
    png(textures/f'{name}-geometry-wind.linear.png', weights_lut)

    height = master['height']
    lx, lz = master['lean']
    rng = random.Random(master['seed'])

    def stem(y):
        t = y/height
        return lx*t*t+.06*math.sin(y*1.15)*t, y, lz*t*t

    ys = [0., .12, .35]+[height*i/25 for i in range(1, 26)]
    tube(wood, [stem(y) for y in ys],
         [master['trunk_radius']*((1-y/height)**1.39+.015)+.07*math.exp(-y*10) for y in ys],
         [(.88*(y/height)**1.3, 0.) for y in ys], 19, trunk_height=height)
    for j in range(6):
        theta = math.tau*j/6+rng.uniform(-.31, .31)
        dx, dz = math.cos(theta), math.sin(theta)
        reach = rng.uniform(.34, .74)
        tube(wood, [(.12*dx, .22, .12*dz), (.57*reach*dx, .065, .57*reach*dz),
                    (reach*dx, 0., reach*dz)], [.105, .062, .008], [(0., 0.)]*3, 6)

    def emit_packet(branch, variant, steps):
        template, _ = templates[variant]
        for piece in template:
            points = [branch(*p) for p in piece.corners]
            nx, nw, ny = piece.normal
            n = unit(add(add(scale(heading, nx), side, nw), UP, ny))
            full.tri(points, [slot(*weights(variant, p[0]), piece.shade+.17*ny)
                              for p in piece.corners], [n]*3)

        if shoot_cards is not None:
            for card in shoot_cards[variant]:
                for tri in ((0, 1, 2), (0, 2, 3)):
                    p = [branch(*card[k][0]) for k in tri]
                    uv = [card[k][1] for k in tri]
                    n = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])))
                    cutout.tri(p, uv, [n]*3)
            return

        for profile in range(ROWS):
            pixels, lo, hi = views[variant, profile]
            # Split along the bough and tighten across it, adding enough support for filtered edges.
            for i in range(steps):
                x0, x1 = i*TILE//steps, (i+1)*TILE//steps
                support = np.where(pixels[:, x0:x1, 3] > 0)
                if not len(support[0]):
                    continue
                a = max(x0, x0+int(support[1].min())-4)
                b = min(x1, x0+int(support[1].max())+5)
                top = max(0, int(support[0].min())-5)
                bottom = min(TILE, int(support[0].max())+6)
                middle = (top+bottom)//2
                bands = ((top, middle), (middle, bottom)) if middle > top else ((top, bottom),)
                for low, high in bands:
                    contours = ((a, high), (b, high), (b, low), (a, low))
                    coords = []
                    for x, y in contours:
                        s = float((hi[0]-lo[0])*x/TILE+lo[0])
                        q = float(hi[1]-(hi[1]-lo[1])*y/TILE)
                        angle = angles[profile]
                        sin, cos = math.sin(angle), math.cos(angle)
                        t = y/TILE
                        camber = float((hi[1]-lo[1])*.27*math.sin(math.pi*t)
                                       *math.sin(math.pi*max(0., min(1., s))))
                        folded = camber-.21*abs(q)+.025*math.sin(2.7*s)
                        p = branch(s, q*sin+folded*cos, q*cos-folded*sin)
                        # Keep vertex wind loads away from integer texel boundaries after cooking.
                        uv = ((variant*TILE+x+.5)/(COLS*TILE),
                              (profile*TILE+y+.5)/(ROWS*TILE))
                        coords.append((p, uv))
                    for tri in ((0, 1, 2), (0, 2, 3)):
                        p, uv = zip(*(coords[k] for k in tri))
                        # Match the geometric normal on both faces. The smaller
                        # leaf orientation and occlusion are already in the bake.
                        n = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])))
                        cutout.tri(p, uv, [n]*3)


    landmarks = {}
    for tier, (height_at_trunk, length, pitch, breadth, angles) in enumerate(master['tiers']):
        for j, angle in enumerate(angles):
            base_height = height_at_trunk+rng.uniform(-.17, .17)
            azimuth = math.radians(angle+master['rotation']+rng.uniform(-7., 7.))
            reach = length*rng.uniform(.79, 1.19)
            root = stem(base_height)
            heading = (math.cos(azimuth), 0., math.sin(azimuth))
            broken_shoulder = name == 'close-spruce' and math.sin(azimuth) < -.46
            if broken_shoulder:
                # A natural gap left by shortened boughs on one side of the tree.
                reach *= (.60, .76, .68)[(tier+j)%3]
            side = (-heading[2], 0., heading[0])
            arch = (.28 if name == 'close-spruce' else .18)*rng.uniform(.66, 1.23)
            elbow = rng.uniform(-.14, .17)

            def branch(s, w, v):
                y = reach*(pitch*.38*s-arch*math.sin(math.pi*s)*.56+v*breadth)
                turn = reach*(w*breadth+elbow*s*s)
                return add(add(add(root, heading, reach*s), side, turn), UP, y)

            radius = .021+.028*reach
            ts = (0., .24, .56, .82, 1.)
            tube(wood, [branch(t, 0., 0.) for t in ts],
                 [radius*((1-t)**1.36+.037) for t in ts],
                 [(.55*(base_height/height)**1.2+.22*t, .55*t) for t in ts], 6)
            variant = (tier+3*j)%COLS
            principal = branch
            first_cutout_vertex = len(cutout.rows)
            emit_packet(principal, variant, 4)

            # Named contrasting tip landmarks. Use tail vertices from the same analytic branch.
            if tier == 0 and j < 2:
                template, _ = templates[variant]
                name_of_tip = ('lower-bough-tip', 'side-bough-tip')[j]
                p = max((corner for item in template for corner in item.corners), key=lambda p: p[0])
                tip_mesh_uv = slot(*weights(variant, p[0]), next(
                    item.shade+.17*item.normal[2] for item in template if p in item.corners))
                point = principal(*p)
                rg = [round(w*255) for w in weights(variant, p[0])]
                rows, cols, _ = wind.shape
                terminal = [row for row in cutout.rows[first_cutout_vertex:]
                            if wind[int(row[-1]*rows), int(row[-2]*cols), :2].tolist() == rg]
                cut_tip = min(terminal, key=lambda row: math.dist(point, row[:3]))
                landmarks[name_of_tip] = {
                    'geometry': {'point': point, 'uv': tip_mesh_uv, 'rg': rg},
                    'cutout': {'point': cut_tip[:3], 'uv': cut_tip[-2:], 'rg': rg},
                }

    root_row = wood.rows[0]
    landmarks['root'] = {'wood': {'point': root_row[:3], 'uv': root_row[-2:], 'rg': [0, 0]}}
    return {
        'height_m': height,
        'pivot_m': [0, 0, 0],
        'mesh_triangles': {part: mesh.write(folder/'meshes', f'{name}-{part}')
                           for part, mesh in [('wood', wood), ('geometry', full), ('cutout', cutout)]},
        'landmarks': landmarks,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    folder = parser.parse_args(sys.argv[sys.argv.index('--')+1:]).output
    # A fresh destination makes accidental mixing with an accepted pin impossible.
    folder.mkdir()
    (folder/'meshes').mkdir()
    (folder/'textures').mkdir()
    rgb, mask = bark_atlas()
    png(folder/'textures'/'crown-bark.png', rgb)
    png(folder/'textures'/'crown-wood-wind.linear.png', mask)
    result = {name: paint(folder, name, master)
              for name, master in json.loads((HERE/'crowns.json').read_text()).items()}
    write_json(folder/'crown-landmarks.json', result)
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
