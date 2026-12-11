"""Author the ground kit's cover forms as low opaque meshes with paired linear wind masks.

/opt/homebrew/bin/blender --background --factory-startup --threads 1 --python-exit-code 1 \
    --python cover.py -- <materials-output> <output>

Every form is original Thrum geometry, in metres, +Y up, with its root at the local origin. Its 256 x 256
colour texture is split into up to four padded regions side by side. Inside a region, UV0 runs linearly
with the wind weights: the paired `.linear` mask stores the stem weight (red) and the tip weight (green),
each the region's maximum times the local coordinate across (red) or down (green) the region. A vertex's
own UV0 therefore recovers its weights exactly, and interpolation along a blade interpolates its weights.
A static region (twigs and cones) stores zero in both. Weights are zero at every root. The colour is a
smooth field over each region, and every ramp starts from the measured base colour of the material the
form grows on, so its root sits in that colour.
"""
import json
import math
from pathlib import Path
import random
import sys

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import imageio  # noqa: E402

UP = np.array([0., 1., 0.])
SIZE = 256
PAD = 3


def unit(v):
    v = np.asarray(v, dtype=np.float64)
    return v/max(1e-12, float(np.linalg.norm(v)))


class Mesh:
    def __init__(self, regions):
        self.rows, self.lookup, self.indices = [], {}, []
        self.regions = regions

    def at(self, region, stem, tip):
        """UV0 for weights (stem, tip) in a region; static regions take local coordinates instead."""
        index, (_, s_max, g_max, _) = next((i, r) for i, r in enumerate(self.regions) if r[0] == region)
        a = stem/s_max if s_max else stem
        b = tip/g_max if g_max else tip
        assert -1e-9 <= a <= 1+1e-9 and -1e-9 <= b <= 1+1e-9, (region, stem, tip)
        width = SIZE/len(self.regions)
        u = (index*width+PAD+.5+min(1, max(0, a))*(width-2*PAD-1))/SIZE
        v = (PAD+.5+min(1, max(0, b))*(SIZE-2*PAD-1))/SIZE
        return (u, v)

    def tri(self, points, uvs, lift=0.):
        """Add one triangle, facing up, with its normal lifted toward the sky by `lift`.

        Foliage draws two-sided and a back face shades with the flipped normal, so a lift that brightens
        one side darkens the other: thin blades and leaves keep their true normal (no lift)."""
        a, b, c = (np.asarray(p, dtype=np.float64) for p in points)
        n = np.cross(b-a, c-a)
        if np.linalg.norm(n) < 1e-14:
            return
        n = unit(n)
        if n[1] < 0:
            b, c = c, b
            uvs = uvs[0], uvs[2], uvs[1]
            n = -n
        shading = unit((1-lift)*n+lift*UP)
        for p, t in zip((a, b, c), uvs):
            key = tuple(round(float(v), 7) for v in (*p, *shading, *t))
            if key not in self.lookup:
                self.lookup[key] = len(self.rows)
                self.rows.append(key)
            self.indices.append(self.lookup[key])

    def quad(self, a, b, c, d, ua, ub, uc, ud, lift=0.):
        self.tri((a, b, c), (ua, ub, uc), lift)
        self.tri((a, c, d), (ua, uc, ud), lift)

    def textures(self):
        """The colour field and the paired linear mask for this form's regions."""
        colour = np.zeros((SIZE, SIZE, 3))
        mask = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
        mask[..., 3] = 255
        width = SIZE//len(self.regions)
        y, x = np.indices((SIZE, SIZE)).astype(np.float64)
        b = np.clip((y+.5-PAD-.5)/(SIZE-2*PAD-1), 0, 1)
        for index, (_, s_max, g_max, field) in enumerate(self.regions):
            cols = slice(index*width, (index+1)*width)
            a = np.clip((x[:, cols]+.5-index*width-PAD-.5)/(width-2*PAD-1), 0, 1)
            colour[:, cols] = field(a, b[:, cols])
            mask[:, cols, 0] = imageio.to_u8(a*s_max)
            mask[:, cols, 1] = imageio.to_u8(b[:, cols]*g_max)
        image = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
        image[..., :3] = imageio.to_u8(imageio.linear_to_srgb(colour))
        image[..., 3] = 255
        return image, mask

    def write(self, folder, name):
        rows = np.array(self.rows, dtype='<f4')
        data = [rows[:, :3].tobytes(), rows[:, 3:6].tobytes(), rows[:, 6:].tobytes(),
                np.array(self.indices, dtype='<u4').tobytes()]
        accessors = [
            {'bufferView': i, 'componentType': 5125 if i == 3 else 5126,
             'count': len(self.indices) if i == 3 else len(rows), 'type': kind}
            for i, kind in enumerate(('VEC3', 'VEC3', 'VEC2', 'SCALAR'))]
        accessors[0].update(min=rows[:, :3].min(axis=0).tolist(), max=rows[:, :3].max(axis=0).tolist())
        gltf = {
            'asset': {'version': '2.0', 'generator': 'Thrum forest ground kit authoring'},
            'buffers': [{'uri': f'{name}.bin', 'byteLength': sum(map(len, data))}],
            'bufferViews': [{'buffer': 0, 'byteOffset': sum(map(len, data[:i])), 'byteLength': len(blob)}
                            for i, blob in enumerate(data)],
            'accessors': accessors,
            'meshes': [{'primitives': [{'attributes': {'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2},
                                        'indices': 3}]}],
            'nodes': [{'mesh': 0}], 'scenes': [{'nodes': [0]}], 'scene': 0,
        }
        folder.mkdir(parents=True, exist_ok=True)
        (folder/f'{name}.gltf').write_text(json.dumps(gltf, separators=(',', ':'))+'\n')
        (folder/f'{name}.bin').write_bytes(b''.join(data))
        lo, hi = rows[:, :3].min(axis=0), rows[:, :3].max(axis=0)
        radius = float(np.sqrt((rows[:, 0]**2+rows[:, 2]**2).max()))
        return {'triangles': len(self.indices)//3, 'height_m': round(float(hi[1]), 3),
                'below_root_m': round(float(lo[1]), 3), 'footprint_radius_m': round(radius, 3)}


def linear(rgb):
    return imageio.srgb_to_linear(np.array(rgb, dtype=np.float64)/255.)


def ramp(stops, t):
    """Interpolate sRGB `stops` [(position, rgb)] in linear light at `t`."""
    positions = np.array([p for p, _ in stops])
    colours = np.array([linear(c) for _, c in stops])
    return np.stack([np.interp(t, positions, colours[:, k]) for k in range(3)], axis=-1)


def mix(a, b, t):
    return a+(b-a)*t[..., None]


def frame(direction):
    d = unit(direction)
    side = unit(np.cross(d, UP)) if abs(d[1]) < .999 else np.array([1., 0., 0.])
    return d, side, unit(np.cross(side, d))


def blade(mesh, region, base, azimuth, length, width, lean, curl, fold, weights, segments=6, twist=0.):
    """A tapering leaf blade with a folded midrib, arching from `lean` by `curl` radians.
    `weights` gives the stem and tip weight at the blade tip; both grow from zero at its base."""
    out = np.array([math.cos(azimuth), 0., math.sin(azimuth)])
    side = np.array([-out[2], 0., out[0]])
    point = np.asarray(base, dtype=np.float64)
    spine = [point.copy()]
    for k in range(segments):
        t = (k+.5)/segments
        angle = lean+curl*t**1.4
        point = point+(math.sin(angle)*out+math.cos(angle)*UP)*length/segments
        spine.append(point.copy())
    rows = []
    for k, p in enumerate(spine):
        t = k/segments
        w = width*(1-t**2.2)**.6*(.55+.45*min(1, t*5)) if k < segments else 0.
        angle = lean+curl*t**1.4
        tangent = math.sin(angle)*out+math.cos(angle)*UP
        a = twist*t
        s = math.cos(a)*side+math.sin(a)*unit(np.cross(tangent, side))
        lift = unit(np.cross(s, tangent))
        uv = mesh.at(region, weights[0]*t, weights[1]*t**1.5)
        rows.append((p-s*w/2-lift*fold*w/2, p, p+s*w/2-lift*fold*w/2, uv))
    for (l0, c0, r0, u0), (l1, c1, r1, u1) in zip(rows, rows[1:]):
        mesh.quad(l0, c0, c1, l1, u0, u0, u1, u1)
        mesh.quad(c0, r0, r1, c1, u0, u0, u1, u1)
    return spine[-1]


def tube(mesh, path, radii, uvs, sides=4, lift=.15):
    """A thin angular stem along `path`, with one UV per path point."""
    rings = []
    for k, p in enumerate(path):
        d = unit(path[min(k+1, len(path)-1)]-path[max(k-1, 0)])
        _, s, u = frame(d)
        rings.append([p+radii[k]*(math.cos(a)*s+math.sin(a)*u)
                      for a in np.linspace(0, math.tau, sides, endpoint=False)])
    for k in range(len(path)-1):
        for i in range(sides):
            j = (i+1) % sides
            mesh.quad(rings[k][i], rings[k][j], rings[k+1][j], rings[k+1][i],
                      uvs[k], uvs[k], uvs[k+1], uvs[k+1], lift)


def leaf(mesh, base, direction, length, width, cup, uv_base, uv_tip, droop=0., notch=0.):
    """A cupped ovate leaf, or an obcordate leaflet with `notch`, as a fan from its base."""
    d, s, n = frame(direction)
    n = unit(n-droop*d)
    prev_l = prev_r = prev_c = np.asarray(base, dtype=np.float64)
    prev_u = uv_base
    for k in range(1, 9):
        f = k/8
        half = width/2*math.sin(math.pi*min(1, f*1.08))**.75
        if notch:
            half = width/2*math.sin(math.pi*f/2)**.6
        c = base+d*length*f
        if notch and k == 8:
            c = c-d*length*notch*.35
        drop = -n*cup*half
        left, right = c-s*half+drop, c+s*half+drop
        u = tuple(a+(b-a)*f for a, b in zip(uv_base, uv_tip))
        mesh.quad(prev_l, prev_c, c, left, prev_u, prev_u, u, u)
        mesh.quad(prev_c, prev_r, right, c, prev_u, prev_u, u, u)
        prev_l, prev_r, prev_c, prev_u = left, right, c, u
    if not notch:
        tip = base+d*length*1.02
        mesh.tri((prev_l, prev_c, tip), (prev_u, prev_u, uv_tip))
        mesh.tri((prev_c, prev_r, tip), (prev_u, prev_u, uv_tip))


def grass_field(root, stops_green, stops_dry):
    """Root to tip along the stem weight; blades with larger tip weights carry the dry tip colour."""
    def field(a, b):
        green = ramp([(0, root)]+stops_green, a)
        dry = ramp([(0, root)]+stops_dry, a)
        k = np.clip(b/np.maximum(a, 1e-3)**1.5, 0, 1)
        return mix(green, dry, np.clip((k-.45)/.55, 0, 1))
    return field


def hair_grass(rng, root):
    regions = [
        ('blade', .30, .60, grass_field(root, [(.16, (58, 70, 34)), (.5, (96, 112, 48)), (1, (132, 140, 64))],
                                        [(.16, (66, 72, 36)), (.5, (118, 120, 56)), (1, (184, 168, 104))])),
        ('stalk', .40, .70, lambda a, b: ramp([(0, root), (.2, (92, 84, 60)), (1, (120, 98, 84))], a)),
    ]
    mesh = Mesh(regions)
    for _ in range(80):
        r = rng.uniform(0, .035)
        a = rng.uniform(0, math.tau)
        blade(mesh, 'blade', (r*math.cos(a), 0., r*math.sin(a)), a+rng.uniform(-.5, .5), rng.uniform(.17, .40),
              rng.uniform(.0032, .0046), rng.uniform(.05, .55), rng.uniform(.5, 1.5), .5,
              (.30, .60*rng.uniform(.25, 1.)), twist=rng.uniform(-.8, .8))
    for _ in range(7):
        a = rng.uniform(0, math.tau)
        top = blade(mesh, 'stalk', (0., 0., 0.), a, rng.uniform(.42, .52), .0018, rng.uniform(.05, .25),
                    rng.uniform(.1, .4), 0., (.40, .55), segments=7)
        for _ in range(10):
            b = rng.uniform(0, math.tau)
            p = top-UP*rng.uniform(0, .09)
            leaf(mesh, p, (math.cos(b), -.6, math.sin(b)), .012, .0035, 0.,
                 mesh.at('stalk', .40, .55), mesh.at('stalk', .40, .70))
    return mesh


def woodrush(rng, root):
    field = grass_field(root, [(.18, (34, 52, 22)), (.55, (58, 84, 32)), (1, (92, 114, 48))],
                        [(.18, (40, 56, 24)), (.55, (70, 90, 36)), (1, (126, 124, 66))])
    mesh = Mesh([('blade', .22, .45, field)])
    for _ in range(26):
        a = rng.uniform(0, math.tau)
        blade(mesh, 'blade', (.01*math.cos(a), 0., .01*math.sin(a)), a, rng.uniform(.16, .28),
              rng.uniform(.010, .014), rng.uniform(.45, .95), rng.uniform(.5, 1.0), .35,
              (.22, .45*rng.uniform(.3, 1.)), segments=7)
    return mesh


def fescue(rng, root):
    field = grass_field(root, [(.18, (54, 66, 40)), (.6, (84, 100, 62)), (1, (118, 128, 82))],
                        [(.18, (60, 68, 42)), (.6, (104, 108, 66)), (1, (160, 152, 102))])
    mesh = Mesh([('blade', .18, .35, field)])
    for _ in range(120):
        r = rng.uniform(0, .03)
        a = rng.uniform(0, math.tau)
        blade(mesh, 'blade', (r*math.cos(a), 0., r*math.sin(a)), a, rng.uniform(.07, .15),
              rng.uniform(.0028, .0038), rng.uniform(.0, .45), rng.uniform(.1, .7), .6,
              (.18, .35*rng.uniform(.3, 1.)), segments=4)
    return mesh


def wood_sorrel(rng, root):
    regions = [
        ('petiole', .25, .40, lambda a, b: ramp([(0, root), (.35, (112, 122, 80)), (1, (118, 138, 78))], a)),
        ('leaflet', .25, .60, lambda a, b: ramp([(0, (62, 92, 40)), (.66, (58, 94, 36)),
                                                  (1, (84, 120, 54))], b)),
    ]
    mesh = Mesh(regions)
    for _ in range(14):
        a = rng.uniform(0, math.tau)
        r = rng.uniform(.0, .06)
        base = np.array([r*math.cos(a), 0., r*math.sin(a)])
        height = rng.uniform(.045, .085)
        path = [base+UP*height*k/4+np.array([math.cos(a), 0, math.sin(a)])*.012*(k/4)**2 for k in range(5)]
        tube(mesh, path, [.0012]*5, [mesh.at('petiole', .25*k/4, .40*k/4) for k in range(5)], sides=3)
        spin = rng.uniform(0, math.tau)
        for k in range(3):
            b = spin+k*math.tau/3
            leaf(mesh, path[-1], (math.cos(b), -.22, math.sin(b)), rng.uniform(.015, .020), .023, .35,
                 mesh.at('leaflet', .25, .40), mesh.at('leaflet', .25, .60), notch=.6)
    return mesh


def bilberry(rng, root):
    regions = [
        ('stem', .35, .70, lambda a, b: ramp([(0, root), (.12, (82, 92, 46)), (1, (86, 120, 52))], a)),
        ('leaf', .35, .85, lambda a, b: mix(ramp([(0, (48, 82, 30)), (1, (66, 104, 38))], a),
                                            ramp([(0, (60, 96, 34)), (1, (104, 140, 58))], a),
                                            np.clip(b*1.3-.2, 0, 1))),
    ]
    mesh = Mesh(regions)
    for _ in range(9):
        a = rng.uniform(0, math.tau)
        lean = rng.uniform(.1, .5)
        height = rng.uniform(.20, .32)
        base = np.array([.03*math.cos(a), 0., .03*math.sin(a)])*rng.uniform(.3, 1.)
        out = np.array([math.cos(a), 0., math.sin(a)])
        path, p = [base], base.copy()
        for k in range(1, 8):
            kink = np.array([rng.uniform(-.25, .25), 0., rng.uniform(-.25, .25)])
            p = p+unit(UP+out*lean+kink)*height/7
            path.append(p.copy())
        t = [k/7 for k in range(8)]
        tube(mesh, path, [.0026*(1-.6*v) for v in t], [mesh.at('stem', .35*v, .45*v) for v in t])
        for k in range(2, 8):
            p, v = path[k], t[k]
            nodes = [(p, v)]
            if k in (3, 4, 5):
                b = rng.uniform(0, math.tau)
                q = p+unit(UP*.6+np.array([math.cos(b), 0., math.sin(b)]))*rng.uniform(.05, .09)
                mid = (p+q)/2
                tube(mesh, [p, mid, q], [.0017, .0014, .0010],
                     [mesh.at('stem', .35*v, .45*v+d) for d in (0, .1, .2)], sides=3)
                nodes += [(mid, v), (q, v)]
            for q, w in nodes:
                for _ in range(2):
                    b = rng.uniform(0, math.tau)
                    direction = (math.cos(b), rng.uniform(-.1, .5), math.sin(b))
                    g = min(.55, .45*w+.2)
                    leaf(mesh, q, direction, rng.uniform(.016, .025), rng.uniform(.010, .014), .25,
                         mesh.at('leaf', .35*w, g), mesh.at('leaf', .35*w, g+.3))
    return mesh


def seedling(rng, root):
    regions = [
        ('wood', .30, .50, lambda a, b: ramp([(0, root), (.2, (92, 70, 48)), (1, (96, 104, 56))], a)),
        ('needle', .30, .70, lambda a, b: mix(ramp([(0, (30, 52, 28)), (1, (40, 66, 34))], a),
                                              ramp([(0, (52, 82, 40)), (1, (96, 128, 60))], a),
                                              np.clip(b*1.6-.35, 0, 1))),
    ]
    mesh = Mesh(regions)
    height = .34
    stem = [np.array([.004*math.sin(k), height*k/8, .004*math.cos(k*.7)]) for k in range(9)]
    t = [k/8 for k in range(9)]
    tube(mesh, stem, [.0038*(1-.7*v) for v in t], [mesh.at('wood', .3*v, .3*v) for v in t])

    def needles(path, weight, density, length):
        for k in range(len(path)-1):
            a, b = path[k], path[k+1]
            count = max(2, int(np.linalg.norm(b-a)*density))
            d = unit(b-a)
            _, s, u = frame(d)
            for i in range(count):
                f = (i+rng.random())/count
                p = a+(b-a)*f
                spin = rng.uniform(0, math.tau)
                radial = math.cos(spin)*s+math.sin(spin)*u
                tip = p+unit(radial*.85+d*.55+UP*.15)*length*rng.uniform(.8, 1.15)
                side = unit(np.cross(tip-p, d))*.0011
                stem_w, tip_w = weight(k+f)
                mesh.tri((p-side, p+side, tip), (mesh.at('needle', stem_w, tip_w),)*2
                         + (mesh.at('needle', stem_w, min(.7, tip_w+.2)),))

    needles(stem[2:], lambda x: (.3*(x+2)/8, .3*((x+2)/8)), 1400, .013)
    for h, reach in ((.08, .105), (.14, .09), (.20, .075), (.26, .05)):
        spin = rng.uniform(0, math.tau)
        base = stem[0]+UP*h
        v = h/height
        for k in range(5):
            b = spin+k*math.tau/5+rng.uniform(-.25, .25)
            out = np.array([math.cos(b), .28, math.sin(b)])
            path = [base+unit(out)*reach*f+UP*.012*f*f for f in (0, .33, .66, 1)]
            tube(mesh, path, [.0017, .0014, .0011, .0008],
                 [mesh.at('wood', .3*v, .3*v+.2*f) for f in (0, .33, .66, 1)], sides=3)
            needles(path, lambda x, v=v: (.3*v, .3*v+.2*x/3), 1300, .011)
    return mesh


def twig_cone_litter(rng, root):
    regions = [
        ('twig', 0, 0, lambda a, b: mix(ramp([(0, (66, 56, 46)), (1, (108, 94, 78))], a),
                                       ramp([(0, (86, 70, 52)), (1, (132, 110, 86))], a), b)),
        ('cone', 0, 0, lambda a, b: ramp([(0, (46, 34, 26)), (.5, (82, 62, 46)), (1, (116, 94, 72))], a)),
    ]
    mesh = Mesh(regions)
    for _ in range(7):
        a = rng.uniform(0, math.tau)
        start = np.array([rng.uniform(-.24, .24), 0., rng.uniform(-.24, .24)])
        length = rng.uniform(.12, .32)
        d = np.array([math.cos(a), 0., math.sin(a)])
        radius = rng.uniform(.0025, .0055)
        tone = rng.random()
        fs = np.linspace(0, 1, 6)
        path = [start+d*length*f+UP*(radius*.5+.004*math.sin(math.pi*f)) for f in fs]
        uvs = [mesh.at('twig', .2+.6*f, tone) for f in fs]
        tube(mesh, path, [radius*(1-.4*f) for f in fs], uvs, sides=5, lift=.1)
        fork = path[3]
        b = a+rng.choice((-1, 1))*rng.uniform(.4, .8)
        e = np.array([math.cos(b), 0., math.sin(b)])
        tube(mesh, [fork, fork+e*length*.25+UP*.002, fork+e*length*.45+UP*.001],
             [radius*.6, radius*.45, radius*.3], [uvs[3]]*3, sides=4, lift=.1)
    for _ in range(4):
        a = rng.uniform(0, math.tau)
        centre = np.array([rng.uniform(-.2, .2), 0., rng.uniform(-.2, .2)])
        length = rng.uniform(.075, .11)
        radius = length*rng.uniform(.17, .22)
        d = np.array([math.cos(a), 0., math.sin(a)])
        _, s, u = frame(d)
        rings = []
        for i in range(17):
            f = i/16
            ring = []
            for j in range(12):
                phi = j*math.tau/12
                scale = .5+.5*math.cos(math.tau*(f*7+phi/math.tau*3))
                r = radius*math.sin(math.pi*min(1, f*1.05+.02))**.7*(.86+.18*scale)
                ring.append(centre+d*(f-.5)*length+(math.cos(phi)*s+math.sin(phi)*u)*r+UP*radius*.8)
            rings.append(ring)
        for i in range(16):
            for j in range(12):
                k = (j+1) % 12
                scale = .5+.5*math.cos(math.tau*(i/16*7+j/12*3))
                uv = mesh.at('cone', scale, .5)
                mesh.quad(rings[i][j], rings[i][k], rings[i+1][k], rings[i+1][j], uv, uv, uv, uv, .1)
    return mesh


# Form, the material its root colour comes from, and the materials it belongs on.
FORMS = {
    'hair-grass': (hair_grass, 'needle-litter', ['needle-litter', 'moss']),
    'woodrush': (woodrush, 'needle-litter', ['needle-litter', 'damp-soil']),
    'fescue': (fescue, 'moss', ['moss', 'needle-litter', 'scree']),
    'wood-sorrel': (wood_sorrel, 'moss', ['moss', 'needle-litter']),
    'bilberry': (bilberry, 'needle-litter', ['needle-litter', 'moss']),
    'spruce-seedling': (seedling, 'needle-litter', ['needle-litter', 'moss']),
    'twig-cone-litter': (twig_cone_litter, 'needle-litter', ['needle-litter', 'damp-soil']),
}


def main():
    argv = sys.argv[sys.argv.index('--')+1:]
    materials, output = Path(argv[0]), Path(argv[1])
    record = {}
    for index, (name, (build, home, belongs)) in enumerate(FORMS.items()):
        stats = json.loads((materials/f'{home}.json').read_text())
        root = tuple(int(v) for v in imageio.to_u8(imageio.linear_to_srgb(np.array(stats['albedo_linear_mean']))))
        mesh = build(random.Random(77100+index), root)
        shape = mesh.write(output/'meshes', name)
        colour, mask = mesh.textures()
        (output/'textures').mkdir(parents=True, exist_ok=True)
        imageio.png(output/'textures'/f'{name}.png', colour)
        imageio.png(output/'textures'/f'{name}-wind.linear.png', mask)
        record[name] = {**shape, 'root_colour_srgb': list(root), 'root_material': home, 'materials': belongs,
                        'regions': [{'name': r[0], 'stem_max': r[1], 'tip_max': r[2]} for r in mesh.regions]}
        print(name, json.dumps(record[name]), flush=True)
    (output/'cover.json').write_text(json.dumps(record, indent=1)+'\n')


main()
