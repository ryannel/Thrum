"""Bake the second walking delivery, keeping the WP4 spruce and bark byte-exact.

Reuse the first recipe's bough, projection and mesh helpers. Keep its crown
assembly intact so the WP4 and skyline recipes retain their source hashes.
"""
import json
import math
from pathlib import Path
import random
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bake


def bend(root, heading, reach, pitch, arch, breadth, elbow, curtain=1.):
    side = (-heading[2], 0., heading[0])

    def branch(s, w, v):
        turn = reach*(w*breadth+elbow*s*s)
        y = reach*(pitch*s-arch*math.sin(math.pi*s)+v*breadth*curtain)
        return bake.add(bake.add(bake.add(root, heading, reach*s), side, turn), bake.UP, y)

    return branch


def heading(degrees):
    angle = math.radians(degrees)
    return math.cos(angle), 0., math.sin(angle)


def branch_tube(mesh, branch, path_weights, radius, junction=None):
    ts = (0., .20, .39 if junction is None else junction, .54, .77, 1.)
    bake.tube(mesh, [branch(t, 0., 0.) for t in ts],
              [radius*((1-t)**1.39+.036) for t in ts],
              [path_weights(t) for t in ts], 6)


def fir(folder, retained, master):
    name = 'shoulder-fir'
    wood, full, cutout = bake.Mesh(), bake.Mesh(), bake.Mesh()
    textures = folder/'textures'
    palette = master['palette']
    fork = master['fork']
    height = retained['height']
    lx, lz = retained['lean']
    rng = random.Random(retained['seed'])
    templates = [bake.needles(retained['seed'], hanging, i)
                 for i, hanging in enumerate((.52, .69, .58, .77))]
    templates.extend(bake.needles(retained['seed']+902, 0., i, fork[limb['clusters']])
                     for i, limb in enumerate(fork['limbs']))
    templates.extend(bake.needles(retained['seed']+511, 0., i, master['hanging_clusters'])
                     for i in (2, 3))
    hanging_boughs = {tuple(bough) for bough in master['hanging_boughs']}

    def weights(packet, axial):
        phase = min(1., max(0., axial/.86))
        if packet in (4, 5):
            tier, bough = fork['bough']
            base = weights((tier+3*bough)%4, fork['attachment'])
            raw = bake.add(base, bake.sub((.78, (.42, .87)[packet-4]), base), phase)
        else:
            raw = (.36+.42*phase, (.42, .62, .76, .9)[packet%4]*(.24+.76*phase))
        return tuple(round(15*w)/15 for w in raw)

    rgba, wind, cards = bake.mini_packets(templates, palette, weights, True)
    # Discard the unused lower atlas rows without resizing a single tile.
    # remap_v is an exact power of two, so texture/mask samples stay paired.
    height_used = (wind.nonzero()[0].max().item()+1)
    atlas_height = 1 << (height_used-1).bit_length()
    remap_v = len(wind)//atlas_height
    rgba, wind = rgba[:atlas_height], wind[:atlas_height]
    cards = [[tuple((point, (u, v*remap_v)) for point, (u, v) in card) for card in packet]
             for packet in cards]
    bake.png(textures/f'{name}-cutout.cutout.png', rgba)
    bake.png(textures/f'{name}-cutout-wind.linear.png', wind)
    rgb, lut_mask = bake.lut(palette)
    bake.png(textures/f'{name}-geometry.png', rgb)
    bake.png(textures/f'{name}-geometry-wind.linear.png', lut_mask)

    def stem(y):
        t = y/height
        return lx*t*t+.06*math.sin(y*1.15)*t, y, lz*t*t

    ys = [0., .12, .35]+[height*i/25 for i in range(1, 26)]
    bake.tube(wood, [stem(y) for y in ys],
              [retained['trunk_radius']*((1-y/height)**1.39+.015)+.07*math.exp(-y*10)
               for y in ys],
              [(.88*(y/height)**1.3, 0.) for y in ys], 19, trunk_height=height)
    for j in range(6):
        theta = math.tau*j/6+rng.uniform(-.31, .31)
        dx, dz = math.cos(theta), math.sin(theta)
        reach = rng.uniform(.34, .74)
        bake.tube(wood, [(.12*dx, .22, .12*dz), (.57*reach*dx, .065, .57*reach*dz),
                         (reach*dx, 0., reach*dz)], [.105, .062, .008], [(0., 0.)]*3, 6)

    def emit(branch, packet, label=None):
        pieces, _ = templates[packet]
        first_card = len(cutout.rows)
        step = .001
        for piece in pieces:
            points = [branch(*p) for p in piece.corners]
            # Inverse transpose of the local three axes, including the branch's
            # curvature and the across/vertical breadth.
            p = piece.corners[0]
            x, side, up = [bake.sub(branch(*[v+(step if i == axis else 0)
                                            for i, v in enumerate(p)]), points[0])
                           for axis in range(3)]
            nx, ns, ny = piece.normal
            n = bake.unit(bake.add(bake.add(bake.scale(bake.cross(up, side), nx),
                                            bake.cross(x, up), ns), bake.cross(side, x), ny))
            full.tri(points, [bake.slot(*weights(packet, v[0]), piece.shade+.17*ny)
                              for v in piece.corners], [n]*3)

        for card in cards[packet]:
            for tri in ((0, 1, 2), (0, 2, 3)):
                p = [branch(*card[k][0]) for k in tri]
                n = bake.unit(bake.cross(bake.sub(p[1], p[0]), bake.sub(p[2], p[0])))
                cutout.tri(p, [card[k][1] for k in tri], [n]*3)

        if label:
            p, piece = max(((p, piece) for piece in pieces for p in piece.corners),
                           key=lambda pair: pair[0][0])
            rg = [round(w*255) for w in weights(packet, p[0])]
            point = branch(*p)
            rows, cols, _ = wind.shape
            terminals = [row for row in cutout.rows[first_card:]
                         if wind[int(row[-1]*rows), int(row[-2]*cols), :2].tolist() == rg]
            cut = min(terminals, key=lambda row: math.dist(point, row[:3]))
            landmarks[label] = {
                'geometry': {'point': point, 'rg': rg,
                             'uv': bake.slot(*weights(packet, p[0]), piece.shade+.17*piece.normal[2])},
                'cutout': {'point': cut[:3], 'rg': rg, 'uv': cut[-2:]},
            }

    root_row = wood.rows[0]
    landmarks = {'root': {'wood': {'point': root_row[:3], 'uv': root_row[-2:], 'rg': [0, 0]}}}
    skeleton = {}
    for tier, (height_at_trunk, length, pitch, breadth, angles) in enumerate(master['tiers']):
        for j, angle in enumerate(angles):
            base_height = height_at_trunk+rng.uniform(-.22, .22)
            azimuth = angle+retained['rotation']+rng.uniform(-7., 7.)
            reach = length*rng.uniform(.78, 1.15)
            arch = rng.uniform(.055, .15)
            elbow = rng.uniform(-.21, .19)
            hanging = (tier, j) in hanging_boughs
            if hanging:
                # Old growth hangs in uneven curtains instead of widening another tier.
                reach *= (.77, .97, .87)[(tier+j)%3]
            branch = bend(stem(base_height), heading(azimuth), reach, pitch, arch,
                          breadth, elbow, curtain=1.45 if hanging else 1.)
            packet = (6+(tier+j)%2 if hanging else (tier+3*j)%4)
            basal = (.88*(base_height/height)**1.3, 0.)

            def branch_weights(t):
                blend = min(1., t/.3)
                return bake.add(basal, bake.sub(weights(packet, t), basal), blend)

            attach = fork['attachment'] if [tier, j] == fork['bough'] else None
            branch_tube(wood, branch, branch_weights, .021+.028*reach, junction=attach)
            emit(branch, packet)
            if attach is not None:
                junction = branch(attach, 0., 0.)
                skeleton = {'stem_join_m': branch(0, 0, 0), 'junction_m': junction, 'limbs': {}}
                for i, limb in enumerate(fork['limbs'], 4):
                    length_m = limb['length_m']
                    axis = heading(azimuth+limb['azimuth_offset'])
                    shoot = bend(junction, axis, length_m, limb['pitch'], limb['arch'],
                                 limb['breadth'], (-1)**i*.14, limb['curtain'])
                    branch_tube(wood, shoot, lambda t: weights(i, t), .064)
                    emit(shoot, i, limb['name'])
                    skeleton['limbs'][limb['name']] = {
                        'end_m': shoot(1., 0., 0.),
                        'stations_m': [shoot(t, 0., 0.) for t in (.38, .77)],
                    }

    return {
        'height_m': height,
        'pivot_m': [0, 0, 0],
        'mesh_triangles': {part: mesh.write(folder/'meshes', f'{name}-{part}')
                           for part, mesh in [('wood', wood), ('geometry', full), ('cutout', cutout)]},
        'landmarks': landmarks,
        'fork': skeleton,
    }


def main(folder):
    folder.mkdir()
    (folder/'meshes').mkdir()
    (folder/'textures').mkdir()
    rgb, mask = bake.bark_atlas()
    bake.png(folder/'textures'/'crown-bark.png', rgb)
    bake.png(folder/'textures'/'crown-wood-wind.linear.png', mask)
    original = json.loads((bake.HERE/'crowns.json').read_text())
    master = json.loads((bake.HERE/'shoulder-fir-v2.json').read_text())
    bake.write_json(folder/'crown-landmarks.json', {
        'close-spruce': bake.paint(folder, 'close-spruce', original['close-spruce']),
        'shoulder-fir': fir(folder, original['shoulder-fir'], master),
    })


if __name__ == '__main__':
    main(Path(sys.argv[sys.argv.index('--')+1]))
