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
                shade = .075*random_tone+.18*frac+.085*math.sin(angle)+.50*age+.29*exposed
            pieces.append(Needle((at, add(middle, side), end), art_normal, shade))
            pieces.append(Needle((at, end, sub(middle, side)), art_normal, shade))
        if retain_cutout:
            groups.append((a, b, tuple(pieces[first:])))

    def rachis(t):
        if volume is not None:
            # Alternate the attitude of the terminal extensions so the
            # same angle is not stamped around the leader at each height.
            end = (-.106, .076, -.042, .16)[variant]
            return t, (variant-1.5)*.084*t*t, -.07*t+end*t*t
        return t, (variant-1.5)*.043*t*t, -.12*t+.19*t*t

    if volume is not None:
        # A complete spruce bough. The staggered clusters grow around a
        # single woody axis, rather than overlaying scaled copies of a fan.
        # Each cluster contains three separate curved shoots. Offset their
        # attachments, droop, and terminal points, not just their card roll.
        for i, (t, direction, spread, drop) in enumerate(volume):
            t += .03*math.sin(3.2*i+1.6*variant)
            root = rachis(t)
            sign = direction * (1 if variant % 2 == 0 else -1)
            lead = .16 + .14 * (1-t)
            spread *= (.83+.22*math.sin(1.7*i+2.6*variant))
            droop = drop + .102*math.sin(1.9*i+1.7*variant)
            centre = add(root, (lead, sign*spread, droop))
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
                    age = .49 + .34*at + .15*max(-1., min(1., 5*terminal[2]))
                    shoot(join, terminal, 15, .043, at+side+fork, age, True)
        for k in range(7):
            a, b = rachis(.10+.126*k), rachis(.10+.126*(k+1))
            shoot(a, b, 21, .057, k*.82, .22+.091*k, True)
            for sign in (-1, 1):
                terminal = add(a, (.08, sign*(.14-.012*k), .082-.011*k))
                shoot(a, terminal, 18, .049, k-sign, .48+.047*k, True)
        # Bake shelter at bough scale, before projecting into tiny tiles. An
        # interior shoot can be dense in three dimensions even when seen
        # through a sparse projection of just that shoot. Nearby shoots above
        # this one reduce its sky access. Use several points per shoot so a
        # single neighbour crossing it doesn't blacken the full interval.
        tips = np.asarray([(a, b) for a, b, _ in groups])
        a, b = tips.transpose(1, 0, 2)
        positions = a[:, None, :] + np.asarray([.25, .55, .85])[None, :, None]*(b-a)[:, None, :]
        updated = []
        index = np.arange(len(groups))
        for i, (origin, tip, brush) in enumerate(groups):
            delta = positions[:, :, None, :] - positions[i][None, None, :, :]
            x, side, up = delta.transpose(3, 0, 1, 2)
            footprint = 1-(x*x+side*side)/.17**2
            sky = np.clip(footprint, 0, 1)*np.clip(up/.06, 0, 1)*np.clip(1-up/.39, 0, 1)
            density = sky[index != i].sum(axis=(0, 1)).mean()
            axial = .5*(origin[0]+tip[0])
            # Keep the older body behind a coherent lighter terminal fringe.
            # It should read as overlapping sources of depth at arm's length,
            # not as independent needle-sized dark flecks.
            young_edge = max(0., min(1., (axial-.58)/.38))
            shade = .067+.25*young_edge-.28*(1-math.exp(-.27*density))
            updated.append((origin, tip, tuple(Needle(n.corners, n.normal, n.shade + shade)
                                              for n in brush)))
        return [leaf for _, _, brush in updated for leaf in brush], updated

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


def mini_packets(templates, palette, weights, close):
    """Derive two tightly cropped needle layers from each local 3D shoot group.

    Retaining the supporting shoot's axis, depth and roll avoids a whole
    bough flattening as an observer walks past. Each tile has its own padded
    projected bounds, which are also used to bake its axial wind weights.
    """
    tile = 44 if close else 64
    extent = 2048 if close else 1024
    columns = extent//tile
    assert 2*sum(len(groups) + int(close) for _, groups in templates) <= columns*columns
    atlas = np.zeros((extent, extent, 4), dtype=np.uint8)
    mask = atlas.copy()
    cards = [[] for _ in templates]
    mantles = [[] for _ in templates]
    index = 0

    def store(pixels, surface, variant):
        nonlocal index
        left, top = tile*(index%columns), tile*(index//columns)
        index += 1
        atlas[top:top+tile, left:left+tile] = pixels
        for y in range(tile):
            for x in range(tile):
                axial = surface(x+.5, y+.5)[0]
                mask[top+y,left+x] = (*(round(v*255) for v in weights(variant, axial)), 0, 255)
        return left, top

    def quad(surface, left, top, corners):
        return tuple((surface(x,y), ((left+x+.5)/extent, (top+y+.5)/extent))
                     for x,y in corners)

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
                pixels, lo, hi = bake_view(local_pieces, palette, theta, tile, 5, volume=close)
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

                left, top = store(pixels, surface, variant)
                yy, xx = np.where(pixels[:, :, 3] != 0)
                a, b = max(0, int(xx.min())-3), min(tile-1, int(xx.max())+3)
                low, high = max(0, int(yy.min())-3), min(tile-1, int(yy.max())+3)
                corners = [(a,high), (b,high), (b,low), (a,low)]
                cards[variant].append(quad(surface, left, top, corners))

        if close:
            # The old part of a heavy bough has a coherent rounded belly.
            # Give its dense interior a curved cutout surface in addition to
            # the fine spray. Source it from the very same needles, clipping
            # to the inner shoots so this cannot flatten the airy perimeter.
            inside = [Needle(n.corners, n.normal, n.shade) for a, b, group in groups
                      if .21 < b[0] < .73 and b[2] < .015
                      for n in group]
            for theta, lower in ((math.pi/2, True), (-math.pi/2, False)):
                tone = -.18 if lower else .06
                surface_pieces = [Needle(n.corners, n.normal, n.shade+tone) for n in inside]
                pixels, lo, hi = bake_view(surface_pieces, palette, theta, tile, 5, volume=True)
                axial_min = min(p[0] for n in inside for p in n.corners)
                axial_max = max(p[0] for n in inside for p in n.corners)

                def surface(x, y):
                    axial = float(lo[0]+(hi[0]-lo[0])*x/tile)
                    across = float(hi[1]-(hi[1]-lo[1])*y/tile)
                    t = (axial-axial_min)/(axial_max-axial_min)
                    dome = math.sqrt(max(0., 1.-(2*t-1.)**2-(across/.31)**2))
                    rim = -.052
                    return axial, across if lower else -across, rim+(-.17 if lower else .061)*dome

                left, top = store(pixels, surface, variant)
                cuts = tuple(round((tile-1)*i/6) for i in range(7))
                for y0, y1 in zip(cuts, cuts[1:]):
                    for x0, x1 in zip(cuts, cuts[1:]):
                        if pixels[y0:y1+1,x0:x1+1,3].any():
                            corners = [(x0,y1), (x1,y1), (x1,y0), (x0,y0)]
                            mantles[variant].append(quad(surface, left, top, corners))
    return atlas, mask, cards, mantles


def paint(folder, name, master):
    wood, full, cutout = Mesh(), Mesh(), Mesh()
    palette = master['palette']
    hanging = .96 if name == 'close-spruce' else .43
    volume = master.get('bough_clusters')
    templates = [needles(master['seed'], hanging, i, volume) for i in range(COLS)]
    textures = folder/'textures'

    def weights(variant, s):
        # The same authored 16-step pair is stored by both representations. The
        # tender extension at the end of the bough shares its tip's weight.
        phase = min(1., max(0., s/.86))
        return (round(15*(.36+.42*phase))/15,
                round(15*(.42, .62, .76, .9)[variant]*(.24+.76*phase))/15)

    rgba, wind, shoot_cards, mantles = mini_packets(templates, palette, weights, name == 'close-spruce')
    png(textures/f'{name}-cutout.cutout.png', rgba)
    png(textures/f'{name}-cutout-wind.linear.png', wind)
    rgb, weights_lut = lut(palette)
    png(textures/f'{name}-geometry.png', rgb)
    png(textures/f'{name}-geometry-wind.linear.png', weights_lut)

    height = master['height']
    lx, lz = master['lean']
    rng = random.Random(master['seed'])
    heavy_boughs = {tuple(bough) for bough in master.get('heavy_boughs', ())}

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

    def emit_packet(branch, variant, prominent):
        template, _ = templates[variant]
        for piece in template:
            points = [branch(*p) for p in piece.corners]
            nx, nw, ny = piece.normal
            n = unit(add(add(scale(heading, nx), side, nw), UP, ny))
            full.tri(points, [slot(*weights(variant, p[0]), piece.shade+.17*ny)
                              for p in piece.corners], [n]*3)

        for card in shoot_cards[variant]+(mantles[variant] if prominent else []):
            for tri in ((0, 1, 2), (0, 2, 3)):
                p = [branch(*card[k][0]) for k in tri]
                uv = [card[k][1] for k in tri]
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
            prominent = (tier, j) in heavy_boughs

            def branch(s, w, v):
                if name == 'close-spruce':
                    # Throw older boughs out from the trunk, then let the
                    # terminal tips and hanging shoots decide their outline.
                    y = reach*(pitch*.54*s-arch*math.sin(math.pi*s)*.26+v*breadth)
                    if prominent:
                        body = math.sin(math.pi*max(0., min(1., s)))**1.5
                        # The underside drops and expands around the
                        # supporting axis. The distal sprouts remain fine.
                        y += reach*body*(.71*min(0., v)-.035)
                        w *= 1+.17*body
                else:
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
            emit_packet(principal, variant, prominent)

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
