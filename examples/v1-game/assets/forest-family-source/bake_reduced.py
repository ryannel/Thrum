"""Thin crowded needles while retaining the reach and spread of sparse sprays."""

import json

import numpy as np

from bake import Mesh, write_json
from bake_views import CROWNS, streams


# Group only needles that start and end in the same small volumes. The
# endpoints distinguish needles that grow in different directions. At the
# proving-ground crown size, a cell edge is about 1.5 screen pixels.
NEEDLE_CELL_M = .05


def select_needles(attachments, ends):
    endpoints = np.concatenate((attachments, ends), axis=1)
    cells = np.floor(endpoints / NEEDLE_CELL_M).astype(np.int32)
    reach2 = ((ends - attachments)**2).sum(axis=1)
    # Keep the longest blade and the one with endpoints farthest from it.
    # This retains the local spread of a spray even in groups of similar blades.
    by_reach = np.argsort(-reach2, kind='stable')
    _, longest, group = np.unique(cells[by_reach], axis=0, return_index=True, return_inverse=True)
    offsets = endpoints[by_reach] - endpoints[by_reach[longest[group]]]
    separation2 = (offsets**2).sum(axis=1)
    by_spread = np.lexsort((by_reach, -separation2, group))
    _, widest = np.unique(group[by_spread], return_index=True)
    return by_reach[np.concatenate((longest, by_spread[widest]))]


def reduce_crown(source, output, name, master):
    positions, normals, uv, faces = streams(source/'meshes', f'{name}-geometry')
    pairs = faces.reshape(-1, 2, 3)
    tips = [v['geometry'] for k, v in master['landmarks'].items() if k != 'root']
    points = positions[pairs]
    featured = np.zeros(len(pairs), dtype=bool)
    for tip in tips:
        delta = np.linalg.norm(points-np.asarray(tip['point']), axis=-1)
        featured |= (delta < .00002).any(axis=(1, 2))
    first = points[:, 0]
    second = points[:, 1]
    if not (np.array_equal(first[:, 0], second[:, 0]) and
            np.array_equal(first[:, 2], second[:, 1])):
        raise ValueError(f'{name}: source blade pairs no longer share attachments and tips')
    keep = featured
    keep[select_needles(first[:, 0], first[:, 2])] = True
    reduced = Mesh()
    for indices in faces[np.repeat(keep, 2)]:
        reduced.tri(positions[indices], uv[indices], normals[indices])
    count = reduced.write(output/'meshes', f'{name}-reduced')
    if not 0 < count < len(faces):
        raise ValueError(f'{name}: expected fewer needle triangles than full geometry')
    return {'triangles': count, 'compared_to': len(faces)}


def bake_reduced(source, output):
    master = json.loads((source/'crown-landmarks.json').read_text())
    report = {name: reduce_crown(source, output, name, master[name]) for name in CROWNS}
    write_json(output/'reduced-inventory.json', report)
