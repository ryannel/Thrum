#!/usr/bin/env python3
"""Generate the self-authored WP1 conifer, paired wind masks and proving ground.

Run with Python 3 (standard library only). Two crown representations share the
same authored woody scaffold and the same spray outlines. All lengths are metres.
"""
from pathlib import Path
import json
import math as m
import random
import struct
import zlib

ROOT = Path(__file__).parent
rng = random.Random(864100)
SIZE = 1024
TILE = 128
TAU = m.tau


def mix(a, b, t):
    return a + (b-a)*t


def add(a, b, t=1):
    return tuple(x+t*y for x, y in zip(a, b))


def sub(a, b):
    return add(a, b, -1)


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return y*w-z*v, z*u-x*w, x*v-y*u


def unit(a):
    f = m.hypot(*a)
    return tuple(x/f for x in a)


def rgba_file(name, width, height, rows):
    def chunk(key, data):
        return struct.pack('>I', len(data)) + key + data + struct.pack('>I', zlib.crc32(key+data))
    texture = ROOT / 'textures' / f'{name}.png'
    texture.parent.mkdir(exist_ok=True)
    pixels = b''.join(b'\x00' + bytes(row) for row in rows)
    texture.write_bytes(b'\x89PNG\r\n\x1a\n'
                        + chunk(b'IHDR', struct.pack('>2I5B', width, height, 8, 6, 0, 0, 0))
                        + chunk(b'IDAT', zlib.compress(pixels, 9)) + chunk(b'IEND', b''))


class Mesh:
    def __init__(self):
        self.rows = []
        self.table = {}
        self.indices = []

    def tri(self, points, uv, normals=None):
        if normals is None:
            n = cross(sub(points[1], points[0]), sub(points[2], points[0]))
            if m.hypot(*n) < 1e-10:
                return
            normals = [unit(n)] * 3
        for p, n, t in zip(points, normals, uv):
            row = tuple(round(v, 6) for v in (*p, *n, *t))
            idx = self.table.get(row)
            if idx is None:
                idx = self.table[row] = len(self.rows)
                self.rows.append(row)
            self.indices.append(idx)

    def write(self, name):
        folder = ROOT / 'meshes'
        folder.mkdir(exist_ok=True)
        layout = ((0, 3, 'VEC3'), (3, 6, 'VEC3'), (6, 8, 'VEC2'))
        data = [b''.join(struct.pack('<' + 'f'*(b-a), *row[a:b]) for row in self.rows)
                for a, b, _ in layout]
        data.append(struct.pack(f'<{len(self.indices)}I', *self.indices))
        model = {
            'asset': {'version': '2.0', 'generator': 'Thrum authored specimen'},
            'buffers': [{'byteLength': sum(map(len, data)), 'uri': f'{name}.bin'}],
            'bufferViews': [{'buffer': 0, 'byteOffset': sum(map(len, data[:i])), 'byteLength': len(blob)}
                            for i, blob in enumerate(data)],
            'accessors': [{'bufferView': i, 'componentType': 5126, 'count': len(self.rows), 'type': kind}
                          for i, (_, _, kind) in enumerate(layout)]
                         + [{'bufferView': 3, 'componentType': 5125, 'count': len(self.indices), 'type': 'SCALAR'}],
            'meshes': [{'primitives': [{'attributes': {'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2},
                                        'indices': 3}]}],
            'nodes': [{'mesh': 0}], 'scenes': [{'nodes': [0]}], 'scene': 0,
        }
        model['accessors'][0].update(min=[min(p[k] for p in self.rows) for k in range(3)],
                                     max=[max(p[k] for p in self.rows) for k in range(3)])
        (folder/f'{name}.gltf').write_text(json.dumps(model, separators=(',', ':')) + '\n')
        (folder/f'{name}.bin').write_bytes(b''.join(data))
        print(f'{name:17s} {len(self.indices)//3:7d} triangles')


def uv(weight, detail, shade=0.5, grain=0.5):
    """Opaque mask slots are uniform and padded. Vary shade within the slot."""
    x = round(min(max(weight, 0), 1)*7)
    y = round(min(max(detail, 0), 1)*7)
    return (x + .19 + .62*shade)/8, (y + .18 + .64*grain)/8


def tube(mesh, path, radii, weights, sides, ridged=False):
    rings = []
    for i, pt in enumerate(path):
        axis = unit(sub(path[min(i+1, len(path)-1)], path[max(i-1, 0)]))
        u = unit(cross(axis, (1, 0, 0) if abs(axis[0]) < .8 else (0, 0, 1)))
        v = cross(axis, u)
        ring = []
        for j in range(sides):
            a = j*TAU/sides
            n = add(tuple(x*m.cos(a) for x in u), v, m.sin(a))
            ridge = 1 + .15*m.sin(a*7+.25*pt[1]) + .07*m.sin(a*11-.8*pt[1]) if ridged else 1
            r = radii[i]*ridge
            shade = (.5+.4*m.cos(a*7+pt[1]*.55)) if ridged else .53
            ring.append((add(pt, n, r), n, uv(*weights[i], shade, .5+.5*m.sin(pt[1]*3.11+j*1.16))))
        rings.append(ring)
    for lower, upper in zip(rings, rings[1:]):
        for j in range(sides):
            k = (j+1) % sides
            for tri in ((lower[j], lower[k], upper[j]), (upper[j], lower[k], upper[k])):
                p, n, t = zip(*tri)
                mesh.tri(p, t, n)


def stem(y):
    f = max(0, y)/9.6
    return (0.62*f*f+0.12*m.sin(f*5)*f, y, -0.37*f*f+0.12*m.sin(f*7)*f)


def stem_weight(y):
    return min(1, max(0, y/9.6)**1.35)


def spear(a, b, width, skew=.44):
    axis = unit(sub(b, a))
    across = (-axis[1], axis[0])
    c = add(a, sub(b, a), skew)
    return [(a, add(c, across, width), b), (a, b, add(c, across, -width))]


def spray():
    """A full whorled fir spray. Irregular tapered fans leave gaps between secondary tips."""
    shapes = []
    p = lambda v: (.49+.065*m.sin(v*4.4), v)
    shapes += spear(p(.041), (.51, .983), .029, .37)
    for j in range(7):
        y = .095 + j*.119
        for side in (-1, 1):
            t = y + (.035 if side == 1 else 0)
            a = p(t)
            width = (.245+.235*m.sin(t*m.pi))*(1-.8*t**2)
            width *= 1 + .085*m.sin(j*2.7+side)
            b = (max(.033,min(.967,a[0]+side*width)), min(.971,t+.188-.085*t))
            shapes += spear(a, b, .038-.018*t, .57)
            for k in range(3):
                step = .28+k*.23
                c = add(a, sub(b, a), step)
                d = (max(.024,min(.976, c[0]+side*(.107-.017*k))),
                     min(.981, c[1]+.112-.01*k))
                shapes += spear(c, d, (.035-.0026*k)*(1-.41*t), .39)
    return shapes

SPRAY = spray()


def paint_spray():
    # Supersample the shared outlines inside a padded tile.
    res = TILE*4
    pixels = [0]*(res*res)
    for tri in SPRAY:
        a, b, c = [tuple(x*res for x in point) for point in tri]
        ab, bc, ca = sub(b, a), sub(c, b), sub(a, c)
        for y in range(int(min(a[1], b[1], c[1])), int(max(a[1], b[1], c[1]))+1):
            for x in range(int(min(a[0], b[0], c[0])), int(max(a[0], b[0], c[0]))+1):
                edges = [u[0]*(y+.5-p[1])-u[1]*(x+.5-p[0]) for u, p in ((ab,a),(bc,b),(ca,c))]
                if min(edges) >= 0 or max(edges) <= 0:
                    pixels[y*res+x] = 1
    return [[round(255*sum(pixels[(y*4+v)*res+x*4+u] for v in range(4) for u in range(4))/16)
             for x in range(TILE)] for y in range(TILE)]


def conifer():
    trunk, needles, cards = Mesh(), Mesh(), Mesh()
    levels = [-.07, .02, .13, .33, .65] + [i*.37 for i in range(2, 26)] + [9.56]
    tube(trunk, [stem(y) for y in levels],
         [(.268*(1-min(.996, max(0, y/9.63)))**.97) + .15*m.exp(-6*abs(y)) for y in levels],
         [(stem_weight(y), 0) for y in levels], 18, True)
    for k in range(7):
        a = k*TAU/7 + rng.uniform(-.24, .24)
        r = rng.uniform(.43, .8)
        d = (m.cos(a), 0, m.sin(a))
        path = [add((0, .13, 0), d, .1), add((0, .02, 0), d, r*.52), add((0, -.07, 0), d, r)]
        tube(trunk, path, [.13, .085, .01], [(0, 0)]*3, 8, True)

    def cluster(origin, heading, side, length, width, h, flip):
        # Put sprays in alternating pitched planes, not facing the eye.
        tile_x = round(stem_weight(h)*7)
        tile_y = (flip+tile_x*3) % 8
        lift = unit(cross(side, heading))
        if lift[1] < 0:
            lift = tuple(-x for x in lift)
        def to_world(xy):
            x, y = xy
            p = add(add(origin, heading, length*y), side, width*(x-.5))
            return add(p, lift, length*(.17*m.sin(y*m.pi) - .10*abs(2*x-1)))
        def mask_address(xy):
            x, y = xy
            return ((tile_x+x)/8, (tile_y+y)/8)
        normal = unit(cross(heading, side))
        if normal[1] < 0:
            normal = tuple(-x for x in normal)
        for triangle in SPRAY:
            tip_uv = [uv(tile_x/7, .62+.34*xy[1], .45+.45*xy[1]) for xy in triangle]
            p = [to_world(xy) for xy in triangle]
            n = cross(sub(p[1], p[0]), sub(p[2], p[0]))
            sign = 1 if sum(a*b for a, b in zip(n, normal)) >= 0 else -1
            if sign < 0:
                p.reverse()
                tip_uv.reverse()
            needles.tri(p, tip_uv, [normal]*3)
        for x0,x1 in ((.015,.50),(.50,.985)):
            for y0,y1 in ((.01,.50),(.50,.989)):
                p,q,r,t = (x0,y0),(x1,y0),(x0,y1),(x1,y1)
                for triangle in ((p,q,t),(p,t,r)):
                    points = [to_world(p) for p in triangle]
                    card_n = unit(cross(sub(points[1],points[0]), sub(points[2],points[0])))
                    if sum(a*b for a,b in zip(card_n,normal)) < 0:
                        points.reverse()
                        triangle = triangle[::-1]
                        card_n = tuple(-x for x in card_n)
                    cards.tri(points, [mask_address(p) for p in triangle], [card_n]*3)

    for whorl in range(14):
        h = 2.0 + whorl * .53 + .22*m.sin(whorl*2.7)
        count = 6 if whorl < 9 else 5
        for branch in range(count):
            angle = whorl*2.24 + branch*TAU/count + rng.uniform(-.36, .36)
            y = h + rng.uniform(-.17, .17)
            width = (2.9*(1-(h-1.6)/8.6)**.62+.09)*rng.uniform(.60, 1.24)
            width = min(3.2, width*(.84+.23*m.cos(angle-.80)+.17*m.cos(whorl*1.89+branch*4.2)))
            # Old lower limbs are sparse. Up the crown, irregular empty bays
            # between the boughs let neighbouring crowns read in the gaps.
            live = (whorl >= 4 and m.cos(branch*3.1+whorl*1.91) > -.86
                    or whorl in (0, 2, 3) and branch in (whorl % count, (whorl+3) % count))
            along = (m.cos(angle), 0, m.sin(angle))
            across = (-along[2], 0, along[0])
            branch_root = stem(y)
            def bow(t):
                return add(add(add(branch_root, along, width*t), across, .19*t*t), (0, 1, 0),
                           width*(-.23*m.sin(t*2.9)+(.15+.19*m.sin(angle+whorl))*t*t))
            steps = [0, .18, .38, .62, .83, 1.04]
            radius = .014+width*.016
            if live:
                tube(trunk, [bow(t) for t in steps], [max(.005, radius*(1-t*.91)) for t in steps],
                     [(stem_weight(y), .65*t) for t in steps], 6)
            for j, t in enumerate([.49, .66, .84, 1.0]):
                for sign in (-1, 1):
                    origin = bow(t+rng.uniform(-.032, .032))
                    heading = unit(add(add(along, across, sign*rng.uniform(.53, 1.31)),
                                       (0, 1, 0), rng.uniform(-.28, .18)))
                    plane = unit(cross(heading, (0, 1, 0)))
                    plane = unit(add(plane, (0, 1, 0), rng.uniform(-.88, 1.14)))
                    length = max(.27, width*(.49-.19*t))*rng.uniform(.80, 1.20)
                    if not live:
                        continue
                    tip = add(origin, heading, length*.57)
                    tube(trunk, [origin, tip], [.009+width*.004, .003],
                         [(stem_weight(y), .65*t), (stem_weight(y), .74)], 4)
                    # Keep exposed branch structure before the tuft. The two
                    # pitched sprays around each twig tip describe one round volume.
                    turn = .5*m.sin(j*1.7+branch*2.9+whorl)
                    for plume, turn_sign in enumerate((-.59,.58)):
                        axis = unit(add(add(heading, plane, turn_sign), (0,1,0), .13+.33*turn_sign))
                        across_tuft = unit(cross(axis, (0, 1, 0)))
                        across_tuft = unit(add(across_tuft, (0,1,0), turn+turn_sign))
                        spread = min(1.34, length*(1.12+.39*m.cos(whorl+branch*1.6+j*.4+plume)))
                        tuft_root = add(origin, heading, length*(.46+.035*plume))
                        cluster(tuft_root, axis, across_tuft, spread, spread*(.78+.12*plume), y, j+branch+plume)
    for k in range(12):
        a = k*2.4
        cluster(stem(8.35+k*.103), unit((m.cos(a), .7, m.sin(a))),
                unit((-m.sin(a), .31, m.cos(a))), .84-k*.047, .54-k*.031, 9, k)
    return trunk, needles, cards


def understory(grass):
    mesh = Mesh()
    for i in range(34 if grass else 9):
        angle = rng.uniform(0, TAU) if grass else i*2.4
        v = (m.cos(angle), 0, m.sin(angle))
        u = (-v[2], .0, v[0])
        reach = rng.uniform(.15, .55) if grass else rng.uniform(.52, 1.10)
        height = rng.uniform(.20, .52) if grass else rng.uniform(.35, .68)
        root = add((0, 0, 0), v, rng.uniform(.008, .076))
        last = root
        for j in range(1, 7):
            t = j/6
            p = add(add(root, v, reach*t*t), (0, 1, 0), height*m.sin(t*1.95))
            w = ((.026 if grass else .012)*(1.02-t))
            raw = [(add(last, u, -w), (j-1)/6), (add(last, u, w), (j-1)/6), (p, t)]
            pts, tips = zip(*raw)
            mesh.tri(pts, [uv(wind*.09, wind*.60) for wind in tips])
            if not grass:
                for s in (-1, 1):
                    span = .15*m.sin(.16+2.9*t) + .022
                    tip = add(add(add(p, u, s*span), v, .12-.09*t), (0, 1, 0), span*.53)
                    middle = add(p, sub(tip, p), .38)
                    for fold in (-.039, .026):
                        edge = add(middle, v, fold*(1.1-t))
                        mesh.tri((p, edge, tip), [uv(.11*t, .55*t + .13*k) for k in (0, 1, 2)])
            last = p
    return mesh


def height(x, z):
    # The planting list and the triangulated terrain use this same surface.
    near = .26*m.sin(.19*x+.12*z) + .32*m.sin(.22*z-.11*x) + .15*m.cos(.36*x+.28*z)
    hill = 7*m.exp(-((x+44)/19)**2-((z+23)/40)**2)
    ridge = 15*m.exp(-((z+77+6*m.sin(x*.066))/20)**2-((x-3)/46)**2)
    # Close the view behind the orbit with distant rolling soil instead of
    # exposing the proving-ground edge. Its toe starts beyond all plantings.
    foot = min(1., max(0., (z-9.)/15.))
    shoulder = 12*foot**2*m.exp(-((z-39+4*m.sin(x*.095))/18)**2-((x+19)/46)**2)
    return 1.55 + near + hill + ridge + shoulder


def ground():
    mesh = Mesh()
    def vertex(x, z):
        return (x, height(x, z), z)
    for iz in range(-134, 117):
        for ix in range(-92, 92):
            x, z = ix*.75, iz*.75
            a, b, c, d = vertex(x,z), vertex(x+.75,z), vertex(x,z+.75), vertex(x+.75,z+.75)
            for triangle in ((a,c,b),(b,c,d)):
                def normal(p):
                    x, _, z = p
                    return unit((height(x-.01,z)-height(x+.01,z), .02, height(x,z-.01)-height(x,z+.01)))
                mesh.tri(triangle, [(p[0]/4, p[2]/4) for p in triangle],
                         [normal(p) for p in triangle])
    return mesh


def texture_set():
    spray_alpha = paint_spray()
    for name in ('wind.linear', 'cutout-wind.linear', 'needles', 'bark', 'spray', 'forest-floor', 'granite'):
        size = SIZE if name in ('cutout-wind.linear', 'spray') else 512
        tile = size//8
        rows = []
        for y in range(size):
            row = []
            for x in range(size):
                u, v = x%tile/tile, y%tile/tile
                if name == 'wind.linear':
                    pixel = (round(255*(x//tile)/7), round(255*(y//tile)/7), 0, 255)
                elif name == 'cutout-wind.linear':
                    pixel = (round(255*(x//tile)/7), round(255*(.62+.34*v)), 0, 255)
                elif name in ['needles', 'spray']:
                    brightness = .78+.32*(u if name == 'needles' else v) + .14*rng.random()
                    pixel = (*(int(c*brightness) for c in (77, 111, 58)),
                             255 if name == 'needles' else spray_alpha[y%tile][x%tile])
                elif name == 'bark':
                    crack = m.sin(u*37+1.5*m.sin(v*TAU)+.53*m.cos(u*72+v*15))
                    plate = m.sin(u*17+2.6*m.sin(v*11)+.53*m.sin(u*57))**2
                    band = .63 + .23*plate + .22*abs(crack) + .15*rng.random()
                    pixel = (*(int(c*band) for c in (108, 87, 67)), 255)
                elif name == 'granite':
                    q = rng.random()
                    strata = m.sin(x*.035 + y*.071 + 2.4*m.sin(y*.046) + .56*m.cos(x*.058))
                    lichen = max(0., m.sin(x*.055-y*.035)*m.sin(y*.073+x*.062))**2
                    n = .68+.079*strata+.23*q+.09*lichen
                    pixel = (*(int(c*n) for c in (124-8*lichen, 121, 112-18*lichen)),255)
                else:
                    # Layered soil, pebbles, splinters and pale pine duff.
                    grain = rng.random()
                    moss = (.5+.5*m.sin(x*.058+m.sin(y*.018)*2.5))*(.5+.5*m.cos(y*.039+x*.023))
                    webs = m.sin(x*.128+m.sin(y*.14)*2.1)*m.sin(y*.113+m.sin(x*.084)*2.6)
                    duff = 27.0 if grain > .963 else 0.
                    dark = .71+.34*grain+.11*webs+.08*m.cos(x*.033-y*.061)
                    pixel = (*(int(c*dark+d*moss+duff) for c,d in ((111,-4),(90,13),(65,-17))),255)
                row.extend(pixel)
            rows.append(row)
        rgba_file('spray.cutout' if name == 'spray' else name, size, size, rows)


def plant_list():
    def at(x, z):
        # Height from the same authored mesh, at the exact location within its triangle.
        ix, iz = m.floor(x/.75)*.75, m.floor(z/.75)*.75
        u, v = (x-ix)/.75, (z-iz)/.75
        if u+v <= 1:
            a = height(ix, iz)
            y = a*(1-u-v)+height(ix+.75, iz)*u+height(ix, iz+.75)*v
        else:
            d = height(ix+.75, iz+.75)
            y = d*(u+v-1)+height(ix+.75, iz)*(1-v)+height(ix, iz+.75)*(1-u)
        return [round(x, 4), round(y, 4), round(z, 4)]

    trees = [[at(0, -4.8), 1.0, 11.0]]
    for j, z in enumerate((-11.2, -17.5, -24.1, -32.4, -41.0)):
        for i in range(-3, 4):
            x = i * 4.9 + (j%2) * 2.45 + rng.uniform(-1.27, 1.27)
            trees.append([at(x, z+rng.uniform(-1.4, 1.4)),
                          round(rng.uniform(.64, 1.22), 3), round(rng.uniform(0, 360), 1)])
    # Across the orbit the far rows are joined by a staggered western shoulder.
    # This leaves a walkable opening by the hero but keeps crowns layered in backlight.
    for j in range(4):
        for i in range(4):
            x = -7.0 - j*5.4 + rng.uniform(-.9, .9)
            z = -7.9 + i*4.2 + (j%2)*1.45 + rng.uniform(-1.0, 1.0)
            trees.append([at(x, z), round(rng.uniform(.60, 1.12), 3), round(rng.uniform(0, 360), 1)])
    plants = []
    for i in range(680):
        if i < 265:
            x, z = round(rng.uniform(-9, 9), 4), round(rng.uniform(-12, 4), 4)
        else:
            x, z = round(rng.uniform(-22, 21), 4), round(rng.uniform(-33, 8), 4)
        # Keep a softly winding footpath, leaving ferns along both edges.
        if abs(x-.85*m.sin((z+4.0)*.39)-1.9) < .83 or m.hypot(x, z+4.8) < .52:
            continue
        plants.append([at(x, z), round(rng.uniform(.52, 1.30), 3), round(rng.uniform(0, 360), 1)])
    rocks = [[at(x,z), scale, yaw] for x,z,scale,yaw in (
        (-1.36,-4.26,.78,38.), (-.94,-4.35,.42,11.), (3.85,-6.8,.73,115.),
        (-3.68,-8.7,1.35,25.), (-4.2,-7.65,.71,47.), (2.6,.38,.96,31.),
        (-6.3,-1.7,1.67,88.), (7.5,-8.55,.93,90.), (-7.7,-8.2,1.2,163.),
    )]
    rocks += [[at(rng.uniform(-26,24),rng.uniform(-31,3)), round(rng.uniform(.37,1.76),2),
               round(rng.uniform(0,360),1)] for _ in range(38)]
    return {'trees': trees, 'ferns': plants[::4], 'grass': plants, 'rocks': rocks}


def stone():
    mesh = Mesh()
    ring_count = 11
    rings = []
    shape = [rng.uniform(.76, 1.14) for _ in range(ring_count)]
    for k, (y, radius) in enumerate(((-.08,.47), (.07,.95), (.38,1.), (.68,.70), (.77,.09))):
        rings.append([(m.cos(j*TAU/ring_count)*shape[j]*radius + .08*k/4,
                       y+rng.uniform(-.07, .06), m.sin(j*TAU/ring_count)*shape[j]*radius*.65)
                      for j in range(ring_count)])
    for lower, upper in zip(rings, rings[1:]):
        for j in range(ring_count):
            k = (j+1) % ring_count
            for tri in ((lower[j], upper[j], lower[k]), (lower[k], upper[j], upper[k])):
                mesh.tri(tri, [(p[0]+p[1]*.45, p[2]+p[1]*.29) for p in tri])
    for j in range(ring_count):
        tri = (rings[-1][j], (.09,.76,.02), rings[-1][(j+1)%ring_count])
        mesh.tri(tri, [(p[0],p[2]) for p in tri])
    return mesh


if __name__ == '__main__':
    for mesh, name in zip(conifer(), ('conifer-wood', 'conifer-needles', 'conifer-sprays')):
        if any(m.hypot(x, z) > 5.2 for x, _, z, *_ in mesh.rows):
            raise ValueError(f'{name} escaped the specimen crown')
        mesh.write(name)
    understory(False).write('fern')
    understory(True).write('grass')
    ground().write('earth')
    stone().write('granite')
    texture_set()
    plantings = plant_list()
    plantings['walking_crowns'] = {'close_spruce': 0, 'shoulder_fir': 3}
    (ROOT/'plantings.json').write_text(json.dumps(plantings, separators=(',', ':'))+'\n')
