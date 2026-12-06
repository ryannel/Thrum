"""Bake unlit, coverage-bearing octahedral crown views from the WP4 geometry.

Run with Blender's Python. This keeps the retained WP4 authoring recipe and
products unchanged. Blender's BVH gives the first visible surface per ray.
"""

import argparse
import itertools
import json
from pathlib import Path
import sys

import numpy as np
from mathutils.bvhtree import BVHTree

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent/'forest-crowns-source'))
from bake import png, write_json

TILE = 256
GUARD = 4
STRIDE = TILE + 2*GUARD
COLUMNS = 6
UP = np.array([0., 1., 0.])
VIEWS = {'skyline': (0, 0, 2), 'overlook': (0, 1, 1)}
CROWNS = ('close-spruce', 'shoulder-fir')


def topology():
    """Split each octahedron face into four, sharing all edges and corners."""
    axes = np.eye(3, dtype=int)
    verts, triangles = [], []
    for signs in itertools.product((-1, 1), repeat=3):
        a, b, c = axes*np.array(signs)[:, None]
        if np.dot(a, np.cross(b, c)) < 0:
            b, c = c, b
        ab, bc, ca = a+b, b+c, c+a
        for face in ((2*a, ab, ca), (2*b, bc, ab), (2*c, ca, bc), (ab, bc, ca)):
            indices = []
            for p in face:
                key = tuple(map(int, p))
                if key not in verts:
                    verts.append(key)
                indices.append(verts.index(key))
            triangles.append(indices)
    return verts, triangles


def unit(x):
    return x/np.linalg.norm(x)


def streams(folder, name):
    """Load the retained bake's four glTF streams without retessellating."""
    meta = json.loads((folder/f'{name}.gltf').read_text())
    reference, = meta['buffers']
    payload = (folder/reference['uri']).read_bytes()
    chunks = [memoryview(payload)[at:at+size] for at, size in
              ((v['byteOffset'], v['byteLength']) for v in meta['bufferViews'])]
    return [np.frombuffer(blob, dtype).reshape(-1, n)
            for blob, dtype, n in zip(chunks, ('<f4', '<f4', '<f4', '<u4'), (3, 3, 2, 3))]


def pixels(path):
    # The retained baker emits filter-0 RGBA PNG. Read those exact bytes, without
    # applying Blender's image colour management or flipping the row origin.
    import struct
    import zlib
    data = path.read_bytes()
    width, height = struct.unpack_from('>2I', data, 16)
    payload = bytearray()
    at = 8
    while at < len(data):
        size, tag = struct.unpack_from('>I4s', data, at)
        if tag == b'IDAT':
            payload.extend(data[at+8:at+8+size])
        at += size+12
    raw = np.frombuffer(zlib.decompress(payload), dtype=np.uint8).reshape(height, 1+4*width)
    if np.any(raw[:, 0]):
        raise ValueError(f'{path} is not a filter-0 image')
    return raw[:, 1:].reshape(height, width, 4)


class Master:
    def __init__(self, source, name):
        self.wood, self.foliage = [streams(source/'meshes', f'{name}-{part}')
                                  for part in ('wood', 'geometry')]
        p, _, _, t = self.wood
        q, _, _, u = self.foliage
        self.points = np.concatenate((p, q))
        self.wood_count = len(t)
        self.faces = np.concatenate((t, u+len(p)))
        self.surface = BVHTree.FromPolygons(self.points.tolist(), self.faces.tolist(),
                                            all_triangles=True)
        self.colour = [pixels(source/'textures'/f'{n}.png') for n in ('crown-bark', f'{name}-geometry')]

    def project(self, view, pivot):
        right, up, eye = (np.array(view[k]) for k in ('right', 'up', 'direction'))
        near, far = view['depth_m']
        width, height = view['extent_m']
        x = ((np.arange(TILE)+.5)/TILE-.5)*width
        y = (.5-(np.arange(TILE)+.5)/TILE)*height
        origins = pivot-near*eye+x[None, :, None]*right+y[:, None, None]*up
        direction = tuple(-eye)
        def cast(offset_x, offset_y):
            translation = (right*(offset_x*width/TILE)-up*(offset_y*height/TILE))
            return [self.surface.ray_cast(tuple(origin), direction, far-near)
                    for origin in (origins+translation).reshape(-1, 3)]

        hits = cast(0., 0.)
        winner = hits.copy()
        counts = np.zeros(TILE*TILE, dtype=np.uint8)
        for ox, oy in itertools.product((-.27, .27), repeat=2):
            for i, hit in enumerate(cast(ox, oy)):
                if hit[2] is not None:
                    counts[i] += 1
                    if winner[i][2] is None or (hits[i][2] is None and hit[3] < winner[i][3]):
                        winner[i] = hit
        covered = np.array([face is not None for _, _, face, _ in winner])
        surfaces = [(p[:], face, d) for p, _, face, d in winner if face is not None]
        point, f, depth = (np.array(a) for a in zip(*surfaces))
        rgba = np.zeros((TILE*TILE, 4), dtype=np.uint8)
        data = np.zeros_like(rgba)
        indices = np.flatnonzero(covered)
        for group, mesh in enumerate((self.wood, self.foliage)):
            is_wood = f < self.wood_count
            chosen = is_wood if group == 0 else ~is_wood
            self.shade(mesh, group, point[chosen], f[chosen], depth[chosen]/(far-near),
                       indices[chosen], rgba, data, eye)
        rgba[indices, 3] = np.maximum(1, counts[indices]).astype(np.float64)*(255/4)
        return rgba.reshape(TILE, TILE, 4), data.reshape(TILE, TILE, 4), hits

    def shade(self, mesh, group, point, face, depth, at, rgba, data, eye):
        p, n, uv, tri = mesh
        v = tri[face - (self.wood_count if group else 0)]
        a, b, c = p[v].astype(np.float64).transpose(1, 0, 2)
        ab, ac, ap = b-a, c-a, point-a
        g = lambda u, w: np.einsum('ij,ij->i', u, w)
        aa, bb, cc = g(ab, ab), g(ab, ac), g(ac, ac)
        den = aa*cc-bb*bb
        s, t = (cc*g(ap, ab)-bb*g(ap, ac))/den, (aa*g(ap, ac)-bb*g(ap, ab))/den
        bary = np.stack((1-s-t, s, t), axis=1)
        normal = np.einsum('ij,ijk->ik', bary, n[v])
        normal /= np.linalg.norm(normal, axis=1)[:, None]
        # Match the full foliage material's two-sided shading. The artist
        # normal points along the needle's radial light response, which need
        # not have the same camera-facing sign as the narrow blade's winding.
        front = (np.cross(ab, ac) @ eye) >= 0
        normal[~front] *= -1
        lift = front * np.maximum(.01-normal @ eye, 0)
        normal += lift[:, None]*eye
        normal /= np.linalg.norm(normal, axis=1)[:, None]
        tex = self.colour[group]
        y, x, _ = tex.shape
        uvs = np.einsum('ij,ijk->ik', bary, uv[v])
        u, v = np.clip((uvs*(x, y)).astype(int), (0, 0), (x-1, y-1)).T
        rgba[at] = tex[v, u]
        rgba[at, 3] = 255
        data[at, :3] = np.rint((normal*.5+.5)*255).astype(np.uint8)
        data[at, 3] = np.rint(np.clip(depth, 0, 1)*255).astype(np.uint8)


def frame(points, pivot, ordinal, direction):
    eye = unit(np.array(direction, dtype=float))
    right = (unit(np.cross(UP, eye)) if abs(eye[1]) < .99
             else np.array([1., 0., 0.]))
    up = np.cross(eye, right)
    local = points-pivot
    extent = [2.*abs(local @ axis).max()*1.04+.04 for axis in (right, up)]
    along = local @ -eye
    # The near and far values are signed offsets along the eye-to-crown axis.
    depth = [float(along.min())-.025, float(along.max())+.025]
    return dict(direction=eye.tolist(), right=right.tolist(), up=up.tolist(),
                extent_m=extent, depth_m=depth,
                tile=[ordinal%COLUMNS*STRIDE+GUARD, ordinal//COLUMNS*STRIDE+GUARD, TILE, TILE])


def landmarks(view, pivot, colour, data, hits, master):
    """Retain a front bough with a second layer and an open gap between boughs."""
    x0, y0, _, _ = view['tile']
    eye = np.array(view['direction'])
    right, up = np.array(view['right']), np.array(view['up'])
    width, height = view['extent_m']
    for y, x in np.ndindex(TILE, TILE):
        if not (TILE//4 <= x < TILE*3//4 and TILE//4 <= y < TILE*3//4):
            continue
        p, _, f, _ = hits[y*TILE+x]
        if f is None or f < master.wood_count or colour[y, x, 3] != 255:
            continue
        n = data[y, x, :3]/127.5-1
        if n @ eye < .5:
            continue
        behind, _, _, _ = master.surface.ray_cast(tuple(np.array(p)-eye*.045), tuple(-eye), .9)
        if behind is not None and np.linalg.norm(np.array(behind)-np.array(p)) >= .07:
            front = [x, y]
            break
    else:
        raise ValueError('no overlapping bough found')
    covered = colour[:, :, 3] > 0
    # Projected gaps can run across a tier or between radiating boughs.
    # Require empty immediate neighbours and foliage on both sides.
    for y, x in np.ndindex(TILE, TILE):
        if not (32 <= x < TILE-32 and 32 <= y < TILE-32) or covered[y, x]:
            continue
        across = covered[y-2:y+3, x-18:x-2].any() and covered[y-2:y+3, x+3:x+19].any()
        between = covered[y-18:y-2, x-2:x+3].any() and covered[y+3:y+19, x-2:x+3].any()
        if (across or between) and not covered[y-1:y+2, x-1:x+2].any():
            gap = [x, y]
            break
    else:
        raise ValueError('no open gap found')
    plane = pivot+right*((gap[0]+.5)/TILE-.5)*width+up*(.5-(gap[1]+.5)/TILE)*height
    return {'covered_texel': [x0+front[0], y0+front[1]], 'master_front_m': tuple(p),
            'master_behind_m': tuple(behind), 'gap_texel': [x0+gap[0], y0+gap[1]],
            'gap_pivot_plane_m': plane.tolist()}


def bake(source, output, name):
    master = Master(source, name)
    directions, triangles = topology()
    dims = ((len(directions)+COLUMNS-1)//COLUMNS*STRIDE, COLUMNS*STRIDE, 4)
    colour, data = np.zeros(dims, dtype=np.uint8), np.zeros(dims, dtype=np.uint8)
    pivot = np.array([0., float(master.points[:, 1].max())*.5, 0.])
    views = []
    for i, d in enumerate(directions):
        view = frame(master.points, pivot, i, d)
        rgb, aux, hits = master.project(view, pivot)
        x, y, w, h = view['tile']
        colour[y-GUARD:y+h+GUARD, x-GUARD:x+w+GUARD] = np.pad(
            rgb, ((GUARD, GUARD), (GUARD, GUARD), (0, 0)), mode='edge')
        data[y-GUARD:y+h+GUARD, x-GUARD:x+w+GUARD] = np.pad(
            aux, ((GUARD, GUARD), (GUARD, GUARD), (0, 0)), mode='edge')
        for label, direction in VIEWS.items():
            if d == direction:
                view['landmarks'] = landmarks(view, pivot, rgb, aux, hits, master)
                view['label'] = label
        views.append(view)
    png(output/'textures'/f'{name}-views.cutout.png', colour)
    png(output/'textures'/f'{name}-view-data.linear.png', data)
    return {'pivot_m': pivot.tolist(), 'atlas_extent_px': [dims[1], dims[0]],
            'views': views, 'triangles': triangles}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index('--')+1:])
    args.output.mkdir()
    (args.output/'textures').mkdir()
    result = {name: bake(args.source, args.output, name) for name in CROWNS}
    write_json(args.output/'crown-views.json', result)


if __name__ == '__main__':
    main()
