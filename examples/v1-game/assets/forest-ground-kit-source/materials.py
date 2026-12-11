"""Synthesize the six ground-kit materials from their pinned CC0 scans.

/opt/homebrew/bin/blender --background --factory-startup --threads 1 --python-exit-code 1 \
    --python materials.py -- <library> <output> [material ...]

Each material is one periodic 4096 x 4096 tile at 2 mm a texel, so it repeats every 8.192 m. The tile is
synthesised from the scan by height-blended random placements (offset and rotation) on a periodic
1.024 m lattice, so the scan's own repeat never shows. Writes for each material:

- `textures/<name>-colour.png`: sRGB base colour, alpha 255.
- `textures/<name>-surface.linear.png`: R and G the tangent-space normal X and Y with +X along +U and
  +Y along +V (texel rows increase with V), coded as 128 + 127 * component; B the height for blending
  (0 low, 255 high); A the perceptual roughness.
- `<name>.json`: measured means of the written products.
"""
import json
import math
from pathlib import Path
import sys

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import imageio  # noqa: E402

SIZE = 4096
TEXEL_M = .002
CELLS = 8
SEED = 70700

# Target linear albedo mean and the saturation kept before the per-channel gain.
GRADE = {
    'needle-litter': ((.096, .066, .042), .85),
    'moss': ((.050, .063, .025), .72),
    'damp-soil': ((.056, .044, .031), .9),
    'river-cobble': ((.150, .138, .118), .65),
    'granite-face': ((.132, .128, .118), .40),
    'scree': ((.145, .133, .114), .55),
}
CONTRAST = {'moss': 1.6, 'damp-soil': 1.3}
# How strongly the scan's height decides which placement shows at a lattice blend.
HEIGHT_BLEND = {
    'needle-litter': .9, 'moss': .7, 'damp-soil': .6, 'river-cobble': 1.4, 'granite-face': .8, 'scree': 1.3,
}


def resample(image, factor):
    """Area-resample a periodic image by `factor` source texels per output texel."""
    h, w, c = image.shape
    out_h, out_w = round(h/factor), round(w/factor)
    # Box-filter in frequency-safe steps, then sample bilinearly on the periodic grid.
    while factor >= 2.:
        image = .25*(image[0::2, 0::2]+image[1::2, 0::2]+image[0::2, 1::2]+image[1::2, 1::2])
        factor /= 2.
    h, w, _ = image.shape
    y = (np.arange(out_h)+.5)*h/out_h-.5
    x = (np.arange(out_w)+.5)*w/out_w-.5
    return bilinear(image, *np.meshgrid(x, y))


def bilinear(image, x, y):
    h, w, _ = image.shape
    x0, y0 = np.floor(x), np.floor(y)
    fx, fy = (x-x0)[..., None], (y-y0)[..., None]
    x0 = x0.astype(np.int64) % w
    y0 = y0.astype(np.int64) % h
    x1, y1 = (x0+1) % w, (y0+1) % h
    top = image[y0, x0]*(1-fx)+image[y0, x1]*fx
    bottom = image[y1, x0]*(1-fx)+image[y1, x1]*fx
    return top*(1-fy)+bottom*fy


def prepare(library, material):
    inputs = {role: imageio.load(library/value['path']) for role, value in material['inputs'].items()}
    colour = imageio.srgb_to_linear(inputs['colour'][..., :3])
    normal = inputs['normal'][..., :2]*2.-1.
    # Scans are OpenGL normal maps (+Y toward the top row); Thrum's detail slot has +Y along +V.
    normal[..., 1] *= -1.
    # A tiling ground has no mean slope.
    normal -= normal.reshape(-1, 2).mean(axis=0)
    height = inputs['height'][..., :1]
    height = (height-height.min())/max(1e-6, float(np.ptp(height)))
    rough = inputs['rough'][..., :1]
    stack = np.concatenate([colour, normal, height, rough], axis=-1)
    return stack, inputs['colour'].shape[1]


def grade(stack, target, saturation, contrast=1.):
    colour = stack[..., :3]
    luminance = (colour @ np.array([.2126, .7152, .0722]))[..., None]
    colour = luminance+saturation*(colour-luminance)
    # Deepen the scan's own tonal structure where it is too flat to read at standing height.
    mean = colour.reshape(-1, 3).mean(axis=0)
    colour = mean+contrast*(colour-mean)
    gain = np.array(target)/colour.reshape(-1, 3).mean(axis=0)
    stack[..., :3] = np.clip(colour*gain, 0, None)


def synthesize(stack, rng, height_blend):
    """Fill a SIZE tile from `stack` (already at 2 mm a texel) by periodic height-blended placements."""
    cell = SIZE//CELLS
    angles = rng.uniform(0., math.tau, (CELLS, CELLS))
    offsets = rng.uniform(0., 1., (CELLS, CELLS, 2))*np.array(stack.shape[1::-1])
    jitter = rng.uniform(-.18, .18, (CELLS, CELLS, 2))*cell
    out = np.empty((SIZE, SIZE, stack.shape[-1]), dtype=np.float32)
    xs = np.arange(SIZE, dtype=np.float64)+.5
    strip = 128
    for top in range(0, SIZE, strip):
        y = np.arange(top, top+strip, dtype=np.float64)+.5
        px, py = np.meshgrid(xs, y)
        gx, gy = px/cell-.5, py/cell-.5
        ix, iy = np.floor(gx).astype(np.int64), np.floor(gy).astype(np.int64)
        candidates = []
        for dy in (0, 1):
            for dx in (0, 1):
                cx, cy = (ix+dx) % CELLS, (iy+dy) % CELLS
                centre_x = (ix+dx+.5)*cell+jitter[cy, cx, 0]
                centre_y = (iy+dy+.5)*cell+jitter[cy, cx, 1]
                tent = np.clip(1-np.abs(gx-(ix+dx)), 0, 1)*np.clip(1-np.abs(gy-(iy+dy)), 0, 1)
                a = angles[cy, cx]
                c, s = np.cos(a), np.sin(a)
                rx, ry = px-centre_x, py-centre_y
                sx = c*rx-s*ry+offsets[cy, cx, 0]
                sy = s*rx+c*ry+offsets[cy, cx, 1]
                sample = bilinear(stack, sx, sy)
                # Gradients turn with the placement: out = R^T * source.
                nx, ny = sample[..., 3].copy(), sample[..., 4].copy()
                sample[..., 3] = c*nx+s*ny
                sample[..., 4] = -s*nx+c*ny
                candidates.append((tent, sample))
        score = np.stack([t*1.6+height_blend*smp[..., 5] for t, smp in candidates])
        best = score.max(axis=0)
        weights = np.clip(score-(best-.22), 0, None)
        weights *= np.stack([np.clip(t*4, 0, 1) for t, _ in candidates])
        weights /= weights.sum(axis=0, keepdims=True)+1e-9
        out[top:top+strip] = sum(w[..., None]*smp for w, (_, smp) in zip(weights, candidates))
    return out


def write(output, name, tile, material):
    colour = imageio.to_u8(imageio.linear_to_srgb(tile[..., :3]))
    alpha = np.full(colour.shape[:2]+(1,), 255, dtype=np.uint8)
    normal = tile[..., 3:5]
    z = np.sqrt(np.clip(1-(normal**2).sum(-1, keepdims=True), 0, 1))
    normal = normal/np.maximum(1., np.sqrt((normal**2).sum(-1, keepdims=True)+z**2))
    surface = np.concatenate([
        np.clip(np.rint(128+127*normal), 1, 255).astype(np.uint8),
        imageio.to_u8(tile[..., 5:6]),
        imageio.to_u8(tile[..., 6:7]),
    ], axis=-1)
    textures = output/'textures'
    textures.mkdir(parents=True, exist_ok=True)
    imageio.png(textures/f'{name}-colour.png', np.concatenate([colour, alpha], axis=-1))
    imageio.png(textures/f'{name}-surface.linear.png', surface)
    linear = imageio.srgb_to_linear(colour/255.).reshape(-1, 3).mean(axis=0)
    stats = {
        'size_px': SIZE, 'texel_m': TEXEL_M, 'repeat_m': SIZE*TEXEL_M,
        'albedo_linear_mean': [round(float(v), 4) for v in linear],
        'albedo_srgb_mean': [round(float(v), 1) for v in colour.reshape(-1, 3).mean(axis=0)],
        'roughness_mean': round(float(surface[..., 3].mean()/255), 4),
        'height_mean': round(float(surface[..., 2].mean()/255), 4),
        'source': material['asset'],
    }
    (output/f'{name}.json').write_text(json.dumps(stats, indent=1)+'\n')
    return stats


def main():
    argv = sys.argv[sys.argv.index('--')+1:]
    library, output = Path(argv[0]), Path(argv[1])
    wanted = argv[2:]
    kit = json.loads((HERE/'inputs.json').read_text())
    for index, (name, material) in enumerate(kit['materials'].items()):
        if wanted and name not in wanted:
            continue
        stack, width = prepare(library, material)
        factor = TEXEL_M/(material['source_tile_m']/width)
        stack = resample(stack, factor).astype(np.float32)
        target, saturation = GRADE[name]
        grade(stack, target, saturation, CONTRAST.get(name, 1.))
        tile = synthesize(stack, np.random.default_rng(SEED+index), HEIGHT_BLEND[name])
        stats = write(output, name, tile, material)
        print(name, json.dumps(stats), flush=True)


main()
