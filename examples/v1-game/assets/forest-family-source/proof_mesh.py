"""Materialize two fixed-view atlas samples for V1's standard lit foliage draw.

This is a proof adapter only. VEGETATION's shader, view selection, blending and
motion must consume the atlas pair, not these CPU-expanded validation meshes.
"""

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from read_views import atlas_pair, entries, surface, texel
from bake import Mesh
from bake_views import CROWNS, VIEWS
from bake_fern import bake_fern
from bake_reduced import bake_reduced
from proof_ridge import bake_ridge


def proof_tile(folder, name, view, pivot, colour, data):
    mesh = Mesh()
    x0, y0, w, h = view['tile']
    dx, dy = [d*.5/n for d, n in zip(view['extent_m'], (w, h))]
    for y in range(y0, y0+h):
        for x in range(x0, x0+w):
            if texel(colour, (x, y))[3] == 0:
                continue
            p, normal = surface(view, pivot, (x, y), texel(data, (x, y)))
            # The fixed V1 camera is a long lens. Slight overlap at the footprint
            # edges avoids hairline cracks between depth-discontinuous texels.
            points = [tuple(a+sx*dx*1.04*r+sy*dy*1.04*u for a, r, u in
                            zip(p, view['right'], view['up']))
                      for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            uv = ((x+.5)/colour[0], (y+.5)/colour[1])
            # Reproduce the two-sided material's behavior after the bake
            # has oriented the authored source normal. A shading normal on
            # the visible back side must not pass through the front lift.
            back = sum(n*e for n, e in zip(normal, view['direction'])) < 0
            authored = [-v for v in normal] if back else normal
            for i, j, k in ((0, 1, 2), (0, 2, 3)):
                if back:
                    j, k = k, j
                mesh.tri((points[i], points[j], points[k]), [uv]*3, [authored]*3)
    mesh.write(folder/'meshes', f'{name}-baked-{view["label"]}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fern', type=Path)
    parser.add_argument('--reduce', type=Path)
    parser.add_argument('--store', type=Path)
    parser.add_argument('--views', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index('--')+1:])
    if args.fern:
        bake_fern(args.fern)
        return
    if args.reduce:
        bake_reduced(args.reduce, args.output)
        return
    bake_ridge(args.output)
    _, table = entries(args.store)
    views = json.loads(args.views.read_text())
    for name in CROWNS:
        crown = views[name]
        colour, data = atlas_pair(args.store, table, name, crown['atlas_extent_px'])
        for view in crown['views']:
            if view.get('label') in VIEWS:
                proof_tile(args.output, name, view, crown['pivot_m'], colour, data)


if __name__ == '__main__':
    main()
