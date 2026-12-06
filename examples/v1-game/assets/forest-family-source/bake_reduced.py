"""Decimate individual needles without moving the branch systems that carry them."""

import json

import numpy as np

from bake import Mesh, write_json
from bake_views import CROWNS, streams


def spread_blade(points, scale):
    # Widen at the middle of the needle rather than lengthening its tip.
    # This recovers coverage while keeping the outline anchors in place.
    axis = points[2]-points[0]
    axis2 = float(axis @ axis)
    q = points[1]-points[0]
    radial = q-axis*(float(q @ axis)/axis2)
    result = points.copy()
    result[1] += radial*(scale-1)
    return result


def emit_needles(mesh, positions, normals, uvs, pairs, selected, width):
    for i in np.flatnonzero(selected):
        a, b = pairs[i]
        # WP4 emits the same attachment and tip on both sides of each blade.
        # Order the second triangle from its own root toward its own tip.
        p, q = positions[a], positions[b][[0, 2, 1]]
        if not (np.array_equal(p[0], q[0]) and np.array_equal(p[2], q[2])):
            raise ValueError(f'needle {i} no longer shares a root and a tip')
        if np.linalg.norm(p[2]-p[0]) > 1e-8:
            p = spread_blade(p, width[i])
            q = spread_blade(q, width[i])[[0, 2, 1]]
        else:
            q = positions[b]
        mesh.tri(p, uvs[a], normals[a])
        mesh.tri(q, uvs[b], normals[b])


def reduce_crown(source, output, name, master):
    positions, normals, uv, faces = streams(source/'meshes', f'{name}-geometry')
    pairs = faces.reshape(-1, 2, 3)
    tips = [v['geometry'] for k, v in master['landmarks'].items() if k != 'root']
    points = positions[pairs]
    featured = np.zeros(len(pairs), dtype=bool)
    for tip in tips:
        delta = np.linalg.norm(points-np.asarray(tip['point']), axis=-1)
        featured |= (delta < .00002).any(axis=(1, 2))
    n = np.arange(len(pairs), dtype=np.uint32)
    # Choose one needle per three along each shoot, with a different
    # radial phase in successive groups to avoid a striped angular bias.
    group = n//3
    pick = ((group*1664525+1013904223) >> 29) % 3
    keep = (n%3 == pick)
    width = np.where(featured, 1., 2.45)
    reduced = Mesh()
    emit_needles(reduced, positions, normals, uv, pairs, keep | featured, width)
    count = reduced.write(output/'meshes', f'{name}-reduced')
    if not .30 <= count/len(faces) <= .37:
        raise ValueError(f'{name}: unexpected reduction ratio')
    return {'triangles': count, 'compared_to': len(faces)}


def bake_reduced(source, output):
    master = json.loads((source/'crown-landmarks.json').read_text())
    report = {name: reduce_crown(source, output, name, master[name]) for name in CROWNS}
    write_json(output/'reduced-inventory.json', report)
