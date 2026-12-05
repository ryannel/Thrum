#!/usr/bin/env python3
"""Bake the grouped spruce specimen and its paired cutout and explicit coverage paths."""

from pathlib import Path
import argparse
import importlib.util
import math as m
import random
import subprocess

HERE = Path(__file__).resolve().parent
SCENE = HERE.parent / 'vegetation'
SIZE = 2048
TILE = SIZE // 8
TAU = m.tau
rng = random.Random(864100)


def stand_helpers(path):
    """Reuse the proving-ground mesh writer and woody scaffold helpers."""
    spec = importlib.util.spec_from_file_location('stand_generation', path)
    if spec is None or spec.loader is None:
        raise ValueError(f'no stand generator at {path}')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def pack_texture(base, alpha_colour):
    paints = {
        'cutout-wind.linear': lambda x, y: (round(255 * (x // TILE) / 7),
                                           round(255 * (.62 + .34 * ((y % TILE) / TILE))), 0, 255),
    }
    def spray(x, y):
        r, g, b, a = alpha_colour[y % TILE][x % TILE]
        tone = (y // TILE * 5 % 7) / 6
        return (int(r * (.85 + .08 * tone)), int(g * (.89 + .08 * tone)),
                int(b * (.84 + .07 * tone)), a)
    paints['spray.cutout'] = spray
    for name, texel in paints.items():
        rows = [bytes(channel for x in range(SIZE) for channel in texel(x, y)) for y in range(SIZE)]
        base.rgba_file(name, SIZE, SIZE, rows)


def photographed_bough(master):
    """Bake the transparent unlit master into padded, bottom-rooted atlas coordinates."""
    extent=TILE-12
    source=subprocess.check_output(['ffmpeg','-v','error','-i',str(master),
        '-vf',f'scale={extent}:{extent}:flags=lanczos,format=rgba',
        '-frames:v','1','-f','rawvideo','-'])
    rows=[[(0,0,0,0) for _ in range(TILE)] for _ in range(TILE)]
    for y in range(extent):
        for x in range(extent):
            offset=((extent-1-y)*extent+x)*4
            rows[y+6][x+6]=tuple(source[offset:offset+4])
    return rows


def coverage_mesh():
    """Opaque proxy of the same coverage, in local UV space, split along the card bend."""
    rate=28
    segments=[]
    for row in range(rate):
        v=(row+.5)/rate
        inside=[BOUGH[int(v*TILE)][int((col+.5)*TILE/rate)][3]>=128
                for col in range(rate)]+[False]
        begin=None
        for col,is_in in enumerate(inside):
            if is_in and begin is None:
                begin=col
            if not is_in and begin is not None:
                x0=begin/rate
                x1=col/rate
                y0,y1=row/rate,(row+1)/rate
                p,q,r,rim=(x0,y0),(x1,y0),(x0,y1),(x1,y1)
                segments.extend([(p,q,rim),(p,rim,r)])
                begin=None
    return segments


def cutout_patches():
    """Tighten each curled patch to its alpha plus a mip-sampling guard band."""
    pad = 12
    patches = []
    for low, high in ((.015, .27), (.27, .64), (.64, .982)):
        for left, right in ((.015, .48), (.48, .985)):
            x_begin, x_end = int(left * TILE), m.ceil(right * TILE)
            y_begin, y_end = max(0, int(low * TILE)-pad), min(TILE, m.ceil(high * TILE)+pad)
            support = [x for x in range(x_begin, x_end)
                       if any(BOUGH[y][x][3] > 4 for y in range(y_begin, y_end))]
            if support:
                patches.append((max(left, (min(support)-pad)/TILE),
                                min(right, (max(support)+1+pad)/TILE), low, high))
    return patches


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

    def cluster(origin, heading, side, length, radius, h, flip):
        # Both arms use the same curled lobes. The opaque arm tessellates the
        # covered portions of each lobe instead of sampling the alpha atlas.
        tile_x = round(stem_weight(h)*7)
        tile_y = (flip+tile_x*3) % 8
        lift = unit(cross(side, heading))
        phase = .71*flip+.96*h
        roll=phase+1.6*flip
        u=add(tuple(v*m.cos(roll) for v in side),lift,m.sin(roll))
        v=cross(heading,u)
        def centre(y):
            return add(add(origin,heading,length*y),lift,length*(.24*y*y - .19*y))
        def point(x,y,z):
            return add(add(centre(y),u,radius*x),v,radius*z)
        # Inline the same shoot on two gently curled sides of the woody twig.
        # Alternate RGB, mirroring and the relative pitch independently of the viewer.
        for fan,angle in enumerate((0,.93)):
            axis=add(tuple(val*m.cos(angle) for val in u),v,m.sin(angle))
            normal=unit(add(cross(axis,heading),(0,1,0),.44))
            mirror=(flip+fan)%2
            def world(x,y):
                return add(add(centre(y),axis,radius*(x-.48)),
                           normal,length*(.13*m.sin(y*m.pi) - .12*abs(x-.48)))
            for tri in PROXY:
                pts=[world(1-x if mirror else x,y) for x,y in tri]
                needles.tri(pts,[uv(tile_x/7,.62+.33*y,.35+.60*y) for _, y in tri],[normal]*3)
            for lo, hi, low, high in PATCHES:
                left, right = (1-hi, 1-lo) if mirror else (lo, hi)
                p,q,r,t = (left,low),(right,low),(left,high),(right,high)
                for tri in ((p,q,t),(p,t,r)):
                    pts=[world(x,y) for x,y in tri]
                    cards.tri(pts,[((tile_x+(1-x if mirror else x))/8,(tile_y+y)/8)
                                   for x,y in tri],[normal]*3)
    # Open a few pockets under uneven, declining shelves of boughs. The
    # low limbs carry foliage along their wood, not just at the tips.
    tiers = (1.93, 2.45, 2.92, 3.50, 3.92, 4.42, 4.87, 5.41, 5.98, 6.50, 7.02, 7.56, 8.15, 8.60)
    branches = (4, 4, 5, 5, 6, 6, 6, 6, 6, 5, 5, 4, 4, 3)
    for whorl, (h, count) in enumerate(zip(tiers, branches)):
        for branch in range(count):
            angle=whorl*2.08+branch*TAU/count+rng.uniform(-.39,.38)
            y=h+rng.uniform(-.21,.20)
            taper=1-(h-1.6)/8.6
            width=(2.76*taper**1.14+.09)*rng.uniform(.82,1.20)
            width*=.94+.23*m.cos(angle-.68)+.17*m.cos(whorl*1.72+branch*4.2)
            live = (whorl > 2 and (whorl+3*branch)%11 != 0
                    or whorl==2 and branch!=3
                    or whorl==1 and branch in (0,2,3)
                    or whorl==0 and branch in (1,3))
            along = (m.cos(angle), 0, m.sin(angle))
            across = (-along[2], 0, along[0])
            branch_root = stem(y)
            def bow(t):
                return add(add(add(branch_root, along, width*t), across, .19*t*t), (0, 1, 0),
                           width*(-.23*m.sin(t*2.4)+(.11+.12*m.sin(angle+whorl))*t*t))
            steps = [0, .18, .38, .62, .83, 1.04]
            radius = .014+width*.016
            if live:
                tube(trunk, [bow(t) for t in steps], [max(.005, radius*(1-t*.91)) for t in steps],
                     [(stem_weight(y), .65*t) for t in steps], 6)
            # Upper boughs carry a short upright feather near the leader
            # as well as a few longer tips. Fill interior holes selectively
            # by height and azimuth without rounding off the outline.
            if live and whorl >= 9 and (whorl + branch) % 4 != 2:
                for side in (-1, 1):
                    reach = width*(.55 if side < 0 else .44)
                    heading = unit(add(add(along, across, side*.77), (0, 1, 0), .32))
                    roll = unit(add(across, (0, 1, 0), side*.62))
                    cluster(bow(.26 if side < 0 else .47), heading, roll,
                            reach, reach*.76, y, branch + side + whorl)
            for j, t in enumerate((.39, .66, .90) if whorl<7 else (.49, .72, .91)):
                for sign in (-1, 1):
                    origin = bow(t+rng.uniform(-.032, .032))
                    heading = unit(add(add(along, across, sign*rng.uniform(.53, 1.31)),
                                       (0, 1, 0), rng.uniform(-.28, .18)))
                    plane = unit(cross(heading, (0, 1, 0)))
                    plane = unit(add(plane, (0, 1, 0), rng.uniform(-.88, 1.14)))
                    length = max(.27, width*(.49-.19*t))*rng.uniform(.80, 1.20)
                    if not live:
                        continue
                    shoulder = unit(cross(heading, plane))
                    twist = .94*whorl + 1.48*branch + 2.92*j + sign
                    def shoot(t):
                        return add(add(origin, heading, length*t), (0, 1, 0), length*(.34*t*t-.22*t))
                    tube(trunk, [shoot(t) for t in (0,.4,.7,1.09)],
                         [.012+width*.005,.008,.004,.0015],
                         [(stem_weight(y), .65*t), (stem_weight(y), .66),
                          (stem_weight(y), .76), (stem_weight(y), .92)], 4)
                    # Stagger radial shoots and twist each about its own axis.
                    for k, f in enumerate((.30,.57,.84) if whorl<8 and (whorl+branch)%5!=1 else (.50,.80)):
                        a = twist+k*2.39
                        radial = add(tuple(v*m.cos(a) for v in plane), shoulder, m.sin(a))
                        axis = unit(add(heading, radial, 0.86 if k < 2 else .65))
                        edge = unit(cross(axis, radial))
                        rolled = unit(add(edge, cross(axis,edge), .64*m.sin(a*1.17)))
                        reach = length*(1.21-.104*k)*(.89+.22*m.cos(a+sign))
                        cluster(shoot(f), axis, rolled, reach, reach*(.98 if whorl>=3 else .61), y, j+branch+k)
    for k in range(20):
        fraction = k/19
        a = k*2.4
        reach = .65-.59*fraction
        axis = unit((m.cos(a), .45+.52*fraction, m.sin(a)))
        perpendicular = unit(cross(axis, (0,1,0)))
        side = unit(add(perpendicular,cross(axis,perpendicular), m.sin(k*1.31)))
        cluster(stem(7.85+k*.087), axis, side, reach, reach*.74, 9.0, k)
    return trunk, needles, cards


if __name__ == '__main__':
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument('--output', type=Path, default=SCENE)
    args.add_argument('--stand-helper', type=Path, default=SCENE / 'make_stand.py')
    args.add_argument('--master', type=Path, default=HERE / 'spruce-master.png')
    opts = args.parse_args()
    base = stand_helpers(opts.stand_helper)
    base.ROOT = opts.output
    Mesh, add, sub, cross, unit = base.Mesh, base.add, base.sub, base.cross, base.unit
    tube, uv, stem, stem_weight = base.tube, base.uv, base.stem, base.stem_weight
    BOUGH = photographed_bough(opts.master)
    PROXY = coverage_mesh()
    PATCHES = cutout_patches()
    for mesh, name in zip(conifer(), ('conifer-wood', 'conifer-needles', 'conifer-sprays')):
        if any(m.hypot(x, z) > 5.2 for x, _, z, *_ in mesh.rows):
            raise ValueError(f'{name} escaped the specimen crown')
        mesh.write(name)
    pack_texture(base, BOUGH)
