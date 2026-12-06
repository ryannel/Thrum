"""Author a broad, dorsally folded fern for the forest floor in Blender Python."""

import math
import random

import numpy as np

from bake import Mesh, add, cross, lut, png, slot, sub, unit, write_json


def triangle(mesh, points, phases, pigment):
    normal = unit(cross(sub(points[1], points[0]), sub(points[2], points[0])))
    if normal[1] < 0:
        points = points[0], points[2], points[1]
        phases = phases[0], phases[2], phases[1]
        normal = tuple(-n for n in normal)
    mesh.tri(points, [slot(.12*t, .82*t, pigment) for t in phases], [normal]*3)


def frond(mesh, azimuth, reach, height, spread, pig):
    out = math.cos(azimuth), 0., math.sin(azimuth)
    side = -out[2], 0., out[0]

    def stem(t):
        return add(add((0., 0., 0.), out, t**1.5*reach), (0., 1., 0.),
                   height*math.sin(2.07*t)+.035*t)

    for i in range(1, 21):
        a, b = (i-1)/20, i/20
        previous, current = stem(a), stem(b)
        w0, w1 = .006*(1-.88*a), .006*(1-.88*b)
        p, q = add(previous, side, -w0), add(previous, side, w0)
        r, s = add(current, side, -w1), add(current, side, w1)
        triangle(mesh, (p, q, r), (a, a, b), .24)
        triangle(mesh, (q, s, r), (a, b, b), .24)
    for i in range(13):
        t = .19+i*.059
        for sign in (-1, 1):
            t0 = t+.019*(sign == 1)
            p = stem(t0)
            blade = spread*math.sin(math.pi*((t0-.10)/.93))**.61
            q = add(add(p, side, sign*blade), out, blade*(.30+.24*t0))
            q = add(q, (0., 1., 0.), -.053*(blade/spread)**2)
            ridge = add(add(p, sub(q, p), .40), (0., 1., 0.), .018)
            upper = add(add(ridge, out, blade*.19), (0., 1., 0.), -.013)
            lower = add(add(ridge, out, -blade*.18), (0., 1., 0.), -.010)
            tip = min(1., t0+.07)
            for edge, tone in ((upper, pig+.12), (lower, pig-.15)):
                triangle(mesh, (p, edge, ridge), (t0, tip, tip), tone)
                triangle(mesh, (ridge, edge, q), (tip, tip, tip), tone+.09)
    p, q, r = stem(.91), stem(.95), stem(1.)
    for sign in (-1, 1):
        triangle(mesh, (p, add(q, side, sign*.024), r), (.91, .95, 1.), pig+.20)


def bake_fern(output):
    mesh, rng = Mesh(), random.Random(19053)
    for i in range(10):
        azimuth = i*math.tau/10+rng.uniform(-.26, .26)
        frond(mesh, azimuth, rng.uniform(.47, .83), rng.uniform(.24, .45),
              rng.uniform(.093, .163), rng.uniform(.27, .61))
    mesh.write(output/'meshes', 'woodland-fern')
    rgb, wind = lut(((39, 67, 33), (124, 151, 66)))
    png(output/'textures'/'woodland-fern.png', rgb)
    png(output/'textures'/'woodland-fern-wind.linear.png', wind)
    still = np.zeros((4, 4, 4), dtype=np.uint8)
    still[:, :, 3] = 255
    png(output/'textures'/'forest-still.linear.png', still)
    p, f = mesh.rows[0], mesh.rows[-1]
    write_json(output/'fern-landmarks.json', {
        'root': {'point': p[:3], 'uv': p[-2:], 'rg': [0, 0]},
        'tip': {'point': f[:3], 'uv': f[-2:], 'rg': [34, 204]},
    })
