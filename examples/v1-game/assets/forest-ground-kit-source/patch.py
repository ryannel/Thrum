"""Build the WP7 audition patch from the staged ground kit: a hand-placed 12 m piece of forest floor.

/opt/homebrew/bin/blender --background --factory-startup --threads 1 --python-exit-code 1 \
    --python patch.py -- <kit-staging> <output> <scene-json>

`<kit-staging>` holds the kit's materials (`textures/<material>-colour.png`, `-surface.linear.png` and
`<material>.json`) and cover forms (`cover.json`). The patch spans x and z in [-6, 6] m as nine 4 m ground
tiles. Each tile's colour and detail-normal pair is baked at 2048 texels (1.95 mm) by height-blending the
kit's materials at their own 8.192 m repeat, on the same world chart the cooked detail-normal path uses for a
level surface: u = x / 4 and v = -z / 4. The granite outcrop and boulder bind the kit's granite products
directly, with UVs on the shader's three world charts. The scene file lists every draw and plant instance.
"""
import json
import math
from pathlib import Path
import sys

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import imageio  # noqa: E402

MATERIALS = ['needle-litter', 'moss', 'damp-soil', 'river-cobble', 'granite-face', 'scree']
REPEAT = 8.192
TILE = 4.
TILE_PX = 2048
HALF = 6.
OUTCROP = np.array([3.0, 0., -3.1])
TRUNK = np.array([-2.6, 0., -2.7])
SLAB = np.array([1.2, 0., -1.2])
SEED = 70707


# ---------- deterministic fields

def hash2(ix, iy, seed):
    h = (ix.astype(np.int64)*374761393+iy.astype(np.int64)*668265263+seed*2147483647) & 0xffffffff
    h = ((h ^ (h >> 13))*1274126177) & 0xffffffff
    return ((h ^ (h >> 16)) & 0xffffff)/float(0xffffff)


def value_noise(x, z, scale, seed):
    gx, gz = x/scale, z/scale
    ix, iz = np.floor(gx), np.floor(gz)
    fx, fz = gx-ix, gz-iz
    fx, fz = fx*fx*(3-2*fx), fz*fz*(3-2*fz)
    ix, iz = ix.astype(np.int64), iz.astype(np.int64)
    a, b = hash2(ix, iz, seed), hash2(ix+1, iz, seed)
    c, d = hash2(ix, iz+1, seed), hash2(ix+1, iz+1, seed)
    return (a*(1-fx)+b*fx)*(1-fz)+(c*(1-fx)+d*fx)*fz


def fbm(x, z, scale, seed, octaves=4):
    total, amp, norm = 0., 1., 0.
    for o in range(octaves):
        total = total+amp*value_noise(x, z, scale/2**o, seed+o*31)
        norm += amp
        amp *= .5
    return total/norm


def smoothstep(e0, e1, x):
    t = np.clip((x-e0)/(e1-e0), 0, 1)
    return t*t*(3-2*t)


def runnel_distance(x, z):
    """Distance in metres from a dry, meandering runnel that crosses the patch."""
    centre = .9+.55*np.sin(x*.62+.4)+.12*x
    return np.abs(z-centre)


def outcrop_frame(x, z):
    """Local coordinates of the outcrop footprint: `face` metres in front of its cliff, `along` it."""
    dx, dz = x-OUTCROP[0], z-OUTCROP[2]
    # The cliff faces the patch centre, toward -x +z.
    f = np.array([-.78, .62])/np.hypot(.78, .62)
    face = dx*f[0]+dz*f[1]
    along = -dx*f[1]+dz*f[0]
    return face, along


def height(x, z):
    h = .035*x-.03*z+.09*(fbm(x, z, 3.5, SEED)-.5)+.025*(fbm(x, z, .7, SEED+5)-.5)
    h = h-.10*np.exp(-(runnel_distance(x, z)/.45)**2)
    r = np.hypot(x-TRUNK[0], z-TRUNK[2])
    h = h+.10*np.exp(-(r/.9)**2)
    face, along = outcrop_frame(x, z)
    h = h+.16*smoothstep(1.8, -.4, face)*np.exp(-(along/2.0)**2)
    # The slab is bedrock breaking through: a low rise the litter laps against.
    h = h+.05*smoothstep(.85, .4, slab_distance(x, z))
    return h


def slab_distance(x, z):
    """Elliptic distance to the granite slab, with a ragged, weathered outline."""
    return (np.hypot((x-SLAB[0])/1.25, (z-SLAB[2])/.8)+.3*(fbm(x, z, .5, SEED+29)-.5)
            + .12*(fbm(x, z, .12, SEED+37)-.5))


def masks(x, z):
    """Material weights before height blending, in MATERIALS order."""
    rd = runnel_distance(x, z)
    face, along = outcrop_frame(x, z)
    near_face = np.exp(-(along/1.4)**2)
    width = .16+.16*fbm(x, z, 1.7, SEED+13)
    cobble = smoothstep(width, width-.14, rd+.14*(fbm(x, z, .45, SEED+11)-.5))
    bank = width+.18+.35*fbm(x, z, .9, SEED+19)
    soil = smoothstep(bank, width-.02, rd+.1*(fbm(x, z, .3, SEED+21)-.5))*(1-cobble)
    soil = np.maximum(soil, .9*smoothstep(.68, .8, fbm(x, z, 1.6, SEED+17)))
    scree = smoothstep(1.9, .5, face+.5*(fbm(x, z, .8, SEED+23)-.5))*near_face*smoothstep(-.6, .1, face)
    sd = slab_distance(x, z)
    slab = smoothstep(.75, .5, sd)
    trunk_r = np.hypot(x-TRUNK[0], z-TRUNK[2])
    # Moss colonies with ragged fringes: fine noise breaks the colony outline.
    moss = smoothstep(.40, .55, fbm(x, z, 2.2, SEED+3)+.22*(fbm(x, z, .14, SEED+5)-.5))
    moss = np.maximum(moss, smoothstep(1.4, .5, trunk_r))
    moss = np.maximum(moss, .9*smoothstep(-1.2, -.2, face)*smoothstep(.2, -.2, face)*near_face)
    # Moss creeps from the litter over the slab's rim.
    moss = np.maximum(moss, .95*smoothstep(.55, .72, sd)*smoothstep(1.15, .85, sd))
    moss = moss*(1-cobble)*(1-.7*scree)
    granite = slab
    litter = np.ones_like(x)
    # Toward the patch border every other material gives way to the litter the skirt continues.
    edge = smoothstep(HALF, HALF-.9, np.maximum(np.abs(x), np.abs(z))+.3*(fbm(x, z, .7, SEED+31)-.5))
    weights = np.stack([litter*.7, moss*edge, soil*edge, cobble*1.3*edge, granite*1.2, scree*1.1*edge])
    return weights


# ---------- material sampling

class Material:
    def __init__(self, folder, name):
        colour = imageio.load(folder/'textures'/f'{name}-colour.png')
        surface = imageio.load(folder/'textures'/f'{name}-surface.linear.png')
        self.colour = imageio.to_u8(colour[..., :3])
        self.surface = imageio.to_u8(surface)
        self.stats = json.loads((folder/f'{name}.json').read_text())

    def sample(self, u, v):
        """Bilinear sample at chart coordinates u, v (one unit = one repeat)."""
        n = self.colour.shape[0]
        x, y = u*n-.5, v*n-.5
        x0, y0 = np.floor(x).astype(np.int64), np.floor(y).astype(np.int64)
        fx, fy = (x-x0)[..., None], (y-y0)[..., None]
        x0, y0 = x0 % n, y0 % n
        x1, y1 = (x0+1) % n, (y0+1) % n

        def get(img):
            def at(yy, xx):
                return img[yy, xx].astype(np.float32)/255.
            return ((at(y0, x0)*(1-fx)+at(y0, x1)*fx)*(1-fy)+(at(y1, x0)*(1-fx)+at(y1, x1)*fx)*fy)
        c = imageio.srgb_to_linear(get(self.colour))
        s = get(self.surface)
        return c, (s[..., :2]*255.-128.)/127., s[..., 2], s[..., 3]


def blend(materials, x, z):
    weights = masks(x, z)
    present = [k for k in range(len(MATERIALS)) if weights[k].max() > 1e-3]
    samples = {k: materials[k].sample(x/REPEAT, -z/REPEAT) for k in present}
    score = np.stack([weights[k]+.55*samples[k][2]*np.clip(weights[k]*4, 0, 1) if k in samples else
                      np.full(x.shape, -9.) for k in range(len(MATERIALS))])
    best = score.max(axis=0)
    w = np.clip(score-(best-.14), 0, None)
    w /= w.sum(axis=0, keepdims=True)
    colour = sum(w[k][..., None]*samples[k][0] for k in present)
    normal = sum(w[k][..., None]*samples[k][1]*GAIN.get(MATERIALS[k], 1.) for k in present)
    hgt = sum(w[k]*samples[k][2] for k in present)
    rough = sum(w[k]*samples[k][3] for k in present)
    return colour, normal, hgt, rough, w


OCC_CELL = .02  # metres a cell of the cover's contact-occlusion field


def occlusion_field(cover, instances):
    """Soft ground darkening under the planted cover: each plant shades the duff below its footprint."""
    n = int(round(2*HALF/OCC_CELL))
    field = np.zeros((n, n))
    for name, rows in instances.items():
        if not rows:
            continue
        a = np.asarray(rows, dtype=np.float64)
        weight = min(1., cover[name]['height_m']/.3)*a[:, 3]
        ix = np.floor((a[:, 0]+HALF)/OCC_CELL).astype(int)
        iz = np.floor((a[:, 2]+HALF)/OCC_CELL).astype(int)
        inside = (ix >= 0)&(ix < n)&(iz >= 0)&(iz < n)
        np.add.at(field, (iz[inside], ix[inside]), weight[inside])
    # Separable Gaussian, about a footprint wide.
    sigma = .14/OCC_CELL
    k = np.arange(-int(3*sigma), int(3*sigma)+1)
    kernel = np.exp(-.5*(k/sigma)**2)
    kernel /= kernel.sum()
    field = np.apply_along_axis(lambda r: np.convolve(r, kernel, mode='same'), 1, field)
    field = np.apply_along_axis(lambda c: np.convolve(c, kernel, mode='same'), 0, field)
    density = field/(OCC_CELL**2)  # weighted plants a square metre
    return 1-.42*(1-np.exp(-density/9.))


def sample_field(field, x, z):
    n = field.shape[0]
    fx = np.clip((x+HALF)/OCC_CELL-.5, 0, n-1.001)
    fz = np.clip((z+HALF)/OCC_CELL-.5, 0, n-1.001)
    x0, z0 = np.floor(fx).astype(int), np.floor(fz).astype(int)
    tx, tz = fx-x0, fz-z0
    return ((field[z0, x0]*(1-tx)+field[z0, x0+1]*tx)*(1-tz)
            + (field[z0+1, x0]*(1-tx)+field[z0+1, x0+1]*tx)*tz)


def bake_tile(materials, x0, z0, output, name, occlusion):
    """Bake one tile on the level world chart: texel (column, row) <-> frac(x/4), frac(-z/4)."""
    colour = np.empty((TILE_PX, TILE_PX, 4), dtype=np.uint8)
    surface = np.empty((TILE_PX, TILE_PX, 4), dtype=np.uint8)
    coverage = np.zeros(len(MATERIALS))
    centres = (np.arange(TILE_PX)+.5)/TILE_PX
    # World x for each column: the unique x in [x0, x0+4) with frac(x/4) == centre.
    xs = x0+((centres*TILE-x0) % TILE)
    # World z for each row: frac(-z/4) == centre, z in [z0, z0+4).
    zs = z0+((-centres*TILE-z0) % TILE)
    strip = 256
    for top in range(0, TILE_PX, strip):
        x, z = np.meshgrid(xs, zs[top:top+strip])
        c, n, h, r, w = blend(materials, x, z)
        # The darkening fades with the other materials toward the border, where the plain litter skirt takes over.
        border = smoothstep(HALF, HALF-.9, np.maximum(np.abs(x), np.abs(z)))
        c = c*(1-(1-sample_field(occlusion, x, z))*border)[..., None]
        colour[top:top+strip, :, :3] = imageio.to_u8(imageio.linear_to_srgb(c))
        colour[top:top+strip, :, 3] = 255
        surface[top:top+strip, :, :2] = np.clip(np.rint(128+127*n), 1, 255).astype(np.uint8)
        surface[top:top+strip, :, 2] = imageio.to_u8(h)
        surface[top:top+strip, :, 3] = imageio.to_u8(r)
        coverage += w.reshape(len(MATERIALS), -1).sum(axis=1)
    imageio.png(output/'textures'/f'{name}-colour.png', colour)
    imageio.png(output/'textures'/f'{name}-surface.linear.png', surface)
    coverage /= TILE_PX*TILE_PX
    return float(surface[..., 3].mean()/255.), coverage


# ---------- meshes

def write_gltf(folder, name, positions, normals, uvs, indices):
    positions = np.asarray(positions, dtype='<f4')
    normals = np.asarray(normals, dtype='<f4')
    uvs = np.asarray(uvs, dtype='<f4')
    data = [positions.tobytes(), normals.tobytes(), uvs.tobytes(), np.asarray(indices, dtype='<u4').tobytes()]
    accessors = [
        {'bufferView': i, 'componentType': 5125 if i == 3 else 5126,
         'count': len(indices) if i == 3 else len(positions), 'type': kind}
        for i, kind in enumerate(('VEC3', 'VEC3', 'VEC2', 'SCALAR'))]
    accessors[0].update(min=positions.min(axis=0).tolist(), max=positions.max(axis=0).tolist())
    gltf = {
        'asset': {'version': '2.0', 'generator': 'Thrum forest ground kit audition'},
        'buffers': [{'uri': f'{name}.bin', 'byteLength': sum(map(len, data))}],
        'bufferViews': [{'buffer': 0, 'byteOffset': sum(map(len, data[:i])), 'byteLength': len(blob)}
                        for i, blob in enumerate(data)],
        'accessors': accessors,
        'meshes': [{'primitives': [{'attributes': {'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2}, 'indices': 3}]}],
        'nodes': [{'mesh': 0}], 'scenes': [{'nodes': [0]}], 'scene': 0,
    }
    folder.mkdir(parents=True, exist_ok=True)
    (folder/f'{name}.gltf').write_text(json.dumps(gltf, separators=(',', ':'))+'\n')
    (folder/f'{name}.bin').write_bytes(b''.join(data))
    return len(indices)//3


def grid_mesh(x0, x1, z0, z1, step, height_fn, uv_fn):
    nx, nz = round((x1-x0)/step)+1, round((z1-z0)/step)+1
    xs, zs = np.linspace(x0, x1, nx), np.linspace(z0, z1, nz)
    x, z = np.meshgrid(xs, zs)
    y = height_fn(x, z)
    e = .01
    gx = (height_fn(x+e, z)-height_fn(x-e, z))/(2*e)
    gz = (height_fn(x, z+e)-height_fn(x, z-e))/(2*e)
    n = np.stack([-gx, np.ones_like(gx), -gz], axis=-1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    positions = np.stack([x, y, z], axis=-1).reshape(-1, 3)
    uvs = np.stack(uv_fn(x, z), axis=-1).reshape(-1, 2)
    idx = np.arange(nx*nz).reshape(nz, nx)
    a, b, c, d = idx[:-1, :-1], idx[:-1, 1:], idx[1:, :-1], idx[1:, 1:]
    # Counter-clockwise seen from above (+Y): a -> c -> b, b -> c -> d.
    tris = np.stack([a, c, b, b, c, d], axis=-1).reshape(-1, 3)
    return positions, n.reshape(-1, 3), uvs, tris.reshape(-1)


def rock(centre, radii, face_dir, flatten, seed, granite, step=.045, bury=.35):
    """A jointed granite outcrop or boulder with a steep face toward `face_dir`, in world metres."""
    rng = np.random.default_rng(seed)
    n_lat, n_lon = max(12, int(math.pi*max(radii)/step)), max(24, int(2*math.pi*max(radii)/step))
    lat = np.linspace(0, math.pi, n_lat+1)
    lon = np.linspace(0, math.tau, n_lon, endpoint=False)
    th, ph = np.meshgrid(lat, lon, indexing='ij')
    d = np.stack([np.sin(th)*np.cos(ph), np.cos(th), np.sin(th)*np.sin(ph)], axis=-1)
    # Superquadric: boxy joints; flatten the top and cut a near-vertical face.
    e = .55
    sq = np.sign(d)*np.abs(d)**e
    p = sq*np.array(radii)
    f = np.array([face_dir[0], 0., face_dir[1]])
    f /= np.linalg.norm(f)
    toward = p@f
    limit = flatten*np.array(radii)[0]
    over = np.clip(toward-limit, 0, None)
    p -= over[..., None]*f
    top = .82*radii[1]
    p[..., 1] = np.where(p[..., 1] > top, top+.25*(p[..., 1]-top), p[..., 1])
    world = p+centre
    # Joint planes and the granite's own relief at its 8.192 m repeat.
    joints = sum(.05*np.tanh(8*np.sin(world@np.array(rng.normal(size=3)/1.)*rng.uniform(1.5, 3.)+rng.uniform(0, 6)))
                 for _ in range(3))
    # Relief sampled by the projection facing each direction, so steep sides carry no vertical streaks.
    blendw = np.abs(d)**4
    blendw /= blendw.sum(axis=-1, keepdims=True)
    relief = (blendw[..., 0]*granite.sample(-world[..., 2]/REPEAT, world[..., 1]/REPEAT)[2]
              + blendw[..., 1]*granite.sample(world[..., 0]/REPEAT, -world[..., 2]/REPEAT)[2]
              + blendw[..., 2]*granite.sample(world[..., 0]/REPEAT, world[..., 1]/REPEAT)[2])
    radial = np.where(np.linalg.norm(p, axis=-1, keepdims=True) > 1e-6, p/np.maximum(
        np.linalg.norm(p, axis=-1, keepdims=True), 1e-6), d)
    world = world+radial*(joints[..., None]+.035*(relief[..., None]-.5))
    world[..., 1] -= bury
    # Smooth vertex normals from the lat-lon grid.
    def wrap(a, k):
        return np.roll(a, k, axis=1)
    du = wrap(world, -1)-wrap(world, 1)
    dv = np.concatenate([world[1:2]-world[0:1], world[2:]-world[:-2], world[-1:]-world[-2:-1]], axis=0)
    normal = np.cross(du, dv)
    normal /= np.maximum(np.linalg.norm(normal, axis=-1, keepdims=True), 1e-9)
    outward = np.sum(normal*(world-world.mean(axis=(0, 1))), axis=-1) < 0
    normal[outward] *= -1
    positions, normals, uvs, indices = [], [], [], []
    keyed = {}
    for i in range(n_lat):
        for j in range(n_lon):
            k = (j+1) % n_lon
            quad = [(i, j), (i+1, j), (i+1, k), (i, k)]
            for tri in ((quad[0], quad[1], quad[2]), (quad[0], quad[2], quad[3])):
                pts = [world[a] for a in tri]
                fn = np.cross(pts[1]-pts[0], pts[2]-pts[0])
                if np.linalg.norm(fn) < 1e-12:
                    continue
                fn = fn/np.linalg.norm(fn)
                if np.dot(fn, sum(normal[a] for a in tri)) < 0:
                    tri = (tri[0], tri[2], tri[1])
                    fn = -fn
                if max(pts[0][1], pts[1][1], pts[2][1]) < -.3:
                    continue
                axis = int(np.argmax(np.abs(fn)))
                s = 1. if fn[axis] >= 0 else -1.
                for a in tri:
                    q = world[a]
                    if axis == 0:
                        uv = (-s*q[2]/REPEAT, q[1]/REPEAT)
                    elif axis == 1:
                        uv = (q[0]/REPEAT, -s*q[2]/REPEAT)
                    else:
                        uv = (s*q[0]/REPEAT, q[1]/REPEAT)
                    key = (a, axis, s)
                    if key not in keyed:
                        keyed[key] = len(positions)
                        positions.append(q)
                        normals.append(normal[a])
                        uvs.append(uv)
                    indices.append(keyed[key])
    return np.array(positions), np.array(normals), np.array(uvs), indices


# ---------- cover placement

# Plants a clump and the clump's spread in metres (one standard deviation).
CLUMP = {
    'hair-grass': (9, .3), 'woodrush': (8, .25), 'fescue': (12, .22), 'wood-sorrel': (30, .32),
    'bilberry': (20, .45), 'spruce-seedling': (1, 0.), 'twig-cone-litter': (3, .5),
}
# The ground's detail relief: the scans' own normals, deepened so litter and moss read at standing height.
RELIEF = 1.6
GAIN = {'moss': 2.2}  # moss cushions: the scan's normals deepened further than the litter's
SCALE = {'spruce-seedling': (1.3, 2.0)}  # seedlings of a few years, knee-high at most
DENSITY = {  # plants a square metre where the form's materials are fully present
    'hair-grass': 2.0, 'woodrush': 1.0, 'fescue': 3.0, 'wood-sorrel': 9.0, 'bilberry': 5.5,
    'spruce-seedling': .4, 'twig-cone-litter': 1.5,
}


OUTER = 13.
SKIRT_RATE = .35


def ground_y(x, z):
    """The patch surface inside the patch, the litter skirt outside it."""
    edge = np.clip(np.maximum(np.abs(x), np.abs(z))-HALF, 0, None)
    return height(np.clip(x, -HALF, HALF), np.clip(z, -HALF, HALF))-.004*edge


def plant(cover, output_seed):
    rng = np.random.default_rng(output_seed)
    instances = {}
    record = {}
    for index, (name, form) in enumerate(cover.items()):
        homes = [MATERIALS.index(m) for m in form['materials']]
        rate = DENSITY[name]
        # Colonies: parents scattered over the patch, each with a clump of plants around it.
        per_clump, radius = CLUMP[name]
        parents = rng.poisson(rate*(2*OUTER)**2*1.8/per_clump)
        px = rng.uniform(-OUTER, OUTER, parents)
        pz = rng.uniform(-OUTER, OUTER, parents)
        # Beyond the patch the cover thins to proof context on the litter skirt.
        near = (np.abs(px) < HALF)&(np.abs(pz) < HALF)
        held = near|(rng.uniform(0, 1, parents) < SKIRT_RATE)
        px, pz = px[held], pz[held]
        parents = len(px)
        sizes = rng.poisson(per_clump, parents) if per_clump > 1 else np.ones(parents, dtype=np.int64)
        x = np.repeat(px, sizes)+rng.normal(0, radius, sizes.sum())
        z = np.repeat(pz, sizes)+rng.normal(0, radius, sizes.sum())
        inside = (np.abs(x) < OUTER)&(np.abs(z) < OUTER)
        x, z = x[inside], z[inside]
        count = len(x)
        w = masks(x, z)
        total = w.sum(axis=0)
        home = sum(w[k] for k in homes)/total
        # Patchy, clustered habit; nothing in the runnel's cobbles, on the outcrop or against the trunk.
        cluster = smoothstep(.22, .6, fbm(x, z, 1.3, SEED+100+index))
        face, along = outcrop_frame(x, z)
        clear = (np.hypot(x-TRUNK[0], z-TRUNK[2]) > .45)&~((face < .15)&(np.abs(along) < 1.9))
        for tx, _, tz, *_ in context_trees():
            clear &= np.hypot(x-tx, z-tz) > .5
        clear &= w[3]/total < .08  # nothing on the runnel's cobbles, cones included
        clear &= w[4]/total < .08  # nothing roots in the bare granite slab
        keep = rng.uniform(0, 1, count) < np.clip(home, 0, 1)*cluster*(1/1.8)*2.2
        keep &= clear
        x, z = x[keep], z[keep]
        y = ground_y(x, z)-.006
        low, high = SCALE.get(name, (.75, 1.25))
        scale = rng.uniform(low, high, len(x))
        yaw = rng.uniform(0, 360, len(x))
        instances[name] = [[round(float(a), 3), round(float(b), 4), round(float(c), 3), round(float(s), 3),
                            round(float(t), 1)] for a, b, c, s, t in zip(x, y, z, scale, yaw)]
        patch = int(((np.abs(x) < HALF)&(np.abs(z) < HALF)).sum())
        record[name] = {'instances': patch, 'per_m2_over_patch': round(patch/(2*HALF)**2, 3),
                        'auditioned_density_per_m2': rate, 'skirt_context_instances': len(x)-patch}
    return instances, record


EYE = 1.66


def ground(x, z):
    return float(height(np.array([x]), np.array([z]))[0])


def views():
    def view(ex, ez, tx, tz, fov, eye=EYE, lift=0.):
        return {'eye': [ex, round(ground(ex, ez)+eye, 3), ez],
                'target': [tx, round(ground(tx, tz)+lift, 3), tz], 'fov_degrees': fov}
    face = np.array([-.78, .62])/np.hypot(.78, .62)
    fx, fz = OUTCROP[0]+3.6*face[0], OUTCROP[2]+3.6*face[1]
    return {
        'down': view(-.7, 3.5, .1, 1.5, 58),
        'along': view(-5.2, 4.9, 4.0, -3.4, 58, lift=.6),
        'transition': view(.9, 3.6, 1.15, 1.9, 34),
        'face': view(round(fx, 3), round(fz, 3), OUTCROP[0], OUTCROP[2], 58, lift=.55),
        'slab': view(-.4, .6, 1.2, -1.2, 50),
        # Reviewer's overview of the whole patch from above, not a T2 inspection view.
        'overview': {'eye': [0., 13., 9.5], 'target': [0., 0., -.6], 'fov_degrees': 58},
    }


def walk():
    """Keys [seconds, x, y, z, pitch, yaw]: 1.2 m/s from the south-west corner toward the outcrop."""
    start, end = np.array([-5.3, 5.1]), np.array([2.2, -.9])
    length = float(np.linalg.norm(end-start))
    d = (end-start)/length
    keys = []
    duration = length/1.2
    for k in range(13):
        f = k/12
        p = start+(end-start)*f
        sway = .14*math.sin(f*math.tau*1.5)
        yaw = math.atan2(d[0], -d[1])+sway
        pitch = -.48+.12*f
        keys.append([round(1.0+duration*f, 3), round(float(p[0]), 3), round(ground(p[0], p[1])+EYE, 3),
                     round(float(p[1]), 3), round(pitch, 4), round(yaw, 4)])
    keys.insert(0, [0.0]+keys[0][1:])
    keys.append([round(keys[-1][0]+2.0, 3)]+keys[-1][1:])
    return keys


def context_trees():
    """Proof-context stand trees around the patch, and the one whose trunk stands in it."""
    rng = np.random.default_rng(SEED+9)
    trees = [[float(TRUNK[0]), round(ground(TRUNK[0], TRUNK[2])-.05, 3), float(TRUNK[2]), 1.0, 40.0]]
    while len(trees) < 16:
        a, r = rng.uniform(0, math.tau), rng.uniform(8.5, 19.)
        x, z = r*math.cos(a), r*math.sin(a)
        if any(math.hypot(x-t[0], z-t[2]) < 4.5 for t in trees):
            continue
        trees.append([round(x, 3), round(ground(np.clip(x, -HALF, HALF), np.clip(z, -HALF, HALF))-.06, 3),
                      round(z, 3), round(float(rng.uniform(.8, 1.05)), 3), round(float(rng.uniform(0, 360)), 1)])
    return [[float(v) for v in t] for t in trees]


def main():
    argv = sys.argv[sys.argv.index('--')+1:]
    kit, output, scene_path = Path(argv[0]), Path(argv[1]), Path(argv[2])
    (output/'textures').mkdir(parents=True, exist_ok=True)
    materials = [Material(kit, name) for name in MATERIALS]
    draws, tiles = [], {}
    # One roughness for all the ground, the litter's: a constant per tile would outline each tile in the
    # sky's reflection wherever one tile's mean differed from its neighbour's.
    ground_roughness = materials[0].stats['roughness_mean']
    coverage_total = np.zeros(len(MATERIALS))
    cover = json.loads((kit/'cover.json').read_text())
    instances, planted = plant(cover, SEED+1)
    occlusion = occlusion_field(cover, instances)
    for i in range(3):
        for j in range(3):
            x0, z0 = -HALF+TILE*i, -HALF+TILE*j
            name = f'ground-{i}{j}'
            positions, normals, uvs, indices = grid_mesh(
                x0, x0+TILE, z0, z0+TILE, .1, height, lambda x, z: (x/TILE, -z/TILE))
            tris = write_gltf(output/'meshes', name, positions, normals, uvs, indices)
            roughness, coverage = bake_tile(materials, x0, z0, output, name, occlusion)
            coverage_total += coverage/9
            tiles[name] = {'triangles': tris, 'roughness_mean': round(roughness, 4),
                           'coverage': {m: round(float(c), 4) for m, c in zip(MATERIALS, coverage)}}
            draws.append({'mesh': f'meshes/{name}', 'texture': f'textures/{name}-colour',
                          'detail': f'textures/{name}-surface', 'repeat_m': TILE, 'strength': RELIEF,
                          'roughness': ground_roughness, 'at': [0, 0, 0], 'scale': 1, 'yaw': 0})
            print(name, json.dumps(tiles[name]), flush=True)
    granite = materials[MATERIALS.index('granite-face')]
    rocks = {}
    for name, centre, radii, face, flatten, seed, bury in (
            ('granite-outcrop', OUTCROP+np.array([0, 0, 0]), (1.45, 1.25, 1.0), (-.78, .62), .45, 3, .35),
            ('granite-boulder', np.array([-4.3, 0., 2.6]), (.42, .34, .36), (.6, .8), .7, 5, .17)):
        p, n, uv, idx = rock(centre, radii, face, flatten, seed, granite, bury=bury)
        tris = write_gltf(output/'meshes', name, p, n, uv, idx)
        rocks[name] = {'triangles': tris, 'height_m': round(float(p[:, 1].max()), 3)}
        draws.append({'mesh': f'meshes/{name}', 'texture': 'textures/granite-face-colour',
                      'detail': 'textures/granite-face-surface', 'repeat_m': REPEAT, 'strength': 1.0,
                      'roughness': granite.stats['roughness_mean'], 'at': [0, 0, 0], 'scale': 1, 'yaw': 0})
        print(name, json.dumps(rocks[name]), flush=True)
    # The litter continues beyond the patch at its own repeat, a little lower so the patch edge never fights it.
    litter = materials[0]
    positions, normals, uvs, indices = grid_mesh(-40, 40, -40, 40, 1.0, lambda x, z: np.where(
        (np.abs(x) < HALF-.05)&(np.abs(z) < HALF-.05), -.3, height(np.clip(x, -HALF, HALF), np.clip(z, -HALF, HALF))
        - .004*np.clip(np.maximum(np.abs(x), np.abs(z))-HALF, 0, None)), lambda x, z: (x/REPEAT, -z/REPEAT))
    write_gltf(output/'meshes', 'litter-skirt', positions, normals, uvs, indices)
    draws.append({'mesh': 'meshes/litter-skirt', 'texture': 'textures/needle-litter-colour',
                  'detail': 'textures/needle-litter-surface', 'repeat_m': REPEAT, 'strength': RELIEF,
                  'roughness': litter.stats['roughness_mean'], 'at': [0, 0, 0], 'scale': 1, 'yaw': 0})
    plants = [{'form': name, 'mesh': f'meshes/{name}', 'texture': f'textures/{name}',
               'mask': f'textures/{name}-wind', 'instances': instances[name]} for name in cover]
    scene = {
        'about': 'FOREST-ASSETS WP7 audition patch; generated by forest-ground-kit-source/patch.py',
        'patch_half_m': HALF, 'trunk': TRUNK.tolist(), 'outcrop': OUTCROP.tolist(),
        'draws': draws, 'plants': plants, 'context_trees': context_trees(),
        'views': views(), 'walk': walk(),
    }
    scene_path.write_text(json.dumps(scene, separators=(',', ':'))+'\n')
    summary = {'tiles': tiles, 'rocks': rocks, 'cover': planted,
               'coverage': {m: round(float(c), 4) for m, c in zip(MATERIALS, coverage_total)}}
    (output/'patch.json').write_text(json.dumps(summary, indent=1)+'\n')
    print(json.dumps(summary['cover']), json.dumps(summary['coverage']), flush=True)


main()
