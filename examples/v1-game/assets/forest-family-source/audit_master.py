"""Cross-check cooked atlas landmarks against fresh rays into the restored master."""

import argparse
import itertools
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import numpy as np

from bake_views import CROWNS, Master, unit
from read_views import atlas_pair, entries, require, surface, texel


def plane(view, pivot, xy, sx=0., sy=0.):
    x, y, w, h = view['tile']
    width, height = view['extent_m']
    gx, gy = xy
    return (pivot+view['right']*((gx-x+.5+sx)/w-.5)*width
            +view['up']*(.5-(gy-y+.5+sy)/h)*height)


def verify(master, raw, pivot, colour, data):
    lm = raw['landmarks']
    view = dict(raw)
    for k in ('direction', 'right', 'up'):
        view[k] = np.array(view[k])
    eye = view['direction']
    near, far = view['depth_m']

    def cast(xy, sx=0., sy=0.):
        origin = plane(view, pivot, xy, sx, sy)-eye*near
        return master.surface.ray_cast(tuple(origin), tuple(-eye), far-near)

    covered = lm['covered_texel']
    p, _, index, _ = cast(covered)
    require(index is not None and index >= master.wood_count, 'master ray missed the marked bough')
    points, normals, _, faces = master.foliage
    shade_normals = normals[faces[index-master.wood_count]]
    # The retained opaque needles use one shading normal on all three corners.
    require(np.all(shade_normals == shade_normals[0]), 'the marked needle is no longer flat-shaded')
    outward = unit(shade_normals[0])
    a, b, c = points[faces[index-master.wood_count]]
    if np.dot(np.cross(b-a, c-a), eye) < 0:
        outward = -outward
    else:
        outward = unit(outward+eye*max(.01-np.dot(outward, eye), 0.))
    decoded, normal = surface(view, pivot, covered, texel(data, covered))
    normal_error_degrees = float(np.degrees(np.arccos(np.clip(np.dot(outward, normal), -1, 1))))
    require(normal_error_degrees < .45, 'baked normal differs from the restored visible needle')
    depth_error = float(np.linalg.norm(decoded-np.array(p)))
    require(depth_error <= (far-near)/510+.0001, 'baked depth does not resolve to the visible needle')
    gap = lm['gap_texel']
    taps = [(0., 0.), *itertools.product((-.27, .27), repeat=2)]
    require(all(cast(gap, *offset)[2] is None for offset in taps), 'marked gap is not empty in the master')
    require(texel(colour, gap)[3] == 0, 'cooked coverage fills the empty master gap')
    return {'cooked_texel': covered, 'reference_triangle': index-master.wood_count,
            'master_normal': outward.tolist(), 'decoded_normal': normal,
            'normal_error_degrees': normal_error_degrees, 'depth_error_m': depth_error,
            'clear_master_rays': len(taps), 'gap_texel': gap, 'gap_coverage_u8': 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('restored', type=Path)
    parser.add_argument('receipt', type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index('--')+1:])
    table = json.loads((args.restored/'crown-views.json').read_text())
    store = args.restored/'store'
    root, entries_by_name = entries(store)
    results = {}
    for name in CROWNS:
        family = table[name]
        colour, data = atlas_pair(store, entries_by_name, name, family['atlas_extent_px'])
        master = Master(args.restored/'walking'/'delivery', name)
        results[name] = {view['label']: verify(master, view, family['pivot_m'], colour, data)
                         for view in family['views'] if 'label' in view}
    args.receipt.write_text(json.dumps({'root': root, 'master_ray_comparisons': results}, indent=2)+'\n')


if __name__ == '__main__':
    main()
